//! Tile cache on top of the level-of-detail renderer.
//!
//! Finished strokes are rendered into square tiles for one raster scale. While the zoom changes,
//! the scale is the next power of two, so tiles are only ever shrunk, by up to 2x. Once the zoom
//! rests, the tiles of the exact zoom replace them. Until a tile is ready, older tiles of other
//! scales show through. Rendering tiles takes a limited time per frame; a tile that needs more
//! continues in the next frame. The live stroke and the selection are drawn on top.

use crate::{
    Growing,
    lod::{CAMERAS, Group, Keep, LodCamera, LodRenderer, boxed, in_parallel, level_for},
};
use anyhow::Context as _;
use bench_core::{Mode, Renderer, Stroke, camera::Camera, cull, cull::Grid};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::{Duration, Instant},
};
use wgpu_target::{Target, gpu_time, gpu_time::Span, trace};

const PAGE_LAYERS: u32 = 256;
/// Fixed cost of starting a render pass on a tile.
const PASS_NS: f64 = 90_000.0;
/// CPU time for submitting a render pass and a draw call, in ms, measured on an M1 Max.
const PASS_CPU_MS: f64 = 0.06;
const DRAW_CPU_MS: f64 = 0.0005;
/// CPU time per stroke for listing its points, in ms.
const STROKE_CPU_MS: f64 = 0.00012;
/// From the submit until the GPU starts, plus the way back, in ms.
const SUBMIT_MS: f64 = 1.0;
/// Longest frame to aim for, in ms, CPU and GPU together. At 120 Hz there are 8.3.
const FRAME_MS: f64 = 7.4;
/// GPU time per line and per covered pixel of a stroke, see scripts/cost.py.
const LINE_NS: f64 = 6.0;
const AREA_NS: f64 = 0.1;
/// GPU time per byte of new points: the copy, and the first look at them.
const UPLOAD_NS: f64 = 0.5;
/// Putting the tiles on the screen, at full clock.
const BASE_NS: f64 = 500_000.0;
/// Share of the budget for tiles that are not visible yet.
const PREFETCH: f64 = 0.35;
/// Time per frame for telling the workers what is needed, in ms.
const ASK_MS: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    /// Bits of the raster scale.
    scale: u64,
    x: i32,
    y: i32,
}

struct Tile {
    slot: u32,
    /// Shows strokes that have changed since. Still better than nothing.
    dirty: bool,
    used: u64,
}

/// A tile being rendered, possibly over several frames.
struct Work {
    key: Key,
    slot: u32,
    strokes: Vec<u32>,
    next: usize,
}

/// A tile's area with one pixel around it, and the strokes in there.
type Contents = ([f64; 4], Vec<u32>);

struct Page {
    layers: Vec<wgpu::TextureView>,
    bind: wgpu::BindGroup,
}

struct Selection {
    ids: Vec<u32>,
    pivot: [f64; 2],
    rotation: f64,
    scale: f64,
    shift: [f64; 2],
    /// Committed; only shown until the tiles below have caught up.
    dropped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInfo {
    pub tiles_rendered: u32,
    /// Visible tiles that are missing or outdated at the current raster scale.
    pub missing: u32,
    pub visible: u32,
    /// Every visible tile is at exactly the current zoom and up to date.
    pub sharp: bool,
    pub held_bytes: u64,
    /// CPU time until the submit.
    pub cpu: Duration,
}

/// What `prepare` planned.
#[derive(Default)]
struct Shown {
    /// Tiles by page.
    runs: Vec<(u32, std::ops::Range<u32>)>,
    direct: Option<Vec<Group>>,
    selected: Option<Vec<Group>>,
}

pub struct TileRenderer {
    lod: LodRenderer,
    grid: Grid,
    tile: u32,
    slots: u32,
    /// Time for tiles per frame while something moves, and while nothing does.
    budget: [Duration; 2],
    /// Strokes that got into a tile at a coarser level than the tile needs. Must stay 0.
    pub coarse_in_tiles: u32,
    /// Lines and covered pixels that went into tiles in this frame.
    drawn: [f64; 2],
    /// Off: draws all visible strokes directly in every frame.
    pub cached: bool,
    /// Render tiles around the screen while there is time left.
    pub prefetch: bool,
    pages: Vec<Page>,
    composite: Option<(wgpu::RenderPipeline, wgpu::BindGroupLayout, wgpu::Buffer)>,
    quads: Option<Growing>,
    quad_bind: Option<wgpu::BindGroup>,
    tiles: HashMap<Key, Tile>,
    free: Vec<u32>,
    work: Option<Work>,
    raster: f64,
    last_zoom: f64,
    last_center: [f64; 2],
    /// Frames since the camera moved or a stroke grew.
    rest: u32,
    frame: u64,
    /// Finished live strokes that still have to be drawn onto existing tiles.
    bake: Vec<u32>,
    live: Option<Group>,
    shown: Shown,
    selection: Option<Selection>,
    /// Measured time per estimated time. Mostly shows the GPU's clock, which falls to a third
    /// while there is little to do.
    slowdown: f64,
    /// Draw calls and render passes of tiles in this frame.
    draws: u32,
    passes: u32,
    /// Megapixels of cached tiles put on the screen.
    quad_mpx: f64,
    estimate: f64,
    submitted: Option<Instant>,
    watch: gpu_time::Watch,
    /// Tiles whose curves the workers were asked for, with their area and strokes. Forgotten when
    /// the raster scale or a stroke changes.
    asked: HashMap<Key, Contents>,
}

impl TileRenderer {
    pub fn new(tile: u32, budget: [Duration; 2], cache_bytes: u64) -> Self {
        Self {
            lod: LodRenderer::new(Keep::Levels, 0),
            grid: Grid::new(&[]),
            tile,
            slots: (cache_bytes / (u64::from(tile) * u64::from(tile) * 4)) as u32,
            budget,
            cached: true,
            prefetch: true,
            pages: Vec::new(),
            composite: None,
            quads: None,
            quad_bind: None,
            tiles: HashMap::new(),
            free: Vec::new(),
            work: None,
            raster: 0.0,
            last_zoom: 0.0,
            last_center: [0.0; 2],
            rest: 0,
            frame: 0,
            bake: Vec::new(),
            live: None,
            selection: None,
            shown: Shown::default(),
            coarse_in_tiles: 0,
            drawn: [0.0; 2],
            slowdown: 1.0,
            draws: 0,
            passes: 0,
            quad_mpx: 0.0,
            estimate: 0.0,
            submitted: None,
            watch: Default::default(),
            asked: HashMap::new(),
        }
    }

