//! Choosing strokes and moving, turning and scaling them.
//!
//! Drawing around strokes chooses them, and so does a tap on one. Everything here is in the units
//! of the canvas; `pt` is how long a point of the screen is in them.

use backend_capsule::{Motion, TileRenderer};
use bench_core::{
    Stroke,
    curve::{self, Tolerance},
    lasso::Lasso,
};

use std::collections::{HashMap, HashSet};

type P = [f64; 2];

pub const COLOR: [u8; 4] = [38, 118, 255, 255];
const LINE_PT: f64 = 1.5;
/// Between the strokes and their frame.
const MARGIN_PT: f64 = 8.0;
/// Half a corner's square, and the distance at which it can still be grabbed.
const HANDLE_PT: f64 = 4.0;
const GRAB_PT: f64 = 13.0;
/// How far the knob for turning is above the frame.
const KNOB_PT: f64 = 26.0;
/// Less than this is a tap.
const TAP_PT: f64 = 3.0;
/// How far next to a stroke a tap may be.
const NEAR_PT: f64 = 7.0;
const SCALES: [f64; 2] = [0.02, 50.0];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Move,
    /// The corner that stays where it is, and the way from it to the one that is held.
    Scale(P, P),
    Turn,
}

enum Drag {
    Lasso(Vec<P>),
    Grip { grip: Grip, from: P, to: P },
}

/// The box around the strokes.
#[derive(Clone, Copy)]
struct Frame {
    middle: P,
    half: P,
    angle: f64,
}

impl Frame {
    /// Before it was turned.
    fn upright(&self, margin: f64) -> [f64; 4] {
        let (m, h) = (self.middle, self.half.map(|v| v + margin));
        [m[0] - h[0], m[1] - h[1], m[0] + h[0], m[1] + h[1]]
    }

    /// Takes a point of the upright box to where it is.
    fn turned(&self) -> Motion {
        Motion {
            pivot: self.middle,
            rotation: self.angle,
            scale: 1.0,
            shift: [0.0; 2],
        }
    }

    fn grip(&self, at: P, pt: f64) -> Option<Grip> {
        let turned = self.turned();
        let back = Motion {
            rotation: -self.angle,
            ..turned
        };
        let grip = grip(self.upright(MARGIN_PT * pt), back.at(at), pt)?;
        Some(match grip {
            Grip::Scale(anchor, way) => Grip::Scale(turned.at(anchor), turned.turn(way)),
            other => other,
        })
    }
}

#[derive(Default)]
pub struct Select {
    pub keys: Vec<u64>,
    /// They are one group, and locked.
    pub grouped: bool,
    pub locked: bool,
    /// How far they have been turned since they were chosen, and their frame with them.
    pub angle: f64,
    frame: Option<Frame>,
    drag: Option<Drag>,
    /// The pointer has left the place of the press.
    moved: bool,
}

/// What the end of a press asks for.
#[derive(Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// The press was a tap.
    Tap,
    Move(Motion),
}

impl Select {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn set(&mut self, keys: Vec<u64>, r: &TileRenderer) {
        self.keys = keys;
        self.angle = 0.0;
        let extra = |k: &u64| {
            r.drawn(*k)
                .map(|d| (d.stroke().extra().group, d.stroke().extra().locked))
        };
        let mut all = self.keys.iter().filter_map(extra);
        let first = all.next().unwrap_or((0, false));
        self.locked = first.1;
        self.grouped = first.0 != 0 && all.all(|a| a.0 == first.0);
        self.update(r);
    }

    /// After a change of the strokes or of the units.
    pub fn update(&mut self, r: &TileRenderer) {
        self.keys.retain(|&k| r.drawn(k).is_some());
        let angle = self.angle;
        let frame = r.box_around(&self.keys, angle);
        self.frame = frame.map(|[middle, half]| Frame {
            middle,
            half,
            angle,
        });
    }

