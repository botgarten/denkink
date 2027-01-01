//! Several copies of one drawing, on several computers, that become the same again whatever each of them has
//! changed in the meantime.
//!
//! Each stroke has four parts that change on their own, as in `change`. Each part knows when it was set and at
//! which computer, and the latest one counts. So whoever has seen the same changes has the same drawing, in
//! whatever sequence they came. The list of layers, the places and the paper are told in the same way.
//!
//! What is above what cannot be told by the keys of the renderer: each computer gives its own. So each stroke has
//! an `Order` as well, and there is always another one between two. Keys follow from orders and orders from keys.
//!
//! Nothing here knows the network or the window. `Board` tells what was changed here with `gather`, puts what
//! came with `take` into the drawing when there is time and nobody holds it, and says so with `placed`.

use crate::change::{LOOK, ORDER, PLACE_BITS, SHAPE, THERE, differs, mixed};
use crate::doc::{Doc, Layer, MOST_LAYERS, Mark, Participant};
use crate::file;
use anyhow::{Context as _, bail, ensure};
use backend_capsule::{Drawn, Pattern};
use bench_core::{Id, ImageData, camera::Camera, deep::Place};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Bound::{Excluded, Unbounded};
use std::sync::{Arc, Weak};

/// `time` counts up with every change that a computer makes or sees. `who`: the person at it, also if one of
/// their agents did it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stamp {
    time: u32,
    who: u16,
}

/// Two strokes of the same text are the same part of the same letter.
fn covers(a: &Drawn, b: &Drawn, text: &bench_core::Text) -> bool {
    let near = 0.02 * f64::from(text.em[0]).hypot(f64::from(text.em[1]));
    let map = a.place.to(&b.place);
    let (a, b) = (&a.stroke().points, &b.stroke().points);
    let close = |(p, q): (&[f32; 2], &[f32; 2])| {
        let p = map.at(p.map(f64::from));
        (p[0] - f64::from(q[0])).hypot(p[1] - f64::from(q[1])) < near
    };
    a.len() == b.len() && a.iter().zip(b.iter()).all(close)
}

/// Nobody gets so far. Whoever says so would keep all others from changing anything.
const LATEST: u32 = 1 << 31;

/// A place among all strokes of a layer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Order(Box<[u8]>);

/// Two people often put something on top at the same time. With this at its end, no order is that of another one.
type Tag = [u8; 3];
const MIDDLE: u32 = 1 << 31;

/// Bytes that come after `a` and before `b`, with something at the end that nobody else has. Neither ends with a zero.
pub fn between(a: &[u8], b: &[u8], tag: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut open = false;
    for i in 0.. {
        let x = a.get(i).map_or(0, |v| u16::from(*v));
        let y = b.get(i).filter(|_| !open).map_or(256, |v| u16::from(*v));
        let mid = x.midpoint(y);
        if x != y && mid > x {
            out.push(mid as u8);
            break;
        }
        open |= x != y;
        out.push(x as u8);
    }
    out.extend(tag);
    out
}

impl Order {
    /// The first ones and the last ones begin with a number.
    fn nth(n: u32, tag: Tag) -> Self {
        Self([&n.to_be_bytes()[..], &tag].concat().into())
    }

    fn number(&self) -> u32 {
        let first = |i: usize| self.0.get(i).copied().unwrap_or(0);
        u32::from_be_bytes([0, 1, 2, 3].map(first))
    }

    fn between(a: &Self, b: &Self, tag: Tag) -> Self {
        debug_assert!(a < b);
        Self(between(&a.0, &b.0, &tag).into())
    }

    /// So many, one after the other. By halves, because each step makes them longer.
    fn spread(a: &Self, b: &Self, n: usize, tag: Tag, out: &mut Vec<Self>) {
        if n == 0 {
            return;
        }
        let mid = Self::between(a, b, tag);
        Self::spread(a, &mid, n / 2, tag, out);
        out.push(mid.clone());
        Self::spread(&mid, b, n - 1 - n / 2, tag, out);
    }

    /// None ends with a zero, or there would be no other one before it.
    fn is_good(&self) -> bool {
        let n = self.number();
        self.0.len() > 4
            && self.0.len() < 1000
            && self.0.last() != Some(&0)
            && n > 0
            && n < u32::MAX
    }
}

/// Where a stroke is on this computer. One that is gone keeps its place: it may come back.
#[derive(Clone, PartialEq)]
struct Spot {
    layer: Id,
    /// The key of the renderer without the layer.
    key: u64,
    order: Order,
}

struct Entry {
    stamps: [Stamp; 4],
    order: Order,
    gone: bool,
    /// Its key is that of `at`. None: only that it is gone is known.
    is: Option<Drawn>,
    at: Option<Spot>,
    /// Who changed it last, a person or an agent.
    by: u16,
}

/// Everything that a drawing has besides its strokes, part by part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum What {
    Layer(Id),
    LayerName(Id),
    Mark(Id),
    MarkName(Id),
    Paper,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Gone,
    At(Order),
    View(Order, Place, Camera),
    Name(String),
    Paper(u8),
}

/// What an image is known by. 32 bytes of blake3.
pub type Name = [u8; 32];

/// One that is not here yet has only its name.
pub fn unknown(name: Name) -> Arc<ImageData> {
    Arc::new(ImageData {
        width: 1,
        height: 1,
        rgba: Vec::new(),
        file: name.into(),
    })
}

fn is_unknown(i: &ImageData) -> bool {
    i.rgba.is_empty()
}

#[derive(Clone)]
struct Record {
    id: Id,
    by: u16,
    stamps: [Stamp; 4],
    order: Order,
    gone: bool,
    is: Option<Drawn>,
}

/// Changes on their way to others. Writing it down takes a while if it is much, and can be done anywhere.
#[derive(Clone)]
pub struct Parcel {
    people: Vec<Participant>,
    /// Up to which time everything of whom is in here or was told before.
    cover: Vec<(u16, u32)>,
    notes: Vec<(What, Stamp, Value)>,
    records: Vec<Record>,
    images: Vec<(usize, Name)>,
}

/// How many changes can be told before they are saved, and more.
const LEAP: u32 = 1 << 12;

/// So many strokes go into one message.
const MOST: usize = 2000;

pub struct Merge {
    me: u16,
    /// What was told last is not finished, here and by whom.
    open: bool,
    at_it: HashSet<u16>,
    /// Who has just finished that.
    pub done: HashSet<u16>,
    tag: Tag,
    time: u32,
    /// The numbers of all participants.
    numbers: Vec<u64>,
    /// Up to which time everything of each computer is here.
    seen: HashMap<u16, u32>,
    all: HashMap<Id, Entry>,
    by_key: BTreeMap<(Id, u64), Id>,
    by_order: BTreeSet<(Id, Order, Id)>,
    by_group: HashMap<Id, HashSet<Id>>,
    /// Keys between two others that were given here.
    given: HashSet<u64>,
    top: u32,
    bottom: u32,
    /// What came from others and is not in the drawing here yet, and what is there instead.
    waiting: HashMap<Id, Option<Drawn>>,
    /// The same, in the sequence in which it came. Some may be done already.
    queue: Vec<Id>,
    notes: BTreeMap<What, (Stamp, Value)>,
    /// Layers, places and paper as they were here last, and whether others have changed them since.
    doc: Doc,
    pub new_doc: bool,
    images: HashMap<Name, Weak<ImageData>>,
    names: HashMap<usize, (Weak<ImageData>, Name)>,
    lacking: HashMap<Name, HashSet<Id>>,
    /// Up to which time everything that was done here is really here. After an app has ended without a word, others can
    /// know of more. None: nobody does.
    sure: Option<u32>,
    /// What was done here after this time, somebody who is back has not seen while they changed the drawing, too.
    apart: Option<u32>,
    /// And something of that does not count, because of what they did.
    pub overruled: bool,
}

/// What becomes of a stroke here.
pub struct Change {
    pub id: Id,
    pub by: u16,
    /// As it should be. Its key counts only if it stays where it is.
    pub new: Option<Drawn>,
    /// It needs another key.
    pub moves: bool,
}

