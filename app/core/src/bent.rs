//! Texts that are bent: where each place of a plain text goes. Letters are strokes, so they follow and stay sharp.
//!
//! Everything here is in heights of the letters, with y down and the first line of the text on 0.

use crate::font::Line;
use bench_core::{Form, Spiral};
use std::f64::consts::TAU;

type P = [f64; 2];

/// Above the line that the first row stands on, and below the last one.
pub const TOP: f64 = 0.86;
pub const LOW: f64 = 0.3;
/// No letter of a spiral is smaller than the first one divided by e to this, which is about 2^95.
const SMALLEST: f64 = 66.0;
/// A block has at least this size.
const LEAST: f64 = 0.4;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P, t: f64) -> P {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// The box of a plain text of this size: left, top, right, bottom.
pub fn around(size: P) -> [f64; 4] {
    [0.0, -TOP, size[0].max(LEAST), size[1] + LOW]
}

/// A block that does not bend anything.
pub fn plain(size: P) -> [P; 12] {
    let [x0, y0, x1, y1] = around(size);
    let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    straight(c)
}

/// With straight edges between these corners.
pub fn straight(c: [P; 4]) -> [P; 12] {
    std::array::from_fn(|i| {
        let (a, b) = (c[i / 3], c[(i / 3 + 1) % 4]);
        add(a, sub(b, a), (i % 3) as f64 / 3.0)
    })
}

/// Ready to ask where things go.
pub enum Bent {
    /// The edges, and the box that is put into them.
    Block([P; 12], [f64; 4]),
    /// Points along the line, and how long it is up to there.
    Line(Vec<(P, f64)>),
    Spiral(Turning),
}

pub struct Turning {
    radius: f64,
    angle: f64,
    /// How much it turns for each letter height, and how fast the letters shrink with that.
    turn: f64,
    less: f64,
    /// Where a text begins that is read from right to left: its first letter is the largest one as well.
    from: Option<f64>,
    /// How much of the first turn the text goes around, for the dot at the end of that.
    part: f64,
}

/// The turns do not lie on each other.
const APART: f64 = 1.25;

impl Turning {
    /// `end`: how long the text is. A very long one shrinks more slowly, or its last letters would be smaller than any
    /// number, and then it is farther from the middle, so that its turns do not lie on each other.
    pub fn new(s: &Spiral, end: f64, back: bool) -> Self {
        let (mut radius, mut shrink) = (f64::from(s.radius), f64::from(s.shrink));
        radius = radius.max(2.0);
        shrink = shrink.clamp(0.05, 0.98).min(1.0 - APART / radius);
        for _ in 0..40 {
            let turns = end / (TAU * radius);
            let most = (-SMALLEST / turns.max(1e-9)).exp();
            if shrink >= most {
                break;
            }
            shrink = most.min(0.995);
            radius = radius.max(1.45 / (1.0 - shrink));
        }
        let less = shrink.ln() / TAU;
        let way = if s.left { -1.0 } else { 1.0 };
        let turn = way / (radius * less.hypot(1.0));
        Self {
            from: back.then_some(end),
            radius,
            angle: s.angle.into(),
            turn,
            less,
            part: (end * turn.abs() / TAU).clamp(0.15, 1.0),
        }
    }

    /// How large a letter is there. As a power of e, because it becomes smaller than numbers can be.
    pub fn size(&self, x: f64) -> f64 {
        let x = self.along(x);
        self.less * (x * self.turn).abs() * x.signum()
    }

    /// How far a place is from where the text begins.
    fn along(&self, x: f64) -> f64 {
        self.from.map_or(x, |end| end - x)
    }

    /// The first letter, and the one a turn later or the last one, as seen from the middle.
    pub fn knobs(&self) -> [P; 2] {
        [0.0, self.part * self.round()].map(|x| self.at([self.along(x), 0.0]))
    }

    /// Where something is as seen from the middle, for letters that are as large as the first one.
    pub fn from_middle(&self, [x, y]: P) -> P {
        // Read from right to left, it also goes around to the other side.
        let way = if self.from.is_some() { -1.0 } else { 1.0 };
        let (sin, cos) = (self.angle + way * self.along(x) * self.turn).sin_cos();
        // Their feet point to the middle.
        let r = self.radius - y;
        [cos * r, sin * r]
    }

    fn at(&self, p: P) -> P {
        self.from_middle(p).map(|v| v * self.size(p[0]).exp())
    }

    /// How much farther along the text it is after one turn.
    pub fn round(&self) -> f64 {
        TAU / self.turn.abs()
    }

    fn back(&self, p: P) -> P {
        let r = len(p).max(1e-300);
        let way = if self.from.is_some() { -1.0 } else { 1.0 };
        let first = way * (p[1].atan2(p[0]) - self.angle) / self.turn;
        let round = self.round();
        // The turn whose letters are nearest to there.
        let near = ((r / self.radius).ln() / self.less / self.turn.abs() - first) / round;
        let on = |k: f64| {
            // `along` is its own way back.
            let x = self.along(first + k * round);
            [x, self.radius - r / self.size(x).exp()]
        };
        let all = [near.floor() - 1.0, near.floor(), near.floor() + 1.0].map(on);
        let best = all
            .into_iter()
            .filter(|p| self.along(p[0]) > -round)
            .min_by(|a, b| (a[1] + 0.3).abs().total_cmp(&(b[1] + 0.3).abs()));
        best.unwrap_or([0.0; 2])
    }
}

impl Bent {
    /// `size`: of the plain text. `back`: it is read from right to left.
    pub fn new(form: &Form, size: P, back: bool) -> Self {
        match form {
            Form::Block(c) => Self::Block(c.map(|p| p.map(f64::from)), around(size)),
            Form::Line(points) => {
                let p: Vec<P> = points.iter().map(|p| p.map(f64::from)).collect();
                Self::Line(walk(&p))
            }
            Form::Spiral(s) => Self::Spiral(Turning::new(s, size[0], back)),
        }
    }

    /// Where a place of the plain text is now.
    pub fn at(&self, p: P) -> P {
        match self {
            Self::Block(c, [x0, y0, x1, y1]) => {
                let (u, v) = ((p[0] - x0) / (x1 - x0), (p[1] - y0) / (y1 - y0));
                block(c, u, v)
            }
            Self::Line(way) => {
                let (at, along) = on_line(way, p[0]);
                [at[0] - along[1] * p[1], at[1] + along[0] * p[1]]
            }
            Self::Spiral(s) => s.at(p),
        }
    }

    /// The place of the plain text that is here now.
    pub fn back(&self, p: P) -> P {
        match self {
            Self::Block(_, [x0, y0, x1, y1]) => {
                let at = |i: i32, n: i32, a: f64, b: f64| a + (b - a) * f64::from(i) / f64::from(n);
                let all = (0..=16).flat_map(|i| (0..=6).map(move |k| (i, k)));
                let all = all.map(|(i, k)| [at(i, 16, *x0, *x1), at(k, 6, *y0, *y1)]);
                let far = |q: &P| len(sub(self.at(*q), p));
                let first = all.min_by(|a, b| far(a).total_cmp(&far(b)));
                let mut q = first.unwrap_or([0.0; 2]);
                for _ in 0..12 {
                    let d = sub(p, self.at(q));
                    let [a, b] = self.ways(q);
                    let det = a[0] * b[1] - a[1] * b[0];
                    if det.abs() < 1e-9 {
                        break;
                    }
                    let step = [
                        (d[0] * b[1] - d[1] * b[0]) / det,
                        (a[0] * d[1] - a[1] * d[0]) / det,
                    ];
                    let most = (x1 - x0).max(y1 - y0) * 0.2;
                    q = add(q, step, (most / len(step).max(1e-12)).min(1.0));
                }
                q
            }
            Self::Line(way) => {
                let near = way.windows(2).map(|w| {
                    let d = sub(w[1].0, w[0].0);
                    let t = (dot(sub(p, w[0].0), d) / dot(d, d).max(1e-18)).clamp(0.0, 1.0);
                    let away = len(sub(p, add(w[0].0, d, t)));
                    (away, w[0].1 + (w[1].1 - w[0].1) * t)
                });
                let best = near.min_by(|a, b| a.0.total_cmp(&b.0));
                let mut x = best.map_or(0.0, |b| b.1);
                let (at, along) = on_line(way, x);
                let d = sub(p, at);
                let end = way.last().map_or(0.0, |w| w.1);
                // It goes on straight beyond its ends.
                if x <= 0.0 || x >= end {
                    x += dot(d, along);
                }
                [x, along[0] * d[1] - along[1] * d[0]]
            }
            Self::Spiral(s) => s.back(p),
        }
    }

    /// What becomes of a step to the right and of one down, at a place of the plain text.
    fn ways(&self, p: P) -> [P; 2] {
        const H: f64 = 1e-4;
        [[H, 0.0], [0.0, H]].map(|h| {
            let d = sub(self.at(add(p, h, 1.0)), self.at(add(p, h, -1.0)));
            d.map(|v| v / (2.0 * H))
        })
    }

    /// The edge of a plain text of this size, as it is now.
    pub fn edge(&self, size: P) -> Vec<P> {
        let [x0, y0, x1, y1] = around(size);
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        let parts = corners.windows(2).flat_map(|w| {
            let n = (len(sub(w[1], w[0])) * 2.0).clamp(8.0, 200.0) as u32;
            (0..n).map(move |i| add(w[0], sub(w[1], w[0]), f64::from(i) / f64::from(n)))
        });
        parts.map(|p| self.at(p)).collect()
    }
}

/// Where a form can be held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knob {
    Corner(usize),
    /// The middle of an edge, which bends it.
    Side(usize),
    /// All of an edge.
    Edge(usize),
    /// So far along the text that follows a line, and how far the next one is from there.
    On(f64, f64),
    /// The first letter of a spiral, and the one after a turn.
    Start,
    Turn,
}

