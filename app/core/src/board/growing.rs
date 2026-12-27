//! Strokes that somebody is still drawing, for all others who look. They come with the word of where one points,
//! which may get lost: so every packet tells the last points again, and from time to time some of the older ones.
//!
//! Such a stroke has the id that it will have once it is finished. It is not a part of the drawing: it is not
//! saved, cannot be chosen or taken back, and goes as soon as the finished one with this id is there. If that never
//! comes, it goes on its own.

use super::hands::{Held, growth};
use super::{Board, MAX_POINTS, P};
use crate::merge::{Reader, put};
use anyhow::ensure;
use backend_capsule::{Drawn, Growth, TileRenderer};
use bench_core::{Id, Stroke, deep::Place};
use std::borrow::Cow;
use std::ops::Range;

/// Seconds until something is told again although nothing has changed, and until one who tells nothing any more has
/// stopped.
const AGAIN: f64 = 0.5;
pub(super) const SILENT: f64 = 5.0;
/// That one was given up is told so many times.
const TIMES: u8 = 3;
/// Packets at once at most.
const BURST: usize = 8;
/// Every so many times, some older points are told as well.
const LOOK_BACK: u32 = 3;
/// Seconds: how fast a line follows what came, and how long it stays until the finished one can be seen.
const FOLLOW: f64 = 0.05;
const STAYS: f64 = 1.0;
/// So many of one person at a time: the finished ones may be on their way.
const MOST: usize = 4;
/// Nothing is farther away in any world, or larger.
const FAR: f32 = (1 << 20) as f32;

const PART: u8 = 1;
const GONE: u8 = 2;

const CURVE: u8 = 1;
const GLOW: u8 = 2;
const PRESSURE: u8 = 4;
const HANDLES: u8 = 8;
const LAYER: u8 = 16;
/// A shape or an arrow. It is there at once.
const WHOLE: u8 = 32;

/// What the others know of the stroke that is being drawn here.
#[derive(Default)]
pub(super) struct Making {
    /// Only if somebody was told of it.
    pub id: Option<Id>,
    /// They have so many of its first points as they are.
    pub same: usize,
    /// Counts up when it becomes another one altogether.
    round: u8,
    /// Counts all packets.
    count: u32,
    /// Where the next look at older points begins.
    back: usize,
    /// The points of a shape when it was told last.
    shape: Vec<[f32; 2]>,
    told: f64,
    /// Those that were given up, and how many times that is still told.
    gone: Vec<(Id, u8)>,
}

impl Making {
    /// It became a neat shape.
    pub fn becomes_another(&mut self) {
        self.round = self.round.wrapping_add(1);
        (self.same, self.back) = (0, 0);
        self.shape.clear();
    }

    /// It is a part of the drawing now, and comes to the others as all changes do.
    pub fn is_done(&mut self) {
        self.id = None;
        self.becomes_another();
    }

    /// It was given up.
    pub fn ends(&mut self) {
        self.gone.extend(self.id.take().map(|i| (i, TIMES)));
        self.becomes_another();
    }
}

/// What comes with a pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Tail {
    Part(Box<Part>),
    /// It was given up.
    Gone(u32),
    /// Something that is held.
    Held(Held),
}

/// Some points of a stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The number in its id.
    n: u32,
    count: u32,
    round: u8,
    whole: bool,
    /// Who made its layer, and the number in the id of that.
    layer: Option<(u64, u32)>,
    /// So many points it has.
    total: usize,
    /// The first one that is in `stroke`.
    from: usize,
    stroke: Stroke,
}

impl Part {
    /// These points of a stroke that is there already, and only looks different.
    pub(super) fn of(s: &Stroke, n: u32, count: u32, part: Range<usize>) -> Self {
        let mut stroke = Stroke {
            points: s.points[part.clone()].to_vec(),
            pressure: s.pressure.get(part.clone()).unwrap_or(&[]).to_vec(),
            handles: s.handles.get(part.clone()).unwrap_or(&[]).to_vec(),
            width: s.width,
            color: s.color,
            curve: s.curve,
            id: Id::NONE,
            extra: None,
        };
        stroke.set_extra(|e| e.glow = s.extra().glow);
        Self {
            n,
            count,
            round: 0,
            whole: true,
            layer: None,
            total: s.points.len(),
            from: part.start,
            stroke,
        }
    }

