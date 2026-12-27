//! What is inside of a line: a plain face, or lines beside each other as if drawn by hand.
//!
//! The line may end anywhere and cross itself. It is closed with a straight line, and everything that
//! it goes around counts as inside. Edges are only as exact as the line that covers them needs.

use crate::{
    Fill, Stroke,
    curve::flatten,
    deep::{CELL, Map},
};

type P = [f64; 2];

/// Of the hatching, in widths of the line: from line to line, how wide they are, and by how much their
/// ends miss their place.
const APART: f64 = 2.3;
const THICK: f64 = 0.44;
const MISS: f64 = 0.24;
/// Its direction: up to the right.
const SLOPE: f64 = -std::f64::consts::FRAC_PI_4;
/// More lines than this lie farther apart.
const MOST_LINES: f64 = 400.0;
/// More points than this do not make a face any better.
const MOST_POINTS: usize = 700;
/// Lines wider than this, in units of a world, are given by their edges.
const WIDE: f64 = CELL / 256.0;

/// Parts that do not overlap each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    /// Convex.
    pub faces: Vec<Vec<P>>,
    /// Edges of the faces that nothing continues. Outside is where `outward` points to.
    pub rims: Vec<[P; 2]>,
    pub lines: Vec<[P; 2]>,
    /// Half the width of the lines.
    pub radius: f64,
}

/// At a right angle to an edge, one unit long.
pub fn outward([a, b]: [P; 2]) -> P {
    let way = [b[0] - a[0], b[1] - a[1]];
    let long = way[0].hypot(way[1]).max(f64::MIN_POSITIVE);
    [way[1] / long, -way[0] / long]
}

/// The way around, without its end. None if there is nothing inside of it.
fn ring(s: &Stroke) -> Option<Vec<P>> {
    if s.points.len() < 3 {
        return None;
    }
    let mut near = f64::from(s.width) * 0.05;
    let size = s.points.iter().flatten().fold(0f32, |a, v| a.max(v.abs()));
    // What is as thin as nothing still ends somewhere.
    near = near.max(f64::from(size) * 1e-7).max(f64::MIN_POSITIVE);
    loop {
        let mut out: Vec<P> = Vec::new();
        flatten(s, near, |p, _| {
            if out.last() != Some(&p) {
                out.push(p);
            }
        });
        if out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        if out.len() > MOST_POINTS {
            near *= 2.0;
            // The points of a polyline are never left out by a larger tolerance alone.
            if near > f64::from(s.width) * 1e6 {
                let step = out.len().div_ceil(MOST_POINTS);
                out = out.into_iter().step_by(step).collect();
            } else {
                continue;
            }
        }
        trim(&mut out, near);
        return (out.len() > 2).then_some(out);
    }
}

/// Drawn by hand, a line around something often goes on after it has come back, or begins with a hook. What is before and
/// after the place where it meets itself goes around nothing.
fn trim(ring: &mut Vec<P>, near: f64) {
    let n = ring.len();
    let far = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]);
    let open = far(ring[0], ring[n - 1]);
    if n < 8 || open <= 2.0 * near {
        return;
    }
    // How long it is up to each point.
    let mut way = vec![0.0; n];
    for i in 1..n {
        way[i] = way[i - 1] + far(ring[i - 1], ring[i]);
    }
    let long = way[n - 1];
    let head = way.partition_point(|w| *w < long * 0.25).max(1);
    let tail = way.partition_point(|w| *w < long * 0.75).min(n - 2);
    let side = |a: P, b: P, p: P| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let mut best: Option<(f64, usize, usize, P)> = None;
    for i in 0..head {
        for k in tail..n - 1 {
            let (a, b, c, d) = (ring[i], ring[i + 1], ring[k], ring[k + 1]);
            let (s, t) = (side(c, d, a), side(c, d, b));
            if (s > 0.0) == (t > 0.0) || (side(a, b, c) > 0.0) == (side(a, b, d) > 0.0) {
                continue;
            }
            let part = s / (s - t);
            let p = [0, 1].map(|j| a[j] + (b[j] - a[j]) * part);
            let lost = way[i] + far(a, p) + long - way[k] - far(c, p);
            if best.is_none_or(|b| lost < b.0) {
                best = Some((lost, i, k, p));
            }
        }
    }
    if let Some((_, i, k, p)) = best {
        ring.truncate(k + 1);
        ring.drain(..=i);
        ring.push(p);
        return;
    }
    // It does not cross itself, but comes nearer than its ends are.
    let mut best = (open * 0.6, 0, n - 1);
    for i in 0..=head {
        for k in tail..n {
            let d = far(ring[i], ring[k]) + 0.2 * (way[i] + long - way[k]);
            if d < best.0 {
                best = (d, i, k);
            }
        }
    }
    ring.truncate(best.2 + 1);
    ring.drain(..best.1);
}

