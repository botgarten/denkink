//! Filters against a shaky hand.
//!
//! `Line` is for drawing by hand: it looks at the shape of the line, both ways, so it does not lag.
//! The others know only the past, and work on px with the time of each point.

use crate::input::{Input, Trace};
use std::collections::VecDeque;
use std::time::Instant;

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    None,
    /// Mean of the last 30 ms.
    Window,
    Exponential,
    OneEuro,
    /// See `Line`. No `Smoother` does this.
    Line,
}

impl Filter {
    /// Those that work point by point.
    pub const ALL: [Self; 4] = [Self::None, Self::Window, Self::Exponential, Self::OneEuro];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Window => "window",
            Self::Exponential => "exponential",
            Self::OneEuro => "one-euro",
            Self::Line => "line",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter().chain([Self::Line]);
        all.find(|f| f.name() == s)
    }
}

/// Seconds.
const WINDOW: f64 = 0.030;
/// Delays a steady movement as much as the window does: by half its length.
const TIME_CONSTANT: f64 = 0.015;
/// 1€ filter: the cutoff in Hz at rest, its growth per px/s, and the cutoff for the speed.
const MIN_CUTOFF: f64 = 1.0;
const BETA: f64 = 0.007;
const SPEED_CUTOFF: f64 = 1.0;

/// Weight of a new value in a low pass with this cutoff.
fn weight(cutoff: f64, dt: f64) -> f64 {
    let r = std::f64::consts::TAU * cutoff * dt;
    r / (r + 1.0)
}

