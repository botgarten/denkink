//! Neat shapes from what was drawn by hand, and arrows.

use crate::body::Body;
use bench_core::{Stroke, curve};
use std::f64::consts::TAU;

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn to_line(p: P, a: P, b: P) -> f64 {
    let (way, q) = (sub(b, a), sub(p, a));
    let long = way[0] * way[0] + way[1] * way[1];
    let t = ((q[0] * way[0] + q[1] * way[1]) / long.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    far(p, [a[0] + way[0] * t, a[1] + way[1] * t])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Corner to corner. Closed if it ends where it begins.
    Lines(Vec<P>),
    /// Middle and radii.
    Ellipse(P, P),
}

/// The fewest corners whose lines stay this close to all points.
fn corners(points: &[P], near: f64, out: &mut Vec<P>) {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return;
    };
    let inner = 1..points.len().saturating_sub(1);
    let worst = inner.max_by(|&i, &k| {
        let away = |i: usize| match far(a, b) {
            // Around a closed line, away from where it begins.
            d if d < near => far(points[i], a),
            _ => to_line(points[i], a, b),
        };
        away(i).total_cmp(&away(k))
    });
    let away = |p: P| {
        if far(a, b) < near {
            far(p, a)
        } else {
            to_line(p, a, b)
        }
    };
    match worst {
        Some(i) if away(points[i]) > near => {
            corners(&points[..=i], near, out);
            corners(&points[i..], near, out);
        }
        _ => out.push(a),
    }
}

/// How far points are from a closed or open line on average.
fn error(points: &[P], line: &[P]) -> f64 {
    let near = |p: &P| {
        let all = line.windows(2).map(|w| to_line(*p, w[0], w[1]));
        all.fold(f64::MAX, f64::min)
    };
    points.iter().map(near).sum::<f64>() / points.len() as f64
}

/// Turns a line that is nearly level or upright, so that it is.
fn straightened(a: P, b: P) -> P {
    let d = sub(b, a);
    let steep = d[1].abs().atan2(d[0].abs()).to_degrees();
    match steep {
        ..5.0 => [b[0], a[1]],
        85.0.. => [a[0], b[1]],
        _ => b,
    }
}