    pub fn press(&mut self, at: P, pt: f64) {
        self.moved = false;
        let grip = self
            .frame
            .filter(|_| !self.locked)
            .and_then(|f| f.grip(at, pt));
        self.drag = Some(match grip {
            Some(grip) => Drag::Grip {
                grip,
                from: at,
                to: at,
            },
            None => Drag::Lasso(vec![at]),
        });
    }

    pub fn drag(&mut self, at: P, pt: f64, r: &mut TileRenderer) {
        let first = !self.moved;
        let Some(drag) = &mut self.drag else { return };
        let start = match drag {
            Drag::Lasso(points) => points[0],
            Drag::Grip { from, .. } => *from,
        };
        self.moved |= far(start, at) > TAP_PT * pt;
        match drag {
            Drag::Lasso(points) => {
                if points.last().is_some_and(|&l| far(l, at) > pt) {
                    points.push(at);
                }
            }
            Drag::Grip { to, .. } => *to = at,
        }
        if let Some(m) = self.motion().filter(|_| self.moved) {
            if first {
                r.pick(&self.keys, m.pivot);
            }
            r.transform(m.rotation, m.scale, m.shift);
        }
    }

    /// What the strokes do at the moment.
    fn motion(&self) -> Option<Motion> {
        let (Some(Drag::Grip { grip, from, to }), Some(f)) = (&self.drag, self.frame) else {
            return None;
        };
        let pivot = f.middle;
        let mut m = Motion {
            pivot,
            rotation: 0.0,
            scale: 1.0,
            shift: [0.0; 2],
        };
        match *grip {
            Grip::Move => m.shift = sub(*to, *from),
            Grip::Scale(anchor, way) => {
                // Along the diagonal, and from where it was grabbed, so that nothing jumps.
                let long = dot(way, way).max(f64::MIN_POSITIVE);
                m.scale = (1.0 + dot(sub(*to, *from), way) / long).clamp(SCALES[0], SCALES[1]);
                m.shift = sub(anchor, pivot).map(|v| v * (1.0 - m.scale));
            }
            Grip::Turn => {
                let angle = |p: P| (p[1] - pivot[1]).atan2(p[0] - pivot[0]);
                m.rotation = angle(*to) - angle(*from);
            }
        }
        Some(m)
    }

    pub fn release(&mut self, pt: f64, r: &mut TileRenderer) -> Done {
        let motion = self.motion();
        let Some(drag) = self.drag.take() else {
            return Done::Nothing;
        };
        match drag {
            Drag::Grip { from, .. } if !self.moved => {
                self.tap(from, pt, r);
                return Done::Tap;
            }
            Drag::Grip { .. } => return motion.map_or(Done::Nothing, Done::Move),
            Drag::Lasso(points) if !self.moved => {
                self.tap(points[0], pt, r);
                return Done::Tap;
            }
            Drag::Lasso(points) => {
                let lasso = Lasso::new(points);
                // A stroke from another depth can have several parts.
                let mut parts: Vec<(u64, bool)> = Vec::new();
                for (key, s) in r.look(&lasso.bbox) {
                    let held = lasso.holds(s);
                    match parts.last_mut().filter(|p| p.0 == key) {
                        Some(p) => p.1 &= held,
                        None => parts.push((key, held)),
                    }
                }
                let keys = parts.into_iter().filter(|p| p.1).map(|p| p.0).collect();
                let mut keys = whole_groups(keys, r);
                if keys.is_empty() {
                    // A small line across a text or an image can only mean that.
                    let found = r.look(&lasso.bbox).into_iter().rev().find(|(_, s)| {
                        let e = s.extra();
                        let one = e.text.is_some() || e.image.is_some();
                        one && !e.locked && lasso.touches(s)
                    });
                    let key = found.map(|f| f.0);
                    keys = key.map_or(Vec::new(), |k| with_group(k, r));
                }
                self.set(keys, r);
            }
        }
        Done::Nothing
    }

    /// Everything as before the press.
    pub fn cancel(&mut self, r: &mut TileRenderer) {
        if self.drag.take().is_some() {
            r.unpick();
        }
    }

