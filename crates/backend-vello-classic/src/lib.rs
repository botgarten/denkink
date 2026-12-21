//! The compute-centric `vello` renderer: strokes are expanded and rasterized on the GPU.
//!
//! vello 0.12.1 has two limits that this workload exceeds. Beyond either one the picture is
//! wrong and `render_to_texture` still returns `Ok`:
//!
//! - Its dynamic buffers have hard-coded sizes, for example 2^21 lines. A round-joined stroke
//!   needs about 4 lines per point, so about 4,200 visible strokes fill them. The vendored
//!   `vello_encoding` makes the sizes adjustable, and `size_buffers` sets them per frame.
//! - `path_count` dispatches one workgroup per 256 lines, and WebGPU allows 65,535 per
//!   dimension: 16.7 million lines, about 33,000 of these strokes. Larger frames are split into
//!   scenes that are blended over each other. `FrameStats::batches` reports how many.

use anyhow::{Context as _, anyhow};
use bench_core::{Frame, FrameStats, Mode, Renderer, Stroke, cull};
use std::{num::NonZeroUsize, sync::atomic::Ordering, time::Instant};
use vello::{
    AaConfig, AaSupport, RenderParams, RendererOptions, Scene,
    kurbo::{Affine, BezPath, Cap, Join, Stroke as StrokeStyle},
    peniko::color::AlphaColor,
};
use wgpu_target::Target;

/// 65,535 workgroups of 256 lines or segments.
const MAX_LINES: f64 = 65_535.0 * 256.0;

struct State {
    target: Target,
    renderer: vello::Renderer,
    scene: Scene,
    /// Second and later scenes of a frame, and the pass that blends them over the target.
    layer: wgpu::TextureView,
    blend: wgpu::RenderPipeline,
    blend_bind: wgpu::BindGroup,
}

/// Bookkeeping for the buffer sizes, not a prepared vector object.
struct Meta {
    points: u32,
    bbox: [f32; 4],
}

impl Meta {
    fn new(s: &Stroke) -> Self {
        Self {
            points: s.points.len() as u32,
            bbox: cull::bbox(s),
        }
    }

    /// 16 px tiles in the visible part of the bounding box.
    fn tiles(&self, m: &[f64; 6], size: [f64; 2]) -> f64 {
        let b = self.bbox.map(f64::from);
        let span = |lo: f64, hi: f64, scale: f64, offset: f64, size: f64| {
            let lo = (lo * scale + offset).clamp(0.0, size);
            let hi = (hi * scale + offset).clamp(0.0, size);
            (hi / 16.0).ceil() - (lo / 16.0).floor()
        };
        span(b[0], b[2], m[0], m[4], size[0]) * span(b[1], b[3], m[3], m[5], size[1])
    }
}

#[derive(Default)]
pub struct ClassicRenderer {
    state: Option<State>,
    retained: bool,
    /// Retained mode: one encoded scene fragment per stroke, in world space.
    fragments: Vec<Scene>,
    meta: Vec<Meta>,
    path: BezPath,
}

fn encode(scene: &mut Scene, path: &mut BezPath, s: &Stroke, transform: Affine) {
    path.truncate(0);
    let mut pts = s.points.iter().map(|p| (f64::from(p[0]), f64::from(p[1])));
    if let Some(p) = pts.next() {
        path.move_to(p);
    }
    for p in pts {
        path.line_to(p);
    }
    let style = StrokeStyle::new(f64::from(s.width))
        .with_caps(Cap::Round)
        .with_join(Join::Round);
    let [r, g, b, a] = s.color;
    scene.stroke(
        &style,
        transform,
        AlphaColor::from_rgba8(r, g, b, a),
        None,
        path,
    );
}

impl ClassicRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    fn fragment(&mut self, s: &Stroke) -> Scene {
        let mut f = Scene::new();
        encode(&mut f, &mut self.path, s, Affine::IDENTITY);
        f
    }
}

/// Sets the element counts of vello's dynamic buffers, never below its own defaults.
/// Powers of two, so that neighbouring frames share the pooled buffers.
fn size_buffers(lines: f64, tiles: f64) {
    let fit = |need: f64, least: u32| (need as u32).next_power_of_two().max(least);
    let lines = fit(lines, 1 << 21);
    // The command lists grow with the lines and with the tiles that thick strokes cover.
    let ptcl = lines.max(if tiles > 2e6 { 1 << 25 } else { 1 << 23 });
    let sizes = [
        1 << 19,
        fit(tiles * 1.1, 1 << 21),
        lines,
        lines,
        lines,
        1 << 20,
        ptcl,
    ];
    for (b, n) in vello_encoding::BUMP_SIZES.iter().zip(sizes) {
        b.store(n, Ordering::Relaxed);
    }
}