impl Merge {
    /// `all`: the whole drawing as it is here, bottom first.
    pub fn new(doc: &Doc, all: &[Drawn]) -> Self {
        let number = doc.people[usize::from(doc.me)].number;
        let hash = number.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_be_bytes();
        let mut m = Self {
            open: false,
            at_it: HashSet::new(),
            done: HashSet::new(),
            me: doc.me,
            tag: [hash[0], hash[1], hash[2]].map(|v| v.max(1)),
            time: 0,
            numbers: Vec::new(),
            seen: HashMap::new(),
            all: HashMap::with_capacity(all.len()),
            by_key: BTreeMap::new(),
            by_order: BTreeSet::new(),
            by_group: HashMap::new(),
            given: HashSet::new(),
            top: MIDDLE,
            bottom: MIDDLE,
            waiting: HashMap::new(),
            queue: Vec::new(),
            notes: BTreeMap::new(),
            doc: Doc {
                layers: Vec::new(),
                ..Doc::default()
            },
            new_doc: false,
            images: HashMap::new(),
            names: HashMap::new(),
            lacking: HashMap::new(),
            sure: None,
            apart: None,
            overruled: false,
        };
        m.know(doc);
        // What was there before anybody shared it is the oldest there is.
        m.note_doc(doc, Stamp::default());
        for d in all {
            m.top += 1;
            let layer = d.stroke().extra().layer;
            let order = Order::nth(m.top, m.tag);
            let e = Entry {
                stamps: [Stamp::default(); 4],
                order: order.clone(),
                gone: false,
                is: None,
                at: None,
                by: doc.me,
            };
            m.all.insert(d.id(), e);
            m.settle(d.id(), layer, d.key & PLACE_BITS, order);
            m.set(d.id(), Some(d.clone()));
        }
        m
    }

    /// Begins with what a first message says. The drawing is still to be opened, see `opened`.
    pub fn join(number: u64, messages: &[Vec<u8>]) -> anyhow::Result<(Self, Doc)> {
        let mut doc = Doc {
            layers: Vec::new(),
            people: Vec::new(),
            ..Doc::default()
        };
        // The list of participants is that of the others, so that ids look the same everywhere.
        let first = messages.first().context("nothing came")?;
        for p in read(first, |p| p.number)?.people {
            doc.people.push(p);
        }
        doc.me = doc.seat(number);
        let mut m = Self::new(&doc, &[]);
        m.notes.clear();
        for b in messages {
            m.take(&mut doc, b)?;
        }
        doc = m.merged_doc(&doc);
        doc.active = doc.layers.last().context("no layer came")?.id;
        m.doc = doc.clone();
        m.new_doc = false;
        Ok((m, doc))
    }

    /// All that is known, to go on with it another time.
    pub fn keep(&mut self, doc: &Doc) -> crate::kept::State {
        crate::kept::State {
            parcels: self.since(doc, &[]),
            time: self.time,
            sure: self.sure,
        }
    }

    pub fn time(&self) -> u32 {
        self.time
    }

    /// Somebody is back who has seen this much, and what they have changed comes now. Returns whether something
    /// was changed here that they do not know, and the other way round.
    pub fn meet_again(&mut self, version: &[(u64, u32)]) -> [bool; 2] {
        let me = self.numbers[usize::from(self.me)];
        let known = version.iter().rfind(|v| v.0 == me).map_or(0, |v| v.1);
        let own = self.seen.get(&self.me).is_some_and(|t| *t > known);
        let new = own && !version.is_empty();
        self.apart = new.then_some(known);
        self.overruled = false;
        let theirs = version.iter().any(|&(who, time)| {
            let at = self.numbers.iter().position(|n| *n == who);
            let seen = at.and_then(|at| self.seen.get(&(at as u16)));
            who != me && time > seen.copied().unwrap_or(0)
        });
        [new, theirs]
    }

    /// They have seen it all by now.
    pub fn have_met(&mut self) {
        (self.apart, self.overruled) = (None, false);
    }

    /// How a stroke looks was changed here while they could not see it.
    fn changed_apart(&self, e: &Entry, part: usize) -> bool {
        let s = e.stamps[part];
        s.who == self.me && self.apart.is_some_and(|t| s.time > t)
    }

    /// These go, because what somebody else has made of them counts.
    pub fn lose(&mut self, ids: &[Id]) {
        let own = |i: &Id| {
            self.all
                .get(i)
                .is_some_and(|e| self.changed_apart(e, SHAPE))
        };
        self.overruled |= ids.iter().any(own);
    }

    /// Goes on with that. `doc` and `all` are the drawing as it is here now, bottom first. Returns what may have been
    /// changed here in the meantime.
    ///
    /// If the drawing is not `sealed`, it is older than what is known. So what is known counts, and only what nobody
    /// knows is new.
    pub fn resume(
        number: u64,
        known: &crate::kept::Known,
        doc: &mut Doc,
        all: &[Drawn],
    ) -> anyhow::Result<(Self, Vec<Id>)> {
        let (mut m, was) = Self::join(number, &known.messages)?;
        for (i, p) in was.people.iter().enumerate() {
            match doc.people.get_mut(i) {
                Some(own) => {
                    ensure!(own.number == p.number, "this is another drawing");
                    // No id is given twice.
                    own.count = own.count.max(p.count);
                }
                None => doc.people.push(*p),
            }
        }
        doc.me = m.me;
        ensure!(
            doc.people[usize::from(doc.me)].number == number,
            "somebody else has drawn here"
        );
        m.know(doc);
        for i in all.iter().filter_map(|d| d.stroke().image()) {
            let name = m.name(&i.data);
            m.bring(name, &i.data);
        }
        (m.queue, m.waiting) = (Vec::new(), HashMap::new());
        let in_order = m.still_in_order(all);
        let mut changed = Vec::new();
        for d in all {
            let id = d.id();
            let Some(e) = m.all.get_mut(&id) else {
                changed.push(id);
                continue;
            };
            let stays = in_order.contains(&id);
            // Another key says that it is somewhere else now.
            let key = if stays { d.key } else { d.key ^ 1 };
            e.is = e.is.take().map(|o| o.with_key(key));
            let same = |o: &Drawn| differs(o, d) == 0;
            let same = !e.gone && e.is.as_ref().is_some_and(same);
            let order = e.order.clone();
            if stays {
                m.settle(id, d.stroke().extra().layer, d.key & PLACE_BITS, order);
            }
            if same {
                continue;
            }
            if known.sealed {
                changed.push(id);
            } else {
                m.waiting.insert(id, Some(d.clone()));
                m.queue.push(id);
            }
        }
        let here: HashSet<Id> = all.iter().map(Drawn::id).collect();
        let gone = |(id, e): &(&Id, &Entry)| !e.gone && !here.contains(id);
        let mut missing: Vec<(Id, bool)> = (m.all.iter())
            .filter(gone)
            .map(|(id, e)| (*id, e.is.as_ref().is_none_or(lacks)))
            .collect();
        missing.sort_unstable();
        for (id, lacks) in missing {
            if known.sealed && !lacks {
                changed.push(id);
                continue;
            }
            m.waiting.insert(id, None);
            // Otherwise its image calls for it.
            if !lacks {
                m.queue.push(id);
            }
        }
        if !known.sealed {
            (m.doc, m.new_doc) = (doc.clone(), true);
        }
        let own = m.seen.get(&m.me).copied().unwrap_or(0);
        m.sure = Some(known.sure.map_or(own, |s| s.min(own)));
        // If the app has ended without a word, others can have seen more than was saved. Nothing new has their times.
        m.time = m.time.max(known.time).saturating_add(LEAP);
        ensure!(m.time < LATEST, "it was shared too often");
        // And nothing new has the id of something that only others know.
        for p in &mut doc.people {
            p.count = p.count.saturating_add(LEAP);
        }
        Ok((m, changed))
    }

    /// Those that follow each other here as they do in what is known: as many as possible.
    fn still_in_order(&self, all: &[Drawn]) -> HashSet<Id> {
        let mut layers: HashMap<Id, Vec<(&Order, Id)>> = HashMap::new();
        for d in all {
            let layer = d.stroke().extra().layer;
            let e = self.all.get(&d.id()).filter(|e| !e.gone);
            let of = |d: &Drawn| d.stroke().extra().layer;
            if let Some(e) = e.filter(|e| e.is.as_ref().is_some_and(|o| of(o) == layer)) {
                layers.entry(layer).or_default().push((&e.order, d.id()));
            }
        }
        let mut out = HashSet::new();
        for all in layers.into_values() {
            // The last one of the best row of each length, and what comes before each in its row.
            let mut last: Vec<usize> = Vec::new();
            let mut before: Vec<Option<usize>> = Vec::with_capacity(all.len());
            for (i, a) in all.iter().enumerate() {
                let n = last.partition_point(|&l| all[l] < *a);
                before.push(n.checked_sub(1).map(|n| last[n]));
                match last.get_mut(n) {
                    Some(l) => *l = i,
                    None => last.push(i),
                }
            }
            let mut at = last.last().copied();
            while let Some(i) = at {
                out.insert(all[i].1);
                at = before[i];
            }
        }
        out
    }

    /// Everything that can be shown already, to open it. Bottom first.
    pub fn strokes(&self, doc: &Doc) -> Vec<Drawn> {
        let mut all: Vec<(u8, &Order, Id, &Drawn)> = Vec::new();
        for (id, e) in &self.all {
            if let Some(d) = e.is.as_ref().filter(|d| !e.gone && !lacks(d)) {
                all.push((doc.rank(d.stroke().extra().layer), &e.order, *id, d));
            }
        }
        all.sort_unstable_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
        all.into_iter().map(|a| a.3.clone()).collect()
    }