    /// Chooses the topmost stroke here with its group, or nothing.
    fn tap(&mut self, at: P, pt: f64, r: &mut TileRenderer) {
        let keys = match topmost(at, pt, r) {
            Some(k) => with_group(k, r),
            None => Vec::new(),
        };
        self.set(keys, r);
    }

    /// The frame with its handles, or the line around what is being chosen.
    pub fn line(&self, pt: f64) -> Option<Stroke> {
        let mut handles = Vec::new();
        let points = match (&self.drag, self.frame) {
            (Some(Drag::Lasso(points)), _) if points.len() > 1 => points.clone(),
            (_, Some(f)) => {
                let m = self.motion().filter(|_| self.moved);
                let points = outline(&f, m.as_ref(), pt);
                // Straight from point to point.
                handles = vec![[0.0; 4]; points.len()];
                points
            }
            _ => return None,
        };
        Some(Stroke {
            points: points.iter().map(|p| p.map(|v| v as f32)).collect(),
            width: (LINE_PT * pt) as f32,
            color: COLOR,
            pressure: Vec::new(),
            curve: true,
            handles,
            extra: None,
        })
    }
}

/// The topmost stroke or image at a place. What is locked only if there is nothing else.
pub fn topmost(at: P, pt: f64, r: &mut TileRenderer) -> Option<u64> {
    let near = NEAR_PT * pt;
    let view = [at[0] - near, at[1] - near, at[0] + near, at[1] + near];
    let hit = r.look(&view).into_iter().rev();
    let hit = hit.filter(|(_, s)| distance(s, at, at, near, pt) <= near);
    let hit: Vec<u64> = hit.map(|(k, _)| k).collect();
    let free = |k: &&u64| r.drawn(**k).is_some_and(|d| !d.stroke().extra().locked);
    hit.iter().find(free).or(hit.first()).copied()
}

/// This stroke and those of its group.
fn with_group(key: u64, r: &mut TileRenderer) -> Vec<u64> {
    match r.drawn(key).map(|d| d.stroke().extra().group) {
        Some(g) if g != 0 => members(&HashSet::from([g]), r),
        _ => vec![key],
    }
}

/// All strokes of these groups, bottom first.
pub fn members(groups: &HashSet<u32>, r: &mut TileRenderer) -> Vec<u64> {
    let all = r.document().into_iter();
    let own = all.filter(|d| groups.contains(&d.stroke().extra().group));
    own.map(|d| d.key).collect()
}

/// Without what is locked. A group comes along as a whole if most of it is there: nobody draws
/// around every letter of a text exactly.
fn whole_groups(mut keys: Vec<u64>, r: &mut TileRenderer) -> Vec<u64> {
    let mut held: HashMap<u32, usize> = HashMap::new();
    keys.retain(|&k| {
        let Some(d) = r.drawn(k) else { return false };
        let e = d.stroke().extra();
        if e.group != 0 && !e.locked {
            *held.entry(e.group).or_default() += 1;
        }
        !e.locked && e.group == 0
    });
    if held.is_empty() {
        return keys;
    }
    let mut all: HashMap<u32, Vec<u64>> = HashMap::new();
    for d in r.document() {
        let g = d.stroke().extra().group;
        if held.contains_key(&g) {
            all.entry(g).or_default().push(d.key);
        }
    }
    let most = all.into_iter().filter(|(g, all)| held[g] * 2 > all.len());
    keys.extend(most.flat_map(|(_, all)| all));
    keys.sort_unstable();
    keys
}

fn corners(f: [f64; 4]) -> [P; 4] {
    [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]]
}

