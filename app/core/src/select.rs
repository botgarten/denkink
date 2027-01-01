//! Choosing strokes and moving, turning and scaling them.
//!
//! Drawing around strokes chooses them, and so does a tap on one. Everything here is in the units
//! of the canvas; `pt` is how long a point of the screen is in them.

use crate::board::SHADOW_COLOR;
use crate::body::flat;
use crate::cursor;
use crate::input::Also;
use crate::region::{self, Wall};
use crate::settings::{MARKER, Nib};
use crate::smooth::Line;
use backend_capsule::{Face, Lines, Motion, TileRenderer};
use bench_core::{
    Fill, Id, Stroke, area,
    curve::{self, Tolerance},
    lasso::Lasso as Area,
};

use std::collections::{HashMap, HashSet};

type P = [f64; 2];

pub const COLOR: [u8; 4] = [38, 118, 255, 255];
const LINE_PT: f64 = 1.5;
/// Inside the frame.
const FACE: [u8; 4] = [38, 118, 255, 26];
const LIGHT: [u8; 4] = [255, 255, 255, 255];
const DARK: [u8; 4] = cursor::COLORS[0];
/// The line around what is being chosen: dark dashes that walk along a light line.
const LASSO_PT: f64 = 2.0;
const DASH_PT: f64 = 5.0;
const GAP_PT: f64 = 7.0;
/// Points per second.
const WALK: f64 = 36.0;
/// From its end back to its beginning, where nothing was drawn.
const CLOSING: [u8; 4] = [120, 124, 140, 110];
/// A new frame is there after so many seconds.
const APPEAR: f64 = 0.14;
/// Between the strokes and their frame.
const MARGIN_PT: f64 = 8.0;
/// Half a corner's dot, and the distance at which it can still be grabbed.
const HANDLE_PT: f64 = 5.5;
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

/// The line that chooses, as smooth as one of the pen.
struct Lasso {
    line: Line,
    /// Where it began, and canvas units per point then.
    from: P,
    pt: f64,
}

impl Lasso {
    fn new(from: P, pt: f64) -> Self {
        // As smooth as it gets: nobody means the trembling.
        let line = Line::new([0.0; 2], 12.0);
        Self { line, from, pt }
    }

    fn push(&mut self, at: P) {
        self.line.push(sub(at, self.from).map(|v| v / self.pt));
    }

    fn way(&self) -> Vec<P> {
        let at = |p: &P| [0, 1].map(|i| self.from[i] + p[i] * self.pt);
        self.line.out.iter().map(at).collect()
    }
}

enum Drag {
    Lasso(Lasso),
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
    /// What is inside of the first one that goes around something, or None if none does.
    pub fill: Option<Option<Fill>>,
    /// None of them goes around something, but all of them together do.
    pub figure: bool,
    /// The same with the color that is seen, also if it is that of the line.
    pub seen: Option<Option<Fill>>,
    /// The pen whose colors belong to it, and its color, if all of it has the same one.
    pub pen: usize,
    pub color: Option<[u8; 4]>,
    /// There are arrows among it, and all of them have gaps in their line.
    pub dashed: Option<bool>,
    /// There is a text among it that is no card and no word on an arrow.
    pub words: bool,
    /// How many strokes are neither a letter nor an image.
    pub lines: usize,
    /// Arrows that hold on to them. While they are moved, `Board` shows these where they will be.
    pub along: Vec<u64>,
    /// How far they have been turned since they were chosen, and their frame with them.
    pub angle: f64,
    frame: Option<Frame>,
    drag: Option<Drag>,
    /// The pointer has left the place of the press.
    moved: bool,
    /// They were moved since they were chosen, so whatever can be done with them is not in the way until it is asked
    /// for again.
    pub folded: bool,
    /// The same before the press.
    was_folded: bool,
    /// What the next choice does with this one.
    pub also: Also,
    /// When this frame came, in seconds.
    since: f64,
    /// The last time that was asked for.
    now: f64,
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

    /// Chooses nothing. The time and the keys that are held stay.
    pub fn forget(&mut self) {
        *self = Self {
            also: self.also,
            now: self.now,
            ..Self::default()
        };
    }

    /// Still changes on its own.
    pub fn appears(&self) -> bool {
        self.frame.is_some() && self.now - self.since < APPEAR
    }

    pub fn tick(&mut self, now: f64) {
        self.now = now;
    }

