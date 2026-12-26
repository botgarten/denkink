//! What somebody holds in their hand, for all others who look: strokes that are moved, turned or made larger, the
//! arrows that follow them, and a single line that is bent.
//!
//! As with strokes that are being drawn, see `growing`, it comes with the word of where one points, and may get lost.
//! Of what is moved only the ids are told, and again and again how it moves. So a thousand strokes move as
//! smoothly as one. Nothing of it is in the drawing before it is let go: then the change comes as all others do, and
//! takes its place.

use super::growing::{Grows, Part, SILENT};
use super::{Board, P};
use crate::merge::{Reader, put, put_place};
use anyhow::ensure;
use backend_capsule::{Drawn, Growth, Motion, TileRenderer};
use bench_core::{Id, Stroke, deep::Place};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// Seconds until something is told again although nothing has changed.
const AGAIN: f64 = 0.5;
/// So long nobody hears that a hand is empty again. Mostly the change is there before that.
const LATER: f64 = 0.4;
const TIMES: u8 = 3;
/// Packets at once at most.
const BURST: usize = 8;
/// Seconds: how fast it follows, as with a pointer.
const FOLLOW: f64 = 0.07;
/// How long one waits for the rest of a change, and how long it stays until the change can be seen.
const REST: f64 = 0.3;
const STAYS: f64 = 1.0;
/// So late nothing comes any more.
const LATE: f64 = 0.6;
/// So many hands of one person at a time: what the one before did may be on its way.
const MOST: usize = 3;
/// Nobody holds more.
const MOST_IDS: usize = 200_000;
/// So many arrows are shown following.
const ARROWS: usize = 12;

const MOVES: u8 = 3;
const BENT: u8 = 4;
const EMPTY: u8 = 5;
const TOP: u8 = 6;

/// What the others know of what is held here.
#[derive(Default)]
pub(super) struct Hand {
    /// Counts up with each time that something is taken.
    n: u32,
    /// Something is held, and somebody was told.
    full: bool,
    /// Counts all packets.
    count: u32,
    ids: Vec<Id>,
    /// The first of them that is told next, and how many were told in all.
    from: usize,
    listed: usize,
    motion: Option<Motion>,
    /// Those that look different, with the points and handles that were told.
    bent: HashMap<Id, Stroke>,
    /// Where one goes on to tell all of a stroke once more.
    back: usize,
    told: f64,
    /// It is empty again: which one it was, how many times that is still told, and since when.
    empty: Option<(u32, u8, f64)>,
    /// The table that is moved or made larger: where it was told to be, how many times that is still told once it is
    /// let go, and when it was told.
    top: Option<([f64; 4], u8, f64)>,
}

/// What comes with a pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    Moves(Box<Moves>),
    Bent(Box<Bent>),
    Empty(u32),
    /// Where the table lies, which has its own place.
    Top {
        count: u32,
        area: [f64; 4],
    },
}

/// The table of somebody else while it is moved, or shortly after that.
pub(super) struct Top {
    who: u16,
    count: u32,
    to: [f64; 4],
    pub at: [f64; 4],
    heard: f64,
    seen: f64,
}

