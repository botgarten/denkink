//! Tile cache on top of the level-of-detail renderer.
//!
//! Finished strokes are rendered into square tiles for one raster scale. While the zoom changes,
//! the scale is the next power of two, so tiles are only ever shrunk, by up to 2x. Once the zoom
//! rests, the tiles of the exact zoom replace them. Until a tile is ready, older tiles of other
//! scales show through. Rendering tiles takes a limited time per frame; a tile that needs more
//! continues in the next frame. The live stroke and the selection are drawn on top.

use crate::fade::{Fader, Wiper};
use crate::images::Face;
use crate::kit::Kit;
use crate::warp::{self, Step, Warper};
use crate::{
    Growing, Resident,
    lod::{
        CAMERAS, GUESTS, Group, Item, Keep, LodCamera, LodRenderer, Paper, Shows, boxed, level_for,
    },
    worlds::Worlds,
};
use anyhow::Context as _;
use bench_core::{
    Id, Mode, Part, Renderer, Stroke, area,
    camera::Camera,
    cull, curve, deep,
    deep::{Map, Place, derive},
    fast::{self, Bits},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ops::RangeInclusive,
    sync::mpsc,
    time::{Duration, Instant},
};
use wgpu_target::{Target, gpu_time, gpu_time::Span, trace};

/// Tiles whose memory comes and goes together.
const PAGE_LAYERS: u32 = 16;
/// Tiles nobody has looked at for so long may go: those of the zoom that is shown, some coarser ones, which stand in when
/// one zooms out, and all others. Where the view has rested one may well come back to, as to the next coarser ones.
const KEEP: Duration = Duration::from_secs(60);
const KEEP_COARSER: Duration = Duration::from_secs(300);
const KEEP_OTHERS: Duration = Duration::from_secs(10);
/// Time between two looks for such tiles.
const SWEEP_EVERY: Duration = Duration::from_secs(1);
/// So many places stay free when memory is given back, and so many tiles are moved for that in a frame at most.
const SPARE_SLOTS: usize = 4;
const MOVES: usize = 16;
/// Tiles without anything on them cost no memory, but time to look through.
const MOST_EMPTY: usize = 2048;
/// Frames between two uses of everything large, see `Resident`. 0.13 s at 120 Hz.
const TOUCH_EVERY: u64 = 16;
/// Fixed cost of starting a render pass on a tile.
const PASS_NS: f64 = 90_000.0;
/// So many frames in a row may have no time for a visible tile. On a computer that is too slow for the plan, that would
/// go on for good, so the next one renders some of it nevertheless, even if it takes too long.
const MOST_WITHOUT: u32 = 3;
/// After so many frames in a row in which something visible was outdated, the oldest tile is next after at most three
/// others and those of the same frame. Otherwise the ones in the middle could take all the time for good.
const LONG_BEHIND: u32 = 30;
/// What a pixel takes that a line of light covers, as a share of `AREA_NS`: they only look for the nearest line.
/// 16,289 of them took 72 ms on an M1 Max for a tile of 512 x 512 pixels.
const LIGHT_SHARE: f64 = 0.0169 / AREA_NS;
/// CPU time for submitting a render pass and a draw call, in ms, measured on an M1 Max.
const PASS_CPU_MS: f64 = 0.06;
const DRAW_CPU_MS: f64 = 0.0005;
/// CPU time per stroke for listing its points, in ms.
const STROKE_CPU_MS: f64 = 0.00012;
/// The least that `delay_ms` can be.
const SUBMIT_MS: f64 = 1.0;
/// Longest frame to aim for, in ms, CPU and GPU together. At 120 Hz there are 8.3.
/// While something moves, a long frame is worse than a late tile.
const FRAME_MS: [f64; 2] = [7.0, 7.4];
/// GPU time of looking once at a picture of the whole window, for each pixel, on the way through a warp.
const LOOK_NS: f64 = 0.03;
/// GPU time per line and per covered pixel of a stroke, see bench/renderer/cost.py.
const LINE_NS: f64 = 6.0;
const AREA_NS: f64 = 0.1;
/// How close the zoom must be to the next world for that one to be prepared. Farther away it is not
/// clear yet which one it will be, and at a normal speed this is a tenth of a second.
const SOON: f64 = 1.5;
/// Up to this area of a stroke in a tile a rough estimate is good enough.
const ROUGH_PX: f64 = 10_000.0;
/// GPU time per byte of new points: the copy, and the first look at them.
const UPLOAD_NS: f64 = 0.5;
/// Putting the tiles on the screen, at full clock.
const BASE_NS: f64 = 500_000.0;
/// Share of the budget for tiles that are not visible yet.
const PREFETCH: f64 = 0.35;
/// Time per frame for telling the workers what is needed, in ms.
const ASK_MS: f64 = 0.8;
/// Time per frame for putting dropped strokes into the document, in ms, and how many of them are
/// done between two looks at the clock.
const DROP_MS: f64 = 2.0;
const DROP_PART: usize = 128;
/// The last cameras of a frame belong to the selection and the frozen picture.
const SELECTION_CAMERA: u64 = CAMERAS - 1;
const FROZEN_CAMERA: u64 = CAMERAS - 2;
/// So many others can hold something at the same time. Each has a camera before those.
const CARRIES: usize = 6;
const CARRY_CAMERA: u64 = SKETCH_CAMERA - CARRIES as u64;
/// Where there is no tile yet, a sketch of the whole view is seen: so many times smaller, the first of these that takes
/// no longer than this, in ns. So every frame can have a new one.
const SKETCH: [f64; 3] = [4.0, 8.0, 16.0];
const SKETCH_CAMERA: u64 = FROZEN_CAMERA - 1;
const SKETCH_NS: f64 = 2_000_000.0;
/// So many strokes it has at most, because each takes time on the CPU as well.
const SKETCH_STROKES: usize = 5_000;
/// Points whose lines are made at once if a sketch lacks them. That takes about a millisecond.
const SKETCH_POINTS: usize = 100_000;
/// The uniform `Screen` in tiles.wgsl.
const SCREEN_BYTES: u64 = 48;
/// The lines of a pattern are at least this many points apart, and less than twice that.
const PATTERN_PT: f64 = 24.0;
/// Stands for the frozen picture in a list of pages.
const FROZEN_PAGE: u32 = u32::MAX;
const SKETCH_PAGE: u32 = u32::MAX - 1;
const EVERYWHERE: [f64; 4] = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];

/// Tiles of other worlds stand in for missing ones if their scale differs by at most this factor.
const FAR: f64 = 16.0;

/// Lines of one kind that are not a part of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    /// Each one goes straight from point to point, which are at least two.
    pub runs: Vec<Vec<[f64; 2]>>,
    pub width: f64,
    pub color: [u8; 4],
}

/// The parts of a line of this radius that can be seen within `reach` of the origin.
fn near(path: &[[f64; 2]], radius: f64, reach: f64) -> Vec<&[[f64; 2]]> {
    let far = |p: &[f64]| {
        let (a, v) = ([p[0], p[1]], [p[2] - p[0], p[3] - p[1]]);
        let t = -(a[0] * v[0] + a[1] * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(f64::MIN_POSITIVE);
        let t = t.clamp(0.0, 1.0);
        (a[0] + v[0] * t).hypot(a[1] + v[1] * t)
    };
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, p) in path.windows(2).enumerate() {
        let far = far(p.as_flattened());
        if far + reach < radius {
            // Everything that is seen lies inside of it.
            return vec![&path[i..i + 2]];
        }
        if far > radius + reach {
            continue;
        }
        match runs.last_mut().filter(|r| r.end == i + 1) {
            Some(r) => r.end = i + 2,
            None => runs.push(i..i + 2),
        }
    }
    runs.into_iter().map(|r| &path[r]).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    /// Whose units the scale and the position are in.
    world: u32,
    /// Bits of the raster scale.
    scale: u64,
    x: i32,
    y: i32,
}

struct Tile {
    /// None: only paper.
    slot: Option<u32>,
    /// Shows strokes that have changed since. Still better than nothing.
    dirty: bool,
    used: u64,
    /// The same as a time, also while it waits just beside the view.
    seen: Instant,
    /// The view has rested on it, and not only passed by.
    rested: bool,
    /// The frame in which it was rendered.
    made: u64,
}

/// Which tiles are kept for how long.
struct Terms {
    now: Instant,
    /// World and scale of what is shown, and of what stands in for others.
    shown: (u32, u64),
    coarser: Vec<(u32, u64)>,
    haste: u32,
}

impl Terms {
    /// How long a tile may still stay without being seen.
    fn left(&self, k: &Key, t: &Tile) -> Duration {
        let of = (k.world, k.scale);
        let keep = if of == self.shown {
            KEEP
        } else if t.rested || self.coarser.contains(&of) {
            KEEP_COARSER
        } else {
            KEEP_OTHERS
        };
        (keep / self.haste).saturating_sub(self.now.saturating_duration_since(t.seen))
    }
}

/// A tile being rendered, possibly over several frames.
struct Work {
    key: Key,
    slot: u32,
    strokes: Vec<u32>,
    next: usize,
    /// Something in it was erased in the meantime. It is still newer than what is shown, but has to
    /// be rendered once more.
    outdated: bool,
}

/// A tile's area with one pixel around it, and the strokes in there.
type Contents = ([f64; 4], Vec<u32>);

struct Page {
    texture: wgpu::Texture,
    layers: Vec<wgpu::TextureView>,
    bind: wgpu::BindGroup,
}

impl Page {
    fn new(
        target: &Target,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        [width, height, count]: [u32; 3],
    ) -> Self {
        let d = &target.device;
        let texture = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("tiles"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: count,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: target.texture.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let layers = (0..count)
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
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&all),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            texture,
            layers,
            bind,
        }
    }
}

struct Selection {
    ids: Vec<u32>,
    /// They are only hidden, and where they were.
    hidden: Vec<(u32, [f32; 4])>,
    pivot: [f64; 2],
    rotation: f64,
    scale: f64,
    shift: [f64; 2],
    /// The tiles no longer show these strokes, so they are drawn on their own.
    shown: bool,
    /// Level and GPU time in ns, once known.
    cost: Option<(i32, f64)>,
}

impl Selection {
    fn camera(&self, center: [f64; 2], zoom: f64, size: [f64; 2], paper: Paper) -> LodCamera {
        let (sin, cos) = self.rotation.sin_cos();
        // px = zoom * M * (p - c), with c the point that the transform puts at the view's center.
        let to = [0, 1].map(|i| (center[i] - self.pivot[i] - self.shift[i]) / self.scale);
        let z = zoom * self.scale;
        LodCamera {
            center: [
                self.pivot[0] + to[0] * cos + to[1] * sin,
                self.pivot[1] - to[0] * sin + to[1] * cos,
            ],
            linear: [z * cos, z * sin, -z * sin, z * cos],
            size,
            paper,
        }
    }
}

/// Dropped strokes on their way into the document.
struct Dropping {
    /// Sorted.
    ids: Vec<u32>,
    raise: bool,
    /// Computes the new points.
    made: mpsc::Receiver<Vec<Item>>,
    /// What is left of them, once they are there.
    items: Option<std::vec::IntoIter<Item>>,
    /// Where the strokes are now.
    boxes: Vec<[f32; 4]>,
    /// How many are in the document.
    done: usize,
    /// The new styles are on the GPU.
    styled: bool,
}

/// The picture as it was before strokes were picked up or dropped. It stays on the screen until the
/// new one is complete.
struct Frozen {
    page: Page,
    center: [f64; 2],
    zoom: f64,
    /// The frame before which it was taken.
    since: u64,
}

/// The whole view, smaller, for where there is no tile yet.
#[derive(Default)]
struct Sketch {
    /// One for each of `SKETCH`, once it was needed.
    pages: [Option<Page>; SKETCH.len()],
    /// Which one is shown.
    which: usize,
    center: [f64; 2],
    zoom: f64,
    /// It is of this frame.
    frame: u64,
    /// The world it shows, if it has all that is there. As long as the view rests, it is not drawn again.
    whole: Option<usize>,
}

/// The picture as it was, in the colors of the screen. It goes away over the new one.
struct Fade {
    page: Page,
    center: [f64; 2],
    zoom: f64,
    /// 0 to 1.
    gone: f64,
    /// Goes from corner to corner of this box, not everywhere at once.
    over: Option<[f64; 4]>,
}

/// The way to a view that is too far away to fly there. The camera is there already.
struct Warp {
    /// What was seen before.
    old: Page,
    /// What is seen at the end, and whether all of it is in there.
    new: Page,
    complete: bool,
    /// Both, drawn out, while it goes fast.
    small: Page,
    way: f64,
    /// 0 to 1.
    time: f64,
    /// The frame before which it began.
    since: u64,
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
    /// The memory of all tiles, also of those that are free.
    pub tile_bytes: u64,
    /// CPU time until the submit.
    pub cpu: Duration,
}

/// A stroke that somebody else is drawing, for `TileRenderer::draw_guests`.
pub struct Growth<'a> {
    /// The same in every frame, and another one for every stroke.
    pub name: u64,
    pub place: &'a Place,
    pub stroke: &'a Stroke,
    /// So many of its first points are the same as in the last frame.
    pub unchanged: usize,
}

/// The same as it is on the GPU.
struct Guest {
    name: u64,
    /// Where it is among the live strokes. Several if this world shows it in parts.
    places: Vec<usize>,
    points: usize,
    seen_from: Option<Place>,
    of: Option<Place>,
    groups: Vec<Group>,
}

/// Something that somebody else moves.
struct Carried {
    name: u64,
    /// So many keys were asked for.
    count: usize,
    held: Selection,
    /// It is in the tiles again, or will be with the next ones.
    back: bool,
    /// So many strokes had been removed when it was looked at last.
    removals: usize,
}

impl Guest {
    fn new(name: u64) -> Self {
        Self {
            name,
            places: Vec::new(),
            points: 0,
            seen_from: None,
            of: None,
            groups: Vec::new(),
        }
    }
}

/// What `prepare` planned.
#[derive(Default)]
struct Shown {
    /// Tiles by page.
    runs: Vec<(u32, std::ops::Range<u32>)>,
    direct: Option<Vec<Group>>,
    selected: Option<Vec<Group>>,
    /// What others hold, each with its camera.
    carried: Vec<(u64, Vec<Group>)>,
}

/// A stroke of the document and the world it was drawn in.
#[derive(Clone)]
pub struct Drawn {
    pub place: Place,
    /// What the renderer calls it, and what is above what. Stays the same when the stroke is changed, but
    /// not when it gets another place in the order. What stays always is its `id`.
    pub key: u64,
    pub(crate) item: std::sync::Arc<Item>,
}

impl Drawn {
    /// The same stroke at another place in the order.
    pub fn with_key(self, key: u64) -> Self {
        Self { key, ..self }
    }

    /// A stroke that no renderer has yet.
    pub fn new(place: Place, stroke: Stroke) -> Self {
        Self {
            place,
            key: 0,
            item: std::sync::Arc::new(Item::new(stroke)),
        }
    }

    pub fn stroke(&self) -> &Stroke {
        &self.item.stroke
    }

    pub fn id(&self) -> Id {
        self.stroke().id
    }

    /// Another stroke that looks like this one. Quick if nobody else has this one.
    pub fn named(mut self, id: Id) -> Self {
        match std::sync::Arc::get_mut(&mut self.item) {
            Some(item) => item.stroke.id = id,
            None => {
                let stroke = Stroke {
                    id,
                    ..self.stroke().clone()
                };
                self.item = std::sync::Arc::new(Item::new(stroke));
            }
        }
        self
    }

    pub(crate) fn bbox(&self) -> [f32; 4] {
        self.item.bbox
    }

    /// Turned and scaled around the middle of its world, then shifted and put into `place`, or into
    /// one beside it if it is too far away there. `tidy`: rounds the points, see `Stroke::tidy`. Not
    /// if details from a deeper world come along, which would see the difference.
    fn moved(&self, mut place: Place, m: &Motion, mut shift: [f64; 2], tidy: bool) -> Self {
        let b = self.bbox().map(f64::from);
        let c = m.turn([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
        if (0..2).any(|i| (c[i] + shift[i]).abs() > place.room()) {
            let next = place.beside([0, 1].map(|i| c[i] + shift[i]));
            let there = place.to(&next).offset;
            shift = [0, 1].map(|i| shift[i] + there[i]);
            place = next;
        }
        let moved = self.changed(|s| {
            for p in &mut s.points {
                let v = m.turn(p.map(f64::from));
                *p = [0, 1].map(|i| (v[i] + shift[i]) as f32);
            }
            for h in &mut s.handles {
                let [a, b, c, d] = h.map(f64::from);
                let (from, to) = (m.turn([a, b]), m.turn([c, d]));
                *h = [from[0], from[1], to[0], to[1]].map(|v| v as f32);
            }
            if s.extra().text.is_some() {
                s.set_extra(|e| {
                    let t = e.text.as_mut().expect("just seen");
                    let (at, em) = (m.turn(t.at.map(f64::from)), m.turn(t.em.map(f64::from)));
                    t.at = [0, 1].map(|i| (at[i] + shift[i]) as f32);
                    t.em = em.map(|v| v as f32);
                });
            }
            s.width *= m.scale as f32;
            if tidy {
                s.tidy();
            }
        });
        Self { place, ..moved }
    }

    /// The same stroke with something changed.
    pub fn changed(&self, f: impl FnOnce(&mut Stroke)) -> Self {
        let mut s = self.stroke().clone();
        f(&mut s);
        s.id = self.id();
        Self {
            item: std::sync::Arc::new(Item::new(s)),
            ..self.clone()
        }
    }
}

/// Strokes that were copied.
pub struct Clip {
    strokes: Vec<Drawn>,
    /// Where they were seen: the world, their middle in it and the zoom.
    at: Place,
    middle: [f64; 2],
    zoom: f64,
}

impl Clip {
    /// Bottom first.
    pub fn strokes(&self) -> &[Drawn] {
        &self.strokes
    }
}

/// Strokes that are moved, without the renderer that has them.
pub struct Moving {
    found: Vec<(Drawn, [f64; 2])>,
    pub motion: Motion,
    deepest: Option<i32>,
}

impl Moving {
    /// As they were.
    pub fn strokes(&self) -> impl Iterator<Item = &Drawn> {
        self.found.iter().map(|f| &f.0)
    }

    pub fn done(self) -> Vec<Drawn> {
        crate::lod::in_parallel(self.found, |(d, shift)| {
            let place = d.place.clone();
            let tidy = Some(place.depth) == self.deepest;
            d.moved(place, &self.motion, shift, tidy)
        })
    }
}

/// How strokes are moved: turned and scaled around `pivot`, then shifted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub pivot: [f64; 2],
    pub rotation: f64,
    pub scale: f64,
    pub shift: [f64; 2],
}

impl Motion {
    /// Without the shift, for a direction.
    pub fn turn(&self, v: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.rotation.sin_cos();
        [
            (v[0] * cos - v[1] * sin) * self.scale,
            (v[0] * sin + v[1] * cos) * self.scale,
        ]
    }

