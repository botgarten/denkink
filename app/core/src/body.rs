//! What an arrow holds on to: not the box around a figure, but its lines, so that it ends just before them.

use backend_capsule::{Drawn, Motion};
use bench_core::deep::Place;
use bench_core::{Stroke, area, curve};

type P = [f64; 2];

/// More points than this do not make an end any better.
const MOST: usize = 240;

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    middle: P,
    /// Lines, and half their width.
    runs: Vec<(Vec<P>, f64)>,
}

/// The rope around some points, closed.
fn hull(mut all: Vec<P>) -> Vec<P> {
    all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    all.dedup();
    if all.len() < 3 {
        return all;
    }
    let left = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let half = |all: &mut dyn Iterator<Item = P>| {
        let mut out: Vec<P> = Vec::new();
        for p in all {
            while out.len() > 1 && left(out[out.len() - 2], out[out.len() - 1], p) <= 0.0 {
                out.pop();
            }
            out.push(p);
        }
        out
    };
    let mut out = half(&mut all.iter().copied());
    out.pop();
    out.extend(half(&mut all.iter().rev().copied()));
    out
}

fn frame(all: impl Iterator<Item = (P, f64)>) -> Option<[f64; 4]> {
    let one = |(p, r): (P, f64)| [p[0] - r, p[1] - r, p[0] + r, p[1] + r];
    all.map(one).reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

fn corners(b: [f64; 4]) -> Vec<P> {
    vec![
        [b[0], b[1]],
        [b[2], b[1]],
        [b[2], b[3]],
        [b[0], b[3]],
        [b[0], b[1]],
    ]
}

/// The points of a stroke as they are seen from `here`, and half its width there.
fn seen(d: &Drawn, here: &Place) -> (Vec<P>, f64) {
    let (s, map) = (d.stroke(), d.place.to(here));
    let half = f64::from(s.width) / 2.0;
    let points = if s.image().is_some() {
        s.points.iter().map(|p| p.map(f64::from)).collect()
    } else {
        flat(s)
    };
    (
        points.into_iter().map(|p| map.at(p)).collect(),
        half * map.scale,
    )
}

/// Its line as a few straight ones.
pub fn flat(s: &Stroke) -> Vec<P> {
    let b = bench_core::cull::bbox(s).map(f64::from);
    let mut near = ((b[2] - b[0]).hypot(b[3] - b[1]) * 5e-4).max(f64::MIN_POSITIVE);
    for _ in 0..12 {
        let mut out = Vec::new();
        curve::flatten(s, near, |p, _| out.push(p));
        if out.len() <= MOST {
            return out;
        }
        near *= 2.0;
    }
    let step = s.points.len().div_ceil(MOST);
    let last = s.points.last().into_iter();
    let some = s.points.iter().step_by(step).chain(last);
    some.map(|p| p.map(f64::from)).collect()
}

impl Body {
    pub fn of_box(b: [f64; 4]) -> Self {
        Self {
            middle: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
            runs: vec![(corners(b), 0.0)],
        }
    }

    /// All of a group. What goes around something counts with its line, everything else with the rope around it.
    pub fn of(all: &[Drawn], here: &Place) -> Option<Self> {
        let (mut runs, mut loose, mut words) = (Vec::new(), Vec::new(), Vec::<(P, f64)>::new());
        for d in all {
            let e = d.stroke().extra();
            if e.arrow.is_some() {
                continue;
            }
            let (points, half) = seen(d, here);
            if points.iter().flatten().any(|v| !v.is_finite()) {
                continue;
            }
            if e.text.is_some() {
                words.extend(points.into_iter().map(|p| (p, half)));
            } else if area::is_closed(d.stroke()) {
                let mut points = points;
                points.extend(points.first().copied());
                runs.push((points, half));
            } else {
                loose.push((points, half));
            }
        }
        if let Some(b) = frame(words.into_iter()) {
            runs.push((corners(b), 0.0));
        }
        let half = loose.iter().map(|l| l.1).fold(0.0, f64::max);
        let loose: Vec<P> = loose.into_iter().flat_map(|l| l.0).collect();
        if !loose.is_empty() {
            runs.push((hull(loose), half));
        }
        Self::with(runs)
    }

    fn with(runs: Vec<(Vec<P>, f64)>) -> Option<Self> {
        let every = runs.iter().flat_map(|(l, r)| l.iter().map(|p| (*p, *r)));
        let b = frame(every)?;
        Some(Self {
            middle: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
            runs,
        })
    }

    pub fn middle(&self) -> P {
        self.middle
    }

    pub fn moved(&self, m: &Motion) -> Self {
        let scale = {
            let (a, b) = (m.at([0.0; 2]), m.at([1.0, 0.0]));
            (b[0] - a[0]).hypot(b[1] - a[1])
        };
        let run = |(l, r): &(Vec<P>, f64)| {
            let l: Vec<P> = l.iter().map(|p| m.at(*p)).collect();
            (l, r * scale)
        };
        Self::with(self.runs.iter().map(run).collect()).unwrap_or_else(|| self.clone())
    }

    /// Larger than what is seen of it from its middle.
    pub fn size(&self) -> f64 {
        let far = |p: &P| (p[0] - self.middle[0]).hypot(p[1] - self.middle[1]);
        let run = |(l, r): &(Vec<P>, f64)| l.iter().map(far).fold(0.0, f64::max) + r;
        self.runs.iter().map(run).fold(0.0, f64::max)
    }

    /// Where the way from its middle to `p` is `room` away from it for the last time. If `p` is nearer, that is it.
    pub fn edge(&self, p: P, room: f64) -> P {
        let m = self.middle;
        let last = |runs: &[(Vec<P>, f64)]| {
            let lines = runs
                .iter()
                .flat_map(|(l, r)| l.windows(2).map(move |w| ([w[0], w[1]], r + room)));
            lines
                .filter_map(|(l, r)| leaves(m, p, l, r))
                .reduce(f64::max)
        };
        // Beside all lines, as between the ends of a horseshoe.
        let t = last(&self.runs).or_else(|| {
            let all = self.runs.iter().flat_map(|(l, _)| l.iter().copied());
            let half = self.runs.iter().map(|r| r.1).fold(0.0, f64::max);
            last(&[(hull(all.collect()), half)])
        });
        match t {
            Some(t) if t < 1.0 => [0, 1].map(|i| m[i] + (p[i] - m[i]) * t),
            Some(_) => p,
            None => m,
        }
    }
}

/// How far on the way from `m` to `p`, which is 1, one is nearer than `r` to a line for the last time.
fn leaves(m: P, p: P, [a, b]: [P; 2], r: f64) -> Option<f64> {
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1];
    let way = sub(p, m);
    let long = dot(way, way);
    if long <= 0.0 {
        return None;
    }
    let mut last: Option<f64> = None;
    let mut found = |t: f64| {
        if t >= 0.0 {
            last = Some(last.map_or(t, |l| l.max(t)));
        }
    };
    for c in [a, b] {
        let from = sub(m, c);
        let (half, rest) = (dot(from, way) / long, (dot(from, from) - r * r) / long);
        let root = half * half - rest;
        if root >= 0.0 {
            found(root.sqrt() - half);
        }
    }
    let line = sub(b, a);
    let size = dot(line, line).sqrt();
    if size > 0.0 {
        let side = [-line[1] / size, line[0] / size];
        let across = dot(way, side);
        if across != 0.0 {
            for sign in [1.0, -1.0] {
                let t = (sign * r - dot(sub(m, a), side)) / across;
                let at = [m[0] + way[0] * t, m[1] + way[1] * t];
                let along = dot(sub(at, a), line) / size;
                if (0.0..=size).contains(&along) {
                    found(t);
                }
            }
        }
    }
    last
}
