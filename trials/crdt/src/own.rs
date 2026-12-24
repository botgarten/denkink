//! The solution of our own: every stroke has an id, and four parts that change on their own: its place in
//! the order, its look, its shape, and whether it is gone. Each part knows when it was set and by whom. The
//! latest one counts, so everybody who has seen the same changes has the same drawing, in whatever sequence
//! they came. What somebody has not seen yet is found by these stamps, so nothing has to be kept for it.
//!
//! The list of changes is only for the undo. It holds what was there before, as `Step` in the app does.

use crate::Replica;
use crate::data::{self, Edit, Id, Look, Order, Reader, Thing, put, put_signed};
use crate::file;
use anyhow::Context as _;
use bench_core::{camera::Camera, deep::Place};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read as _, Write as _};
use std::sync::Arc;

/// `time` counts up with every change that somebody makes or sees. `who` is a place in `Own::authors`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Stamp {
    time: u32,
    who: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Short {
    who: u16,
    n: u32,
}

const ORDER: usize = 0;
const LOOK: usize = 1;
const SHAPE: usize = 2;
const GONE: usize = 3;

struct Entry {
    id: Short,
    gone: bool,
    stamps: [Stamp; 4],
    order: Order,
    thing: Arc<Thing>,
}

enum Part {
    Order(Order),
    Look(Look),
    Shape(Thing),
    Gone(bool),
}

/// Parts of a stroke that came before the stroke itself.
#[derive(Default)]
struct Early([Option<(Stamp, Part)>; 4]);

/// One of the four parts before and after.
enum Was {
    Added,
    Removed,
    Thing(usize, Arc<Thing>),
    Order(Order),
}

struct Past {
    id: Short,
    was: Was,
    /// What the part got from this step, and what it had before.
    now: Stamp,
    before: Stamp,
    /// The step of ours that set the same part before, counted from 1.
    last: u32,
}

pub struct Own {
    /// The first one is this participant.
    authors: Vec<u32>,
    numbers: HashMap<u32, u16>,
    time: u32,
    /// Up to which time everything of each author is here.
    seen: Vec<u32>,
    all: Vec<Entry>,
    index: HashMap<Short, u32>,
    early: HashMap<Short, Early>,
    steps: Vec<Vec<Past>>,
    /// The step of ours that set each part last, counted from 1.
    last: HashMap<Short, [u32; 4]>,
}

fn zip(b: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(3));
    z.write_all(b)
        .and_then(|()| z.finish())
        .expect("writing to memory")
}

fn put_stamp(out: &mut Vec<u8>, s: Stamp) {
    put(out, s.who.into());
    put(out, s.time.into());
}

fn put_order(out: &mut Vec<u8>, o: &Order) {
    put(out, o.0.len() as u64);
    out.extend(&o.0);
}

impl Own {
    fn who(&mut self, author: u32) -> u16 {
        *self.numbers.entry(author).or_insert_with(|| {
            self.authors.push(author);
            self.seen.push(0);
            self.authors.len() as u16 - 1
        })
    }

    fn short(&mut self, id: Id) -> Short {
        let who = self.who(id.author);
        Short { who, n: id.n }
    }

    fn long(&self, id: Short) -> Id {
        Id {
            author: self.authors[usize::from(id.who)],
            n: id.n,
        }
    }

    fn later(&self, a: Stamp, b: Stamp) -> bool {
        let key = |s: Stamp| (s.time, self.authors[usize::from(s.who)]);
        key(a) > key(b)
    }

    fn insert(&mut self, e: Entry) {
        self.index.insert(e.id, self.all.len() as u32);
        self.all.push(e);
    }

    fn tick(&mut self) -> Stamp {
        self.time += 1;
        self.seen[0] = self.time;
        Stamp {
            time: self.time,
            who: 0,
        }
    }