    /// So many points of this stroke fit into so many bytes.
    pub(super) fn points_in(s: &Stroke, room: usize) -> usize {
        let size = |on: bool, n: usize| if on { n } else { 0 };
        let each = 8 + size(!s.pressure.is_empty(), 1) + size(!s.handles.is_empty(), 16);
        room.saturating_sub(64) / each
    }

    pub(super) fn number(&self) -> u32 {
        self.n
    }

    /// After the byte that says what comes.
    pub(super) fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        let s = &self.stroke;
        put(&mut b, self.n.into());
        b.extend(self.count.to_le_bytes());
        let flag = |on: bool, f: u8| if on { f } else { 0 };
        b.push(self.round);
        b.push(
            flag(s.curve, CURVE)
                | flag(s.extra().glow, GLOW)
                | flag(!s.pressure.is_empty(), PRESSURE)
                | flag(!s.handles.is_empty(), HANDLES)
                | flag(self.layer.is_some(), LAYER)
                | flag(self.whole, WHOLE),
        );
        if let Some((number, n)) = self.layer {
            b.extend(number.to_le_bytes());
            put(&mut b, n.into());
        }
        b.extend(s.color);
        b.extend(s.width.to_le_bytes());
        [self.total, self.from, s.points.len()]
            .iter()
            .for_each(|v| put(&mut b, *v as u64));
        let floats = s.points.iter().flatten().chain(s.handles.iter().flatten());
        floats.for_each(|v| b.extend(v.to_le_bytes()));
        b.extend(s.pressure.iter().map(|v| (v * 255.0).round() as u8));
        b
    }

    pub(super) fn decode(r: &mut Reader) -> anyhow::Result<Self> {
        let n = u32::try_from(r.whole()?)?;
        let count = u32::from_le_bytes(r.array()?);
        let [round, flags] = r.array()?;
        let has = |f: u8| flags & f != 0;
        let layer = if has(LAYER) {
            let number = u64::from_le_bytes(r.array()?);
            Some((number, u32::try_from(r.whole()?)?))
        } else {
            None
        };
        let color = r.array()?;
        let width = f32::from_le_bytes(r.array()?);
        ensure!(width > 0.0 && width < FAR, "a line of no width");
        let mut size = || anyhow::Ok(usize::try_from(r.whole()?)?);
        let (total, from, many) = (size()?, size()?, size()?);
        let fits = many > 0 && total <= MAX_POINTS && from <= total && many <= total - from;
        ensure!(fits, "points that cannot be");
        let float = |r: &mut Reader| {
            let v = f32::from_le_bytes(r.array()?);
            ensure!(v.abs() < FAR, "a point is out of reach");
            Ok(v)
        };
        // Whoever claims more than there is gets an error, before there is room for it.
        ensure!(r.0.len() >= many * 8, "points are missing");
        let mut stroke = Stroke {
            points: Vec::with_capacity(many),
            width,
            color,
            pressure: Vec::new(),
            curve: has(CURVE),
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        for _ in 0..many {
            stroke.points.push([float(r)?, float(r)?]);
        }
        if has(HANDLES) {
            for _ in 0..many {
                stroke
                    .handles
                    .push([float(r)?, float(r)?, float(r)?, float(r)?]);
            }
        }
        if has(PRESSURE) {
            let all = r.bytes(many)?.iter();
            stroke.pressure = all.map(|v| f32::from(*v) / 255.0).collect();
        }
        stroke.set_extra(|e| e.glow = has(GLOW));
        Ok(Self {
            n,
            count,
            round,
            whole: has(WHOLE),
            layer,
            total,
            from,
            stroke,
        })
    }
}

impl Tail {
    /// None: only a pointer, or something that a later version tells.
    pub fn read(r: &mut Reader) -> anyhow::Result<Option<Self>> {
        if r.0.is_empty() {
            return Ok(None);
        }
        Ok(match r.array()? {
            [PART] => Some(Self::Part(Box::new(Part::decode(r)?))),
            [GONE] => Some(Self::Gone(u32::try_from(r.whole()?)?)),
            [kind] => Held::read(kind, r)?.map(Self::Held),
        })
    }
}

