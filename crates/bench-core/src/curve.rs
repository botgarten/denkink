//! Strokes as curves: a Catmull-Rom spline through the control points, flattened to a polyline
//! for a tolerance.

use crate::Stroke;

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The cubic Bezier between control points `i` and `i + 1`.
pub fn cubic(s: &Stroke, i: usize) -> [P; 4] {
    let points = &s.points;
    let at = |i: usize| points[i].map(f64::from);
    let (p0, p1) = (at(i), at(i + 1));
    if !s.handles.is_empty() {
        let (h0, h1) = (s.handles[i].map(f64::from), s.handles[i + 1].map(f64::from));
        return [
            p0,
            [p0[0] + h0[2], p0[1] + h0[3]],
            [p1[0] + h1[0], p1[1] + h1[1]],
            p1,
        ];
    }
    let before = at(i.saturating_sub(1));
    let after = at((i + 2).min(points.len() - 1));
    let third = |k: usize| {
        (
            (p1[k] - before[k]) / 6.0 + p0[k],
            p1[k] - (after[k] - p0[k]) / 6.0,
        )
    };
    let ((ax, bx), (ay, by)) = (third(0), third(1));
    [p0, [ax, ay], [bx, by], p1]
}

/// Keeps a subset of the points it is given such that every dropped one lies within `tol` of the
/// line that replaces it, and its radius within `radius_tol` of the interpolated one. The outline
/// then moves by at most the sum of both. One pass, no allocation.
struct Simplifier<F> {
    tol: f64,
    radius_tol: f64,
    /// Width factors times this are radii.
    radius: f64,
    anchor: (P, f64),
    last: (P, f64),
    pending: bool,
    /// Directions from the anchor that stay within `tol` of all points since then.
    window: Option<[P; 2]>,
    /// Changes of the radius per length that stay within `radius_tol` of them.
    slopes: [f64; 2],
    farthest: f64,
    emit: F,
}

const ANY_SLOPE: [f64; 2] = [f64::MIN, f64::MAX];

impl<F: FnMut(P, f64)> Simplifier<F> {
    fn new(tol: f64, radius_tol: f64, radius: f64, first: (P, f64), mut emit: F) -> Self {
        emit(first.0, first.1);
        Self {
            tol,
            radius_tol,
            radius,
            anchor: first,
            last: first,
            pending: false,
            window: None,
            slopes: ANY_SLOPE,
            farthest: 0.0,
            emit,
        }
    }

    fn push(&mut self, p: P, width: f64) {
        if self.tol <= 0.0 {
            (self.emit)(p, width);
            return;
        }
        if !self.accept(p, width) {
            (self.emit)(self.last.0, self.last.1);
            self.anchor = self.last;
            self.window = None;
            self.slopes = ANY_SLOPE;
            self.farthest = 0.0;
            if !self.accept(p, width) {
                // The width jumps at one place, so both points stay.
                (self.emit)(p, width);
                (self.anchor, self.last) = ((p, width), (p, width));
                self.pending = false;
                return;
            }
        }
        self.last = (p, width);
        self.pending = true;
    }

    /// Whether one line from the anchor to `p` can still replace everything in between.
    fn accept(&mut self, p: P, width: f64) -> bool {
        let v = sub(p, self.anchor.0);
        let d2 = v[0] * v[0] + v[1] * v[1];
        if let Some([lo, hi]) = self.window
            && (cross(lo, v) < 0.0 || cross(v, hi) < 0.0)
        {
            return false;
        }
        // The stroke turned back: the line to `p` would miss its farthest part.
        let back = self.farthest - self.tol;
        if back > 0.0 && d2 < back * back {
            return false;
        }
        if self.radius > 0.0 {
            let (d, change) = (d2.sqrt(), (width - self.anchor.1) * self.radius);
            if d > 0.0 {
                let slope = change / d;
                if slope < self.slopes[0] || slope > self.slopes[1] {
                    return false;
                }
                let [lo, hi] = [-1.0, 1.0].map(|side| (change + side * self.radius_tol) / d);
                self.slopes = [self.slopes[0].max(lo), self.slopes[1].min(hi)];
            } else if change.abs() > self.radius_tol {
                return false;
            }
        }
        if d2 > self.tol * self.tol {
            let (s, t) = ((d2 - self.tol * self.tol).sqrt(), self.tol);
            let lo = [v[0] * s + v[1] * t, v[1] * s - v[0] * t];
            let hi = [v[0] * s - v[1] * t, v[1] * s + v[0] * t];
            self.window = Some(match self.window {
                None => [lo, hi],
                Some([l, h]) => [
                    if cross(l, lo) > 0.0 { lo } else { l },
                    if cross(hi, h) > 0.0 { hi } else { h },
                ],
            });
            self.farthest = self.farthest.max(d2.sqrt());
        }
        true
    }