    /// The strokes are held and move with the pointer.
    pub fn holds(&self) -> bool {
        matches!(self.drag, Some(Drag::Grip { .. }))
    }

    /// Somebody else has changed strokes. Those that are chosen stay so, with the keys that they have now. None:
    /// the stroke is gone.
    pub fn follow(&mut self, changed: &HashMap<u64, Option<u64>>, r: &TileRenderer) {
        if !self.keys.iter().any(|k| changed.contains_key(k)) {
            return;
        }
        let now = |k: &u64| changed.get(k).copied().unwrap_or(Some(*k));
        self.keys = self.keys.iter().filter_map(now).collect();
        self.look(r);
    }

    pub fn set(&mut self, keys: Vec<u64>, r: &TileRenderer) {
        self.since = self.now;
        self.folded = false;
        self.keys = keys;
        self.angle = 0.0;
        self.look(r);
    }

    fn look(&mut self, r: &TileRenderer) {
        let extra = |k: &u64| {
            r.drawn(*k)
                .map(|d| (d.stroke().extra().group, d.stroke().extra().locked))
        };
        let mut all = self.keys.iter().filter_map(extra);
        let first = all.next().unwrap_or((Id::NONE, false));
        self.locked = first.1;
        self.grouped = first.0.is_some() && all.all(|a| a.0 == first.0);
        let closed = |&k: &u64| {
            r.drawn(k)
                .is_some_and(|d| can_be_filled(d.stroke()) && !only_fill(d.stroke()))
        };
        self.figure = !self.keys.iter().any(closed) && figure(&self.keys, r).is_some();
        self.update(r);
    }

    /// After a change of the strokes or of the units.
    pub fn update(&mut self, r: &TileRenderer) {
        self.keys.retain(|&k| r.drawn(k).is_some());
        let lines = self.keys.iter().filter_map(|&k| r.drawn(k));
        let lines: Vec<_> = lines.filter(|d| d.stroke().image().is_none()).collect();
        let is =
            |what: fn(&Stroke) -> bool| !lines.is_empty() && lines.iter().all(|d| what(d.stroke()));
        self.pen = if is(|s| s.color[3] < 255 && !only_fill(s)) {
            MARKER
        } else if is(|s| s.extra().glow) {
            Nib::Glow.pen()
        } else {
            Nib::Pen.pen()
        };
        // The light shadow of a small drawing is nothing that somebody has given a color. And whether one can see through
        // something does not make it another one.
        let inked = lines.iter().filter(|d| !is_shadow(d.stroke()));
        let mut colors = inked.map(|d| color_of(d.stroke()));
        self.color = colors.next().filter(|c| colors.all(|d| d[..3] == c[..3]));
        let arrows = self.keys.iter().filter_map(|&k| r.drawn(k));
        let gaps = arrows.filter(|d| d.stroke().extra().arrow.is_some());
        self.dashed = gaps.map(|d| d.stroke().is_dashed()).reduce(|a, b| a && b);
        let drawn = self.keys.iter().filter_map(|&k| r.drawn(k));
        let first = drawn.into_iter().find(|d| can_be_filled(d.stroke()));
        self.fill = first.as_ref().map(|d| d.stroke().extra().fill);
        self.seen = first.map(|d| {
            let [r, g, b, _] = d.stroke().color;
            let color = |f: Fill| f.color.or(Some([r, g, b]));
            d.stroke().extra().fill.map(|f| Fill {
                color: color(f),
                ..f
            })
        });
        if self.figure && self.fill.is_none() {
            (self.fill, self.seen) = (Some(None), Some(None));
        }
        let drawn = || self.keys.iter().filter_map(|&k| r.drawn(k));
        let more = |d: &backend_capsule::Drawn| {
            d.stroke().extra().card.is_some() || d.stroke().extra().arrow.is_some()
        };
        let other: HashSet<Id> = drawn()
            .filter(more)
            .map(|d| d.stroke().extra().group)
            .collect();
        self.words = drawn().any(|d| {
            let e = d.stroke().extra();
            e.text.is_some() && e.group.is_some() && !other.contains(&e.group)
        });
        let line = |d: &backend_capsule::Drawn| {
            let s = d.stroke();
            s.extra().text.is_none() && s.image().is_none() && s.points.len() > 1
        };
        self.lines = drawn().filter(line).count();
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
            .filter(|_| !self.locked && self.also == Also::No)
            .and_then(|f| f.grip(at, pt));
        self.drag = Some(match grip {
            Some(grip) => Drag::Grip {
                grip,
                from: at,
                to: at,
            },
            None => Drag::Lasso(Lasso::new(at, pt)),
        });
    }

