//! Dashed arrows. Such an arrow is a stroke like any other one, with the same five points, so everything that can be done
//! with an arrow is done as before. Only what is drawn of it has gaps.
//!
//! An arrow whose points have a pressure is a dashed one: others never have any. So neither the file nor what is told to
//! others needs anything new, and older versions show it as a line without gaps.

use crate::{Stroke, curve};

type P = [f64; 2];

/// Of the line in the middle of a dash, and from its end to the next one, in widths. The ends are round.
const DASH: f64 = 2.0;
const GAP: f64 = 3.2;
/// More than that nobody could count. Then they are longer.
const MOST: f64 = 200.0;
/// A curve is measured in so many straight parts.
const PARTS: usize = 128;

fn between(a: P, b: P, t: f64) -> P {
    [0, 1].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// The part of a curve between two places on it.
fn part([a, b, c, d]: [P; 4], from: f64, to: f64) -> [P; 4] {
    // Cut at `t`: what is before it, and what is after it.
    let cut = |[a, b, c, d]: [P; 4], t: f64| {
        let (ab, bc, cd) = (between(a, b, t), between(b, c, t), between(c, d, t));
        let (l, r) = (between(ab, bc, t), between(bc, cd, t));
        let m = between(l, r, t);
        ([a, ab, l, m], [m, r, cd, d])
    };
    let first = cut([a, b, c, d], to).0;
    let left = if to > 0.0 { from / to } else { 0.0 };
    cut(first, left).1
}

/// Places on a curve after which one has gone these parts of the way.
fn after(q: [P; 4], ways: &[f64]) -> Vec<f64> {
    let at = |i: usize| part(q, 0.0, i as f64 / PARTS as f64)[3];
    let mut sums = vec![0.0];
    let mut last = q[0];
    for i in 1..=PARTS {
        let p = at(i);
        sums.push(sums[i - 1] + (p[0] - last[0]).hypot(p[1] - last[1]));
        last = p;
    }
    let place = |way: &f64| {
        let i = sums.partition_point(|s| s < way).clamp(1, PARTS);
        let long = sums[i] - sums[i - 1];
        let rest = if long > 0.0 {
            (way - sums[i - 1]) / long
        } else {
            0.0
        };
        (i as f64 - 1.0 + rest.clamp(0.0, 1.0)) / PARTS as f64
    };
    ways.iter().map(place).collect()
}

fn long([a, b, c, d]: [P; 4]) -> f64 {
    let far = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]);
    if far(a, b) + far(b, c) + far(c, d) <= far(a, d) * (1.0 + 1e-9) {
        return far(a, d);
    }
    let at = |i: usize| part([a, b, c, d], 0.0, i as f64 / PARTS as f64)[3];
    (0..PARTS).map(|i| far(at(i), at(i + 1))).sum()
}

impl Stroke {
    pub fn is_dashed(&self) -> bool {
        self.extra().arrow.is_some() && !self.pressure.is_empty()
    }

    /// Only for arrows.
    pub fn set_dashed(&mut self, on: bool) {
        self.pressure = vec![1.0; if on { self.points.len() } else { 0 }];
    }

    /// The curves that one sees of the line from the beginning to the tip. It begins and ends with one.
    fn parts(&self) -> Vec<[P; 4]> {
        let q = curve::cubic(self, 0);
        let (long, w) = (long(q), f64::from(self.width));
        let count = (long / w + GAP) / (DASH + GAP);
        // Not a number if it has no width.
        let count = if count >= 1.5 {
            count.round().min(MOST)
        } else {
            1.0
        };
        if count < 2.0 {
            return vec![q];
        }
        let by = long / (count * DASH + (count - 1.0) * GAP);
        let ends = (0..count as usize).flat_map(|i| {
            let from = i as f64 * (DASH + GAP) * by;
            [from, from + DASH * by]
        });
        let ends = after(q, &ends.collect::<Vec<f64>>());
        ends.chunks(2).map(|e| part(q, e[0], e[1])).collect()
    }

    /// All that one sees of a dashed arrow as one line, which has no width where the gaps are.
    pub fn with_gaps(&self) -> Stroke {
        let mut s = Stroke {
            points: Vec::new(),
            pressure: Vec::new(),
            handles: Vec::new(),
            ..self.clone()
        };
        s.set_extra(|e| e.arrow = None);
        let mut put = |p: P, h: [f64; 4], width: f32| {
            s.points.push(p.map(|v| v as f32));
            s.handles.push(h.map(|v| v as f32));
            s.pressure.push(width);
        };
        let parts = self.parts();
        for (i, [a, b, c, d]) in parts.iter().copied().enumerate() {
            // Twice at the same place: there the width changes, and both ends are round.
            if i > 0 {
                put(a, [0.0; 4], 0.0);
            }
            put(a, [0.0, 0.0, b[0] - a[0], b[1] - a[1]], 1.0);
            put(d, [c[0] - d[0], c[1] - d[1], 0.0, 0.0], 1.0);
            if i + 1 < parts.len() {
                put(d, [0.0; 4], 0.0);
            }
        }
        for p in self.points.iter().skip(2) {
            put(p.map(f64::from), [0.0; 4], 1.0);
        }
        s
    }

