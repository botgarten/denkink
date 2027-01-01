//! What changes a drawing, and who did it. Every change is a `Step` of one participant, and each of them has
//! a list of their own to take steps back.
//!
//! A stroke has four parts that change on their own: whether it is there, where it belongs, how it looks and
//! its shape. Each part has a `Stamp`, which says who set it and when. Taking back a step brings back the
//! parts as they were, with their old stamps. If a part has another stamp by then than the step gave it,
//! somebody else has changed it since, and what they did stays.

use crate::doc::Doc;
use backend_capsule::Drawn;
use bench_core::{Id, Stroke, fast};
use std::collections::{HashMap, HashSet};

/// Of a key: the place in the order, without the layer.
pub const PLACE_BITS: u64 = (1 << 56) - 1;

/// `time` counts all changes since the drawing was opened. 0: it was like this before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    time: u32,
    who: u16,
}

/// Whether it is there.
pub const THERE: usize = 0;
/// Its place in the order, its layer and its group, and whether it is locked.
pub const ORDER: usize = 1;
/// Its color, its light and what is inside of it.
pub const LOOK: usize = 2;
/// Everything else.
pub const SHAPE: usize = 3;

type Stamps = [Stamp; 4];

/// What a step did to one stroke.
pub struct Piece {
    /// The stroke before and after. None: it was not there.
    pub was: [Option<Drawn>; 2],
    stamps: [Stamps; 2],
    /// One bit for each part that changed.
    parts: u8,
    /// Pieces with the same one are only taken back together: the letters of a text and the card that it is on,
    /// and what is left of a stroke that was cut.
    whole: Id,
}

impl Piece {
    fn new(was: [Option<Drawn>; 2]) -> Self {
        Self {
            was,
            stamps: [[Stamp::default(); 4]; 2],
            parts: 0,
            whole: Id::NONE,
        }
    }

    pub fn id(&self) -> Id {
        self.was.iter().flatten().next().map_or(Id::NONE, Drawn::id)
    }

    fn differs(&self) -> u8 {
        match &self.was {
            [Some(a), Some(b)] => differs(a, b),
            _ => 1 << THERE,
        }
    }
}

/// The parts of a stroke that are not the same.
pub fn differs(a: &Drawn, b: &Drawn) -> u8 {
    let (s, t) = (a.stroke(), b.stroke());
    let (e, f) = (s.extra(), t.extra());
    let same = std::ptr::eq(s, t);
    let order = (a.key ^ b.key) & PLACE_BITS == 0
        && (e.layer, e.group, e.locked) == (f.layer, f.group, f.locked);
    let look = (s.color, e.fill, e.glow) == (t.color, f.fill, f.glow);
    let line = || s.points == t.points && s.pressure == t.pressure && s.handles == t.handles;
    let kind = || (&e.text, &e.image, e.arrow, &e.card) == (&f.text, &f.image, f.arrow, &f.card);
    let shape = a.place == b.place
        && (same || (s.width, s.curve) == (t.width, t.curve) && line() && kind());
    u8::from(!order) << ORDER | u8::from(!look) << LOOK | u8::from(!shape) << SHAPE
}

/// `now` with some parts of `to`.
pub fn mixed(now: &Drawn, to: &Drawn, parts: u8) -> Drawn {
    let has = |part: usize| parts >> part & 1 != 0;
    let (t, f) = (to.stroke(), to.stroke().extra());
    let mut new = now.changed(|s| {
        if has(SHAPE) {
            *s = Stroke {
                color: s.color,
                extra: s.extra.take(),
                ..t.clone()
            };
        }
        if has(LOOK) {
            s.color = t.color;
        }
        s.set_extra(|e| {
            if has(ORDER) {
                (e.layer, e.group, e.locked) = (f.layer, f.group, f.locked);
            }
            if has(LOOK) {
                (e.fill, e.glow) = (f.fill, f.glow);
            }
            if has(SHAPE) {
                e.text.clone_from(&f.text);
                e.image.clone_from(&f.image);
                e.arrow = f.arrow;
                e.card.clone_from(&f.card);
            }
        });
    });
    if has(SHAPE) {
        new.place = to.place.clone();
    }
    if has(ORDER) {
        new.key = to.key;
    }
    new
}

/// What is done in many small steps that belong together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quick {
    /// Moved with the arrow keys.
    Nudge,
    /// Another color, while somebody turns the wheel.
    Ink,
}

impl Quick {
    /// After so many seconds it is something new. Looking at a color takes longer than pressing a key.
    fn pause(self) -> f64 {
        match self {
            Self::Nudge => 1.0,
            Self::Ink => 2.0,
        }
    }
}

/// One change of the drawing, which is taken back as a whole.
#[derive(Default)]
pub struct Step {
    pub pieces: Vec<Piece>,
    /// Of the frame around the strokes, before and after.
    pub angles: [f64; 2],
    /// The layers and places before and after, if they changed.
    pub docs: Option<Box<[Doc; 2]>>,
    /// What did it if several soon after each other are one step, and when, in seconds.
    pub quick: Option<(Quick, f64)>,
    pub table: Option<Moved>,
}