impl Top {
    pub fn goes_to(&mut self, area: [f64; 4]) {
        self.to = area;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moves {
    hand: u32,
    count: u32,
    motion: Motion,
    /// So many there are, and which of them are here. An id is told by the number of who made it.
    total: usize,
    from: usize,
    ids: Vec<(u64, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bent {
    hand: u32,
    /// Who has made the stroke. The rest of its id is in `part`.
    number: u64,
    place: Place,
    part: Part,
}

impl Moves {
    fn encode(&self) -> Vec<u8> {
        let mut b = vec![MOVES];
        put(&mut b, self.hand.into());
        b.extend(self.count.to_le_bytes());
        let m = &self.motion;
        let all = [m.pivot[0], m.pivot[1], m.rotation, m.scale];
        let all = all.into_iter().chain(m.shift);
        all.for_each(|v| b.extend(v.to_le_bytes()));
        [self.total, self.from, self.ids.len()]
            .iter()
            .for_each(|v| put(&mut b, *v as u64));
        let mut who: Vec<u64> = self.ids.iter().map(|i| i.0).collect();
        who.sort_unstable();
        who.dedup();
        put(&mut b, who.len() as u64);
        who.iter().for_each(|n| b.extend(n.to_le_bytes()));
        for (number, n) in &self.ids {
            let at = who.binary_search(number).expect("it is among them");
            put(&mut b, at as u64);
            put(&mut b, u64::from(*n));
        }
        b
    }

    fn decode(r: &mut Reader) -> anyhow::Result<Self> {
        let hand = u32::try_from(r.whole()?)?;
        let count = u32::from_le_bytes(r.array()?);
        let motion = Motion {
            pivot: [r.f64()?, r.f64()?],
            rotation: r.f64()?,
            scale: r.f64()?,
            shift: [r.f64()?, r.f64()?],
        };
        ensure!(motion.scale > 0.0, "nothing is that small");
        let mut size = || anyhow::Ok(usize::try_from(r.whole()?)?);
        let (total, from, many) = (size()?, size()?, size()?);
        let fits = total <= MOST_IDS && from <= total && many <= total - from;
        // Each of them takes two bytes at least.
        ensure!(fits && r.0.len() >= many * 2, "strokes that cannot be");
        let people = r.whole()?;
        let mut who = Vec::new();
        for _ in 0..people {
            who.push(u64::from_le_bytes(r.array()?));
        }
        let mut ids = Vec::with_capacity(many);
        for _ in 0..many {
            let at = usize::try_from(r.whole()?)?;
            let n = u32::try_from(r.whole()?)?;
            let number = who.get(at).copied();
            ids.push((number.ok_or(anyhow::anyhow!("nobody made it"))?, n));
        }
        Ok(Self {
            hand,
            count,
            motion,
            total,
            from,
            ids,
        })
    }
}

impl Held {
    /// `kind`: the first byte, that has been read already. None: it is something else.
    pub(super) fn read(kind: u8, r: &mut Reader) -> anyhow::Result<Option<Self>> {
        Ok(match kind {
            MOVES => Some(Self::Moves(Box::new(Moves::decode(r)?))),
            BENT => Some(Self::Bent(Box::new(Bent {
                hand: u32::try_from(r.whole()?)?,
                number: u64::from_le_bytes(r.array()?),
                place: r.place()?,
                part: Part::decode(r)?,
            }))),
            EMPTY => Some(Self::Empty(u32::try_from(r.whole()?)?)),
            TOP => {
                let count = u32::from_le_bytes(r.array()?);
                let area = [r.f64()?, r.f64()?, r.f64()?, r.f64()?];
                let good = area[0] < area[2] && area[1] < area[3];
                ensure!(good, "a table without a size");
                Some(Self::Top { count, area })
            }
            _ => None,
        })
    }
}

/// What somebody else holds.
pub(super) struct Holds {
    n: u32,
    count: u32,
    place: Place,
    /// None: not told yet.
    ids: Vec<Option<Id>>,
    known: usize,
    /// How it moves, and how it is seen to move.
    to: Motion,
    at: Motion,
    bent: Vec<Grows>,
    heard: f64,
    seen: f64,
    /// Since when it is let go, and the ids whose change did not come yet.
    let_go: Option<f64>,
    left: HashSet<Id>,
    /// The tiles show it again.
    back: bool,
    /// Somebody else has changed something of it.
    stale: bool,
    /// Its keys in the renderer: those that move, and those that are only hidden.
    keys: [Vec<u64>; 2],
}

fn still(pivot: P) -> Motion {
    Motion {
        pivot,
        rotation: 0.0,
        scale: 1.0,
        shift: [0.0; 2],
    }
}

impl Holds {
    fn new(n: u32, place: &Place, now: f64) -> Self {
        Self {
            n,
            count: 0,
            place: place.clone(),
            ids: Vec::new(),
            known: 0,
            to: still([0.0; 2]),
            at: still([0.0; 2]),
            bent: Vec::new(),
            heard: now,
            seen: now,
            let_go: None,
            left: HashSet::new(),
            back: false,
            stale: false,
            keys: Default::default(),
        }
    }

    fn all(&self) -> impl Iterator<Item = Id> {
        let bent = self.bent.iter().map(|g| g.id);
        self.ids.iter().flatten().copied().chain(bent)
    }

    fn is_known(&self) -> bool {
        self.known == self.ids.len()
    }

    /// How far it still has to turn, the short way round: whole turns are not told, so the angle that is told jumps
    /// back somewhere on the way.
    fn turns(&self) -> f64 {
        let far = self.to.rotation - self.at.rotation;
        far - TAU * (far / TAU).round()
    }

    fn follow(&mut self, now: f64) {
        let step = (now - self.seen).clamp(0.0, 0.1);
        self.seen = now;
        let part = 1.0 - (-step / FOLLOW).exp();
        let turns = self.turns();
        let (a, b) = (&mut self.at, &self.to);
        let to = |a: &mut f64, b: f64| *a += (b - *a) * part;
        a.rotation += turns * part;
        to(&mut a.scale, b.scale);
        (0..2).for_each(|i| to(&mut a.shift[i], b.shift[i]));
        a.pivot = b.pivot;
    }

    /// `pt`: how long a point is.
    fn is_there(&self, pt: f64) -> bool {
        let (a, b) = (&self.at, &self.to);
        let far = (a.shift[0] - b.shift[0]).hypot(a.shift[1] - b.shift[1]);
        far < 0.2 * pt
            && self.turns().abs() < 2e-4
            && (a.scale / b.scale - 1.0).abs() < 2e-4
            && !self.bent.iter().any(Grows::moves)
    }

    pub fn moves(&self) -> bool {
        self.let_go.is_some() || self.at != self.to || self.bent.iter().any(Grows::moves)
    }

    /// So many seconds until nobody believes in it any more.
    pub fn left(&self, now: f64) -> f64 {
        self.heard + SILENT - now
    }

    /// Nothing has come of it, so it goes back to where it was.
    fn goes_home(&mut self, now: f64) {
        if self.let_go.is_none() {
            self.to = still(self.to.pivot);
            self.bent.retain_mut(Grows::goes_home);
        }
        self.lets_go(now);
    }

    fn lets_go(&mut self, now: f64) {
        if self.let_go.is_none() {
            self.let_go = Some(now);
            self.left = self.all().collect();
        }
    }
}

impl Board {
    // --- The one who holds something ---

    /// Others have to hear of what is held here, or that it is not held any more.
    pub fn is_holding(&self) -> bool {
        self.hand.full || self.hand.empty.is_some() || self.hand.top.is_some()
    }

    /// What the others do not know yet of what is held here. As `tell_making`.
    pub fn tell_hand(&mut self, room: usize, r: &TileRenderer) -> Vec<Vec<u8>> {
        let mut out = self.tell_strokes(room, r);
        out.extend(self.tell_top(r));
        out
    }

    /// Where the table is while it is in the hand. After that it is told where it stays a few times more.
    fn tell_top(&mut self, r: &TileRenderer) -> Option<Vec<u8>> {
        let (area, held) = self.table.as_ref()?.top(r.place());
        let h = &mut self.hand;
        if !held && h.top.is_none() {
            return None;
        }
        let (old, left, told) = h.top.unwrap_or((area, TIMES, f64::NEG_INFINITY));
        let wait = if held { AGAIN } else { AGAIN / 4.0 };
        if old == area && self.now - told < wait {
            return None;
        }
        let left = if held { TIMES } else { left - 1 };
        h.top = (left > 0).then_some((area, left, self.now));
        h.count += 1;
        let mut b = vec![TOP];
        b.extend(h.count.to_le_bytes());
        area.iter().for_each(|v| b.extend(v.to_le_bytes()));
        Some(b)
    }

    fn tell_strokes(&mut self, room: usize, r: &TileRenderer) -> Vec<Vec<u8>> {
        let now = self.now;
        let motion = self.select.moving();
        let bent = self.bent(r);
        let mut h = std::mem::take(&mut self.hand);
        let mut out = Vec::new();
        if motion.is_none() && bent.is_empty() {
            if h.full {
                h.full = false;
                h.empty = Some((h.n, TIMES, now));
            }
        } else if !h.full {
            let ids = self.select.keys.iter().filter(|_| motion.is_some());
            let ids = ids.filter_map(|&k| Some(r.drawn(k)?.id()));
            h = Hand {
                n: h.n + 1,
                full: true,
                count: h.count,
                ids: ids.take(MOST_IDS).collect(),
                empty: h.empty,
                top: h.top,
                ..Hand::default()
            };
        }
        if let Some((n, left, since)) = &mut h.empty
            && now - *since >= LATER
        {
            let mut b = vec![EMPTY];
            put(&mut b, u64::from(*n));
            out.push(b);
            *left -= 1;
            h.empty = h.empty.filter(|e| e.1 > 0);
        }
        if !h.full {
            self.hand = h;
            return out;
        }
        let again = now - h.told >= AGAIN;
        let before = out.len();
        let number = |id: Id| self.doc.people[usize::from(id.who)].number;
        if let Some(m) = motion {
            // With an id go four bytes or more, and in front of them who made them.
            let per = (room.saturating_sub(90) / 7).max(1);
            let new = h.motion != Some(m);
            for i in 0..BURST {
                let missing = h.listed < h.ids.len();
                if !(missing || i == 0 && (new || again)) {
                    break;
                }
                let mut b = None;
                let mut many = per;
                // Many people may have made them.
                while many > 0 {
                    let to = (h.from + many).min(h.ids.len());
                    let ids = h.ids[h.from..to].iter().map(|&i| (number(i), i.n));
                    let word = Moves {
                        hand: h.n,
                        count: h.count + 1,
                        motion: m,
                        total: h.ids.len(),
                        from: h.from,
                        ids: ids.collect(),
                    };
                    let word = word.encode();
                    if word.len() <= room {
                        b = Some((word, to));
                        break;
                    }
                    many /= 2;
                }
                let Some((word, to)) = b else { break };
                out.push(word);
                h.count += 1;
                h.listed = h.listed.max(to);
                h.from = if to >= h.ids.len() { 0 } else { to };
            }
            h.motion = Some(m);
        }
        for (id, place, s) in &bent {
            self.tell_bent(&mut h, *id, place, s, again, room, &mut out);
        }
        if out.len() > before {
            h.told = now;
        }
        self.hand = h;
        out
    }

    /// The strokes that look different because of what is held.
    fn bent(&self, r: &TileRenderer) -> Vec<(Id, Place, Stroke)> {
        if let Some(h) = &self.held {
            let Some(new) = &h.new else {
                return Vec::new();
            };
            let s = self.swung(h, r).unwrap_or_else(|| new.clone());
            return vec![(h.old.id(), h.old.place.clone(), s)];
        }
        let Some(m) = self.select.moving() else {
            return Vec::new();
        };
        let here = r.place();
        let one = |a: &super::Along| (a.arrow.id(), here.clone(), self.arrow_along(a, &m, here));
        self.along.iter().take(ARROWS).map(one).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn tell_bent(
        &self,
        h: &mut Hand,
        id: Id,
        place: &Place,
        s: &Stroke,
        again: bool,
        room: usize,
        out: &mut Vec<Vec<u8>>,
    ) {
        let mut head = vec![BENT];
        put(&mut head, h.n.into());
        head.extend(self.doc.people[usize::from(id.who)].number.to_le_bytes());
        put_place(&mut head, place);
        let per = Part::points_in(s, room.saturating_sub(head.len()));
        let total = s.points.len();
        if per == 0 || total < 2 {
            return;
        }
        // Only for whoever does not have the stroke as it was, or lost something, all of it is told again.
        let old = h.bent.entry(id).or_insert_with(|| {
            let own = |d: &Drawn| d.id() == id && d.place == *place;
            let own = self.held.iter().map(|h| &h.old).find(|d| own(d));
            let alike = |o: &&Stroke| {
                o.points.len() == total && o.handles.is_empty() == s.handles.is_empty()
            };
            let own = own.map(Drawn::stroke).filter(alike);
            own.cloned().unwrap_or_else(|| Stroke {
                points: Vec::new(),
                handles: Vec::new(),
                ..s.clone()
            })
        });
        if old.points.len() != total {
            old.points = vec![[f32::NAN; 2]; total];
            old.handles = vec![[f32::NAN; 4]; s.handles.len()];
        }
        let differs = |old: &Stroke, from: usize| {
            let to = (from + per).min(total);
            old.points[from..to] != s.points[from..to]
                || old.handles.get(from..to) != s.handles.get(from..to)
        };
        let mut tell = |from: usize, old: &mut Stroke| {
            let to = (from + per).min(total);
            h.count += 1;
            let part = Part::of(s, id.n, h.count, from..to);
            out.push([&head[..], &part.encode()].concat());
            old.points[from..to].copy_from_slice(&s.points[from..to]);
            if let (Some(a), Some(b)) = (old.handles.get_mut(from..to), s.handles.get(from..to)) {
                a.copy_from_slice(b);
            }
        };
        let mut told = 0;
        for from in (0..total).step_by(per) {
            if told < BURST && differs(old, from) {
                tell(from, old);
                told += 1;
            }
        }
        if again || told > 0 && total > per {
            let back = if h.back >= total {
                0
            } else {
                h.back / per * per
            };
            tell(back, old);
            h.back = back + per;
        }
    }

    // --- Those who look ---

    /// Something of what `who` holds.
    pub fn holds(&mut self, who: u16, place: &Place, held: Held, r: &TileRenderer) {
        let now = self.now;
        if let Held::Top { count, area } = held {
            self.top_moves(who, count, area);
            return;
        }
        let seat = |number: u64| self.doc.people.iter().position(|p| p.number == number);
        let id = |(number, n): (u64, u32)| {
            Some(Id {
                who: seat(number)? as u16,
                n,
            })
        };
        let base = match &held {
            Held::Bent(b) => id((b.number, b.part.number())).and_then(|i| self.find_shown(i, r)),
            _ => None,
        };
        let Some(s) = self.others.all.iter_mut().find(|s| s.who == who) else {
            return;
        };
        self.others.moves = true;
        let hand = match &held {
            Held::Moves(m) => m.hand,
            Held::Bent(b) => b.hand,
            Held::Top { .. } => return,
            Held::Empty(n) => {
                s.emptied = s.emptied.max(*n);
                for h in s.holds.iter_mut().filter(|h| h.n <= *n) {
                    h.goes_home(now);
                }
                return;
            }
        };
        // What comes late does not fill it again. But if it goes on, the change was one from before.
        let late = hand < s.done.0 || hand == s.done.0 && now - s.done.1 < LATE;
        if hand <= s.emptied || late {
            return;
        }
        let at = s.holds.iter().position(|h| h.n == hand);
        let at = at.unwrap_or_else(|| {
            if s.holds.len() >= MOST {
                s.emptied = s.emptied.max(s.holds.remove(0).n);
            }
            // In order, also if one comes late.
            let at = s.holds.partition_point(|h| h.n < hand);
            s.holds.insert(at, Holds::new(hand, place, now));
            at
        });
        let h = &mut s.holds[at];
        h.heard = now;
        if h.let_go.is_some() {
            return;
        }
        match held {
            Held::Moves(m) => {
                if h.ids.len() != m.total {
                    h.ids = vec![None; m.total];
                    h.known = 0;
                }
                for (i, told) in m.ids.into_iter().enumerate() {
                    let slot = &mut h.ids[m.from + i];
                    h.known += usize::from(slot.is_none());
                    // One that is not known here stays where it is.
                    *slot = Some(id(told).unwrap_or(Id::NONE));
                }
                if m.count > h.count {
                    h.count = m.count;
                    if h.place != *place {
                        h.place = place.clone();
                        h.at = m.motion;
                    }
                    h.to = m.motion;
                }
            }
            Held::Bent(b) => {
                let Some(id) = id((b.number, b.part.number())) else {
                    return;
                };
                if h.bent.iter().all(|g| g.id != id) {
                    if h.bent.len() > ARROWS {
                        return;
                    }
                    h.bent
                        .push(Grows::instead(id, &b.place, &b.part, base, now));
                }
                let g = h.bent.iter_mut().find(|g| g.id == id);
                g.expect("just seen").take(&b.place, b.part, now);
            }
            Held::Empty(_) | Held::Top { .. } => {}
        }
    }

    fn top_moves(&mut self, who: u16, count: u32, area: [f64; 4]) {
        let theirs = self.table_of();
        let whose = self.doc.people.get(usize::from(who)).map(|p| p.number);
        let (Some(_), Some((_, at))) = (theirs.filter(|t| Some(*t) == whose), self.table_top())
        else {
            return;
        };
        let (at, now) = (*at, self.now);
        let top = &mut self.others.top;
        match top.as_mut().filter(|t| t.who == who) {
            Some(t) if count <= t.count => return,
            Some(t) => (t.count, t.to, t.heard) = (count, area, now),
            None => {
                *top = Some(Top {
                    who,
                    count,
                    to: area,
                    at,
                    heard: now,
                    seen: now,
                });
            }
        }
        self.others.moves = true;
    }

    /// Lets the table of somebody else glide to where it is told to be. True: it is on its way.
    pub(super) fn follow_top(&mut self) -> bool {
        let now = self.now;
        let area = self.table_top().map(|t| *t.1);
        let Some(t) = &mut self.others.top else {
            return false;
        };
        let Some(area) = area else {
            self.others.top = None;
            return false;
        };
        let part = 1.0 - (-(now - t.seen).clamp(0.0, 0.1) / FOLLOW).exp();
        t.seen = now;
        if now - t.heard > SILENT {
            // Nobody has said that it was let go.
            t.to = area;
        }
        let near = (t.to[2] - t.to[0]) * 1e-4;
        (0..4).for_each(|i| t.at[i] += (t.to[i] - t.at[i]) * part);
        if (0..4).all(|i| (t.to[i] - t.at[i]).abs() < near) {
            t.at = t.to;
        }
        t.at != t.to
    }

    /// So many seconds until nobody believes any more that the table is moved.
    pub(super) fn top_left(&self) -> Option<f64> {
        let (_, area) = self.table_top()?;
        let t = self.others.top.as_ref().filter(|t| t.to != *area)?;
        Some(t.heard + SILENT - self.now)
    }

    /// `by` has changed this stroke, or somebody else. What was held is let go once its change is there.
    /// True if one could see how they moved it.
    pub(super) fn has_come(&mut self, by: u16, id: Id) -> bool {
        let mut seen = false;
        for s in &mut self.others.all {
            let mut found = false;
            for h in &mut s.holds {
                if h.let_go.is_some() {
                    let own = by == s.who && h.left.remove(&id);
                    (found, seen) = (found | own, seen | own);
                } else if h.all().any(|i| i == id) {
                    // They may have taken it again already. Then only the first of their hands is done.
                    if by != s.who || found {
                        h.stale = true;
                        continue;
                    }
                    // The tiles show it there from now on.
                    h.at = h.to;
                    h.bent.iter_mut().for_each(Grows::arrives);
                    h.lets_go(self.now);
                    h.left.remove(&id);
                    (found, seen) = (true, true);
                    // One before it may be let go only after it.
                    if h.n >= s.done.0 {
                        s.done = (h.n, self.now);
                    }
                }
            }
        }
        seen
    }

    /// Hands to the renderer what others hold, in every frame. Returns what looks different, for `draw_guests`.
    pub(super) fn show_holds(&mut self, r: &mut TileRenderer) -> Vec<(u64, Place, Stroke, usize)> {
        let now = self.now;
        if self.others.all.iter().all(|s| s.holds.is_empty()) {
            r.keep_carries(&[]);
            return Vec::new();
        }
        let mut all = std::mem::take(&mut self.others.all);
        let mut out = Vec::new();
        let mut names = Vec::new();
        let mut taken: HashSet<u64> = HashSet::new();
        for s in &mut all {
            let who = s.who;
            s.holds.retain_mut(|h| {
                // Between those of growing strokes, whose numbers do not have this bit.
                let name = 1 << 63 | u64::from(who) << 32 | u64::from(h.n);
                h.follow(now);
                let pt = self.pt() / h.place.to(r.place()).scale;
                if h.is_there(pt) {
                    h.at = h.to;
                }
                if h.let_go.is_none() && h.left(now) <= 0.0 {
                    h.goes_home(now);
                }
                if let Some(since) = h.let_go {
                    let home = h.is_there(pt);
                    if !h.back && home && (h.left.is_empty() || now - since > REST) {
                        h.back = true;
                        r.put_back(name);
                    }
                    let seen = h.back && r.is_current();
                    if !r.carries(name) || seen || now - since > STAYS {
                        return false;
                    }
                }
                if self.others.hidden || !(h.is_known() || r.carries(name)) {
                    return true;
                }
                let whole = h.bent.iter().filter(|g| g.is_whole()).count();
                let new = h.keys[1].len() < whole && h.let_go.is_none();
                if h.stale || !r.carries(name) {
                    if h.let_go.is_some() {
                        return false;
                    }
                    if std::mem::take(&mut h.stale) {
                        // Without it, the renderer takes them anew.
                        r.keep_carries(&names);
                    }
                    h.keys = Default::default();
                    let ids = h.ids.iter().flatten().copied();
                    h.keys[0] = self.free(ids, &taken, r);
                }
                if new || h.keys[1].is_empty() {
                    let ids = h.bent.iter().filter(|g| g.is_whole()).map(|g| g.id);
                    h.keys[1] = self.free(ids, &taken, r);
                }
                if h.keys.iter().all(Vec::is_empty) {
                    return true;
                }
                taken.extend(h.keys.iter().flatten());
                let map = h.place.to(r.place());
                let (pivot, shift) = (map.at(h.at.pivot), h.at.shift.map(|v| v * map.scale));
                let m = Motion {
                    pivot,
                    shift,
                    ..h.at
                };
                let good = pivot.iter().chain(&shift).all(|v| v.is_finite());
                names.push(name);
                if good && r.carry(name, &h.keys[0], &h.keys[1], &m) {
                    for (i, g) in h.bent.iter_mut().enumerate().filter(|b| b.1.is_whole()) {
                        let same = g.follow(now, FOLLOW);
                        let name = name | (i as u64 + 1) << 48;
                        out.push((name, g.place().clone(), g.shown().clone(), same));
                    }
                }
                true
            });
        }
        r.keep_carries(&names);
        self.others.all = all;
        out
    }

    /// The keys of these strokes, without those that are in the hand here or in another one.
    fn free(
        &self,
        ids: impl Iterator<Item = Id>,
        taken: &HashSet<u64>,
        r: &TileRenderer,
    ) -> Vec<u64> {
        let drawn = ids.filter_map(|i| self.find_shown(i, r));
        let drawn = drawn.filter(|d| !taken.contains(&d.key) && !self.in_hand(d));
        drawn.map(|d| d.key).collect()
    }

    /// Which one it is that is full here.
    #[cfg(any(test, feature = "trial"))]
    pub fn own_hand(&self) -> Option<u32> {
        self.hand.full.then_some(self.hand.n)
    }

    /// Whose hands are full here, and which ones of them.
    #[cfg(any(test, feature = "trial"))]
    pub fn full_hands(&self) -> Vec<(u16, u32)> {
        let all = self.others.all.iter();
        let of = |s: &super::others::Somebody| {
            let all = s.holds.iter().filter(|h| h.let_go.is_none());
            all.map(|h| (s.who, h.n)).collect::<Vec<_>>()
        };
        all.flat_map(of).collect()
    }

    /// Who holds how many strokes, and how far they have moved here.
    #[cfg(any(test, feature = "trial"))]
    pub fn in_other_hands(&self) -> Vec<(u16, usize, Motion)> {
        let all = self.others.all.iter();
        let of = |s: &super::others::Somebody| {
            let who = s.who;
            let one = |h: &Holds| (who, h.known + h.bent.len(), h.at);
            s.holds.iter().map(one).collect::<Vec<_>>()
        };
        all.flat_map(of).collect()
    }
}

/// For `TileRenderer::draw_guests`.
pub(super) fn growth(g: &(u64, Place, Stroke, usize)) -> Growth<'_> {
    Growth {
        name: g.0,
        place: &g.1,
        stroke: &g.2,
        unchanged: g.3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crowd::Dice;

    /// Three times round and back again, told as the one who turns it knows it. Whoever looks on sees the same.
    #[test]
    fn others_see_it_turn_round_and_round() {
        let mut h = Holds::new(1, &Place::root(), 0.0);
        let there = (0..=1080).chain((0..1080).rev());
        let begins = 200.0_f64;
        let mut before = 0.0;
        for (i, degrees) in there.enumerate() {
            let real = f64::from(degrees).to_radians();
            let [from, to] = [begins.to_radians(), begins.to_radians() + real];
            h.to.rotation = to.sin().atan2(to.cos()) - from.sin().atan2(from.cos());
            h.follow(i as f64 / 120.0);
            let step = h.at.rotation - before;
            before = h.at.rotation;
            assert!(step.abs() < 0.03, "{degrees}: it jumps by {step}");
            assert!((before - real).abs() < 0.2, "{degrees}: it is at {before}");
        }
        // It also comes to rest a whole turn away from the number that was told last.
        (h.at.rotation, h.to.rotation) = (TAU + 0.1, 0.1);
        assert!(h.is_there(1.0));
    }

    #[test]
    fn a_hand_is_read_as_it_was_told() {
        let motion = Motion {
            pivot: [3.0, 4.0],
            rotation: 0.5,
            scale: 1.5,
            shift: [-7.0, 9.0],
        };
        let moves = Moves {
            hand: 5,
            count: 77,
            motion,
            total: 900,
            from: 300,
            ids: (0..200)
                .map(|i| ([u64::MAX, 7, 4711][i % 3], i as u32 * 50))
                .collect(),
        };
        let s = Stroke {
            points: (0..9).map(|i| [i as f32, 2.0]).collect(),
            width: 3.0,
            color: [1, 2, 3, 255],
            pressure: Vec::new(),
            curve: true,
            handles: vec![[0.5; 4]; 9],
            id: Id::NONE,
            extra: None,
        };
        let mut b = vec![BENT, 5];
        b.extend(4711u64.to_le_bytes());
        put_place(&mut b, &Place::root());
        b.extend(Part::of(&s, 8, 3, 2..7).encode());
        let bent = Bent {
            hand: 5,
            number: 4711,
            place: Place::root(),
            part: Part::of(&s, 8, 3, 2..7),
        };
        let area = [1.0, 2.0, 30.0, 40.0];
        let mut top = vec![TOP, 6, 0, 0, 0];
        area.iter().for_each(|v: &f64| top.extend(v.to_le_bytes()));
        let read = |b: &[u8]| Held::read(b[0], &mut Reader(&b[1..]));
        let told = [
            (moves.encode(), Held::Moves(Box::new(moves))),
            (b, Held::Bent(Box::new(bent))),
            (vec![EMPTY, 9], Held::Empty(9)),
            (top, Held::Top { count: 6, area }),
        ];
        let mut d = Dice(3);
        for (b, held) in told {
            assert_eq!(read(&b).unwrap(), Some(held));
            for n in 1..b.len() {
                assert!(read(&b[..n]).is_err());
            }
            // Whatever is damaged is an error or something else, but nothing worse.
            for _ in 0..5000 {
                let mut b = b.clone();
                let i = 1 + d.next(b.len() as u64 - 1) as usize;
                b[i] = d.next(256) as u8;
                let _ = read(&b);
            }
        }
        assert_eq!(read(&[200, 1]).unwrap(), None);
    }
}