    /// These are in the drawing now, with their keys.
    pub fn opened(&mut self, all: &[Drawn]) {
        for d in all {
            self.placed(d.id(), Some(d));
        }
    }

    fn know(&mut self, doc: &Doc) {
        let known = self.numbers.len();
        let new = doc.people.iter().skip(known).map(|p| p.number);
        self.numbers.extend(new);
    }

    fn later(&self, a: Stamp, b: Stamp) -> bool {
        let key = |s: Stamp| (s.time, self.numbers[usize::from(s.who)]);
        key(a) > key(b)
    }

    fn tick(&mut self) -> Stamp {
        self.time += 1;
        self.seen.insert(self.me, self.time);
        Stamp {
            time: self.time,
            who: self.me,
        }
    }

    /// Sets what a stroke is, and with it to which group it belongs and whether its image is missing.
    fn set(&mut self, id: Id, is: Option<Drawn>) {
        let group = |d: &Option<Drawn>| {
            let g = d.as_ref().map(|d| d.stroke().extra().group);
            g.filter(|g| g.is_some())
        };
        let name = |d: &Option<Drawn>| {
            let i = d.as_ref()?.stroke().image()?;
            is_unknown(&i.data).then(|| i.data.file[..].try_into().ok())?
        };
        let e = self.all.get_mut(&id).expect("known");
        let old = std::mem::replace(&mut e.is, is);
        let (from, to) = (group(&old), group(&e.is));
        let (lacked, lacks): (Option<Name>, Option<Name>) = (name(&old), name(&e.is));
        if from != to {
            if let Some(all) = from.and_then(|g| self.by_group.get_mut(&g)) {
                all.remove(&id);
            }
            if let Some(g) = to {
                self.by_group.entry(g).or_default().insert(id);
            }
        }
        if lacked != lacks {
            if let Some(all) = lacked.and_then(|n| self.lacking.get_mut(&n)) {
                all.remove(&id);
            }
            if let Some(n) = lacks {
                self.lacking.entry(n).or_default().insert(id);
            }
        }
    }

    // --- Keys and orders ---

    fn settle(&mut self, id: Id, layer: Id, key: u64, order: Order) {
        self.lift(id);
        self.by_key.insert((layer, key), id);
        self.by_order.insert((layer, order.clone(), id));
        let e = self.all.get_mut(&id).expect("known");
        e.at = Some(Spot { layer, key, order });
    }

    /// It is nowhere for the moment.
    fn lift(&mut self, id: Id) {
        if let Some(s) = self.all.get_mut(&id).and_then(|e| e.at.take()) {
            self.by_key.remove(&(s.layer, s.key));
            self.by_order.remove(&(s.layer, s.order, id));
        }
    }

    /// Gives orders to strokes that got new keys here. They are nowhere at the moment.
    fn order(&mut self, mut moved: Vec<(Id, u64, Id)>) {
        moved.sort_unstable();
        let mut rest = &moved[..];
        while let Some(&(layer, key, _)) = rest.first() {
            let after = (Excluded((layer, key)), Unbounded);
            let next = self.by_key.range(after).next();
            let next = next.filter(|n| n.0.0 == layer).map(|n| (n.0.1, *n.1));
            let same = |m: &&(Id, u64, Id)| m.0 == layer && next.is_none_or(|n| m.1 < n.0);
            let n = rest.iter().take_while(same).count();
            let before = self.by_key.range(..(layer, key)).next_back();
            let before = before.filter(|b| b.0.0 == layer).map(|b| *b.1);
            let of = |id: Id| self.all[&id].at.as_ref().expect("just found").order.clone();
            let (a, b) = (before.map(of), next.map(|n| of(n.1)));
            let mut orders = Vec::with_capacity(n);
            match (a, b) {
                (_, None) => {
                    orders.extend((1..=n as u32).map(|i| Order::nth(self.top + i, self.tag)));
                    self.top += n as u32;
                }
                (None, Some(_)) => {
                    self.bottom -= n as u32;
                    orders.extend((0..n as u32).map(|i| Order::nth(self.bottom + i, self.tag)));
                }
                (Some(a), Some(b)) if a < b => Order::spread(&a, &b, n, self.tag, &mut orders),
                // Both have the same order, and only their ids differ.
                (Some(a), Some(_)) => {
                    let after = (
                        Excluded((
                            layer,
                            a.clone(),
                            Id {
                                who: u16::MAX,
                                n: u32::MAX,
                            },
                        )),
                        Unbounded,
                    );
                    let b = self.by_order.range(after).next();
                    let b = b.filter(|b| b.0 == layer).map(|b| b.1.clone());
                    let b = b.unwrap_or_else(|| Order::nth(self.top + 1, self.tag));
                    Order::spread(&a, &b, n, self.tag, &mut orders);
                }
            }
            for (&(layer, key, id), order) in rest[..n].iter().zip(orders) {
                self.settle(id, layer, key, order.clone());
                self.all.get_mut(&id).expect("known").order = order;
            }
            rest = &rest[n..];
        }
    }

    /// Finds keys for strokes that got new orders elsewhere, in which they follow each other. `top` has as many keys
    /// as there are strokes that nothing is above of. None: there is no room left between two.
    /// `behind` gives a key below everything.
    pub fn keys(
        &mut self,
        ids: &[Id],
        top: impl FnOnce(usize) -> Vec<u64>,
        mut behind: impl FnMut() -> u64,
    ) -> Option<HashMap<Id, u64>> {
        let mut all: Vec<(Id, Order, Id)> = Vec::with_capacity(ids.len());
        for id in ids {
            let e = &self.all[id];
            let layer = e.is.as_ref()?.stroke().extra().layer;
            all.push((layer, e.order.clone(), *id));
        }
        ids.iter().for_each(|&i| self.lift(i));
        all.sort_unstable();
        // The next one that has a key already.
        let next: Vec<Option<u64>> = all
            .iter()
            .map(|a| {
                let after = (Excluded(a.clone()), Unbounded);
                let next = self.by_order.range(after).next().filter(|n| n.0 == a.0);
                next.map(|n| self.all[&n.2].at.as_ref().expect("in the list").key)
            })
            .collect();
        let mut top = top(next.iter().filter(|n| n.is_none()).count()).into_iter();
        let mut keys = HashMap::new();
        for ((layer, order, id), next) in all.into_iter().zip(next) {
            let key = match next {
                None => top.next().expect("one for each") & PLACE_BITS,
                Some(next) => {
                    let place = (layer, order.clone(), id);
                    let before = self.by_order.range(..place).next_back();
                    let before = before.filter(|b| b.0 == layer);
                    match before.map(|b| self.all[&b.2].at.as_ref().expect("in the list").key) {
                        None => behind() & PLACE_BITS,
                        Some(before) => match next.saturating_sub(before) {
                            0 | 1 => return None,
                            // Mostly what comes next is right above it, so not in the middle. One that somebody
                            // had before may come back with an undo.
                            room => {
                                let first = before + (room / 2).min(STEP);
                                let free = |k: &u64| !self.given.contains(k);
                                let key = (first..next).find(free)?;
                                self.given.insert(key);
                                key
                            }
                        },
                    }
                }
            };
            self.settle(id, layer, key, order);
            keys.insert(id, key);
        }
        Some(keys)
    }

    /// All strokes of the layer that this one is in, also those that are gone, bottom first.
    pub fn beside(&self, id: Id) -> Vec<Id> {
        let Some(d) = &self.all[&id].is else {
            return Vec::new();
        };
        let layer = d.stroke().extra().layer;
        let from = (layer, Order([].into()), Id::NONE);
        let all = self.by_order.range(from..).take_while(|o| o.0 == layer);
        all.map(|o| o.2).collect()
    }

    /// They have these keys now.
    pub fn rekeyed(&mut self, ids: &[Id], keys: &[u64]) {
        let mut spots = Vec::with_capacity(ids.len());
        for &id in ids {
            spots.extend(self.all[&id].at.clone());
            self.lift(id);
        }
        for ((&id, s), key) in ids.iter().zip(spots).zip(keys) {
            let key = key & PLACE_BITS;
            self.settle(id, s.layer, key, s.order);
            let e = self.all.get_mut(&id).expect("known");
            e.is = e.is.take().map(|d| d.with_key(key));
            if let Some(Some(d)) = self.waiting.get_mut(&id) {
                *d = d.clone().with_key(key);
            }
        }
    }

    // --- What was changed here ---