/// A stroke that somebody else is drawing.
pub(super) struct Grows {
    pub id: Id,
    place: Place,
    layer: Option<Id>,
    whole: bool,
    round: u8,
    count: u32,
    /// What is known of it. What did not come yet, between two points that did, is a straight line.
    all: Stroke,
    /// Before this one, nothing came yet.
    first: usize,
    /// So many of the points of `shown`, counted from `first`, are still right.
    same: usize,
    /// So many of them can be seen, and that much is given to the renderer.
    length: f64,
    shown: Stroke,
    /// When something came last, and when it was seen last.
    heard: f64,
    at: f64,
    /// Since when the finished one is there.
    landed: Option<f64>,
    /// It was in view, so nobody has to be told that it is new.
    pub watched: bool,
    /// So many points it has.
    total: usize,
    /// It takes the place of a stroke that is there, and still glides from how that looks to what is told.
    instead: bool,
    glides: bool,
    /// As it is in the drawing.
    home: Option<Drawn>,
}

/// `n` steps from `a` to `b`, without both of them.
fn between<const N: usize>(a: [f32; N], b: [f32; N], n: usize) -> impl Iterator<Item = [f32; N]> {
    (1..=n).map(move |i| {
        let t = i as f32 / (n + 1) as f32;
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
    })
}

/// Puts `new` at `from`, and a straight way where something is missing. `first`: nothing before that is known.
fn lay<const N: usize>(all: &mut Vec<[f32; N]>, new: &[[f32; N]], from: usize, first: usize) {
    let (Some(&a), Some(&b)) = (new.first(), new.last()) else {
        return;
    };
    let end = from + new.len();
    if all.is_empty() {
        all.resize(from, a);
    } else if all.len() < from {
        let (last, n) = (all[all.len() - 1], from - all.len());
        all.extend(between(last, a, n));
    }
    if end < first && first < all.len() {
        let to = all[first];
        for (v, p) in all[end..first].iter_mut().zip(between(b, to, first - end)) {
            *v = p;
        }
    }
    if all.len() < end {
        all.resize(end, b);
    }
    all[from..end].copy_from_slice(new);
}

impl Grows {
    fn new(id: Id, layer: Option<Id>, place: &Place, p: &Part, now: f64) -> Self {
        let empty = Stroke {
            points: Vec::new(),
            pressure: Vec::new(),
            handles: Vec::new(),
            ..p.stroke.clone()
        };
        Self {
            id,
            place: place.clone(),
            layer,
            whole: p.whole,
            round: p.round,
            count: 0,
            all: empty.clone(),
            first: 0,
            same: 0,
            length: 1.0,
            shown: empty,
            heard: now,
            at: now,
            landed: None,
            watched: false,
            total: p.total,
            glides: false,
            instead: false,
            home: None,
        }
    }

    /// One that looks different while somebody holds it. `base`: as it is here.
    pub(super) fn instead(id: Id, place: &Place, p: &Part, base: Option<Drawn>, now: f64) -> Self {
        let mut g = Self::new(id, None, place, p, now);
        let s = &p.stroke;
        let alike = |d: &Drawn| {
            let o = d.stroke();
            let same = |a: bool, b: bool| a == b;
            d.place == *place
                && o.points.len() == p.total
                && same(o.pressure.is_empty(), s.pressure.is_empty())
                && same(o.handles.is_empty(), s.handles.is_empty())
        };
        g.home = base;
        if let Some(d) = g.home.as_ref().filter(|d| alike(d)) {
            g.all = Stroke {
                points: d.stroke().points.clone(),
                pressure: d.stroke().pressure.clone(),
                handles: d.stroke().handles.clone(),
                ..g.all
            };
            g.shown.clone_from(&g.all);
        }
        (g.glides, g.instead) = (true, true);
        g
    }

    /// Something of every part of it has come.
    pub(super) fn is_whole(&self) -> bool {
        self.first == 0 && self.all.points.len() == self.total
    }

    pub(super) fn place(&self) -> &Place {
        &self.place
    }

    pub(super) fn shown(&self) -> &Stroke {
        &self.shown
    }

    /// Nothing has come of it. False: it was never in the drawing here.
    pub(super) fn goes_home(&mut self) -> bool {
        let Some(d) = &self.home else { return false };
        if self.place != d.place {
            self.place = d.place.clone();
            self.shown = d.stroke().clone();
        }
        self.all = d.stroke().clone();
        self.total = self.all.points.len();
        self.first = 0;
        self.glides = true;
        true
    }

    /// It is where it was told to be.
    pub(super) fn arrives(&mut self) {
        self.shown.clone_from(&self.all);
        self.glides = false;
        self.same = 0;
    }