    /// Head of a message: the authors, and which times of whom are in it.
    fn head(&self, cover: &[(u16, u32, u32)]) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, self.authors.len() as u64);
        self.authors
            .iter()
            .for_each(|a| out.extend(a.to_le_bytes()));
        put(&mut out, cover.len() as u64);
        for &(who, from, to) in cover {
            put(&mut out, who.into());
            put(&mut out, from.into());
            put(&mut out, (to - from).into());
        }
        out
    }

    /// Those parts of a stroke that are set in `which`, one bit each.
    fn put_parts(&self, out: &mut Vec<u8>, e: &Entry, which: u8) {
        put(out, e.id.who.into());
        put(out, e.id.n.into());
        out.push(which);
        for i in (0..4).filter(|i| which >> i & 1 != 0) {
            put_stamp(out, e.stamps[i]);
            match i {
                ORDER => put_order(out, &e.order),
                LOOK => data::put_look(out, &e.thing.look()),
                SHAPE => data::put_shape(out, &e.thing),
                _ => out.push(e.gone.into()),
            }
        }
    }

    /// Sets a part if it is later than what is there. True if something can be seen of it.
    fn set(&mut self, id: Short, stamp: Stamp, part: Part) -> bool {
        self.time = self.time.max(stamp.time);
        let i = match part {
            Part::Order(_) => ORDER,
            Part::Look(_) => LOOK,
            Part::Shape(_) => SHAPE,
            Part::Gone(_) => GONE,
        };
        let Some(&at) = self.index.get(&id) else {
            let old = self
                .early
                .get(&id)
                .and_then(|e| e.0[i].as_ref())
                .map(|p| p.0);
            if old.is_none_or(|old| self.later(stamp, old)) {
                let e = self.early.entry(id).or_default();
                e.0[i] = Some((stamp, part));
                if e.0.iter().all(Option::is_some) {
                    self.complete(id);
                    return true;
                }
            }
            return false;
        };
        if !self.later(stamp, self.all[at as usize].stamps[i]) {
            return false;
        }
        let e = &mut self.all[at as usize];
        e.stamps[i] = stamp;
        match part {
            Part::Order(o) => e.order = o,
            Part::Look(l) => e.thing = Arc::new(e.thing.with_look(&l)),
            Part::Shape(t) => e.thing = Arc::new(t.with_look(&e.thing.look())),
            Part::Gone(gone) => {
                e.gone = gone;
                return true;
            }
        }
        !e.gone
    }

    fn complete(&mut self, id: Short) {
        let Some(Early(parts)) = self.early.remove(&id) else {
            return;
        };
        let [Some(o), Some(l), Some(s), Some(g)] = parts else {
            return;
        };
        let stamps = [o.0, l.0, s.0, g.0];
        if let (Part::Order(order), Part::Look(l), Part::Shape(t), Part::Gone(gone)) =
            (o.1, l.1, s.1, g.1)
        {
            let thing = Arc::new(if t.look() == l { t } else { t.with_look(&l) });
            self.insert(Entry {
                id,
                gone,
                stamps,
                order,
                thing,
            });
        }
    }

    /// What came before its stroke, as far as it is wanted. Whoever says that it is seen has to pass it on.
    fn put_early(&self, out: &mut Vec<u8>, wanted: impl Fn(Stamp) -> bool) {
        for (id, early) in &self.early {
            let parts = early.0.iter().map(|p| p.as_ref().filter(|p| wanted(p.0)));
            let which = (0..)
                .zip(parts.clone())
                .map(|(i, p)| u8::from(p.is_some()) << i)
                .sum();
            if which == 0 {
                continue;
            }
            put(out, id.who.into());
            put(out, id.n.into());
            out.push(which);
            for (stamp, part) in parts.flatten() {
                put_stamp(out, *stamp);
                match part {
                    Part::Order(o) => put_order(out, o),
                    Part::Look(l) => data::put_look(out, l),
                    Part::Shape(t) => data::put_shape(out, t),
                    Part::Gone(gone) => out.push((*gone).into()),
                }
            }
        }
    }

    /// Reads what `put_parts` wrote. True if something can be seen of it.
    fn take_parts(&mut self, r: &mut Reader, id: Short, authors: &[u16]) -> anyhow::Result<bool> {
        let [which] = r.array()?;
        let mut any = false;
        let mut look = Look {
            width: 1.0,
            color: [0; 4],
            layer: 0,
        };
        for i in (0..4).filter(|i| which >> i & 1 != 0) {
            let who = authors.get(r.whole()? as usize).copied();
            let stamp = Stamp {
                who: who.context("an author is missing")?,
                time: r.whole()? as u32,
            };
            let part = match i {
                ORDER => Part::Order(Order(r.list()?.into())),
                LOOK => {
                    look = data::look(r)?;
                    Part::Look(look)
                }
                SHAPE => Part::Shape(data::shape(r, look)?),
                _ => Part::Gone(r.array::<1>()? != [0]),
            };
            any |= self.set(id, stamp, part);
        }
        Ok(any)
    }

    fn take(&mut self, b: &[u8]) -> anyhow::Result<Vec<Id>> {
        let mut r = Reader(b);
        let mut authors = Vec::new();
        for _ in 0..r.whole()? {
            authors.push(self.who(u32::from_le_bytes(r.array()?)));
        }
        let author = |v: u64| {
            authors
                .get(v as usize)
                .copied()
                .context("an author is missing")
        };
        for _ in 0..r.whole()? {
            let who = author(r.whole()?)?;
            let from = r.whole()? as u32;
            let to = from + r.whole()? as u32;
            // With a gap, what is missing has to be asked for. What came counts nevertheless.
            let seen = &mut self.seen[usize::from(who)];
            if *seen >= from {
                *seen = to.max(*seen);
            }
        }
        let mut changed = Vec::new();
        while !r.0.is_empty() {
            let id = Short {
                who: author(r.whole()?)?,
                n: r.whole()? as u32,
            };
            let any = self.take_parts(&mut r, id, &authors)?;
            if any {
                changed.push(self.long(id));
            }
        }
        Ok(changed)
    }

    /// Makes a change of parts that are set already, and returns it for the others.
    fn tell(&self, before: u32, touched: &[(Short, u8)]) -> Vec<u8> {
        let mut out = self.head(&[(0, before, self.time)]);
        for (id, which) in touched {
            self.put_parts(&mut out, &self.all[self.index[id] as usize], *which);
        }
        out
    }

    fn load_all(b: &[u8], author: u32) -> anyhow::Result<Self> {
        let mut r = Reader(b);
        let drawing = file::decode(r.list()?)?;
        let gone = file::decode(r.list()?)?;
        let mut extra = Vec::new();
        ZlibDecoder::new(r.0).read_to_end(&mut extra)?;
        let mut r = Reader(&extra);
        let mut own = Self::new(author, true);
        let mut authors = Vec::new();
        for _ in 0..r.whole()? {
            let who = own.who(u32::from_le_bytes(r.array()?));
            own.seen[usize::from(who)] = r.whole()? as u32;
            authors.push(who);
        }
        own.time = own.seen.iter().copied().max().unwrap_or(0);
        let author = |v: u64| {
            authors
                .get(v as usize)
                .copied()
                .context("an author is missing")
        };
        let count = drawing.strokes.len() + gone.strokes.len();
        let mut ids = Vec::with_capacity(count);
        let mut last = 0;
        for _ in 0..count {
            let who = author(r.whole()?)?;
            last += r.signed()?;
            ids.push(Short {
                who,
                n: last as u32,
            });
        }
        let mut orders = Vec::with_capacity(count);
        for _ in 0..count {
            orders.push(Order(r.list()?.into()));
        }
        let mut last = 0;
        let mut stamps = Vec::with_capacity(count);
        for _ in 0..count {
            let [same] = r.array()?;
            let mut one = [Stamp::default(); 4];
            for s in &mut one[..if same == 1 { 1 } else { 4 }] {
                let who = author(r.whole()?)?;
                last += r.signed()?;
                let time = last as u32;
                *s = Stamp { time, who };
            }
            stamps.push(if same == 1 { [one[0]; 4] } else { one });
        }
        // Later than all that is known, also than what came past a gap.
        let latest = stamps.iter().flatten().map(|s| s.time).max();
        own.time = own.time.max(latest.unwrap_or(0));
        while !r.0.is_empty() {
            let id = Short {
                who: author(r.whole()?)?,
                n: r.whole()? as u32,
            };
            own.take_parts(&mut r, id, &authors)?;
        }
        own.all.reserve_exact(count);
        own.index.reserve(count);
        let there = drawing.strokes.len();
        let strokes = drawing.strokes.into_iter().chain(gone.strokes);
        for (i, (((place, stroke), id), (order, stamps))) in strokes
            .zip(ids)
            .zip(orders.into_iter().zip(stamps))
            .enumerate()
        {
            own.insert(Entry {
                id,
                gone: i >= there,
                stamps,
                order,
                // The ids that the file has by now are not those of this trial.
                thing: Arc::new(Thing {
                    place,
                    stroke: bench_core::Stroke {
                        id: bench_core::Id::NONE,
                        ..stroke
                    },
                }),
            });
        }
        Ok(own)
    }
}