    /// Holds what is chosen, wherever the pointer is.
    pub fn hold(&mut self, at: P) {
        self.moved = false;
        self.drag = self.frame.map(|_| Drag::Grip {
            grip: Grip::Move,
            from: at,
            to: at,
        });
    }

    pub fn drag(&mut self, at: P, pt: f64, r: &mut TileRenderer) {
        let first = !self.moved;
        let Some(drag) = &mut self.drag else { return };
        let start = match drag {
            Drag::Lasso(l) => l.from,
            Drag::Grip { from, .. } => *from,
        };
        self.moved |= far(start, at) > TAP_PT * pt;
        match drag {
            Drag::Lasso(l) => l.push(at),
            Drag::Grip { to, .. } => *to = at,
        }
        if let Some(m) = self.motion().filter(|_| self.moved) {
            if first {
                (self.was_folded, self.folded) = (self.folded, true);
                r.pick(&self.keys, &self.along, m.pivot);
            }
            r.transform(m.rotation, m.scale, m.shift);
        }
    }

    /// What the strokes do at the moment.
    pub fn moving(&self) -> Option<Motion> {
        self.motion().filter(|_| self.moved)
    }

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

    /// The end of `hold`: a move, or nothing.
    pub fn finish_hold(&mut self) -> Done {
        let motion = self.motion().filter(|_| self.moved);
        self.drag = None;
        motion.map_or(Done::Nothing, Done::Move)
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
            Drag::Lasso(l) if !self.moved => {
                self.tap(l.from, pt, r);
                return Done::Tap;
            }
            Drag::Lasso(l) => {
                let lasso = Area::new(l.way());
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
                self.add(keys, r);
            }
        }
        Done::Nothing
    }

    /// Everything as before the press.
    pub fn cancel(&mut self, r: &mut TileRenderer) {
        if self.drag.take().is_some() {
            if std::mem::take(&mut self.moved) {
                self.folded = self.was_folded;
            }
            r.unpick();
        }
    }

    /// Chooses the topmost stroke here with its group, or nothing.
    fn tap(&mut self, at: P, pt: f64, r: &mut TileRenderer) {
        let keys = match topmost(at, pt, r).map(|t| t.0) {
            Some(k) => with_group(k, r),
            None => Vec::new(),
        };
        // Another tap takes it away again.
        if self.also == Also::Add && !keys.is_empty() && keys.iter().all(|k| self.keys.contains(k))
        {
            self.keys.retain(|k| !keys.contains(k));
            let rest = std::mem::take(&mut self.keys);
            self.set(rest, r);
            return;
        }
        self.add(keys, r);
    }

    /// Chooses these instead, or in addition, or no longer.
    fn add(&mut self, keys: Vec<u64>, r: &TileRenderer) {
        let mut all = std::mem::take(&mut self.keys);
        match self.also {
            Also::No => all = keys,
            Also::Add => {
                all.extend(keys);
                all.sort_unstable();
                all.dedup();
            }
            Also::Remove => {
                let gone: HashSet<u64> = keys.into_iter().collect();
                all.retain(|k| !gone.contains(k));
            }
        }
        self.set(all, r);
    }

    /// The frame with its handles, and the line around what is being chosen.
    pub fn shape(&self, pt: f64) -> (Vec<Face>, Vec<Lines>) {
        let (mut faces, mut lines) = (Vec::new(), Vec::new());
        let lasso = match &self.drag {
            Some(Drag::Lasso(l)) if self.moved => Some(l),
            _ => None,
        };
        if let Some(f) = self.frame
            && (lasso.is_none() || self.also != Also::No)
        {
            // Out of the middle, and slower towards the end.
            let t = ((self.now - self.since) / APPEAR).clamp(0.0, 1.0);
            let grown = 1.0 - (1.0 - t).powi(3);
            let m = self.motion().filter(|_| self.moved);
            frame_shape(&f, m.as_ref(), pt, grown, &mut faces, &mut lines);
        }
        if let Some(l) = lasso {
            let way = l.way();
            let line = |runs, width: f64, color| Lines {
                runs,
                width: width * pt,
                color,
            };
            if let ([first, ..], Some(last)) = (&way[..], way.last())
                && far(*first, *last) > GAP_PT * pt
            {
                lines.push(line(vec![vec![*last, *first]], 1.0, CLOSING));
            }
            let walked = self.now * WALK % (DASH_PT + GAP_PT);
            let dashes = dashes(&way, walked * pt, [DASH_PT * pt, GAP_PT * pt]);
            lines.push(line(vec![way], LASSO_PT, LIGHT));
            lines.push(line(dashes, LASSO_PT, DARK));
        }
        (faces, lines)
    }
}

