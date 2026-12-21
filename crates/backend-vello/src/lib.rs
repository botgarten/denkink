//! `vello_gpu` (sparse strips) on wgpu/Metal.
//!
//! `vello_gpu` packs the anti-aliasing masks of one scene into one texture and interpolates the
//! mask index as `f32` (`tex_coord` in `render.wesl`). `f32` holds half steps exactly only below
//! 2^23 columns, which is 32 MiB of masks. Far above that the strokes turn blocky, without an
//! error; the crate itself only rejects a scene above 256 MiB. This adapter therefore splits a
//! frame into scenes of at most 32 MiB that are drawn over each other, which is what an app
//! would have to do. `FrameStats::batches` reports how many were needed.

use anyhow::{Context as _, anyhow};
use bench_core::{Frame, FrameStats, Mode, Renderer, Stroke, cull};
use std::time::Instant;
use vello_common::kurbo::{Affine, BezPath, Cap, Join, Stroke as StrokeStyle};
use vello_common::peniko::color::AlphaColor;
use vello_gpu::{
    ClearSettings, RenderOptions, RenderSize, RenderTarget, RenderTargetConfig,
    Resources, Scene, TargetInit, TextureBindings,
};

/// Mask budget per scene. `VELLO_MASK_MIB` overrides it for experiments.
const MASK_LIMIT_MIB: f64 = 32.0;
/// Outline estimate / real mask size at zoom 1/16, 1/8, ... 2, 4 and above. Tiny strokes share
/// tiles between their two edges. Checked by `mask_estimate_is_a_tight_upper_bound`.
const OVERESTIMATE: [f64; 7] = [2.269, 2.010, 1.780, 1.509, 1.197, 1.042, 0.990];
const SAFETY: f64 = 1.08;

/// Factor from the outline estimate to a slightly too large mask size.
fn calibration(zoom: f64) -> f64 {
    let x = (zoom.log2() + 4.0).clamp(0.0, 6.0);
    let i = (x as usize).min(5);
    SAFETY / (OVERESTIMATE[i] + (OVERESTIMATE[i + 1] - OVERESTIMATE[i]) * (x - i as f64))
}

struct State {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: wgpu::AdapterInfo,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    renderer: vello_gpu::Renderer,
    resources: Resources,
    scene: Scene,
    size: (u32, u32),
}

/// Bookkeeping for the mask-size estimate, not a prepared vector object.
struct Meta {
    len: f32,
    bbox: [f32; 4],
}

impl Meta {
    fn new(s: &Stroke) -> Self {
        let len = s.points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        Self { len, bbox: cull::bbox(s) }
    }

    /// Estimated mask bytes: 16 bytes for each 4x4 tile the outline crosses inside the view.
    fn mask_bytes(&self, width: f32, zoom: f32, view: &[f32; 4]) -> f64 {
        let b = &self.bbox;
        let vis = |lo: f32, hi: f32, vlo: f32, vhi: f32| {
            ((hi.min(vhi) - lo.max(vlo)) / (hi - lo)).clamp(0.0, 1.0)
        };
        let frac = vis(b[0], b[2], view[0], view[2]) * vis(b[1], b[3], view[1], view[3]);
        let outline_px = (2.0 * self.len + std::f32::consts::PI * width) * zoom;
        f64::from(16.0 * (outline_px * 0.32 * frac + 4.0))
    }
}

#[derive(Default)]
pub struct VelloRenderer {
    state: Option<State>,
    retained: bool,
    paths: Vec<BezPath>,
    meta: Vec<Meta>,
    scratch: BezPath,
    /// Bytes.
    mask_limit: f64,
}

fn fill_path(path: &mut BezPath, s: &Stroke) {
    path.truncate(0);
    let mut pts = s.points.iter().map(|p| (f64::from(p[0]), f64::from(p[1])));
    if let Some(p) = pts.next() {
        path.move_to(p);
    }
    for p in pts {
        path.line_to(p);
    }
}