    /// Lets all points glide to where they were told to be. Returns as `grow`.
    pub(super) fn follow(&mut self, now: f64, long: f64) -> usize {
        let step = (now - self.at).clamp(0.0, 0.1);
        self.at = now;
        let (all, s) = (&self.all, &mut self.shown);
        let n = all.points.len();
        if s.points.len() != n || s.handles.len() != all.handles.len() {
            s.clone_from(all);
            self.glides = false;
            return 0;
        }
        if !self.glides {
            return n;
        }
        let part = 1.0 - (-step / long).exp() as f32;
        let mut far = 0f32;
        let points = s.points.iter_mut().flatten();
        let handles = s.handles.iter_mut().flatten();
        let to = all.points.iter().flatten();
        let to = to.chain(all.handles.iter().flatten());
        for (a, b) in points.chain(handles).zip(to) {
            far = far.max((*a - b).abs());
            *a += (b - *a) * part;
        }
        s.pressure.clone_from(&all.pressure);
        if far < all.width * 0.02 {
            s.clone_from(all);
            self.glides = false;
        }
        0
    }

    pub(super) fn take(&mut self, place: &Place, p: Part, now: f64) {
        self.heard = now;
        // One that was overtaken tells something old. What it had comes again.
        if self.count >= p.count || self.landed.is_some() {
            return;
        }
        self.count = p.count;
        self.total = p.total;
        self.glides = self.instead;
        let s = p.stroke;
        let same_kind = self.place == *place
            && self.all.pressure.is_empty() == s.pressure.is_empty()
            && self.all.handles.is_empty() == s.handles.is_empty();
        if self.round != p.round || !same_kind && !self.all.points.is_empty() {
            self.all.points.clear();
        }
        if self.all.points.is_empty() {
            (self.place, self.round, self.whole) = (place.clone(), p.round, p.whole);
            (self.first, self.same) = (p.from, 0);
            self.all = Stroke {
                points: Vec::new(),
                pressure: Vec::new(),
                handles: Vec::new(),
                ..s.clone()
            };
        }
        let all = &mut self.all;
        all.points.truncate(p.total);
        self.first = self.first.min(all.points.len());
        let there = all.points.len();
        // The first one that is not the same any more.
        let old = all.points.get(p.from..).unwrap_or(&[]);
        let differs = old.iter().zip(&s.points).position(|(a, b)| a != b);
        let mut changed = differs.map_or(there, |i| p.from + i);
        let end = p.from + s.points.len();
        if p.from < self.first {
            changed = 0;
        }
        lay(&mut all.points, &s.points, p.from, self.first);
        if !s.handles.is_empty() {
            all.handles.truncate(there);
            lay(&mut all.handles, &s.handles, p.from, self.first);
        }
        if !s.pressure.is_empty() {
            all.pressure.truncate(there);
            let single = |v: &f32| [*v];
            let mut widths: Vec<[f32; 1]> = all.pressure.iter().map(single).collect();
            let new: Vec<[f32; 1]> = s.pressure.iter().map(single).collect();
            lay(&mut widths, &new, p.from, self.first);
            all.pressure = widths.into_iter().map(|[v]| v).collect();
        }
        debug_assert!(all.points.len() >= end);
        if p.from < self.first {
            // What was seen stays seen.
            self.length += (self.first - p.from) as f64;
            (self.first, self.same) = (p.from, 0);
        } else {
            self.same = self.same.min(changed.saturating_sub(self.first));
        }
    }

    fn known(&self) -> usize {
        self.all.points.len() - self.first
    }

    /// The next frame looks different.
    pub fn moves(&self) -> bool {
        let grows = !self.instead && self.length < self.known() as f64;
        self.landed.is_some() || self.glides || grows
    }

    /// So many seconds until nobody believes in it any more.
    pub fn left(&self, now: f64) -> f64 {
        self.heard + SILENT - now
    }

    /// Where the pen is, if it can be told by the line. `told`: when somebody was heard last.
    pub fn tip(&self, told: f64) -> Option<(&Place, P)> {
        let follows = !self.whole && self.landed.is_none() && told - self.heard < 0.1;
        let at = self.shown.points.last().filter(|_| follows)?;
        Some((&self.place, at.map(f64::from)))
    }