/// So near to each other dots on a line may be, in heights of the letters.
const NEXT: f64 = 3.0;

/// All that are shown as dots, and where they are. `apart`: dots on a line are not nearer to each other than that.
pub fn knobs(form: &Form, size: P, back: bool, apart: f64) -> Vec<(Knob, P)> {
    match form {
        Form::Block(c) => {
            let c = c.map(|p| p.map(f64::from));
            let corner = |i: usize| (Knob::Corner(i), c[3 * i]);
            let side = |i: usize| (Knob::Side(i), edge_at(&c, i, 0.5));
            (0..4).map(corner).chain((0..4).map(side)).collect()
        }
        Form::Line(_) => {
            // On the text, wherever the points of the line are: that can be longer than the text.
            let by = Bent::new(form, size, back);
            let long = size[0].max(LEAST);
            let n = (long / apart.max(NEXT)).round().clamp(1.0, 200.0);
            let on = |i: u32| {
                let x = long * f64::from(i) / n;
                (Knob::On(x, long / n), by.at([x, 0.0]))
            };
            let mut all: Vec<_> = (0..=n as u32).map(on).collect();
            // In a circle the last letter is beside the first one, and so would be their dots.
            let ends = len(sub(all[all.len() - 1].1, all[0].1));
            if all.len() > 3 && ends < 0.5 * long / n {
                all.pop();
            }
            all
        }
        Form::Spiral(s) => {
            let [a, b] = Turning::new(s, size[0], back).knobs();
            vec![(Knob::Start, a), (Knob::Turn, b)]
        }
    }
}