    fn finish(mut self) {
        if self.pending {
            (self.emit)(self.last.0, self.last.1);
        }
    }
}

/// How far flattening may move the outline of a stroke, split by cause.
#[derive(Clone, Copy)]
pub struct Tolerance {
    /// For cutting the curve into lines.
    pub cut: f64,
    /// For dropping points.
    pub drop: f64,
    /// For the radius at dropped points.
    pub radius: f64,
}

impl Tolerance {
    /// Cuts only, and keeps every vertex.
    pub fn cut(cut: f64) -> Self {
        Self {
            cut,
            drop: 0.0,
            radius: 0.0,
        }
    }
}

/// Flattens a whole stroke so that its outline stays within `tol`. `emit` gets each vertex and its
/// width factor.
pub fn flatten(s: &Stroke, tol: f64, emit: impl FnMut(P, f64)) {
    // At most a quarter of the tolerance for cutting the curve into lines, the rest for dropping
    // points. A finer cut costs little once most of its points are dropped again.
    flatten_with(s, tol, (tol * 0.25).min(0.15), emit);
}

/// The same for a stroke that may be so large that a finer cut would cost much.
pub fn flatten_large(s: &Stroke, tol: f64, emit: impl FnMut(P, f64)) {
    flatten_with(s, tol, tol * 0.25, emit);
}

fn flatten_with(s: &Stroke, tol: f64, cut: f64, emit: impl FnMut(P, f64)) {
    let rest = tol - cut;
    // The radius changes slowly, so a small share for it costs the fewest points.
    let radius = if s.pressure.is_empty() {
        0.0
    } else {
        rest * 0.15
    };
    let t = Tolerance {
        cut,
        drop: rest - radius,
        radius,
    };
    flatten_part(s, 0, s.points.len() - 1, t, emit);
}

/// Number of lines that stay within `cut` of the cubic. Its distance from n chords is at most
/// 6 * bend / (8 n^2).
fn lines([a, b, c, d]: &[P; 4], cut: f64) -> usize {
    let bend = |p: &P, q: &P, r: &P| (p[0] - 2.0 * q[0] + r[0]).hypot(p[1] - 2.0 * q[1] + r[1]);
    (0.75 * bend(a, b, c).max(bend(b, c, d)) / cut)
        .sqrt()
        .ceil()
        // Whatever a file may hold, this must come to an end.
        .max(1.0)
        .min(65536.0) as usize
}

fn eval([a, b, c, d]: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|x| w[0] * a[x] + w[1] * b[x] + w[2] * c[x] + w[3] * d[x])
}

/// The flattened neighbours of a piece: the last vertex before control point `from` and the first
/// one after `to`, as `flatten_part` emits them there with `drop` = 0.
pub fn neighbours(s: &Stroke, from: usize, to: usize, cut: f64) -> [Option<P>; 2] {
    let vertex = |i: usize, last: bool| {
        let q = cubic(s, i);
        let n = lines(&q, cut);
        match (n, last) {
            (1, true) => q[0],
            (1, false) => q[3],
            _ => eval(&q, if last { n - 1 } else { 1 } as f64 / n as f64),
        }
    };
    [
        (from > 0).then(|| vertex(from - 1, true)),
        (to + 1 < s.points.len()).then(|| vertex(to, false)),
    ]
}