    /// `now`: what may have changed here, as it is now, and by whom. None if nothing has.
    /// `sure`: those of which it does not matter whether somebody else has changed them, too.
    /// `open`: something of it is not finished yet, see `is_at_it`.
    pub fn gather(
        &mut self,
        doc: &Doc,
        now: Vec<(Id, Option<Drawn>, u16)>,
        sure: &HashSet<Id>,
        open: bool,
    ) -> Option<Parcel> {
        self.know(doc);
        let stamp = Stamp {
            time: self.time + 1,
            who: self.me,
        };
        let mut told = Vec::new();
        let (mut moved, mut shaped) = (Vec::new(), Vec::new());
        // Changed here while somebody else has deleted it.
        let mut more = HashSet::new();
        for (id, now, by) in now {
            let old = self.all.get(&id);
            let base = match self.waiting.get(&id) {
                Some(b) if !sure.contains(&id) => b.clone(),
                _ => old.filter(|e| !e.gone).and_then(|e| e.is.clone()),
            };
            let parts = match (&base, &now) {
                (None, None) => continue,
                (Some(_), None) => 1 << THERE,
                (Some(b), Some(n)) => differs(b, n),
                // It is new, or it came back.
                (None, Some(n)) => match old.and_then(|e| e.is.as_ref()) {
                    Some(o) => 1 << THERE | differs(o, n),
                    None => 15,
                },
            };
            if parts == 0 {
                if let Some(b) = self.waiting.get_mut(&id).filter(|_| sure.contains(&id)) {
                    *b = now;
                }
                continue;
            }
            let e = self.all.entry(id).or_insert_with(|| Entry {
                stamps: [Stamp::default(); 4],
                order: Order::nth(MIDDLE, [1; 3]),
                gone: true,
                is: None,
                at: None,
                by,
            });
            e.by = by;
            (0..4)
                .filter(|i| parts >> i & 1 != 0)
                .for_each(|i| e.stamps[i] = stamp);
            if parts >> THERE & 1 != 0 {
                e.gone = now.is_none();
            }
            if let Some(n) = &now {
                let new = match &e.is {
                    Some(o) => mixed(o, n, parts & !(1 << THERE)),
                    None => n.clone(),
                };
                let (layer, key) = (n.stroke().extra().layer, n.key & PLACE_BITS);
                let stays = |s: &Spot| (s.layer, s.key) == (layer, key);
                let stays = e.at.as_ref().is_some_and(stays);
                self.set(id, Some(new));
                if !stays {
                    self.lift(id);
                    moved.push((layer, key, id));
                }
            }
            // It came back to where it was, and in the meantime somebody else has put it somewhere else.
            let e = &self.all[&id];
            let elsewhere = |s: &Spot| now.is_some() && s.order != e.order;
            if e.at.as_ref().is_some_and(elsewhere) {
                self.waiting.insert(id, now);
                self.queue.push(id);
            } else if let Some(b) = self.waiting.get_mut(&id) {
                *b = now;
            }
            if parts & (1 << SHAPE | 1 << THERE) != 0 && !self.all[&id].gone {
                shaped.push(id);
            }
            if parts != 1 << THERE {
                more.insert(id);
            }
            told.push(id);
        }
        self.order(moved);
        self.whole_texts(&shaped, stamp, &mut told);
        let notes = self.note_doc(doc, stamp);
        let closes = self.open && !open;
        if told.is_empty() && notes.is_empty() && !closes {
            return None;
        }
        self.open = open;
        self.tick();
        // Told twice, it says that there is more to come. Older versions do not mind that.
        let cover = vec![(self.me, self.time); 1 + usize::from(open)];
        let told = (told.into_iter())
            .map(|id| self.record(id, more.contains(&id)))
            .collect();
        Some(self.parcel(doc, cover, notes, told))
    }

    /// Whoever writes a text or moves it says how all of it is, and that all of it is there. Otherwise letters would be
    /// missing if somebody else writes something shorter at the same time. The same for a card.
    fn whole_texts(&mut self, shaped: &[Id], stamp: Stamp, told: &mut Vec<Id>) {
        let mut seen: HashSet<Id> = HashSet::new();
        let mut known: HashSet<Id> = told.iter().copied().collect();
        for id in shaped {
            let Some(d) = self.all[id].is.as_ref().filter(|_| !seen.contains(id)) else {
                continue;
            };
            let e = d.stroke().extra();
            let is_card = |d: &Drawn| d.stroke().extra().card.is_some();
            let card = e.group.is_some() && self.group(e.group).any(is_card);
            if e.group.is_none() || e.text.is_none() && !card {
                continue;
            }
            let own = self.group(e.group);
            let own = own.filter(|o| card || o.stroke().extra().text == e.text);
            let mut own: Vec<Id> = own.map(Drawn::id).collect();
            // Somebody else has deleted it, but here it is still there and is written on.
            let here = self.by_group.get(&e.group).into_iter().flatten().copied();
            let mut back: Vec<Id> = here
                .filter(|i| self.all[i].gone)
                .filter(|i| match self.waiting.get(i) {
                    Some(Some(b)) => card || b.stroke().extra().text == e.text,
                    _ => false,
                })
                .collect();
            back.sort_unstable();
            for id in &back {
                self.all.get_mut(id).expect("known").gone = false;
            }
            own.extend(back);
            for id in own {
                seen.insert(id);
                // It looks different from what was seen here.
                let is = self.all[&id].is.as_ref();
                let other = |b: &Option<Drawn>| match (b, is) {
                    (Some(b), Some(d)) => differs(b, d) >> SHAPE & 1 != 0,
                    _ => true,
                };
                if self.waiting.get(&id).is_some_and(other) {
                    continue;
                }
                let e = self.all.get_mut(&id).expect("known");
                (e.stamps[THERE], e.stamps[SHAPE]) = (stamp, stamp);
                if known.insert(id) {
                    told.push(id);
                }
            }
        }
    }

    /// `whole`: also what it is like if it is gone.
    fn record(&self, id: Id, whole: bool) -> Record {
        let e = &self.all[&id];
        Record {
            id,
            by: e.by,
            stamps: e.stamps,
            order: e.order.clone(),
            gone: e.gone,
            is: e.is.clone().filter(|_| !e.gone || whole),
        }
    }

    fn parcel(
        &mut self,
        doc: &Doc,
        cover: Vec<(u16, u32)>,
        notes: Vec<(What, Stamp, Value)>,
        records: Vec<Record>,
    ) -> Parcel {
        let mut images = Vec::new();
        for r in &records {
            if let Some(i) = r.is.as_ref().and_then(|d| d.stroke().image()) {
                images.push((Arc::as_ptr(&i.data) as usize, self.name(&i.data)));
            }
        }
        Parcel {
            people: doc.people.clone(),
            cover,
            notes,
            records,
            images,
        }
    }

    /// What somebody has not seen who says so with their `version`. They get all of it, in several messages.
    pub fn since(&mut self, doc: &Doc, version: &[(u64, u32)]) -> Vec<Parcel> {
        self.know(doc);
        let known: HashMap<u64, u32> = version.iter().copied().collect();
        let of = |s: &Stamp| known.get(&self.numbers[usize::from(s.who)]);
        // What was there from the beginning is only known to those who have seen anything at all.
        let new = |s: &Stamp| match of(s) {
            _ if version.is_empty() => true,
            Some(t) => s.time > *t,
            None => s.time > 0,
        };
        let mut ids: Vec<Id> = (self.all.iter())
            .filter(|(_, e)| e.stamps.iter().any(new))
            .map(|a| *a.0)
            .collect();
        // What was made together mostly has ids that follow each other.
        ids.sort_unstable();
        let notes: Vec<_> = (self.notes.iter())
            .filter(|n| new(&n.1.0))
            .map(|(what, (stamp, value))| (*what, *stamp, value.clone()))
            .collect();
        let mut out = Vec::new();
        let mut parts = ids.chunks(MOST);
        let first = parts.next().unwrap_or_default();
        // Whoever deleted it can bring it back, and then it has to be as others have made it since.
        let part = |m: &Self, i: Id| {
            let of = |s: &Stamp| known.get(&m.numbers[usize::from(s.who)]);
            let new = |s: &Stamp| of(s).is_none_or(|t| s.time > *t);
            m.record(
                i,
                !version.is_empty() && m.all[&i].stamps[1..].iter().any(new),
            )
        };
        let records = |m: &Self, ids: &[Id]| ids.iter().map(|&i| part(m, i)).collect();
        let first = records(self, first);
        out.push(self.parcel(doc, Vec::new(), notes, first));
        for p in parts {
            let all = records(self, p);
            out.push(self.parcel(doc, Vec::new(), Vec::new(), all));
        }
        // Only with the last one everything is there.
        let mut cover: Vec<(u16, u32)> = self.seen.iter().map(|s| (*s.0, *s.1)).collect();
        cover.sort_unstable();
        if let Some(p) = out.last_mut() {
            p.cover = cover;
        }
        out
    }

    /// Up to which time everything of whom is here.
    pub fn version(&self) -> Vec<(u64, u32)> {
        let sure = self.sure.unwrap_or(u32::MAX);
        let own = |who: u16, time: u32| if who == self.me { time.min(sure) } else { time };
        let of = |s: (&u16, &u32)| (self.numbers[usize::from(*s.0)], own(*s.0, *s.1));
        let mut all: Vec<_> = self.seen.iter().map(of).collect();
        all.push((0, 0));
        all.sort_unstable();
        // What was really done here comes first, so that they know whether there is something new. The last one counts.
        let own = self.seen.get(&self.me).copied().unwrap_or(0);
        if own > sure {
            all.insert(0, (self.numbers[usize::from(self.me)], own));
        }
        all
    }