impl Replica for Own {
    const NAME: &str = "own";

    fn new(author: u32, _: bool) -> Self {
        Self {
            authors: vec![author],
            numbers: HashMap::from([(author, 0)]),
            time: 0,
            seen: vec![0],
            all: Vec::new(),
            index: HashMap::new(),
            early: HashMap::new(),
            steps: Vec::new(),
            last: HashMap::new(),
        }
    }

    fn change(&mut self, edits: &[Edit]) -> Vec<u8> {
        let before = self.seen[0];
        let stamp = self.tick();
        let mut past = Vec::with_capacity(edits.len());
        let mut touched = Vec::with_capacity(edits.len());
        let step = self.steps.len() as u32 + 1;
        for edit in edits {
            let (id, part) = match edit {
                Edit::Add(id, order, thing) => {
                    let id = self.short(*id);
                    self.insert(Entry {
                        id,
                        gone: false,
                        stamps: [stamp; 4],
                        order: order.clone(),
                        thing: thing.clone(),
                    });
                    past.push(Past {
                        id,
                        was: Was::Added,
                        now: stamp,
                        before: stamp,
                        last: 0,
                    });
                    // To add and to remove are about the same part.
                    self.last.entry(id).or_default()[GONE] = step;
                    touched.push((id, 15));
                    continue;
                }
                Edit::Shape(id, _) => (id, SHAPE),
                Edit::Look(id, _) => (id, LOOK),
                Edit::Order(id, _) => (id, ORDER),
                Edit::Remove(id) => (id, GONE),
            };
            let id = self.short(*id);
            let Some(&at) = self.index.get(&id) else {
                continue;
            };
            let e = &mut self.all[at as usize];
            let before = std::mem::replace(&mut e.stamps[part], stamp);
            let was = match edit {
                Edit::Shape(_, t) => {
                    // Only the shape: its look here may be another one by now.
                    let look = e.thing.look();
                    let new = if t.look() == look {
                        t.clone()
                    } else {
                        Arc::new(t.with_look(&look))
                    };
                    Was::Thing(SHAPE, std::mem::replace(&mut e.thing, new))
                }
                Edit::Look(_, l) => {
                    let new = Arc::new(e.thing.with_look(l));
                    Was::Thing(LOOK, std::mem::replace(&mut e.thing, new))
                }
                Edit::Order(_, o) => Was::Order(std::mem::replace(&mut e.order, o.clone())),
                _ => {
                    e.gone = true;
                    Was::Removed
                }
            };
            let last = std::mem::replace(&mut self.last.entry(id).or_default()[part], step);
            past.push(Past {
                id,
                was,
                now: stamp,
                before,
                last,
            });
            touched.push((id, 1 << part));
        }
        self.steps.push(past);
        self.tell(before, &touched)
    }