fn mix(a: P, b: P, t: f64) -> P {
    [0, 1].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub struct Smoother {
    filter: Filter,
    last: f64,
    raw: P,
    out: P,
    speed: P,
    /// Time and place of the points that the window reaches, and one before them.
    recent: VecDeque<(f64, P)>,
}

impl Smoother {
    /// `t` in seconds, from any origin.
    pub fn new(filter: Filter, t: f64, p: P) -> Self {
        Self {
            filter,
            last: t,
            raw: p,
            out: p,
            speed: [0.0; 2],
            recent: VecDeque::from([(t, p)]),
        }
    }

    pub fn push(&mut self, t: f64, p: P) -> P {
        // Two events may carry the same time.
        let dt = (t - self.last).max(1e-4);
        self.out = match self.filter {
            Filter::None | Filter::Line => p,
            Filter::Window => self.window(t, p),
            Filter::Exponential => mix(self.out, p, 1.0 - (-dt / TIME_CONSTANT).exp()),
            Filter::OneEuro => {
                let now = [0, 1].map(|i| (p[i] - self.raw[i]) / dt);
                self.speed = mix(self.speed, now, weight(SPEED_CUTOFF, dt));
                let cutoff = MIN_CUTOFF + BETA * self.speed[0].hypot(self.speed[1]);
                mix(self.out, p, weight(cutoff, dt))
            }
        };
        (self.last, self.raw) = (t, p);
        self.out
    }

    /// The mean over time, not over points: the pointer stays where it is until the next one.
    fn window(&mut self, t: f64, p: P) -> P {
        self.recent.push_back((t, p));
        let from = t - WINDOW;
        while self.recent.len() > 2 && self.recent[1].0 <= from {
            self.recent.pop_front();
        }
        // Before the stroke's start it was at the start.
        let mut sum = [0.0; 2];
        let mut since = from;
        for k in 1..self.recent.len() {
            let (a, b) = (self.recent[k - 1], self.recent[k]);
            let end = b.0.max(since);
            // In between it moved in a line.
            let span = (b.0 - a.0).max(1e-9);
            let at = |t: f64| mix(a.1, b.1, ((t - a.0) / span).clamp(0.0, 1.0));
            let mid = mix(at(since), at(end), 0.5);
            sum = [0, 1].map(|i| sum[i] + mid[i] * (end - since));
            since = end;
        }
        sum.map(|s| s / WINDOW)
    }
}

/// Points of the smoothed line are this far apart, in points of the screen.
pub const STEP: f64 = 2.0;
/// A new place counts from this distance on. Less is trembling or a resting finger.
const MOVED: f64 = 0.5;
/// Width of the bell curve, in steps: for the brush's width in points, and its limits.
const SPREAD: f64 = 0.85 / STEP;
const SPREADS: [f64; 2] = [1.5, 3.0];
/// How far the bell curve reaches at most.
const REACH: usize = 9;
/// The direction at a place is taken over this many steps.
const ARM: usize = 4;
/// Both sides of a corner have to be straight for this many steps: from the first number on it is
/// protected a little, from the second on completely.
const STRAIGHT: [f64; 2] = [12.0, 17.0];
/// The line can still change this many steps before its end.
const OPEN: usize = REACH + ARM + STRAIGHT[1] as usize + 1;
/// So that zooming out while drawing does not make millions of steps.
const MOST_STEPS: f64 = 256.0;

/// Smooths a growing line by its shape: every place becomes the mean of those before and after it,
/// weighted by a bell curve. Its ends stay where they are, so the line always reaches the pointer.
/// Corners between two straight sides and sharp turns stay as well. Slow and fast drawing give the
/// same result, because only the distance counts.
///
/// Works in points of the screen.
pub struct Line {
    spread: f64,
    /// The places that count.
    raw: Vec<P>,
    /// Places at even distances on a curve through `raw`. The first `fixed` do not change any more,
    /// and `rest` is the way that was left when they ended.
    even: Vec<P>,
    fixed: usize,
    rest: f64,
    /// How much of a corner each place is, 0 to 1.
    corner: Vec<f64>,
    pub out: Vec<P>,
}

fn gap(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn ramp(v: f64, [from, to]: [f64; 2]) -> f64 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

/// Places every `STEP` on the curve from `b` to `c`, `rest` before the first one.
fn walk([a, b, c, d]: [P; 4], rest: &mut f64, out: &mut Vec<P>) {
    let length = gap(b, c);
    if length == 0.0 {
        return;
    }
    // A Catmull-Rom curve whose time runs with the root of the distance: points at very different
    // distances give no loops.
    let times = [gap(a, b), length, gap(c, d)].map(f64::sqrt);
    let slope = |p: P, q: P, r: P, before: f64, after: f64| {
        [0, 1].map(|i| {
            if before == 0.0 {
                (r[i] - q[i]) / after
            } else if after == 0.0 {
                (q[i] - p[i]) / before
            } else {
                ((q[i] - p[i]) / before * after + (r[i] - q[i]) / after * before) / (before + after)
            }
        })
    };
    let from = slope(a, b, c, times[0], times[1]);
    let to = slope(b, c, d, times[1], times[2]);
    let step = STEP.max(length / MOST_STEPS);
    let parts = (length / step * 2.0).ceil().max(1.0);
    let mut last = b;
    for k in 1..=parts as usize {
        let t = k as f64 / parts;
        let (t2, t3) = (t * t, t * t * t);
        let p = [0, 1].map(|i| {
            (2.0 * t3 - 3.0 * t2 + 1.0) * b[i]
                + (t3 - 2.0 * t2 + t) * times[1] * from[i]
                + (3.0 * t2 - 2.0 * t3) * c[i]
                + (t3 - t2) * times[1] * to[i]
        });
        let way = gap(last, p);
        let mut gone = 0.0;
        while way - gone >= *rest {
            gone += *rest;
            out.push(mix(last, p, gone / way));
            *rest = step;
        }
        *rest -= way - gone;
        last = p;
    }
}

impl Line {
    /// `width` of the brush, in points.
    pub fn new(p: P, width: f64) -> Self {
        Self {
            spread: (width * SPREAD).clamp(SPREADS[0], SPREADS[1]),
            raw: vec![p],
            even: vec![p],
            fixed: 1,
            rest: STEP,
            corner: Vec::new(),
            out: vec![p],
        }
    }

    /// The pointer is at `p` now. Returns how many places of `out` are as they were.
    pub fn push(&mut self, p: P) -> usize {
        let settled = self.fixed.saturating_sub(OPEN);
        self.even.truncate(self.fixed);
        let n = self.raw.len();
        if gap(p, self.raw[n - 1]) >= MOVED {
            self.raw.push(p);
            if n >= 2 {
                // The curve up to the place before this one is known now.
                let a = self.raw[n.saturating_sub(3)];
                let curve = [a, self.raw[n - 2], self.raw[n - 1], p];
                walk(curve, &mut self.rest, &mut self.even);
                self.fixed = self.even.len();
            }
        }
        // The rest, up to the pointer.
        let mut rest = self.rest;
        let n = self.raw.len();
        let last = self.raw[n - 1];
        if n >= 2 {
            let a = self.raw[n.saturating_sub(3)];
            walk([a, self.raw[n - 2], last, p], &mut rest, &mut self.even);
        }
        walk(
            [self.raw[n.saturating_sub(2)], last, p, p],
            &mut rest,
            &mut self.even,
        );
        let end = self.even[self.even.len() - 1];
        if self.even.len() > self.fixed && gap(end, p) < STEP / 2.0 {
            self.even.pop();
        }
        if self.even.last() != Some(&p) {
            self.even.push(p);
        }
        self.smooth(settled);
        settled
    }

    fn smooth(&mut self, from: usize) {
        let n = self.even.len();
        let first = from.saturating_sub(REACH);
        self.corner.truncate(first);
        for i in first..n {
            self.corner.push(self.corner_at(i));
        }
        self.out.truncate(from);
        for i in from..n {
            // As far in both directions, so that a straight line keeps its length.
            let mut reach = REACH.min(i).min(n - 1 - i);
            for k in i.saturating_sub(REACH)..(i + REACH + 1).min(n) {
                if self.corner[k] > 0.0 {
                    let free = ((1.0 - self.corner[k]) * REACH as f64).round() as usize;
                    reach = reach.min(free.max(i.abs_diff(k)));
                }
            }
            let (mut sum, mut total) = (self.even[i], 1.0);
            for k in 1..=reach {
                let w = (-0.5 * (k as f64 / self.spread).powi(2)).exp();
                let (a, b) = (self.even[i - k], self.even[i + k]);
                sum = [0, 1].map(|j| sum[j] + w * (a[j] + b[j]));
                total += 2.0 * w;
            }
            self.out.push(sum.map(|v| v / total));
        }
    }

    /// Degrees that the line turns by here.
    fn turn(&self, i: usize) -> f64 {
        if i < ARM || i + ARM >= self.even.len() {
            return 0.0;
        }
        let (a, b, c) = (self.even[i - ARM], self.even[i], self.even[i + ARM]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let (cross, dot) = (u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]);
        cross.atan2(dot).abs().to_degrees()
    }

    fn corner_at(&self, i: usize) -> f64 {
        let turn = self.turn(i);
        if turn < 40.0 {
            return 0.0;
        }
        // Only the sharpest place of a bend. Of equal ones the first.
        let sharper = |k: usize| {
            let t = self.turn(k);
            t > turn || t == turn && k < i
        };
        if (i.saturating_sub(ARM)..=i + ARM).any(sharper) {
            return 0.0;
        }
        let sides = self.straight(i, -1).min(self.straight(i, 1)) as f64;
        // Turning back, as at the top of an l.
        let back = ramp(turn, [100.0, 125.0]);
        back.max(ramp(sides, STRAIGHT) * ramp(turn, [40.0, 60.0]))
    }

    /// For how many steps the line is straight from here on.
    fn straight(&self, i: usize, side: isize) -> usize {
        let at = |k: usize| {
            let j = i.checked_add_signed(side * k as isize)?;
            self.even.get(j).copied()
        };
        let from = self.even[i];
        let most = STRAIGHT[1] as usize;
        (ARM..=most)
            .take_while(|&k| {
                let Some(to) = at(k) else { return false };
                let d = [to[0] - from[0], to[1] - from[1]];
                let length = d[0].hypot(d[1]).max(1e-9);
                (1..k).filter_map(at).all(|p| {
                    let off = d[0] * (p[1] - from[1]) - d[1] * (p[0] - from[0]);
                    off.abs() / length < 0.8 + 0.04 * length
                })
            })
            .last()
            .unwrap_or(0)
    }
}

/// Lag, jitter and cost of each filter on recordings.
pub fn table(traces: &[(String, Trace)]) {
    println!("trace,filter,points,lag_p50_px,lag_p95_px,jitter_px,cpu_us_per_point");
    for (name, trace) in traces {
        let strokes = strokes(trace);
        for filter in Filter::ALL {
            let (mut lag, mut bend, mut count) = (Vec::new(), 0.0, 0usize);
            for s in &strokes {
                let out = run(filter, s);
                lag.extend((out.iter().zip(s)).map(|(o, (_, p))| (o[0] - p[0]).hypot(o[1] - p[1])));
                for w in out.windows(3) {
                    let d = [0, 1].map(|i| w[0][i] - 2.0 * w[1][i] + w[2][i]);
                    bend += d[0] * d[0] + d[1] * d[1];
                    count += 1;
                }
            }
            lag.sort_by(f64::total_cmp);
            let at = |q: f64| lag[(q * (lag.len() - 1) as f64) as usize];
            const TIMES: usize = 200;
            let start = Instant::now();
            for _ in 0..TIMES {
                for s in &strokes {
                    std::hint::black_box(run(filter, std::hint::black_box(s)));
                }
            }
            let cpu = start.elapsed().as_secs_f64() * 1e6 / (TIMES * lag.len()) as f64;
            println!(
                "{name},{},{},{:.2},{:.2},{:.3},{cpu:.4}",
                filter.name(),
                lag.len(),
                at(0.5),
                at(0.95),
                (bend / count.max(1) as f64).sqrt(),
            );
        }
    }
}

fn run(filter: Filter, s: &[(f64, P)]) -> Vec<P> {
    let mut f = Smoother::new(filter, s[0].0, s[0].1);
    s.iter().map(|&(t, p)| f.push(t, p)).collect()
}

/// Time and place of the points drawn with the button down.
fn strokes(trace: &Trace) -> Vec<Vec<(f64, P)>> {
    let mut all: Vec<Vec<(f64, P)>> = Vec::new();
    let (mut down, mut at) = (false, [0.0; 2]);
    for &(t, e) in &trace.0 {
        match e {
            Input::Move(p) => {
                at = p;
                if down && let Some(s) = all.last_mut() {
                    // A repeated position is no new point for the brush either.
                    if s.last().is_none_or(|l| l.1 != p) {
                        s.push((t.as_secs_f64(), p));
                    }
                }
            }
            Input::Primary(true) => {
                down = true;
                all.push(vec![(t.as_secs_f64(), at)]);
            }
            Input::Primary(false) => down = false,
            _ => {}
        }
    }
    all.retain(|s| s.len() > 1);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A movement at constant speed, 1 px per ms, a point every 8 ms.
    fn steady(filter: Filter) -> f64 {
        let line: Vec<_> = (0..200)
            .map(|i| (f64::from(i) * 0.008, [f64::from(i) * 8.0, 0.0]))
            .collect();
        line.last().unwrap().1[0] - run(filter, &line).last().unwrap()[0]
    }

    #[test]
    fn lag_at_constant_speed() {
        assert_eq!(steady(Filter::None), 0.0);
        // Half the window, 15 ms.
        assert!((steady(Filter::Window) - 15.0).abs() < 1e-6);
        let e = steady(Filter::Exponential);
        assert!((10.0..16.0).contains(&e), "{e}");
        let o = steady(Filter::OneEuro);
        assert!(o > 1.0 && o < 40.0, "{o}");
    }

    #[test]
    fn all_reach_a_pointer_that_rests() {
        for filter in Filter::ALL {
            let mut f = Smoother::new(filter, 0.0, [0.0; 2]);
            f.push(0.01, [100.0, 50.0]);
            let mut p = [0.0; 2];
            for i in 0..600 {
                p = f.push(0.02 + f64::from(i) * 0.008, [100.0, 50.0]);
            }
            assert!(
                (p[0] - 100.0).abs() < 0.1 && (p[1] - 50.0).abs() < 0.1,
                "{filter:?} {p:?}"
            );
        }
    }

    #[test]
    fn filters_reduce_jitter() {
        let shaky: Vec<_> = (0..200)
            .map(|i| (f64::from(i) * 0.008, [f64::from(i), f64::from(i % 2) * 2.0]))
            .collect();
        let jitter = |f| {
            let o = run(f, &shaky);
            o.windows(3)
                .map(|w| (w[0][1] - 2.0 * w[1][1] + w[2][1]).powi(2))
                .sum::<f64>()
        };
        for f in [Filter::Window, Filter::Exponential, Filter::OneEuro] {
            assert!(jitter(f) < jitter(Filter::None) / 4.0, "{f:?}");
        }
    }

    /// Draws through `points` with an event every `step`, and checks that nothing changes which
    /// `push` calls settled.
    fn line(points: &[P], step: f64, shake: f64) -> Vec<P> {
        let mut l = Line::new(points[0], 7.0);
        let mut n = 0;
        for w in points.windows(2) {
            let parts = (gap(w[0], w[1]) / step).ceil();
            for k in 1..=parts as usize {
                n += 1;
                let off = if n % 2 == 0 { shake } else { -shake };
                let p = mix(w[0], w[1], k as f64 / parts);
                let before = l.out.clone();
                let same = l.push([p[0] + off, p[1] + off]);
                assert_eq!(before[..same], l.out[..same]);
                assert_eq!(l.out.last(), Some(&[p[0] + off, p[1] + off]));
            }
        }
        l.out
    }

    fn nearest(l: &[P], p: P) -> f64 {
        l.iter().map(|&q| gap(p, q)).fold(f64::MAX, f64::min)
    }

    fn circle(radius: f64) -> Vec<P> {
        (0..=90)
            .map(|i| f64::from(i) * std::f64::consts::TAU / 90.0)
            .map(|a| [radius * a.cos(), radius * a.sin()])
            .collect()
    }

    #[test]
    fn a_line_keeps_corners_and_tips() {
        let square = [
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 80.0],
            [0.0, 80.0],
            [0.0, 0.0],
        ];
        // A curve through points far apart is a little rounder at a corner.
        for (step, off) in [(1.0, 1.6), (5.0, 1.6), (30.0, 2.5)] {
            let l = line(&square, step, 0.0);
            for c in square {
                assert!(nearest(&l, c) < off, "{step} {c:?} {}", nearest(&l, c));
            }
        }
        let tip = line(&[[0.0, 50.0], [8.0, 0.0], [16.0, 50.0]], 2.0, 0.0);
        assert!(nearest(&tip, [8.0, 0.0]) < 2.0);
    }

    /// The small square that a trackpad makes of a slow o.
    #[test]
    fn a_line_makes_small_squares_round() {
        let o = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [0.0, 20.0],
            [0.0, 0.0],
        ];
        let l = line(&o, 1.0, 0.0);
        assert!(nearest(&l, [20.0, 20.0]) > 2.0);
    }

    #[test]
    fn a_line_does_not_tremble_and_keeps_its_size() {
        let bend = |l: &[P]| {
            let d = |w: &[P]| [0, 1].map(|i| w[0][i] - 2.0 * w[1][i] + w[2][i]);
            l.windows(3)
                .map(d)
                .map(|d| d[0].hypot(d[1]))
                .fold(0.0, f64::max)
        };
        let l = line(&[[0.0, 0.0], [200.0, 0.0]], 1.0, 0.5);
        // The ends stay as they were drawn.
        assert!(
            bend(&l[5..l.len() - 5]) < 0.1,
            "{}",
            bend(&l[5..l.len() - 5])
        );
        for p in line(&circle(40.0), 2.0, 0.0) {
            assert!((p[0].hypot(p[1]) - 40.0).abs() < 0.8);
        }
    }

    #[test]
    fn a_line_survives_everything() {
        let mut l = Line::new([0.0; 2], 2.0);
        l.push([0.0; 2]);
        l.push([0.1, 0.0]);
        assert_eq!(l.out, [[0.0; 2], [0.1, 0.0]]);
        // Zoomed far out while drawing.
        l.push([1e9, -1e9]);
        l.push([1e9, -1e9]);
        l.push([0.0; 2]);
        assert!(l.out.len() < 2000);
        assert!(l.out.iter().flatten().all(|v| v.is_finite()));
    }
}