/// Parts of a way, `long` with `gap` between them. `walked`: how far they have come.
fn dashes(way: &[P], walked: f64, [long, gap]: [f64; 2]) -> Vec<Vec<P>> {
    let mut out: Vec<Vec<P>> = Vec::new();
    // Where in a dash or the gap after it the way is, and whether a dash is open.
    let mut at = (long + gap - walked).rem_euclid(long + gap);
    let mut open = false;
    for w in way.windows(2) {
        let (whole, mut gone) = (far(w[0], w[1]), 0.0);
        while gone < whole {
            let left = if at < long { long } else { long + gap } - at;
            let step = left.min(whole - gone);
            let place = |v: f64| [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * v / whole);
            if at < long {
                if !open {
                    out.push(vec![place(gone)]);
                }
                out.last_mut().expect("open").push(place(gone + step));
            }
            open = at < long && step < left;
            gone += step;
            at += step;
            if step == left && at >= (long + gap) * (1.0 - 1e-9) {
                at = 0.0;
            } else if step == left {
                at = at.max(long);
            }
        }
    }
    out
}

/// The topmost stroke or image at a place. What is locked only if there is nothing else. The second is
/// true if only its color inside is there, not its line.
pub fn topmost(at: P, pt: f64, r: &mut TileRenderer) -> Option<(u64, bool)> {
    let near = NEAR_PT * pt;
    let view = [at[0] - near, at[1] - near, at[0] + near, at[1] + near];
    let hit = r.look(&view).into_iter().rev();
    let hit = hit.filter(|(_, s)| distance(s, at, at, near, pt) <= near);
    let hit: Vec<u64> = hit.map(|(k, _)| k).collect();
    let free = |k: &&u64| r.drawn(**k).is_some_and(|d| !d.stroke().extra().locked);
    if let Some(&k) = hit.iter().find(free) {
        return Some((k, false));
    }
    // Then what is filled there.
    let filled = r.filled_at(at);
    let free = |k: &&u64| r.drawn(**k).is_some_and(|d| !d.stroke().extra().locked);
    let filled = filled.iter().rev().find(free).map(|&k| (k, true));
    filled.or(hit.first().map(|&k| (k, false)))
}

/// Whether a stroke goes around something that can get a color, or has one that can be taken away.
pub fn can_be_filled(s: &Stroke) -> bool {
    let e = s.extra();
    e.image.is_none()
        && e.text.is_none()
        && e.arrow.is_none()
        && (e.fill.is_some() || area::is_closed(s) && !is_shadow(s))
}

/// The smallest shape around a place, or the one whose line is there.
pub fn shape_at(at: P, pt: f64, r: &mut TileRenderer) -> Option<u64> {
    let near = NEAR_PT * pt;
    let view = [at[0] - near, at[1] - near, at[0] + near, at[1] + near];
    let found = r.look(&view).into_iter();
    let found = found.map(|(k, s)| (k, distance(s, at, at, near, pt) <= near));
    let mut keys: Vec<(u64, bool)> = found.collect();
    // From deep inside, no line is near.
    keys.extend(r.filled_at(at).into_iter().map(|k| (k, false)));
    let mut best: Option<(f64, u64)> = None;
    for (key, on_line) in keys {
        let Some(d) = r.drawn(key) else { continue };
        let s = d.stroke();
        if s.extra().locked || !can_be_filled(s) {
            continue;
        }
        let map = r.place().to(&d.place);
        if !on_line && !area::holds(s, map.at(at)) {
            continue;
        }
        let b = bench_core::cull::bbox(s).map(f64::from);
        let size = (b[2] - b[0]) * (b[3] - b[1]) / map.scale / map.scale;
        if best.is_none_or(|(least, _)| size <= least) {
            best = Some((size, key));
        }
    }
    best.map(|b| b.1)
}