    /// Lets it grow, and returns how many points are as they were.
    fn grow(&mut self, now: f64) -> usize {
        let step = (now - self.at).clamp(0.0, 0.1);
        self.at = now;
        let known = self.known() as f64;
        let behind = known - self.length;
        self.length += behind * (1.0 - (-step / FOLLOW).exp());
        if self.whole || behind < 0.5 {
            self.length = known;
        }
        let n = (self.length.ceil() as usize).clamp(1, self.known());
        let same = self.same.min(n);
        let (all, s) = (&self.all, &mut self.shown);
        (s.color, s.width, s.curve) = (all.color, all.width, all.curve);
        s.extra.clone_from(&all.extra);
        let part = self.first + same..self.first + n;
        s.points.truncate(same);
        s.points.extend(&all.points[part.clone()]);
        s.pressure.truncate(same);
        s.pressure
            .extend(all.pressure.get(part.clone()).unwrap_or(&[]));
        s.handles.truncate(same);
        s.handles.extend(all.handles.get(part).unwrap_or(&[]));
        if let [p] = s.points[..] {
            // A dot, as in `Board::show_live`.
            s.points.push([p[0] + s.width * 0.01, p[1]]);
            s.pressure.extend(s.pressure.first().copied());
            s.handles.extend(s.handles.first().copied());
            self.same = 0;
            return 0;
        }
        self.same = n;
        same
    }
}

impl Board {
    // --- The one who draws ---

    /// Others know of a stroke that is being drawn here, or was a moment ago.
    pub fn is_making(&self) -> bool {
        self.making.id.is_some() || !self.making.gone.is_empty()
    }

    /// What the others do not know yet of the stroke that is being drawn here. Each goes with one pointer, and is not
    /// larger than `room`.
    pub fn tell_making(&mut self, room: usize) -> Vec<Vec<u8>> {
        let arrow = self.arrow.as_ref().map(|a| a.shown);
        let drawn = self.live.is_some() || arrow.is_some();
        if !drawn && self.making.id.is_some() {
            self.making.ends();
        }
        let mut out = Vec::new();
        self.making.gone.retain_mut(|(id, left)| {
            let mut b = vec![GONE];
            put(&mut b, id.n.into());
            out.push(b);
            *left -= 1;
            *left > 0
        });
        // A tap with this tool is no arrow.
        let tapped = |e| self.making.id.is_none() && !self.is_long(e);
        if !drawn || arrow.is_some_and(tapped) {
            return out;
        }
        let id = match self.making.id {
            Some(id) => id,
            None => self.doc.new_id(),
        };
        let mut m = std::mem::take(&mut self.making);
        m.id = Some(id);
        let s = match (arrow, &self.live) {
            (Some(ends), _) => {
                // As a line with gaps, which every version can show.
                let s = self.arrow_stroke(ends);
                Cow::Owned(if s.is_dashed() { s.with_gaps() } else { s })
            }
            (_, Some(s)) => Cow::Borrowed(s),
            _ => unreachable!("something is drawn"),
        };
        let whole = arrow.is_some() || self.shaped.is_some() || self.morph.is_some();
        let active = self.doc.active;
        let people = &self.doc.people;
        let layer = (active.is_some()).then(|| (people[usize::from(active.who)].number, active.n));
        let per = Part::points_in(&s, room);
        let total = s.points.len();
        let again = self.now - m.told >= AGAIN;
        if whole && (m.shape != s.points || again) {
            m.same = 0;
            m.shape.clone_from(&s.points);
        }
        m.same = m.same.min(total);
        if per == 0 || m.same == total && !again {
            self.making = m;
            return out;
        }
        m.told = self.now;
        let looks_back = total > per && (m.count.is_multiple_of(LOOK_BACK) || again);
        let mut tell = |from: usize| {
            m.count += 1;
            let part = from..(from + per).min(total);
            let part = Part {
                round: m.round,
                whole,
                layer,
                ..Part::of(&s, id.n, m.count, part)
            };
            out.push([&[PART], &part.encode()[..]].concat());
        };
        // As much of what they know as there is room for: something of it may have been lost.
        let mut from = m.same.min(total.saturating_sub(per));
        for _ in 0..BURST {
            tell(from);
            from += per;
            if from >= total {
                break;
            }
        }
        if looks_back {
            m.back = if m.back >= total { 0 } else { m.back };
            tell(m.back);
            m.back += per;
        }
        m.same = from.min(total);
        self.making = m;
        out
    }