fn edge_at(c: &[P; 12], i: usize, t: f64) -> P {
    let z = [c[3 * i], c[3 * i + 1], c[3 * i + 2], c[(3 * i + 3) % 12]];
    crate::middle::on(&z, t)
}

/// Which edge of a block is there, and how far away it is.
pub fn near_edge(form: &Form, p: P) -> Option<(usize, f64)> {
    let Form::Block(c) = form else { return None };
    let c = c.map(|p| p.map(f64::from));
    let away = |i: usize| {
        let on: Vec<P> = (0..=24)
            .map(|k| edge_at(&c, i, f64::from(k) / 24.0))
            .collect();
        let all = on.windows(2).map(|w| {
            let d = sub(w[1], w[0]);
            let t = (dot(sub(p, w[0]), d) / dot(d, d).max(1e-18)).clamp(0.0, 1.0);
            len(sub(p, add(w[0], d, t)))
        });
        (i, all.fold(f64::MAX, f64::min))
    };
    (0..4).map(away).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The form after one of its knobs was pulled from `from` to `to`, and that knob as it is now: on a line, other letters can be there.
pub fn pulled(form: &Form, knob: Knob, from: P, to: P, size: P, back: bool) -> (Form, Knob) {
    let d = sub(to, from);
    let mut now = knob;
    let form = match (form, knob) {
        (Form::Block(c), _) => {
            let mut c = c.map(|p| p.map(f64::from));
            // A straight edge stays straight if one of its ends goes.
            let mut go = |i: usize, by: f64| c[i % 12] = add(c[i % 12], d, by);
            let (before, after) = (
                [(11, 2.0 / 3.0), (10, 1.0 / 3.0)],
                [(1, 2.0 / 3.0), (2, 1.0 / 3.0)],
            );
            match knob {
                Knob::Corner(i) => {
                    go(3 * i, 1.0);
                    before
                        .iter()
                        .chain(&after)
                        .for_each(|(k, by)| go(3 * i + k, *by));
                }
                // The middle is where the pointer is.
                Knob::Side(i) => [1, 2].iter().for_each(|k| go(3 * i + k, 4.0 / 3.0)),
                Knob::Edge(i) => {
                    (0..4).for_each(|k| go(3 * i + k, 1.0));
                    before.iter().for_each(|(k, by)| go(3 * i + k, *by));
                    after.iter().for_each(|(k, by)| go(3 * i + 3 + k, *by));
                }
                _ => {}
            }
            Form::Block(c.map(|p| p.map(|v| v as f32)))
        }
        (Form::Line(points), Knob::On(x, apart)) => {
            let p: Vec<P> = points.iter().map(|p| p.map(f64::from)).collect();
            let (line, x) = dragged(&p, size[0].max(LEAST), x, apart, d, back);
            now = Knob::On(x, apart);
            Form::Line(line)
        }
        (Form::Spiral(s), Knob::Start | Knob::Turn) => {
            let [a, b] = Turning::new(s, size[0], back).knobs();
            let mut s = *s;
            if knob == Knob::Start {
                let now = add(a, d, 1.0);
                (s.radius, s.angle) = (len(now) as f32, now[1].atan2(now[0]) as f32);
            } else {
                // Only how far it is from the middle counts.
                let part = Turning::new(&s, size[0], back).part;
                let on = dot(add(b, d, 1.0), b) / len(b) / len(a);
                s.shrink = on.max(1e-3).powf(1.0 / part).clamp(0.2, 0.98) as f32;
            }
            Form::Spiral(s)
        }
        _ => form.clone(),
    };
    (form, now)
}

/// A line after the place `x` of its text, which is `long`, was pulled by `d`. What is near there follows, and the rest of
/// the line stays as somebody has bent it. So does the beginning of the text, and its end comes along the line, as far as it
/// takes. Only if the text would no longer get to the pointer, all of it comes along. Also says how far along the text the
/// pointer is then. `back`: it begins at the other end.
fn dragged(points: &[P], long: f64, x: f64, apart: f64, d: P, back: bool) -> (Vec<[f32; 2]>, f64) {
    let closed = points.len() > 3 && len(sub(points[0], points[points.len() - 1])) < 1e-3;
    let mut way = walk(points);
    let end = way[way.len() - 1].1;
    if end < long {
        let n = ((long - end) / STEP).ceil();
        let on = |i: u32| {
            let x = end + (long - end) * f64::from(i) / n;
            (on_line(&way, x).0, x)
        };
        let more: Vec<_> = (1..=n as u32).map(on).collect();
        way.extend(more);
    }
    // Pulled far, more of it comes along. Otherwise it would go there and back in a sharp bend, above all if it is pulled along
    // itself.
    let along = dot(d, on_line(&way, x).1).abs();
    let reach = apart.max(0.75 * len(d)).max(1.7 * along).max(1.3 * NEXT);
    let by = |at: f64| {
        let mut far = (at - x).abs();
        if closed {
            far = far.min(end - far).max(0.0);
        }
        let t = (far / reach).min(1.0);
        (1.0 - t * t).powi(2)
    };
    let mut new: Vec<(P, f64)> = Vec::with_capacity(way.len());
    // How far along the new line the place in the hand is, and the end of the text.
    let (mut held, mut last_letter) = (0.0, 0.0);
    let mut last: Option<(f64, f64)> = None;
    for (p, at) in way {
        let q = add(p, d, by(at));
        let gone = new.last().map_or(0.0, |n| n.1 + len(sub(q, n.0)));
        if let Some((a, g)) = last {
            for (x, there) in [(x, &mut held), (long, &mut last_letter)] {
                if a < x && at >= x {
                    *there = g + (gone - g) * (x - a) / (at - a);
                }
            }
        }
        last = Some((at, gone));
        if new.last().is_none_or(|n| gone - n.1 > 1e-9) {
            new.push((q, gone));
        }
    }
    // Wider bends are shorter, so it only counts afterwards how far along that is.
    let all = new[new.len() - 1].1;
    let n = (all / STEP).ceil().max(2.0);
    let mut even = eased(evenly(&new, 0.0, all, n as u32));
    let nth = (held / all.max(1e-9) * n).clamp(0.0, n);
    let nth_of = |nth: f64| {
        let k = (nth as usize).min(even.len() - 2);
        (k, nth - k as f64)
    };
    let (k, part) = nth_of(nth);
    let end = nth_of((last_letter / all.max(1e-9) * n).clamp(0.0, n));
    // The bend in the hand became wider, too, and comes back to the pointer.
    let home = sub(
        on_line(&new, held).0,
        add(even[k], sub(even[k + 1], even[k]), part),
    );
    for (i, p) in even.iter_mut().enumerate() {
        let t = ((i as f64 - nth).abs() * all / n / reach).min(1.0);
        *p = add(*p, home, (1.0 - t * t).powi(2));
    }
    let upto = |(k, part): (usize, f64)| {
        let last = measured(&even[..=k]).last().map_or(0.0, |l| l.1);
        last + len(sub(even[k + 1], even[k])) * part
    };
    let (held, end) = (upto((k, part)), upto(end));
    let new = measured(&even);
    let all = new[new.len() - 1].1;
    let from = if back {
        (end - long).min(held)
    } else {
        (held - long).max(0.0)
    };
    // What is left of a drawn line stays there, for what is still written.
    let to = (from + long).max(all);
    let n = ((to - from) / STEP).ceil().max(2.0);
    (thinned(&evenly(&new, from, to, n as u32)), held - from)
}

/// Places along a line that are as far from each other, in so many steps. It goes on straight beyond its ends.
fn evenly(way: &[(P, f64)], from: f64, to: f64, n: u32) -> Vec<P> {
    let mut k = 1;
    let on = |i: u32| {
        let x = from + (to - from) * f64::from(i) / f64::from(n);
        while k + 1 < way.len() && way[k].1 < x {
            k += 1;
        }
        let (a, b) = (way[k - 1], way[k]);
        add(a.0, sub(b.0, a.0), (x - a.1) / (b.1 - a.1).max(1e-12))
    };
    (0..=n).map(on).collect()
}

/// How long it is up to each of these points.
fn measured(p: &[P]) -> Vec<(P, f64)> {
    let mut out: Vec<(P, f64)> = Vec::with_capacity(p.len());
    for q in p {
        let gone = out.last().map_or(0.0, |o| o.1 + len(sub(*q, o.0)));
        if out.last().is_none_or(|o| gone - o.1 > 1e-9) {
            out.push((*q, gone));
        }
    }
    out
}

/// So long are the parts of a line while it is changed.
const STEP: f64 = 0.5;
/// In a narrower bend than that, letters would lie on each other.
const NARROW: f64 = 1.5;

/// Makes bends wider that are too narrow for letters, and leaves the rest as it is. The points are `STEP` apart.
fn eased(mut p: Vec<P>) -> Vec<P> {
    let sharp = |a: P, b: P, c: P| {
        let (d, e) = (sub(b, a), sub(c, b));
        // The angles are small, or it is too sharp anyway.
        let (along, turned) = (dot(d, e), d[0] * e[1] - d[1] * e[0]);
        along <= 0.0 || turned.abs() > along * along.sqrt() / NARROW
    };
    for _ in 0..200 {
        let bad = |i: &usize| sharp(p[i - 1], p[*i], p[i + 1]);
        let bad: Vec<usize> = (1..p.len().saturating_sub(1)).filter(bad).collect();
        if bad.is_empty() {
            break;
        }
        // Those beside it give way, too.
        let mut all: Vec<usize> = bad
            .iter()
            .flat_map(|&i| i.saturating_sub(2).max(1)..(i + 3).min(p.len() - 1))
            .collect();
        all.dedup();
        all.sort_unstable();
        all.dedup();
        let new: Vec<P> = all
            .iter()
            .map(|&i| {
                let mid = add(p[i - 1], sub(p[i + 1], p[i - 1]), 0.5);
                add(p[i], sub(mid, p[i]), 0.6)
            })
            .collect();
        for (i, q) in all.into_iter().zip(new) {
            p[i] = q;
        }
    }
    p
}

/// So many of them that a smooth line through them looks the same.
fn thinned(p: &[P]) -> Vec<[f32; 2]> {
    let n = p.len() - 1;
    let every = (n as f64 / 1200.0).ceil().max(2.0) as usize;
    let mut all: Vec<P> = p.iter().step_by(every).copied().collect();
    if n % every != 0 {
        all.push(p[n]);
    }
    all.into_iter().map(|p| p.map(|v| v as f32)).collect()
}

/// What makes a block of another size look the same, if it is only stretched or askew: then letters keep their size, and it
/// grows with them. None: its edges are curves, so the text fills what is there.
pub fn grown(c: &[[f32; 2]; 12], before: P, now: P) -> Option<[[f32; 2]; 12]> {
    let c = c.map(|p| p.map(f64::from));
    let even = straight([c[0], c[3], c[6], c[9]]);
    let size = len(sub(c[6], c[0])).max(len(sub(c[9], c[3])));
    let flat = c
        .iter()
        .zip(&even)
        .all(|(a, b)| len(sub(*a, *b)) < 0.002 * size);
    let skew = sub(add(c[0], c[6], 1.0), add(c[3], c[9], 1.0));
    if !flat || len(skew) > 0.004 * size {
        return None;
    }
    let ([x0, y0, x1, y1], [a0, b0, a1, b1]) = (around(before), around(now));
    let right = sub(c[3], c[0]).map(|v| v / (x1 - x0));
    let down = sub(c[9], c[0]).map(|v| v / (y1 - y0));
    let at = |x: f64, y: f64| add(add(c[0], right, x - x0), down, y - y0);
    let new = straight([at(a0, b0), at(a1, b0), at(a1, b1), at(a0, b1)]);
    Some(new.map(|p| p.map(|v| v as f32)))
}

/// A place in a block whose edges are curves. After Coons.
fn block(c: &[P; 12], u: f64, v: f64) -> P {
    let curve = |i: usize, t: f64| {
        let z = [c[i], c[i + 1], c[i + 2], c[(i + 3) % 12]];
        crate::middle::on(&z, t)
    };
    let (top, right) = (curve(0, u), curve(3, v));
    let (low, left) = (curve(6, 1.0 - u), curve(9, 1.0 - v));
    [0, 1].map(|k| {
        let edges = top[k] * (1.0 - v) + low[k] * v + left[k] * (1.0 - u) + right[k] * u;
        let corners = (c[0][k] * (1.0 - u) + c[3][k] * u) * (1.0 - v)
            + (c[9][k] * (1.0 - u) + c[6][k] * u) * v;
        edges - corners
    })
}

/// A smooth line through some points, as short straight parts.
fn walk(p: &[P]) -> Vec<(P, f64)> {
    let Some(first) = p.first() else {
        return vec![([0.0; 2], 0.0), ([1.0, 0.0], 1.0)];
    };
    let mut out = vec![(*first, 0.0)];
    let closed = p.len() > 3 && len(sub(p[0], p[p.len() - 1])) < 1e-3;
    let n = p.len();
    for i in 1..n {
        let (a, b) = (p[i - 1], p[i]);
        let before = match i {
            1 if closed => p[n - 2],
            1 => add(a, sub(b, a), -1.0),
            _ => p[i - 2],
        };
        let after = match i {
            i if i + 1 < n => p[i + 1],
            _ if closed => p[1],
            _ => add(b, sub(b, a), 1.0),
        };
        // How far the line is led depends on how far the points are from each other, so that it makes no loops.
        let l = len(sub(b, a));
        let way = |from: P, to: P| {
            let d = sub(to, from);
            d.map(|v| v / len(d).max(1e-12) * l / 3.0)
        };
        let z = [
            a,
            add(a, way(before, b), 1.0),
            add(b, way(a, after), -1.0),
            b,
        ];
        // Points that are far from each other are those of a long line, of which not much is seen at once.
        let parts = (l * 4.0).clamp(4.0, if n > 400 { 12.0 } else { 64.0 }) as u32;
        for k in 1..=parts {
            let q = crate::middle::on(&z, f64::from(k) / f64::from(parts));
            let (last, gone) = out[out.len() - 1];
            let step = len(sub(q, last));
            if step > 1e-9 {
                out.push((q, gone + step));
            }
        }
    }
    if out.len() < 2 {
        out.push((add(*first, [1.0, 0.0], 1.0), 1.0));
    }
    out
}

/// What one press makes of a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Plain,
    /// On a line whose dots are for the hand: the one that it has, or a straight one.
    Free,
    Arc,
    Wave,
    Circle,
    Spiral,
    /// Along the line that is chosen with it.
    Along,
}