/// The table for agents has another place or size. It is not in the drawing, but what lies on it goes along.
#[derive(Clone, Copy)]
pub struct Moved {
    /// Before and after.
    pub areas: [[f64; 4]; 2],
    /// With what lies on it.
    pub along: bool,
}

impl Step {
    /// Notes that `after` came in the place of `before`. What the step has changed already counts once.
    pub fn add(&mut self, before: Vec<Drawn>, after: Vec<Drawn>) {
        // Mostly the same strokes are changed, one by one.
        let same = |(a, b): (&Drawn, &Drawn)| a.id() == b.id();
        if self.pieces.is_empty()
            && before.len() == after.len()
            && before.iter().zip(&after).all(same)
        {
            let both = before.into_iter().zip(after);
            self.pieces = both.map(|(a, b)| Piece::new([Some(a), Some(b)])).collect();
            return;
        }
        let ids = self.pieces.iter().enumerate();
        let mut at: HashMap<Id, usize> = ids.map(|(i, p)| (p.id(), i)).collect();
        for d in before {
            match at.get(&d.id()) {
                Some(&i) => self.pieces[i].was[1] = None,
                None => {
                    at.insert(d.id(), self.pieces.len());
                    self.pieces.push(Piece::new([Some(d), None]));
                }
            }
        }
        for d in after {
            match at.get(&d.id()) {
                Some(&i) => self.pieces[i].was[1] = Some(d),
                None => self.pieces.push(Piece::new([None, Some(d)])),
            }
        }
        // It came and went within the step.
        self.pieces.retain(|p| p.was.iter().any(Option::is_some));
    }

    /// The strokes before (0) or after (1).
    pub fn strokes(&self, i: usize) -> impl Iterator<Item = &Drawn> {
        self.pieces.iter().filter_map(move |p| p.was[i].as_ref())
    }

    /// Some strokes are what is left of others. `of` has the old one for each new one.
    pub fn cut(&mut self, of: &HashMap<Id, Id>) {
        for p in &mut self.pieces {
            p.whole = of.get(&p.id()).copied().unwrap_or_default();
        }
    }

    /// Whether it changed layers. Otherwise, if there are `docs`, it was about places.
    pub fn about_layers(&self) -> bool {
        let differ = |d: &[Doc; 2]| d[0].marks == d[1].marks;
        self.docs.as_deref().is_some_and(differ)
    }
}

/// What a step that is taken back, or done again, does now.
#[derive(Default)]
pub struct Turn {
    pub old: Vec<Drawn>,
    pub new: Vec<Drawn>,
}

/// The steps of everybody, and who set what.
#[derive(Default)]
pub struct History {
    /// For each participant what they did (0), and what they took back (1).
    lists: Vec<[Vec<Step>; 2]>,
    /// Only of strokes that were changed since the drawing was opened.
    stamps: fast::Map<Id, Stamps>,
    time: u32,
    /// Who has done something since the drawing was opened.
    authors: HashSet<u16>,
}

impl History {
    /// What `who` did (0) or took back (1), the last one last.
    pub fn of(&self, who: u16, i: usize) -> &[Step] {
        self.lists.get(usize::from(who)).map_or(&[], |l| &l[i])
    }

    fn lists(&mut self, who: u16) -> &mut [Vec<Step>; 2] {
        let at = usize::from(who);
        if self.lists.len() <= at {
            self.lists.resize_with(at + 1, Default::default);
        }
        &mut self.lists[at]
    }

    /// Nobody has done anything that can be taken back.
    pub fn is_empty(&self) -> bool {
        self.lists.iter().all(|l| l[0].is_empty())
    }

    pub fn pop(&mut self, who: u16, i: usize) -> Option<Step> {
        self.lists(who)[i].pop()
    }

    pub fn push(&mut self, who: u16, i: usize, step: Step) {
        self.lists(who)[i].push(step);
    }

    fn stamps(&self, id: Id) -> Stamps {
        self.stamps.get(&id).copied().unwrap_or_default()
    }

    /// `who` has done something new. True if they had taken back something, which cannot come back now.
    pub fn note(&mut self, who: u16, mut step: Step) -> bool {
        self.stamp(who, &mut step.pieces);
        self.authors.insert(who);
        let [done, undone] = self.lists(who);
        done.push(step);
        let some = !undone.is_empty();
        undone.clear();
        some
    }