    pub fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.lod.init(width, height)?;
        self.init_tiles()
    }

    /// Uses a device, queue and picture format that already exist, those of a window.
    pub fn init_on(&mut self, target: Target) -> anyhow::Result<()> {
        self.lod.init_on(target)?;
        self.init_tiles()
    }

    fn init_tiles(&mut self) -> anyhow::Result<()> {
        let target = &self.lod.gpu.as_ref().context("init")?.target;
        let d = &target.device;
        let shader = d.create_shader_module(wgpu::include_wgsl!("tiles.wgsl"));
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let (vertex, fragment) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
        let page = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let filter = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let list = wgpu::BufferBindingType::Storage { read_only: true };
        // Spelled out: rune's Metal layer leaves the second group empty if it has to derive them.
        let layouts = [
            [entry(0, fragment, page), entry(1, fragment, filter)],
            [
                entry(0, vertex, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, vertex, buffer(list)),
            ],
        ]
        .map(|entries| {
            d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tiles"),
                entries: &entries,
            })
        });
        let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tiles"),
            bind_group_layouts: &layouts.each_ref().map(Some),
            immediate_size: 0,
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tiles"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(target.texture.format().into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut left = self.slots;
        while left > 0 {
            let n = left.min(PAGE_LAYERS);
            left -= n;
            let texture = d.create_texture(&wgpu::TextureDescriptor {
                label: Some("tiles"),
                size: wgpu::Extent3d {
                    width: self.tile,
                    height: self.tile,
                    depth_or_array_layers: n,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: target.texture.format(),
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let layers = (0..n)
                .map(|layer| {
                    texture.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect();
            let all = texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &layouts[0],
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&all),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            self.pages.push(Page { layers, bind });
        }
        // wgpu fills a texture with zeros when it is first used, 256 MB at once. Now is better
        // than in the middle of a zoom.
        let mut encoder = d.create_command_encoder(&Default::default());
        for view in self.pages.iter().flat_map(|p| &p.layers) {
            drop(crate::begin(&mut encoder, view, 0.0, None));
        }
        target.queue.submit([encoder.finish()]);
        let size = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("size"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        target.queue.write_buffer(
            &size,
            0,
            bytemuck::cast_slice(&[target.width as f32, target.height as f32, 0.0, 0.0]),
        );
        let mut quads = Growing::new(d, "quads");
        quads.reserve(target, 4096 * 32);
        self.quads = Some(quads);
        self.composite = Some((pipeline, layouts[1].clone(), size));
        Ok(())
    }

    pub fn load(&mut self, strokes: &[Stroke]) {
        self.lod.load(strokes, Mode::Retained);
        self.grid = Grid::new(strokes);
        self.selection = None;
        self.live = None;
        self.bake.clear();
        self.clear_cache();
    }

    /// Forgets all tiles.
    pub fn clear_cache(&mut self) {
        self.tiles.clear();
        self.work = None;
        self.free = (0..self.slots).rev().collect();
        self.raster = 0.0;
        self.last_zoom = 0.0;
        self.asked.clear();
    }

    fn size(&self) -> [f64; 2] {
        let t = &self.lod.gpu.as_ref().expect("init").target;
        [f64::from(t.width), f64::from(t.height)]
    }

    /// Position of the view's upper left corner in px of the scaled world.
    fn corner(&self, center: [f64; 2], scale: f64) -> [f64; 2] {
        let s = self.size();
        [0, 1].map(|i| center[i] * scale - s[i] / 2.0 * scale / self.last_zoom)
    }

    fn rect(&self, k: Key) -> [f64; 4] {
        let s = f64::from(self.tile) / f64::from_bits(k.scale);
        let (x, y) = (f64::from(k.x), f64::from(k.y));
        [x * s, y * s, (x + 1.0) * s, (y + 1.0) * s]
    }

    /// Tiles at the raster scale that touch the view, extended by `ring` tiles, nearest first.
    fn covering(&self, center: [f64; 2], ring: i32) -> Vec<Key> {
        let s = self.size();
        let t = f64::from(self.tile);
        let tl = self.corner(center, self.raster);
        let span = |i: usize| {
            let len = s[i] * self.raster / self.last_zoom;
            let lo = (tl[i] / t).floor() as i32 - ring;
            lo..((tl[i] + len) / t).ceil() as i32 + ring
        };
        let mid = [0, 1].map(|i| center[i] * self.raster / t - 0.5);
        let mut keys: Vec<Key> = span(1)
            .flat_map(|y| span(0).map(move |x| (x, y)))
            .map(|(x, y)| Key {
                scale: self.raster.to_bits(),
                x,
                y,
            })
            .collect();
        let far = |k: &Key| (f64::from(k.x) - mid[0]).powi(2) + (f64::from(k.y) - mid[1]).powi(2);
        keys.sort_by(|a, b| far(a).total_cmp(&far(b)));
        keys
    }

    fn contents(&mut self, k: Key) -> Contents {
        let (r, px) = (self.rect(k), 1.0 / f64::from_bits(k.scale));
        let around = [r[0] - px, r[1] - px, r[2] + px, r[3] + px];
        let mut strokes = Vec::new();
        self.grid.query(&around, &mut strokes);
        (around, strokes)
    }

    fn take_slot(&mut self) -> Option<u32> {
        if let Some(s) = self.free.pop() {
            return Some(s);
        }
        let (&key, _) = self
            .tiles
            .iter()
            .filter(|(_, t)| t.used < self.frame)
            .min_by_key(|(_, t)| t.used)?;
        self.tiles.remove(&key).map(|t| t.slot)
    }

    /// Calls `f` for the cached tiles that a box touches.
    fn touching(&self, b: &[f32; 4], scales: &[u64], mut f: impl FnMut(Key)) {
        for &scale in scales {
            // One pixel more for anti-aliasing.
            let (s, t) = (f64::from_bits(scale), f64::from(self.tile));
            let cell = |v: f32, d: f64| ((f64::from(v) * s + d) / t).floor() as i32;
            for y in cell(b[1], -1.0)..=cell(b[3], 1.0) {
                for x in cell(b[0], -1.0)..=cell(b[2], 1.0) {
                    f(Key { scale, x, y });
                }
            }
        }
    }

    fn scales(&self) -> Vec<u64> {
        let mut s: BTreeSet<u64> = self.tiles.keys().map(|k| k.scale).collect();
        s.extend(self.work.as_ref().map(|w| w.key.scale));
        s.into_iter().collect()
    }

    /// Marks the tiles below these boxes as outdated.
    fn invalidate(&mut self, boxes: &[[f32; 4]]) {
        self.asked.clear();
        let scales = self.scales();
        let mut keys = HashSet::new();
        for b in boxes {
            self.touching(b, &scales, |k| {
                keys.insert(k);
            });
        }
        for k in keys {
            if let Some(w) = self.work.take_if(|w| w.key == k) {
                self.free.push(w.slot);
            }
            if k.scale == self.raster.to_bits() {
                if let Some(t) = self.tiles.get_mut(&k) {
                    t.dirty = true;
                }
            } else if let Some(t) = self.tiles.remove(&k) {
                self.free.push(t.slot);
            }
        }
    }

    pub fn delete(&mut self, ids: &[u32]) {
        let boxes: Vec<_> = ids.iter().map(|&i| self.grid.bbox(i)).collect();
        self.grid.remove_all(ids);
        self.invalidate(&boxes);
    }

    /// Shows a stroke that is still growing. Of its points, the first `unchanged` are the same as
    /// in the last call.
    pub fn draw_live(&mut self, stroke: &Stroke, unchanged: usize) {
        let zoom = if self.last_zoom > 0.0 {
            self.last_zoom
        } else {
            1.0
        };
        self.live = Some(self.lod.live(stroke, unchanged, zoom));
        self.rest = 0;
    }

    /// Turns the live stroke into a finished one, drawn onto the tiles it touches.
    pub fn finish_live(&mut self, stroke: Stroke) -> anyhow::Result<()> {
        let b = cull::bbox(&stroke);
        let id = self.lod.add(stroke)?;
        self.grid.insert(id, b);
        if let Some(w) = &mut self.work {
            w.strokes.push(id);
        }
        self.asked.clear();
        self.bake.push(id);
        self.live = None;
        Ok(())
    }

    /// Takes strokes out of the tiles and draws them on their own.
    pub fn select(&mut self, mut ids: Vec<u32>) {
        ids.sort_unstable();
        let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for &i in &ids {
            let b = self.grid.bbox(i).map(f64::from);
            all = [
                all[0].min(b[0]),
                all[1].min(b[1]),
                all[2].max(b[2]),
                all[3].max(b[3]),
            ];
        }
        self.delete(&ids);
        self.selection = Some(Selection {
            ids,
            pivot: [(all[0] + all[2]) / 2.0, (all[1] + all[3]) / 2.0],
            rotation: 0.0,
            scale: 1.0,
            shift: [0.0; 2],
            dropped: false,
        });
    }

    pub fn transform(&mut self, rotation: f64, scale: f64, shift: [f64; 2]) {
        if let Some(s) = &mut self.selection {
            (s.rotation, s.scale, s.shift) = (rotation, scale, shift);
        }
    }

    /// Applies the transform to the strokes. `raise` puts them on top of all others, so that they
    /// are drawn onto the tiles; otherwise they keep their place and the tiles render again.
    pub fn drop_selection(&mut self, raise: bool) -> anyhow::Result<()> {
        let Some(sel) = self.selection.take() else {
            return Ok(());
        };
        let (sin, cos) = sel.rotation.sin_cos();
        let old: Vec<_> = sel
            .ids
            .iter()
            .map(|&i| (i, self.lod.items[i as usize].clone()))
            .collect();
        let moved: Vec<((u32, Stroke), [f32; 4])> = in_parallel(old, |(i, item)| {
            let mut s = item.stroke.clone();
            for p in &mut s.points {
                let v = [0, 1].map(|k| (f64::from(p[k]) - sel.pivot[k]) * sel.scale);
                *p = [
                    (v[0] * cos - v[1] * sin + sel.pivot[0] + sel.shift[0]) as f32,
                    (v[0] * sin + v[1] * cos + sel.pivot[1] + sel.shift[1]) as f32,
                ];
            }
            s.width *= sel.scale as f32;
            let b = cull::bbox(&s);
            ((i, s), b)
        });
        let (moved, boxes): (Vec<_>, Vec<_>) = moved.into_iter().unzip();
        if raise {
            let new = self.lod.add_all(moved.into_iter().map(|m| m.1).collect())?;
            for (i, b) in new.clone().zip(boxes) {
                self.grid.insert(i, b);
            }
            if let Some(w) = &mut self.work {
                w.strokes.extend(new.clone());
            }
            self.asked.clear();
            self.bake.extend(new);
            return Ok(());
        }
        let boxes: Vec<_> = sel.ids.iter().copied().zip(boxes).collect();
        self.lod.replace(moved)?;
        for (i, b) in &boxes {
            self.grid.insert(*i, *b);
        }
        self.invalidate(&boxes.iter().map(|b| b.1).collect::<Vec<_>>());
        self.selection = Some(Selection {
            rotation: 0.0,
            scale: 1.0,
            shift: [0.0; 2],
            dropped: true,
            ..sel
        });
        Ok(())
    }

    /// Strokes whose outline may touch the box, in draw order.
    pub fn query(&mut self, view: &[f64; 4], out: &mut Vec<u32>) {
        self.grid.query(view, out);
    }

    /// What one stroke costs in a tile: its lines there, and roughly the pixels they cover.
    fn cost(&self, i: u32, rect: &[f64; 4], level: i32) -> [f64; 2] {
        let b = self.grid.bbox(i).map(f64::from);
        let part = |lo: usize| {
            let len = (b[lo + 2] - b[lo]).max(1e-6);
            ((b[lo + 2].min(rect[lo + 2]) - b[lo].max(rect[lo])) / len).clamp(0.05, 1.0)
        };
        let inside = part(0) * part(1);
        let s = &self.lod.briefs[i as usize];
        let points = f64::from(s.points);
        let zoom = self.raster;
        let area = points * 4.0 * zoom * (f64::from(s.width) * zoom + 1.0) * inside;
        let lines = f64::from(self.lod.lines(level, i, rect));
        // Only the parts that touch the tile are drawn.
        let share = if boxed(level) {
            part(0).min(part(1))
        } else {
            1.0
        };
        [lines * share, area]
    }

    /// GPU time that tiles may still use in this frame, in ns at full clock.
    fn left(&self, start: Instant, budget_ms: f64, urgent: bool) -> f64 {
        let cpu = start.elapsed().as_secs_f64() * 1e3
            + SUBMIT_MS
            + PASS_CPU_MS * f64::from(self.passes + 1)
            + DRAW_CPU_MS * f64::from(self.draws);
        let gpu = (FRAME_MS - cpu) * 1e6 / self.slowdown - BASE_NS;
        let share = if urgent { 1.0 } else { PREFETCH };
        gpu.min(budget_ms * 1e6 / self.slowdown) * share - self.estimate
    }

    /// Picks the raster scale. True while the zoom is moving.
    fn choose_raster(&mut self, zoom: f64) -> bool {
        let moving = self.last_zoom > 0.0 && zoom != self.last_zoom;
        self.last_zoom = zoom;
        let wanted = if moving {
            (zoom.log2() - 1e-9).ceil().exp2()
        } else {
            zoom
        };
        // While zooming, exact tiles stay in use as long as they are at most twice too large.
        if !moving || self.raster < zoom || self.raster > zoom * 2.0 {
            if wanted != self.raster {
                self.asked.clear();
                if let Some(w) = self.work.take() {
                    self.free.push(w.slot);
                }
            }
            self.raster = wanted;
        }
        moving
    }

    /// Draws a frame into the target and submits it.
    pub fn frame(&mut self, cam: Camera) -> anyhow::Result<FrameInfo> {
        let t0 = Instant::now();
        let target = &self.lod.gpu.as_ref().context("init")?.target;
        let (device, queue) = (target.device.clone(), target.queue.clone());
        let view = target.view.clone();
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut info = self.prepare(cam, &mut encoder)?;
        self.paint(&mut crate::begin(&mut encoder, &view, 0.0, None));
        info.cpu = t0.elapsed();
        trace::phase("encode");
        let frame = self.uploads().into_iter().chain([encoder.finish()]);
        self.watch.submit(&device, &queue, frame);
        trace::phase("submit");
        self.submitted = Some(Instant::now());
        Ok(info)
    }

    /// Copies of new points. They must be submitted before the frame that `prepare` recorded.
    pub fn uploads(&mut self) -> Option<wgpu::CommandBuffer> {
        self.lod.take_uploads()
    }

    /// Plans a frame and records its new tiles. `paint` then draws it.
    pub fn prepare(
        &mut self,
        cam: Camera,
        encoder: &mut wgpu::CommandEncoder,
    ) -> anyhow::Result<FrameInfo> {
        let start = Instant::now();
        self.frame += 1;
        let mut info = FrameInfo::default();
        let size = self.size();
        self.rest = if cam.zoom == self.last_zoom && cam.center == self.last_center {
            self.rest + 1
        } else {
            0
        };
        self.last_center = cam.center;
        let moving = self.choose_raster(cam.zoom);
        let exact = self.raster == cam.zoom;
        // At rest the view snaps to whole pixels, so that texels match pixels.
        let center = if exact {
            [0, 1].map(|i| {
                ((cam.center[i] * cam.zoom - size[i] / 2.0).round() + size[i] / 2.0) / cam.zoom
            })
        } else {
            cam.center
        };
        let level = level_for(self.raster);
        self.lod.target_level = level;
        trace::phase("raster");
        let before = self.lod.metrics.uploaded;
        self.lod.receive();
        let uploaded = (self.lod.metrics.uploaded - before) as f64;
        trace::phase("receive");
        let half = [size[0] / 2.0 / cam.zoom, size[1] / 2.0 / cam.zoom];
        let view = [
            center[0] - half[0],
            center[1] - half[1],
            center[0] + half[0],
            center[1] + half[1],
        ];

        let mut camera = 1;
        self.estimate = UPLOAD_NS * uploaded;
        (self.draws, self.passes) = (0, 0);
        let mut quads: Vec<[u32; 8]> = Vec::new();
        let mut runs: Vec<(u32, std::ops::Range<u32>)> = Vec::new();
        let mut direct: Option<Vec<Group>> = None;
        if self.cached {
            self.bake_finished(encoder, &mut camera, level)?;
            trace::phase("bake");
            let visible = self.covering(center, 0);
            for k in &visible {
                if let Some(t) = self.tiles.get_mut(k) {
                    t.used = self.frame;
                }
            }
            let mut todo = visible.clone();
            if self.prefetch && !moving {
                todo.extend(
                    self.covering(center, 1)
                        .into_iter()
                        .filter(|k| !visible.contains(k)),
                );
            }
            info.tiles_rendered =
                self.render_tiles(start, encoder, &mut camera, &todo, visible.len(), level)?;
            trace::phase("tiles");
            info.visible = visible.len() as u32;
            info.missing = visible
                .iter()
                .filter(|k| self.tiles.get(k).is_none_or(|t| t.dirty))
                .count() as u32;
            self.compose(
                center,
                cam.zoom,
                &visible,
                info.missing > 0,
                &mut quads,
                &mut runs,
            );
        } else {
            let mut ids = Vec::new();
            self.grid.query(&view, &mut ids);
            self.lod.want(level, &ids, &view);
            let ready = self.lod.complete(level, &ids, &view);
            direct = Some(self.lod.groups(level, cam.zoom, &ids, &view).0);
            info.missing = u32::from(!ready);
        }
        trace::phase("compose");
        self.quad_mpx = quads
            .iter()
            .map(|q| {
                let side = |at: u32, len: u32, max: f64| {
                    let (a, l) = (
                        f64::from(f32::from_bits(at)),
                        f64::from(f32::from_bits(len)),
                    );
                    ((a + l).min(max) - a.max(0.0)).max(0.0)
                };
                side(q[0], q[2], size[0]) * side(q[1], q[3], size[1]) / 1e6
            })
            .sum();

        let zoom = cam.zoom;
        self.lod.write_camera(
            0,
            &LodCamera {
                center,
                linear: [zoom, 0.0, 0.0, zoom],
                size,
            },
        );
        let selected = self.selection_groups(center, zoom, size, info.missing == 0);
        // The selection may still be shown at a coarser level.
        let coarse = selected.as_ref().map_or(0, |s| s.1);
        let selected = selected.map(|s| s.0);
        info.sharp = exact && info.missing == 0 && coarse == 0;
        let (_, layout, uniform) = self.composite.as_ref().context("init")?;
        let g = self.lod.gpu.as_ref().context("init")?;
        if !quads.is_empty() {
            let q = self.quads.as_mut().context("init")?;
            if q.write(&g.target, 0, bytemuck::cast_slice(&quads)) || self.quad_bind.is_none() {
                let d = &g.target.device;
                self.quad_bind = Some(crate::bind(d, layout, &[uniform, &q.buffer]));
            }
        }
        self.shown = Shown {
            runs,
            direct,
            selected,
        };
        info.held_bytes =
            (u64::from(self.slots) - self.free.len() as u64) * u64::from(self.tile).pow(2) * 4;
        Ok(info)
    }

    /// Draws what `prepare` planned: tiles, then the selection and the live stroke. The pass must
    /// cover a target of the size and format given to `init_on`, with alpha 0 where nothing is.
    pub fn paint(&self, pass: &mut wgpu::RenderPass) {
        let (Some((pipeline, ..)), Shown { runs, .. }) = (&self.composite, &self.shown) else {
            return;
        };
        if let Some(bind) = self.quad_bind.as_ref().filter(|_| !runs.is_empty()) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, bind, &[]);
            for (page, range) in runs {
                pass.set_bind_group(0, &self.pages[*page as usize].bind, &[]);
                pass.draw(0..4, range.clone());
            }
        }
        if let Some(groups) = &self.shown.direct {
            self.lod.draw(pass, 0, groups);
        }
        if let Some(groups) = &self.shown.selected {
            self.lod.draw(pass, CAMERAS - 1, groups);
        }
        if let Some(live) = &self.live {
            self.lod.draw(pass, 0, std::slice::from_ref(live));
        }
    }

    /// Draws strokes that were finished since the last frame onto the existing tiles.
    fn bake_finished(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        camera: &mut u64,
        level: i32,
    ) -> anyhow::Result<()> {
        if self.bake.is_empty() {
            return Ok(());
        }
        let ids = std::mem::take(&mut self.bake);
        // Also for the tile in progress, which has these strokes on its list.
        self.lod
            .build_missing(level, &ids, &[f64::MIN, f64::MIN, f64::MAX, f64::MAX]);
        let mut per_tile: HashMap<Key, Vec<u32>> = HashMap::new();
        let scales = self.scales();
        for &i in &ids {
            self.touching(&self.grid.bbox(i), &scales, |k| {
                per_tile.entry(k).or_default().push(i)
            });
        }
        let raster = self.raster.to_bits();
        let mut stale = Vec::new();
        for (k, ids) in per_tile {
            let Some(t) = self.tiles.get(&k) else {
                continue;
            };
            if t.dirty {
                continue;
            }
            // More cameras than a frame has: leave the rest to the normal way.
            if k.scale != raster || *camera >= CAMERAS - 65 {
                stale.push(k);
                continue;
            }
            let rect = self.rect(k);
            let (groups, coarse) = self.lod.groups(level, self.raster, &ids, &rect);
            self.coarse_in_tiles += coarse;
            self.tile_camera(k, *camera);
            let mut pass = self.tile_pass(encoder, t.slot, false);
            let _ = self.lod.draw(&mut pass, *camera, &groups);
            *camera += 1;
        }
        for k in stale {
            if k.scale == raster {
                self.tiles.get_mut(&k).expect("tile").dirty = true;
            } else if let Some(t) = self.tiles.remove(&k) {
                self.free.push(t.slot);
            }
        }
        Ok(())
    }

    /// The tile and one pixel around it.
    fn around(&self, k: Key) -> [f64; 4] {
        let r = self.rect(k);
        let px = 1.0 / f64::from_bits(k.scale);
        [r[0] - px, r[1] - px, r[2] + px, r[3] + px]
    }

    fn tile_camera(&self, k: Key, camera: u64) {
        let r = self.rect(k);
        let (s, t) = (f64::from_bits(k.scale), f64::from(self.tile));
        self.lod.write_camera(
            camera,
            &LodCamera {
                center: [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0],
                linear: [s, 0.0, 0.0, s],
                size: [t, t],
            },
        );
    }

    fn tile_pass<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        slot: u32,
        clear: bool,
    ) -> wgpu::RenderPass<'a> {
        let view = &self.pages[(slot / PAGE_LAYERS) as usize].layers[(slot % PAGE_LAYERS) as usize];
        if clear {
            crate::begin(encoder, view, 0.0, None)
        } else {
            crate::resume(encoder, view)
        }
    }

    /// Renders missing tiles from the list until the time is used up. Returns the finished ones.
    fn render_tiles(
        &mut self,
        start: Instant,
        encoder: &mut wgpu::CommandEncoder,
        camera: &mut u64,
        todo: &[Key],
        visible: usize,
        level: i32,
    ) -> anyhow::Result<u32> {
        let budget_ms = self.budget[usize::from(self.rest > 0)].as_secs_f64() * 1e3;
        let mut done = 0;
        let ask = Instant::now();
        for &key in todo {
            if ask.elapsed().as_secs_f64() * 1e3 > ASK_MS {
                break;
            }
            if self.tiles.get(&key).is_some_and(|t| !t.dirty) || self.asked.contains_key(&key) {
                continue;
            }
            let (around, strokes) = self.contents(key);
            if !self.lod.has_all(level) {
                self.lod.want(level, &strokes, &around);
            }
            self.asked.insert(key, (around, strokes));
        }
        trace::phase("ask");
        if let Some(w) = self.work.take_if(|w| !todo.contains(&w.key)) {
            self.free.push(w.slot);
        }
        // Also keeps what the rest of the tile needs from being dropped in between.
        if let Some(w) = &self.work {
            let rest = &w.strokes[w.next..];
            let around = self.around(w.key);
            if !self.lod.has_all(level) && !self.lod.complete(level, rest, &around) {
                self.lod.want(level, rest, &around);
                return Ok(0);
            }
        }
        let mut queue = todo.iter().enumerate();
        let mut waiting = 0;
        while *camera < CAMERAS - 1 {
            if self.work.is_none() {
                let next = queue.find(|(_, k)| self.tiles.get(k).is_none_or(|t| t.dirty));
                let Some((i, &key)) = next else { break };
                if waiting > 2 || self.left(start, budget_ms, i < visible) < PASS_NS {
                    break;
                }
                let Some((around, strokes)) = self.asked.get(&key) else {
                    break;
                };
                if !self.lod.has_all(level) && !self.lod.complete(level, strokes, around) {
                    // Its curves are still being flattened. Another one may be ready. Asking again
                    // costs little, and helps if the level was dropped in the meantime.
                    let (around, strokes) = self.asked.remove(&key).expect("just found");
                    self.lod.want(level, &strokes, &around);
                    self.asked.insert(key, (around, strokes));
                    waiting += 1;
                    continue;
                }
                let Some(slot) = self.take_slot() else { break };
                let (_, strokes) = self.asked.remove(&key).expect("just found");
                self.work = Some(Work {
                    key,
                    slot,
                    strokes,
                    next: 0,
                });
            }
            let mut w = self.work.take().expect("work");
            let rect = self.rect(w.key);
            let around = self.around(w.key);
            let urgent = todo[..visible].contains(&w.key);
            if self.left(start, budget_ms, urgent) < PASS_NS {
                self.work = Some(w);
                break;
            }
            self.estimate += PASS_NS;
            self.passes += 1;
            let first = w.next;
            // GPU time for this pass. Every stroke also takes some of it away as CPU time.
            let until = self.estimate + self.left(start, budget_ms, urgent);
            let draw = STROKE_CPU_MS * 1e6 / self.slowdown;
            let mut drawing = 0.0;
            // At least one stroke per frame, however expensive.
            while w.next < w.strokes.len() && (self.estimate + drawing < until || w.next == first) {
                let [lines, area] = self.cost(w.strokes[w.next], &rect, level);
                self.estimate += LINE_NS * lines + AREA_NS * area;
                self.drawn[0] += lines;
                self.drawn[1] += area;
                drawing += draw;
                w.next += 1;
            }
            let (groups, coarse) =
                self.lod
                    .groups(level, self.raster, &w.strokes[first..w.next], &around);
            self.coarse_in_tiles += coarse;
            self.tile_camera(w.key, *camera);
            let draws;
            {
                let mut pass = self.tile_pass(encoder, w.slot, first == 0);
                draws = self.lod.draw(&mut pass, *camera, &groups);
            }
            self.draws += draws;
            *camera += 1;
            if w.next < w.strokes.len() {
                self.work = Some(w);
                break;
            }
            let tile = Tile {
                slot: w.slot,
                dirty: false,
                used: self.frame,
            };
            if let Some(old) = self.tiles.insert(w.key, tile) {
                self.free.push(old.slot);
            }
            done += 1;
        }
        Ok(done)
    }

    /// Lists the tiles to show: other scales below if something is missing, then the current one.
    fn compose(
        &mut self,
        center: [f64; 2],
        zoom: f64,
        visible: &[Key],
        missing: bool,
        quads: &mut Vec<[u32; 8]>,
        runs: &mut Vec<(u32, std::ops::Range<u32>)>,
    ) {
        let size = self.size();
        let half = [size[0] / 2.0 / zoom, size[1] / 2.0 / zoom];
        let mut layers: Vec<Vec<Key>> = Vec::new();
        if missing {
            let mut others: HashMap<u64, Vec<Key>> = HashMap::new();
            for k in self
                .tiles
                .keys()
                .filter(|k| k.scale != self.raster.to_bits())
            {
                let r = self.rect(*k);
                if r[0] < center[0] + half[0]
                    && r[2] > center[0] - half[0]
                    && r[1] < center[1] + half[1]
                    && r[3] > center[1] - half[1]
                {
                    others.entry(k.scale).or_default().push(*k);
                }
            }
            layers = others.into_values().collect();
            // The scale closest to the current one ends up on top.
            let far = |l: &Vec<Key>| (f64::from_bits(l[0].scale) / self.raster).log2().abs();
            layers.sort_by(|a, b| far(b).total_cmp(&far(a)));
        }
        layers.push(
            visible
                .iter()
                .filter(|k| self.tiles.contains_key(k))
                .copied()
                .collect(),
        );
        let t = f64::from(self.tile);
        for mut layer in layers {
            layer.sort_by_key(|k| self.tiles[k].slot);
            for k in layer {
                let tile = self.tiles.get_mut(&k).expect("tile");
                tile.used = self.frame;
                let slot = tile.slot;
                let s = zoom / f64::from_bits(k.scale);
                let exact = s == 1.0;
                let at = |v: i32, i: usize| {
                    let px = f64::from(v) * t * s - (center[i] * zoom - size[i] / 2.0);
                    if exact { px.round() } else { px }
                };
                let (x, y) = (at(k.x, 0), at(k.y, 1));
                let (w, h) = (at(k.x + 1, 0) - x, at(k.y + 1, 1) - y);
                let page = slot / PAGE_LAYERS;
                let i = quads.len() as u32;
                quads.push([
                    (x as f32).to_bits(),
                    (y as f32).to_bits(),
                    (w as f32).to_bits(),
                    (h as f32).to_bits(),
                    slot % PAGE_LAYERS,
                    u32::from(exact),
                    0,
                    0,
                ]);
                match runs.last_mut() {
                    Some((p, r)) if *p == page => r.end = i + 1,
                    _ => runs.push((page, i..i + 1)),
                }
            }
        }
    }

    fn selection_groups(
        &mut self,
        center: [f64; 2],
        zoom: f64,
        size: [f64; 2],
        settled: bool,
    ) -> Option<(Vec<Group>, u32)> {
        if self.selection.as_ref().is_some_and(|s| s.dropped) && settled && self.cached {
            self.selection = None;
        }
        let s = self.selection.as_ref()?;
        let (sin, cos) = s.rotation.sin_cos();
        // px = zoom * M * (p - c), with c the point that the transform puts at the view's center.
        let to = [0, 1].map(|i| (center[i] - s.pivot[i] - s.shift[i]) / s.scale);
        let c = [
            s.pivot[0] + to[0] * cos + to[1] * sin,
            s.pivot[1] - to[0] * sin + to[1] * cos,
        ];
        let z = zoom * s.scale;
        self.lod.write_camera(
            CAMERAS - 1,
            &LodCamera {
                center: c,
                linear: [z * cos, z * sin, -z * sin, z * cos],
                size,
            },
        );
        let everywhere = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];
        let level = level_for(z);
        if s.dropped {
            self.lod.build_missing(level, &s.ids, &everywhere);
        } else {
            self.lod.want(level, &s.ids, &everywhere);
        }
        Some(self.lod.groups(level, z, &s.ids, &everywhere))
    }

    pub fn target(&self) -> Option<&Target> {
        self.lod.gpu.as_ref().map(|g| &g.target)
    }

    /// Draws the next frames into another texture of the same size and format.
    pub fn draw_into(&mut self, texture: wgpu::Texture) {
        if let Some(g) = &mut self.lod.gpu {
            g.target.view = texture.create_view(&Default::default());
            g.target.texture = texture;
        }
    }

    /// Follows a window whose size changed.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (Some(g), Some((.., size))) = (&mut self.lod.gpu, &self.composite) else {
            return;
        };
        (g.target.width, g.target.height) = (width, height);
        let data = [width as f32, height as f32, 0.0, 0.0];
        g.target
            .queue
            .write_buffer(size, 0, bytemuck::cast_slice(&data));
    }

    /// Overrides how much memory the levels may take.
    pub fn limit_levels(&mut self, bytes: usize) {
        self.lod.limit = bytes;
    }

    /// Blocks until the frame is done, and learns from the time it took.
    pub fn finish(&mut self) {
        let Some(g) = &self.lod.gpu else { return };
        g.target.finish();
        trace::phase("gpu wait");
        let span = self.watch.take();
        let ran = span.map(|s| s.end - s.start);
        if let Some(s) = span {
            trace::note("draws", f64::from(self.draws));
            trace::note("quad_mpx", self.quad_mpx);
            trace::note("passes", f64::from(self.passes));
            trace::note("gpu_late_ms", (s.start - s.submitted) * 1e3);
            trace::note("gpu_ran_ms", (s.end - s.start) * 1e3);
            trace::note("report_late_ms", (s.reported - s.end) * 1e3);
        }
        trace::note("estimate_ms", self.estimate / 1e6);
        trace::note("slowdown", self.slowdown);
        let [lines, area] = std::mem::take(&mut self.drawn);
        trace::note("lines", lines);
        trace::note("area", area);
        let waited = self.submitted.take().map(|t| t.elapsed().as_secs_f64());
        if let Some(ran) = ran.or(waited) {
            self.learn(self.estimate, ran);
        }
    }

    /// The same without waiting, for a window: `None` if the last frame is still being drawn.
    pub fn finish_if_done(&mut self) -> Option<Span> {
        if !self.watch.done() {
            return None;
        }
        let span = self.watch.take()?;
        if self.submitted.take().is_some() {
            self.learn(self.estimate, span.end - span.start);
        }
        Some(span)
    }

    /// GPU time that `prepare` planned for its frame, in ns at full clock.
    pub fn estimate(&self) -> f64 {
        self.estimate
    }

    /// Adapts the planning to a frame with this estimate that ran for so many seconds. For callers
    /// that submit and measure themselves; `finish` and `finish_if_done` do it on their own.
    pub fn learn(&mut self, estimate: f64, ran: f64) {
        // Nearly empty frames say little about full ones, unless the GPU's clock is low.
        if estimate < 1e6 && self.slowdown < 1.2 {
            return;
        }
        let ratio = ran * 1e9 / (BASE_NS + estimate);
        // A much longer frame was interrupted by other programs. Otherwise quick to slow down and
        // slow to speed up, because a long frame is worse than a late tile.
        let ratio = ratio.clamp(1.0, 2.0 * self.slowdown).min(6.0);
        let rate = if ratio > self.slowdown { 0.5 } else { 0.25 };
        self.slowdown += (ratio - self.slowdown) * rate;
    }

    pub fn read_pixels(&self) -> anyhow::Result<Vec<u8>> {
        crate::opaque_pixels(&self.lod.gpu.as_ref().context("init")?.target)
    }

    pub fn stroke_count(&self) -> usize {
        self.lod.items.len()
    }
}