/// A text of this size in one of these forms, with its middle at `middle`. A spiral has its middle where it begins, so it
/// needs none. None: it is plain.
pub fn shaped(shape: Shape, size: P, middle: P, back: bool) -> Option<Form> {
    let wide = size[0].max(1.0);
    // The lines below the first one are farther inside.
    let deep = size[1] + 1.2;
    let arc = |from: f64, by: f64, n: u32| -> Vec<P> {
        let at = |i: u32| (from + by * f64::from(i) / f64::from(n)).sin_cos();
        (0..=n).map(at).map(|(s, c)| [c, s]).collect()
    };
    let up = -TAU / 4.0;
    Some(match shape {
        Shape::Plain | Shape::Along => return None,
        Shape::Free => {
            // Where it is without a form, so that nothing moves yet.
            let [x0, y0, x1, y1] = around(size);
            let from = [middle[0] - (x0 + x1) / 2.0, middle[1] - (y0 + y1) / 2.0];
            let to = [from[0] + wide, from[1]];
            Form::Line([from, to].map(|p| p.map(|v| v as f32)).to_vec())
        }
        Shape::Arc => {
            let by = (wide / (deep + 1.0)).min(2.2);
            Form::Line(fitted(&arc(up - by / 2.0, by, 4), wide, middle))
        }
        Shape::Wave => {
            let waves = (wide / 12.0).round().clamp(1.0, 40.0);
            let n = (waves * 4.0) as u32;
            let at = |i: u32| {
                let x = f64::from(i) / 4.0;
                [x, -0.13 * (x * TAU).sin()]
            };
            let all: Vec<P> = (0..=n).map(at).collect();
            Form::Line(fitted(&all, wide, middle))
        }
        Shape::Circle => {
            // There is a gap between its end and its beginning.
            let long = (wide + 1.0).max(TAU * (deep + 0.6));
            // The middle of the text is at the top.
            let from = up - wide / long * TAU / 2.0;
            Form::Line(fitted(&arc(from, TAU, 8), long, middle))
        }
        Shape::Spiral => {
            let radius = (wide / (TAU * 2.5)).clamp(2.6, 5.2);
            Form::Spiral(Spiral {
                radius: radius as f32,
                angle: up as f32,
                shrink: (1.0 - 1.4 / radius) as f32,
                left: back,
            })
        }
    })
}