    fn stamp(&mut self, who: u16, pieces: &mut [Piece]) {
        self.time += 1;
        let now = Stamp {
            time: self.time,
            who,
        };
        self.stamps.reserve(pieces.len());
        for p in pieces {
            p.parts = p.differs();
            let old = self.stamps(p.id());
            let new = if p.was[0].is_none() {
                [now; 4]
            } else {
                let part = |i: usize| if p.parts >> i & 1 != 0 { now } else { old[i] };
                [0, 1, 2, 3].map(part)
            };
            p.stamps = [old, new];
            if p.whole.is_none() {
                let text = |d: &&Drawn| {
                    let e = d.stroke().extra();
                    e.text.is_some() || e.card.is_some()
                };
                let text = p.was.iter().flatten().find(text);
                p.whole = text.map_or(p.id(), |d| d.stroke().extra().group);
            }
            if new != old {
                self.stamps.insert(p.id(), new);
            }
        }
    }

    /// The last step of `who` goes on with more strokes. False if there is none.
    pub fn go_on(&mut self, who: u16, new: Vec<Drawn>) -> bool {
        let Some(mut last) = self.pop(who, 0) else {
            return false;
        };
        let mut more = Step::default();
        more.add(Vec::new(), new);
        self.stamp(who, &mut more.pieces);
        last.pieces.append(&mut more.pieces);
        self.push(who, 0, last);
        true
    }

    /// Makes one step of the last one and the one before, if both were done the same quick way and nobody has
    /// changed the strokes in between.
    pub fn join_quick(&mut self, who: u16, what: Quick, now: f64) {
        let [done, _] = self.lists(who);
        let Some(mut last) = done.pop() else { return };
        last.quick = Some((what, now));
        let fits = |s: &&mut Step| {
            let same = |(a, b): (&Piece, &Piece)| a.id() == b.id() && a.stamps[1] == b.stamps[0];
            s.quick
                .is_some_and(|(q, t)| q == what && now - t < what.pause())
                && s.pieces.len() == last.pieces.len()
                && s.pieces.iter().zip(&last.pieces).all(same)
        };
        let Some(s) = done.last_mut().filter(fits) else {
            return done.push(last);
        };
        s.quick = last.quick;
        for (a, b) in s.pieces.iter_mut().zip(last.pieces) {
            let [_, after] = b.was;
            (a.was[1], a.stamps[1]) = (after, b.stamps[1]);
            a.parts |= b.parts;
        }
    }

    /// Leads to what was before a step (`to` is 0) or after it (1). `now`: its strokes as they are there, one for
    /// each piece. What somebody else has changed since is left out. So is what `may` says no to.
    /// None if that is all of it.
    pub fn turn(
        &mut self,
        step: &Step,
        to: usize,
        now: Vec<Option<Drawn>>,
        may: impl Fn(&Piece) -> bool,
    ) -> Option<Turn> {
        let from = 1 - to;
        let stamps: Vec<Stamps> = step.pieces.iter().map(|p| self.stamps(p.id())).collect();
        let all = || step.pieces.iter().zip(&stamps);
        let free = |p: &Piece, is: &Stamps, there: bool| {
            let left = &p.stamps[from];
            may(p)
                && match (&p.was[from], &p.was[to]) {
                    // With it would go whatever others have changed about it.
                    (_, None) => there && is == left,
                    (None, _) => !there && is[THERE] == left[THERE],
                    _ => there && (0..4).all(|i| p.parts >> i & 1 == 0 || is[i] == left[i]),
                }
        };
        let taken = all()
            .zip(&now)
            .filter(|((p, is), d)| !free(p, is, d.is_some()));
        let taken: HashSet<Id> = taken.map(|((p, _), _)| p.whole).collect();
        let mut turn = Turn::default();
        let mut some = false;
        for ((p, is), old) in all().zip(now) {
            if taken.contains(&p.whole) {
                continue;
            }
            some = true;
            let mut then = p.stamps[to];
            turn.new.extend(match (&p.was[to], &old) {
                (Some(d), Some(old)) if *is != p.stamps[from] => {
                    let part = |i: usize| {
                        if p.parts >> i & 1 != 0 {
                            then[i]
                        } else {
                            is[i]
                        }
                    };
                    then = [0, 1, 2, 3].map(part);
                    Some(mixed(old, d, p.parts))
                }
                (d, _) => d.clone(),
            });
            turn.old.extend(old);
            if then != *is {
                self.stamps.insert(p.id(), then);
            }
        }
        some.then_some(turn)
    }

    /// `who` has changed a part of a stroke along with an undo, without that being a step.
    pub fn touched(&mut self, who: u16, id: Id, part: usize) {
        self.time += 1;
        let time = self.time;
        self.stamps.entry(id).or_default()[part] = Stamp { time, who };
    }

    /// Something has become smaller together with all around it. That is no change of anybody, so what is remembered
    /// becomes smaller as well. `f` gives None for what stays.
    pub fn follow(&mut self, f: impl Fn(&Drawn) -> Option<Drawn>) {
        let steps = self.lists.iter_mut().flatten().flatten();
        for d in steps.flat_map(|s| &mut s.pieces).flat_map(|p| &mut p.was) {
            if let Some(new) = d.as_ref().and_then(&f) {
                *d = Some(new);
            }
        }
    }

    /// More than one has changed something.
    pub fn is_shared(&self) -> bool {
        self.authors.len() > 1
    }
}
