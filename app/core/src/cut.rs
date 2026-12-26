//! What is left of a stroke when an eraser has gone across it.

use bench_core::{Stroke, curve};

type P = [f64; 2];

fn to_line(p: P, a: P, b: P) -> f64 {
    let (way, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let long = way[0] * way[0] + way[1] * way[1];
    let t = ((q[0] * way[0] + q[1] * way[1]) / long.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    (q[0] - way[0] * t).hypot(q[1] - way[1] * t)
}

fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The part of a Bezier curve between two of its places.
fn part(c: [P; 4], from: f64, to: f64) -> [P; 4] {
    let split = |c: [P; 4], t: f64| {
        let (a, b, d) = (mix(c[0], c[1], t), mix(c[1], c[2], t), mix(c[2], c[3], t));
        let (e, f) = (mix(a, b, t), mix(b, d, t));
        let m = mix(e, f, t);
        ([c[0], a, e, m], [m, f, d, c[3]])
    };
    let (first, _) = split(c, to);
    split(first, if to > 0.0 { from / to } else { 0.0 }).1
}

fn at(c: [P; 4], t: f64) -> P {
    let (a, b, d) = (mix(c[0], c[1], t), mix(c[1], c[2], t), mix(c[2], c[3], t));
    mix(mix(a, b, t), mix(b, d, t), t)
}

/// None if nothing of it is hit. `way`: where the middle of the eraser went.
pub fn cut(s: &Stroke, way: &[P], radius: f64) -> Option<Vec<Stroke>> {
    // The round ends of the pieces reach into the hole a little, but not across it.
    let reach = radius + f64::from(s.width) * 0.25;
    let hit = |p: P| match way {
        [one] => to_line(p, *one, *one) < reach,
        _ => way.windows(2).any(|w| to_line(p, w[0], w[1]) < reach),
    };
    let low = [0, 1].map(|k| way.iter().map(|p| p[k]).fold(f64::MAX, f64::min) - reach);
    let high = [0, 1].map(|k| way.iter().map(|p| p[k]).fold(f64::MIN, f64::max) + reach);
    let handles = !s.handles.is_empty();
    let mut out: Vec<Stroke> = Vec::new();
    let mut open = false;
    let mut any = false;
    let piece = |s: &Stroke| {
        let mut p = s.clone();
        (p.points, p.pressure, p.handles) = (Vec::new(), Vec::new(), Vec::new());
        // It no longer goes around anything.
        p.set_extra(|e| e.fill = None);
        p
    };
    let single = |v: f64| v as f32;
    for i in 0..s.points.len().saturating_sub(1) {
        let c = curve::cubic(s, i);
        let apart =
            (0..2).any(|k| c.iter().all(|p| p[k] < low[k]) || c.iter().all(|p| p[k] > high[k]));
        // Runs of the segment that stay.
        let mut stays: Vec<[f64; 2]> = Vec::new();
        if apart {
            stays.push([0.0, 1.0]);
        } else {
            let long: f64 = (0..3)
                .map(|k| (c[k][0] - c[k + 1][0]).hypot(c[k][1] - c[k + 1][1]))
                .sum();
            let n = ((long / reach * 6.0).ceil() as usize).clamp(4, 4096);
            let place = |k: usize| k as f64 / n as f64;
            // Between two places, one that is hit and one that is not.
            let border = |mut a: f64, mut b: f64| {
                let first = hit(at(c, a));
                for _ in 0..12 {
                    let m = (a + b) / 2.0;
                    if hit(at(c, m)) == first { a = m } else { b = m }
                }
                (a + b) / 2.0
            };
            let mut last = hit(at(c, 0.0));
            let mut start = 0.0;
            for k in 1..=n {
                let now = hit(at(c, place(k)));
                if now != last {
                    let t = border(place(k - 1), place(k));
                    if now {
                        stays.push([start, t])
                    } else {
                        start = t
                    }
                }
                last = now;
            }
            if !last {
                stays.push([start, 1.0]);
            }
            any |= stays != [[0.0, 1.0]];
        }
        let press = |t: f64| {
            let (a, b) = (f64::from(s.pressure_at(i)), f64::from(s.pressure_at(i + 1)));
            single(a + (b - a) * t)
        };
        for [a, b] in &stays {
            let q = if [*a, *b] == [0.0, 1.0] {
                c
            } else {
                part(c, *a, *b)
            };
            if !(open && *a == 0.0) {
                let mut p = piece(s);
                p.points.push(q[0].map(single));
                if !s.pressure.is_empty() {
                    p.pressure.push(press(*a));
                }
                if handles {
                    p.handles.push([0.0; 4]);
                }
                out.push(p);
            }
            let p = out.last_mut().expect("just added");
            if let Some(h) = p.handles.last_mut() {
                (h[2], h[3]) = (single(q[1][0] - q[0][0]), single(q[1][1] - q[0][1]));
            }
            p.points.push(q[3].map(single));
            if !s.pressure.is_empty() {
                p.pressure.push(press(*b));
            }
            if handles {
                let h = [q[2][0] - q[3][0], q[2][1] - q[3][1]].map(single);
                p.handles.push([h[0], h[1], 0.0, 0.0]);
            }
            open = *b == 1.0;
        }
        if stays.last().is_none_or(|r| r[1] < 1.0) {
            open = false;
        }
    }
    if !any {
        return None;
    }
    // Crumbs that nobody could have meant to keep.
    let long = |s: &Stroke| -> f64 {
        let ways = s.points.windows(2);
        ways.map(|w| f64::from(w[1][0] - w[0][0]).hypot(f64::from(w[1][1] - w[0][1])))
            .sum()
    };
    out.retain(|p| long(p) > radius * 0.15 && p.points.len() > 1);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_core::Id;

    fn line(points: Vec<[f32; 2]>, curve: bool) -> Stroke {
        Stroke {
            points,
            width: 2.0,
            color: [0, 0, 0, 255],
            pressure: vec![],
            curve,
            handles: vec![],
            id: Id::NONE,
            extra: None,
        }
    }

    #[test]
    fn a_line_is_cut_where_the_eraser_was() {
        let s = line(vec![[0.0, 0.0], [100.0, 0.0]], false);
        let p = cut(&s, &[[50.0, -20.0], [50.0, 20.0]], 9.5).unwrap();
        assert_eq!(p.len(), 2);
        assert!((p[0].points[1][0] - 40.0).abs() < 0.1 && (p[1].points[0][0] - 60.0).abs() < 0.1);
        assert_eq!(cut(&s, &[[50.0, 20.0], [90.0, 20.0]], 9.5), None);
        assert_eq!(cut(&s, &[[0.0, 0.0], [100.0, 0.0]], 9.5).unwrap(), []);
        // Two cuts in one part, and a tap on the end.
        let p = cut(
            &s,
            &[[20.0, -20.0], [20.0, 20.0], [80.0, 20.0], [80.0, -20.0]],
            5.0,
        )
        .unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(cut(&s, &[[0.0, 0.0]], 5.0).unwrap().len(), 1);
    }

    #[test]
    fn curves_keep_their_way() {
        let points = (0..40).map(|i| {
            let (sin, cos) = (i as f32 / 39.0 * std::f32::consts::TAU).sin_cos();
            [cos * 100.0, sin * 100.0]
        });
        let mut s = line(points.collect(), true);
        s.pressure = (0..40).map(|i| i as f32 / 39.0).collect();
        let p = cut(&s, &[[-120.0, 0.0], [-80.0, 0.0]], 10.0).unwrap();
        assert_eq!(p.len(), 2);
        for q in p.iter().flat_map(|p| &p.points) {
            assert!((q[0].hypot(q[1]) - 100.0).abs() < 0.1);
        }
        assert_eq!(p[0].pressure.len(), p[0].points.len());
        assert!((p[0].pressure.last().unwrap() - 0.48).abs() < 0.02);
        // With handles, like the shapes have them.
        let mut e = line(vec![], true);
        crate::shapes::put(&crate::shapes::Shape::Ellipse([0.0; 2], [100.0; 2]), &mut e);
        let p = cut(&e, &[[0.0, -120.0], [0.0, -80.0]], 10.0).unwrap();
        assert_eq!(p.len(), 2);
        for s in &p {
            assert_eq!(s.handles.len(), s.points.len());
            curve::flatten(s, 0.01, |q, _| {
                assert!((q[0].hypot(q[1]) - 100.0).abs() < 0.1)
            });
        }
    }
}