/// All that a stroke goes around: its way without the end, and how large that is.
pub fn outline(s: &Stroke) -> Option<(Vec<P>, f64)> {
    let r = ring(s)?;
    let next = r.iter().cycle().skip(1);
    let all = r.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]);
    let size = all.sum::<f64>().abs() / 2.0;
    Some((r, size))
}

/// Whether a stroke goes around something: it ends about where it begins.
pub fn is_closed(s: &Stroke) -> bool {
    let (Some(a), Some(b)) = (s.points.first(), s.points.last()) else {
        return false;
    };
    if s.points.len() < 4 {
        return false;
    }
    let far = |a: &[f32; 2], b: &[f32; 2]| f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1]));
    let long: f64 = s.points.windows(2).map(|w| far(&w[0], &w[1])).sum();
    let wide = f64::from(s.width);
    far(a, b) <= (long * 0.12).max(wide * 0.5) && long > wide * 4.0
}

/// How often a line goes around a point.
fn around(ring: &[P], p: P) -> i32 {
    let next = ring.iter().skip(1).chain(&ring[..1]);
    ring.iter().zip(next).fold(0, |n, (a, b)| {
        let crosses = (a[1] > p[1]) != (b[1] > p[1]);
        let right = || p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
        if crosses && right() {
            n + if b[1] > a[1] { 1 } else { -1 }
        } else {
            n
        }
    })
}

/// Whether a point is inside of a stroke.
pub fn holds(s: &Stroke, p: P) -> bool {
    ring(s).is_some_and(|r| around(&r, p) != 0)
}

/// Of an edge, from its upper to its lower end, and which way the line goes along it.
#[derive(Clone, Copy)]
struct Edge {
    from: P,
    to: P,
    turn: i32,
}

impl Edge {
    fn at(&self, y: f64) -> f64 {
        if y <= self.from[1] {
            return self.from[0];
        }
        if y >= self.to[1] {
            return self.to[0];
        }
        let t = (y - self.from[1]) / (self.to[1] - self.from[1]);
        self.from[0] + (self.to[0] - self.from[0]) * t
    }
}

fn edges(ring: &[P]) -> Vec<Edge> {
    let next = ring.iter().skip(1).chain(&ring[..1]);
    let all = ring.iter().zip(next).filter(|(a, b)| a[1] != b[1]);
    all.map(|(&a, &b)| {
        if a[1] < b[1] {
            Edge {
                from: a,
                to: b,
                turn: 1,
            }
        } else {
            Edge {
                from: b,
                to: a,
                turn: -1,
            }
        }
    })
    .collect()
}

/// The inside between two heights, where no edge begins or ends.
fn slab(on: &mut [Edge], y0: f64, y1: f64, depth: u32, out: &mut Area) {
    let middle = (y0 + y1) / 2.0;
    on.sort_by(|a, b| a.at(middle).total_cmp(&b.at(middle)));
    if depth < 24 {
        // Where two neighbours cross, another one begins.
        let cross = on.windows(2).find_map(|w| {
            let d = [y0, y1].map(|y| w[1].at(y) - w[0].at(y));
            let size = [y0, y1].map(|y| w[0].at(y).abs()).iter().sum::<f64>() * 1e-12;
            (d[0].min(d[1]) < -size).then(|| {
                let t = d[0] / (d[0] - d[1]);
                y0 + (y1 - y0) * t.clamp(0.0, 1.0)
            })
        });
        if let Some(y) = cross.filter(|y| *y > y0 && *y < y1) {
            slab(on, y0, y, depth + 1, out);
            slab(on, y, y1, depth + 1, out);
            return;
        }
    }
    let (mut turns, mut left) = (0, None);
    for e in on.iter() {
        let before = turns;
        turns += e.turn;
        if before == 0 {
            left = Some(*e);
        } else if turns == 0
            && let Some(l) = left.take()
        {
            let (a, b) = ([l.at(y0), y0], [e.at(y0), y0]);
            let (c, d) = ([e.at(y1), y1], [l.at(y1), y1]);
            if b[0] > a[0] || c[0] > d[0] {
                let mut face = vec![a, b, c, d];
                face.dedup();
                out.faces.push(face);
                out.rims.push([d, a]);
                out.rims.push([b, c]);
            }
        }
    }
}