/// Whether something is at a place of which its box says so: what goes around something is only on its line and inside.
pub fn is_at(d: &backend_capsule::Drawn, at: P, near: f64, r: &TileRenderer) -> bool {
    let (s, map) = (d.stroke(), r.place().to(&d.place));
    let (at, near) = (map.at(at), near * map.scale);
    s.extra().text.is_some()
        || !area::is_closed(s)
        || area::holds(s, at)
        || distance(s, at, at, near, near) <= near
}

/// Where color goes.
pub enum Spot {
    /// One stroke goes around it.
    Stroke(u64),
    /// Several do, and among them is this one.
    Between(Vec<P>, u64),
}

/// The lines that hold color back, and whose they are.
fn walls(all: impl Iterator<Item = u64>, r: &TileRenderer) -> (Vec<u64>, Vec<Wall>) {
    let wall = |k: u64| {
        let d = r.drawn(k)?;
        let (s, e) = (d.stroke(), d.stroke().extra());
        let line = e.text.is_none() && e.arrow.is_none() && s.image().is_none();
        if !line || s.color[3] < 255 {
            return None;
        }
        let map = d.place.to(r.place());
        let points: Vec<P> = flat(s).into_iter().map(|p| map.at(p)).collect();
        let fine = points.iter().flatten().all(|v| v.is_finite());
        fine.then_some((
            k,
            Wall {
                points,
                half: f64::from(s.width) / 2.0 * map.scale,
            },
        ))
    };
    all.filter_map(wall).unzip()
}

/// What somebody means who wants color at this place. `view`: what they see.
pub fn spot(at: P, view: [f64; 4], pt: f64, r: &mut TileRenderer) -> Option<Spot> {
    /// With more there is no figure any more, and it would take long.
    const MANY: usize = 3000;
    let one = shape_at(at, pt, r);
    let size = [view[2] - view[0], view[3] - view[1]];
    let wide = [
        view[0] - size[0] / 2.0,
        view[1] - size[1] / 2.0,
        view[2] + size[0] / 2.0,
        view[3] + size[1] / 2.0,
    ];
    let mut keys: Vec<u64> = r.look(&wide).into_iter().map(|l| l.0).collect();
    keys.sort_unstable();
    keys.dedup();
    if keys.len() > MANY {
        return one.map(Spot::Stroke);
    }
    let (keys, walls) = walls(keys.into_iter(), r);
    let Some(found) = region::find(&walls, at, view, pt) else {
        return one.map(Spot::Stroke);
    };
    // In the units of this place.
    let large = |k: u64| {
        let d = r.drawn(k)?;
        let (_, size) = area::outline(d.stroke())?;
        Some(size * d.place.to(r.place()).scale.powi(2))
    };
    let touched: Vec<u64> = found.walls.iter().map(|&i| keys[i]).collect();
    if let Some(k) = one
        && let Some(size) = large(k)
        // A line through a shape makes two of it, but whatever only cuts something off does not.
        && (size < found.size * 1.25 && !touched.is_empty()
            && (touched.contains(&k) || is_alone(k, r))
            || touched.contains(&k) && found.size > size * 0.6
            || touched.contains(&k) && r.drawn(k)?.stroke().extra().fill.is_some())
    {
        return Some(Spot::Stroke(k));
    }
    // One that is too open for that in general, but nearly all of what is around this place.
    for &k in &touched {
        let d = r.drawn(k)?;
        let same = large(k).is_some_and(|s| (s / found.size - 1.0).abs() < 0.15);
        let inside = area::holds(d.stroke(), r.place().to(&d.place).at(at));
        if same && inside && !d.stroke().extra().locked {
            return Some(Spot::Stroke(k));
        }
    }
    match touched.first() {
        Some(&k) => Some(Spot::Between(found.outline, k)),
        None => one.map(Spot::Stroke),
    }
}

fn is_alone(key: u64, r: &TileRenderer) -> bool {
    r.drawn(key).is_some_and(|d| only_fill(d.stroke()))
}

/// Color between lines of others, without a line of its own.
pub fn only_fill(s: &Stroke) -> bool {
    s.color[3] == 0 && s.extra().fill.is_some()
}

/// Whether it lies below the lines of a small drawing, see `board::SHADOW`. Older versions have given it a color.
pub fn is_shadow(s: &Stroke) -> bool {
    s.color[3] == SHADOW_COLOR[3] && s.extra().group.is_some()
}