    // --- Those who look ---

    /// Something of a stroke that `who` is drawing.
    pub fn grows(&mut self, who: u16, place: &Place, tail: Tail) {
        let now = self.now;
        let known = |n: u32| self.keys.contains_key(&Id { who, n });
        let part = match tail {
            Tail::Gone(n) => {
                if let Some(s) = self.others.all.iter_mut().find(|s| s.who == who) {
                    s.grows.retain(|g| g.id.n != n || g.landed.is_some());
                }
                self.others.moves = true;
                return;
            }
            Tail::Held(_) => return,
            // The finished one was faster.
            Tail::Part(p) if known(p.n) => return,
            Tail::Part(p) => *p,
        };
        let layer = part.layer.and_then(|(number, n)| {
            let who = self.doc.people.iter().position(|p| p.number == number)?;
            Some(Id { who: who as u16, n })
        });
        let Some(s) = self.others.all.iter_mut().find(|s| s.who == who) else {
            return;
        };
        let at = s.grows.iter().position(|g| g.id.n == part.n);
        let at = at.unwrap_or_else(|| {
            if s.grows.len() >= MOST {
                s.grows.remove(0);
            }
            let id = Id { who, n: part.n };
            s.grows.push(Grows::new(id, layer, place, &part, now));
            s.grows.len() - 1
        });
        s.grows[at].take(place, part, now);
        // The greeting on an empty paper makes room.
        self.blank = None;
        self.others.moves = true;
    }

    /// The finished stroke with this id is there. True if somebody has seen here how it was drawn.
    pub(super) fn has_grown(&mut self, id: Id) -> bool {
        let mut all = self.others.all.iter_mut().flat_map(|s| &mut s.grows);
        let Some(g) = all.find(|g| g.id == id) else {
            return false;
        };
        g.landed.get_or_insert(self.now);
        g.watched
    }

    /// Hands them to the renderer, in every frame.
    pub(super) fn show_growing(&mut self, r: &mut TileRenderer) {
        let held = self.show_holds(r);
        let now = self.now;
        let (doc, others) = (&self.doc, &mut self.others);
        let landed = |g: &Grows| g.landed.is_some();
        let any = others.all.iter().flat_map(|s| &s.grows).any(landed);
        // It stays until the finished one can be seen.
        let current = any && r.is_current();
        let mut all: Vec<Growth> = held.iter().map(growth).collect();
        for s in &mut others.all {
            s.grows.retain(|g| match g.landed {
                Some(t) => !current && now - t < STAYS,
                None => g.left(now) > 0.0,
            });
            for g in &mut s.grows {
                let unchanged = g.grow(now);
                let seen = g.layer.is_none_or(|l| doc.is_visible(l));
                if others.hidden || !seen {
                    continue;
                }
                all.push(Growth {
                    name: u64::from(g.id.who) << 32 | u64::from(g.id.n),
                    place: &g.place,
                    stroke: &g.shown,
                    unchanged,
                });
            }
        }
        r.draw_guests(&all);
    }