    pub fn at(&self, p: [f64; 2]) -> [f64; 2] {
        let v = self.turn([0, 1].map(|i| p[i] - self.pivot[i]));
        [0, 1].map(|i| v[i] + self.pivot[i] + self.shift[i])
    }
}

pub struct TileRenderer {
    lod: LodRenderer,
    worlds: Worlds,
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
    /// Tiles get old so many times faster. For tests.
    pub haste: u32,
    pages: Vec<Page>,
    composite: Option<(wgpu::RenderPipeline, wgpu::BindGroupLayout, wgpu::Buffer)>,
    quads: Option<Growing>,
    sink: Option<wgpu::Buffer>,
    quad_bind: Option<wgpu::BindGroup>,
    tiles: HashMap<Key, Tile>,
    /// Places in the pages that are there. The first ones are taken first, so that the last pages can go.
    free: BTreeSet<u32>,
    /// When the current frame began.
    now: Instant,
    /// Those of this frame, once they were needed.
    terms: Option<Terms>,
    /// When old tiles were looked for.
    swept: Instant,
    work: Option<Work>,
    raster: f64,
    last_zoom: f64,
    last_center: [f64; 2],
    /// The same, snapped to whole pixels at rest.
    shown_center: [f64; 2],
    /// Frames since the camera moved or a stroke grew.
    rest: u32,
    frame: u64,
    /// Finished live strokes that still have to be drawn onto existing tiles.
    bake: Vec<u32>,
    /// Those of them that were live until now. They are also drawn onto outdated tiles: otherwise they would
    /// be gone until these are rendered again.
    landed: Vec<u32>,
    /// What is being drawn: its area, its light and its line.
    live: Vec<Group>,
    /// What others are drawing.
    guests: Vec<Guest>,
    /// What they hold in their hands.
    carried: Vec<Carried>,
    /// What `above` shows.
    above: Vec<Group>,
    /// So many of them at the end belong to the drawing.
    own_above: usize,
    /// All of them are the live stroke, which was too large for `live`.
    live_above: bool,
    shown: Shown,
    selection: Option<Selection>,
    dropping: Option<Dropping>,
    frozen: Option<Frozen>,
    sketch: Sketch,
    fade: Option<Fade>,
    fader: Option<Fader>,
    warp: Option<Warp>,
    warper: Option<Warper>,
    wiper: Option<Wiper>,
    cover: Option<Wiper>,
    /// Everything visible was there in the last frame.
    complete: bool,
    /// For the next frozen picture. Making a new one takes a few ms.
    spare: Option<Page>,
    page_layout: Option<(wgpu::BindGroupLayout, wgpu::Sampler)>,
    /// New tiles that wait until everything visible can change in the same frame. Until then
    /// `frozen` is what is shown.
    held: Option<HashMap<Key, Tile>>,
    /// Measured time per estimated time. Mostly shows the GPU's clock, which falls to a third
    /// while there is little to do.
    slowdown: f64,
    /// From the submit until the GPU starts, plus the way back, in ms.
    delay_ms: f64,
    /// Draw calls and render passes of tiles in this frame.
    draws: u32,
    passes: u32,
    /// Frames in a row that had no time for a visible tile that was waiting.
    without: u32,
    /// Frames in a row in which a visible tile was missing or outdated.
    behind: u32,
    /// Tiles begun since it was the turn of the oldest one.
    begun: u32,
    /// Megapixels of cached tiles put on the screen.
    quad_mpx: f64,
    estimate: f64,
    submitted: Option<Instant>,
    watch: gpu_time::Watch,
    /// Tiles whose curves the workers were asked for, with their area and strokes. Forgotten when
    /// the raster scale or a stroke changes.
    asked: HashMap<Key, Contents>,
    /// The layer that new strokes go to.
    rank: u8,
    look: PaperLook,
    /// For composing pictures that are shown like tiles: without a pattern.
    plain: Option<(wgpu::Buffer, Option<wgpu::BindGroup>)>,
}

/// What is below the strokes. Only on the screen, never in a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaperLook {
    pub dark: bool,
    pub pattern: Pattern,
    /// Pixels per point.
    pub scale: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    #[default]
    None,
    Dots,
    Lines,
    Squares,
}