/// A rectangle from four corners that nearly are one.
fn rectangle(c: &[P]) -> Option<Vec<P>> {
    for i in 0..4 {
        let (u, v) = (sub(c[(i + 1) % 4], c[i]), sub(c[(i + 3) % 4], c[i]));
        let cos = (u[0] * v[0] + u[1] * v[1]) / (far(u, [0.0; 2]) * far(v, [0.0; 2])).max(1e-9);
        if cos.abs() > 0.36 {
            return None;
        }
    }
    let middle = [0, 1].map(|k| c.iter().map(|p| p[k]).sum::<f64>() / 4.0);
    let side = |i: usize| {
        let (a, b) = (
            sub(c[(i + 1) % 4], c[i]),
            sub(c[(i + 2) % 4], c[(i + 3) % 4]),
        );
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    };
    let (u, v) = (side(0), side(1));
    let (mut w, mut h) = (far(u, [0.0; 2]), far(v, [0.0; 2]));
    if (w / h).max(h / w) < 1.12 {
        w = (w + h) / 2.0;
        h = w;
    }
    // The direction of the longer side, snapped to a level one.
    let angle = if w >= h {
        u[1].atan2(u[0])
    } else {
        (-v[0]).atan2(v[1])
    };
    let quarter = TAU / 4.0;
    let turns = (angle / quarter).round();
    let angle = if (angle - turns * quarter).abs() < 0.14 {
        turns * quarter
    } else {
        angle
    };
    let (sin, cos) = angle.sin_cos();
    let hand = (u[0] * v[1] - u[1] * v[0]).signum();
    let at = |x: f64, y: f64| {
        let (x, y) = (x * w / 2.0, y * h / 2.0 * hand);
        [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
    };
    Some(vec![
        at(-1.0, -1.0),
        at(1.0, -1.0),
        at(1.0, 1.0),
        at(-1.0, 1.0),
        at(-1.0, -1.0),
    ])
}

/// What was probably meant. None if it is no shape, or too small to tell.
pub fn recognize(points: &[P], pt: f64) -> Option<Shape> {
    let long: f64 = points.windows(2).map(|w| far(w[0], w[1])).sum();
    if points.len() < 3 || long < 24.0 * pt {
        return None;
    }
    let (a, b) = (points[0], *points.last()?);
    if far(a, b) > long * 0.93 {
        return Some(Shape::Lines(vec![a, straightened(a, b)]));
    }
    let low = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::MAX, f64::min));
    let high = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::MIN, f64::max));
    let size = far(low, high);
    let closed = far(a, b) < (long * 0.16).max(10.0 * pt);
    let mut c = Vec::new();
    corners(points, size * 0.07, &mut c);
    c.push(b);
    if closed {
        let mut radii = [0, 1].map(|k| (high[k] - low[k]) / 2.0);
        let middle = [0, 1].map(|k| (high[k] + low[k]) / 2.0);
        let around = |i: u32| {
            let (sin, cos) = (f64::from(i) / 48.0 * TAU).sin_cos();
            [middle[0] + cos * radii[0], middle[1] + sin * radii[1]]
        };
        let ring: Vec<P> = (0..=48).map(around).collect();
        let round = error(points, &ring);
        // Where it begins is a corner only if the line bends there.
        c.pop();
        let near = |a: &P, b: &P| far(*a, *b) < size * 0.16;
        while c.len() > 3 && near(&c[0], &c[c.len() - 1]) {
            c.pop();
        }
        let flat = (0..c.len()).find(|&i| {
            let n = c.len();
            n > 3 && to_line(c[i], c[(i + n - 1) % n], c[(i + 1) % n]) < size * 0.06
        });
        if let Some(i) = flat {
            c.remove(i);
        }
        let mut best: Option<(f64, Shape)> = None;
        if let 3 | 4 = c.len() {
            let mut ring = c.clone();
            ring.push(c[0]);
            if c.len() == 4 {
                ring = rectangle(&c).unwrap_or(ring);
            } else {
                for i in 0..3 {
                    let (p, q) = (ring[i], ring[(i + 1) % 3]);
                    // Level sides, moving both ends.
                    let d = sub(q, p);
                    if d[1].abs().atan2(d[0].abs()) < 0.12 {
                        let y = (p[1] + q[1]) / 2.0;
                        (ring[i][1], ring[(i + 1) % 3][1]) = (y, y);
                        ring[3] = ring[0];
                    }
                }
            }
            best = Some((error(points, &ring), Shape::Lines(ring)));
        }
        if best.as_ref().is_none_or(|b| round < b.0) {
            if (radii[0] / radii[1]).max(radii[1] / radii[0]) < 1.18 {
                radii = [(radii[0] + radii[1]) / 2.0; 2];
            }
            best = Some((round, Shape::Ellipse(middle, radii)));
        }
        return best.filter(|b| b.0 < size * 0.05).map(|b| b.1);
    }
    // Some straight lines after each other.
    let straight = error(points, &c) < size * 0.02;
    (c.len() <= 6 && straight).then_some(Shape::Lines(c))
}

/// Without handles, the renderer lays a curve through the points.
pub fn straighten(s: &mut Stroke) {
    s.curve = true;
    s.handles = vec![[0.0; 4]; s.points.len()];
}

/// Puts the points of a shape into a stroke.
pub fn put(shape: &Shape, s: &mut Stroke) {
    let single = |p: P| p.map(|v| v as f32);
    s.pressure.clear();
    match shape {
        Shape::Lines(c) => {
            s.points = c.iter().map(|p| single(*p)).collect();
            straighten(s);
        }
        Shape::Ellipse(m, r) => {
            // Eight arcs. Their handles are this part of the radius long.
            let reach = 4.0 / 3.0 * (TAU / 32.0).tan();
            let arc = |i: u32| (f64::from(i) / 8.0 * TAU).sin_cos();
            s.points = (0..=8)
                .map(|i| {
                    let (sin, cos) = arc(i);
                    single([m[0] + cos * r[0], m[1] + sin * r[1]])
                })
                .collect();
            s.handles = (0..=8)
                .map(|i| {
                    let (sin, cos) = arc(i);
                    let (x, y) = (-sin * r[0] * reach, cos * r[1] * reach);
                    [-x, -y, x, y].map(|v| v as f32)
                })
                .collect();
            s.curve = true;
        }
    }
}

