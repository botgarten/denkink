//! Short motions that show what has changed. They only change what is seen, never what is kept: the
//! drawing has its new state at once or, if a stroke is still on its way, as soon as anything else
//! happens.

use bench_core::{Stroke, curve};

type P = [f64; 2];

/// Seconds until a drawn line has become a neat shape.
pub const SNAP: f64 = 0.34;
/// Seconds until something that was pulled comes to rest.
pub const SWING: f64 = 0.42;
/// Seconds until an arrow has found what it points at.
pub const AIM: f64 = 0.15;
/// Seconds until paper has another color, or a shape one inside of it.
pub const FADE: f64 = 0.24;
pub const SHADE: f64 = 0.34;
/// If the new picture is not there by then, the old one goes away anyway.
pub const PATIENCE: f64 = 0.6;

/// From 0 to 1, a little beyond and back.
pub fn spring(t: f64) -> f64 {
    if t >= 1.0 {
        return 1.0;
    }
    1.0 - (-4.6 * t).exp() * (5.4 * t).cos()
}

/// From 0 to 1, slower at both ends.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Out of its place and back, ever less, like a string. 0 at both ends.
pub fn swing(t: f64) -> f64 {
    if t >= 1.0 {
        return 0.0;
    }
    (-4.2 * t).exp() * (t * 2.25 * std::f64::consts::TAU).sin() * (1.0 - t)
}

/// So many places of a line and of the shape it becomes lie at the same part of their ways.
const PLACES: usize = 160;

/// A line on its way to a neat shape.
pub struct Morph {
    from: Vec<P>,
    widths: Vec<f64>,
}

/// Places at equal parts of the way along a stroke, with how wide it is there.
fn places(s: &Stroke) -> Vec<(P, f64)> {
    let mut line: Vec<(P, f64, f64)> = Vec::new();
    // Fine enough for what lasts a third of a second.
    curve::flatten(s, f64::from(s.width) * 0.1, |p, w| {
        let gone = line.last().map_or(0.0, |&(q, _, gone): &(P, f64, f64)| {
            gone + (p[0] - q[0]).hypot(p[1] - q[1])
        });
        line.push((p, w, gone));
    });
    let whole = line.last().map_or(0.0, |l| l.2);
    let mut k = 0;
    (0..PLACES)
        .map(|i| {
            let to = whole * i as f64 / (PLACES - 1) as f64;
            while k + 2 < line.len() && line[k + 1].2 < to {
                k += 1;
            }
            let (a, b) = (line[k], line[(k + 1).min(line.len() - 1)]);
            let t = ((to - a.2) / (b.2 - a.2).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let mix = |a: f64, b: f64| a + (b - a) * t;
            ([mix(a.0[0], b.0[0]), mix(a.0[1], b.0[1])], mix(a.1, b.1))
        })
        .collect()
}

impl Morph {
    pub fn new(from: &Stroke) -> Self {
        let (from, widths) = places(from).into_iter().unzip();
        Self { from, widths }
    }

    /// Lets it begin where the shape does, and go around it in the same direction.
    pub fn turn_to(&mut self, shape: &Stroke) {
        if !bench_core::area::is_closed(shape) {
            return;
        }
        let to = places(shape);
        // The last place is the first one again.
        let n = PLACES - 1;
        let at =
            |start: usize, back: bool, i: usize| (start + if back { n - i % n } else { i }) % n;
        let far = |start: usize, back: bool| -> f64 {
            let pairs = (0..n)
                .step_by(5)
                .map(|i| (self.from[at(start, back, i)], to[i].0));
            pairs
                .map(|(a, b)| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2))
                .sum()
        };
        let all = (0..n).flat_map(|start| [(start, false), (start, true)]);
        let best = all.min_by(|a, b| far(a.0, a.1).total_cmp(&far(b.0, b.1)));
        let Some((start, back)) = best else { return };
        self.from = (0..PLACES).map(|i| self.from[at(start, back, i)]).collect();
        self.widths = (0..PLACES)
            .map(|i| self.widths[at(start, back, i)])
            .collect();
    }

    /// `t`: 0 at the line, 1 at the shape, and more beyond it.
    pub fn at(&self, shape: &Stroke, t: f64) -> Stroke {
        let to = places(shape);
        let mix = |a: f64, b: f64| a + (b - a) * t;
        let points = self.from.iter().zip(&to);
        let points = points.map(|(a, b)| [0, 1].map(|i| mix(a[i], b.0[i]) as f32));
        let widths = self.widths.iter().zip(&to);
        Stroke {
            points: points.collect(),
            // Straight from place to place.
            handles: vec![[0.0; 4]; PLACES],
            pressure: if self.widths.iter().all(|w| *w == 1.0) {
                Vec::new()
            } else {
                widths
                    .map(|(a, b)| mix(*a, b.1).clamp(0.05, 1.0) as f32)
                    .collect()
            },
            curve: true,
            ..shape.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{self, Shape};
    use bench_core::Id;
    use std::f64::consts::TAU;

    fn line(points: Vec<[f32; 2]>) -> Stroke {
        Stroke {
            points,
            width: 2.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        }
    }

    #[test]
    fn motions_begin_and_end_at_rest() {
        assert_eq!((spring(0.0), spring(1.0)), (0.0, 1.0));
        assert!((spring(0.9999) - 1.0).abs() < 0.01);
        let most = (0..100)
            .map(|i| spring(f64::from(i) / 100.0))
            .fold(0.0, f64::max);
        assert!((1.02..1.12).contains(&most), "{most}");
        assert_eq!((swing(0.0), swing(1.0)), (0.0, 0.0));
        assert_eq!((ease(-1.0), ease(0.5), ease(2.0)), (0.0, 0.5, 1.0));
    }

    #[test]
    fn a_line_becomes_its_shape_on_the_shortest_way() {
        // Drawn from the top, against the direction of the neat one.
        let drawn = line(
            (0..=40)
                .map(|i| {
                    let (sin, cos) = (-TAU / 4.0 - f64::from(i) / 40.0 * TAU).sin_cos();
                    [cos * 103.0, sin * 98.0].map(|v| v as f32)
                })
                .collect(),
        );
        let mut neat = drawn.clone();
        shapes::put(&Shape::Ellipse([0.0; 2], [100.0; 2]), &mut neat);
        let mut m = Morph::new(&drawn);
        m.turn_to(&neat);
        for t in [0.0, 0.3, 0.7, 1.0, 1.07] {
            for p in m.at(&neat, t).points {
                let r = f64::from(p[0]).hypot(p[1].into());
                assert!((94.0..107.0).contains(&r), "{t}: {r}");
            }
        }
        let end = m.at(&neat, 1.0).points;
        let off = |p: &[f32; 2]| (f64::from(p[0]).hypot(p[1].into()) - 100.0).abs();
        assert!(end.iter().all(|p| off(p) < 0.6));
    }
}