fn grip(f: [f64; 4], at: P, pt: f64) -> Option<Grip> {
    let knob = [(f[0] + f[2]) / 2.0, f[1] - KNOB_PT * pt];
    if far(knob, at) <= GRAB_PT * pt {
        return Some(Grip::Turn);
    }
    let c = corners(f);
    let near = (0..4).min_by(|&a, &b| far(c[a], at).total_cmp(&far(c[b], at)))?;
    let inside = at[0] >= f[0] && at[0] <= f[2] && at[1] >= f[1] && at[1] <= f[3];
    // The corners of a tiny frame must leave room to move it.
    let small = (f[2] - f[0]).min(f[3] - f[1]);
    let grab = if inside {
        (GRAB_PT * pt).min(small / 4.0)
    } else {
        GRAB_PT * pt
    };
    if far(c[near], at) <= grab {
        let anchor = c[(near + 2) % 4];
        return Some(Grip::Scale(anchor, sub(c[near], anchor)));
    }
    inside.then_some(Grip::Move)
}

/// One line that draws the frame, a square at each corner and the knob.
fn outline(frame: &Frame, m: Option<&Motion>, pt: f64) -> Vec<P> {
    let (f, turned) = (frame.upright(MARGIN_PT * pt), frame.turned());
    let scale = m.map_or(1.0, |m| m.scale);
    let at = |p: P| m.map_or(turned.at(p), |m| m.at(turned.at(p)));
    // Handles keep their size on the screen.
    let h = HANDLE_PT * pt / scale;
    let square =
        |c: P| [[-h, -h], [h, -h], [h, h], [-h, h], [-h, -h]].map(|d| [c[0] + d[0], c[1] + d[1]]);
    let c = corners(f);
    let top = [(f[0] + f[2]) / 2.0, f[1]];
    let knob = [top[0], top[1] - KNOB_PT * pt / scale];
    let mut out = vec![top, knob];
    let round = (0..=16).map(|k| {
        let (sin, cos) = (f64::from(k) / 16.0 * std::f64::consts::TAU).sin_cos();
        [knob[0] + sin * h, knob[1] + cos * h]
    });
    out.extend(round);
    out.extend([knob, top]);
    for c in [c[1], c[2], c[3], c[0]] {
        out.push(c);
        out.extend(square(c));
        out.push(c);
    }
    out.push(top);
    out.into_iter().map(at).collect()
}

/// From a point to the line from `a` to `b`.
fn to_line(at: P, a: P, b: P) -> f64 {
    let way = sub(b, a);
    let t = (dot(sub(at, a), way) / dot(way, way).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    far([a[0] + way[0] * t, a[1] + way[1] * t], at)
}

/// Between the lines from `a` to `b` and from `c` to `d`.
fn between(a: P, b: P, c: P, d: P) -> f64 {
    let side = |a: P, b: P, p: P| {
        let (u, v) = (sub(b, a), sub(p, a));
        u[0] * v[1] - u[1] * v[0]
    };
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return 0.0;
    }
    let ends = [
        to_line(a, c, d),
        to_line(b, c, d),
        to_line(c, a, b),
        to_line(d, a, b),
    ];
    ends.into_iter().fold(f64::MAX, f64::min)
}