/// The points of an arrow. `width` of its line, `pt`: a point of the screen.
pub fn arrow(from: P, to: P, width: f64, pt: f64) -> Vec<[f32; 2]> {
    let way = sub(to, from);
    let long = far(from, to).max(f64::MIN_POSITIVE);
    let head = (width * 3.6).max(11.0 * pt).min(long * 0.6);
    let back = [-way[0] / long * head, -way[1] / long * head];
    let barb = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        [
            to[0] + back[0] * cos - back[1] * sin,
            to[1] + back[0] * sin + back[1] * cos,
        ]
    };
    let all = [from, to, barb(0.5), to, barb(-0.5)];
    all.map(|p| p.map(|v| v as f32)).to_vec()
}

/// How the line of an arrow is bent: the handles of its curve as one sees them on the way from its beginning, [0, 0], to
/// its tip, [1, 0]. So it stays the same bend when the ends go somewhere else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend([P; 2]);

impl Bend {
    pub const NONE: Self = Self([[1.0 / 3.0, 0.0], [2.0 / 3.0, 0.0]]);

    /// Its middle is so far beside the straight way, in parts of that. More than 0: on the right.
    pub fn to_side(by: f64) -> Self {
        let y = by * 4.0 / 3.0;
        Self([[1.0 / 3.0, y], [2.0 / 3.0, y]])
    }

    pub fn of(s: &Stroke) -> Self {
        let straight = |h: &[f32; 4]| h.iter().all(|v| *v == 0.0);
        if s.points.len() < 2 || s.handles.iter().take(2).all(straight) {
            return Self::NONE;
        }
        Self::seen(curve::cubic(s, 0))
    }

    fn seen([a, c, d, b]: [P; 4]) -> Self {
        let way = sub(b, a);
        let long = (way[0] * way[0] + way[1] * way[1]).max(f64::MIN_POSITIVE);
        Self([c, d].map(|p| {
            let p = sub(p, a);
            [
                (p[0] * way[0] + p[1] * way[1]) / long,
                (p[1] * way[0] - p[0] * way[1]) / long,
            ]
        }))
    }

