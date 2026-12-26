//! Taking hold of a shape: what the hand tool moves when it is pulled at some place, and what
//! becomes of the stroke. Corners and edges of straight shapes move alone. A curve gives way like a
//! wire: the place that is held follows the hand, and the farther away along the line, the less.

use bench_core::{Stroke, curve};

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far along the line from `a` to `b` is nearest to `p`, 0 to 1, and the distance there.
fn along(p: P, a: P, b: P) -> (f64, f64) {
    let way = sub(b, a);
    let t = (dot(sub(p, a), way) / dot(way, way).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    (t, far([a[0] + way[0] * t, a[1] + way[1] * t], p))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hold {
    /// Points that are one corner.
    Corner(Vec<usize>),
    /// Both corners at its ends, and the only direction for the edge of a rectangle, which stays one.
    Edge(Vec<usize>, Option<P>),
    /// So far along the line.
    Curve(f64),
    /// Inside a closed shape, or in the middle of a single line.
    Whole,
}

impl Hold {
    /// Not only something inside.
    pub fn is_line(&self) -> bool {
        *self != Self::Whole
    }
}

/// Straight from point to point.
fn corners(s: &Stroke) -> Option<Vec<P>> {
    let straight = s.points.len() == 2
        || !s.handles.is_empty() && s.handles.iter().flatten().all(|v| *v == 0.0);
    straight.then(|| s.points.iter().map(|p| p.map(f64::from)).collect())
}

/// The line as short straight parts: place, width factor and the way up to there. Between two points
/// of the stroke never longer than `step`.
fn walk(s: &Stroke, step: f64, most: usize) -> Vec<(P, f64, f64)> {
    let at = |i: usize| s.points[i].map(f64::from);
    let mut out = vec![(at(0), f64::from(s.pressure_at(0)), 0.0)];
    // A stroke may have no more points than fit into a file.
    let free = most.saturating_sub(s.points.len()) / s.points.len().max(1);
    for i in 0..s.points.len() - 1 {
        let q = curve::cubic(s, i);
        let long: f64 = q.windows(2).map(|w| far(w[0], w[1])).sum();
        let n = ((long / step).ceil() as usize).clamp(1, 1 + free.min(256));
        let (a, b) = (s.pressure_at(i), s.pressure_at(i + 1));
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let p = [0, 1].map(|j| (0..4).map(|m| w[m] * q[m][j]).sum());
            let (last, _, gone) = out[out.len() - 1];
            let press = f64::from(a) * u + f64::from(b) * t;
            out.push((p, press, gone + far(last, p)));
        }
    }
    out
}

fn closed(line: &[(P, f64, f64)], width: f64) -> bool {
    let (first, last) = (line[0], line[line.len() - 1]);
    far(first.0, last.0) <= (last.2 * 0.04).max(width * 0.5) && last.2 > width * 2.0
}

fn holds(line: &[(P, f64, f64)], p: P) -> bool {
    let next = line.iter().skip(1).chain(&line[..1]);
    line.iter().zip(next).fold(false, |inside, (a, b)| {
        let (a, b) = (a.0, b.0);
        inside
            ^ ((a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
    })
}

/// What is held at `p`. `near`: how far beside the line that may be.
pub fn hold(s: &Stroke, p: P, near: f64) -> Option<Hold> {
    let half = f64::from(s.width) / 2.0;
    if let Some(c) = corners(s) {
        let same = |q: P| -> Vec<usize> {
            let close = (0..c.len()).filter(|&i| far(c[i], q) <= half * 0.1);
            close.collect()
        };
        let nearest = (0..c.len()).min_by(|&a, &b| far(c[a], p).total_cmp(&far(c[b], p)))?;
        // Short edges must leave some room in their middle.
        let shortest = c
            .windows(2)
            .map(|w| far(w[0], w[1]))
            .fold(f64::MAX, f64::min);
        if far(c[nearest], p) <= (near * 1.5 + half).min(shortest * 0.4).max(half) {
            return Some(Hold::Corner(same(c[nearest])));
        }
        let edge = (0..c.len() - 1)
            .map(|i| (i, along(p, c[i], c[i + 1]).1))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, away)) = edge
            && away <= near + half
        {
            if c.len() == 2 {
                return Some(Hold::Whole);
            }
            let mut ends = same(c[i]);
            ends.extend(same(c[i + 1]));
            ends.sort_unstable();
            ends.dedup();
            return Some(Hold::Edge(
                ends,
                is_rectangle(&c).then(|| across(c[i], c[i + 1])),
            ));
        }
    }
    let line = walk(s, near, usize::MAX);
    if corners(s).is_none() {
        let part = line.windows(2).map(|w| {
            let (t, away) = along(p, w[0].0, w[1].0);
            (w[0].2 + (w[1].2 - w[0].2) * t, away)
        });
        let (place, away) = part.min_by(|a, b| a.1.total_cmp(&b.1))?;
        if away <= near + half {
            return Some(Hold::Curve(place));
        }
    }
    (closed(&line, f64::from(s.width)) && holds(&line, p)).then_some(Hold::Whole)
}

fn across(a: P, b: P) -> P {
    let long = far(a, b).max(f64::MIN_POSITIVE);
    [-(b[1] - a[1]) / long, (b[0] - a[0]) / long]
}

fn is_rectangle(c: &[P]) -> bool {
    c.len() == 5
        && far(c[0], c[4]) <= far(c[0], c[2]) * 1e-3
        && c[..].windows(3).all(|w| {
            let (u, v) = (sub(w[1], w[0]), sub(w[2], w[1]));
            dot(u, v).abs() <= 0.02 * dot(u, u).sqrt() * dot(v, v).sqrt()
        })
}

/// A stroke that is held.
#[derive(Clone, Debug)]
pub struct Grab {
    stroke: Stroke,
    hold: Hold,
    from: P,
    /// For a curve: all of it, and whether it is closed.
    line: Vec<(P, f64, f64)>,
    closed: bool,
    /// How much of a curve gives way at least, to each side.
    reach: f64,
}

impl Grab {
    /// `reach`: see above. `most`: points of a stroke.
    pub fn new(stroke: Stroke, hold: Hold, from: P, reach: f64, most: usize) -> Self {
        let line = if matches!(hold, Hold::Curve(_)) {
            walk(&stroke, reach / 10.0, most)
        } else {
            Vec::new()
        };
        Self {
            closed: !line.is_empty() && closed(&line, f64::from(stroke.width)),
            stroke,
            hold,
            from,
            line,
            reach,
        }
    }

    /// Not a corner or an edge of something straight.
    pub fn is_curve(&self) -> bool {
        matches!(self.hold, Hold::Curve(_))
    }

    /// The stroke when the hand is at `to`.
    pub fn pulled(&self, to: P) -> Stroke {
        let d = sub(to, self.from);
        let mut s = self.stroke.clone();
        match &self.hold {
            Hold::Corner(at) | Hold::Edge(at, None) => shift(&mut s, at, d),
            Hold::Edge(at, Some(way)) => {
                let by = dot(d, *way);
                shift(&mut s, at, way.map(|v| v * by));
            }
            Hold::Curve(place) => {
                let whole = self.line[self.line.len() - 1].2;
                let most = if self.closed { whole / 2.0 } else { whole };
                // A long pull needs a long part, otherwise it becomes a spike.
                let reach = (self.reach + 1.2 * d[0].hypot(d[1])).min(most.max(1e-12));
                let moved = |&(p, _, gone): &(P, f64, f64)| {
                    let mut away = (gone - place).abs();
                    if self.closed {
                        away = away.min(whole - away);
                    }
                    let t = (away / reach).min(1.0);
                    let w = (1.0 - t * t).powi(2);
                    [0, 1].map(|i| (p[i] + d[i] * w) as f32)
                };
                s.points = self.line.iter().map(moved).collect();
                if !s.pressure.is_empty() {
                    s.pressure = self.line.iter().map(|l| l.1 as f32).collect();
                }
                s.handles = Vec::new();
                s.curve = true;
            }
            Hold::Whole => {
                let all: Vec<usize> = (0..s.points.len()).collect();
                shift(&mut s, &all, d);
            }
        }
        s.tidy();
        s
    }
}

fn shift(s: &mut Stroke, at: &[usize], d: P) {
    for &i in at {
        let p = s.points[i];
        s.points[i] = [0, 1].map(|k| (f64::from(p[k]) + d[k]) as f32);
    }
}

/// Dots that show where a stroke can be held: all of its corners, or the place on the curve that is
/// nearest. The first one is what is held now.
pub fn dots(s: &Stroke, hold: &Hold, near: f64) -> Vec<P> {
    let at = |i: usize| s.points[i].map(f64::from);
    match hold {
        Hold::Corner(c) => {
            let others = (0..s.points.len()).filter(|i| !c.contains(i));
            c.first()
                .copied()
                .into_iter()
                .chain(others)
                .map(at)
                .collect()
        }
        Hold::Edge(ends, _) => {
            let pair = ends.iter().find(|i| ends.contains(&(*i + 1)));
            let middle = pair.map(|&i| {
                let (p, q) = (at(i), at(i + 1));
                [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
            });
            middle
                .into_iter()
                .chain((0..s.points.len()).map(at))
                .collect()
        }
        Hold::Curve(place) => {
            let line = walk(s, near, usize::MAX);
            let i = line
                .partition_point(|l| l.2 < *place)
                .clamp(1, line.len() - 1);
            let (a, b) = (line[i - 1], line[i]);
            let t = ((place - a.2) / (b.2 - a.2).max(1e-12)).clamp(0.0, 1.0);
            vec![[0, 1].map(|k| a.0[k] + (b.0[k] - a.0[k]) * t)]
        }
        Hold::Whole => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_core::Id;

    fn line(points: Vec<[f32; 2]>, straight: bool) -> Stroke {
        Stroke {
            handles: if straight {
                vec![[0.0; 4]; points.len()]
            } else {
                Vec::new()
            },
            points,
            width: 2.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            id: Id::NONE,
            extra: None,
        }
    }

    #[test]
    fn every_place_has_its_hold() {
        let s = line(
            vec![[0.0, 0.0], [100.0, 0.0], [60.0, 80.0], [0.0, 0.0]],
            true,
        );
        assert_eq!(hold(&s, [1.0, 2.0], 5.0), Some(Hold::Corner(vec![0, 3])));
        assert_eq!(
            hold(&s, [50.0, -3.0], 5.0),
            Some(Hold::Edge(vec![0, 1, 3], None))
        );
        assert_eq!(hold(&s, [55.0, 30.0], 5.0), Some(Hold::Whole));
        assert_eq!(hold(&s, [50.0, -30.0], 5.0), None);
        assert_eq!(
            dots(&s, &Hold::Edge(vec![0, 1, 3], None), 5.0)[0],
            [50.0, 0.0]
        );
        // A line: its ends, and the rest moves it.
        let s = line(vec![[0.0, 0.0], [100.0, 0.0]], true);
        assert_eq!(hold(&s, [98.0, 2.0], 5.0), Some(Hold::Corner(vec![1])));
        assert_eq!(hold(&s, [50.0, 2.0], 5.0), Some(Hold::Whole));
        // Drawn by hand, and open: there is no inside.
        let bow = (0..=20).map(|i| (i as f32 / 20.0 * 3.0).sin_cos());
        let s = line(bow.map(|(y, x)| [x * 50.0, y * 50.0]).collect(), false);
        let Some(Hold::Curve(at)) = hold(&s, [2.0, 51.0], 5.0) else {
            panic!("the top");
        };
        assert!((at - 77.0).abs() < 4.0, "{at}");
        assert_eq!(hold(&s, [0.0, 20.0], 5.0), None);
    }

    #[test]
    fn far_parts_of_a_curve_stay() {
        let mut s = line((0..=200).map(|i| [i as f32 * 2.0, 0.0]).collect(), false);
        s.pressure = (0..=200).map(|i| i as f32 / 200.0).collect();
        let g = Grab::new(s.clone(), Hold::Curve(200.0), [200.0, 0.0], 40.0, 60_000);
        let new = g.pulled([200.0, 30.0]);
        assert_eq!(new.pressure.len(), new.points.len());
        let at = |x: f32| {
            let p = new
                .points
                .iter()
                .min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs()));
            p.unwrap()[1]
        };
        assert!((at(200.0) - 30.0).abs() < 0.1 && at(100.0) == 0.0 && at(300.0) == 0.0);
        assert!(at(180.0) > 15.0 && at(180.0) < 30.0);
        // Back again, nothing has changed.
        let same = g.pulled([200.0, 0.0]);
        assert!(same.points.iter().all(|p| p[1].abs() < 1e-3));
    }
}