    fn receive(&mut self, b: &[u8]) -> Vec<Id> {
        self.take(b).expect("a message of ours")
    }

    /// Only what nobody has changed since is taken back.
    fn undo(&mut self) -> Option<Vec<u8>> {
        let step = self.steps.pop()?;
        let before = self.seen[0];
        let stamp = self.tick();
        let mut touched = Vec::new();
        for p in step {
            let e = &mut self.all[self.index[&p.id] as usize];
            let part = match &p.was {
                Was::Added | Was::Removed => GONE,
                Was::Thing(part, _) => *part,
                Was::Order(_) => ORDER,
            };
            if let Some(last) = self.last.get_mut(&p.id) {
                last[part] = p.last;
            }
            if e.stamps[part] != p.now {
                continue;
            }
            e.stamps[part] = stamp;
            match p.was {
                Was::Added => e.gone = true,
                Was::Removed => e.gone = false,
                Was::Thing(SHAPE, t) => e.thing = Arc::new(t.with_look(&e.thing.look())),
                Was::Thing(_, t) => e.thing = Arc::new(e.thing.with_look(&t.look())),
                Was::Order(o) => e.order = o,
            }
            // It is as an earlier step of ours left it, so that one can be taken back next.
            if let Some(s) = (p.last as usize)
                .checked_sub(1)
                .and_then(|i| self.steps.get_mut(i))
            {
                let same = |q: &&mut Past| q.id == p.id && q.now == p.before;
                s.iter_mut().filter(same).for_each(|q| q.now = stamp);
            }
            touched.push((p.id, 1 << part));
        }
        Some(self.tell(before, &touched))
    }

