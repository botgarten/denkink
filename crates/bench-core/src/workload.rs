use crate::{Id, Stroke, WORLD_H, WORLD_W};
use rand::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;

pub const STEP: f64 = 4.0;
pub const HEADING_SIGMA: f64 = 0.25;
/// Points of a finished stroke in the `append` scenario.
pub const APPEND_POINTS: usize = 200;

const PALETTE: [[u8; 3]; 8] = [
    [0x1b, 0x1b, 0x1f],
    [0xd6, 0x2f, 0x2f],
    [0x1f, 0x77, 0xb4],
    [0x2c, 0x9f, 0x4b],
    [0xf2, 0x9e, 0x1f],
    [0x7b, 0x4f, 0xb5],
    [0x12, 0x9a, 0x9a],
    [0xc2, 0x3b, 0x86],
];

struct Rng(ChaCha8Rng);

impl Rng {
    /// Uniform in [0, 1) with 53 bits. Written out so the sequence cannot change
    /// with a distribution implementation in `rand`.
    fn unit(&mut self) -> f64 {
        (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
    /// Box-Muller through `libm`, which is identical on every platform.
    fn gauss(&mut self) -> f64 {
        let u = 1.0 - self.unit();
        let v = self.unit();
        libm::sqrt(-2.0 * libm::log(u)) * libm::cos(std::f64::consts::TAU * v)
    }
}

fn stroke(rng: &mut Rng, points: Option<usize>, alpha: bool) -> Stroke {
    let mut x = rng.range(0.0, WORLD_W);
    let mut y = rng.range(0.0, WORLD_H);
    let n = 50 + (rng.unit() * 151.0) as usize;
    let n = points.unwrap_or(n);
    let mut heading = rng.range(0.0, std::f64::consts::TAU);
    let width = rng.range(1.5, 6.0) as f32;
    let [r, g, b] = PALETTE[(rng.unit() * 8.0) as usize];
    let translucent = rng.unit() < 0.25;
    let a = if alpha && translucent { 128 } else { 255 };
    let mut pts = Vec::with_capacity(n);
    pts.push([x as f32, y as f32]);
    for _ in 1..n {
        heading += HEADING_SIGMA * rng.gauss();
        x += STEP * libm::cos(heading);
        y += STEP * libm::sin(heading);
        pts.push([x as f32, y as f32]);
    }
    Stroke {
        points: pts,
        width,
        color: [r, g, b, a],
        pressure: Vec::new(),
        curve: false,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
    }
}

/// The first `n` strokes of the dataset. A smaller dataset is a prefix of a larger one.
pub fn generate(n: usize, seed: u64, alpha: bool) -> Vec<Stroke> {
    let mut rng = Rng(ChaCha8Rng::seed_from_u64(seed));
    (0..n).map(|_| stroke(&mut rng, None, alpha)).collect()
}

/// Thin ends, thick in the middle: `(0.4 + 0.6 * sin^2(pi t)) / 0.7` times the width, with `t` along
/// the stroke. The mean width stays the same. `width` becomes the largest one.
pub fn taper(strokes: &mut [Stroke]) {
    for s in strokes {
        let last = (s.points.len() - 1) as f64;
        s.width /= 0.7;
        s.pressure = (0..s.points.len())
            .map(|i| {
                let x = libm::sin(std::f64::consts::PI * i as f64 / last);
                (0.4 + 0.6 * x * x) as f32
            })
            .collect();
    }
}

/// Full-length strokes that the `append` scenario reveals point by point.
pub fn generate_append(n: usize, seed: u64) -> Vec<Stroke> {
    let mut rng = Rng(ChaCha8Rng::seed_from_u64(seed ^ 0xA99E_4D00));
    (0..n)
        .map(|_| stroke(&mut rng, Some(APPEND_POINTS), false))
        .collect()
}

/// State of the `append` scenario at `frame`: number of started strokes, and points in
/// the last one. Every stroke starts with 2 points, the shortest one that has a length.
pub fn append_state(frame: usize) -> (usize, usize) {
    let per_stroke = APPEND_POINTS - 1;
    (frame / per_stroke + 1, frame % per_stroke + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_prefix_stable() {
        let a = generate(200, 42, false);
        assert_eq!(a, generate(200, 42, false));
        assert_eq!(a[..50], generate(50, 42, false)[..]);
        assert_ne!(a, generate(200, 43, false));
    }

    #[test]
    fn matches_the_spec() {
        let s = generate(5_000, 42, false);
        let pts: usize = s.iter().map(|s| s.points.len()).sum();
        let mean = pts as f64 / s.len() as f64;
        assert!((mean - 125.0).abs() < 3.0, "mean points {mean}");
        for s in &s {
            assert!((50..=200).contains(&s.points.len()));
            assert!((1.5..=6.0).contains(&s.width));
            assert_eq!(s.color[3], 255);
            let [x, y] = s.points[0];
            assert!((0.0..=WORLD_W as f32).contains(&x) && (0.0..=WORLD_H as f32).contains(&y));
            for w in s.points.windows(2) {
                let d = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                assert!((d - 4.0).abs() < 0.01, "step {d}");
            }
        }
    }

    #[test]
    fn alpha_changes_only_alpha() {
        let a = generate(4_000, 42, false);
        let b = generate(4_000, 42, true);
        let half = b.iter().filter(|s| s.color[3] == 128).count() as f64 / 4_000.0;
        assert!((half - 0.25).abs() < 0.03);
        assert!(
            a.iter()
                .zip(&b)
                .all(|(a, b)| a.points == b.points && a.width == b.width)
        );
    }

    #[test]
    fn append_adds_one_point_per_frame() {
        assert_eq!(append_state(0), (1, 2));
        assert_eq!(append_state(198), (1, 200));
        assert_eq!(append_state(199), (2, 2));
    }
}