impl Renderer for ClassicRenderer {
    fn name(&self) -> &'static str {
        "vello-classic"
    }

    fn version(&self) -> String {
        "vello 0.12.1 with larger dynamic buffers, wgpu 30.0.2/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        let mut o = vec![
            ("AaConfig".into(), "Area (analytic, vello's default)".into()),
            ("use_cpu".into(), "false".into()),
            (
                "Stroke".into(),
                "round cap, round join, expanded on the GPU".into(),
            ),
            (
                "dynamic buffers".into(),
                "sized per frame; upstream sizes are fixed".into(),
            ),
            (
                "scene splitting".into(),
                "above 16.7 million lines (65,535 workgroups)".into(),
            ),
        ];
        if let Some(s) = &self.state {
            o.push(("adapter".into(), s.target.adapter.clone()));
        }
        o
    }

    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        let target = Target::new(
            width,
            height,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        )?;
        let renderer = vello::Renderer::new(
            &target.device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
                ..Default::default()
            },
        )
        .map_err(|e| anyhow!("vello init failed: {e}"))?;
        let d = &target.device;
        let layer = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("layer"),
                size: target.texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: target.texture.format(),
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shader = d.create_shader_module(wgpu::include_wgsl!("blend.wgsl"));
        let blend = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blend"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target.texture.format(),
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let blend_bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &blend.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&layer),
            }],
        });
        self.state = Some(State {
            target,
            renderer,
            scene: Scene::new(),
            layer,
            blend,
            blend_bind,
        });
        Ok(())
    }

    fn load(&mut self, strokes: &[Stroke], mode: Mode) {
        self.retained = mode == Mode::Retained;
        self.fragments = Vec::new();
        self.meta = strokes.iter().map(Meta::new).collect();
        if self.retained {
            self.fragments = strokes.iter().map(|s| self.fragment(s)).collect();
        }
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let mut t = Instant::now();
        let mut stats = FrameStats::default();
        if let Some(from) = frame.changed_from {
            let from = from as usize;
            self.meta.truncate(from);
            self.meta
                .extend(frame.strokes[from..].iter().map(Meta::new));
            if self.retained {
                self.fragments.truncate(from);
                for s in &frame.strokes[from..] {
                    let f = self.fragment(s);
                    self.fragments.push(f);
                }
            }
        }
        let st = self.state.as_mut().context("init not called")?;
        let m = frame.world_to_px;
        let camera = Affine::new(m);
        let size = [f64::from(st.target.width), f64::from(st.target.height)];
        // Measured with vello's own counters: 4.0 lines per point up to 1x, 5.3 at 64x, where
        // round joins are flattened more finely. Segments exceed lines by up to 4 %.
        let lines_per_point = (4.05 + 0.17 * m[0].sqrt()) * 1.1;

        let mut start = 0;
        while start < frame.visible.len() || stats.batches == 0 {
            st.scene.reset();
            let (mut end, mut lines, mut tiles) = (start, 0.0, 0.0);
            while end < frame.visible.len() {
                let i = frame.visible[end] as usize;
                let more = f64::from(self.meta[i].points) * lines_per_point;
                if lines + more > MAX_LINES && end > start {
                    break;
                }
                lines += more;
                tiles += self.meta[i].tiles(&m, size);
                if self.retained {
                    st.scene.append(&self.fragments[i], Some(camera));
                } else {
                    encode(&mut st.scene, &mut self.path, &frame.strokes[i], camera);
                }
                end += 1;
            }
            let now = Instant::now();
            stats.cpu_encode += now - t;
            t = now;

            size_buffers(lines, tiles);
            let first = start == 0;
            let params = RenderParams {
                base_color: if first {
                    AlphaColor::WHITE
                } else {
                    AlphaColor::TRANSPARENT
                },
                width: st.target.width,
                height: st.target.height,
                antialiasing_method: AaConfig::Area,
            };
            let view = if first { &st.target.view } else { &st.layer };
            st.renderer
                .render_to_texture(
                    &st.target.device,
                    &st.target.queue,
                    &st.scene,
                    view,
                    &params,
                )
                .map_err(|e| anyhow!("vello render failed: {e}"))?;
            if !first {
                let mut encoder = st.target.device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("blend"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &st.target.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(&st.blend);
                    pass.set_bind_group(0, &st.blend_bind, &[]);
                    pass.draw(0..3, 0..1);
                }
                st.target.queue.submit([encoder.finish()]);
            }
            let now = Instant::now();
            stats.cpu_submit += now - t;
            t = now;
            stats.batches += 1;
            start = end;
            if frame.visible.is_empty() {
                break;
            }
        }
        Ok(stats)
    }

    fn finish(&mut self) {
        if let Some(st) = &self.state {
            st.target.finish();
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        self.state
            .as_ref()
            .context("init not called")?
            .target
            .read_pixels()
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        self.state.as_ref()?.target.gpu_memory_bytes()
    }
}