    // --- What others have changed ---

    /// Reads a message. Nothing of it is in the drawing yet.
    pub fn take(&mut self, doc: &mut Doc, b: &[u8]) -> anyhow::Result<()> {
        let p = read(b, |p| {
            let at = usize::from(doc.seat(p.number));
            doc.people[at].count = doc.people[at].count.max(p.count);
            at as u64
        })?;
        self.know(doc);
        for (what, stamp, value) in p.notes {
            self.time = self.time.max(stamp.time);
            if let Value::At(o) | Value::View(o, ..) = &value {
                self.reach(o);
            }
            let old = self.notes.get(&what).map(|n| n.0);
            if old.is_none_or(|o| self.later(stamp, o)) {
                self.notes.insert(what, (stamp, value));
                self.new_doc = true;
            }
        }
        for r in p.records {
            self.take_one(r);
        }
        for (i, &(who, time)) in p.cover.iter().enumerate() {
            if p.cover[..i].iter().any(|c| c.0 == who) {
                self.at_it.insert(who);
            } else if self.at_it.remove(&who) {
                self.done.insert(who);
            }
            if who == self.me && self.sure.is_some_and(|s| s <= time) {
                // They have told all that they know of what was done here.
                self.sure = None;
            }
            self.time = self.time.max(time);
            let seen = self.seen.entry(who).or_default();
            *seen = time.max(*seen);
        }
        Ok(())
    }

    /// Somebody writes or erases at the moment, and what is known of that is not how it will stay.
    pub fn is_at_it(&self, who: u16) -> bool {
        self.at_it.contains(&who)
    }

    /// New orders are above and below all that are known.
    fn reach(&mut self, o: &Order) {
        self.top = self.top.max(o.number());
        self.bottom = self.bottom.min(o.number());
    }

    fn take_one(&mut self, r: Record) {
        let latest = r.stamps.iter().map(|s| s.time).max();
        self.time = self.time.max(latest.unwrap_or(0));
        self.reach(&r.order);
        let is = r.is.map(|d| self.with_image(d));
        let Some(e) = self.all.get(&r.id) else {
            let new = is.is_some() && !r.gone;
            let e = Entry {
                stamps: r.stamps,
                order: r.order,
                gone: r.gone,
                is: None,
                at: None,
                by: r.by,
            };
            self.all.insert(r.id, e);
            self.set(r.id, is);
            if new {
                self.waiting.insert(r.id, None);
                self.queue.push(r.id);
            }
            return;
        };
        let mut parts = 0;
        for i in 0..4 {
            parts |= u8::from(self.later(r.stamps[i], e.stamps[i])) << i;
        }
        // Something else was made of it here in the meantime, and that does not count.
        let lost = !e.gone
            && [LOOK, SHAPE].iter().any(|&i| {
                let other = || match (&e.is, &is) {
                    (Some(o), Some(n)) => differs(o, &n.clone().with_key(o.key)) >> i & 1 != 0,
                    _ => false,
                };
                let goes = r.gone && parts >> THERE & 1 != 0;
                self.changed_apart(e, i) && (goes || parts >> i & 1 != 0 && other())
            });
        let shown = e.is.clone().filter(|_| !e.gone);
        // What only one has that is gone here is taken as it is.
        let new = match (&e.is, is) {
            (Some(o), Some(n)) if parts & !(1 << THERE) != 0 => {
                // The key is only of this computer.
                let n = n.with_key(o.key);
                Some(mixed(o, &n, parts & !(1 << THERE)))
            }
            (None, Some(n)) => {
                parts |= 14;
                Some(n)
            }
            _ => None,
        };
        if parts == 0 {
            return;
        }
        let whole = new.is_some() || parts & 14 == 0;
        self.overruled |= lost;
        let e = self.all.get_mut(&r.id).expect("just seen");
        for i in (0..4).filter(|i| parts >> i & 1 != 0 && (whole || *i == THERE)) {
            e.stamps[i] = r.stamps[i];
        }
        if parts >> THERE & 1 != 0 {
            e.gone = r.gone;
        }
        if parts >> ORDER & 1 != 0 && whole {
            e.order = r.order;
        }
        e.by = r.by;
        if new.is_some() {
            self.set(r.id, new);
        }
        if !self.waiting.contains_key(&r.id) {
            self.waiting.insert(r.id, shown);
        }
        self.queue.push(r.id);
    }

    pub fn is_waiting(&self) -> bool {
        self.new_doc || !self.queue.is_empty()
    }

    /// What came from others, about `most` strokes of it. Things that belong together stay together.
    pub fn next(&mut self, most: usize) -> Vec<Id> {
        let group = |id: &Id| {
            let d = self.all[id].is.as_ref();
            d.map(|d| d.stroke().extra().group).filter(|g| g.is_some())
        };
        let mut n = most.min(self.queue.len());
        while n > 0 && n < self.queue.len() {
            let last = group(&self.queue[n - 1]);
            if last.is_none() || last != group(&self.queue[n]) {
                break;
            }
            n += 1;
        }
        let mut seen = HashSet::new();
        let first = self.queue.drain(..n);
        first
            .filter(|i| self.waiting.contains_key(i) && seen.insert(*i))
            .collect()
    }

    /// These may not be in the drawing here as everybody knows them. `here`: those that are there.
    pub fn look_at(&mut self, here: &[Drawn], ids: &HashSet<Id>) {
        let mut ids: Vec<Id> = ids.iter().copied().collect();
        ids.retain(|i| self.all.contains_key(i));
        ids.sort_unstable();
        for id in ids {
            let is = here.iter().find(|d| d.id() == id);
            self.waiting.insert(id, is.cloned());
            self.queue.push(id);
        }
    }

    /// Something of this group has come and is not in the drawing yet.
    pub fn waits_for(&self, g: Id) -> bool {
        let ids = self.by_group.get(&g).into_iter().flatten();
        let mut ids = ids.filter(|i| self.waiting.contains_key(i));
        ids.any(|i| self.all[i].is.as_ref().is_some_and(|d| !lacks(d)))
    }

    /// Letters of this text as everybody knows them, also those that are gone.
    pub fn letters_of(&self, g: Id) -> Vec<Id> {
        let written = |i: &Id| {
            let d = self.all[i].is.as_ref();
            d.is_some_and(|d| d.stroke().extra().text.is_some())
        };
        let ids = self.by_group.get(&g).into_iter().flatten().copied();
        let mut ids: Vec<Id> = ids.filter(written).collect();
        ids.sort_unstable();
        ids
    }

    /// The image of something in this group is still on its way.
    pub fn lacks_for(&self, g: Id) -> bool {
        self.group(g).any(lacks)
    }

    /// They have to wait a little longer.
    pub fn again(&mut self, ids: Vec<Id>) {
        self.queue.splice(..0, ids);
    }

    /// What should become of this one. None: its image is still on the way.
    pub fn wanted(&self, id: Id) -> Option<Change> {
        let e = &self.all[&id];
        let mut new = e.is.clone().filter(|_| !e.gone);
        if let Some(s) = &e.at {
            new = new.map(|d| d.with_key(s.key));
        }
        if new.as_ref().is_some_and(lacks) {
            return None;
        }
        let stays = |d: &Drawn| {
            let layer = d.stroke().extra().layer;
            let same = |s: &Spot| s.layer == layer && s.order == e.order;
            e.at.as_ref().is_some_and(same)
        };
        Some(Change {
            id,
            by: e.by,
            moves: new.as_ref().is_some_and(|d| !stays(d)),
            new,
        })
    }

    /// This is in the drawing now, or not any more.
    pub fn placed(&mut self, id: Id, now: Option<&Drawn>) {
        self.waiting.remove(&id);
        let e = self.all.get_mut(&id).expect("known");
        let Some(d) = now else { return };
        let (layer, key) = (d.stroke().extra().layer, d.key & PLACE_BITS);
        e.is = Some(d.clone());
        let order = e.order.clone();
        let same = |s: &Spot| (s.layer, s.key) == (layer, key) && s.order == order;
        if !e.at.as_ref().is_some_and(same) {
            self.settle(id, layer, key, order);
        }
    }

    // --- Images ---

    fn name(&mut self, i: &Arc<ImageData>) -> Name {
        if is_unknown(i) {
            return i.file[..].try_into().unwrap_or_default();
        }
        let at = Arc::as_ptr(i) as usize;
        // As long as there is a weak one, no other image gets the same address.
        if let Some((_, n)) = self.names.get(&at) {
            return *n;
        }
        let name = *blake3::hash(&i.file).as_bytes();
        self.names.insert(at, (Arc::downgrade(i), name));
        self.images.insert(name, Arc::downgrade(i));
        name
    }