fn plain(ring: &[P]) -> Area {
    let mut edges = edges(ring);
    edges.sort_by(|a, b| a.from[1].total_cmp(&b.from[1]));
    let mut heights: Vec<f64> = ring.iter().map(|p| p[1]).collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    let mut out = Area::default();
    let mut coming = edges.into_iter().peekable();
    let mut on: Vec<Edge> = Vec::new();
    for h in heights.windows(2) {
        on.retain(|e| e.to[1] > h[0]);
        while let Some(e) = coming.next_if(|e| e.from[1] <= h[0]) {
            on.push(e);
        }
        slab(&mut on, h[0], h[1], 0, &mut out);
    }
    // Level edges, which end no slab at its side.
    let next = ring.iter().skip(1).chain(&ring[..1]);
    let size = heights
        .last()
        .zip(heights.first())
        .map_or(0.0, |(a, b)| a - b);
    for (&a, &b) in ring.iter().zip(next).filter(|(a, b)| a[1] == b[1]) {
        let (l, r) = if a[0] < b[0] { (a, b) } else { (b, a) };
        let beside = |by: f64| around(ring, [(a[0] + b[0]) / 2.0, a[1] + by * size]) != 0;
        match (beside(-1e-6), beside(1e-6)) {
            (false, true) => out.rims.push([l, r]),
            (true, false) => out.rims.push([r, l]),
            _ => {}
        }
    }
    out
}

/// The same every time, and different for each line: from -1 to 1.
fn chance(k: i64) -> f64 {
    let v = (k as u64)
        .wrapping_add(7)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let v = (v ^ v >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (v >> 40) as f64 / f64::from(1 << 23) - 1.0
}

fn hatched(ring: &[P], width: f64) -> Area {
    let (sin, cos) = SLOPE.sin_cos();
    // Turned so that the lines are level.
    let turned: Vec<P> = ring
        .iter()
        .map(|p| [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin])
        .collect();
    let back = |p: P| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos];
    let low = turned.iter().fold(f64::MAX, |a, p| a.min(p[1]));
    let high = turned.iter().fold(f64::MIN, |a, p| a.max(p[1]));
    let step = (width * APART).max((high - low) / MOST_LINES);
    let mut out = Area {
        radius: width * THICK / 2.0,
        ..Area::default()
    };
    if step <= 0.0 {
        return out;
    }
    let edges = edges(&turned);
    let count = ((high - low) / step) as i64;
    for k in 0..=count {
        let y = low + (k as f64 + 0.5) * step;
        let mut on: Vec<(f64, i32)> = edges
            .iter()
            .filter(|e| e.from[1] <= y && e.to[1] > y)
            .map(|e| (e.at(y), e.turn))
            .collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        let miss = [0, 1].map(|i| chance(k * 2 + i) * width * MISS);
        let (mut turns, mut left) = (0, 0.0);
        for (x, turn) in on {
            if turns == 0 {
                left = x;
            }
            turns += turn;
            if turns == 0 && x > left {
                let line = [[left, y + miss[0]], [x, y + miss[1]]];
                out.lines.push(line.map(back));
            }
        }
    }
    out
}

/// What is inside of a stroke, in its own units.
pub fn of(s: &Stroke, fill: Fill) -> Area {
    match ring(s) {
        None => Area::default(),
        Some(r) if fill.hatch => hatched(&r, s.width.into()),
        Some(r) => plain(&r),
    }
}

/// The part of a convex face within a square around the origin.
fn cut(face: &[P], reach: f64) -> Vec<P> {
    let mut face = face.to_vec();
    for (i, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
        let inside = |p: &P| reach - p[i] * sign;
        if face.iter().all(|p| inside(p) >= 0.0) {
            continue;
        }
        let mut next = Vec::with_capacity(face.len() + 1);
        for k in 0..face.len() {
            let (a, b) = (face[k], face[(k + 1) % face.len()]);
            let (u, v) = (inside(&a), inside(&b));
            if u >= 0.0 {
                next.push(a);
            }
            if (u >= 0.0) != (v >= 0.0) {
                let t = u / (u - v);
                let mut p = [0, 1].map(|j| a[j] + (b[j] - a[j]) * t);
                p[i] = reach * sign;
                next.push(p);
            }
        }
        face = next;
    }
    face
}

