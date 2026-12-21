//! Strokes as curves: a Catmull-Rom spline through the control points, flattened to a polyline
//! for a tolerance.

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The cubic Bezier between control points `i` and `i + 1`.
pub fn cubic(points: &[[f32; 2]], i: usize) -> [P; 4] {
    let at = |i: usize| points[i].map(f64::from);
    let (p0, p1) = (at(i), at(i + 1));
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
/// line that replaces it. One pass, no allocation.
struct Simplifier<F> {
    tol: f64,
    anchor: P,
    last: P,
    pending: bool,
    /// Directions from the anchor that stay within `tol` of all points since then.
    window: Option<[P; 2]>,
    farthest: f64,
    emit: F,
}

impl<F: FnMut(P)> Simplifier<F> {
    fn new(tol: f64, first: P, mut emit: F) -> Self {
        emit(first);
        Self {
            tol,
            anchor: first,
            last: first,
            pending: false,
            window: None,
            farthest: 0.0,
            emit,
        }
    }

    fn push(&mut self, p: P) {
        if self.tol <= 0.0 {
            (self.emit)(p);
            return;
        }
        if !self.accept(p) {
            (self.emit)(self.last);
            self.anchor = self.last;
            self.window = None;
            self.farthest = 0.0;
            self.accept(p);
        }
        self.last = p;
        self.pending = true;
    }

    /// Whether one line from the anchor to `p` can still replace everything in between.
    fn accept(&mut self, p: P) -> bool {
        let v = sub(p, self.anchor);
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
            (self.emit)(self.last);
        }
    }
}

/// Flattens a whole stroke so that it stays within `tol`.
pub fn flatten(points: &[[f32; 2]], tol: f64, emit: impl FnMut(P)) {
    // At most a quarter of the tolerance for cutting the curve into lines, the rest for dropping
    // points. A finer cut costs little once most of its points are dropped again.
    let cut = (tol * 0.25).min(0.15);
    flatten_part(points, 0, points.len() - 1, cut, tol - cut, emit);
}

/// Number of lines that stay within `cut` of the cubic. Its distance from n chords is at most
/// 6 * bend / (8 n^2).
fn lines([a, b, c, d]: &[P; 4], cut: f64) -> usize {
    let bend = |p: &P, q: &P, r: &P| (p[0] - 2.0 * q[0] + r[0]).hypot(p[1] - 2.0 * q[1] + r[1]);
    (0.75 * bend(a, b, c).max(bend(b, c, d)) / cut)
        .sqrt()
        .ceil()
        .max(1.0) as usize
}

fn eval([a, b, c, d]: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|x| w[0] * a[x] + w[1] * b[x] + w[2] * c[x] + w[3] * d[x])
}

/// The flattened neighbours of a piece: the last vertex before control point `from` and the first
/// one after `to`, as `flatten_part` emits them there with `drop` = 0.
pub fn neighbours(points: &[[f32; 2]], from: usize, to: usize, cut: f64) -> [Option<P>; 2] {
    let vertex = |i: usize, last: bool| {
        let q = cubic(points, i);
        let n = lines(&q, cut);
        match (n, last) {
            (1, true) => q[0],
            (1, false) => q[3],
            _ => eval(&q, if last { n - 1 } else { 1 } as f64 / n as f64),
        }
    };
    [
        (from > 0).then(|| vertex(from - 1, true)),
        (to + 1 < points.len()).then(|| vertex(to, false)),
    ]
}

/// Flattens the curve over control points `from..=to` into lines within `cut` of it, then drops
/// vertices within `drop` of the result. The first and the last control point are always kept.
pub fn flatten_part(
    points: &[[f32; 2]],
    from: usize,
    to: usize,
    cut: f64,
    drop: f64,
    emit: impl FnMut(P),
) {
    let mut out = Simplifier::new(drop, points[from].map(f64::from), emit);
    for i in from..to {
        let q = cubic(points, i);
        let n = lines(&q, cut);
        for k in 1..n {
            out.push(eval(&q, k as f64 / n as f64));
        }
        out.push(q[3]);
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
            flatten(&s.points, 1e-4, |p| fine.push(p));
            for tol in [4.0, 1.0, 0.25, 0.02] {
                let mut line = Vec::new();
                flatten(&s.points, tol, |p| line.push(p));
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
}