fn new_path(s: &Stroke) -> BezPath {
    let mut p = BezPath::with_capacity(s.points.len());
    fill_path(&mut p, s);
    p
}

impl VelloRenderer {
    pub fn new() -> Self {
        let mib = std::env::var("VELLO_MASK_MIB").ok().and_then(|v| v.parse().ok());
        Self { mask_limit: mib.unwrap_or(MASK_LIMIT_MIB) * 1024.0 * 1024.0, ..Default::default() }
    }
}

impl Renderer for VelloRenderer {
    fn name(&self) -> &'static str {
        "vello"
    }

    fn version(&self) -> String {
        "vello_gpu 0.5.0, wgpu 30.0.2/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        let mut o = vec![
            ("RenderSettings".into(), "default (SIMD level detected at runtime)".into()),
            ("threads".into(), "1, vello_gpu 0.5.0 has no multithreading".into()),
            ("depth buffer".into(), "on, as in the crate's headless example".into()),
            ("device limits".into(), "adapter maximum instead of wgpu defaults".into()),
            ("Stroke".into(), "round cap, round join".into()),
            ("scene splitting".into(), format!("at {} MiB of masks", self.mask_limit / 1048576.0)),
        ];
        if let Some(s) = &self.state {
            o.push(("adapter".into(), format!("{} ({:?})", s.adapter.name, s.adapter.backend)));
        }
        o
    }

    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| anyhow!("no wgpu adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stroke-bench"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| anyhow!("no wgpu device: {e}"))?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (w, h) = (u16::try_from(width)?, u16::try_from(height)?);
        let (renderer, resources) = vello_gpu::Renderer::new(
            &device,
            &queue,
            &RenderTargetConfig { format: texture.format(), width: w, height: h },
        );
        let depth = renderer.create_depth_texture_view(&RenderSize { width: w, height: h });
        self.state = Some(State {
            adapter: adapter.get_info(),
            device,
            queue,
            texture,
            view,
            depth,
            renderer,
            resources,
            scene: Scene::new(w, h),
            size: (width, height),
        });
        Ok(())
    }

    fn load(&mut self, strokes: &[Stroke], mode: Mode) {
        self.retained = mode == Mode::Retained;
        self.paths = if self.retained { strokes.iter().map(new_path).collect() } else { Vec::new() };
        self.meta = strokes.iter().map(Meta::new).collect();
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let st = self.state.as_mut().context("init not called")?;
        let mut t = Instant::now();
        let mut stats = FrameStats::default();
        if let Some(from) = frame.changed_from {
            let from = from as usize;
            self.meta.truncate(from);
            self.meta.extend(frame.strokes[from..].iter().map(Meta::new));
            if self.retained {
                self.paths.truncate(from);
                self.paths.extend(frame.strokes[from..].iter().map(new_path));
            }
        }
        let m = frame.world_to_px;
        let (zoom, w, h) = (m[0] as f32, f64::from(st.size.0), f64::from(st.size.1));
        let view =
            [-m[4] / m[0], -m[5] / m[3], (w - m[4]) / m[0], (h - m[5]) / m[3]].map(|v| v as f32);

        let calibration = calibration(m[0]);
        let mut start = 0;
        while start < frame.visible.len() || stats.batches == 0 {
            // Build one scene, stopping before the estimated mask size reaches the limit.
            let scene = &mut st.scene;
            scene.reset();
            scene.set_transform(Affine::new(m));
            let mut style =
                StrokeStyle::new(1.0).with_caps(Cap::Round).with_join(Join::Round);
            let (mut end, mut bytes) = (start, 0.0);
            while end < frame.visible.len() {
                let i = frame.visible[end] as usize;
                let s = &frame.strokes[i];
                bytes += self.meta[i].mask_bytes(s.width, zoom, &view) * calibration;
                if bytes > self.mask_limit && end > start {
                    break;
                }
                style.width = f64::from(s.width);
                scene.set_stroke(style.clone());
                let [r, g, b, a] = s.color;
                scene.set_paint(AlphaColor::from_rgba8(r, g, b, a));
                if self.retained {
                    scene.stroke_path(&self.paths[i]);
                } else {
                    fill_path(&mut self.scratch, s);
                    scene.stroke_path(&self.scratch);
                }
                end += 1;
            }
            let now = Instant::now();
            stats.cpu_encode += now - t;
            t = now;

            let mut options = RenderOptions::default();
            options.target_init = if start == 0 {
                TargetInit::Clear(ClearSettings::Viewport { color: AlphaColor::WHITE })
            } else {
                TargetInit::SrcOver
            };
            let mut encoder = st.device.create_command_encoder(&Default::default());
            let result = st.renderer.render(
                &st.scene,
                &mut st.resources,
                &mut encoder,
                RenderTarget { view: &st.view, depth_view: Some(&st.depth) },
                &TextureBindings::new(),
                options,
            );
            st.queue.submit([encoder.finish()]);
            let now = Instant::now();
            stats.cpu_submit += now - t;
            t = now;
            result.map_err(|e| anyhow!("vello_gpu render failed: {e}"))?;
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
            st.queue.on_submitted_work_done(|| {});
            st.device.poll(wgpu::PollType::wait_indefinitely()).expect("wgpu poll failed");
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        let st = self.state.as_ref().context("init not called")?;
        let (w, h) = st.size;
        let bpr = (w * 4).next_multiple_of(256);
        let buf = st.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(bpr) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = st.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            st.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bpr),
                    rows_per_image: None,
                },
            },
            st.texture.size(),
        );
        st.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
        st.device.poll(wgpu::PollType::wait_indefinitely())?;
        let data = buf.slice(..).get_mapped_range().map_err(|e| anyhow!("map failed: {e:?}"))?;
        Ok(data.chunks_exact(bpr as usize).flat_map(|r| r[..w as usize * 4].to_vec()).collect())
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        let r = self.state.as_ref()?.device.generate_allocator_report()?;
        Some(r.total_allocated_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_core::{WORLD_H, WORLD_W, camera::Camera, cull::Grid, workload};
    use vello_common::fearless_simd::Level;
    use vello_common::strip_generator::{GenerationMode, StripGenerator, StripStorage};

    /// The overflow is silent, so the estimate must not fall below the real mask size.
    #[test]
    fn mask_estimate_is_a_tight_upper_bound() {
        let strokes = workload::generate(20_000, 42, false);
        let mut grid = Grid::new(&strokes);
        let mut visible = Vec::new();
        for zoom in [0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 64.0] {
            let cam = Camera { center: [WORLD_W / 2.0, WORLD_H / 2.0], zoom };
            let v = cam.view(2560, 1600);
            grid.query(&v, &mut visible);
            let mut g = StripGenerator::new(2560, 1600, Level::baseline());
            let mut storage = StripStorage::new(GenerationMode::Append);
            let mut est = 0.0;
            for &i in &visible {
                let s = &strokes[i as usize];
                let style = StrokeStyle::new(f64::from(s.width))
                    .with_caps(Cap::Round)
                    .with_join(Join::Round);
                let m = Affine::new(cam.world_to_px(2560, 1600));
                g.generate_stroked_path(&new_path(s), &style, m, None, &mut storage, None);
                est += Meta::new(s).mask_bytes(s.width, zoom as f32, &v.map(|x| x as f32));
            }
            let est = est * calibration(zoom);
            let real = storage.alphas.len() as f64;
            println!(
                "zoom {zoom:>7}: {:>6} strokes, real {:>7.2} MiB, estimate/real {:.3}",
                visible.len(), real / 1048576.0, est / real
            );
            assert!(est >= real && est <= real * 1.2, "bad estimate at zoom {zoom}");
        }
    }
}