/// The same for a line.
fn clipped([a, b]: [P; 2], reach: f64) -> Option<[P; 2]> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..2 {
        let way = b[i] - a[i];
        for sign in [1.0, -1.0] {
            let (at, by) = (reach - a[i] * sign, way * sign);
            if by == 0.0 {
                if at < 0.0 {
                    return None;
                }
            } else if by > 0.0 {
                t1 = t1.min(at / by);
            } else {
                t0 = t0.max(at / by);
            }
        }
    }
    let at = |t: f64| [0, 1].map(|i| a[i] + (b[i] - a[i]) * t);
    (t0 < t1).then(|| {
        [
            if t0 == 0.0 { a } else { at(t0) },
            if t1 == 1.0 { b } else { at(t1) },
        ]
    })
}

impl Area {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.lines.is_empty()
    }

    /// What can be seen of it in another world.
    pub fn seen(&self, map: &Map, reach: f64) -> Self {
        let mut out = Self {
            radius: self.radius * map.scale,
            ..Self::default()
        };
        let edge = |e: &[P; 2]| e.map(|p| map.at(p));
        let mut face = |f: &[P]| {
            let f = cut(f, reach);
            if f.len() > 2 {
                out.faces.push(f);
            }
        };
        for f in &self.faces {
            face(&f.iter().map(|p| map.at(*p)).collect::<Vec<_>>());
        }
        out.rims = self.rims.iter().map(edge).collect();
        if out.radius > WIDE {
            // Its edges can be placed better than its middle, which may be far away.
            for line in self.lines.iter().map(edge) {
                let side = outward(line).map(|v| v * out.radius);
                let [a, b] = line;
                let beside = |p: P, s: f64| [0, 1].map(|i| p[i] + side[i] * s);
                let [p, q, r, s] = [
                    beside(a, 1.0),
                    beside(b, 1.0),
                    beside(b, -1.0),
                    beside(a, -1.0),
                ];
                let f = cut(&[p, q, r, s], reach);
                if f.len() > 2 {
                    out.faces.push(f);
                    out.rims.extend([[p, q], [r, s]]);
                }
            }
        } else {
            let lines = self.lines.iter().map(edge);
            let room = reach + out.radius;
            out.lines = lines.filter_map(|l| clipped(l, room)).collect();
        }
        let rims = std::mem::take(&mut out.rims).into_iter();
        out.rims = rims.filter_map(|l| clipped(l, reach)).collect();
        out
    }

    /// Around all of it.
    pub fn bbox(&self) -> Option<[f64; 4]> {
        let grow = |b: Option<[f64; 4]>, p: &P, r: f64| {
            let b = b.unwrap_or([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
            Some([
                b[0].min(p[0] - r),
                b[1].min(p[1] - r),
                b[2].max(p[0] + r),
                b[3].max(p[1] + r),
            ])
        };
        let b = self
            .faces
            .iter()
            .flatten()
            .fold(None, |b, p| grow(b, p, 0.0));
        self.lines
            .iter()
            .flatten()
            .fold(b, |b, p| grow(b, p, self.radius))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Id;

    fn stroke(points: Vec<[f32; 2]>, width: f32) -> Stroke {
        Stroke {
            handles: vec![[0.0; 4]; points.len()],
            points,
            width,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            id: Id::NONE,
            extra: None,
        }
    }

    fn size(face: &[P]) -> f64 {
        let next = face.iter().skip(1).chain(&face[..1]);
        let all = face
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - a[1] * b[0]);
        (all.sum::<f64>() / 2.0).abs()
    }

    fn total(a: &Area) -> f64 {
        a.faces.iter().map(|f| size(f)).sum()
    }

    fn inside(face: &[P], p: P) -> bool {
        around(face, p) != 0
    }

    const PLAIN: Fill = Fill {
        hatch: false,
        color: None,
    };
    const HATCH: Fill = Fill {
        hatch: true,
        color: None,
    };

    #[test]
    fn faces_are_as_large_as_the_shape() {
        let square = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [0.0, 10.0],
            [0.0, 0.0],
        ];
        let a = of(&stroke(square.clone(), 1.0), PLAIN);
        assert!((total(&a) - 100.0).abs() < 1e-9);
        assert_eq!(a.rims.len(), 4);
        for r in &a.rims {
            let (n, m) = (outward(*r), [0, 1].map(|i| (r[0][i] + r[1][i]) / 2.0));
            assert!((m[0] - 5.0) * n[0] + (m[1] - 5.0) * n[1] > 4.9, "{r:?}");
        }
        // It need not be closed.
        let a = of(&stroke(square[..4].to_vec(), 1.0), PLAIN);
        assert!((total(&a) - 100.0).abs() < 1e-9);
        // A star that crosses itself, with its middle.
        let star: Vec<[f32; 2]> = (0..=5)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU * 2.0 / 5.0;
                [a.sin() * 10.0, -a.cos() * 10.0].map(|v| v as f32)
            })
            .collect();
        let a = of(&stroke(star.clone(), 0.5), PLAIN);
        assert!((total(&a) - 112.257).abs() < 0.05, "{}", total(&a));
        // No point twice.
        for k in 0..400 {
            let p = [f64::from(k % 20) - 9.73, f64::from(k / 20) - 9.41];
            let n = a.faces.iter().filter(|f| inside(f, p)).count();
            assert_eq!(
                n,
                usize::from(holds(&stroke(star.clone(), 0.5), p)),
                "{p:?}"
            );
        }
        assert!(of(&stroke(vec![[0.0, 0.0], [5.0, 5.0]], 1.0), PLAIN).is_empty());
        assert!(of(&stroke(vec![[3.0, 3.0]; 9], 1.0), PLAIN).is_empty());
    }

    #[test]
    fn hatching_stays_inside() {
        let ring: Vec<[f32; 2]> = (0..=60)
            .map(|i| {
                let (sin, cos) = (f64::from(i) / 60.0 * std::f64::consts::TAU).sin_cos();
                [cos * 100.0, sin * 60.0].map(|v| v as f32)
            })
            .collect();
        let s = stroke(ring, 3.0);
        let a = of(&s, HATCH);
        assert!((20..28).contains(&a.lines.len()), "{}", a.lines.len());
        assert!(a.faces.is_empty());
        let larger = stroke(s.points.iter().map(|p| p.map(|v| v * 1.03)).collect(), 3.0);
        assert!(a.lines.iter().flatten().all(|p| holds(&larger, *p)));
        // Very thin lines around something large.
        let thin = Stroke { width: 1e-4, ..s };
        assert!(of(&thin, HATCH).lines.len() <= 401);
    }

    #[test]
    fn scribbles_of_any_size_come_to_an_end() {
        let mut v = 1u64;
        let mut next = || {
            v = v
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (v >> 40) as f32 / 16_777_216.0
        };
        for (n, size) in [(5, 1.0), (40, 1e-3), (300, 1e6), (30_000, 900.0)] {
            let points: Vec<[f32; 2]> = (0..n).map(|_| [next() * size, next() * size]).collect();
            for curve in [false, true] {
                let mut s = stroke(points.clone(), size * 0.01);
                if curve {
                    s.handles.clear();
                }
                let a = of(&s, PLAIN);
                assert!(a.faces.iter().flatten().flatten().all(|v| v.is_finite()));
                assert!(total(&a) <= f64::from(size).powi(2) * 2.0, "{n}");
                let _ = of(&s, HATCH);
            }
        }
    }

    #[test]
    fn from_near_it_is_the_same() {
        let shape = vec![
            [0.0, 0.0],
            [90.0, 10.0],
            [70.0, 80.0],
            [5.0, 60.0],
            [0.0, 0.0],
        ];
        let s = stroke(shape, 2.0);
        for fill in [PLAIN, HATCH] {
            let all = of(&s, fill);
            for scale in [7.0, 1024.0, 1024.0 * 1024.0] {
                for at in [[1.0, 0.5], [40.0, 40.0], [70.0, 79.0], [200.0, 0.0]] {
                    let map = Map {
                        scale,
                        offset: at.map(|v: f64| -v * scale),
                    };
                    let near = all.seen(&map, 5000.0);
                    let points = near.faces.iter().flatten();
                    assert!(points.flatten().all(|v| v.abs() <= 5000.0 + 1e-6));
                    let covers = |a: &Area, p: P| {
                        let line = |[u, v]: &[P; 2]| {
                            let way = [v[0] - u[0], v[1] - u[1]];
                            let q = [p[0] - u[0], p[1] - u[1]];
                            let t = (q[0] * way[0] + q[1] * way[1])
                                / (way[0] * way[0] + way[1] * way[1]);
                            let n = outward([*u, *v]);
                            (0.0..=1.0).contains(&t)
                                && (q[0] * n[0] + q[1] * n[1]).abs() <= a.radius
                        };
                        a.faces.iter().any(|f| inside(f, p)) || a.lines.iter().any(line)
                    };
                    let mut same = 0;
                    for k in 0..400 {
                        let p = [f64::from(k % 20), f64::from(k / 20)];
                        let p = p.map(|v| (v - 9.6) * 480.0);
                        let far = map.back([p[0], p[1], p[0], p[1]]);
                        same += i32::from(covers(&near, p) == covers(&all, [far[0], far[1]]));
                    }
                    assert!(same >= 398, "{fill:?} {scale} {at:?}: {same}");
                }
            }
        }
    }
}