impl TileRenderer {
    pub fn new(tile: u32, budget: [Duration; 2], cache_bytes: u64) -> Self {
        Self {
            lod: LodRenderer::new(Keep::Levels, 0),
            worlds: Worlds::new(&[]),
            tile,
            slots: (cache_bytes / (u64::from(tile) * u64::from(tile) * 4)) as u32,
            budget,
            cached: true,
            prefetch: true,
            haste: 1,
            pages: Vec::new(),
            composite: None,
            quads: None,
            sink: None,
            quad_bind: None,
            tiles: HashMap::new(),
            free: BTreeSet::new(),
            now: Instant::now(),
            terms: None,
            swept: Instant::now(),
            work: None,
            raster: 0.0,
            last_zoom: 0.0,
            last_center: [0.0; 2],
            shown_center: [0.0; 2],
            rest: 0,
            frame: 0,
            bake: Vec::new(),
            landed: Vec::new(),
            live: Vec::new(),
            above: Vec::new(),
            guests: Vec::new(),
            carried: Vec::new(),
            own_above: 0,
            live_above: false,
            selection: None,
            dropping: None,
            frozen: None,
            sketch: Sketch::default(),
            fade: None,
            fader: None,
            warp: None,
            warper: None,
            wiper: None,
            cover: None,
            complete: false,
            spare: None,
            page_layout: None,
            held: None,
            shown: Shown::default(),
            coarse_in_tiles: 0,
            drawn: [0.0; 2],
            slowdown: 1.0,
            delay_ms: SUBMIT_MS,
            draws: 0,
            passes: 0,
            without: 0,
            behind: 0,
            begun: 0,
            quad_mpx: 0.0,
            estimate: 0.0,
            submitted: None,
            watch: Default::default(),
            asked: HashMap::new(),
            rank: 0,
            look: PaperLook::default(),
            plain: None,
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

    /// The same, with what others have made for this device already.
    pub fn init_with(&mut self, target: Target, kit: &Kit) -> anyhow::Result<()> {
        self.lod.kit = kit.clone();
        self.init_on(target)
    }

    fn init_tiles(&mut self) -> anyhow::Result<()> {
        let target = &self.lod.gpu.as_ref().context("init")?.target;
        let d = &target.device;
        let kit = &self.lod.kit;
        let (layouts, pipeline) = kit.once("tiles", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("tiles"),
                source: wgpu::ShaderSource::Wgsl(
                    concat!(include_str!("theme.wgsl"), include_str!("tiles.wgsl")).into(),
                ),
            });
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
                    entry(
                        0,
                        vertex | fragment,
                        buffer(wgpu::BufferBindingType::Uniform),
                    ),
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
            (layouts, pipeline)
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let [size, plain] = [(), ()].map(|()| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("screen"),
                size: SCREEN_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let mut data = [0u32; SCREEN_BYTES as usize / 4];
        data[..2].copy_from_slice(&[target.width, target.height].map(|v| (v as f32).to_bits()));
        data[2] = u32::from(self.look.dark);
        for b in [&size, &plain] {
            target.queue.write_buffer(b, 0, bytemuck::cast_slice(&data));
        }
        self.plain = Some((plain, None));
        let mut quads = Growing::new(d, "quads");
        quads.reserve(target, 4096 * 32);
        self.quads = Some(quads);
        self.sink = Some(Resident::sink(&target.device));
        self.composite = Some((pipeline, layouts[1].clone(), size));
        self.fader = Some(Fader::new(target, &layouts[0], kit));
        self.warper = Some(Warper::new(target, &layouts[0], kit));
        self.wiper = Some(Wiper::new(target, kit));
        self.cover = Some(Wiper::cover(target, kit));
        self.page_layout = Some((layouts[0].clone(), sampler));
        self.grow();
        Ok(())
    }

    /// How many bytes tiles may take from now on. They only take what they need.
    pub fn limit_tiles(&mut self, bytes: u64) {
        self.slots = (bytes / self.tile_bytes()) as u32;
    }

    fn tile_bytes(&self) -> u64 {
        u64::from(self.tile).pow(2) * 4
    }

    /// Memory for some more tiles. False if there may be no more.
    fn grow(&mut self) -> bool {
        let first = self.pages.len() as u32 * PAGE_LAYERS;
        let count = self.slots.saturating_sub(first).min(PAGE_LAYERS);
        let (Some(gpu), Some((layout, sampler))) = (&self.lod.gpu, &self.page_layout) else {
            return false;
        };
        if count == 0 {
            return false;
        }
        let target = &gpu.target;
        let page = Page::new(target, layout, sampler, [self.tile, self.tile, count]);
        self.pages.push(page);
        self.free.extend(first..first + count);
        true
    }

    /// How long which tiles are kept. Of the coarser scales, the last one that was seen in each factor of four stands
    /// in for the others.
    fn terms(&self) -> Terms {
        let mut last: HashMap<(u32, u64), Instant> = HashMap::new();
        for (k, t) in &self.tiles {
            let seen = last.entry((k.world, k.scale)).or_insert(t.seen);
            *seen = t.seen.max(*seen);
        }
        let mut best: HashMap<i64, (Instant, (u32, u64))> = HashMap::new();
        for (of, seen) in last {
            let scale = f64::from_bits(of.1) / self.worlds.to_here(of.0 as usize).scale;
            if scale < self.raster {
                let step = ((self.raster / scale).log2() / 2.0) as i64;
                let one = best.entry(step).or_insert((seen, of));
                *one = (*one).max((seen, of));
            }
        }
        Terms {
            now: self.now,
            shown: (self.worlds.here as u32, self.raster.to_bits()),
            coarser: best.into_values().map(|b| b.1).collect(),
            haste: self.haste,
        }
    }

    /// Forgets tiles nobody has looked at for long.
    fn sweep(&mut self) {
        self.swept = self.now;
        let (terms, frame) = (self.terms(), self.frame);
        let old = |k: &Key, t: &Tile| t.used < frame && terms.left(k, t).is_zero();
        let mut gone: Vec<Key> = (self.tiles.iter())
            .filter(|(k, t)| old(k, t))
            .map(|(k, _)| *k)
            .collect();
        let empty = self.tiles.iter().filter(|(_, t)| t.slot.is_none());
        let mut empty: Vec<(u64, Key)> = empty.map(|(k, t)| (t.used, *k)).collect();
        if empty.len() > MOST_EMPTY {
            empty.sort_unstable_by_key(|e| e.0);
            empty.truncate(empty.len() - MOST_EMPTY / 2);
            gone.extend(empty.iter().filter(|e| e.0 < frame).map(|e| e.1));
        }
        gone.iter().for_each(|k| self.forget(k));
    }

    fn forget(&mut self, k: &Key) {
        if let Some(t) = self.tiles.remove(k) {
            self.free.extend(t.slot);
        }
    }

    /// The last page can go: there is room for its tiles in the others.
    fn has_page_too_many(&self) -> bool {
        let last = self.pages.last().filter(|_| self.pages.len() > 1);
        last.is_some_and(|p| self.free.len() >= p.layers.len() + SPARE_SLOTS)
    }

    /// Gives pages back that are not needed.
    fn shrink(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let mut moves = 0;
        while moves < MOVES && self.has_page_too_many() {
            let first = (self.pages.len() as u32 - 1) * PAGE_LAYERS;
            self.free.split_off(&first);
            let held = self.held.iter_mut().flat_map(HashMap::values_mut);
            let slots = self.tiles.values_mut().chain(held);
            let slots = slots.filter_map(|t| t.slot.as_mut());
            let slots = slots.chain(self.work.as_mut().map(|w| &mut w.slot));
            for slot in slots.filter(|s| **s >= first) {
                let to = self.free.pop_first().expect("there is room");
                let place = |slot: u32| wgpu::TexelCopyTextureInfo {
                    texture: &self.pages[(slot / PAGE_LAYERS) as usize].texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: slot % PAGE_LAYERS,
                    },
                    aspect: wgpu::TextureAspect::All,
                };
                let size = wgpu::Extent3d {
                    width: self.tile,
                    height: self.tile,
                    depth_or_array_layers: 1,
                };
                encoder.copy_texture_to_texture(place(*slot), place(to), size);
                *slot = to;
                moves += 1;
            }
            self.pages.pop();
        }
    }

    /// After so long without a frame, one more would give memory back. None: there is nothing to give back.
    pub fn tidies_in(&self) -> Option<Duration> {
        if self.has_page_too_many() {
            return Some(Duration::from_millis(50));
        }
        if self.pages.len() < 2 {
            return None;
        }
        // What is seen stays, and what waits around it.
        let near: HashSet<Key> = self.covering(self.shown_center, 1).into_iter().collect();
        let terms = self.terms();
        (self.tiles.iter())
            .filter(|(k, t)| t.slot.is_some() && !near.contains(k))
            .map(|(k, t)| terms.left(k, t))
            .min()
            // Some more come with it.
            .map(|d| d + SWEEP_EVERY * 5)
    }

    pub fn load(&mut self, strokes: &[Stroke]) {
        self.sketch.whole = None;
        self.lod.load(strokes, Mode::Retained);
        self.worlds = Worlds::new(strokes);
        self.selection = None;
        self.dropping = None;
        (self.fade, self.warp) = (None, None);
        self.live.clear();
        self.guests.clear();
        self.carried.clear();
        self.bake.clear();
        self.clear_cache();
    }

    /// Forgets all tiles.
    pub fn clear_cache(&mut self) {
        self.tiles.clear();
        self.show_selection();
        self.held = None;
        self.frozen = None;
        self.work = None;
        self.free = (0..self.held_slots()).collect();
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
                world: self.worlds.here as u32,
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
        self.worlds.here_mut().query(&around, &mut strokes);
        (around, strokes)
    }

    fn held_slots(&self) -> u32 {
        self.pages.iter().map(|p| p.layers.len() as u32).sum()
    }

    /// A place that is free, or that of a tile nobody needs any more, or one in new memory, or else that of the
    /// tile that was not used for the longest time.
    fn take_slot(&mut self) -> Option<u32> {
        if let Some(s) = self.free.pop_first() {
            return Some(s);
        }
        let terms = match self.terms.take() {
            Some(t) if t.now == self.now => t,
            _ => self.terms(),
        };
        let victim = (self.tiles.iter())
            .filter(|(_, t)| t.slot.is_some() && t.used < self.frame)
            .map(|(k, t)| (!terms.left(k, t).is_zero(), t.rested, t.used, *k))
            .min_by_key(|v| (v.0, v.1, v.2));
        self.terms = Some(terms);
        if victim.is_none_or(|v| v.0) && self.grow() {
            return self.free.pop_first();
        }
        self.tiles.remove(&victim?.3)?.slot
    }

    /// Calls `f` for the places of tiles that a box touches, at each scale, once each. Where there
    /// are fewer cached tiles than places, only those: a large stroke seen from very close touches
    /// billions of places.
    fn touching(&self, b: &[f32; 4], scales: &[u64], mut f: impl FnMut(Key)) {
        let cached = || {
            let held = self.held.iter().flat_map(|h| h.keys());
            let work = self.work.iter().map(|w| &w.key);
            self.tiles.keys().chain(held).chain(work)
        };
        let world = self.worlds.here as u32;
        let count = self.tiles.len() + self.held.as_ref().map_or(0, |h| h.len()) + 1;
        for &scale in scales {
            // One pixel more for anti-aliasing.
            let (s, t) = (f64::from_bits(scale), f64::from(self.tile));
            let cell = |v: f32, d: f64| ((f64::from(v) * s + d) / t).floor() as i32;
            let xs = cell(b[0], -1.0)..=cell(b[2], 1.0);
            let ys = cell(b[1], -1.0)..=cell(b[3], 1.0);
            if places([&xs, &ys]) <= count as u64 {
                for y in ys {
                    for x in xs.clone() {
                        f(Key { world, scale, x, y });
                    }
                }
            } else {
                let keys: HashSet<Key> = cached()
                    .filter(|k| {
                        k.world == world
                            && k.scale == scale
                            && xs.contains(&k.x)
                            && ys.contains(&k.y)
                    })
                    .copied()
                    .collect();
                keys.into_iter().for_each(&mut f);
            }
        }
    }

    fn scales(&self) -> Vec<u64> {
        let here = self.worlds.here as u32;
        let held = self.held.iter().flat_map(|h| h.keys());
        let own = self.tiles.keys().chain(held).filter(|k| k.world == here);
        let mut s: BTreeSet<u64> = own.map(|k| k.scale).collect();
        s.extend(self.work.as_ref().map(|w| w.key.scale));
        s.into_iter().collect()
    }

    /// Marks the tiles below these boxes as outdated.
    fn invalidate(&mut self, boxes: &[[f32; 4]]) {
        self.sketch.whole = None;
        self.asked.clear();
        let scales = self.scales();
        let mut keys: fast::Set<Key> = fast::Set::default();
        let mut last = None;
        for b in boxes {
            self.touching(b, &scales, |k| {
                // Letters beside each other are in the same tile.
                if last.replace(k) != Some(k) {
                    keys.insert(k);
                }
            });
        }
        for k in keys {
            if let Some(w) = self.work.take_if(|w| w.key == k) {
                self.free.insert(w.slot);
            }
            if let Some(t) = self.held.as_mut().and_then(|h| h.remove(&k)) {
                self.free.extend(t.slot);
            }
            if k.scale == self.raster.to_bits() {
                if let Some(t) = self.tiles.get_mut(&k) {
                    t.dirty = true;
                }
            } else if let Some(t) = self.tiles.remove(&k) {
                self.free.extend(t.slot);
            }
        }
    }

    pub fn delete(&mut self, ids: &[u32]) {
        self.finish_drop();
        let mut boxes = self.worlds.remove(ids);
        // What was covered by them.
        let news = self.worlds.update(self.worlds.here, &mut self.lod);
        boxes.extend(&news.changed);
        // One that was drawn a moment ago may still wait to be drawn onto the tiles.
        let here = self.worlds.here();
        self.bake.retain(|&i| here.shows(i));
        self.bake.extend(news.added);
        self.invalidate(&boxes);
    }

    /// Deletes strokes while a sweep goes on. Unlike with `replace`, every tile changes as soon as it
    /// is ready, and one that is being rendered goes on: otherwise a sweep that comes back in every
    /// frame would show nothing before its end.
    /// `new`: what is left of them.
    pub fn erase(&mut self, keys: &[u64], new: &[Drawn]) -> anyhow::Result<()> {
        self.finish_drop();
        self.unpick();
        self.release();
        self.take_in(keys, new)
    }

    /// Whether a new picture is on its way that is only shown once it is complete. What comes now with `take_in`
    /// makes it wait longer.
    pub fn gathers(&self) -> bool {
        self.held.is_some() || self.dropping.is_some()
    }

    /// Changes of somebody else. What is live or picked stays as it is, so it must not be among them. Every tile
    /// changes as soon as it is ready.
    pub fn take_in(&mut self, keys: &[u64], new: &[Drawn]) -> anyhow::Result<()> {
        let ids: Vec<u32> = keys.iter().filter_map(|&k| self.worlds.id(k)).collect();
        let news = self.worlds.replace(&ids, new, &mut self.lod)?;
        let boxes = news.changed;
        let here = self.worlds.here();
        self.bake.retain(|&i| here.shows(i));
        self.bake.extend(&news.added);
        let mut work = self.work.take();
        if let Some(w) = &mut work {
            w.strokes.extend(&news.added);
            let mut hit = false;
            for b in &boxes {
                self.touching(b, &[w.key.scale], |k| hit |= k == w.key);
            }
            w.outdated |= hit;
        }
        self.invalidate(&boxes);
        self.work = work;
        Ok(())
    }

    /// Shows a stroke that is still growing. Of its points, the first `unchanged` are the same as
    /// in the last call.
    pub fn draw_live(&mut self, stroke: &Stroke, unchanged: usize) {
        let zoom = if self.last_zoom > 0.0 {
            self.last_zoom
        } else {
            1.0
        };
        self.live = self.lod.live(stroke, unchanged, zoom);
        self.rest = 0;
    }

    /// Shows what others are drawing, on top of the drawing and below what is live here. In every frame: they are
    /// gone if they are not among these. They do not keep the view from going to another world.
    pub fn draw_guests(&mut self, all: &[Growth]) {
        let zoom = if self.last_zoom > 0.0 {
            self.last_zoom
        } else {
            1.0
        };
        let mut old = std::mem::take(&mut self.guests);
        old.retain(|g| all.iter().any(|a| a.name == g.name));
        for a in all.iter().filter(|a| a.stroke.points.len() > 1) {
            let at = old.iter().position(|g| g.name == a.name);
            let mut g = at.map_or_else(|| Guest::new(a.name), |i| old.swap_remove(i));
            let here = self.worlds.here().place.clone();
            let same = g.seen_from.as_ref() == Some(&here) && g.of.as_ref() == Some(a.place);
            let n = a.stroke.points.len();
            let fresh = !same || g.places.iter().any(|p| self.lod.is_stale(*p, zoom));
            if !fresh && a.unchanged == n && g.points == n {
                self.guests.push(g);
                continue;
            }
            let pieces = if *a.place == here {
                Vec::new()
            } else {
                let map = a.place.to(&here);
                let mut all = derive(a.stroke, &map, here.reach()).0;
                // So near that the line is an area, nobody sees yet that it grows.
                all.retain(|s| {
                    s.extra().part.is_none()
                        && s.points.len() > 1
                        && s.width > 0.0
                        && s.points.iter().flatten().all(|v| v.is_finite())
                });
                all
            };
            let whole = *a.place == here;
            let count = if whole { 1 } else { pieces.len() };
            g.places.truncate(count);
            let taken = |p: &usize| {
                let mut all = self.guests.iter().chain(&old).flat_map(|g| &g.places);
                all.any(|q| q == p)
            };
            let free = (1..=GUESTS).filter(|p| !taken(p) && !g.places.contains(p));
            let free: Vec<usize> = free.take(count - g.places.len()).collect();
            let known = if fresh || g.places.is_empty() {
                0
            } else {
                a.unchanged.min(g.points)
            };
            g.places.extend(free);
            g.groups.clear();
            for (i, p) in g.places.iter().enumerate() {
                let (s, unchanged) = if whole {
                    (a.stroke, known)
                } else {
                    (&pieces[i], 0)
                };
                g.groups.extend(self.lod.live_in(*p, s, unchanged, zoom));
            }
            (g.points, g.seen_from, g.of) = (n, Some(here), Some(a.place.clone()));
            self.guests.push(g);
        }
    }

    /// Everything that was changed can be seen where one looks, or is there with the next frame.
    pub fn is_current(&self) -> bool {
        self.last_zoom > 0.0
            && self.raster > 0.0
            && self.held.is_none()
            && self
                .covering(self.shown_center, 0)
                .iter()
                .all(|k| !self.outdated(k))
    }

    /// The same for a stroke of any world. `view`: the middle of what is seen, and how far one can
    /// see from there. A curve that is far larger than that would have more points than there is
    /// room for, so only what is near is drawn.
    pub fn draw_held(&mut self, stroke: &Stroke, place: &Place, view: ([f64; 2], f64)) {
        let mut map = place.to(self.place());
        if map.scale <= 1.0 {
            // It fits into this world.
            self.above.clear();
            match &derive(stroke, &map, self.place().reach()).0[..] {
                [one] => self.draw_live(one, 0),
                _ => self.live.clear(),
            }
            return;
        }
        let (center, reach) = view;
        map.offset = [0, 1].map(|i| map.offset[i] - center[i]);
        let tolerance = self.lod.tolerance(self.last_zoom);
        let pieces = if stroke.is_dashed() {
            let all = stroke.dashes();
            all.iter().flat_map(|s| derive(s, &map, reach).0).collect()
        } else {
            derive(stroke, &map, reach).0
        };
        let is_halo = |s: &&Stroke| s.extra().part == Some(Part::Halo);
        let halos = pieces.iter().filter(is_halo).count();
        let area = pieces.iter().find_map(|s| {
            let Some(Part::Area(a)) = &s.extra().part else {
                return None;
            };
            let back = Map {
                scale: 1.0,
                offset: center,
            };
            // Nothing is farther away than that already.
            let mut s = s.clone();
            let far = reach * 4.0 + center[0].abs() + center[1].abs();
            s.set_extra(|e| e.part = Some(Part::Area(a.seen(&back, far).into())));
            for p in &mut s.points {
                *p = back.at(p.map(f64::from)).map(|v| v as f32);
            }
            Some(s)
        });
        let lines = pieces
            .iter()
            .filter(|s| s.points.len() > 1 && s.width > 0.0);
        let lines = lines.map(|s| {
            let (mut path, mut share) = (Vec::new(), 0.0);
            curve::flatten(s, tolerance, |p, w| {
                path.push(p);
                share += w;
            });
            // So near nobody sees that the width changes on the way.
            let width = f64::from(s.width) * share / path.len() as f64;
            Lines {
                runs: near(&path, width / 2.0 * f64::from(s.spread()), reach)
                    .into_iter()
                    .map(|run| {
                        run.iter()
                            .map(|p| [0, 1].map(|i| p[i] + center[i]))
                            .collect()
                    })
                    .collect(),
                width,
                color: s.color,
            }
        });
        let lines: Vec<Lines> = lines.collect();
        self.live.clear();
        let lines: Vec<&Lines> = lines.iter().collect();
        self.above = self.lod.above(&[], area.as_ref(), halos, &lines);
        (self.own_above, self.live_above) = (0, true);
    }

    /// Takes the live stroke away again.
    pub fn cancel_live(&mut self) {
        self.live.clear();
        self.rest = 0;
    }

    /// Turns the live stroke into a finished one, drawn onto the tiles it touches.
    /// Returns its key, which stays the same as long as the document is loaded.
    pub fn finish_live(&mut self, stroke: Stroke) -> anyhow::Result<u64> {
        let b = cull::bbox(&stroke);
        if !self
            .worlds
            .here()
            .is_top(self.lod.items.len() as u32, self.rank)
        {
            // It belongs below others, so the tiles have to be drawn again.
            self.freeze_with_live();
        }
        let id = self.lod.add(stroke)?;
        if self.worlds.add(id, b, self.rank) {
            if let Some(w) = &mut self.work {
                w.strokes.push(id);
            }
            self.asked.clear();
            self.bake.push(id);
            self.landed.push(id);
        } else {
            self.invalidate(&[b]);
        }
        self.live.clear();
        Ok(self.worlds.key(id))
    }

    /// The same with a place in the order of its own.
    pub fn finish_live_at(&mut self, stroke: Stroke, key: u64) -> anyhow::Result<()> {
        self.finish_drop();
        self.freeze_with_live();
        let new = Drawn::new(self.place().clone(), stroke).with_key(key);
        self.live.clear();
        self.replace(&[], &[new])
    }

    /// The live stroke becomes this one, which can belong to another depth.
    pub fn finish_live_as(&mut self, new: &Drawn) -> anyhow::Result<()> {
        self.finish_drop();
        self.freeze_with_live();
        self.live.clear();
        self.replace(&[], std::slice::from_ref(new))
    }

    /// Keeps the picture with the live stroke on top until the new one is ready.
    fn freeze_with_live(&mut self) {
        let camera = LodCamera {
            center: self.shown_center,
            linear: [self.last_zoom, 0.0, 0.0, self.last_zoom],
            size: self.size(),
            paper: self.paper(),
        };
        self.lod.write_camera(0, &camera);
        self.freeze_as(None, true);
    }

    /// New strokes go on top of this layer.
    pub fn use_layer(&mut self, rank: u8) {
        self.rank = rank;
    }

    /// Keys that put `count` strokes in front of or behind the rest of a layer, in ascending order.
    /// They are for the next call of `replace`.
    pub fn keys_at_end(&mut self, count: usize, rank: u8, front: bool) -> Vec<u64> {
        if front {
            let first = self.lod.items.len() as u32;
            let ids = first..first + count as u32;
            return ids.map(|i| Worlds::front(i, rank)).collect();
        }
        self.worlds.back(count, rank).collect()
    }

    /// Keys for pieces of a stroke, which take its place in the order.
    pub fn keys_of_pieces(&mut self, key: u64, count: usize) -> Vec<u64> {
        self.worlds.cut(key, count).collect()
    }

    /// Deletes the strokes with the keys `old` and adds others: changed ones, or some that were
    /// deleted before. Each gets the place in the draw order that its key had. Ends a selection.
    pub fn replace(&mut self, old: &[u64], new: &[Drawn]) -> anyhow::Result<()> {
        self.finish_drop();
        let old: Vec<u32> = old.iter().filter_map(|&k| self.worlds.id(k)).collect();
        match self.selection.take() {
            Some(s) => {
                if s.shown {
                    self.freeze(Some(&s));
                }
                // What was only hidden is there again, but for what goes now.
                let mut gone = Bits::default();
                old.iter().for_each(|&i| {
                    gone.insert(i);
                });
                let stays = |h: &&(u32, [f32; 4])| {
                    let source = self.worlds.hidden_source(h.0);
                    source.is_none_or(|s| !gone.has(s))
                };
                let also = s.hidden.get(s.ids.len()..).unwrap_or_default();
                let also: Vec<_> = also.iter().filter(stays).copied().collect();
                self.worlds.show(&also);
                self.invalidate(&also.iter().map(|h| h.1).collect::<Vec<_>>());
            }
            // What changes together appears together.
            None if old.len() + new.len() > 1 => self.freeze(None),
            None => {}
        }
        let news = self.worlds.replace(&old, new, &mut self.lod)?;
        if let Some(w) = &mut self.work {
            w.strokes.extend(&news.added);
        }
        let here = self.worlds.here();
        self.bake.retain(|&i| here.shows(i));
        self.invalidate(&news.changed);
        self.bake.extend(news.added);
        Ok(())
    }

    /// Gets strokes ready that `replace` will bring soon, so that this takes less of a frame. Nothing of them is shown or in
    /// the document before that, and if it never comes, they are as if somebody had deleted them.
    pub fn make_ready(&mut self, new: &[Drawn]) -> anyhow::Result<()> {
        self.finish_drop();
        self.worlds.make_ready(new, &mut self.lod)
    }

    /// Frees the images of deleted strokes. Of those that somebody still has, as for an undo, they
    /// stay.
    pub fn drop_images(&mut self) {
        self.worlds.drop_images(&mut self.lod);
    }

    /// The key of a stroke by its number.
    pub fn key_of(&self, id: u32) -> u64 {
        self.worlds.key(id)
    }

    /// The stroke with this key, unless it is deleted.
    pub fn drawn(&self, key: u64) -> Option<Drawn> {
        self.worlds.id(key).map(|i| self.drawn_as(i))
    }

    fn drawn_as(&self, id: u32) -> Drawn {
        Drawn {
            place: self.worlds.place(self.worlds.home(id)).clone(),
            key: self.worlds.key(id),
            item: self.lod.items[id as usize].clone(),
        }
    }

    /// Everything that was drawn, bottom first. Cheap: the points are shared.
    pub fn document(&mut self) -> Vec<Drawn> {
        self.finish_drop();
        let ids = self.worlds.document();
        ids.into_iter().map(|i| self.drawn_as(i)).collect()
    }

    /// What is shown in a box, bottom first, with the keys of the strokes. One from another depth
    /// can consist of several parts, and only of what is near.
    pub fn look(&mut self, view: &[f64; 4]) -> Vec<(u64, &Stroke)> {
        let mut ids = Vec::new();
        self.query(view, &mut ids);
        // Nobody means the light around a line, or finds what is inside of it as a line.
        ids.retain(|&i| self.lod.briefs[i as usize].part == Shows::Line);
        let stroke = |i: u32| (self.worlds.key(i), &self.lod.items[i as usize].stroke);
        ids.into_iter().map(stroke).collect()
    }

    /// The keys of the strokes that are filled at this place, bottom first.
    pub fn filled_at(&mut self, p: [f64; 2]) -> Vec<u64> {
        let mut ids = Vec::new();
        self.query(&[p[0], p[1], p[0], p[1]], &mut ids);
        ids.retain(|&i| {
            let b = &self.lod.briefs[i as usize];
            b.filled || b.part == Shows::Area
        });
        let mut keys: Vec<u64> = ids.iter().map(|&i| self.worlds.key(i)).collect();
        keys.dedup();
        keys.retain(|&k| {
            self.drawn(k).is_some_and(|d| {
                let at = self.place().to(&d.place).at(p);
                area::holds(d.stroke(), at)
            })
        });
        keys
    }

    /// The box around what these strokes show here.
    pub fn bounds(&self, keys: &[u64]) -> Option<[f64; 4]> {
        let here = self.worlds.here();
        let ids: Vec<u32> = keys.iter().filter_map(|&k| self.worlds.id(k)).collect();
        // What somebody else holds is still there for the document.
        let held = self.carried.iter().filter(|c| !c.back);
        let held = held.flat_map(|c| &c.held.hidden);
        let mut held: Vec<_> = held
            .filter_map(|&(i, b)| Some((self.worlds.hidden_source(i)?, b)))
            .collect();
        if !held.is_empty() {
            let ids: HashSet<u32> = ids.iter().copied().collect();
            held.retain(|h| ids.contains(&h.0));
        }
        ids.iter()
            .flat_map(|&i| here.parts(i))
            .map(|i| here.bbox(i))
            .chain(held.into_iter().map(|h| h.1))
            .map(|b| b.map(f64::from))
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
    }

    /// The middle and half the size of the box around these strokes that is turned by `angle`.
    pub fn box_around(&self, keys: &[u64], angle: f64) -> Option<[[f64; 2]; 2]> {
        let b = self.bounds(keys)?;
        let pivot = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        if angle == 0.0 {
            return Some([pivot, [(b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0]]);
        }
        let turned = |angle: f64| Motion {
            pivot: [0.0; 2],
            rotation: angle,
            scale: 1.0,
            shift: [0.0; 2],
        };
        // Turned back around the middle, where the numbers are small.
        let back = turned(-angle);
        let here = self.worlds.here();
        let ids = keys.iter().filter_map(|&k| self.worlds.id(k));
        let items = ids.flat_map(|i| here.parts(i));
        let items: Vec<_> = items.map(|i| &self.lod.items[i as usize].stroke).collect();
        let boxes = crate::lod::in_parallel(items, |s| {
            let mut s = s.clone();
            for p in &mut s.points {
                let v = [0, 1].map(|i| f64::from(p[i]) - pivot[i]);
                *p = back.turn(v).map(|v| v as f32);
            }
            for h in &mut s.handles {
                let [a, b, c, d] = h.map(f64::from);
                let (from, to) = (back.turn([a, b]), back.turn([c, d]));
                *h = [from[0], from[1], to[0], to[1]].map(|v| v as f32);
            }
            cull::bbox(&s).map(f64::from)
        });
        let b = boxes.into_iter().reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        let middle = turned(angle).turn([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
        Some([
            [0, 1].map(|i| pivot[i] + middle[i]),
            [(b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0],
        ])
    }

    /// Like `select`, for strokes from any depth, and the document stays as it is: `unpick` puts
    /// them back, `replace` with what `moved` returns drops them. `also`: hidden as long, but not shown
    /// moving. Whoever asks for that shows them with `above_with`.
    pub fn pick(&mut self, keys: &[u64], also: &[u64], pivot: [f64; 2]) {
        self.finish_drop();
        self.unpick();
        // What the person here takes is theirs.
        self.keep_carries(&[]);
        self.freeze(None);
        let sources =
            |keys: &[u64]| -> Vec<u32> { keys.iter().filter_map(|&k| self.worlds.id(k)).collect() };
        let (moving, also) = (sources(keys), sources(also));
        let mut hidden = self.worlds.hide(&moving);
        let ids = hidden.iter().map(|h| h.0).collect();
        hidden.extend(self.worlds.hide(&also));
        let here = self.worlds.here();
        self.bake.retain(|&i| here.shows(i));
        self.invalidate(&hidden.iter().map(|h| h.1).collect::<Vec<_>>());
        self.selection = Some(Selection {
            ids,
            hidden,
            pivot,
            rotation: 0.0,
            scale: 1.0,
            shift: [0.0; 2],
            shown: self.held.is_none(),
            cost: None,
        });
    }

    /// Shows strokes as somebody else holds them, in every frame. The document stays as it is. `also`: these are only
    /// hidden, and there may be more of them later. False: they are still where they were, because the picture without
    /// them is not ready.
    pub fn carry(&mut self, name: u64, keys: &[u64], also: &[u64], m: &Motion) -> bool {
        let mut at = self.carried.iter().position(|c| c.name == name);
        let removals = self.worlds.removals();
        if let Some(c) = at.map(|i| &mut self.carried[i])
            && !c.back
            && c.removals != removals
        {
            c.removals = removals;
            let is_there = |h: &(u32, [f32; 4])| self.worlds.hidden_source(h.0).is_some();
            if !c.held.hidden.iter().all(is_there) {
                // Somebody has changed something of it. It is taken anew.
                self.put_back(name);
                self.carried.retain(|c| c.name != name);
                at = None;
            }
        }
        let count = keys.len() + also.len();
        if at.is_none_or(|i| self.carried[i].count != count) {
            if self.dropping.is_some() || at.is_none() && self.carried.len() == CARRIES {
                return false;
            }
            let sources = |keys: &[u64]| -> Vec<u32> {
                keys.iter().filter_map(|&k| self.worlds.id(k)).collect()
            };
            let (moving, also) = (sources(keys), sources(also));
            let mut hidden = Vec::new();
            if at.is_none() {
                self.freeze(None);
                hidden = self.worlds.hide(&moving);
            }
            let ids: Vec<u32> = hidden.iter().map(|h| h.0).collect();
            hidden.extend(self.worlds.hide(&also));
            let here = self.worlds.here();
            self.bake.retain(|&i| here.shows(i));
            self.invalidate(&hidden.iter().map(|h| h.1).collect::<Vec<_>>());
            if let Some(i) = at {
                let c = &mut self.carried[i];
                c.held.hidden.extend(hidden);
                c.count = count;
            } else {
                self.carried.push(Carried {
                    name,
                    count,
                    held: Selection {
                        ids,
                        hidden,
                        pivot: m.pivot,
                        rotation: 0.0,
                        scale: 1.0,
                        shift: [0.0; 2],
                        shown: self.held.is_none(),
                        cost: None,
                    },
                    back: false,
                    removals: self.worlds.removals(),
                });
            }
        }
        let c = self.carried.iter_mut().find(|c| c.name == name);
        let Some(s) = c.map(|c| &mut c.held) else {
            return false;
        };
        (s.pivot, s.rotation, s.scale, s.shift) = (m.pivot, m.rotation, m.scale, m.shift);
        s.shown
    }

    /// Whether somebody holds something here under this name.
    pub fn carries(&self, name: u64) -> bool {
        self.carried.iter().any(|c| c.name == name)
    }

    /// It was let go: the tiles show all of it that is still in the document. What `carry` has shown stays on top
    /// until `keep_carries` lets it go. That is for when `is_current` says that nobody sees the difference.
    pub fn put_back(&mut self, name: u64) {
        let c = self.carried.iter_mut().find(|c| c.name == name && !c.back);
        let Some(c) = c else { return };
        c.back = true;
        let boxes = self.worlds.show_again(&c.held.hidden);
        self.invalidate(&boxes);
    }

    /// Lets go of all others.
    pub fn keep_carries(&mut self, names: &[u64]) {
        let gone = |c: &Carried| !names.contains(&c.name);
        let gone: Vec<u64> = (self.carried.iter())
            .filter(|c| gone(c))
            .map(|c| c.name)
            .collect();
        gone.iter().for_each(|&n| self.put_back(n));
        self.carried.retain(|c| !gone.contains(&c.name));
    }

    pub fn unpick(&mut self) {
        if let Some(s) = self.selection.take() {
            if s.shown {
                self.freeze(Some(&s));
            }
            self.worlds.show(&s.hidden);
            self.invalidate(&s.hidden.iter().map(|h| h.1).collect::<Vec<_>>());
        }
    }

    /// These strokes after a motion here, each still at its own depth.
    pub fn moved(&self, keys: &[u64], m: &Motion) -> Vec<Drawn> {
        self.moving(keys, m).done()
    }

    /// The same, to be done somewhere else.
    pub fn moving(&self, keys: &[u64], m: &Motion) -> Moving {
        let mut maps = HashMap::new();
        let mut found = Vec::new();
        for d in keys.iter().filter_map(|&k| self.drawn(k)) {
            let home = self.worlds.home(self.worlds.id(d.key).expect("just found"));
            // The same shift for all from one world. A power of two times what it is here, so
            // that details keep their places to each other however deep they are.
            let shift = *maps.entry(home).or_insert_with(|| {
                let map = self.worlds.to_here(home);
                let o = [0, 1].map(|i| map.offset[i] - m.pivot[i]);
                let to = m.turn(o);
                [0, 1].map(|i| (to[i] - o[i] + m.shift[i]) / map.scale)
            });
            found.push((d, shift));
        }
        let deepest = found.iter().map(|(d, _)| d.place.depth).max();
        Moving {
            found,
            motion: *m,
            deepest,
        }
    }

    /// Strokes after a shift, given in the coordinates of `at`, each still at its own depth.
    pub fn shifted(strokes: &[Drawn], by: [f64; 2], at: &Place) -> Vec<Drawn> {
        let m = Motion {
            pivot: [0.0; 2],
            rotation: 0.0,
            scale: 1.0,
            shift: by,
        };
        Self::after(strokes, &m, at)
    }

    /// The same after any motion.
    pub fn after(strokes: &[Drawn], m: &Motion, at: &Place) -> Vec<Drawn> {
        let deepest = strokes.iter().map(|d| d.place.depth).max();
        let one = |d: &Drawn| {
            // Its world goes along with it, and it stays in a world of the same depth.
            let map = d.place.to(at);
            let to = m.at(map.offset);
            let shift = [0, 1].map(|i| (to[i] - map.offset[i]) / map.scale);
            let tidy = Some(d.place.depth) == deepest;
            d.moved(d.place.clone(), m, shift, tidy)
        };
        strokes.iter().map(one).collect()
    }

    /// Remembers strokes, to put them somewhere else with `paste`. `zoom`: how large they are seen.
    pub fn copy(&self, keys: &[u64], zoom: f64) -> Option<Clip> {
        let [middle, _] = self.box_around(keys, 0.0)?;
        let mut strokes: Vec<Drawn> = keys.iter().filter_map(|&k| self.drawn(k)).collect();
        strokes.sort_by_key(|d| d.key);
        Some(Clip {
            strokes,
            at: self.place().clone(),
            middle,
            zoom,
        })
    }

    /// Adds copies above everything else, as large on the screen as they were, with their middle
    /// at `to`. It does not matter at which depth or in which document they were copied.
    /// `f` gets them before they are added.
    pub fn paste(
        &mut self,
        clip: &Clip,
        to: [f64; 2],
        zoom: f64,
        f: impl FnOnce(&mut [Drawn]),
    ) -> anyhow::Result<Vec<Drawn>> {
        self.finish_drop();
        let here = self.place().clone();
        let size = clip.zoom / zoom;
        // The depth takes up the powers of `STEP`, so that coordinates stay as large as they were.
        let (mut scale, mut deeper) = (size, here.depth - clip.at.depth);
        while scale > 32.0 {
            (scale, deeper) = (scale / deep::STEP, deeper - 1);
        }
        while scale < 1.0 / 32.0 {
            (scale, deeper) = (scale * deep::STEP, deeper + 1);
        }
        let m = Motion {
            pivot: [0.0; 2],
            rotation: 0.0,
            scale,
            shift: [0.0; 2],
        };
        // The same new world for all from one world, so that they keep their places to each other.
        let mut places: HashMap<&Place, (Place, [f64; 2])> = HashMap::new();
        for d in &clip.strokes {
            places.entry(&d.place).or_insert_with(|| {
                let from = d.place.to(&clip.at).offset;
                let origin = [0, 1].map(|i| to[i] + (from[i] - clip.middle[i]) * size);
                here.lead(origin, d.place.depth + deeper)
            });
        }
        let deepest = clip.strokes.iter().map(|d| d.place.depth).max();
        let mut new = crate::lod::in_parallel(clip.strokes.iter().collect(), |d: &Drawn| {
            let (place, shift) = &places[&d.place];
            d.moved(place.clone(), &m, *shift, Some(d.place.depth) == deepest)
        });
        // A new stroke's key is its id.
        for (d, id) in new.iter_mut().zip(self.lod.items.len() as u32..) {
            d.key = Worlds::front(id, self.rank);
        }
        f(&mut new);
        self.replace(&[], &new)?;
        Ok(new)
    }

    /// Shows a line on top of everything that is not part of the drawing, such as a frame.
    pub fn overlay(&mut self, line: Option<&Stroke>) {
        self.above.clear();
        let zoom = if self.last_zoom > 0.0 {
            self.last_zoom
        } else {
            1.0
        };
        self.live = line.map_or_else(Vec::new, |s| self.lod.live(s, 0, zoom));
    }

    /// The same with any number of faces and lines, for a frame around something or a line that is
    /// not a part of the drawing.
    pub fn above(&mut self, faces: &[Face], lines: &[Lines]) {
        self.above_with(faces, lines, &[]);
    }

    /// The same with lines that are a part of the drawing, and only on their way.
    pub fn above_with(&mut self, faces: &[Face], lines: &[Lines], own: &[Lines]) {
        self.live.clear();
        let all: Vec<&Lines> = lines.iter().chain(own).collect();
        self.above = self.lod.above(faces, None, 0, &all);
        (self.own_above, self.live_above) = (own.len().min(self.above.len()), false);
    }

    /// Replaces the document. `strokes` are in draw order, and the view starts in the world `at`.
    pub fn open(&mut self, strokes: Vec<(Place, Stroke)>, at: &Place) -> anyhow::Result<()> {
        self.open_layers(strokes, at, |_| 0)
    }

    /// The same with the rank of the layer that a stroke is in, which only ascends.
    pub fn open_layers(
        &mut self,
        strokes: Vec<(Place, Stroke)>,
        at: &Place,
        rank: impl Fn(&Stroke) -> u8,
    ) -> anyhow::Result<()> {
        let root = Place::root();
        let mut runs: Vec<((Place, u8), Vec<Stroke>)> = Vec::new();
        for (place, s) in strokes {
            let at = (place, rank(&s));
            match runs.last_mut() {
                Some((p, run)) if *p == at => run.push(s),
                _ => runs.push((at, vec![s])),
            }
        }
        let mut runs = runs.into_iter().peekable();
        let first = runs.next_if(|(p, _)| *p == (root, 0));
        self.load(&first.map(|(_, s)| s).unwrap_or_default());
        // In the order they were drawn: a world then gets its copies of others in the right order.
        for ((place, rank), run) in runs {
            self.worlds.enter(&place, &mut self.lod);
            let boxes: Vec<_> = run.iter().map(cull::bbox).collect();
            for (id, b) in self.lod.add_all(run)?.zip(boxes) {
                self.worlds.add(id, b, rank);
            }
        }
        self.worlds.enter(at, &mut self.lod);
        Ok(())
    }

    /// Where the coordinates given to and returned by this renderer belong.
    pub fn place(&self) -> &Place {
        &self.worlds.here().place
    }

    /// Takes strokes out of the tiles and draws them on their own. That needs new tiles, and until
    /// they are ready the strokes stay visible in their old place. `selection_shown` tells when it
    /// happened; an outline can follow the pointer before that.
    ///
    /// Leaves out strokes that belong to another depth: only parts of them may be here, or they are
    /// too small to be placed exactly.
    pub fn select(&mut self, mut ids: Vec<u32>) {
        self.finish_drop();
        self.freeze(None);
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|&i| self.worlds.is_own(i));
        let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for &i in &ids {
            let b = self.worlds.here().bbox(i).map(f64::from);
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
            hidden: Vec::new(),
            pivot: [(all[0] + all[2]) / 2.0, (all[1] + all[3]) / 2.0],
            rotation: 0.0,
            scale: 1.0,
            shift: [0.0; 2],
            shown: self.held.is_none(),
            cost: None,
        });
    }

    /// Something is picked, whether it is shown on its own yet or not.
    pub fn is_picked(&self) -> bool {
        self.selection.is_some()
    }

    pub fn selection_shown(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.shown)
    }

    pub fn transform(&mut self, rotation: f64, scale: f64, shift: [f64; 2]) {
        if let Some(s) = &mut self.selection {
            (s.rotation, s.scale, s.shift) = (rotation, scale, shift);
        }
    }

    /// Applies the transform to the strokes. `raise` puts them on top of all others, otherwise they
    /// keep their place. Takes several frames, in which the picture stays as it is.
    pub fn drop_selection(&mut self, raise: bool) -> anyhow::Result<()> {
        let Some(sel) = self.selection.take() else {
            return Ok(());
        };
        if sel.ids.is_empty() {
            return Ok(());
        }
        let old: Vec<_> = sel
            .ids
            .iter()
            .map(|&i| self.lod.items[i as usize].clone())
            .collect();
        let (tell, made) = mpsc::channel();
        let (pivot, scale, shift) = (sel.pivot, sel.scale, sel.shift);
        let (sin, cos) = sel.rotation.sin_cos();
        std::thread::spawn(move || {
            // One thread is enough, and more would take time away from the frames.
            let moves = |s: &mut Stroke| {
                for p in &mut s.points {
                    let v = [0, 1].map(|k| (f64::from(p[k]) - pivot[k]) * scale);
                    *p = [
                        (v[0] * cos - v[1] * sin + pivot[0] + shift[0]) as f32,
                        (v[0] * sin + v[1] * cos + pivot[1] + shift[1]) as f32,
                    ];
                }
                for h in &mut s.handles {
                    let [a, b, c, d] = h.map(|v| f64::from(v) * scale);
                    let turn = |x: f64, y: f64| [x * cos - y * sin, x * sin + y * cos];
                    let (from, to) = (turn(a, b), turn(c, d));
                    *h = [from[0], from[1], to[0], to[1]].map(|v| v as f32);
                }
                s.width *= scale as f32;
            };
            let moved = old.iter().map(|item| item.moved(moves)).collect();
            // Nobody listens any more if another document was loaded.
            let _ = tell.send(moved);
        });
        self.dropping = Some(Dropping {
            ids: sel.ids.clone(),
            raise,
            made,
            items: None,
            boxes: Vec::with_capacity(sel.ids.len()),
            done: 0,
            styled: false,
        });
        // If the strokes are not on their own yet, the old picture stays as it is.
        if sel.shown {
            self.freeze(Some(&sel));
        }
        Ok(())
    }

    /// Keeps the current picture on the screen, with a selection on top, until everything that
    /// changes from now on can appear together.
    fn freeze(&mut self, on_top: Option<&Selection>) {
        self.freeze_as(on_top, false);
    }

    fn freeze_as(&mut self, on_top: Option<&Selection>, with_live: bool) {
        if !self.cached || self.last_zoom == 0.0 || self.raster == 0.0 {
            return;
        }
        if self.held.is_some() {
            return;
        }
        let (center, zoom, size) = (self.shown_center, self.last_zoom, self.size());
        let Some(page) = self.spare.take().or_else(|| self.page_like_screen()) else {
            return;
        };
        let (mut quads, mut runs) = (Vec::new(), Vec::new());
        let visible = self.covering(center, 0);
        let missing = visible.iter().any(|k| self.outdated(k));
        self.compose(center, zoom, &visible, missing, &mut quads, &mut runs);
        self.write_quads(&quads);
        let tile = self.paper();
        let selected = on_top.map(|s| {
            let z = zoom * s.scale;
            self.lod
                .write_camera(SELECTION_CAMERA, &s.camera(center, zoom, size, tile));
            self.lod.groups(level_for(z), z, &s.ids, &EVERYWHERE).0
        });
        let live = if with_live {
            Vec::new()
        } else {
            std::mem::take(&mut self.live)
        };
        let mut above = std::mem::take(&mut self.above);
        let own = if with_live && self.live_above {
            above.len()
        } else {
            self.own_above
        };
        if own > 0 && above.len() >= own {
            self.above = above.split_off(above.len() - own);
            self.lod.write_camera(
                0,
                &LodCamera {
                    center,
                    linear: [zoom, 0.0, 0.0, zoom],
                    size,
                    paper: tile,
                },
            );
        }
        let before = std::mem::replace(
            &mut self.shown,
            Shown {
                runs,
                direct: None,
                selected,
                carried: Vec::new(),
            },
        );
        // Where something looks like paper, see `Brief::pale`.
        let half = [0, 1].map(|i| size[i] / 2.0 / zoom);
        let view = [0, 1, 2, 3].map(|i| {
            let away = half[i % 2];
            center[i % 2] + if i < 2 { -away } else { away }
        });
        let mut there = Vec::new();
        self.worlds.here_mut().query(&view, &mut there);
        self.lod.write_camera(
            FROZEN_CAMERA,
            &LodCamera {
                center,
                linear: [zoom, 0.0, 0.0, zoom],
                size,
                paper: tile,
            },
        );
        let ink = self
            .lod
            .ink(level_for(zoom), zoom, &self.lod.pale(&there), &view);
        let over = self.live.iter().chain(&self.above);
        let over: Vec<Group> = over
            .flat_map(|g| LodRenderer::as_ink(std::slice::from_ref(g)))
            .collect();
        let selected_ink = on_top.map(|s| {
            let z = zoom * s.scale;
            self.lod
                .ink(level_for(z), z, &self.lod.pale(&s.ids), &EVERYWHERE)
        });
        let target = &self.lod.gpu.as_ref().expect("init").target;
        let mut encoder = target.device.create_command_encoder(&Default::default());
        let plain = self.plain.as_ref().and_then(|p| p.1.as_ref());
        {
            let mut pass = crate::begin_on(&mut encoder, &page.layers[0], tile.color(), None);
            self.paint_with(&mut pass, plain, false);
            self.lod.draw(&mut pass, FROZEN_CAMERA, &ink);
            self.lod.draw(&mut pass, 0, &over);
            if let Some(ink) = selected_ink {
                self.lod.draw(&mut pass, SELECTION_CAMERA, &ink);
            }
        }
        let commands = [self.lod.take_uploads(), Some(encoder.finish())];
        let target = &self.lod.gpu.as_ref().expect("init").target;
        target.queue.submit(commands.into_iter().flatten());
        self.shown = before;
        if !with_live {
            self.live = live;
        }
        above.append(&mut self.above);
        self.above = above;
        self.frozen = Some(Frozen {
            page,
            center,
            zoom,
            since: self.frame,
        });
        self.held = Some(HashMap::new());
    }

    /// The next change of the picture comes softly: until `fade_to` says otherwise, what is seen now
    /// stays on top of it. `over`: it goes from the upper left to the lower right corner of this box.
    pub fn soften(&mut self, over: Option<[f64; 4]>) {
        let Some(page) = self.as_seen(None) else {
            return;
        };
        self.fade = Some(Fade {
            page,
            center: self.shown_center,
            zoom: self.last_zoom,
            gone: 0.0,
            over,
        });
        self.complete = false;
    }

    /// A picture of the canvas as it is on the screen, on this page if there is one. None if nothing was shown yet.
    fn as_seen(&mut self, page: Option<Page>) -> Option<Page> {
        if !self.cached || self.last_zoom == 0.0 || self.raster == 0.0 {
            return None;
        }
        let page = page.or_else(|| self.page_like_screen())?;
        let (center, zoom) = (self.shown_center, self.last_zoom);
        let (mut quads, mut runs) = (Vec::new(), Vec::new());
        let visible = self.covering(center, 0);
        let missing = visible.iter().any(|k| self.outdated(k));
        if missing && !self.pages.is_empty() {
            let side = self.size().map(|v| (v as f32).to_bits());
            quads.push([0, 0, side[0], side[1], 0, 2, 0, 0]);
            runs.push((0, 0..1));
        }
        self.compose(center, zoom, &visible, missing, &mut quads, &mut runs);
        self.write_quads(&quads);
        self.write_screen(center, zoom);
        self.write_fade(center, zoom);
        let target = &self.lod.gpu.as_ref().expect("init").target;
        let mut encoder = target.device.create_command_encoder(&Default::default());
        {
            let mut pass =
                crate::begin_on(&mut encoder, &page.layers[0], self.paper().color(), None);
            self.paint_tiles(&mut pass, &runs, self.quad_bind.as_ref());
            self.paint_fade(&mut pass);
        }
        target.queue.submit([encoder.finish()]);
        Some(page)
    }

    /// What is seen now rushes past, and the view that comes next is seen after it. To be called before the view changes.
    /// `way`: 1 into the depth, -1 out of it, and with 0 one only gives way to the other. `warp_to` says how far it is.
    /// False if there is nothing that could rush past.
    pub fn warp(&mut self, way: f64) -> bool {
        // A second one before the first was seen begins where that one began, and a later one where that one leads.
        let (old, new, small) = match self.warp.take() {
            Some(w) if w.since == self.frame => (Some(w.old), Some(w.new), Some(w.small)),
            // Whoever jumps quickly needs no new pages each time. They are large.
            Some(w) => (self.as_seen(Some(w.old)), Some(w.new), Some(w.small)),
            None => (
                self.as_seen(None),
                self.page_like_screen(),
                self.page_like_screen_but(warp::smaller(self.look.scale)),
            ),
        };
        self.fade = None;
        let (Some(old), Some(new), Some(small)) = (old, new, small) else {
            return false;
        };
        self.warp = Some(Warp {
            old,
            new,
            complete: false,
            small,
            way,
            time: 0.0,
            since: self.frame,
        });
        self.complete = false;
        true
    }

    /// From 0 to 1, where it is over.
    pub fn warp_to(&mut self, time: f64) {
        if let Some(w) = &mut self.warp {
            w.time = time.max(0.0);
        }
        self.warp.take_if(|w| w.time >= 1.0);
    }

    pub fn warps(&self) -> bool {
        self.warp.is_some()
    }

    fn warp_step(&self) -> Option<Step> {
        self.warp.as_ref().map(|w| Step {
            way: w.way,
            time: w.time,
            dark: self.look.dark,
            scale: self.look.scale,
        })
    }

    /// Paints the new view to where the way there takes it from.
    fn prepare_warp(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let (Some(w), Some(warper), Some(step)) = (&self.warp, &self.warper, self.warp_step())
        else {
            return;
        };
        warper.write(&self.lod.gpu.as_ref().expect("init").target, step);
        if !w.complete {
            let color = self.paper().color();
            let mut pass = crate::begin_on(encoder, &w.new.layers[0], color, None);
            self.paint_with(&mut pass, self.quad_bind.as_ref(), true);
        }
        if step.is_fast() {
            let color = self.paper().color();
            let mut pass = crate::begin_on(encoder, &w.small.layers[0], color, None);
            warper.smear(&mut pass, &w.old.bind, &w.new.bind);
        }
        let complete = self.complete;
        if let Some(w) = &mut self.warp {
            w.complete = complete;
        }
    }

    /// Whether something goes away softly, and whether what comes after it is there.
    pub fn fading(&self) -> Option<bool> {
        self.fade.as_ref().map(|_| self.complete)
    }

    /// From 0 to 1, where it is over.
    pub fn fade_to(&mut self, gone: f64) {
        if let Some(f) = &mut self.fade {
            f.gone = gone.max(0.0);
        }
        self.fade.take_if(|f| f.gone >= 1.0);
    }

    fn write_fade(&self, center: [f64; 2], zoom: f64) {
        let (Some(f), Some(fader)) = (&self.fade, &self.fader) else {
            return;
        };
        let size = self.size();
        let at = |p: [f64; 2]| [0, 1].map(|i| (p[i] - center[i]) * zoom + size[i] / 2.0);
        let s = zoom / f.zoom;
        let middle = at(f.center);
        let corner = [0, 1].map(|i| {
            let v = middle[i] - size[i] / 2.0 * s;
            if s == 1.0 { v.round() } else { v }
        });
        let over = f.over.map(|b| {
            let (a, b) = (at([b[0], b[1]]), at([b[2], b[3]]));
            [a[0], a[1], b[0] - a[0], b[1] - a[1]]
        });
        let target = &self.lod.gpu.as_ref().expect("init").target;
        let rect = [corner[0], corner[1], size[0] * s, size[1] * s];
        fader.write(target, rect, f.gone, over);
    }

    fn paint_fade(&self, pass: &mut wgpu::RenderPass) {
        if let (Some(f), Some(fader)) = (&self.fade, &self.fader) {
            fader.draw(pass, &f.page.bind);
        }
    }

    /// A texture of the target's size that can be shown like a tile.
    fn page_like_screen(&self) -> Option<Page> {
        self.page_like_screen_but(1)
    }

    fn page_like_screen_but(&self, smaller: u32) -> Option<Page> {
        let target = &self.lod.gpu.as_ref()?.target;
        let (layout, sampler) = self.page_layout.as_ref()?;
        let size = [target.width, target.height].map(|v| v.div_ceil(smaller));
        let size = [size[0], size[1], 1];
        Some(Page::new(target, layout, sampler, size))
    }

    fn paper(&self) -> Paper {
        if self.look.dark {
            Paper::Dark
        } else {
            Paper::White
        }
    }

    pub fn set_paper(&mut self, look: PaperLook) {
        self.sketch.whole = None;
        if look.dark != self.look.dark {
            self.clear_cache();
        }
        self.look = look;
        self.rest = 0;
        self.write_plain();
    }

    /// For the picture that is kept while something changes: paper without its pattern.
    fn write_plain(&self) {
        let (Some(g), Some((plain, _))) = (&self.lod.gpu, &self.plain) else {
            return;
        };
        let size = self.size().map(|v| (v as f32).to_bits());
        let data = [size[0], size[1], u32::from(self.look.dark)];
        let bytes = bytemuck::cast_slice(&data);
        g.target.queue.write_buffer(plain, 0, bytes);
    }

    fn write_screen(&self, center: [f64; 2], zoom: f64) {
        let Some((.., uniform)) = &self.composite else {
            return;
        };
        let size = self.size();
        let scale = self.look.scale.max(0.5);
        // The depth of the zoom changes at powers of two, and all worlds begin at whole steps.
        let step = ((PATTERN_PT * scale / zoom).log2().ceil()).exp2();
        let px = step * zoom;
        let from = [0, 1].map(|i| {
            let at = (center[i] - size[i] / 2.0 / zoom) / step;
            (at.ceil() - at) * px
        });
        let finer = (px / (PATTERN_PT * scale)).log2().clamp(0.0, 1.0);
        let f = |v: f64| (v as f32).to_bits();
        let data: [u32; SCREEN_BYTES as usize / 4] = [
            f(size[0]),
            f(size[1]),
            u32::from(self.look.dark),
            self.look.pattern as u32,
            f(from[0]),
            f(from[1]),
            f(px),
            f(finer),
            f(scale * 0.25),
            0,
            0,
            0,
        ];
        let target = &self.lod.gpu.as_ref().expect("init").target;
        target
            .queue
            .write_buffer(uniform, 0, bytemuck::cast_slice(&data));
    }

    fn write_quads(&mut self, quads: &[[u32; 8]]) {
        let (Some((_, layout, uniform)), Some(q)) = (&self.composite, &mut self.quads) else {
            return;
        };
        let target = &self.lod.gpu.as_ref().expect("init").target;
        if !quads.is_empty()
            && (q.write(target, 0, bytemuck::cast_slice(quads)) || self.quad_bind.is_none())
        {
            self.quad_bind = Some(crate::bind(&target.device, layout, &[uniform, &q.buffer]));
            if let Some((uniform, bind)) = &mut self.plain {
                *bind = Some(crate::bind(&target.device, layout, &[uniform, &q.buffer]));
            }
        }
    }

    fn show_selection(&mut self) {
        self.carried.iter_mut().for_each(|c| c.held.shown = true);
        if let Some(s) = &mut self.selection {
            s.shown = true;
        }
    }

    /// Shows what is ready, for a window that has no frames in which the rest could come.
    pub fn show_now(&mut self) {
        self.finish_drop();
        self.release();
    }

    /// Shows what is ready.
    fn release(&mut self) {
        for (k, t) in self.held.take().into_iter().flatten() {
            if let Some(old) = self.tiles.insert(k, t) {
                self.free.extend(old.slot);
            }
        }
        self.show_selection();
    }

    /// Puts dropped strokes into the document, for `DROP_MS` or until all are done.
    fn step_drop(&mut self, all: bool) {
        let start = Instant::now();
        let time_left = || all || start.elapsed().as_secs_f64() * 1e3 < DROP_MS;
        let Some(mut d) = self.dropping.take() else {
            return;
        };
        if d.items.is_none() {
            let made = if all {
                d.made.recv().ok()
            } else {
                d.made.try_recv().ok()
            };
            d.items = made.map(Vec::into_iter);
        }
        let ready = d.items.is_some() && (d.raise || d.done > 0 || self.lod.quiet(all));
        if let Some(items) = d.items.as_mut().filter(|_| ready) {
            while d.done < d.ids.len() && time_left() {
                let part: Vec<Item> = items.by_ref().take(DROP_PART).collect();
                let end = d.done + part.len();
                d.boxes.extend(part.iter().map(|i| i.bbox));
                let ids: Vec<u32> = if d.raise {
                    let part = part.into_iter().map(std::sync::Arc::new);
                    self.lod.add_items(part.collect()).collect()
                } else {
                    let ids = d.ids[d.done..end].to_vec();
                    self.lod.replace(ids.iter().copied().zip(part).collect());
                    ids
                };
                for (i, b) in ids.iter().zip(&d.boxes[d.done..]) {
                    if d.raise {
                        self.worlds.add(*i, *b, 0);
                    } else {
                        self.worlds.moved(*i, *b);
                    }
                }
                d.done = end;
            }
            let arrived = d.done == d.ids.len();
            if arrived && !d.styled && time_left() {
                if !d.raise {
                    self.lod.replaced(&d.ids);
                }
                d.styled = true;
            }
            if d.styled && time_left() {
                self.invalidate(&d.boxes);
                return;
            }
        }
        self.dropping = Some(d);
    }

    fn finish_drop(&mut self) {
        if self.dropping.is_some() {
            self.step_drop(true);
        }
    }

    /// Strokes whose outline may touch the box, in draw order.
    pub fn query(&mut self, view: &[f64; 4], out: &mut Vec<u32>) {
        self.worlds.here_mut().query(view, out);
    }

    /// What one stroke costs in a tile: its lines there, and roughly the pixels they cover.
    fn cost(&self, i: u32, rect: &[f64; 4], level: i32) -> [f64; 2] {
        self.cost_at(i, rect, level, self.raster)
    }

    fn cost_at(&self, i: u32, rect: &[f64; 4], level: i32, zoom: f64) -> [f64; 2] {
        let b = self.worlds.here().bbox(i).map(f64::from);
        let part = |lo: usize| {
            let len = (b[lo + 2] - b[lo]).max(1e-6);
            ((b[lo + 2].min(rect[lo + 2]) - b[lo].max(rect[lo])) / len).clamp(0.05, 1.0)
        };
        let inside = part(0) * part(1);
        let s = &self.lod.briefs[i as usize];
        let points = f64::from(s.points);
        let area = points * 4.0 * zoom * (f64::from(s.width) * zoom + 1.0) * inside;
        // From close by, most strokes whose box touches the tile pass beside it. Without this limit a
        // tile at 256x would seem to take 90 times as long as it does.
        let area = if area > ROUGH_PX {
            area.min(self.lod.covers(i, rect) * zoom * zoom)
        } else {
            area
        };
        let side = |k: usize| (b[k + 2].min(rect[k + 2]) - b[k].max(rect[k])).max(0.0);
        let face = side(0) * side(1) * zoom * zoom;
        let area = if s.is_flat() {
            face
        } else {
            // Each line of its light covers all that is around it, and then it is drawn once.
            let light = if s.spread() > 1.0 {
                let lines = self.lod.lines_near(s.light_level(level), i, rect);
                let across = f64::from(s.width * s.spread()) * zoom;
                let each =
                    across.min((rect[2] - rect[0]) * zoom) * across.min((rect[3] - rect[1]) * zoom);
                lines * each * LIGHT_SHARE + face
            } else {
                0.0
            };
            area + light + if s.filled { face } else { 0.0 }
        };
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
        if urgent && self.without > MOST_WITHOUT {
            return (budget_ms * 1e6 / self.slowdown).max(PASS_NS * 2.0);
        }
        let cpu = start.elapsed().as_secs_f64() * 1e3
            + self.delay_ms
            + PASS_CPU_MS * f64::from(self.passes + 1)
            + DRAW_CPU_MS * f64::from(self.draws);
        let gpu = (FRAME_MS[usize::from(self.rest > 0)] - cpu) * 1e6 / self.slowdown - BASE_NS;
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
                    self.free.insert(w.slot);
                }
            }
            self.raster = wanted;
        }
        moving
    }

    /// Keeps the numbers small at any depth of the zoom: moves on to another world if the view has
    /// left this one, and gives `cam` in its units. Everything else that this renderer is given or
    /// returns is in the units of the current world, too. A live stroke or a selection cannot
    /// change worlds, so the caller must wait for their end. True if the world changed.
    pub fn travel(&mut self, cam: &mut Camera) -> bool {
        if self.selection.is_some() || !self.live.is_empty() || !self.above.is_empty() {
            return false;
        }
        let from = &self.worlds.here().place;
        let (mut place, mut to) = (from.clone(), *cam);
        // A few steps are enough for every view that numbers can hold.
        for _ in 0..100 {
            let away = to.center.iter().fold(0.0, |a: f64, v| a.max(v.abs()));
            let next = if to.zoom > deep::DEEPER {
                place.deeper(to.center)
            } else if to.zoom < place.back() {
                place.above()
            } else if away > place.room() {
                place.beside(to.center)
            } else {
                break;
            };
            let map = place.to(&next);
            to = Camera {
                center: map.at(to.center),
                zoom: to.zoom / map.scale,
            };
            place = next;
        }
        if place == *from {
            if cam.zoom > deep::DEEPER / SOON {
                let next = place.deeper(cam.center);
                let news = self.worlds.expect(&next, &mut self.lod);
                if !news.changed.is_empty() {
                    self.invalidate(&news.changed);
                }
                self.bake.extend(news.added);
            }
            return false;
        }
        self.enter(&place);
        *cam = to;
        true
    }

    /// Goes to another place at once. The caller has to use its coordinates from now on. Not while
    /// something is live or picked.
    pub fn visit(&mut self, place: &Place) {
        if *place != self.worlds.here().place {
            self.enter(place);
        }
    }

    fn enter(&mut self, place: &Place) {
        self.finish_drop();
        // Whoever carries them has to say so again, for the copies that are there.
        self.keep_carries(&[]);
        self.release();
        self.spare = self.frozen.take().map(|f| f.page).or(self.spare.take());
        // The tiles of this world get these strokes when they are rendered again.
        let baked: Vec<_> = std::mem::take(&mut self.bake)
            .into_iter()
            .map(|i| self.worlds.here().bbox(i))
            .collect();
        self.invalidate(&baked);
        if let Some(w) = self.work.take() {
            self.free.insert(w.slot);
        }
        let map = self.worlds.here().place.to(place);
        let news = self.worlds.enter(place, &mut self.lod);
        self.last_zoom /= map.scale;
        self.raster /= map.scale;
        self.last_center = map.at(self.last_center);
        self.shown_center = map.at(self.shown_center);
        if let Some(f) = &mut self.fade {
            (f.center, f.zoom) = (map.at(f.center), f.zoom / map.scale);
            f.over = f.over.map(|b| {
                let (a, b) = (map.at([b[0], b[1]]), map.at([b[2], b[3]]));
                [a[0], a[1], b[0], b[1]]
            });
        }
        self.invalidate(&news.changed);
        self.bake = news.added;
    }

    /// How many times the zoom has doubled ten times: the depth of the current world.
    pub fn depth(&self) -> i32 {
        self.worlds.here().place.depth
    }

    pub fn world_count(&self) -> usize {
        self.worlds.len()
    }

    /// What has to stay mapped while no frames are drawn. Changes when the document grows. Nothing on a PC, where it
    /// stays by itself.
    pub fn resident(&self) -> Option<Resident> {
        if cfg!(any(target_os = "linux", windows)) {
            return None;
        }
        let target = self.target()?;
        Some(Resident {
            device: target.device.clone(),
            queue: target.queue.clone(),
            buffers: self.lod.large_buffers(),
            textures: self.pages.iter().map(|p| p.texture.clone()).collect(),
            sink: self.sink.clone()?,
        })
    }

    /// Draws a frame into the target and submits it.
    pub fn frame(&mut self, cam: Camera) -> anyhow::Result<FrameInfo> {
        let t0 = Instant::now();
        let target = &self.lod.gpu.as_ref().context("init")?.target;
        let (device, queue) = (target.device.clone(), target.queue.clone());
        let view = target.view.clone();
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut info = self.prepare(cam, &mut encoder)?;
        self.paint(&mut crate::begin_on(
            &mut encoder,
            &view,
            self.paper().color(),
            None,
        ));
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
        self.now = start;
        if self.frame.is_multiple_of(TOUCH_EVERY)
            && let Some(r) = self.resident()
        {
            r.record(self.lod.before_frame());
        }
        let mut info = FrameInfo::default();
        let size = self.size();
        self.rest = if cam.zoom == self.last_zoom && cam.center == self.last_center {
            self.rest + 1
        } else {
            0
        };
        let raster = self.raster;
        // Waiting for a complete picture only works while the view rests.
        if self.rest == 0 || !self.cached {
            self.release();
        }
        self.last_center = cam.center;
        let moving = self.choose_raster(cam.zoom);
        if self.raster != raster {
            self.release();
        }
        let exact = self.raster == cam.zoom;
        // At rest the view snaps to whole pixels, so that texels match pixels.
        let center = if exact {
            [0, 1].map(|i| {
                ((cam.center[i] * cam.zoom - size[i] / 2.0).round() + size[i] / 2.0) / cam.zoom
            })
        } else {
            cam.center
        };
        self.shown_center = center;
        let level = level_for(self.raster);
        self.lod.target_level = level;
        trace::phase("raster");
        let before = self.lod.metrics.uploaded;
        self.lod.receive();
        let uploaded = (self.lod.metrics.uploaded - before) as f64;
        trace::phase("receive");
        self.step_drop(!self.cached);
        trace::phase("drop");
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
            let visible = self.covering(center, 0);
            for k in &visible {
                if let Some(t) = self.tiles.get_mut(k) {
                    (t.used, t.seen) = (self.frame, start);
                    t.rested |= self.rest > 0;
                }
            }
            self.bake_finished(encoder, &mut camera, level)?;
            trace::phase("bake");
            let mut todo = visible.clone();
            if self.prefetch && !moving {
                todo.extend(
                    self.covering(center, 1)
                        .into_iter()
                        .filter(|k| !visible.contains(k)),
                );
            }
            for k in &todo[visible.len()..] {
                if let Some(t) = self.tiles.get_mut(k) {
                    t.seen = start;
                }
            }
            if start.saturating_duration_since(self.swept) > SWEEP_EVERY / self.haste {
                self.sweep();
            }
            if self.rest > 0 {
                self.shrink(encoder);
            }
            // The first frame with the new picture has enough to do, so it renders no more of it.
            if self.held.is_some() && self.can_show(&visible, cam.zoom) {
                self.release();
            }
            self.estimate += self.selection_cost(cam.zoom);
            if let Some(step) = self.warp_step() {
                self.estimate += step.looks() * size[0] * size[1] * LOOK_NS;
                self.passes += 2;
            }
            if self.held.is_none() && self.has_holes(center, cam.zoom, &visible) {
                self.draw_sketch(encoder, center, cam.zoom, &view);
            }
            trace::phase("sketch");
            // Until all dropped strokes have arrived, their tiles would be outdated at once.
            if self.dropping.is_none() {
                info.tiles_rendered =
                    self.render_tiles(start, encoder, &mut camera, &todo, visible.len(), level)?;
            }
            trace::phase("tiles");
            info.visible = visible.len() as u32;
            info.missing = visible
                .iter()
                .filter(|k| self.tiles.get(k).is_none_or(|t| t.dirty))
                .count() as u32;
            self.behind = if info.missing > 0 {
                self.behind.saturating_add(1)
            } else {
                0
            };
            if info.missing == 0 && self.dropping.is_none() && self.held.is_none() {
                self.spare = self.frozen.take().map(|f| f.page).or(self.spare.take());
            }
            if info.missing > 0 && !self.pages.is_empty() {
                // Paper where there is no tile yet.
                let side = size.map(|v| (v as f32).to_bits());
                quads.push([0, 0, side[0], side[1], 0, 2, 0, 0]);
                runs.push((0, 0..1));
            }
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
            self.worlds.here_mut().query(&view, &mut ids);
            self.lod.want(level, &ids, &view);
            let ready = self.lod.complete(level, &ids, &view);
            direct = Some(self.lod.groups(level, cam.zoom, &ids, &view).0);
            info.missing = u32::from(!ready);
            self.frozen = None;
            if self.look != PaperLook::default() && !self.pages.is_empty() {
                let side = size.map(|v| (v as f32).to_bits());
                quads.push([0, 0, side[0], side[1], 0, 2, 0, 0]);
                runs.push((0, 0..1));
            }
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
                paper: self.paper(),
            },
        );
        let selected = self.selection_groups(center, zoom, size);
        // The selection may still be shown at a coarser level.
        let coarse = selected.as_ref().map_or(0, |s| s.1);
        let selected = selected.map(|s| s.0);
        let waiting = self.dropping.is_some() || self.held.is_some();
        info.sharp = exact && info.missing == 0 && coarse == 0 && !waiting;
        let carried = self.carried_groups(center, zoom, size);
        self.write_quads(&quads);
        self.write_screen(center, zoom);
        self.write_fade(center, zoom);
        self.complete = info.missing == 0 && !waiting;
        self.shown = Shown {
            runs,
            direct,
            selected,
            carried,
        };
        self.prepare_warp(encoder);
        info.held_bytes =
            (u64::from(self.held_slots()) - self.free.len() as u64) * self.tile_bytes();
        info.tile_bytes = u64::from(self.held_slots()) * self.tile_bytes();
        Ok(info)
    }

    /// Draws what `prepare` planned: tiles, then the selection and the live stroke. The pass must
    /// cover a target of the size and format given to `init_on`, with alpha 0 where nothing is.
    pub fn paint(&self, pass: &mut wgpu::RenderPass) {
        if let (Some(w), Some(warper)) = (&self.warp, &self.warper) {
            let small = self.warp_step().filter(Step::is_fast);
            let small = small.map(|_| &w.small.bind);
            warper.draw(pass, &w.old.bind, &w.new.bind, small);
            return;
        }
        self.paint_with(pass, self.quad_bind.as_ref(), true);
    }

    /// After `paint`, for a window that is put together with what is behind it. The strokes need the alpha for themselves
    /// and leave next to nothing of it, so white from behind would be added to all of them.
    pub fn cover(&self, pass: &mut wgpu::RenderPass) {
        if let Some(c) = &self.cover {
            c.draw(pass);
        }
    }

    /// `on_screen`: with what goes away, which has the pattern of the paper already.
    fn paint_with(
        &self,
        pass: &mut wgpu::RenderPass,
        bind: Option<&wgpu::BindGroup>,
        on_screen: bool,
    ) {
        self.paint_tiles(pass, &self.shown.runs, bind);
        if let Some(groups) = &self.shown.direct {
            self.lod.draw(pass, 0, groups);
        }
        if on_screen {
            self.paint_fade(pass);
        }
        if let Some(groups) = &self.shown.selected {
            self.lod.draw(pass, SELECTION_CAMERA, groups);
        }
        if on_screen {
            for (camera, groups) in &self.shown.carried {
                self.lod.draw(pass, *camera, groups);
            }
            for g in &self.guests {
                self.lod.draw(pass, 0, &g.groups);
            }
        }
        if !self.live.is_empty() {
            self.lod.draw(pass, 0, &self.live);
        }
        if !self.above.is_empty() {
            self.lod.draw(pass, 0, &self.above);
        }
    }

    fn paint_tiles(
        &self,
        pass: &mut wgpu::RenderPass,
        runs: &[(u32, std::ops::Range<u32>)],
        bind: Option<&wgpu::BindGroup>,
    ) {
        let (Some((pipeline, ..)), Some(bind)) = (&self.composite, bind) else {
            return;
        };
        if runs.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, bind, &[]);
        for (page, range) in runs {
            let page = match &self.frozen {
                Some(f) if *page == FROZEN_PAGE => &f.page,
                _ if *page == SKETCH_PAGE => match &self.sketch.pages[self.sketch.which] {
                    Some(p) => p,
                    None => continue,
                },
                _ => &self.pages[*page as usize],
            };
            pass.set_bind_group(0, &page.bind, &[]);
            pass.draw(0..4, range.clone());
        }
    }

    /// Whether some of the view has neither its tile nor one of about the same scale. Looks at points that are close to
    /// each other.
    fn has_holes(&self, center: [f64; 2], zoom: f64, visible: &[Key]) -> bool {
        const ACROSS: [usize; 2] = [96, 64];
        if self.pages.is_empty() || visible.iter().all(|k| self.tiles.contains_key(k)) {
            return false;
        }
        let size = self.size();
        let mut there = [false; ACROSS[0] * ACROSS[1]];
        let mut maps: HashMap<u32, Map> = HashMap::new();
        let mut kinds: HashMap<(u32, u64), bool> = HashMap::new();
        for k in self.tiles.keys() {
            let m = *maps
                .entry(k.world)
                .or_insert_with(|| self.worlds.to_here(k.world as usize));
            let near = *kinds.entry((k.world, k.scale)).or_insert_with(|| {
                let ratio = f64::from_bits(k.scale) / m.scale / self.raster;
                (1.0 / SKETCH[0]..=SKETCH[0]).contains(&ratio)
            });
            if !near {
                continue;
            }
            let r = self.rect(*k);
            // Which points are in it.
            let span = |i: usize| {
                let px = |v: f64| (v * m.scale + m.offset[i] - center[i]) * zoom + size[i] / 2.0;
                let n = ACROSS[i] as f64 - 1.0;
                let at = |v: f64| (px(v) / size[i] * n).clamp(-1.0, n + 1.0);
                (
                    at(r[i]).ceil().max(0.0) as usize,
                    at(r[i + 2]).floor().min(n) as i64,
                )
            };
            let ((x0, x1), (y0, y1)) = (span(0), span(1));
            for y in y0 as i64..=y1 {
                for x in x0 as i64..=x1 {
                    there[y as usize * ACROSS[0] + x as usize] = true;
                }
            }
        }
        there.contains(&false)
    }

    /// Draws the whole view once, small and with coarse lines.
    fn draw_sketch(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        center: [f64; 2],
        zoom: f64,
        view: &[f64; 4],
    ) {
        let k = &mut self.sketch;
        if k.whole == Some(self.worlds.here) && (k.center, k.zoom) == (center, zoom) {
            k.frame = self.frame;
            return;
        }
        let mut ids = Vec::new();
        self.worlds.here_mut().query(view, &mut ids);
        if ids.len() > SKETCH_STROKES {
            return;
        }
        let cost = |smaller: f64| -> f64 {
            let small = zoom / smaller;
            (ids.iter())
                .map(|&i| self.cost_at(i, view, level_for(small), small))
                .map(|[lines, area]| LINE_NS * lines + AREA_NS * area)
                .sum()
        };
        let costs = SKETCH.map(cost);
        let fits = |c: &f64| c * self.slowdown < SKETCH_NS;
        // The roughest one is still better than nothing, unless it takes more than a frame has.
        let which = costs.iter().position(fits).unwrap_or(SKETCH.len() - 1);
        let (smaller, cost) = (SKETCH[which], costs[which]);
        if cost * self.slowdown > SKETCH_NS * 2.0 {
            return;
        }
        let small = zoom / smaller;
        let level = level_for(small);
        let size = self.size().map(|v| (v / smaller).ceil().max(1.0));
        if self.sketch.pages[which].is_none() {
            let (Some(gpu), Some((layout, sampler))) = (&self.lod.gpu, &self.page_layout) else {
                return;
            };
            let [w, h] = size.map(|v| v as u32);
            let page = Page::new(&gpu.target, layout, sampler, [w, h, 1]);
            self.sketch.pages[which] = Some(page);
        }
        if !self.lod.complete(level, &ids, view) {
            let points = ids
                .iter()
                .map(|&i| self.lod.briefs[i as usize].points as usize);
            if points.sum::<usize>() < SKETCH_POINTS {
                self.lod.build_missing(level, &ids, view);
            } else {
                self.lod.want(level, &ids, view);
            }
        }
        self.estimate += PASS_NS + cost;
        self.passes += 1;
        // Its pixels are a little less wide if the window cannot be divided by that.
        let of = self.size();
        let linear = [size[0] / of[0] * zoom, 0.0, 0.0, size[1] / of[1] * zoom];
        let paper = self.paper();
        self.lod.write_camera(
            SKETCH_CAMERA,
            &LodCamera {
                center,
                linear,
                size,
                paper,
            },
        );
        let (groups, coarse) = self.lod.groups(level, small, &ids, view);
        let ink = self.lod.ink(level, small, &self.lod.pale(&ids), view);
        let whole = (coarse == 0).then_some(self.worlds.here);
        let (s, frame) = (&mut self.sketch, self.frame);
        (s.which, s.center, s.zoom, s.frame) = (which, center, zoom, frame);
        s.whole = whole;
        let Some(page) = &s.pages[which] else { return };
        let mut pass = crate::begin_on(encoder, &page.layers[0], paper.color(), None);
        self.draws += self.lod.draw(&mut pass, SKETCH_CAMERA, &groups);
        self.draws += self.lod.draw(&mut pass, SKETCH_CAMERA, &ink);
    }

    /// Draws strokes that were finished since the last frame onto the existing tiles.
    fn bake_finished(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        camera: &mut u64,
        level: i32,
    ) -> anyhow::Result<()> {
        let landed = std::mem::take(&mut self.landed);
        if self.bake.is_empty() {
            return Ok(());
        }
        self.sketch.whole = None;
        let ids = std::mem::take(&mut self.bake);
        // Also for the tile in progress, which has these strokes on its list.
        self.lod
            .build_missing(level, &ids, &[f64::MIN, f64::MIN, f64::MAX, f64::MAX]);
        let mixes = self.lod.mixes(&ids);
        if let Some(f) = &self.frozen {
            let half = self.size().map(|v| v / 2.0 / f.zoom);
            let c = f.center;
            let view = [
                c[0] - half[0],
                c[1] - half[1],
                c[0] + half[0],
                c[1] + half[1],
            ];
            let mut there = Vec::new();
            self.worlds.here_mut().query(&view, &mut there);
            let pale = self.lod.pale(if mixes { &there } else { &ids });
            let ink = self.lod.ink(level, f.zoom, &pale, &EVERYWHERE);
            let camera = LodCamera {
                center: f.center,
                linear: [f.zoom, 0.0, 0.0, f.zoom],
                size: self.size(),
                paper: self.paper(),
            };
            self.lod.write_camera(FROZEN_CAMERA, &camera);
            let (groups, _) = self.lod.groups(level, f.zoom, &ids, &EVERYWHERE);
            let mut pass = crate::resume(encoder, &f.page.layers[0]);
            if mixes && let Some(w) = &self.wiper {
                w.draw(&mut pass);
            }
            let _ = self.lod.draw(&mut pass, FROZEN_CAMERA, &groups);
            let _ = self.lod.draw(&mut pass, FROZEN_CAMERA, &ink);
        }
        let mut per_tile: HashMap<Key, Vec<u32>> = HashMap::new();
        let scales = self.scales();
        for &i in &ids {
            self.touching(&self.worlds.here().bbox(i), &scales, |k| {
                per_tile.entry(k).or_default().push(i)
            });
        }
        let raster = self.raster.to_bits();
        let mut stale = Vec::new();
        for (k, mut ids) in per_tile {
            let mut old = self.tiles.get(&k);
            if old.is_some_and(|t| t.dirty) && self.held.is_some() {
                old = None;
            } else if old.is_some_and(|t| t.dirty) {
                ids.retain(|i| landed.contains(i));
                old = old.filter(|_| !ids.is_empty());
            }
            let old = old.is_some();
            let new = self.held.as_ref().is_some_and(|h| h.contains_key(&k));
            if !old && !new {
                continue;
            }
            // More cameras than a frame has: leave the rest to the normal way.
            if k.scale != raster || *camera >= CARRY_CAMERA - 63 {
                stale.push(k);
                continue;
            }
            let slots = [(old, false), (new, true)].map(|(there, held)| match there {
                true => self.slot_to_draw(&k, held),
                false => Some((u32::MAX, false)),
            });
            let [Some(a), Some(b)] = slots else {
                // Nothing was drawn there yet.
                if let (Some((slot, true)), Some(t)) = (slots[0], self.tiles.get_mut(&k)) {
                    t.slot = None;
                    self.free.insert(slot);
                }
                stale.push(k);
                continue;
            };
            let slots = [a, b].into_iter().filter(|s| s.0 != u32::MAX);
            let rect = self.rect(k);
            let (groups, coarse) = self.lod.groups(level, self.raster, &ids, &rect);
            self.coarse_in_tiles += coarse;
            self.tile_camera(k, *camera);
            // What was noted of others is in the way of strokes that mix, and comes back after them.
            let (around, there) = if mixes {
                self.contents(k)
            } else {
                (self.around(k), ids)
            };
            let ink = self
                .lod
                .ink(level, self.raster, &self.lod.pale(&there), &around);
            for (slot, new) in slots {
                let mut pass = self.tile_pass(encoder, slot, new);
                if mixes && let Some(w) = &self.wiper {
                    w.draw(&mut pass);
                }
                let _ = self.lod.draw(&mut pass, *camera, &groups);
                let _ = self.lod.draw(&mut pass, *camera, &ink);
            }
            *camera += 1;
        }
        for k in stale {
            if let Some(t) = self.held.as_mut().and_then(|h| h.remove(&k)) {
                self.free.extend(t.slot);
            }
            if !self.tiles.contains_key(&k) {
                continue;
            }
            if k.scale == raster {
                self.tiles.get_mut(&k).expect("tile").dirty = true;
            } else if let Some(t) = self.tiles.remove(&k) {
                self.free.extend(t.slot);
            }
        }
        Ok(())
    }

    /// The place of a tile that something is drawn onto, and whether it was only paper until now. None: there is no
    /// place left.
    fn slot_to_draw(&mut self, k: &Key, held: bool) -> Option<(u32, bool)> {
        let frame = self.frame;
        let tile = |r: &mut Self, slot: Option<u32>| {
            let all = if held { r.held.as_mut()? } else { &mut r.tiles };
            let t = all.get_mut(k)?;
            t.used = frame;
            t.slot = t.slot.or(slot);
            Some(t.slot)
        };
        if let Some(slot) = tile(self, None)? {
            return Some((slot, false));
        }
        let slot = self.take_slot()?;
        tile(self, Some(slot));
        Some((slot, true))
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
                paper: self.paper(),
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
            crate::begin_on(encoder, view, self.paper().color(), None)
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
        // Behind a frozen picture the GPU has little to do and lowers its clock, so that a full budget
        // would take too long.
        let resting = self.rest > 0 && self.held.is_none();
        let budget_ms = self.budget[usize::from(resting)].as_secs_f64() * 1e3;
        let mut done = 0;
        let mut by_age = Vec::new();
        let behind = self.behind > LONG_BEHIND;
        let oldest = behind && self.begun >= 3 && self.work.is_none();
        let todo = if oldest || self.without > MOST_WITHOUT {
            self.begun = 0;
            by_age.extend_from_slice(todo);
            by_age[..visible].sort_by_key(|k| self.tiles.get(k).map_or(0, |t| t.made));
            &by_age
        } else {
            todo
        };
        let ask = Instant::now();
        for &key in todo {
            if ask.elapsed().as_secs_f64() * 1e3 > ASK_MS {
                break;
            }
            if !self.outdated(&key) || self.asked.contains_key(&key) {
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
            self.free.insert(w.slot);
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
        let (mut late, mut any) = (false, false);
        while *camera < CARRY_CAMERA {
            if self.work.is_none() {
                let next = queue.find(|(_, k)| self.outdated(k));
                let Some((i, &key)) = next else { break };
                if waiting > 2 {
                    break;
                }
                if self.left(start, budget_ms, i < visible) < PASS_NS {
                    late = i < visible;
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
                let slot = match strokes.is_empty() && !self.pages.is_empty() {
                    true => None,
                    false => match self.take_slot() {
                        None => break,
                        some => some,
                    },
                };
                let (_, strokes) = self.asked.remove(&key).expect("just found");
                let Some(slot) = slot else {
                    self.finish_tile(key, None, false);
                    done += 1;
                    continue;
                };
                self.work = Some(Work {
                    key,
                    slot,
                    strokes,
                    next: 0,
                    outdated: false,
                });
                self.begun = self.begun.saturating_add(1);
            }
            let mut w = self.work.take().expect("work");
            let rect = self.rect(w.key);
            let around = self.around(w.key);
            let urgent = todo[..visible].contains(&w.key);
            if self.left(start, budget_ms, urgent) < PASS_NS {
                late = urgent;
                self.work = Some(w);
                break;
            }
            self.estimate += PASS_NS;
            self.passes += 1;
            let first = w.next;
            // GPU time for this pass. Every stroke also takes some of it away as CPU time.
            let mut time = self.left(start, budget_ms, urgent);
            if behind {
                // To begin a pass and then draw next to nothing would be a waste.
                time = time.max(PASS_NS);
            }
            let until = self.estimate + time;
            (self.without, any) = (0, true);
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
                let mut all = self.lod.draw(&mut pass, *camera, &groups);
                if w.next == w.strokes.len() {
                    let pale = self.lod.pale(&w.strokes);
                    let ink = self.lod.ink(level, self.raster, &pale, &around);
                    all += self.lod.draw(&mut pass, *camera, &ink);
                }
                draws = all;
            }
            self.draws += draws;
            *camera += 1;
            if w.next < w.strokes.len() {
                self.work = Some(w);
                break;
            }
            self.finish_tile(w.key, Some(w.slot), w.outdated);
            done += 1;
        }
        self.without += u32::from(late && !any);
        Ok(done)
    }

    fn finish_tile(&mut self, k: Key, slot: Option<u32>, dirty: bool) {
        let tile = Tile {
            slot,
            dirty,
            used: self.frame,
            seen: self.now,
            rested: false,
            made: self.frame,
        };
        let into = self.held.as_mut().unwrap_or(&mut self.tiles);
        if let Some(old) = into.insert(k, tile) {
            self.free.extend(old.slot);
        }
    }

    /// Whether a tile has to be rendered.
    fn outdated(&self, k: &Key) -> bool {
        self.tiles.get(k).is_none_or(|t| t.dirty)
            && !self.held.as_ref().is_some_and(|h| h.contains_key(k))
    }

    /// GPU time for the selection on top of the tiles, in ns.
    fn selection_cost(&mut self, zoom: f64) -> f64 {
        let Some(s) = self.selection.as_ref().filter(|s| s.shown) else {
            return 0.0;
        };
        let level = level_for(zoom * s.scale);
        if let Some((_, ns)) = s.cost.filter(|c| c.0 == level) {
            return ns;
        }
        let ns = s
            .ids
            .iter()
            .map(|&i| {
                let b = &self.lod.briefs[i as usize];
                let px = f64::from(b.width) * zoom * s.scale + 1.0;
                let length = f64::from(b.points) * 4.0 * zoom * s.scale;
                LINE_NS * f64::from(self.lod.lines(level, i, &EVERYWHERE)) + AREA_NS * length * px
            })
            .sum();
        if let Some(s) = &mut self.selection {
            s.cost = Some((level, ns));
        }
        ns
    }

    /// Whether the new picture is complete: all tiles, and the selection that moves on top.
    fn can_show(&mut self, visible: &[Key], zoom: f64) -> bool {
        let mut all = self.dropping.is_none() && !visible.iter().any(|k| self.outdated(k));
        if let Some(s) = &self.selection {
            let level = level_for(zoom * s.scale);
            self.lod.want(level, &s.ids, &EVERYWHERE);
            all &= self.lod.complete(level, &s.ids, &EVERYWHERE);
        }
        for s in self.carried.iter().map(|c| &c.held) {
            let level = level_for(zoom * s.scale);
            self.lod.want(level, &s.ids, &EVERYWHERE);
            all &= self.lod.complete(level, &s.ids, &EVERYWHERE);
        }
        all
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
        let frozen = self.frozen.as_ref().map(|f| {
            let s = zoom / f.zoom;
            let at = [0, 1].map(|i| {
                let px = (f.center[i] - center[i]) * zoom + size[i] / 2.0 * (1.0 - s);
                if s == 1.0 { px.round() } else { px }
            });
            let [x, y, w, h] =
                [at[0], at[1], size[0] * s, size[1] * s].map(|v| (v as f32).to_bits());
            [x, y, w, h, 0, u32::from(s == 1.0), 0, 0]
        });
        if let Some(quad) = frozen.filter(|_| self.held.is_some()) {
            quads.clear();
            runs.clear();
            quads.push(quad);
            runs.push((FROZEN_PAGE, 0..1));
            return;
        }
        let half = [size[0] / 2.0 / zoom, size[1] / 2.0 / zoom];
        let k = &self.sketch;
        let sketched = missing && k.frame == self.frame && (k.center, k.zoom) == (center, zoom);
        let smaller = SKETCH[k.which];
        if sketched {
            let side = size.map(|v| (v as f32).to_bits());
            let i = quads.len() as u32;
            quads.push([0, 0, side[0], side[1], 0, 0, 0, 0]);
            runs.push((SKETCH_PAGE, i..i + 1));
        }
        let mut layers: Vec<Vec<Key>> = Vec::new();
        let here = self.worlds.here as u32;
        let mut maps = HashMap::from([(here, self.worlds.to_here(self.worlds.here))]);
        if missing {
            let mut others: HashMap<(u32, u64), Vec<Key>> = HashMap::new();
            let raster = (here, self.raster.to_bits());
            for k in self.tiles.keys().filter(|k| (k.world, k.scale) != raster) {
                let r = self.rect(*k);
                let m = maps
                    .entry(k.world)
                    .or_insert_with(|| self.worlds.to_here(k.world as usize));
                // Below others, a tile that is enlarged so much shows next to nothing, but every
                // world on the way down would leave some.
                let ratio = f64::from_bits(k.scale) / m.scale / self.raster;
                if k.world != here && !(1.0 / FAR..=FAR).contains(&ratio) {
                    continue;
                }
                // The sketch is better than those.
                if sketched && !(1.0 / smaller..=smaller).contains(&ratio) {
                    continue;
                }
                let r = [0, 1, 2, 3].map(|i| r[i] * m.scale + m.offset[i % 2]);
                if r[0] < center[0] + half[0]
                    && r[2] > center[0] - half[0]
                    && r[1] < center[1] + half[1]
                    && r[3] > center[1] - half[1]
                {
                    others.entry((k.world, k.scale)).or_default().push(*k);
                }
            }
            layers = others.into_values().collect();
            // The scale closest to the current one ends up on top.
            let far = |l: &Vec<Key>| {
                let scale = f64::from_bits(l[0].scale) / maps[&l[0].world].scale;
                (scale / self.raster).log2().abs()
            };
            layers.sort_by(|a, b| far(b).total_cmp(&far(a)));
        }
        // Outdated tiles, the frozen picture on top, and the new tiles above all. Those that are newer than the
        // frozen picture stay above it if they are outdated again.
        let since = self.frozen.as_ref().map_or(0, |f| f.since);
        let old = |t: &Tile| frozen.is_some() && t.dirty && t.made <= since;
        let (old, new): (Vec<Key>, Vec<Key>) = visible
            .iter()
            .filter(|k| self.tiles.contains_key(k))
            .partition(|k| old(&self.tiles[k]));
        layers.push(old);
        layers.push(new);
        let last = layers.len() - 1;
        let t = f64::from(self.tile);
        for (n, mut layer) in layers.into_iter().enumerate() {
            if let Some(quad) = frozen.filter(|_| n == last) {
                let i = quads.len() as u32;
                quads.push(quad);
                runs.push((FROZEN_PAGE, i..i + 1));
            }
            layer.sort_by_key(|k| self.tiles[k].slot);
            for k in layer {
                let tile = self.tiles.get_mut(&k).expect("tile");
                (tile.used, tile.seen) = (self.frame, self.now);
                let slot = tile.slot;
                let m = maps[&k.world];
                let s = zoom * m.scale / f64::from_bits(k.scale);
                let exact = s == 1.0 && k.world == here;
                let at = |v: i32, i: usize| {
                    let px =
                        f64::from(v) * t * s - ((center[i] - m.offset[i]) * zoom - size[i] / 2.0);
                    if exact { px.round() } else { px }
                };
                let (x, y) = (at(k.x, 0), at(k.y, 1));
                let (w, h) = (at(k.x + 1, 0) - x, at(k.y + 1, 1) - y);
                // Paper needs no page, so it goes with whatever comes before.
                let last = runs.last().map_or(0, |r| r.0);
                let page = slot.map_or(last, |s| s / PAGE_LAYERS);
                let (layer, kind) = match slot {
                    Some(s) => (s % PAGE_LAYERS, u32::from(exact)),
                    None => (0, 2),
                };
                let i = quads.len() as u32;
                quads.push([
                    (x as f32).to_bits(),
                    (y as f32).to_bits(),
                    (w as f32).to_bits(),
                    (h as f32).to_bits(),
                    layer,
                    kind,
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

    fn carried_groups(
        &mut self,
        center: [f64; 2],
        zoom: f64,
        size: [f64; 2],
    ) -> Vec<(u64, Vec<Group>)> {
        let paper = self.paper();
        let mut all = Vec::new();
        for (c, camera) in self.carried.iter().zip(CARRY_CAMERA..) {
            let s = &c.held;
            if !s.shown || s.ids.is_empty() {
                continue;
            }
            self.lod
                .write_camera(camera, &s.camera(center, zoom, size, paper));
            let z = zoom * s.scale;
            let level = level_for(z);
            self.lod.want(level, &s.ids, &EVERYWHERE);
            all.push((camera, self.lod.groups(level, z, &s.ids, &EVERYWHERE).0));
        }
        all
    }

    fn selection_groups(
        &mut self,
        center: [f64; 2],
        zoom: f64,
        size: [f64; 2],
    ) -> Option<(Vec<Group>, u32)> {
        let paper = self.paper();
        let s = self.selection.as_ref().filter(|s| s.shown)?;
        self.lod
            .write_camera(SELECTION_CAMERA, &s.camera(center, zoom, size, paper));
        let z = zoom * s.scale;
        let level = level_for(z);
        self.lod.want(level, &s.ids, &EVERYWHERE);
        Some(self.lod.groups(level, z, &s.ids, &EVERYWHERE))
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
        self.release();
        (self.frozen, self.spare, self.fade) = (None, None, None);
        self.warp = None;
        self.sketch = Sketch::default();
        let (Some(g), Some((.., size))) = (&mut self.lod.gpu, &self.composite) else {
            return;
        };
        (g.target.width, g.target.height) = (width, height);
        let data = [width as f32, height as f32];
        let bytes = bytemuck::cast_slice(&data);
        g.target.queue.write_buffer(size, 0, bytes);
        self.write_plain();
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

    /// Tells how long after the submit the GPU began, in ms. A window's frames begin later than
    /// others, and that time is missing for tiles.
    pub fn learn_delay(&mut self, ms: f64) {
        let ms = ms.clamp(SUBMIT_MS, 3.0);
        let rate = if ms > self.delay_ms { 0.25 } else { 0.05 };
        self.delay_ms += (ms - self.delay_ms) * rate;
    }

    pub fn read_pixels(&self) -> anyhow::Result<Vec<u8>> {
        crate::opaque_pixels(&self.lod.gpu.as_ref().context("init")?.target)
    }

    pub fn stroke_count(&self) -> usize {
        self.lod.items.len()
    }
}

/// How many places there are in these columns and rows: none for the box around nothing, whose ends are
/// the wrong way round, and never fewer than there are because the number is too large.
fn places(all: [&RangeInclusive<i32>; 2]) -> u64 {
    let len = |r: &RangeInclusive<i32>| match r.is_empty() {
        true => 0,
        false => u64::from(r.end().abs_diff(*r.start())) + 1,
    };
    let [a, b] = all.map(len);
    a.saturating_mul(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_counted() {
        let every = i32::MIN..=i32::MAX;
        assert_eq!(places([&every, &every]), u64::MAX);
        assert_eq!(places([&every, &(0..=0)]), 1 << 32);
        assert_eq!(places([&(-1..=1), &(4..=5)]), 6);
        #[allow(clippy::reversed_empty_ranges)]
        let none = 1..=0;
        assert_eq!(places([&none, &every]), 0);
    }

    /// Step by step and among everything else that is drawn, they look as if they had been there at once.
    #[test]
    fn strokes_of_others_grow() {
        let new = || {
            let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 64 << 20);
            r.init(800, 600).unwrap();
            r
        };
        let cam = Camera {
            center: [400.0, 300.0],
            zoom: 1.0,
        };
        let line = |n: usize, y: f32, color: [u8; 4], pressed: bool| Stroke {
            points: (0..n)
                .map(|i| {
                    let x = 20.0 + i as f32 * 4.0;
                    [x, y + 40.0 * (x * 0.03).sin()]
                })
                .collect(),
            width: 9.0,
            color,
            pressure: match pressed {
                true => (0..n).map(|i| 0.4 + 0.6 * (i % 9) as f32 / 9.0).collect(),
                false => Vec::new(),
            },
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        const RED: [u8; 4] = [210, 30, 30, 255];
        const BLUE: [u8; 4] = [30, 60, 220, 120];
        const GREEN: [u8; 4] = [20, 140, 60, 255];
        let root = Place::root();
        let grown = |r: &mut TileRenderer, n: usize, unchanged: usize| {
            let (a, b) = (line(n, 150.0, RED, false), line(n, 170.0, BLUE, true));
            let mut far = line(n, 0.0, GREEN, false);
            // The same place on the canvas, told in the numbers of another one.
            let beside = root.beside([deep::CELL * 3.0, 0.0]);
            let map = root.to(&beside);
            for p in &mut far.points {
                *p = map
                    .at([f64::from(p[0]), f64::from(p[1]) + 400.0])
                    .map(|v| v as f32);
            }
            let one = |name, place, stroke| Growth {
                name,
                place,
                stroke,
                unchanged,
            };
            r.draw_guests(&[one(1, &root, &a), one(2, &root, &b), one(3, &beside, &far)]);
        };
        let shot = |r: &mut TileRenderer| {
            while !r.frame(cam).unwrap().sharp {
                r.finish();
            }
            r.finish();
            r.read_pixels().unwrap()
        };
        let differ = |a: &[u8], b: &[u8]| {
            let far = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 8;
            a.iter().zip(b).filter(|&p| far(p)).count()
        };
        let mut r = new();
        r.frame(cam).unwrap();
        r.finish();
        let empty = r.read_pixels().unwrap();
        let mut known = 0;
        for n in [2, 3, 9, 10, 40, 41, 90, 180] {
            // Others finish something, and so does the person here.
            let y = 300.0 + n as f32;
            let key = r.keys_at_end(1, 0, true)[0];
            let theirs = Drawn::new(root.clone(), line(60, y, GREEN, n > 20)).with_key(key);
            r.take_in(&[], &[theirs]).unwrap();
            if n % 2 == 0 {
                r.finish_live(line(50, y + 5.0, RED, false)).unwrap();
            }
            r.draw_live(&line(n, 480.0, RED, false), 0);
            grown(&mut r, n, known);
            known = n;
            let seen = shot(&mut r);
            let mut fresh = new();
            let all = r.document().into_iter();
            let all = all.map(|d| (d.place.clone(), d.stroke().clone()));
            fresh.open(all.collect(), &r.place()).unwrap();
            fresh.frame(cam).unwrap();
            fresh.finish();
            fresh.draw_live(&line(n, 480.0, RED, false), 0);
            grown(&mut fresh, n, 0);
            assert_eq!(differ(&seen, &shot(&mut fresh)), 0, "{n} points");
        }
        assert!(r.is_current());
        // They do not hold the view, and go as they came.
        r.cancel_live();
        let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
        r.replace(&keys, &[]).unwrap();
        assert!(differ(&empty, &shot(&mut r)) > 1000);
        r.draw_guests(&[]);
        assert_eq!(differ(&empty, &shot(&mut r)), 0);
    }

    /// However slow a computer is, everything appears at some point, and what changes later does, too.
    #[test]
    fn a_slow_computer_gets_there() {
        let mut r = TileRenderer::new(512, [Duration::from_micros(150); 2], 64 << 20);
        r.init(1000, 700).unwrap();
        let line = |y: f32| Stroke {
            points: vec![[20.0, y], [980.0, y]],
            width: 6.0,
            color: [20, 30, 60, 255],
            pressure: Vec::new(),
            curve: false,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        r.load(
            &(0..60)
                .map(|i| line(20.0 + i as f32 * 10.0))
                .collect::<Vec<_>>(),
        );
        let cam = Camera {
            center: [500.0, 350.0],
            zoom: 1.0,
        };
        let arrives = |r: &mut TileRenderer| {
            (0..400).any(|_| {
                // As if every frame had taken six times as long as planned.
                (r.slowdown, r.delay_ms) = (6.0, 3.0);
                r.frame(cam).unwrap().sharp
            })
        };
        assert!(arrives(&mut r));
        let new = Drawn::new(Place::root(), line(660.0)).with_key(1 << 40);
        r.replace(&[], &[new]).unwrap();
        assert!(arrives(&mut r));
        let px = r.read_pixels().unwrap();
        assert!(px[(660 * 1000 + 500) * 4] < 60);
    }

    /// While somebody else moves strokes, and also when they are let go or put back, one sees the same as if they were
    /// where they are shown. In no frame anything is missing.
    #[test]
    fn others_carry_strokes() {
        let new = || {
            let mut r = TileRenderer::new(512, [Duration::from_micros(300); 2], 64 << 20);
            r.init(1000, 700).unwrap();
            r
        };
        let cam = Camera {
            center: [500.0, 350.0],
            zoom: 1.0,
        };
        let line = |i: usize| {
            let (x, y) = ((i % 10) as f32 * 40.0, (i / 10) as f32 * 40.0);
            Stroke {
                points: vec![[60.0 + x, 60.0 + y], [85.0 + x, 80.0 + y]],
                width: 6.0,
                color: [20, 30, 60, 255],
                pressure: Vec::new(),
                curve: false,
                handles: Vec::new(),
                id: Id::NONE,
                extra: None,
            }
        };
        let root = Place::root();
        let all: Vec<_> = (0..100).map(|i| (root.clone(), line(i))).collect();
        let frame = |r: &mut TileRenderer| {
            r.frame(cam).unwrap();
            r.finish();
            r.read_pixels().unwrap()
        };
        let settle = |r: &mut TileRenderer| {
            while !r.frame(cam).unwrap().sharp {
                r.finish();
            }
            r.finish();
            r.read_pixels().unwrap()
        };
        // All ink together, wherever it lies between the pixels.
        let dark = |px: &[u8]| -> f64 { px.chunks_exact(4).map(|p| 255.0 - f64::from(p[1])).sum() };
        let same = |a: &[u8], b: &[u8]| {
            let far = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 40;
            a.iter().zip(b).filter(|&p| far(p)).count() < 40
        };
        let mut r = new();
        r.open(all.clone(), &root).unwrap();
        let begin = settle(&mut r);
        let full = dark(&begin);
        let there: Vec<Drawn> = r.document();
        let keys: Vec<u64> = there.iter().take(30).map(|d| d.key).collect();
        let motion = |t: f64| Motion {
            // Beside all others before it turns, so that nothing is hidden by something else.
            pivot: [240.0, 120.0],
            rotation: (t - 0.9).max(0.0) * 4.0,
            scale: 1.0 + (t - 0.9).max(0.0),
            shift: [t * 480.0, 0.0],
        };
        // As it would be if these strokes were there already.
        let moved = |r: &TileRenderer, m: &Motion| {
            let mut fresh = new();
            let after = r.moved(&keys, m);
            let rest = there.iter().filter(|d| !keys.contains(&d.key));
            let all = rest.chain(&after);
            let all = all.map(|d| (d.place.clone(), d.stroke().clone()));
            fresh.open(all.collect(), &root).unwrap();
            settle(&mut fresh)
        };
        for lets_go in [true, false] {
            let mut shown = false;
            for i in 0..40 {
                let m = motion(f64::from(i) / 39.0);
                shown = r.carry(1, &keys, &[], &m);
                assert!(shown || i < 30);
                let px = frame(&mut r);
                assert!(dark(&px) > full * 0.99, "{} in frame {i}", dark(&px) / full);
            }
            assert!(shown && r.carries(1));
            let m = motion(1.0);
            assert!(same(&settle(&mut r), &moved(&r, &m)));
            // The document knows nothing of it.
            assert_eq!(r.document().len(), 100);
            let last = if lets_go { m } else { motion(0.0) };
            let right = if lets_go {
                moved(&r, &m)
            } else {
                begin.clone()
            };
            if lets_go {
                let after = r.moved(&keys, &m);
                r.take_in(&keys, &after).unwrap();
            }
            r.put_back(1);
            for i in 0.. {
                r.carry(1, &keys, &[], &last);
                if r.is_current() {
                    r.keep_carries(&[]);
                }
                let px = frame(&mut r);
                assert!(dark(&px) > full * 0.99, "{} in frame {i}", dark(&px) / full);
                if !r.carries(1) {
                    break;
                }
                assert!(i < 200);
            }
            let end = settle(&mut r);
            assert!(same(&end, &right));
            if lets_go {
                r.replace(&keys, &there[..30]).unwrap();
                assert!(same(&settle(&mut r), &begin));
            }
        }
        // Somebody changes the color of something that another one holds.
        let m = motion(0.5);
        r.carry(1, &keys, &[], &m);
        settle(&mut r);
        let lies = |r: &TileRenderer| r.bounds(&keys);
        let (was, lay) = (there[0].clone(), lies(&r));
        assert!(lay.is_some());
        let red = was.changed(|s| s.color = [200, 0, 0, 255]);
        r.replace(&keys[..1], std::slice::from_ref(&red)).unwrap();
        r.carry(1, &keys, &[], &m);
        let seen = settle(&mut r);
        r.carry(1, &keys, &[], &m);
        assert!(r.carries(1) && lies(&r) == lay);
        let mut fresh = new();
        let all = r.moved(&keys, &m);
        let all = there[30..].iter().chain(&all);
        let all = all.map(|d| (d.place.clone(), d.stroke().clone()));
        fresh.open(all.collect(), &root).unwrap();
        assert!(same(&seen, &settle(&mut fresh)));
        r.keep_carries(&[]);
        assert!(lies(&r) == lay);
        r.replace(&keys[..1], std::slice::from_ref(&was)).unwrap();
        assert!(same(&settle(&mut r), &begin));
        // Somebody here takes what another one holds, and somebody deletes it.
        r.carry(1, &keys, &[], &motion(0.5));
        frame(&mut r);
        r.pick(&keys[..5], &[], [240.0; 2]);
        assert!(!r.carries(1));
        r.unpick();
        assert!(same(&settle(&mut r), &begin));
        r.carry(1, &keys, &[], &motion(0.0));
        frame(&mut r);
        r.take_in(&keys[..10], &[]).unwrap();
        r.keep_carries(&[]);
        settle(&mut r);
        assert_eq!(r.document().len(), 90);
        assert!((dark(&settle(&mut r)) / full - 0.9).abs() < 0.01);
    }

    #[test]
    fn nothing_shines_through_the_covered_canvas() {
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 64 << 20);
        r.init(300, 200).unwrap();
        r.load(&bench_core::workload::generate(200, 3, false));
        let cam = Camera {
            center: [400.0, 300.0],
            zoom: 0.5,
        };
        while !r.frame(cam).unwrap().sharp {
            r.finish();
        }
        r.finish();
        let raw = |r: &TileRenderer| r.target().unwrap().read_pixels().unwrap();
        let before = raw(&r);
        assert!(before.chunks(4).any(|p| p[3] < 255));
        let t = r.target().unwrap();
        let mut encoder = t.device.create_command_encoder(&Default::default());
        r.cover(&mut encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        t.queue.submit([encoder.finish()]);
        for (a, b) in before.chunks(4).zip(raw(&r).chunks(4)) {
            assert_eq!((&a[..3], 255), (&b[..3], b[3]));
        }
    }

    #[test]
    fn tiles_take_only_what_they_need() {
        const TILE: u64 = 1 << 20;
        const PAGE: u64 = PAGE_LAYERS as u64 * TILE;
        let new = |mb: u64| {
            let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], mb * TILE);
            r.init(1024, 768).unwrap();
            r
        };
        let cam = |x: f64, y: f64, zoom: f64| Camera {
            center: [x, y],
            zoom,
        };
        let settle = |r: &mut TileRenderer, c: Camera| loop {
            let info = r.frame(c).unwrap();
            r.finish();
            assert_eq!(r.coarse_in_tiles, 0);
            if info.sharp {
                break info;
            }
        };
        // What is seen must be what somebody sees who has just come, however the tiles got there.
        let check = |r: &mut TileRenderer, c: Camera| {
            settle(r, c);
            let px = r.read_pixels().unwrap();
            let mut fresh = new(64);
            let all = r.document().into_iter();
            let all = all.map(|d| (d.place.clone(), d.stroke().clone()));
            fresh.open(all.collect(), &r.place()).unwrap();
            settle(&mut fresh, c);
            let other = fresh.read_pixels().unwrap();
            let far = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 8;
            assert_eq!(px.iter().zip(&other).filter(|&p| far(p)).count(), 0);
        };
        // Paper costs nothing, wherever one goes.
        let mut r = new(512);
        for i in 0..40 {
            let info = settle(&mut r, cam(f64::from(i) * 700.0, 400.0, 1.0));
            assert_eq!((info.held_bytes, info.tile_bytes), (0, PAGE));
        }
        assert_eq!(r.tidies_in(), None);
        // What is drawn there appears at once, and only takes the tiles below it.
        let line = |a: [f32; 2], b: [f32; 2]| Stroke {
            points: vec![a, b],
            width: 6.0,
            color: [200, 30, 30, 255],
            pressure: Vec::new(),
            curve: false,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        let here = cam(27_300.0, 400.0, 1.0);
        r.finish_live(line([27_000.0, 300.0], [27_600.0, 500.0]))
            .unwrap();
        let info = r.frame(here).unwrap();
        assert!(info.sharp);
        assert!((1..=4).contains(&(info.held_bytes / TILE)));
        check(&mut r, here);

        // Much is seen one after the other. It is all kept at first, and given back after a while.
        let strokes = bench_core::workload::generate(4000, 3, false);
        let mut r = new(512);
        r.load(&strokes);
        let ways: Vec<Camera> = (0..24)
            .map(|i| {
                cam(
                    400.0 + f64::from(i % 6) * 350.0,
                    300.0 + f64::from(i / 6) * 300.0,
                    1.0 + f64::from(i % 4),
                )
            })
            .collect();
        let most = ways.iter().map(|c| settle(&mut r, *c).tile_bytes).max();
        assert!(most.unwrap() > 6 * PAGE, "{most:?}");
        let last = *ways.last().unwrap();
        r.haste = 1000;
        let start = Instant::now();
        while let Some(wait) = r.tidies_in() {
            assert!(start.elapsed().as_secs() < 5, "{:?}", r.tidies_in());
            std::thread::sleep(wait / 1000);
            let info = r.frame(last).unwrap();
            r.finish();
            // Nothing that is seen goes with it.
            assert!(info.sharp);
        }
        let info = r.frame(last).unwrap();
        assert!(info.tile_bytes <= 3 * PAGE, "{info:?}");
        check(&mut r, last);
        ways.iter().for_each(|c| check(&mut r, *c));

        // The limit holds, and all of it is still shown.
        let mut r = new(40);
        r.load(&strokes);
        for c in &ways {
            assert!(settle(&mut r, *c).tile_bytes <= 40 * TILE);
        }
        check(&mut r, last);
        r.limit_tiles(60 * TILE);
        let all = ways.iter().map(|c| settle(&mut r, *c).tile_bytes);
        let most = all.max().unwrap();
        assert!((40 * TILE + 1..=60 * TILE).contains(&most), "{most}");
    }
}
