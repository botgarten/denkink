//! Skia Ganesh on Metal.

use anyhow::{Context as _, anyhow};
use bench_core::{
    Frame, FrameStats, Id, Mode, Renderer, Stroke,
    curve::{Tolerance, cubic, flatten_part},
    outline::outline,
};
use objc2::rc::Retained;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use skia_safe::{
    AlphaType, Color, ColorType, ImageInfo, M44, Paint, PaintCap, PaintJoin, PaintStyle, Path,
    PathBuilder, PathFillType, Point, Surface,
    gpu::{self, Budgeted, DirectContext, SurfaceOrigin},
};
use std::time::Instant;

/// World units, 0.08 px at 16x.
const OUTLINE_TOLERANCE: f64 = 0.005;

struct State {
    surface: Surface,
    context: DirectContext,
    info: ImageInfo,
}

pub struct SkiaRenderer {
    /// 4x MSAA target instead of one sample. Coverage then has only 5 levels, but strokes
    /// go to the tessellation path renderer. (`DYNAMIC_MSAA` has no effect on Metal: the
    /// output is bit-identical to the plain surface.)
    msaa: bool,
    state: Option<State>,
    mode: Mode,
    paths: Vec<Path>,
    scratch: Vec<Point>,
}

impl SkiaRenderer {
    pub fn new(msaa: bool) -> Self {
        Self {
            msaa,
            state: None,
            mode: Mode::Immediate,
            paths: Vec::new(),
            scratch: Vec::new(),
        }
    }

    fn path(scratch: &mut Vec<Point>, s: &Stroke, volatile: bool) -> Path {
        if !s.pressure.is_empty() {
            let mut b = PathBuilder::new_with_fill_type(PathFillType::Winding);
            let mut line;
            let s = if s.curve {
                // A fine polyline with a width per vertex.
                line = Stroke {
                    points: Vec::new(),
                    pressure: Vec::new(),
                    handles: Vec::new(),
                    id: Id::NONE,
                    extra: None,
                    curve: false,
                    ..*s
                };
                let fine = Tolerance::cut(OUTLINE_TOLERANCE);
                flatten_part(s, 0, s.points.len() - 1, fine, |p, w| {
                    line.points.push(p.map(|v| v as f32));
                    line.pressure.push(w as f32);
                });
                &line
            } else {
                s
            };
            for c in outline(s, OUTLINE_TOLERANCE) {
                scratch.clear();
                scratch.extend(c.iter().map(|p| Point::new(p[0], p[1])));
                b.add_polygon(scratch, true);
            }
            return b.detach();
        }
        if s.curve {
            let point = |p: [f64; 2]| Point::new(p[0] as f32, p[1] as f32);
            let mut b = PathBuilder::new();
            b.move_to((s.points[0][0], s.points[0][1]));
            for i in 0..s.points.len() - 1 {
                let [_, p, q, r] = cubic(s, i).map(point);
                b.cubic_to(p, q, r);
            }
            return b.detach();
        }
        scratch.clear();
        scratch.extend(s.points.iter().map(|p| Point::new(p[0], p[1])));
        Path::polygon(scratch, false, None, volatile)
    }
}