    fn with_image(&self, d: Drawn) -> Drawn {
        let Some(i) = d.stroke().image().filter(|i| is_unknown(&i.data)) else {
            return d;
        };
        match <Name>::try_from(&i.data.file[..])
            .ok()
            .and_then(|n| self.image(&n))
        {
            Some(data) => put_image(&d, &data),
            None => d,
        }
    }

    pub fn image(&self, name: &Name) -> Option<Arc<ImageData>> {
        let last = self.images.get(name).and_then(Weak::upgrade);
        // The same picture can be here several times, and the last one is gone.
        let same = |(i, n): &(Weak<ImageData>, Name)| (n == name).then(|| i.upgrade())?;
        last.or_else(|| self.names.values().find_map(same))
    }

    /// Images that somebody else has to send.
    pub fn lacking(&self) -> impl Iterator<Item = &Name> {
        self.lacking.iter().filter(|l| !l.1.is_empty()).map(|l| l.0)
    }

    /// An image has come. False if it is not what it should be, or nobody needs it.
    pub fn bring(&mut self, name: Name, data: &Arc<ImageData>) -> bool {
        if blake3::hash(&data.file).as_bytes() != &name || is_unknown(data) {
            return false;
        }
        let Some(ids) = self.lacking.remove(&name) else {
            return false;
        };
        self.name(data);
        for id in ids {
            let is = self.all[&id].is.as_ref().map(|d| put_image(d, data));
            self.set(id, is);
            self.queue.push(id);
        }
        true
    }

    // --- Layers, places and paper ---

    /// Notes what is different about them here, and returns it.
    fn note_doc(&mut self, doc: &Doc, stamp: Stamp) -> Vec<(What, Stamp, Value)> {
        let old = &self.doc;
        let names = |d: &Doc| {
            let marks = d
                .marks
                .iter()
                .map(|m| (What::MarkName(m.id), m.name.clone()));
            let layers = d
                .layers
                .iter()
                .map(|l| (What::LayerName(l.id), l.name.clone()));
            marks.chain(layers).collect::<HashMap<What, String>>()
        };
        let same = |a: &Doc, b: &Doc| {
            let layers = (a.layers.iter().map(|l| (l.id, &l.name)))
                .eq(b.layers.iter().map(|l| (l.id, &l.name)));
            layers && a.marks == b.marks && a.pattern == b.pattern
        };
        if !self.notes.is_empty() && same(old, doc) {
            return Vec::new();
        }
        let mut new: Vec<(What, Value)> = Vec::new();
        let (before, after) = (names(old), names(doc));
        for (what, name) in &after {
            if before.get(what) != Some(name) {
                new.push((*what, Value::Name(name.clone())));
            }
        }
        for what in before.keys().filter(|w| !after.contains_key(w)) {
            new.push(match *what {
                What::LayerName(id) => (What::Layer(id), Value::Gone),
                What::MarkName(id) => (What::Mark(id), Value::Gone),
                _ => continue,
            });
        }
        if old.pattern != doc.pattern || self.notes.is_empty() {
            new.push((What::Paper, Value::Paper(doc.pattern as u8)));
        }
        let layers = doc.layers.iter().map(|l| What::Layer(l.id)).collect();
        for (what, o) in self.in_order(layers) {
            new.push((what, Value::At(o)));
        }
        let marks = doc.marks.iter().map(|m| What::Mark(m.id)).collect();
        for (what, o) in self.in_order(marks) {
            let m = doc.marks.iter().find(|m| What::Mark(m.id) == what);
            let m = m.expect("one of them");
            new.push((what, Value::View(o, m.at.clone(), m.cam)));
        }
        self.doc = doc.clone();
        let all = new.into_iter().map(|(what, v)| (what, stamp, v));
        let all: Vec<_> = all.collect();
        for (what, stamp, v) in &all {
            self.notes.insert(*what, (*stamp, v.clone()));
        }
        all
    }

    /// Those that need another order, so that they follow each other like this.
    fn in_order(&mut self, all: Vec<What>) -> Vec<(What, Order)> {
        let of = |w: &What| match self.notes.get(w) {
            Some((_, Value::At(o) | Value::View(o, ..))) => Some(o.clone()),
            _ => None,
        };
        let now: Vec<Option<Order>> = all.iter().map(of).collect();
        let mut out = Vec::new();
        let mut last: Option<Order> = None;
        for (i, what) in all.into_iter().enumerate() {
            let good = |o: &Order| last.as_ref().is_none_or(|l| l < o);
            if let Some(o) = now[i].clone().filter(good) {
                last = Some(o);
                continue;
            }
            let next = now[i + 1..].iter().flatten().filter(|o| good(o)).min();
            let o = match (&last, next) {
                (Some(a), Some(b)) => Order::between(a, b, self.tag),
                (None, Some(_)) => {
                    self.bottom -= 1;
                    Order::nth(self.bottom, self.tag)
                }
                (_, None) => {
                    self.top += 1;
                    Order::nth(self.top, self.tag)
                }
            };
            last = Some(o.clone());
            out.push((what, o));
        }
        out
    }

    /// The layers, places and paper as all together have made them. What is shown and which layer is drawn on is for
    /// everybody on their own.
    pub fn merged_doc(&self, now: &Doc) -> Doc {
        let name = |what: What| match self.notes.get(&what) {
            Some((_, Value::Name(n))) => n.clone(),
            _ => String::new(),
        };
        let (mut layers, mut marks) = (Vec::new(), Vec::new());
        let mut gone: Option<(Stamp, Id)> = None;
        for (what, (stamp, v)) in &self.notes {
            match (*what, v) {
                (What::Layer(id), Value::At(o)) => layers.push((o.clone(), id)),
                (What::Layer(id), _) if gone.is_none_or(|g| self.later(*stamp, g.0)) => {
                    gone = Some((*stamp, id));
                }
                (What::Mark(id), Value::View(o, at, cam)) => {
                    let mark = Mark {
                        id,
                        name: name(What::MarkName(id)),
                        at: at.clone(),
                        cam: *cam,
                    };
                    marks.push((o.clone(), mark));
                }
                _ => {}
            }
        }
        // Two have removed the last two at the same time.
        if let (true, Some(g)) = (layers.is_empty(), gone) {
            layers.push((Order::nth(MIDDLE, self.tag), g.1));
        }
        layers.sort_unstable();
        layers.truncate(MOST_LAYERS);
        marks.sort_by(|a, b| (&a.0, a.1.id).cmp(&(&b.0, b.1.id)));
        let layer = |(_, id): (Order, Id)| {
            let old = now.layers.iter().find(|l| l.id == id);
            Layer {
                id,
                name: name(What::LayerName(id)),
                visible: old.is_none_or(|l| l.visible),
            }
        };
        let mut doc = Doc {
            layers: layers.into_iter().map(layer).collect(),
            marks: marks.into_iter().map(|m| m.1).collect(),
            pattern: match self.notes.get(&What::Paper) {
                Some((_, Value::Paper(n))) => pattern(*n),
                _ => now.pattern,
            },
            ..now.clone()
        };
        if doc.layers.iter().all(|l| l.id != doc.active) {
            let at = usize::from(now.rank(now.active));
            let at = at.saturating_sub(1).min(doc.layers.len().saturating_sub(1));
            doc.active = doc.layers.get(at).map_or(Id::NONE, |l| l.id);
        }
        doc
    }

    /// The board has them like this now.
    pub fn doc_is(&mut self, doc: &Doc) {
        self.doc = doc.clone();
        self.new_doc = false;
    }

    // --- What does not fit together ---

    /// All that is in a group.
    pub fn group(&self, g: Id) -> impl Iterator<Item = &Drawn> {
        let ids = self.by_group.get(&g).into_iter().flatten();
        let all = ids.map(|i| &self.all[i]).filter(|e| !e.gone);
        all.filter_map(|e| e.is.as_ref())
    }