/// The color that one sees of it.
fn color_of(s: &Stroke) -> [u8; 4] {
    let inside = s.extra().fill.and_then(|f| f.color);
    match inside.filter(|_| only_fill(s)) {
        Some([r, g, b]) => [r, g, b, 255],
        None => s.color,
    }
}

/// What some strokes go around together, if none does so alone.
pub fn figure(keys: &[u64], r: &TileRenderer) -> Option<(Vec<P>, u64)> {
    const MANY: usize = 60;
    if !(1..=MANY).contains(&keys.len()) {
        return None;
    }
    let (keys, walls) = walls(keys.iter().copied(), r);
    let found = region::figure(&walls)?;
    let &first = found.walls.first()?;
    Some((found.outline, keys[first]))
}

/// This stroke and those of its group.
pub fn with_group(key: u64, r: &mut TileRenderer) -> Vec<u64> {
    match r.drawn(key).map(|d| d.stroke().extra().group) {
        Some(g) if g.is_some() => members(&HashSet::from([g]), r),
        _ => vec![key],
    }
}

/// All strokes of these groups, bottom first.
pub fn members(groups: &HashSet<Id>, r: &mut TileRenderer) -> Vec<u64> {
    let all = r.document().into_iter();
    let own = all.filter(|d| groups.contains(&d.stroke().extra().group));
    own.map(|d| d.key).collect()
}

