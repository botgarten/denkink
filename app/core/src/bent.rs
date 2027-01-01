//! Texts that are bent: where each place of a plain text goes. Letters are strokes, so they follow and stay sharp.
//!
//! Everything here is in heights of the letters, with y down and the first line of the text on 0.

use crate::font::Line;
use bench_core::{Form, Spiral};
use std::f64::consts::TAU;

type P = [f64; 2];

/// Above the line that the first row stands on, and below the last one.
pub const TOP: f64 = 0.86;
pub const LOW: f64 = 0.3;
/// No letter of a spiral is smaller than the first one divided by e to this, which is about 2^95.
const SMALLEST: f64 = 66.0;
/// A block has at least this size.
const LEAST: f64 = 0.4;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P, t: f64) -> P {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// The box of a plain text of this size: left, top, right, bottom.
pub fn around(size: P) -> [f64; 4] {
    [0.0, -TOP, size[0].max(LEAST), size[1] + LOW]
}

/// A block that does not bend anything.
pub fn plain(size: P) -> [P; 12] {
    let [x0, y0, x1, y1] = around(size);
    let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    straight(c)
}

/// With straight edges between these corners.
pub fn straight(c: [P; 4]) -> [P; 12] {
    std::array::from_fn(|i| {
        let (a, b) = (c[i / 3], c[(i / 3 + 1) % 4]);
        add(a, sub(b, a), (i % 3) as f64 / 3.0)
    })
}

/// Ready to ask where things go.
pub enum Bent {
    /// The edges, and the box that is put into them.
    Block([P; 12], [f64; 4]),
    /// Points along the line, and how long it is up to there.
    Line(Vec<(P, f64)>),
    Spiral(Turning),
}

pub struct Turning {
    radius: f64,
    angle: f64,
    /// How much it turns for each letter height, and how fast the letters shrink with that.
    turn: f64,
    less: f64,
}

impl Turning {
    /// `end`: how long the text is. A very long one shrinks more slowly, or its last letters would be smaller than any
    /// number, and then it is farther from the middle, so that its turns do not lie on each other.
    pub fn new(s: &Spiral, end: f64) -> Self {
        let (mut radius, mut shrink) = (f64::from(s.radius), f64::from(s.shrink));
        (radius, shrink) = (radius.max(1.0), shrink.clamp(0.05, 0.98));
        for _ in 0..40 {
            let turns = end / (TAU * radius);
            let most = (-SMALLEST / turns.max(1e-9)).exp();
            if shrink >= most {
                break;
            }
            shrink = most.min(0.995);
            radius = radius.max(1.45 / (1.0 - shrink));
        }
        let less = shrink.ln() / TAU;
        let way = if s.left { -1.0 } else { 1.0 };
        Self {
            radius,
            angle: s.angle.into(),
            turn: way / (radius * less.hypot(1.0)),
            less,
        }
    }

    /// How large a letter is there. As a power of e, because it becomes smaller than numbers can be.
    pub fn size(&self, x: f64) -> f64 {
        self.less * (x * self.turn).abs() * x.signum()
    }

    /// Where something is as seen from the middle, for letters that are as large as the first one.
    pub fn from_middle(&self, [x, y]: P) -> P {
        let (sin, cos) = (self.angle + x * self.turn).sin_cos();
        // Their feet point to the middle.
        let r = self.radius - y;
        [cos * r, sin * r]
    }

    fn at(&self, p: P) -> P {
        self.from_middle(p).map(|v| v * self.size(p[0]).exp())
    }

    /// How much farther along the text it is after one turn.
    pub fn round(&self) -> f64 {
        TAU / self.turn.abs()
    }

    fn back(&self, p: P) -> P {
        let r = len(p).max(1e-300);
        let first = (p[1].atan2(p[0]) - self.angle) / self.turn;
        let round = self.round();
        // The turn whose letters are nearest to there.
        let near = ((r / self.radius).ln() / self.less / self.turn.abs() - first) / round;
        let on = |k: f64| {
            let x = first + k * round;
            [x, self.radius - r / self.size(x).exp()]
        };
        let all = [near.floor() - 1.0, near.floor(), near.floor() + 1.0].map(on);
        let best = all
            .into_iter()
            .filter(|p| p[0] > -round)
            .min_by(|a, b| (a[1] + 0.3).abs().total_cmp(&(b[1] + 0.3).abs()));
        best.unwrap_or([0.0; 2])
    }
}

impl Bent {
    /// `size`: of the plain text.
    pub fn new(form: &Form, size: P) -> Self {
        match form {
            Form::Block(c) => Self::Block(c.map(|p| p.map(f64::from)), around(size)),
            Form::Line(points) => {
                let p: Vec<P> = points.iter().map(|p| p.map(f64::from)).collect();
                Self::Line(walk(&p))
            }
            Form::Spiral(s) => Self::Spiral(Turning::new(s, size[0])),
        }
    }

    /// Where a place of the plain text is now.
    pub fn at(&self, p: P) -> P {
        match self {
            Self::Block(c, [x0, y0, x1, y1]) => {
                let (u, v) = ((p[0] - x0) / (x1 - x0), (p[1] - y0) / (y1 - y0));
                block(c, u, v)
            }
            Self::Line(way) => {
                let (at, along) = on_line(way, p[0]);
                [at[0] - along[1] * p[1], at[1] + along[0] * p[1]]
            }
            Self::Spiral(s) => s.at(p),
        }
    }

    /// The place of the plain text that is here now.
    pub fn back(&self, p: P) -> P {
        match self {
            Self::Block(_, [x0, y0, x1, y1]) => {
                let at = |i: i32, n: i32, a: f64, b: f64| a + (b - a) * f64::from(i) / f64::from(n);
                let all = (0..=16).flat_map(|i| (0..=6).map(move |k| (i, k)));
                let all = all.map(|(i, k)| [at(i, 16, *x0, *x1), at(k, 6, *y0, *y1)]);
                let far = |q: &P| len(sub(self.at(*q), p));
                let first = all.min_by(|a, b| far(a).total_cmp(&far(b)));
                let mut q = first.unwrap_or([0.0; 2]);
                for _ in 0..12 {
                    let d = sub(p, self.at(q));
                    let [a, b] = self.ways(q);
                    let det = a[0] * b[1] - a[1] * b[0];
                    if det.abs() < 1e-9 {
                        break;
                    }
                    let step = [
                        (d[0] * b[1] - d[1] * b[0]) / det,
                        (a[0] * d[1] - a[1] * d[0]) / det,
                    ];
                    let most = (x1 - x0).max(y1 - y0) * 0.2;
                    q = add(q, step, (most / len(step).max(1e-12)).min(1.0));
                }
                q
            }
            Self::Line(way) => {
                let near = way.windows(2).map(|w| {
                    let d = sub(w[1].0, w[0].0);
                    let t = (dot(sub(p, w[0].0), d) / dot(d, d).max(1e-18)).clamp(0.0, 1.0);
                    let away = len(sub(p, add(w[0].0, d, t)));
                    (away, w[0].1 + (w[1].1 - w[0].1) * t)
                });
                let best = near.min_by(|a, b| a.0.total_cmp(&b.0));
                let mut x = best.map_or(0.0, |b| b.1);
                let (at, along) = on_line(way, x);
                let d = sub(p, at);
                let end = way.last().map_or(0.0, |w| w.1);
                // It goes on straight beyond its ends.
                if x <= 0.0 || x >= end {
                    x += dot(d, along);
                }
                [x, along[0] * d[1] - along[1] * d[0]]
            }
            Self::Spiral(s) => s.back(p),
        }
    }

    /// What becomes of a step to the right and of one down, at a place of the plain text.
    fn ways(&self, p: P) -> [P; 2] {
        const H: f64 = 1e-4;
        [[H, 0.0], [0.0, H]].map(|h| {
            let d = sub(self.at(add(p, h, 1.0)), self.at(add(p, h, -1.0)));
            d.map(|v| v / (2.0 * H))
        })
    }

    /// The edge of a plain text of this size, as it is now.
    pub fn edge(&self, size: P) -> Vec<P> {
        let [x0, y0, x1, y1] = around(size);
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        let parts = corners.windows(2).flat_map(|w| {
            let n = (len(sub(w[1], w[0])) * 2.0).clamp(8.0, 200.0) as u32;
            (0..n).map(move |i| add(w[0], sub(w[1], w[0]), f64::from(i) / f64::from(n)))
        });
        parts.map(|p| self.at(p)).collect()
    }
}

/// What makes a block of another size look the same, if it is only stretched or askew: then letters keep their size, and it
/// grows with them. None: its edges are curves, so the text fills what is there.
pub fn grown(c: &[[f32; 2]; 12], before: P, now: P) -> Option<[[f32; 2]; 12]> {
    let c = c.map(|p| p.map(f64::from));
    let even = straight([c[0], c[3], c[6], c[9]]);
    let size = len(sub(c[6], c[0])).max(len(sub(c[9], c[3])));
    let flat = c
        .iter()
        .zip(&even)
        .all(|(a, b)| len(sub(*a, *b)) < 0.002 * size);
    let skew = sub(add(c[0], c[6], 1.0), add(c[3], c[9], 1.0));
    if !flat || len(skew) > 0.004 * size {
        return None;
    }
    let ([x0, y0, x1, y1], [a0, b0, a1, b1]) = (around(before), around(now));
    let right = sub(c[3], c[0]).map(|v| v / (x1 - x0));
    let down = sub(c[9], c[0]).map(|v| v / (y1 - y0));
    let at = |x: f64, y: f64| add(add(c[0], right, x - x0), down, y - y0);
    let new = straight([at(a0, b0), at(a1, b0), at(a1, b1), at(a0, b1)]);
    Some(new.map(|p| p.map(|v| v as f32)))
}

/// A place in a block whose edges are curves. After Coons.
fn block(c: &[P; 12], u: f64, v: f64) -> P {
    let curve = |i: usize, t: f64| {
        let z = [c[i], c[i + 1], c[i + 2], c[(i + 3) % 12]];
        crate::middle::on(&z, t)
    };
    let (top, right) = (curve(0, u), curve(3, v));
    let (low, left) = (curve(6, 1.0 - u), curve(9, 1.0 - v));
    [0, 1].map(|k| {
        let edges = top[k] * (1.0 - v) + low[k] * v + left[k] * (1.0 - u) + right[k] * u;
        let corners = (c[0][k] * (1.0 - u) + c[3][k] * u) * (1.0 - v)
            + (c[9][k] * (1.0 - u) + c[6][k] * u) * v;
        edges - corners
    })
}

/// A smooth line through some points, as short straight parts.
fn walk(p: &[P]) -> Vec<(P, f64)> {
    let Some(first) = p.first() else {
        return vec![([0.0; 2], 0.0), ([1.0, 0.0], 1.0)];
    };
    let mut out = vec![(*first, 0.0)];
    let closed = p.len() > 3 && len(sub(p[0], p[p.len() - 1])) < 1e-3;
    let n = p.len();
    for i in 1..n {
        let (a, b) = (p[i - 1], p[i]);
        let before = match i {
            1 if closed => p[n - 2],
            1 => add(a, sub(b, a), -1.0),
            _ => p[i - 2],
        };
        let after = match i {
            i if i + 1 < n => p[i + 1],
            _ if closed => p[1],
            _ => add(b, sub(b, a), 1.0),
        };
        // How far the line is led depends on how far the points are from each other, so that it makes no loops.
        let l = len(sub(b, a));
        let way = |from: P, to: P| {
            let d = sub(to, from);
            d.map(|v| v / len(d).max(1e-12) * l / 3.0)
        };
        let z = [
            a,
            add(a, way(before, b), 1.0),
            add(b, way(a, after), -1.0),
            b,
        ];
        let parts = (l * 4.0).clamp(4.0, 64.0) as u32;
        for k in 1..=parts {
            let q = crate::middle::on(&z, f64::from(k) / f64::from(parts));
            let (last, gone) = out[out.len() - 1];
            let step = len(sub(q, last));
            if step > 1e-9 {
                out.push((q, gone + step));
            }
        }
    }
    if out.len() < 2 {
        out.push((add(*first, [1.0, 0.0], 1.0), 1.0));
    }
    out
}

/// A line of a form that is so long as the text, through these points, with its middle at `middle`.
pub fn fitted(points: &[P], wide: f64, middle: P) -> Vec<[f32; 2]> {
    let by = wide / walk(points).last().map_or(1.0, |w| w.1).max(1e-9);
    let edge = |i: usize, f: fn(f64, f64) -> f64| points.iter().map(|p| p[i]).reduce(f);
    let mid = [0, 1].map(|i| {
        let (a, b) = (edge(i, f64::min), edge(i, f64::max));
        (a.unwrap_or(0.0) + b.unwrap_or(0.0)) / 2.0
    });
    let put = |p: &P| [0, 1].map(|i| ((p[i] - mid[i]) * by + middle[i]) as f32);
    points.iter().map(put).collect()
}

/// How long the line of a form is.
pub fn long(points: &[[f32; 2]]) -> f64 {
    let p: Vec<P> = points.iter().map(|p| p.map(f64::from)).collect();
    walk(&p).last().map_or(0.0, |w| w.1)
}

/// The place so far along a line, and the direction there. It goes on straight beyond its ends.
fn on_line(way: &[(P, f64)], x: f64) -> (P, P) {
    let i = way.partition_point(|w| w.1 < x).clamp(1, way.len() - 1);
    let (a, b) = (way[i - 1], way[i]);
    let d = sub(b.0, a.0);
    let along = d.map(|v| v / len(d).max(1e-12));
    // From the middle of one part to that of the next one, so that letters do not jump.
    let turned = |k: usize| {
        let d = sub(way[k].0, way[k - 1].0);
        d.map(|v| v / len(d).max(1e-12))
    };
    let t = ((x - a.1) / (b.1 - a.1).max(1e-12)).clamp(0.0, 1.0);
    let (other, part) = if t < 0.5 {
        (if i > 1 { turned(i - 1) } else { along }, 0.5 - t)
    } else {
        (
            if i + 1 < way.len() {
                turned(i + 1)
            } else {
                along
            },
            t - 0.5,
        )
    };
    let mixed = [0, 1].map(|k| along[k] * (1.0 - part) + other[k] * part);
    let mixed = mixed.map(|v| v / len(mixed).max(1e-12));
    (add(a.0, along, x - a.1), mixed)
}

/// A line of a letter in its new place. `at`: where places of the plain text go.
pub fn line(l: &Line, at: impl Fn(P) -> P) -> Line {
    const H: f64 = 1e-4;
    let ways = |p: P| {
        [[H, 0.0], [0.0, H]].map(|h| {
            let d = sub(at(add(p, h, 1.0)), at(add(p, h, -1.0)));
            d.map(|v| v / (2.0 * H))
        })
    };
    // Lines do not become thicker in the direction in which a block is stretched.
    let smaller = |[a, b]: [P; 2]| {
        let (sum, det) = (dot(a, a) + dot(b, b), a[0] * b[1] - a[1] * b[0]);
        let root = (sum * sum - 4.0 * det * det).max(0.0).sqrt();
        ((sum - root) / 2.0).max(0.0).sqrt()
    };
    let Some(first) = l.points.first() else {
        return l.clone();
    };
    if l.emoji.is_some() {
        // A picture stays a square. It is turned and as large as there is room.
        let mid = add(*first, sub(l.points[2], *first), 0.5);
        let way = ways(mid);
        let (by, angle) = (smaller(way), way[0][1].atan2(way[0][0]));
        let (sin, cos) = angle.sin_cos();
        let there = at(mid);
        let put = |p: &P| {
            let [x, y] = sub(*p, mid).map(|v| v * by);
            [there[0] + x * cos - y * sin, there[1] + x * sin + y * cos]
        };
        return Line {
            points: l.points.iter().map(put).collect(),
            ..l.clone()
        };
    }
    let mut out = Line {
        points: vec![at(*first)],
        handles: vec![[0.0; 4]],
        emoji: None,
        thick: 0.0,
    };
    let mut thick = 0.0;
    let mut count = 0.0;
    for i in 1..l.points.len() {
        let (a, b) = (l.points[i - 1], l.points[i]);
        let (h, k) = (l.handles[i - 1], l.handles[i]);
        let straight = h[2] == 0.0 && h[3] == 0.0 && k[0] == 0.0 && k[1] == 0.0;
        let z = if straight {
            let d = sub(b, a);
            [a, add(a, d, 1.0 / 3.0), add(a, d, 2.0 / 3.0), b]
        } else {
            [a, add(a, [h[2], h[3]], 1.0), add(b, [k[0], k[1]], 1.0), b]
        };
        let long: f64 = z.windows(2).map(|w| len(sub(w[1], w[0]))).sum();
        let n = (long / 0.28).ceil().clamp(1.0, 12.0);
        let speed = |t: f64| {
            let u = 1.0 - t;
            [0, 1].map(|k| {
                let d = |i: usize| z[i + 1][k] - z[i][k];
                (u * u * d(0) + 2.0 * u * t * d(1) + t * t * d(2)) / n
            })
        };
        let led = |p: P, d: P| {
            let [x, y] = ways(p);
            [x[0] * d[0] + y[0] * d[1], x[1] * d[0] + y[1] * d[1]]
        };
        for m in 0..n as u32 {
            let (s, t) = (f64::from(m) / n, f64::from(m + 1) / n);
            let (p, q) = (crate::middle::on(&z, s), crate::middle::on(&z, t));
            let leaves = led(p, speed(s));
            let comes = led(q, speed(t));
            let last = out.handles.len() - 1;
            (out.handles[last][2], out.handles[last][3]) = (leaves[0], leaves[1]);
            out.points.push(at(q));
            out.handles.push([-comes[0], -comes[1], 0.0, 0.0]);
            thick += smaller(ways(add(p, sub(q, p), 0.5)));
            count += 1.0;
        }
    }
    out.thick = l.thick
        * if count > 0.0 {
            thick / count
        } else {
            smaller(ways(*first))
        };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: P, b: P, by: f64) -> bool {
        len(sub(a, b)) < by
    }

    #[test]
    fn a_plain_block_changes_nothing() {
        let size = [7.0, 2.8];
        let b = Bent::new(&Form::Block(plain(size).map(|p| p.map(|v| v as f32))), size);
        for p in [[0.0, 0.0], [3.3, 1.0], [7.0, 3.1]] {
            assert!(near(b.at(p), p, 1e-5), "{:?}", b.at(p));
        }
    }

    #[test]
    fn every_place_is_found_again() {
        let size = [9.0, 1.4];
        let mut c = plain(size);
        (c[1][1], c[2][1]) = (-3.0, -3.0);
        c[6] = [11.0, 4.0];
        let circle: Vec<[f32; 2]> = (0..=12)
            .map(|i| (i as f32 / 12.0 * 5.0).sin_cos())
            .map(|(s, c)| [s * 4.0, -c * 4.0])
            .collect();
        let forms = [
            Form::Block(c.map(|p| p.map(|v| v as f32))),
            Form::Line(circle),
            Form::Spiral(Spiral {
                radius: 6.0,
                angle: -1.0,
                shrink: 0.8,
                left: false,
            }),
            Form::Spiral(Spiral {
                radius: 9.0,
                angle: 2.0,
                shrink: 0.7,
                left: true,
            }),
        ];
        for f in &forms {
            let b = Bent::new(f, size);
            for p in [[0.5, 0.0], [4.0, -0.5], [8.5, 0.1]] {
                let q = b.back(b.at(p));
                assert!(near(q, p, 0.03), "{f:?}: {p:?} {q:?}");
            }
        }
        // Far inside as well.
        let b = Bent::new(&forms[2], size);
        for p in [[400.0, -0.4], [2000.0, 0.0]] {
            let q = b.back(b.at(p));
            assert!(near(q, p, 1e-6 * p[0] + 0.03), "{p:?} {q:?}");
        }
    }

    #[test]
    fn letters_stand_on_their_line() {
        let b = Bent::new(&Form::Line(vec![[0.0, 0.0], [0.0, 10.0]]), [5.0, 0.0]);
        // Down the line, and their heads to its right.
        assert!(near(b.at([3.0, 0.0]), [0.0, 3.0], 1e-6));
        assert!(near(b.at([3.0, -0.7]), [0.7, 3.0], 1e-6));
        assert!(near(b.at([12.0, 0.0]), [0.0, 12.0], 1e-6));
    }
}
