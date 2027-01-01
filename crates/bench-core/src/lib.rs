//! Workload, camera paths, culling, statistics and the `Renderer` trait.
//! Everything here is backend independent, so all backends get identical input.

pub mod area;
pub mod camera;
pub mod cull;
pub mod curve;
mod dash;
pub mod deep;
mod extra;
mod id;
pub mod fast;
pub mod lasso;
pub mod outline;
pub mod stats;
pub mod workload;

pub use extra::{Arrow, Card, Extra, Fill, Form, HALO, HALO_BESIDE, Image, ImageData, Part, Text, Spiral};
pub use id::Id;

use std::time::Duration;

/// World rectangle. At zoom 1x one world unit is one pixel.
pub const WORLD_W: f64 = 2560.0;
pub const WORLD_H: f64 = 1600.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Stays when the stroke is changed. None while it is not a part of a drawing.
    pub id: Id,
    /// World space.
    pub points: Vec<[f32; 2]>,
    /// World units.
    pub width: f32,
    /// RGBA, straight alpha.
    pub color: [u8; 4],
    /// Factor on `width` per point, at most 1. Empty = constant width.
    pub pressure: Vec<f32>,
    /// The points are control points of a curve (see `curve`), not corners of a polyline.
    pub curve: bool,
    /// Where the curve leaves each point to, relative to it: to the previous point, then to the
    /// next one. Empty = as a Catmull-Rom spline has it. Only parts cut out by `deep` have them.
    pub handles: Vec<[f32; 4]>,
    /// What it is besides a line.
    pub extra: Option<std::sync::Arc<Extra>>,
}

impl Stroke {
    /// Rounds the points to a grid with 1,024 to 2,048 steps per width, so that they take little
    /// space in a file. The steps are powers of two: every point of the grid is an f32, and doing it
    /// again changes nothing.
    pub fn tidy(&mut self) {
        let step = (f64::from(self.width).log2().floor() - 10.0).exp2();
        if step > 0.0 && step.is_finite() {
            for v in self.points.iter_mut().flatten() {
                *v = ((f64::from(*v) / step).round() * step) as f32;
            }
        }
    }

    pub fn pressure_at(&self, point: usize) -> f32 {
        self.pressure.get(point).copied().unwrap_or(1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The backend rebuilds everything from `Stroke` data each frame.
    Immediate,
    /// The backend may keep prepared vector objects, but no rasterized output.
    Retained,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Immediate => "immediate",
            Mode::Retained => "retained",
        }
    }
}

pub struct Frame<'a> {
    pub strokes: &'a [Stroke],
    /// Stroke indices after harness-side culling, in draw order.
    pub visible: &'a [u32],
    /// Affine transform `[a, b, c, d, e, f]`: x' = a*x + c*y + e, y' = b*x + d*y + f.
    pub world_to_px: [f64; 6],
    /// First stroke index that changed since the last frame. Retained state from this
    /// index on is stale, and `strokes` may have become longer or shorter.
    pub changed_from: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    /// Building the scene / issuing draw calls.
    pub cpu_encode: Duration,
    /// Flush and submit.
    pub cpu_submit: Duration,
    /// GPU timestamps, where the API exposes them.
    pub gpu: Option<Duration>,
    /// Render passes over the target needed for this frame (1 unless a backend limit forces a split).
    pub batches: u32,
}

pub trait Renderer {
    fn name(&self) -> &'static str;
    fn version(&self) -> String;
    /// Every option that matters for the result, for `env.json`.
    fn options(&self) -> Vec<(String, String)>;
    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()>;
    /// Called once per dataset and mode. Replaces all state from an earlier call.
    fn load(&mut self, strokes: &[Stroke], mode: Mode);
    /// Encodes and submits one frame on a white background.
    /// Returns once all commands are submitted.
    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats>;
    /// Blocks until the GPU has finished the submitted frame.
    fn finish(&mut self);
    /// RGBA8 readback for the correctness check. Never called inside a timed loop.
    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>>;
    fn gpu_memory_bytes(&self) -> Option<u64>;
    /// Backend-specific numbers about the last frame, such as `segments_drawn`.
    fn metrics(&self) -> Vec<(&'static str, f64)> {
        Vec::new()
    }
    /// Whether work continues in the background after `finish()`, so the next frame may differ.
    fn busy(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidy_points_stay_where_they_are() {
        for width in [1e-6, 0.7, 3.0, 4096.0f32] {
            let mut s = Stroke {
                points: (0..200)
                    .map(|i| [i as f32 * 0.317, -1e4 + i as f32])
                    .collect(),
                width,
                color: [0, 0, 0, 255],
                pressure: Vec::new(),
                curve: true,
                handles: Vec::new(),
                id: Id::NONE,
                extra: None,
            };
            let before = s.clone();
            s.tidy();
            for (a, b) in before.points.iter().zip(&s.points) {
                assert!((0..2).all(|i| (a[i] - b[i]).abs() <= width / 2048.0));
            }
            let once = s.clone();
            s.tidy();
            assert_eq!(s, once);
        }
    }
}