/// Flattens the curve over control points `from..=to`. The first and the last one are always kept.
pub fn flatten_part(s: &Stroke, from: usize, to: usize, tol: Tolerance, emit: impl FnMut(P, f64)) {
    let width = |i: usize| f64::from(s.pressure_at(i));
    let radius = if s.pressure.is_empty() {
        0.0
    } else {
        f64::from(s.width) / 2.0
    };
    let first = (s.points[from].map(f64::from), width(from));
    let mut out = Simplifier::new(tol.drop, tol.radius, radius, first, emit);
    for i in from..to {
        let q = cubic(s, i);
        let n = lines(&q, tol.cut);
        let (a, b) = (width(i), width(i + 1));
        for k in 1..n {
            let t = k as f64 / n as f64;
            out.push(eval(&q, t), a + (b - a) * t);
        }
        out.push(q[3], b);
    }
    out.finish();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::generate;

    fn distance(p: P, a: P, b: P) -> f64 {
        let (v, w) = (sub(b, a), sub(p, a));
        let t =
            ((w[0] * v[0] + w[1] * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-300)).clamp(0.0, 1.0);
        (w[0] - v[0] * t).hypot(w[1] - v[1] * t)
    }

    #[test]
    fn stays_within_tolerance() {
        for s in generate(40, 7, false) {
            let mut fine = Vec::new();
            flatten(&s, 1e-4, |p, _| fine.push(p));
            for tol in [4.0, 1.0, 0.25, 0.02] {
                let mut line = Vec::new();
                flatten(&s, tol, |p, _| line.push(p));
                assert_eq!(line[0], fine[0]);
                assert_eq!(line.last(), fine.last());
                for &p in &fine {
                    let d = line
                        .windows(2)
                        .map(|w| distance(p, w[0], w[1]))
                        .fold(f64::MAX, f64::min);
                    assert!(d <= tol * 1.001 + 1e-4, "{d} > {tol}");
                }
            }
        }
    }

    /// Seen from deep in the drawing, such a stroke is a million times as wide as the view, and all of its lines cover it.
    #[test]
    fn light_from_far_above_has_few_lines() {
        use crate::HALO_BESIDE;
        use crate::deep::{Place, REACH, derive};
        let mut s = generate(1, 7, false).remove(0);
        s.points = (0..1500)
            .map(|i| {
                let a = i as f32 * 0.05;
                let r = 120.0 + 60.0 * (a * 0.31).sin();
                [r * a.cos(), r * a.sin()]
            })
            .collect();
        s.width = 6.0;
        s.set_extra(|e| e.glow = true);
        let (from, at) = (Place::root(), [121.0, 9.0]);
        let to = from.deeper(at).deeper([0.0; 2]);
        let (parts, _) = derive(&s, &from.to(&to), REACH);
        assert!(!parts.is_empty());
        for p in parts {
            let tol = f64::from(p.width * p.spread() / 2.0) * HALO_BESIDE;
            let mut fine = Vec::new();
            flatten(&p, 4.0, |p, _| fine.push(p));
            let mut line = Vec::new();
            flatten_large(&p, tol, |p, _| line.push(p));
            assert!(line.len() < 200, "{} of {}", line.len(), fine.len());
            for &p in fine.iter().step_by(97) {
                let near = line.windows(2).map(|w| distance(p, w[0], w[1]));
                assert!(near.fold(f64::MAX, f64::min) <= tol * 1.001 + 4.0);
            }
        }
    }

    /// Outlines agree if every fine disc fits into the simplified stroke, enlarged by the tolerance,
    /// and is not much smaller than it there.
    #[test]
    fn outline_stays_within_tolerance() {
        let mut strokes = generate(40, 7, false);
        crate::workload::taper(&mut strokes);
        for s in strokes {
            let r = f64::from(s.width) / 2.0;
            let mut fine = Vec::new();
            flatten(&s, 1e-4, |p, w| fine.push((p, w * r)));
            for tol in [4.0, 1.0, 0.25, 0.02] {
                let mut line = Vec::new();
                flatten(&s, tol, |p, w| line.push((p, w * r)));
                assert!(line.len() <= fine.len());
                // The vertices are a subset in order, so each fine one belongs to one line.
                let mut k = 0;
                for &(p, radius) in &fine {
                    let error = |k: usize| {
                        let ((a, ra), (b, rb)) = (line[k], line[k + 1]);
                        let (v, w) = (sub(b, a), sub(p, a));
                        let d2 = (v[0] * v[0] + v[1] * v[1]).max(1e-300);
                        let t = ((w[0] * v[0] + w[1] * v[1]) / d2).clamp(0.0, 1.0);
                        distance(p, a, b) + (radius - (ra + (rb - ra) * t)).abs()
                    };
                    let best = (k..(k + 3).min(line.len() - 1))
                        .min_by(|&a, &b| error(a).total_cmp(&error(b)))
                        .expect("a line");
                    assert!(error(best) <= tol * 1.02 + 1e-4, "{} > {tol}", error(best));
                    k = best;
                }
            }
        }
    }
}