    #[cfg(any(test, feature = "trial"))]
    pub fn is_like(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(p, q)| far(*p, *q) < 0.02)
    }

    fn is_none(&self) -> bool {
        self.0.iter().all(|p| p[1].abs() < 1e-6)
    }

    /// The curve between these ends.
    pub fn between(&self, [a, b]: [P; 2]) -> [P; 4] {
        let way = sub(b, a);
        let at = |p: P| {
            [
                a[0] + p[0] * way[0] - p[1] * way[1],
                a[1] + p[0] * way[1] + p[1] * way[0],
            ]
        };
        [a, at(self.0[0]), at(self.0[1]), b]
    }

    /// Where an arrow begins and ends that is bent like this. It leaves each box in the direction it goes to.
    pub fn ends(&self, from: &End, to: &End, room: f64) -> [P; 2] {
        if self.is_none() {
            return ends(from, to, room);
        }
        let [a, b] = [from, to].map(middle);
        let q = self.between([a, b]);
        let leave = |e: &End, m: P, handle: P, other: P| {
            let Some(x) = &e.1 else { return m };
            let way = if far(handle, m) > 0.0 {
                sub(handle, m)
            } else {
                sub(other, m)
            };
            let away = x.size() + room;
            let by = 4.0 * away / way[0].hypot(way[1]).max(f64::MIN_POSITIVE);
            x.edge([m[0] + way[0] * by, m[1] + way[1] * by], room)
        };
        [leave(from, a, q[1], b), leave(to, b, q[2], a)]
    }

    /// Bent on, so that the place `part` of the way along it comes to `goal`. Nearly straight is straight.
    pub fn pulled(
        &self,
        from: &End,
        to: &End,
        room: f64,
        (part, goal): (f64, P),
        snap: f64,
    ) -> Self {
        let mut bend = *self;
        let t = part.clamp(0.15, 0.85);
        let u = 1.0 - t;
        // What is nearer to one end moves rather the handle there.
        let w = [3.0 * u * u * t, 3.0 * u * t * t];
        let all = w[0] * w[0] + w[1] * w[1];
        // Its ends move along the boxes with that, so it takes some steps.
        for _ in 0..40 {
            let mut q = bend.between(bend.ends(from, to, room));
            let d = sub(goal, on_curve(&q, t));
            if d[0].hypot(d[1]) < snap * 0.1 {
                break;
            }
            for (i, w) in w.iter().enumerate() {
                q[i + 1] = [0, 1].map(|k| q[i + 1][k] + d[k] * w / all);
            }
            bend = Self::seen(q);
        }
        let [a, b] = bend.ends(from, to, room);
        let q = bend.between([a, b]);
        let off = (1..8).map(|i| to_line(on_curve(&q, f64::from(i) / 8.0), a, b));
        if off.fold(0.0, f64::max) < snap {
            return Self::NONE;
        }
        bend
    }

    /// The points and the handles of the whole arrow.
    pub fn arrow(&self, ends: [P; 2], width: f64, pt: f64) -> (Vec<[f32; 2]>, Vec<[f32; 4]>) {
        let [from, to] = ends;
        if self.is_none() {
            return (arrow(from, to, width, pt), vec![[0.0; 4]; 5]);
        }
        let q = self.between(ends);
        // Its head lies on the last part of the curve.
        let long = far(from, to);
        let head = (width * 3.6).max(11.0 * pt).min(long * 0.6);
        let back = (0..64).rev().map(|i| on_curve(&q, f64::from(i) / 64.0));
        let back = back.into_iter().find(|p| far(*p, to) >= head);
        let back = back.unwrap_or(from);
        // As long as that of a straight one.
        let way = sub(to, back);
        let by = long / way[0].hypot(way[1]).max(f64::MIN_POSITIVE);
        let start = [to[0] - way[0] * by, to[1] - way[1] * by];
        let mut points = arrow(start, to, width, pt);
        points[0] = from.map(|v| v as f32);
        let mut handles = vec![[0.0; 4]; 5];
        let (a, b) = (sub(q[1], from), sub(q[2], to));
        handles[0] = [0.0, 0.0, a[0] as f32, a[1] as f32];
        handles[1] = [b[0] as f32, b[1] as f32, 0.0, 0.0];
        (points, handles)
    }
}

fn on_curve(q: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|k| (0..4).map(|i| w[i] * q[i][k]).sum())
}

/// The line of an arrow without its head, as places on it from its beginning to its tip.
pub fn shaft(s: &Stroke) -> Vec<P> {
    let q = curve::cubic(s, 0);
    let steps = if Bend::of(s).is_none() { 1 } else { 24 };
    let at = |i: i32| on_curve(&q, f64::from(i) / f64::from(steps));
    (0..=steps).map(at).collect()
}

/// The place on the line of an arrow after this part of the way.
pub fn at(s: &Stroke, part: f64) -> P {
    on_curve(&curve::cubic(s, 0), part)
}

/// Where a word of this width goes that belongs to an arrow: beside its middle, not on it. `em`: how high its letters are.
pub fn beside_middle([from, to]: [P; 2], middle: P, wide: f64, em: f64, pt: f64) -> P {
    let flat = (to[0] - from[0]).abs() > (to[1] - from[1]).abs();
    // Of a bow, on its outer side.
    let below = middle[1] > (from[1] + to[1]) / 2.0 + 2.0 * pt;
    if flat && below {
        [middle[0] - wide / 2.0, middle[1] + 0.82 * em + 6.0 * pt]
    } else if flat {
        [middle[0] - wide / 2.0, middle[1] - 7.0 * pt]
    } else {
        [middle[0] + 8.0 * pt, middle[1] + 4.0 * pt]
    }
}

/// Which part of the way along an arrow is nearest to `p`.
pub fn nearest(s: &Stroke, p: P) -> f64 {
    let q = curve::cubic(s, 0);
    let away = |t: &f64| far(on_curve(&q, *t), p);
    let all = (0..=200).map(|i| f64::from(i) / 200.0);
    let near = all.min_by(|a, b| away(a).total_cmp(&away(b)));
    near.expect("some")
}