    /// The same as lines of their own: the dashes, and the head.
    pub fn dashes(&self) -> Vec<Stroke> {
        let line = |points: Vec<[f32; 2]>, handles: Vec<[f32; 4]>| {
            let mut s = Stroke {
                points,
                handles,
                pressure: Vec::new(),
                ..self.clone()
            };
            s.set_extra(|e| e.arrow = None);
            s
        };
        let dash = |[a, b, c, d]: [P; 4]| {
            let handles = [
                [0.0, 0.0, b[0] - a[0], b[1] - a[1]],
                [c[0] - d[0], c[1] - d[1], 0.0, 0.0],
            ];
            let points = [a, d].map(|p| p.map(|v| v as f32));
            line(
                points.to_vec(),
                handles.map(|h| h.map(|v| v as f32)).to_vec(),
            )
        };
        let mut out: Vec<Stroke> = self.parts().into_iter().map(dash).collect();
        if let [_, _, a, tip, b] = self.points[..] {
            out.push(line(vec![a, tip, b], vec![[0.0; 4]; 3]));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Arrow, Id};

    fn arrow(to: [f32; 2], bent: f32) -> Stroke {
        let mut s = Stroke {
            id: Id::NONE,
            points: vec![
                [0.0; 2],
                to,
                [to[0] - 9.0, to[1] - 5.0],
                to,
                [to[0] - 9.0, to[1] + 5.0],
            ],
            width: 3.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            handles: vec![[0.0; 4]; 5],
            extra: None,
        };
        s.handles[0] = [0.0, 0.0, to[0] / 3.0, bent];
        s.handles[1] = [-to[0] / 3.0, bent, 0.0, 0.0];
        s.set_extra(|e| e.arrow = Some(Arrow::default()));
        s
    }

    #[test]
    fn an_arrow_gets_gaps_and_stays_an_arrow() {
        for bent in [0.0, 80.0] {
            let mut s = arrow([300.0, 0.0], bent);
            assert!(!s.is_dashed());
            let whole = s.clone();
            s.set_dashed(true);
            assert!(s.is_dashed() && s.points == whole.points);
            let all = s.dashes();
            // The head is one of them, and nothing of it is dashed again.
            assert!(all.len() > 15 && all.iter().all(|d| !d.is_dashed()));
            assert_eq!(all[0].points[0], [0.0; 2]);
            let last = &all[all.len() - 2];
            let end = last.points[1];
            assert!(
                (end[0] - 300.0).abs() < 0.01 && end[1].abs() < 0.01,
                "{end:?}"
            );
            // All are of the same length, and so are the gaps.
            let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            let dashes = &all[..all.len() - 1];
            let long: Vec<f32> = dashes
                .iter()
                .map(|d| far(d.points[0], d.points[1]))
                .collect();
            let gaps: Vec<f32> = dashes
                .windows(2)
                .map(|d| far(d[0].points[1], d[1].points[0]))
                .collect();
            for all in [long, gaps] {
                let (least, most) = all
                    .iter()
                    .fold((f32::MAX, 0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
                assert!(most / least < 1.06 && least > 5.0, "{all:?}");
            }
            // As one line it is the same, with nothing in the gaps.
            let line = s.with_gaps();
            assert!(
                line.points.len() == line.pressure.len() && line.points.len() == line.handles.len()
            );
            assert_eq!(
                line.pressure.iter().filter(|p| **p == 0.0).count(),
                2 * gaps_of(&line)
            );
            assert_eq!(gaps_of(&line), all.len() - 2);
            s.set_dashed(false);
            assert_eq!(s, whole);
        }
    }

    fn gaps_of(s: &Stroke) -> usize {
        s.pressure
            .windows(2)
            .filter(|p| p[0] == 0.0 && p[1] == 0.0)
            .count()
    }

    #[test]
    fn short_and_endless_ones_can_be_drawn() {
        for (to, width) in [
            (4.0, 3.0),
            (0.0, 3.0),
            (300.0, 0.0),
            (1e6, 0.01),
            (1.0, 1e6),
        ] {
            let mut s = arrow([to, 0.0], 0.0);
            s.width = width;
            s.set_dashed(true);
            let line = s.with_gaps();
            assert!(line.points.len() >= 5 && line.points.len() < 900);
            assert!(line.points.iter().flatten().all(|v| v.is_finite()));
            assert!(line.handles.iter().flatten().all(|v| v.is_finite()));
        }
    }
}