    /// Strokes of a text or a card that have to go because two have changed it at the same time. If one of them has
    /// deleted it, that counts. Otherwise what was written last counts, as a whole.
    /// `long`: how many strokes a text has if none of them is missing.
    pub fn leftovers(&self, g: Id, long: impl Fn(&bench_core::Text) -> usize) -> Vec<Id> {
        let Some(ids) = self.by_group.get(&g) else {
            return Vec::new();
        };
        let written = |d: &Drawn| d.stroke().extra().text.is_some();
        let one = |id: &Id| {
            let e = &self.all[id];
            let d = e.is.as_ref().filter(|d| written(d))?;
            Some((*id, e, d.stroke().extra().text.as_ref()?))
        };
        let all: Vec<_> = ids.iter().filter_map(one).collect();
        let (there, gone): (Vec<_>, Vec<_>) = all.iter().partition(|a| !a.1.gone);
        if there.is_empty() {
            return Vec::new();
        }
        let is_card = |d: &Drawn| d.stroke().extra().card.is_some();
        let card = self.group(g).any(is_card);
        // A text is known by where it begins. A card has a title and a text below it.
        let mut texts: Vec<(&bench_core::Text, Stamp, usize)> = Vec::new();
        for (_, e, text) in &there {
            let when = e.stamps[SHAPE];
            match texts.iter_mut().find(|t| t.0 == *text) {
                Some(t) => {
                    t.1 = if self.later(when, t.1) { when } else { t.1 };
                    t.2 += 1;
                }
                None => texts.push((*text, when, 1)),
            }
        }
        // Two have written the same.
        let latest = |t: &(&bench_core::Text, Stamp, usize)| {
            let own = there
                .iter()
                .filter(|a| a.2 == t.0 && a.1.stamps[SHAPE] == t.1);
            t.2 > long(t.0) && own.count() == long(t.0)
        };
        let twice: Vec<_> = texts.iter().copied().filter(latest).collect();
        texts.sort_by(|a, b| {
            let key = |s: Stamp| (s.time, self.numbers[usize::from(s.who)]);
            let content = || a.0.content.cmp(&b.0.content);
            key(b.1).cmp(&key(a.1)).then_with(content)
        });
        // Or both have changed only some of the letters, and those are there twice, one on the other.
        let double: HashSet<Id> = {
            let too_many = texts
                .iter()
                .filter(|t| t.2 > long(t.0) && !twice.contains(t));
            let mut double = HashSet::new();
            for t in too_many {
                let own = there.iter().filter(|a| a.2 == t.0);
                let mut own: Vec<(Id, &Drawn)> =
                    own.filter_map(|a| Some((a.0, a.1.is.as_ref()?))).collect();
                own.sort_unstable_by_key(|a| a.0);
                let mut seen: Vec<&Drawn> = Vec::new();
                for (id, d) in own {
                    if seen.iter().any(|s| covers(s, d, t.0)) {
                        double.insert(id);
                    } else {
                        seen.push(d);
                    }
                }
            }
            double
        };
        // If two have written the same, only the strokes of the later one count.
        for t in &mut texts {
            let own = there
                .iter()
                .filter(|a| a.2 == t.0 && a.1.stamps[SHAPE] == t.1);
            let one = there
                .iter()
                .filter(|a| a.2 == t.0 && !double.contains(&a.0));
            let one = one.count();
            t.2 = match t.2 > long(t.0) {
                true if one < t.2 => one,
                true => own.count(),
                false => t.2,
            };
        }
        // Letters that are left of what somebody wrote, while others have most of the strokes by now.
        let whole = texts.iter().any(|t| t.2 >= long(t.0));
        // Somebody deleted it, and what is left is what somebody else has added without knowing that.
        let lost = |e: &Entry| e.gone && e.is.as_ref().is_some_and(is_card);
        let no_paper = !card && ids.iter().any(|i| lost(&self.all[i]));
        let deleted = |g: &(Id, &Entry, &bench_core::Text)| {
            let when = g.1.stamps[THERE];
            texts.iter().all(|t| self.later(when, t.1))
        };
        // The same text: somebody deleted it, and only what somebody else has added since is left.
        let rest = |g: &(Id, &Entry, &bench_core::Text)| there.iter().any(|t| t.2 == g.2);
        if no_paper || !whole && gone.iter().any(|g| deleted(g) || !card && rest(g)) {
            let rest = |d: &&Drawn| written(d) || is_card(d);
            return self.group(g).filter(rest).map(Drawn::id).collect();
        }
        let mut good: Vec<&bench_core::Text> = Vec::new();
        for (t, _, n) in texts.iter().copied() {
            let beside = good.iter().all(|g| g.at != t.at);
            if beside && !(card && good.len() >= 2) && (n >= long(t) || !whole) {
                good.push(t);
            }
        }
        let old = |t: &(Id, &Entry, &bench_core::Text)| {
            let older =
                |w: &(&bench_core::Text, Stamp, usize)| w.0 == t.2 && t.1.stamps[SHAPE] != w.1;
            twice.iter().any(older)
        };
        let bad = there
            .iter()
            .filter(|t| !good.contains(&t.2) || old(t) || double.contains(&t.0));
        bad.map(|t| t.0).collect()
    }
}

/// Room between the keys of two strokes, for pieces of the lower one. See `Worlds::cut`.
const STEP: u64 = 1 << 10;

fn lacks(d: &Drawn) -> bool {
    d.stroke().image().is_some_and(|i| is_unknown(&i.data))
}

fn put_image(d: &Drawn, data: &Arc<ImageData>) -> Drawn {
    d.changed(|s| {
        s.set_extra(|e| {
            if let Some(i) = &mut e.image {
                i.data = data.clone();
            }
        });
    })
}

fn pattern(n: u8) -> Pattern {
    match n {
        1 => Pattern::Dots,
        2 => Pattern::Lines,
        3 => Pattern::Squares,
        _ => Pattern::None,
    }
}

// --- As bytes ---
//
//   strokes that are there, as a drawing (see `file`), with its length u32. Of images only the names
//   up to which time everything of whom is known:  how many, then participant and time of each
//   layers, places and paper:  how many, then each
//   strokes:  how many, then of each its id, who changed it, 4 stamps, its order, whether it is gone (1),
//             and whether nothing more is said about it (2). The others come in the sequence of the drawing

impl Parcel {
    /// For versions that count the letters of some texts wrong, and then take away what is too much of them. They get those as
    /// strokes that say nothing. So they see them, and can move and erase them.
    pub fn encode_for_older(mut self) -> Vec<u8> {
        for d in self.records.iter_mut().filter_map(|r| r.is.as_mut()) {
            let text = d.stroke().extra().text.as_ref();
            if text.is_some_and(|t| t.strokes > 0 || t.form.is_some()) {
                *d = d.changed(|s| s.set_extra(|e| e.text = None));
            }
        }
        self.encode()
    }

    /// `letters`: whoever gets it counts like this version.
    pub fn encode_as(self, letters: bool) -> Vec<u8> {
        if letters {
            self.encode()
        } else {
            self.encode_for_older()
        }
    }

    pub fn encode(self) -> Vec<u8> {
        let mut stubs: HashMap<Name, Arc<ImageData>> = HashMap::new();
        let names: HashMap<usize, Name> = self.images.into_iter().collect();
        let mut layers: Vec<Layer> = Vec::new();
        let mut strokes = Vec::new();
        for d in self.records.iter().filter_map(|r| r.is.as_ref()) {
            let id = d.stroke().extra().layer;
            if layers.iter().all(|l| l.id != id) {
                let name = String::new();
                layers.push(Layer {
                    id,
                    name,
                    visible: true,
                });
            }
            let name = d
                .stroke()
                .image()
                .map(|i| names[&(Arc::as_ptr(&i.data) as usize)]);
            strokes.push(match name {
                Some(n) => put_image(d, stubs.entry(n).or_insert_with(|| unknown(n))),
                None => d.clone(),
            });
        }
        if layers.is_empty() {
            layers = Doc::default().layers;
        }
        let root = Place::root();
        let cam = Camera {
            center: [0.0; 2],
            zoom: 1.0,
        };
        let doc = Doc {
            active: layers[0].id,
            layers,
            people: self.people,
            ..Doc::default()
        };
        let b = file::encode(&strokes, &root, cam, &doc);
        let mut out = Vec::with_capacity(b.len() + self.records.len() * 40 + 64);
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(b);
        let o = &mut out;
        put(o, self.cover.len() as u64);
        for (who, time) in self.cover {
            put(o, who.into());
            put(o, time.into());
        }
        put(o, self.notes.len() as u64);
        for (what, stamp, value) in self.notes {
            let (kind, id) = match what {
                What::Layer(i) => (0, i),
                What::LayerName(i) => (1, i),
                What::Mark(i) => (2, i),
                What::MarkName(i) => (3, i),
                What::Paper => (4, Id::NONE),
            };
            o.push(kind);
            put_id(o, id);
            put_stamp(o, stamp);
            match value {
                Value::Gone => o.push(0),
                Value::At(at) => {
                    o.push(1);
                    list(o, &at.0);
                }
                Value::View(at, place, cam) => {
                    o.push(2);
                    list(o, &at.0);
                    put_place(o, &place);
                    let all = [cam.center[0], cam.center[1], cam.zoom];
                    all.iter().for_each(|v| o.extend(v.to_le_bytes()));
                }
                Value::Name(n) => {
                    o.push(3);
                    list(o, n.as_bytes());
                }
                Value::Paper(n) => o.extend([4, n]),
            }
        }
        put(o, self.records.len() as u64);
        for r in &self.records {
            put_id(o, r.id);
            put(o, r.by.into());
            r.stamps.iter().for_each(|s| put_stamp(o, *s));
            list(o, &r.order.0);
            debug_assert!(r.gone || r.is.is_some());
            o.push(u8::from(r.gone) | u8::from(r.is.is_none()) << 1);
        }
        out
    }
}

