//! Outline polygons of strokes whose width varies, for backends that can only fill.

use crate::Stroke;

/// Convex polygons, all with the same orientation, whose union is the stroke: one trapezoid per
/// segment, a fan of the joint disc on both sides of each joint, and two caps. Fill them as one
/// path with the non-zero rule. `tolerance` is the largest distance between an arc and its chords.
pub fn outline(s: &Stroke, tolerance: f64) -> Vec<Vec<[f32; 2]>> {
    let mut pts: Vec<([f64; 2], f64)> = Vec::with_capacity(s.points.len());
    for (i, p) in s.points.iter().enumerate() {
        let p = p.map(f64::from);
        if pts.last().is_none_or(|(q, _)| *q != p) {
            pts.push((p, f64::from(s.width) / 2.0 * f64::from(s.pressure_at(i))));
        }
    }
    let mut out = Vec::new();
    // Angles of the outward normals of each segment: left and right of its direction.
    let normals: Vec<[f64; 2]> = pts
        .windows(2)
        .map(|w| {
            let ((a, r0), (b, r1)) = (w[0], w[1]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let dir = (b[1] - a[1]).atan2(b[0] - a[0]);
            let lean = ((r0 - r1) / len).clamp(-0.999, 0.999).acos();
            [dir + lean, dir - lean]
        })
        .collect();
    let at = |(p, r): ([f64; 2], f64), angle: f64| [p[0] + r * angle.cos(), p[1] + r * angle.sin()];
    let mut add = |poly: &[[f64; 2]]| {
        let area: f64 = (0..poly.len())
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum();
        let mut c: Vec<[f32; 2]> = poly.iter().map(|p| p.map(|v| v as f32)).collect();
        if area < 0.0 {
            c.reverse();
        }
        out.push(c);
    };
    let fan = |c: ([f64; 2], f64), from: f64, sweep: f64| {
        let step = 2.0
            * (1.0 - tolerance / c.1.max(tolerance))
                .clamp(-1.0, 1.0)
                .acos();
        let n = (sweep.abs() / step.max(0.05)).ceil().max(1.0) as usize;
        let mut poly = vec![c.0];
        poly.extend((0..=n).map(|i| at(c, from + sweep * i as f64 / n as f64)));
        poly
    };
    use std::f64::consts::{PI, TAU};
    for (i, n) in normals.iter().enumerate() {
        let (a, b) = (pts[i], pts[i + 1]);
        add(&[at(a, n[0]), at(b, n[0]), b.0, at(b, n[1]), at(a, n[1]), a.0]);
        if let Some(m) = normals.get(i + 1) {
            for side in 0..2 {
                let sweep = (m[side] - n[side] + PI).rem_euclid(TAU) - PI;
                add(&fan(b, n[side], sweep));
            }
        }
    }
    if let (Some(first), Some(last)) = (normals.first(), normals.last()) {
        add(&fan(pts[0], first[0], TAU - (first[0] - first[1])));
        add(&fan(pts[pts.len() - 1], last[1], last[0] - last[1]));
    }
    out
}