/// The strokes closer than `near` to a way.
pub fn touched(way: &[P], near: f64, pt: f64, r: &mut TileRenderer) -> Vec<u64> {
    let mut keys = Vec::new();
    for w in way.windows(2) {
        let (from, to) = (w[0], w[1]);
        let view = [
            from[0].min(to[0]) - near,
            from[1].min(to[1]) - near,
            from[0].max(to[0]) + near,
            from[1].max(to[1]) + near,
        ];
        let hit = r.look(&view).into_iter();
        let hit = hit.filter(|(_, s)| distance(s, from, to, near, pt) <= near);
        keys.extend(hit.map(|(k, _)| k));
    }
    // One can be touched several times, or have several parts.
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// From the line between two points to the edge of a stroke, 0 inside. Exact only up to `near`: what
/// is farther away counts as endlessly far.
fn distance(s: &Stroke, from: P, to: P, near: f64, pt: f64) -> f64 {
    if s.image().is_some() && s.image_holds(from) {
        return 0.0;
    }
    let half = f64::from(s.width) / 2.0;
    let mut best = f64::MAX;
    for i in 0..s.points.len().saturating_sub(1) {
        // A curve lies within the box of its control points. Most parts are far away.
        let c = curve::cubic(s, i);
        let apart = (0..2).any(|k| {
            let (lo, hi) = (from[k].min(to[k]), from[k].max(to[k]));
            let reach = near + half;
            c.iter().all(|p| p[k] < lo - reach) || c.iter().all(|p| p[k] > hi + reach)
        });
        if apart {
            continue;
        }
        let mut last: Option<P> = None;
        curve::flatten_part(s, i, i + 1, Tolerance::cut(pt / 2.0), |p, w| {
            let d = between(last.unwrap_or(p), p, from, to);
            best = best.min(d - half * w);
            last = Some(p);
        });
    }
    best.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: [f64; 4] = [100.0, 100.0, 300.0, 200.0];

    #[test]
    fn every_part_of_the_frame_does_its_own() {
        let g = |x: f64, y: f64| grip(FRAME, [x, y], 1.0);
        assert_eq!(g(200.0, 150.0), Some(Grip::Move));
        assert_eq!(g(200.0, 74.0), Some(Grip::Turn));
        assert_eq!(
            g(305.0, 205.0),
            Some(Grip::Scale([100.0; 2], [200.0, 100.0]))
        );
        assert_eq!(g(330.0, 150.0), None);
        // A dot can still be moved.
        let dot = [100.0, 100.0, 116.0, 116.0];
        assert_eq!(grip(dot, [108.0, 108.0], 1.0), Some(Grip::Move));
    }

    #[test]
    fn a_turned_frame_is_held_where_it_is_seen() {
        let f = Frame {
            middle: [200.0, 150.0],
            half: [100.0, 50.0],
            angle: std::f64::consts::FRAC_PI_2,
        };
        // On its side the knob points to the right, and it is higher than wide.
        let knob = 200.0 + 50.0 + MARGIN_PT + KNOB_PT;
        assert_eq!(f.grip([knob, 150.0], 1.0), Some(Grip::Turn));
        assert_eq!(f.grip([200.0, 240.0], 1.0), Some(Grip::Move));
        assert_eq!(f.grip([290.0, 180.0], 1.0), None);
        let corner = [200.0 + 50.0 + MARGIN_PT, 150.0 + 100.0 + MARGIN_PT];
        let Some(Grip::Scale(anchor, way)) = f.grip(corner, 1.0) else {
            panic!("no corner");
        };
        assert!(far([anchor[0] + way[0], anchor[1] + way[1]], corner) < 1e-9);
        assert!(far(anchor, [400.0 - corner[0], 300.0 - corner[1]]) < 1e-9);
    }

    fn held(grip: Grip, from: P, to: P) -> Motion {
        let s = Select {
            grouped: false,
            locked: false,
            keys: vec![1],
            angle: 0.0,
            frame: Some(Frame {
                middle: [200.0, 150.0],
                half: [100.0, 50.0],
                angle: 0.0,
            }),
            drag: Some(Drag::Grip { grip, from, to }),
            moved: true,
        };
        s.motion().unwrap()
    }

    #[test]
    fn a_corner_follows_the_pointer_and_the_opposite_one_stays() {
        let scale = Grip::Scale([100.0; 2], [200.0, 100.0]);
        let m = held(scale, [300.0, 200.0], [500.0, 300.0]);
        let near = |a: P, b: P| assert!(far(a, b) < 1e-9, "{a:?} {b:?}");
        near(m.at([100.0; 2]), [100.0; 2]);
        near(m.at([300.0, 200.0]), [500.0, 300.0]);
        let m = held(Grip::Turn, [200.0, 74.0], [276.0, 150.0]);
        near(m.at([200.0, 100.0]), [250.0, 150.0]);
        let m = held(Grip::Move, [200.0, 150.0], [210.0, 140.0]);
        near(m.at([0.0; 2]), [10.0, -10.0]);
    }
}