pub fn put(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn list(out: &mut Vec<u8>, b: &[u8]) {
    put(out, b.len() as u64);
    out.extend(b);
}

fn put_id(out: &mut Vec<u8>, id: Id) {
    put(out, id.who.into());
    put(out, id.n.into());
}

fn put_stamp(out: &mut Vec<u8>, s: Stamp) {
    put(out, s.who.into());
    put(out, s.time.into());
}

pub fn put_place(out: &mut Vec<u8>, p: &Place) {
    out.extend(p.depth.to_le_bytes());
    p.cell_bytes().iter().for_each(|b| list(out, b));
}

/// Reads what may come from anybody.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn bytes(&mut self, n: usize) -> anyhow::Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).context("a message ends early")?;
        self.0 = b;
        Ok(a)
    }

    pub fn array<const N: usize>(&mut self) -> anyhow::Result<[u8; N]> {
        Ok(self.bytes(N)?.try_into()?)
    }

    pub fn whole(&mut self) -> anyhow::Result<u64> {
        let mut v = 0u64;
        for i in 0..9 {
            let [b] = self.array()?;
            v |= u64::from(b & 127) << (7 * i);
            if b < 128 {
                return Ok(v);
            }
        }
        bail!("a number is too long")
    }

    pub fn list(&mut self) -> anyhow::Result<&'a [u8]> {
        let n = usize::try_from(self.whole()?)?;
        self.bytes(n)
    }

    pub fn text(&mut self, most: usize) -> anyhow::Result<String> {
        let text = String::from_utf8_lossy(self.list()?);
        Ok(text
            .chars()
            .filter(|c| !c.is_control())
            .take(most)
            .collect())
    }

    pub fn f64(&mut self) -> anyhow::Result<f64> {
        let v = f64::from_le_bytes(self.array()?);
        ensure!(v.is_finite(), "a number is not finite");
        Ok(v)
    }

    pub fn place(&mut self) -> anyhow::Result<Place> {
        let depth = i32::from_le_bytes(self.array()?);
        let cell = [self.list()?, self.list()?];
        Place::from_bytes(depth, cell).context("a place is out of reach")
    }

    pub fn camera(&mut self) -> anyhow::Result<Camera> {
        let cam = Camera {
            center: [self.f64()?, self.f64()?],
            zoom: self.f64()?,
        };
        let near = cam.center.iter().all(|v| v.abs() < 1e13);
        ensure!(
            near && (1e-3..=1e5).contains(&cam.zoom),
            "a view is out of reach"
        );
        Ok(cam)
    }

    fn order(&mut self) -> anyhow::Result<Order> {
        let o = Order(self.list()?.into());
        ensure!(o.is_good(), "an order is damaged");
        Ok(o)
    }

    fn who(&mut self, seats: &[u16]) -> anyhow::Result<u16> {
        let who = usize::try_from(self.whole()?)?;
        seats.get(who).copied().context("a participant is missing")
    }

    fn id(&mut self, seats: &[u16]) -> anyhow::Result<Id> {
        let who = self.who(seats)?;
        let n = u32::try_from(self.whole()?)?;
        ensure!(n < LATEST, "an id is damaged");
        Ok(if n == 0 { Id::NONE } else { Id { who, n } })
    }

    fn time(&mut self) -> anyhow::Result<u32> {
        let time = u32::try_from(self.whole()?)?;
        ensure!(time < LATEST, "a time is damaged");
        Ok(time)
    }

    fn stamp(&mut self, seats: &[u16]) -> anyhow::Result<Stamp> {
        Ok(Stamp {
            who: self.who(seats)?,
            time: self.time()?,
        })
    }
}

/// `seat`: at which place of the list here somebody is.
fn read(b: &[u8], mut seat: impl FnMut(&Participant) -> u64) -> anyhow::Result<Parcel> {
    let mut r = Reader(b);
    let n = u32::from_le_bytes(r.array()?);
    let d = file::decode_names(r.bytes(n as usize)?)?;
    // First everything is read, so that a damaged message changes nothing.
    let all: Vec<u16> = (0..d.doc.people.len() as u16).collect();
    let body = r.0;
    read_rest(&mut Reader(body), &all, d.strokes.len())?;
    let seats: Vec<u16> = d.doc.people.iter().map(|p| seat(p) as u16).collect();
    let (cover, notes, mut records) = read_rest(&mut Reader(body), &seats, d.strokes.len())?;
    let same = seats == all;
    let mut strokes = d.strokes.into_iter();
    for r in records.iter_mut().filter(|r| !r.1).map(|r| &mut r.0) {
        let (place, mut s) = strokes.next().context("a stroke is missing")?;
        let of = |id: Id| {
            let who = seats[usize::from(id.who)];
            if id.is_none() { id } else { Id { who, ..id } }
        };
        ensure!(of(s.id) == r.id, "a stroke has another id");
        if !same {
            s.id = r.id;
            s.set_extra(|e| {
                (e.layer, e.group) = (of(e.layer), of(e.group));
                if let Some(a) = &mut e.arrow {
                    (a.from, a.to) = (of(a.from), of(a.to));
                }
                if let Some(c) = &mut e.card {
                    let on = of(c.on);
                    Arc::make_mut(c).on = on;
                }
            });
        }
        r.is = Some(Drawn::new(place, s));
    }
    Ok(Parcel {
        people: d.doc.people,
        cover,
        notes,
        records: records.into_iter().map(|r| r.0).collect(),
        images: Vec::new(),
    })
}

type Rest = (
    Vec<(u16, u32)>,
    Vec<(What, Stamp, Value)>,
    // Whether only that it is gone is told.
    Vec<(Record, bool)>,
);

fn read_rest(r: &mut Reader, seats: &[u16], strokes: usize) -> anyhow::Result<Rest> {
    let mut cover = Vec::new();
    for _ in 0..r.whole()? {
        cover.push((r.who(seats)?, r.time()?));
    }
    let mut notes = Vec::new();
    for _ in 0..r.whole()? {
        let [kind] = r.array()?;
        let id = r.id(seats)?;
        let what = match kind {
            0 => What::Layer(id),
            1 => What::LayerName(id),
            2 => What::Mark(id),
            3 => What::MarkName(id),
            4 => What::Paper,
            _ => bail!("a message is damaged"),
        };
        let stamp = r.stamp(seats)?;
        let value = match (r.array()?, what) {
            ([0], What::Layer(_) | What::Mark(_)) => Value::Gone,
            ([1], What::Layer(_)) => Value::At(r.order()?),
            ([2], What::Mark(_)) => Value::View(r.order()?, r.place()?, r.camera()?),
            ([3], What::LayerName(_) | What::MarkName(_)) => Value::Name(r.text(200)?),
            ([4], What::Paper) => Value::Paper(r.array::<1>()?[0]),
            _ => bail!("a message is damaged"),
        };
        notes.push((what, stamp, value));
    }
    let mut records = Vec::new();
    let mut there = 0;
    for _ in 0..r.whole()? {
        let id = r.id(seats)?;
        ensure!(id.is_some(), "a stroke has no id");
        let by = r.who(seats)?;
        let stamps = [
            r.stamp(seats)?,
            r.stamp(seats)?,
            r.stamp(seats)?,
            r.stamp(seats)?,
        ];
        let order = r.order()?;
        let [kind] = r.array()?;
        ensure!(matches!(kind, 0 | 1 | 3), "a message is damaged");
        there += usize::from(kind & 2 == 0);
        let record = Record {
            id,
            by,
            stamps,
            order,
            gone: kind & 1 != 0,
            is: None,
        };
        records.push((record, kind & 2 != 0));
    }
    ensure!(r.0.is_empty() && there == strokes, "a message is damaged");
    Ok((cover, notes, records))
}

#[cfg(any(test, feature = "trial"))]
impl Merge {
    pub fn groups(&self) -> impl Iterator<Item = Id> {
        self.by_group.keys().copied()
    }

    /// All that is known of a group, to find mistakes.
    pub fn say(&self, g: Id) -> String {
        let mut all: Vec<_> = self.by_group.get(&g).into_iter().flatten().collect();
        all.sort();
        let one = |id: &&Id| {
            let e = &self.all[*id];
            let s = e.stamps.map(|s| format!("{}/{}", s.time, s.who)).join(" ");
            let text = e.is.as_ref().and_then(|d| d.stroke().extra().text.as_ref());
            let text = text.map(|t| (&t.content, t.at));
            let locked = e.is.as_ref().is_some_and(|d| d.stroke().extra().locked);
            let waits = self.waiting.contains_key(id);
            format!(
                "{id} gone {} [{s}] {text:?} locked {locked} waits {waits}",
                e.gone
            )
        };
        all.iter().map(one).collect::<Vec<_>>().join("\n")
    }
}