/// An end of an arrow: a place, or what it holds on to.
pub type End = (P, Option<Body>);

/// Between the tip of an arrow and what it points at. It belongs to the width of its line, so it is the same whatever
/// the zoom was when somebody drew or moved it.
pub fn room(width: f64) -> f64 {
    width * 1.2
}

fn middle(e: &End) -> P {
    e.1.as_ref().map_or(e.0, Body::middle)
}

/// Both ends of an arrow between what they hold on to, or places.
pub fn ends(from: &End, to: &End, room: f64) -> [P; 2] {
    let (a, b) = (middle(from), middle(to));
    [
        from.1.as_ref().map_or(a, |x| x.edge(b, room)),
        to.1.as_ref().map_or(b, |x| x.edge(a, room)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points along corners, with a trembling hand.
    fn drawn(c: &[P]) -> Vec<P> {
        let mut out = Vec::new();
        for w in c.windows(2) {
            let n = (far(w[0], w[1]) / 3.0) as usize;
            let before = out.len();
            out.extend((0..n).map(|i| {
                let t = i as f64 / n as f64;
                let shake = ((before + i) as f64 * 0.7).sin() * 1.2;
                [0, 1].map(|k| w[0][k] + (w[1][k] - w[0][k]) * t + shake)
            }));
        }
        out
    }

    #[test]
    fn shapes_are_told_apart() {
        let line = recognize(&drawn(&[[0.0, 0.0], [200.0, 6.0]]), 1.0);
        let Some(Shape::Lines(c)) = line else {
            panic!("{line:?}")
        };
        assert_eq!((c.len(), c[0][1]), (2, c[1][1]));
        let boxed = [
            [0.0, 0.0],
            [203.0, 4.0],
            [198.0, 104.0],
            [-3.0, 98.0],
            [2.0, 5.0],
        ];
        let Some(Shape::Lines(c)) = recognize(&drawn(&boxed), 1.0) else {
            panic!()
        };
        assert_eq!(c.len(), 5);
        assert!(
            (c[0][1] - c[1][1]).abs() < 1e-9 && (c[1][0] - c[2][0]).abs() < 1e-9,
            "{c:?}"
        );
        assert!((far(c[0], c[1]) - 200.0).abs() < 8.0 && (far(c[1], c[2]) - 98.0).abs() < 8.0);
        // The other way round, and turned.
        let turned = [
            [0.0, 0.0],
            [60.0, 100.0],
            [-110.0, 200.0],
            [-170.0, 101.0],
            [-3.0, 2.0],
        ];
        let Some(Shape::Lines(c)) = recognize(&drawn(&turned), 1.0) else {
            panic!()
        };
        assert_eq!(c.len(), 5);
        let three = [[0.0, 0.0], [100.0, 170.0], [-100.0, 172.0], [2.0, 3.0]];
        let Some(Shape::Lines(c)) = recognize(&drawn(&three), 1.0) else {
            panic!()
        };
        assert_eq!(c.len(), 4);
        let round = |rx: f64, ry: f64| -> Vec<P> {
            (0..90)
                .map(|i| {
                    let (sin, cos) = (f64::from(i) / 88.0 * TAU).sin_cos();
                    let shake = (f64::from(i) * 0.9).sin() * 1.5;
                    [300.0 + cos * (rx + shake), 200.0 + sin * (ry + shake)]
                })
                .collect()
        };
        let Some(Shape::Ellipse(_, r)) = recognize(&round(80.0, 84.0), 1.0) else {
            panic!()
        };
        assert_eq!(r[0], r[1]);
        let Some(Shape::Ellipse(_, r)) = recognize(&round(120.0, 60.0), 1.0) else {
            panic!()
        };
        assert!((r[0] - 120.0).abs() < 4.0 && (r[1] - 60.0).abs() < 4.0);
        let bent = recognize(&drawn(&[[0.0, 0.0], [100.0, 0.0], [100.0, 90.0]]), 1.0);
        assert!(matches!(bent, Some(Shape::Lines(c)) if c.len() == 3));
        // Handwriting is left alone.
        let wave: Vec<P> = (0..200)
            .map(|i| [f64::from(i), (f64::from(i) / 9.0).sin() * 20.0])
            .collect();
        assert_eq!(recognize(&wave, 1.0), None);
        assert_eq!(recognize(&drawn(&[[0.0, 0.0], [9.0, 9.0]]), 1.0), None);
    }

    #[test]
    fn arrows_end_at_boxes() {
        let b = [100.0, 100.0, 200.0, 140.0];
        let [a, z] = ends(
            &([0.0, 120.0], None),
            &([0.0; 2], Some(Body::of_box(b))),
            5.0,
        );
        assert_eq!((a, z), ([0.0, 120.0], [95.0, 120.0]));
        let [a, z] = ends(
            &([0.0; 2], Some(Body::of_box(b))),
            &([0.0; 2], Some(Body::of_box([100.0, 300.0, 200.0, 340.0]))),
            0.0,
        );
        assert_eq!((a, z), ([150.0, 140.0], [150.0, 300.0]));
        assert_eq!(arrow(a, z, 2.0, 1.0).len(), 5);
    }

    #[test]
    fn a_bent_arrow_goes_where_it_is_pulled() {
        let boxes = [[0.0, 0.0, 100.0, 60.0], [400.0, 0.0, 500.0, 60.0]];
        let [from, to] = boxes.map(|b| ([0.0; 2], Some(Body::of_box(b))));
        let (from, to) = (&from, &to);
        let place = |b: &Bend, t: f64| on_curve(&b.between(b.ends(from, to, 6.0)), t);
        for (t, goal) in [
            (0.5, [250.0, -80.0]),
            (0.5, [250.0, 200.0]),
            (0.3, [180.0, 90.0]),
            (0.8, [350.0, -60.0]),
        ] {
            let b = Bend::NONE.pulled(from, to, 6.0, (t, goal), 4.0);
            assert!(far(place(&b, t), goal) < 3.0, "{goal:?} {:?}", place(&b, t));
            // Its ends are at the edges of what it holds on to.
            for (end, x) in b.ends(from, to, 6.0).into_iter().zip(boxes) {
                let out = (0..2).map(|i| (x[i] - end[i]).max(end[i] - x[i + 2]));
                let out = out.fold(f64::MIN, f64::max);
                assert!((out - 6.0).abs() < 1e-6, "{end:?} {out}");
            }
            // The same after it was drawn, and when everything is turned and larger.
            let (points, handles) = b.arrow(b.ends(from, to, 6.0), 2.0, 1.0);
            let s = Stroke {
                points,
                width: 2.0,
                color: [0, 0, 0, 255],
                pressure: Vec::new(),
                curve: true,
                handles,
                id: bench_core::Id::NONE,
                extra: None,
            };
            let again = Bend::of(&s);
            for (p, q) in again.0.iter().zip(&b.0) {
                assert!(far(*p, *q) < 1e-4, "{again:?} {b:?}");
            }
            let q = again.between([[0.0, 0.0], [0.0, 10.0]]);
            assert!(far(q[0], [0.0; 2]) + far(q[3], [0.0, 10.0]) < 1e-9);
            assert!(far(at(&s, nearest(&s, goal)), goal) < 5.0);
        }
        // Back to where it came from, it is straight again, and one can bend it to an S.
        let b = Bend::to_side(0.3).pulled(from, to, 6.0, (0.5, [250.0, 31.0]), 4.0);
        assert_eq!(b, Bend::NONE);
        let b = Bend::NONE.pulled(from, to, 6.0, (0.25, [180.0, -30.0]), 4.0);
        let b = b.pulled(from, to, 6.0, (0.75, [320.0, 90.0]), 4.0);
        assert!(b.0[0][1] * b.0[1][1] < 0.0, "{b:?}");
        // On the right, as one goes.
        let q = Bend::to_side(0.2).between([[0.0, 0.0], [100.0, 0.0]]);
        assert!(far(on_curve(&q, 0.5), [50.0, 20.0]) < 1e-9);
    }
}