/// A line of a form that is so long as the text, through these points, with its middle at `middle`.
pub fn fitted(points: &[P], wide: f64, middle: P) -> Vec<[f32; 2]> {
    let by = wide / walk(points).last().map_or(1.0, |w| w.1).max(1e-9);
    let edge = |i: usize, f: fn(f64, f64) -> f64| points.iter().map(|p| p[i]).reduce(f);
    let mid = [0, 1].map(|i| {
        let (a, b) = (edge(i, f64::min), edge(i, f64::max));
        (a.unwrap_or(0.0) + b.unwrap_or(0.0)) / 2.0
    });
    let put = |p: &P| [0, 1].map(|i| ((p[i] - mid[i]) * by + middle[i]) as f32);
    points.iter().map(put).collect()
}

/// A drawn line as one for a text: so many points that it looks the same, and no more.
pub fn along(line: &[P]) -> Vec<[f32; 2]> {
    let mut way = vec![0.0];
    for w in line.windows(2) {
        way.push(way[way.len() - 1] + len(sub(w[1], w[0])));
    }
    let all = way[way.len() - 1];
    let even = |n: usize| -> Vec<P> {
        let at = |i: usize| {
            let x = all * i as f64 / n as f64;
            let k = way.partition_point(|w| *w < x).clamp(1, way.len() - 1);
            let t = (x - way[k - 1]) / (way[k] - way[k - 1]).max(1e-12);
            add(line[k - 1], sub(line[k], line[k - 1]), t)
        };
        (0..=n).map(at).collect()
    };
    // Smaller than a letter, it is only how somebody's hand has trembled.
    let rough = even((all / 2.0).ceil().clamp(2.0, 1200.0) as usize);
    let smooth = walk(&rough);
    let n = (smooth[smooth.len() - 1].1 / STEP)
        .ceil()
        .clamp(2.0, 20_000.0) as u32;
    let end = smooth[smooth.len() - 1].1;
    thinned(&eased(evenly(&smooth, 0.0, end, n)))
}