    fn version(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (a, t) in self.authors.iter().zip(&self.seen) {
            out.extend(a.to_le_bytes());
            out.extend(t.to_le_bytes());
        }
        out
    }

    fn since(&mut self, version: &[u8]) -> Vec<u8> {
        let (words, _) = version.as_chunks::<4>();
        let (pairs, _) = words.as_chunks::<2>();
        let known: BTreeMap<u32, u32> = pairs
            .iter()
            .map(|p| p.map(u32::from_le_bytes).into())
            .collect();
        let known: Vec<_> = self
            .authors
            .iter()
            .map(|a| known.get(a).copied().unwrap_or(0))
            .collect();
        let cover = |i: usize| (i as u16, known[i], self.seen[i].max(known[i]));
        let cover: Vec<_> = (0..self.authors.len()).map(cover).collect();
        let mut out = self.head(&cover);
        let new = |s: Stamp| s.time > known[usize::from(s.who)];
        self.put_early(&mut out, new);
        for e in &self.all {
            let which = (0..4).filter(|i| new(e.stamps[*i])).map(|i| 1 << i).sum();
            if which != 0 {
                self.put_parts(&mut out, e, which);
            }
        }
        out
    }

    /// The drawing as the app writes it today, beside it what several need. `short`: without what is gone.
    fn save(&mut self, short: bool) -> Vec<u8> {
        let mut there: Vec<&Entry> = self.all.iter().filter(|e| !e.gone).collect();
        there
            .sort_unstable_by(|a, b| (&a.order, self.long(a.id)).cmp(&(&b.order, self.long(b.id))));
        let gone: Vec<&Entry> = self.all.iter().filter(|e| e.gone && !short).collect();
        let mut out = Vec::new();
        let root = Place::root();
        let cam = Camera {
            center: [0.0; 2],
            zoom: 1.0,
        };
        // Layers are not a part of this trial, but the file wants to know them.
        let mut doc = crate::doc::Doc::default();
        let most = self.all.iter().map(|e| e.thing.stroke.extra().layer.n).max();
        (0..most.unwrap_or(0)).for_each(|_| doc.add_layer());
        for part in [&there, &gone] {
            let strokes: Vec<_> = part
                .iter()
                .map(|e| (&e.thing.place, &e.thing.stroke))
                .collect();
            let b = file::encode_all(&strokes, &root, cam, &doc);
            put(&mut out, b.len() as u64);
            out.extend(b);
        }
        let mut extra = Vec::new();
        put(&mut extra, self.authors.len() as u64);
        for (a, t) in self.authors.iter().zip(&self.seen) {
            extra.extend(a.to_le_bytes());
            put(&mut extra, (*t).into());
        }
        let all = || there.iter().chain(&gone);
        let mut last = 0;
        for e in all() {
            put(&mut extra, e.id.who.into());
            put_signed(&mut extra, i64::from(e.id.n) - last);
            last = e.id.n.into();
        }
        for e in all() {
            put_order(&mut extra, &e.order);
        }
        let mut last = 0;
        for e in all() {
            let same = e.stamps.iter().all(|s| *s == e.stamps[0]);
            extra.push(same.into());
            for s in &e.stamps[..if same { 1 } else { 4 }] {
                put(&mut extra, s.who.into());
                put_signed(&mut extra, i64::from(s.time) - last);
                last = s.time.into();
            }
        }
        // They count as seen, so nobody would send them again.
        self.put_early(&mut extra, |_| true);
        out.extend(zip(&extra));
        out
    }

    fn load(b: &[u8], author: u32, _: bool) -> Self {
        Self::load_all(b, author).expect("a file of ours")
    }

    fn get(&self, id: Id) -> Option<Arc<Thing>> {
        let who = *self.numbers.get(&id.author)?;
        let at = *self.index.get(&Short { who, n: id.n })?;
        let e = &self.all[at as usize];
        (!e.gone).then(|| e.thing.clone())
    }

    fn all(&self) -> Vec<(Order, Id, Arc<Thing>)> {
        let shown = self.all.iter().filter(|e| !e.gone);
        let mut all: Vec<_> = shown
            .map(|e| (e.order.clone(), self.long(e.id), e.thing.clone()))
            .collect();
        all.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        all
    }
}