/// Without what is locked. A group comes along as a whole if most of it is there: nobody draws
/// around every letter of a text exactly.
fn whole_groups(mut keys: Vec<u64>, r: &mut TileRenderer) -> Vec<u64> {
    let mut held: HashMap<Id, usize> = HashMap::new();
    keys.retain(|&k| {
        let Some(d) = r.drawn(k) else { return false };
        let e = d.stroke().extra();
        if e.group.is_some() && !e.locked {
            *held.entry(e.group).or_default() += 1;
        }
        !e.locked && e.group.is_none()
    });
    if held.is_empty() {
        return keys;
    }
    let mut all: HashMap<Id, Vec<u64>> = HashMap::new();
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

/// The frame, a dot at each corner and one for turning.
fn frame_shape(
    frame: &Frame,
    m: Option<&Motion>,
    pt: f64,
    grown: f64,
    faces: &mut Vec<Face>,
    lines: &mut Vec<Lines>,
) {
    let (f, turned) = (frame.upright(MARGIN_PT * pt), frame.turned());
    let scale = m.map_or(1.0, |m| m.scale);
    let at = |p: P| m.map_or(turned.at(p), |m| m.at(turned.at(p)));
    let c = corners(f);
    let top = [(f[0] + f[2]) / 2.0, f[1]];
    // The knob keeps its distance on the screen.
    let knob = at([top[0], top[1] - KNOB_PT * pt / scale]);
    let shown = c.map(at);
    let faint = |[r, g, b, a]: [u8; 4]| [r, g, b, (f64::from(a) * grown) as u8];
    faces.push(Face {
        corners: shown,
        color: faint(FACE),
    });
    let around = shown.iter().chain([&shown[0]]).copied().collect();
    lines.push(Lines {
        runs: vec![around, vec![at(top), knob]],
        width: LINE_PT * pt,
        color: faint(COLOR),
    });
    let dots: Vec<P> = shown.into_iter().chain([knob]).collect();
    lines.extend(round_dots(&dots, pt * grown.max(0.05), LIGHT));
}

/// Blue rings around light dots.
fn round_dots(at: &[P], pt: f64, inside: [u8; 4]) -> [Lines; 2] {
    let dot = |p: &P| vec![*p, [p[0] + pt * 0.01, p[1]]];
    let runs: Vec<Vec<P>> = at.iter().map(dot).collect();
    [(2.0 * HANDLE_PT, COLOR), (2.0 * HANDLE_PT - 3.5, inside)].map(|(width, color)| Lines {
        runs: runs.clone(),
        width: width * pt,
        color,
    })
}

/// A frame that says: here it is. It comes from a little farther outside.
pub fn glow(middle: P, half: P, angle: f64, pt: f64, there: f64, left: f64) -> (Face, Lines) {
    let room = (9.0 + 16.0 * (1.0 - there).powi(2)) * pt;
    let frame = Frame {
        middle,
        half,
        angle,
    };
    let turned = frame.turned();
    let corners = corners(frame.upright(room)).map(|p| turned.at(p));
    let shown = |a: f64| (a * there.min(left)) as u8;
    let around = corners.iter().chain([&corners[0]]).copied().collect();
    let face = Face {
        corners,
        color: [255, 190, 20, shown(52.0)],
    };
    let line = Lines {
        runs: vec![around],
        width: 2.5 * pt,
        color: [250, 170, 0, shown(255.0)],
    };
    (face, line)
}

/// Where something can be held. The first dot is full: that is what a press takes now.
pub fn dots(at: &[P], pt: f64) -> Vec<Lines> {
    let Some((now, others)) = at.split_first() else {
        return Vec::new();
    };
    let mut lines = round_dots(others, pt * 0.8, LIGHT).to_vec();
    lines.extend(round_dots(&[*now], pt, COLOR));
    lines.retain(|l| !l.runs.is_empty());
    lines
}

/// Around a text that can be bent, and where. `now`: what a press takes.
pub fn bends(edge: &[P], at: &[P], now: Option<usize>, pt: f64) -> Vec<Lines> {
    let around = edge.iter().chain(edge.first()).copied().collect();
    let mut lines = vec![Lines {
        runs: vec![around],
        width: pt,
        color: LIGHT,
    }];
    lines.extend(round_dots(at, pt * 0.8, LIGHT));
    if let Some(p) = now.and_then(|i| at.get(i)) {
        lines.extend(round_dots(&[*p], pt, COLOR));
    }
    lines.retain(|l| !l.runs.is_empty());
    lines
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
            keys: vec![1],
            angle: 0.0,
            frame: Some(Frame {
                middle: [200.0, 150.0],
                half: [100.0, 50.0],
                angle: 0.0,
            }),
            drag: Some(Drag::Grip { grip, from, to }),
            moved: true,
            ..Select::default()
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

    #[test]
    fn dashes_walk_along_a_way() {
        let way: Vec<P> = (0..=40).map(|i| [f64::from(i) * 2.5, 0.0]).collect();
        let long = |d: &[P]| far(d[0], d[d.len() - 1]);
        let still = dashes(&way, 0.0, [6.0, 4.0]);
        assert_eq!(still.len(), 10);
        for (i, d) in still.iter().enumerate() {
            assert!((d[0][0] - i as f64 * 10.0).abs() < 1e-6, "{d:?}");
            assert!((long(d) - 6.0).abs() < 1e-6, "{d:?}");
        }
        // A little later all of them are a little farther.
        let later = dashes(&way, 3.0, [6.0, 4.0]);
        assert!((later[0][0][0] - 3.0).abs() < 1e-6, "{:?}", later[0]);
        assert!((later[1][0][0] - 13.0).abs() < 1e-6);
        // One round later it looks the same, and in between something is always shown.
        assert_eq!(dashes(&way, 10.0, [6.0, 4.0]).len(), 10);
        for k in 0..100 {
            let all = dashes(&way, f64::from(k) * 0.1, [6.0, 4.0]);
            let sum: f64 = all.iter().map(|d| long(d)).sum();
            assert!((54.0..=66.0).contains(&sum), "{k}: {sum}");
            assert!(all.iter().all(|d| d.len() > 1 && long(d) < 6.0 + 1e-6));
        }
    }

    #[test]
    fn the_line_that_chooses_is_smooth() {
        // A circle by a trembling hand, in whole pixels.
        let mut l = Lasso::new([100.0, 0.0], 0.5);
        for i in 1..=300 {
            let a = f64::from(i) / 300.0 * std::f64::consts::TAU;
            let r = 100.0 + if i % 2 == 0 { 0.4 } else { -0.4 };
            l.push([a.cos() * r, a.sin() * r].map(|v| (v * 2.0).round() / 2.0));
        }
        let way = l.way();
        let bend = |w: &[P]| {
            let (a, b) = (sub(w[1], w[0]), sub(w[2], w[1]));
            (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b)).abs()
        };
        let inner = &way[20..way.len() - 40];
        let most = inner.windows(3).map(bend).fold(0.0, f64::max);
        assert!(most < 0.12, "{most}");
        assert!(
            inner
                .iter()
                .all(|p| (far(*p, [0.0; 2]) - 100.0).abs() < 2.0)
        );
    }
}