/// The place so far along a line, and the direction there. It goes on straight beyond its ends.
fn on_line(way: &[(P, f64)], x: f64) -> (P, P) {
    let i = way.partition_point(|w| w.1 < x).clamp(1, way.len() - 1);
    let (a, b) = (way[i - 1], way[i]);
    let d = sub(b.0, a.0);
    let along = d.map(|v| v / len(d).max(1e-12));
    // From the middle of one part to that of the next one, so that letters do not jump.
    let turned = |k: usize| {
        let d = sub(way[k].0, way[k - 1].0);
        d.map(|v| v / len(d).max(1e-12))
    };
    let t = ((x - a.1) / (b.1 - a.1).max(1e-12)).clamp(0.0, 1.0);
    let (other, part) = if t < 0.5 {
        (if i > 1 { turned(i - 1) } else { along }, 0.5 - t)
    } else {
        (
            if i + 1 < way.len() {
                turned(i + 1)
            } else {
                along
            },
            t - 0.5,
        )
    };
    let mixed = [0, 1].map(|k| along[k] * (1.0 - part) + other[k] * part);
    let mixed = mixed.map(|v| v / len(mixed).max(1e-12));
    (add(a.0, along, x - a.1), mixed)
}

/// The strokes of a text as straight parts, as it is before it is bent. While somebody bends it, only these points go
/// to their new places, which takes a fraction of the time that curves take.
pub struct Flat {
    strokes: Vec<(Vec<P>, f64)>,
}