    /// The strokes that others are drawing, as they are seen here.
    #[cfg(any(test, feature = "trial"))]
    pub fn growing(&self) -> Vec<(Id, Stroke)> {
        let all = self.others.all.iter().flat_map(|s| &s.grows);
        all.map(|g| (g.id, g.shown.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crowd::Dice;

    fn line(n: usize, pressed: bool, handles: bool) -> Stroke {
        let at = |i: usize| [i as f32 * 3.0, (i as f32 * 0.1).sin() * 50.0];
        Stroke {
            points: (0..n).map(at).collect(),
            width: 3.0,
            color: [1, 2, 3, 200],
            pressure: match pressed {
                true => (0..n).map(|i| (i % 200) as f32 / 255.0).collect(),
                false => Vec::new(),
            },
            curve: true,
            handles: match handles {
                true => (0..n).map(|i| [i as f32; 4]).collect(),
                false => Vec::new(),
            },
            id: Id::NONE,
            extra: None,
        }
    }

    fn cut(s: &Stroke, count: u32, from: usize, many: usize) -> Part {
        let to = (from + many).min(s.points.len());
        Part {
            n: 9,
            count,
            round: 0,
            whole: false,
            layer: Some((77, 3)),
            total: s.points.len(),
            from,
            stroke: Stroke {
                points: s.points[from..to].to_vec(),
                pressure: s.pressure.get(from..to).unwrap_or(&[]).to_vec(),
                handles: s.handles.get(from..to).unwrap_or(&[]).to_vec(),
                ..s.clone()
            },
        }
    }

    #[test]
    fn a_part_is_read_as_it_was_told() {
        for (pressed, handles) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut p = cut(&line(90, pressed, handles), 5, 20, 30);
            p.stroke.set_extra(|e| e.glow = pressed);
            let b = [&[PART], &p.encode()[..]].concat();
            let read = Tail::read(&mut Reader(&b)).unwrap().unwrap();
            assert_eq!(read, Tail::Part(Box::new(p)));
            // What is cut off or damaged is an error or something else, but nothing worse.
            for n in 1..b.len() {
                assert!(Tail::read(&mut Reader(&b[..n])).is_err());
            }
            let mut d = Dice(7);
            let place = Place::root();
            for _ in 0..3000 {
                let mut b = b.clone();
                for _ in 0..=d.next(3) {
                    let i = d.next(b.len() as u64) as usize;
                    b[i] = d.next(256) as u8;
                }
                if let Ok(Some(Tail::Part(p))) = Tail::read(&mut Reader(&b)) {
                    let mut g = Grows::new(Id { who: 1, n: 9 }, None, &place, &p, 0.0);
                    g.take(&place, *p, 0.0);
                    g.grow(0.1);
                }
            }
        }
        assert_eq!(Tail::read(&mut Reader(&[])).unwrap(), None);
        // A later version may tell more.
        assert_eq!(Tail::read(&mut Reader(&[200, 1, 2])).unwrap(), None);
    }

    /// Whatever is lost or overtaken: once everything has come one time, all of it is right.
    #[test]
    fn what_is_lost_comes_again() {
        let place = Place::root();
        for seed in 1..200 {
            let mut d = Dice(seed * 0x9e37_79b9);
            let (pressed, handles) = (d.next(2) == 0, d.next(4) == 0);
            let mut count = 0;
            let mut g: Option<Grows> = None;
            let mut now = 0.0;
            let mut n = 1;
            let mut renderer: Vec<[f32; 2]> = Vec::new();
            let mut tell = |g: &mut Option<Grows>, s: &Stroke, from, now| {
                count += 1;
                let p = cut(s, count, from, 40);
                g.get_or_insert_with(|| Grows::new(Id { who: 1, n: 9 }, None, &place, &p, now))
                    .take(&place, p, now);
            };
            let mut look = |g: &mut Option<Grows>, now| {
                let Some(g) = g else { return };
                let same = g.grow(now);
                // What the renderer has not been told is really as it was.
                assert_eq!(renderer.get(..same), g.shown.points.get(..same));
                renderer.clone_from(&g.shown.points);
                let good = |v: &[f32; 2]| v.iter().all(|v| v.is_finite());
                assert!(g.shown.points.len() >= 2 && g.shown.points.iter().all(good));
                let many = g.shown.points.len();
                assert!(!pressed || g.shown.pressure.len() == many);
                assert!(!handles || g.shown.handles.len() == many);
            };
            let mut s = line(1, pressed, handles);
            for _ in 0..40 {
                now += 0.04;
                // The last points still change, and there may be fewer in the end.
                n = (n + d.next(60) as usize)
                    .saturating_sub(d.next(8) as usize)
                    .max(1);
                s = line(n, pressed, handles);
                let moved = d.next(5) as f32;
                for p in s.points.iter_mut().rev().take(3) {
                    p[1] += moved;
                }
                if d.next(3) > 0 {
                    let from = d.next(3) * d.next(n as u64) / 2;
                    tell(&mut g, &s, from.min(n as u64 - 1) as usize, now);
                }
                look(&mut g, now);
            }
            for from in (0..n).step_by(40) {
                tell(&mut g, &s, from, now);
                look(&mut g, now);
            }
            for _ in 0..200 {
                now += 0.01;
                look(&mut g, now);
            }
            let g = g.unwrap();
            let end = if n == 1 { 1 } else { g.shown.points.len() };
            assert_eq!(g.shown.points[..end], s.points, "seed {seed}");
            assert_eq!(g.shown.handles.get(..n), s.handles.get(..n));
            assert_eq!(g.shown.pressure.get(..n), s.pressure.get(..n));
            assert!(!g.moves());
        }
    }
}
