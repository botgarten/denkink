//! Neat shapes from what was drawn by hand, and arrows.

use bench_core::Stroke;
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

/// Where the line from the middle of a box towards `p` leaves it, `room` outside of it.
pub fn edge(b: [f64; 4], p: P, room: f64) -> P {
    let m = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let half = [(b[2] - b[0]) / 2.0 + room, (b[3] - b[1]) / 2.0 + room];
    let way = sub(p, m);
    let t = (0..2).map(|i| half[i] / way[i].abs().max(f64::MIN_POSITIVE));
    let t = t.fold(f64::MAX, f64::min);
    if t >= 1.0 {
        // Inside of it.
        return p;
    }
    [m[0] + way[0] * t, m[1] + way[1] * t]
}

/// Both ends of an arrow between what they hold on to, or places.
pub fn ends(from: (P, Option<[f64; 4]>), to: (P, Option<[f64; 4]>), room: f64) -> [P; 2] {
    let middle = |e: &(P, Option<[f64; 4]>)| {
        e.1.map_or(e.0, |b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
    };
    let (a, b) = (middle(&from), middle(&to));
    [
        from.1.map_or(a, |x| edge(x, b, room)),
        to.1.map_or(b, |x| edge(x, a, room)),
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
        let [a, z] = ends(([0.0, 120.0], None), ([0.0; 2], Some(b)), 5.0);
        assert_eq!((a, z), ([0.0, 120.0], [95.0, 120.0]));
        let [a, z] = ends(
            ([0.0; 2], Some(b)),
            ([0.0; 2], Some([100.0, 300.0, 200.0, 340.0])),
            0.0,
        );
        assert_eq!((a, z), ([150.0, 140.0], [150.0, 300.0]));
        assert_eq!(arrow(a, z, 2.0, 1.0).len(), 5);
    }
}