impl Flat {
    /// `exact`: how long a part may be.
    pub fn new(lines: &[Line], exact: f64) -> Self {
        let one = |l: &Line| {
            let mut out: Vec<P> = l.points.first().copied().into_iter().collect();
            for i in 1..l.points.len() {
                let (a, b) = (l.points[i - 1], l.points[i]);
                let (h, k) = (l.handles[i - 1], l.handles[i]);
                let z = [a, add(a, [h[2], h[3]], 1.0), add(b, [k[0], k[1]], 1.0), b];
                let long: f64 = z.windows(2).map(|w| len(sub(w[1], w[0]))).sum();
                let n = (long / exact).ceil().clamp(1.0, 24.0) as u32;
                let part = |m: u32| crate::middle::on(&z, f64::from(m) / f64::from(n));
                out.extend((1..=n).map(part));
            }
            if let [p] = out[..] {
                out.push([p[0] + 1e-4, p[1]]);
            }
            (out, l.thick)
        };
        Self {
            strokes: backend_capsule::in_parallel(lines.iter().collect(), one),
        }
    }

    /// Which ones, where they are once it is bent, and how much thinner each one is. Without those that are smaller than `least`.
    pub fn bent(&self, by: &Bent, least: f64) -> Vec<(usize, Vec<P>, f64)> {
        let all: Vec<_> = self.strokes.iter().enumerate().collect();
        let made = backend_capsule::in_parallel(all, |(i, (points, thick))| {
            let first = points.first()?;
            if let Bent::Spiral(s) = by
                && s.size(first[0]).exp() < least
            {
                return None;
            }
            let thin = smaller(by.ways(points[points.len() / 2]));
            let points = points.iter().map(|p| by.at(*p)).collect();
            Some((i, points, thick * thin))
        });
        made.into_iter().flatten().collect()
    }
}

/// Lines do not become thicker in the direction in which a block is stretched.
fn smaller([a, b]: [P; 2]) -> f64 {
    let (sum, det) = (dot(a, a) + dot(b, b), a[0] * b[1] - a[1] * b[0]);
    let root = (sum * sum - 4.0 * det * det).max(0.0).sqrt();
    ((sum - root) / 2.0).max(0.0).sqrt()
}