impl Renderer for SkiaRenderer {
    fn name(&self) -> &'static str {
        if self.msaa { "skia-msaa4" } else { "skia" }
    }

    fn version(&self) -> String {
        "skia-safe 0.159.0, Skia milestone 159, Ganesh/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        let mut o = vec![
            ("ContextOptions".into(), "default".into()),
            (
                "executor".into(),
                "none, all CPU work on the calling thread (default)".into(),
            ),
            (
                "sample_count".into(),
                if self.msaa { "4" } else { "1" }.into(),
            ),
            ("SurfaceProps".into(), "default".into()),
            (
                "Paint".into(),
                "anti_alias, stroke, round cap, round join".into(),
            ),
            (
                "Path volatility".into(),
                "volatile in immediate mode, cacheable in retained mode".into(),
            ),
        ];
        if let Some(s) = &self.state {
            o.push((
                "resource_cache_limit".into(),
                format!("{} bytes (default)", s.context.resource_cache_limit()),
            ));
        }
        o
    }

    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        let device = MTLCreateSystemDefaultDevice().context("no Metal device")?;
        let queue = device.newCommandQueue().context("no Metal command queue")?;
        // SAFETY: both pointers are valid Metal objects; the backend context retains them.
        let backend = unsafe {
            gpu::mtl::BackendContext::new(
                Retained::as_ptr(&device) as gpu::mtl::Handle,
                Retained::as_ptr(&queue) as gpu::mtl::Handle,
            )
        };
        let mut context =
            gpu::direct_contexts::make_metal(&backend, None).context("make_metal failed")?;
        let info = ImageInfo::new(
            (width as i32, height as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let surface = gpu::surfaces::render_target(
            &mut context,
            Budgeted::No,
            &info,
            self.msaa.then_some(4),
            SurfaceOrigin::TopLeft,
            None,
            false,
            None,
        )
        .context("render target creation failed")?;
        self.state = Some(State {
            surface,
            context,
            info,
        });
        Ok(())
    }

    fn load(&mut self, strokes: &[Stroke], mode: Mode) {
        self.mode = mode;
        self.paths = Vec::new();
        if mode == Mode::Retained {
            self.paths.reserve_exact(strokes.len());
            for s in strokes {
                self.paths.push(Self::path(&mut self.scratch, s, false));
            }
        }
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let st = self.state.as_mut().context("init not called")?;
        let t0 = Instant::now();
        if self.mode == Mode::Retained
            && let Some(from) = frame.changed_from
        {
            self.paths.truncate(from as usize);
            for s in &frame.strokes[from as usize..] {
                self.paths.push(Self::path(&mut self.scratch, s, false));
            }
        }
        let canvas = st.surface.canvas();
        canvas.clear(Color::WHITE);
        let [a, b, c, d, e, f] = frame.world_to_px.map(|v| v as f32);
        canvas.set_matrix(&M44::row_major(&[
            a, c, 0.0, e, //
            b, d, 0.0, f, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ]));
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_style(PaintStyle::Stroke)
            .set_stroke_cap(PaintCap::Round)
            .set_stroke_join(PaintJoin::Round);
        for &i in frame.visible {
            let s = &frame.strokes[i as usize];
            let [r, g, b, a] = s.color;
            paint
                .set_color(Color::from_argb(a, r, g, b))
                .set_stroke_width(s.width);
            paint.set_style(if s.pressure.is_empty() {
                PaintStyle::Stroke
            } else {
                PaintStyle::Fill
            });
            match self.mode {
                Mode::Retained => canvas.draw_path(&self.paths[i as usize], &paint),
                Mode::Immediate => {
                    canvas.draw_path(&Self::path(&mut self.scratch, s, true), &paint)
                }
            };
        }
        let t1 = Instant::now();
        st.context
            .flush_and_submit()
            .map_err(|e| anyhow!("Skia flush failed: {e:?}"))?;
        Ok(FrameStats {
            cpu_encode: t1 - t0,
            cpu_submit: t1.elapsed(),
            gpu: None,
            batches: 1,
        })
    }

    fn finish(&mut self) {
        if let Some(st) = &mut self.state {
            st.context
                .flush_submit_and_sync_cpu()
                .expect("Skia sync failed");
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        let st = self.state.as_mut().context("init not called")?;
        let row = st.info.min_row_bytes();
        let mut px = vec![0; row * st.info.height() as usize];
        anyhow::ensure!(
            st.surface.read_pixels(&st.info, &mut px, row, (0, 0)),
            "read_pixels failed"
        );
        Ok(px)
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        // Cache content only; the target itself is unbudgeted but still counted by Skia.
        self.state
            .as_ref()
            .map(|s| s.context.resource_cache_usage().resource_bytes as u64)
    }
}
