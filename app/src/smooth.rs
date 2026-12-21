//! Filters against a shaky hand. All of them work on px, with the time of each point.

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
}

impl Filter {
    pub const ALL: [Self; 4] = [Self::None, Self::Window, Self::Exponential, Self::OneEuro];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Window => "window",
            Self::Exponential => "exponential",
            Self::OneEuro => "one-euro",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == s)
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
            Filter::None => p,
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
}