/// A line of a letter in its new place. `at`: where places of the plain text go.
pub fn line(l: &Line, at: impl Fn(P) -> P) -> Line {
    const H: f64 = 1e-4;
    let ways = |p: P| {
        [[H, 0.0], [0.0, H]].map(|h| {
            let d = sub(at(add(p, h, 1.0)), at(add(p, h, -1.0)));
            d.map(|v| v / (2.0 * H))
        })
    };
    let Some(first) = l.points.first() else {
        return l.clone();
    };
    if l.emoji.is_some() {
        // A picture stays a square. It is turned and as large as there is room.
        let mid = add(*first, sub(l.points[2], *first), 0.5);
        let way = ways(mid);
        let (by, angle) = (smaller(way), way[0][1].atan2(way[0][0]));
        let (sin, cos) = angle.sin_cos();
        let there = at(mid);
        let put = |p: &P| {
            let [x, y] = sub(*p, mid).map(|v| v * by);
            [there[0] + x * cos - y * sin, there[1] + x * sin + y * cos]
        };
        return Line {
            points: l.points.iter().map(put).collect(),
            ..l.clone()
        };
    }
    let mut out = Line {
        points: vec![at(*first)],
        handles: vec![[0.0; 4]],
        emoji: None,
        thick: 0.0,
    };
    let mut thick = 0.0;
    let mut count = 0.0;
    // What becomes of steps where the line is, and how much thinner it is there. Each place is asked for only once.
    let mut way = ways(*first);
    let mut thin = smaller(way);
    for i in 1..l.points.len() {
        let (a, b) = (l.points[i - 1], l.points[i]);
        let (h, k) = (l.handles[i - 1], l.handles[i]);
        let straight = h[2] == 0.0 && h[3] == 0.0 && k[0] == 0.0 && k[1] == 0.0;
        let z = if straight {
            let d = sub(b, a);
            [a, add(a, d, 1.0 / 3.0), add(a, d, 2.0 / 3.0), b]
        } else {
            [a, add(a, [h[2], h[3]], 1.0), add(b, [k[0], k[1]], 1.0), b]
        };
        let long: f64 = z.windows(2).map(|w| len(sub(w[1], w[0]))).sum();
        let n = (long / 0.28).ceil().clamp(1.0, 12.0);
        let speed = |t: f64| {
            let u = 1.0 - t;
            [0, 1].map(|k| {
                let d = |i: usize| z[i + 1][k] - z[i][k];
                (u * u * d(0) + 2.0 * u * t * d(1) + t * t * d(2)) / n
            })
        };
        let led = |[x, y]: [P; 2], d: P| [x[0] * d[0] + y[0] * d[1], x[1] * d[0] + y[1] * d[1]];
        for m in 0..n as u32 {
            let (s, t) = (f64::from(m) / n, f64::from(m + 1) / n);
            let q = crate::middle::on(&z, t);
            let leaves = led(way, speed(s));
            way = ways(q);
            let comes = led(way, speed(t));
            let last = out.handles.len() - 1;
            (out.handles[last][2], out.handles[last][3]) = (leaves[0], leaves[1]);
            out.points.push(at(q));
            out.handles.push([-comes[0], -comes[1], 0.0, 0.0]);
            let before = std::mem::replace(&mut thin, smaller(way));
            thick += (before + thin) / 2.0;
            count += 1.0;
        }
    }
    out.thick = l.thick * if count > 0.0 { thick / count } else { thin };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: P, b: P, by: f64) -> bool {
        len(sub(a, b)) < by
    }

    #[test]
    fn a_plain_block_changes_nothing() {
        let size = [7.0, 2.8];
        let b = Bent::new(
            &Form::Block(plain(size).map(|p| p.map(|v| v as f32))),
            size,
            false,
        );
        for p in [[0.0, 0.0], [3.3, 1.0], [7.0, 3.1]] {
            assert!(near(b.at(p), p, 1e-5), "{:?}", b.at(p));
        }
    }

    #[test]
    fn every_place_is_found_again() {
        let size = [9.0, 1.4];
        let mut c = plain(size);
        (c[1][1], c[2][1]) = (-3.0, -3.0);
        c[6] = [11.0, 4.0];
        let circle: Vec<[f32; 2]> = (0..=12)
            .map(|i| (i as f32 / 12.0 * 5.0).sin_cos())
            .map(|(s, c)| [s * 4.0, -c * 4.0])
            .collect();
        let forms = [
            Form::Block(c.map(|p| p.map(|v| v as f32))),
            Form::Line(circle),
            Form::Spiral(Spiral {
                radius: 6.0,
                angle: -1.0,
                shrink: 0.8,
                left: false,
            }),
            Form::Spiral(Spiral {
                radius: 9.0,
                angle: 2.0,
                shrink: 0.7,
                left: true,
            }),
        ];
        for f in &forms {
            let b = Bent::new(f, size, false);
            for p in [[0.5, 0.0], [4.0, -0.5], [8.5, 0.1]] {
                let q = b.back(b.at(p));
                assert!(near(q, p, 0.03), "{f:?}: {p:?} {q:?}");
            }
        }
        // Far inside as well, and when it is read from the other side.
        let b = Bent::new(&forms[2], [2500.0, 0.0], false);
        for p in [[400.0, -0.4], [2000.0, 0.0]] {
            let q = b.back(b.at(p));
            assert!(near(q, p, 1e-6 * p[0] + 0.03), "{p:?} {q:?}");
        }
        let b = Bent::new(&forms[2], [2500.0, 0.0], true);
        for p in [[2490.0, 0.0], [500.0, -0.4]] {
            let q = b.back(b.at(p));
            assert!(near(q, p, 1e-6 * p[0] + 0.03), "{p:?} {q:?}");
        }
    }

    /// Whatever is pulled, and how far: every dot is on the text, the one in the hand is at the pointer, and the letters
    /// have room in every bend.
    #[test]
    fn dots_stay_on_the_text() {
        // Much longer than the text, with a corner.
        let drawn: Vec<P> = (0..=80)
            .map(|i| f64::from(i))
            .map(|i| {
                if i < 40.0 {
                    [i, i * 0.3]
                } else {
                    [40.0, 12.0 - (i - 40.0)]
                }
            })
            .collect();
        let all = [
            (along(&drawn), 33.0),
            (along(&drawn), 200.0),
            (
                fitted(&[[0.0, 0.0], [1.0, 0.4], [2.0, 0.0]], 20.0, [0.0; 2]),
                20.0,
            ),
            (vec![[0.0, 0.0], [30.0, 0.0]], 30.0),
        ];
        let both = all.iter().flat_map(|a| [(a, false), (a, true)]);
        for ((line, long), back) in both {
            let long = *long;
            let size = [long, 0.0];
            let mut form = Form::Line(line.clone());
            for round in 0..40 {
                let all = knobs(&form, size, back, 4.0);
                let (knob, from) = all[round * 7 % all.len()];
                let angle = round as f64 * 2.1;
                let far = [1.0, 6.0, 30.0][round % 3];
                let to = add(from, [angle.cos(), angle.sin()], far);
                let held;
                (form, held) = pulled(&form, knob, from, to, size, back);
                let by = Bent::new(&form, size, back);
                let now = knobs(&form, size, back, 4.0);
                let Knob::On(x, _) = held else { panic!() };
                assert!(x > -1e-9 && x < long + 1e-9, "{round}: no letter at {x}");
                let there = by.at([x, 0.0]);
                assert!(near(there, to, 0.6), "{round}: {there:?} is not at {to:?}");
                let Form::Line(points) = &form else { panic!() };
                let first = points[0].map(f64::from);
                assert!(near(now[0].1, first, 1e-3));
                // As far from each other as the letters between them are.
                let dense = (0..=400).map(|i| by.at([long * f64::from(i) / 400.0, 0.0]));
                let dense: Vec<P> = dense.collect();
                let real: f64 = dense.windows(2).map(|w| len(sub(w[1], w[0]))).sum();
                assert!(
                    (real - long).abs() < 0.02 * long,
                    "{round}: {real} and not {long}"
                );
            }
        }
    }

    #[test]
    fn letters_stand_on_their_line() {
        let b = Bent::new(
            &Form::Line(vec![[0.0, 0.0], [0.0, 10.0]]),
            [5.0, 0.0],
            false,
        );
        // Down the line, and their heads to its right.
        assert!(near(b.at([3.0, 0.0]), [0.0, 3.0], 1e-6));
        assert!(near(b.at([3.0, -0.7]), [0.7, 3.0], 1e-6));
        assert!(near(b.at([12.0, 0.0]), [0.0, 12.0], 1e-6));
    }
}
