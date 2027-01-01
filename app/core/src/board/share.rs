//! One drawing that people have on several computers at the same time. How several copies become the same again is
//! in `merge`, and here that meets the board: what was changed here goes out once it is let go, and what comes
//! waits for the hand, as with all others.

use super::others::TIME;
use super::writing::Typing;
use super::writing::letters_in;
use super::{Board, GAP_PT, keys_of, with, words_beside};
use crate::change::{ORDER, PLACE_BITS, SHAPE, THERE, differs};
use crate::merge::{Change, Merge, Name, Parcel};
use crate::store::Picture;
use backend_capsule::{Drawn, TileRenderer};
use bench_core::{Id, ImageData, deep::Place};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// So many strokes of others come at once.
const MANY: usize = 400;
/// Seconds between two times that something is told that is not finished, and so many points in a second at most.
const AGAIN: f64 = 0.12;
const RATE: f64 = 20_000.0;
/// So many seconds after somebody has come back, what comes from them is what they did before.
const SETTLES: f64 = 10.0;

pub struct Shared {
    pub merge: Merge,
    /// The drawing is from this computer. It sees to it that everything fits together.
    host: bool,
    /// What may have changed here, and by whom.
    pub(super) changed: HashMap<Id, u16>,
    /// Groups that others have changed, and arrows among that.
    untidy: HashSet<Id>,
    arrows: HashSet<Id>,
    /// What was told of something that is written or erased here right now, and when more of it is told.
    open: HashSet<Id>,
    /// Texts that several have written, and that are here as all of them have made them.
    pub(super) whole: HashSet<Id>,
    next: f64,
    /// Somebody can hear what is changed here, and what they have not heard yet.
    pub live: bool,
    untold: Vec<Parcel>,
    /// The drawing as it was here before somebody came back who had changed it, too, and how long that may matter.
    mine: Option<(Box<Picture>, f64)>,
}

impl Shared {
    fn new(merge: Merge, host: bool) -> Self {
        Self {
            merge,
            host,
            changed: HashMap::new(),
            untidy: HashSet::new(),
            arrows: HashSet::new(),
            open: HashSet::new(),
            whole: HashSet::new(),
            next: 0.0,
            live: false,
            untold: Vec::new(),
            mine: None,
        }
    }

    /// Something has still to go out or to come in, or to be set right.
    #[cfg(any(test, feature = "trial"))]
    pub fn is_busy(&self) -> bool {
        self.merge.is_waiting()
            || !self.changed.is_empty()
            || !self.untidy.is_empty()
            || !self.open.is_empty()
    }
}

impl Shared {
    /// These are not changed by anybody here any more.
    pub(super) fn forget(&mut self, ids: &HashSet<Id>) {
        self.changed.retain(|i, _| !ids.contains(i));
        self.open.retain(|i| !ids.contains(i));
    }
}

impl Board {
    /// From here on others can have this drawing, too.
    pub fn share(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.land_change(r)?;
        self.end_typing(r)?;
        let all = self.rest().picture(r).strokes;
        let merge = Merge::new(&self.doc, &all);
        self.shared = Some(Shared::new(merge, true));
        Ok(())
    }

    /// From here on it is only here. Who one was among the others stays with the drawing as long as it is open.
    pub fn unshare(&mut self) {
        self.write_alone();
        self.shared = None;
    }

    /// Goes on with a drawing that was shared before, whoever is there now. It is open already.
    pub fn resume(
        &mut self,
        known: &crate::kept::Known,
        host: bool,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let all = self.rest().picture(r).strokes;
        let (merge, changed) = Merge::resume(self.number(), known, &mut self.doc, &all)?;
        let mut s = Shared::new(merge, host);
        let me = self.doc.me;
        s.changed.extend(changed.into_iter().map(|id| (id, me)));
        self.shared = Some(s);
        Ok(())
    }

    /// What everybody has seen, to go on with it another time. None: it does not fit to the drawing at the moment.
    pub(super) fn keep(&mut self, r: &TileRenderer) -> Option<crate::kept::State> {
        if self.is_at_it() || self.shared.as_ref()?.merge.is_waiting() {
            return None;
        }
        let new = self.gather(r);
        let s = self.shared.as_mut()?;
        s.untold.extend(new.filter(|_| s.live));
        Some(s.merge.keep(&self.doc))
    }

    /// What was changed here, for the others.
    pub fn news(&mut self, r: &TileRenderer) -> Vec<Parcel> {
        let new = self.gather(r);
        let Some(s) = &mut self.shared else {
            return Vec::new();
        };
        s.live = true;
        let mut all = std::mem::take(&mut s.untold);
        all.extend(new);
        all
    }

    /// Somebody is back who has seen this much. What was changed here since is told already. Returns whether
    /// there is something, and whether they have changed something as well.
    pub fn meet_again(&mut self, version: &[(u64, u32)], r: &mut TileRenderer) -> [bool; 2] {
        let Some(s) = &mut self.shared else {
            return [false; 2];
        };
        s.mine = None;
        let new = s.merge.meet_again(version);
        if new[0] {
            let picture = Box::new(self.rest().picture(r));
            let until = self.now + SETTLES;
            if let Some(s) = &mut self.shared {
                s.mine = Some((picture, until));
            }
        }
        new
    }

    /// Something that was done here does not count, because the others have made something else of the same. Returns the
    /// drawing as it was here before that, once.
    pub fn overruled(&mut self) -> Option<Box<Picture>> {
        let s = self.shared.as_mut()?;
        let over = s.mine.as_ref().is_some_and(|m| self.now > m.1) && !s.merge.is_waiting();
        if !s.merge.overruled && !over {
            return None;
        }
        let mine = s.mine.take().filter(|_| s.merge.overruled);
        s.merge.have_met();
        mine.map(|m| m.0)
    }

    /// Nobody hears it any more. They get it when they come again.
    pub fn is_alone(&mut self) {
        if let Some(s) = &mut self.shared {
            (s.live, s.untold) = (false, Vec::new());
        }
        self.write_alone();
    }

    /// The drawing of somebody else was just opened.
    pub fn joined(&mut self, mut merge: Merge, r: &mut TileRenderer) {
        merge.opened(&r.document());
        self.shared = Some(Shared::new(merge, false));
    }

    /// What was changed here since the last time, for the others.
    pub fn gather(&mut self, r: &TileRenderer) -> Option<Parcel> {
        let mut shared = self.shared.take()?;
        let open = self.is_at_it();
        let due = open && self.now >= shared.next;
        let mut ends = false;
        // Only told while they were not finished.
        let mut halves = HashSet::new();
        if !shared.open.is_empty() && (due || !open) {
            // What is not worked on any more is how it is now, however that has ended. It is told at once, also if it
            // is already in the hand again: half of a text would be taken for something that is left over.
            let still = self.worked_on();
            let me = self.doc.me;
            for id in shared.open.extract_if(|i| !still.contains(i)) {
                shared.changed.entry(id).or_insert_with(|| {
                    halves.insert(id);
                    me
                });
                ends = true;
            }
        }
        // Written alone until now, and from here on with others: that goes from letter to letter, and only whoever
        // holds the pen tells strokes, and all of them.
        let back = self.typing.as_ref().filter(|t| !t.holds_pen());
        let mut now = Vec::with_capacity(shared.changed.len());
        shared.changed.retain(|&id, &mut by| {
            let d = self.find(id, r);
            let held = match &d {
                Some(d) => self.in_hand(d),
                None => self.is_away(&[id]),
            };
            let bent = self.held.as_ref().map(|h| &h.old);
            if !held {
                now.push((id, d, by));
            } else if let Some(t) = back.filter(|t| t.has(id)) {
                // But what was finished before the text was opened again is told as it was then.
                if !halves.contains(&id) {
                    let old = t.before().iter().find(|d| d.id() == id);
                    now.push((id, old.cloned(), by));
                }
                return false;
            } else if ends && !open {
                let bent = bent.filter(|d| d.id() == id).cloned();
                now.push((id, bent.or(d), by));
            }
            held && !(ends && !open)
        });
        // Whatever others have told of the letters in the meantime, it is in here already.
        let mut sure: HashSet<Id> = HashSet::new();
        for g in std::mem::take(&mut shared.whole) {
            let t = self.typing.as_ref().filter(|t| t.group() == g);
            let as_it_was = |id: Id| match t.filter(|t| t.has(id)) {
                Some(t) => t.before().iter().find(|d| d.id() == id).cloned(),
                None => self.find(id, r),
            };
            let ids = shared.merge.letters_of(g);
            let known: HashSet<Id> = now.iter().map(|n| n.0).collect();
            sure.extend(&ids);
            let rest = ids.into_iter().filter(|i| !known.contains(i));
            now.extend(rest.map(|id| (id, as_it_was(id), self.doc.me)));
        }
        if due {
            let mut all = self.unfinished(r);
            if let Some(t) = self.typing.as_ref().filter(|t| t.shared.is_some()) {
                let known: HashSet<Id> = all.iter().map(|a| a.0).collect();
                let ids = shared.merge.letters_of(t.group());
                sure.extend(&ids);
                now.retain(|n| !sure.contains(&n.0));
                let rest = ids.into_iter().filter(|i| !known.contains(i));
                all.extend(rest.map(|i| (i, None)));
            }
            let points = |d: &Drawn| d.stroke().points.len();
            let points: usize = all.iter().filter_map(|a| a.1.as_ref()).map(points).sum();
            shared.next = self.now + AGAIN.max(points as f64 / RATE);
            shared.open.extend(all.iter().map(|a| a.0));
            now.extend(all.into_iter().map(|(id, d)| (id, d, self.doc.me)));
        }
        let out = shared.merge.gather(&self.doc, now, &sure, open);
        self.shared = Some(shared);
        out
    }

    /// Something is being written or erased here, and others can already see how far that is.
    fn is_at_it(&self) -> bool {
        self.typing.as_ref().is_some_and(Typing::holds_pen)
            || self.erasing.as_ref().is_some_and(|e| !e.gone.is_empty())
    }

    /// The ids of all of that, also of what is not there any more.
    fn worked_on(&self) -> HashSet<Id> {
        let erased = self
            .erasing
            .iter()
            .flat_map(|e| e.left.iter().chain(&e.gone));
        let typing = || self.typing.iter().filter(|t| t.holds_pen());
        let before = typing().flat_map(|t| t.before());
        let typed = typing().flat_map(|t| t.ids());
        erased.chain(before).map(Drawn::id).chain(typed).collect()
    }

    /// All of that as it is at the moment. None: it is not there any more.
    fn unfinished(&self, r: &TileRenderer) -> Vec<(Id, Option<Drawn>)> {
        let (mut there, mut before) = (Vec::new(), Vec::new());
        if let Some(e) = &self.erasing {
            there.extend(e.left.iter().cloned());
            before.extend(&e.gone);
        }
        if let Some(t) = self.typing.as_ref().filter(|t| t.holds_pen()) {
            there.extend(self.being_bent(r).unwrap_or_else(|| t.as_drawn(r)));
            before.extend(t.before());
        }
        let ids: HashSet<Id> = there.iter().map(Drawn::id).collect();
        let gone = before.into_iter().map(Drawn::id);
        let gone = gone.filter(|i| !ids.contains(i)).map(|i| (i, None));
        let mut all: Vec<_> = gone.collect();
        all.extend(there.into_iter().map(|d| (d.id(), Some(d))));
        all
    }

    /// Somebody else is writing or erasing: what comes from them will not stay like that.
    pub fn others_are_at_it(&self) -> bool {
        let shared = self.shared.as_ref();
        shared.is_some_and(|s| self.any_at_it(s))
    }

    fn any_at_it(&self, s: &Shared) -> bool {
        self.others.who().any(|who| s.merge.is_at_it(who))
    }

    /// Puts into the drawing what others have changed, as much as there is time for.
    pub(super) fn bring_in(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some(mut s) = self.shared.take() else {
            return Ok(());
        };
        let done = self.bring_all(&mut s, r);
        self.shared = Some(s);
        done
    }

    fn bring_all(&mut self, s: &mut Shared, r: &mut TileRenderer) -> anyhow::Result<()> {
        if !s.merge.is_waiting() && s.untidy.is_empty() && s.arrows.is_empty() {
            return Ok(());
        }
        if r.gathers() {
            self.others.late = true;
            return Ok(());
        }
        if s.merge.new_doc && !self.drawing() {
            let doc = s.merge.merged_doc(&self.doc);
            s.merge.doc_is(&doc);
            if doc != self.doc {
                self.doc = doc;
                self.shared_layers(r);
                self.changes += 1;
            }
        }
        let start = Instant::now();
        let mut left = Vec::new();
        while start.elapsed() < TIME {
            let ids = s.merge.next(MANY);
            if ids.is_empty() {
                break;
            }
            left.extend(self.bring_some(s, ids, r)?);
        }
        self.others.late |= s.merge.is_waiting();
        s.merge.again(left);
        if s.host {
            self.tidy(s, r)?;
        } else {
            s.untidy.clear();
            s.arrows.clear();
        }
        self.look.can_undo = !self.history.of(self.doc.me, 0).is_empty();
        Ok(())
    }

    fn shared_layers(&mut self, r: &mut TileRenderer) {
        // It takes the board as it is, without what is shared: nobody has changed a stroke.
        self.sync_for(false, r);
    }

    /// Returns those that are in the hand here.
    fn bring_some(
        &mut self,
        s: &mut Shared,
        ids: Vec<Id>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<Id>> {
        let mut left = Vec::new();
        let mut all: Vec<(Change, Option<Drawn>)> = Vec::with_capacity(ids.len());
        for id in ids {
            // Its image comes later, and calls for it again.
            match s.merge.wanted(id) {
                // First goes out what was changed here, or it would be lost.
                Some(_) if s.changed.contains_key(&id) => left.push(id),
                Some(c) => all.push((c, self.find(id, r))),
                None => {}
            }
        }
        if self.drawing() {
            let held = |(c, now): &(Change, Option<Drawn>)| match now {
                Some(d) => self.in_hand(d),
                None => self.is_away(&[c.id]) || c.new.as_ref().is_some_and(|d| self.in_hand(d)),
            };
            let held: Vec<bool> = all.iter().map(held).collect();
            let group =
                |d: &Option<Drawn>| d.as_ref().map_or(Id::NONE, |d| d.stroke().extra().group);
            let mut groups: HashSet<Id> = HashSet::new();
            for ((c, now), _) in all.iter().zip(&held).filter(|h| *h.1) {
                groups.extend([group(&c.new), group(now)].iter().filter(|g| g.is_some()));
            }
            let mut held = held.into_iter();
            all.retain(|(c, now)| {
                let with = groups.contains(&group(&c.new)) || groups.contains(&group(now));
                let waits = held.next() == Some(true) || with;
                if waits {
                    left.push(c.id);
                }
                !waits
            });
        }
        // Above and below what they come.
        let moved: Vec<Id> = all.iter().filter(|a| a.0.moves).map(|a| a.0.id).collect();
        let mut keys = HashMap::new();
        if !moved.is_empty() {
            let r = std::cell::RefCell::new(&mut *r);
            let front = |n: usize| r.borrow_mut().keys_at_end(n, 0, true);
            let behind = || r.borrow_mut().keys_at_end(1, 0, false)[0];
            match s.merge.keys(&moved, front, behind) {
                Some(k) => keys = k,
                None => {
                    let r = r.into_inner();
                    left.extend(all.iter().map(|a| a.0.id));
                    if !self.drawing() {
                        self.make_room(s, &moved, r)?;
                    }
                    self.others.late = true;
                    return Ok(left);
                }
            }
        }
        if all.iter().any(|a| a.0.new.is_some()) {
            self.blank = None;
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut told: Vec<(u16, Vec<Drawn>)> = Vec::new();
        let (mut by, mut calm): (HashSet<u16>, HashSet<u16>) = Default::default();
        for (c, now) in all {
            let new = c.new.map(|d| {
                let key = keys.get(&c.id).copied().unwrap_or(d.key & PLACE_BITS);
                self.placed(d.with_key(key))
            });
            s.merge.placed(c.id, new.as_ref());
            let parts = match (&now, &new) {
                (None, None) => 0,
                (Some(a), Some(b)) => differs(a, b) | u8::from(a.key != b.key) << ORDER,
                _ => 1 << THERE,
            };
            if parts == 0 {
                continue;
            }
            for i in (0..4).filter(|i| parts >> i & 1 != 0) {
                self.history.touched(c.by, c.id, i);
            }
            for d in now.iter().chain(&new) {
                s.untidy.insert(d.stroke().extra().group);
                if let Some(a) = d.stroke().extra().arrow {
                    s.arrows.insert(d.id());
                    s.untidy.extend([a.from, a.to]);
                }
            }
            // Whoever has seen how it was drawn knows that it is new.
            if let Some(d) = new.as_ref().filter(|d| !self.has_grown(d.id())) {
                match told.last_mut().filter(|t| t.0 == c.by) {
                    Some(t) => t.1.push(d.clone()),
                    None => told.push((c.by, vec![d.clone()])),
                }
            }
            by.extend(new.is_some().then_some(c.by));
            if self.has_come(c.by, c.id) {
                calm.insert(c.by);
            }
            before.extend(now);
            after.extend(new);
        }
        let done = match s.merge.is_waiting() {
            true => s.merge.done.clone(),
            false => std::mem::take(&mut s.merge.done),
        };
        if before.is_empty() && after.is_empty() {
            return Ok(left);
        }
        self.show_theirs(&before, after, r)?;
        for who in by {
            self.others.acted.insert(who, self.changes);
        }
        for (who, strokes) in told {
            // One could see how it became like that.
            let seen = s.merge.is_at_it(who) || done.contains(&who);
            let step = calm.contains(&who) || seen;
            self.others.tell(who, &strokes, step);
        }
        Ok(left)
    }

    /// Replaces strokes without that being a step of anybody here.
    fn show_theirs(
        &mut self,
        before: &[Drawn],
        after: Vec<Drawn>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let seen = |d: &Drawn| self.doc.is_visible(d.stroke().extra().layer);
        let (mut shown, hidden): (Vec<_>, Vec<_>) = after.into_iter().partition(seen);
        shown.sort_by_key(|d| d.key);
        if !self.hidden.is_empty() {
            let gone: HashSet<Id> = before.iter().map(Drawn::id).collect();
            self.hidden.retain(|d| !gone.contains(&d.id()));
        }
        // First what was there goes: a stroke that only gets into a hidden layer can keep its key.
        self.take_in(before, &shown, r)?;
        if !hidden.is_empty() {
            // As in `do_deed`: their keys are taken only once the renderer has had them.
            r.take_in(&[], &hidden)?;
            r.take_in(&keys_of(&hidden), &[])?;
        }
        self.know(shown.iter().chain(&hidden));
        self.others
            .forget(before.iter(), shown.iter().chain(&hidden));
        self.hidden.extend(hidden);
        self.changes += 1;
        Ok(())
    }

    /// Gives new keys to everything in the layers of these strokes, because there are none left between two.
    fn make_room(
        &mut self,
        s: &mut Shared,
        moved: &[Id],
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let mut done: HashSet<Id> = HashSet::new();
        let mut new: HashMap<Id, u64> = HashMap::new();
        for &id in moved {
            if done.contains(&id) {
                continue;
            }
            let ids = s.merge.beside(id);
            done.extend(&ids);
            done.insert(id);
            let keys = r.keys_at_end(ids.len(), 0, false);
            s.merge.rekeyed(&ids, &keys);
            new.extend(ids.into_iter().zip(keys));
        }
        let with_key = |d: &Drawn| {
            let key = *new.get(&d.id())?;
            Some(self.placed(d.clone().with_key(key)))
        };
        let old: Vec<Drawn> = new.keys().filter_map(|&i| self.find_shown(i, r)).collect();
        let mut all: Vec<Drawn> = old.iter().filter_map(with_key).collect();
        all.sort_by_key(|d| d.key);
        let hidden: Vec<Drawn> = self.hidden.iter().filter_map(with_key).collect();
        self.history.follow(with_key_of(&new));
        self.take_in(&old, &all, r)?;
        self.know(all.iter().chain(&hidden));
        for d in &mut self.hidden {
            if let Some(h) = hidden.iter().find(|h| h.id() == d.id()) {
                *d = h.clone();
            }
        }
        Ok(())
    }

    // --- What does not fit together ---

    /// Two have changed what belongs together, without knowing it from each other. Only the computer that the drawing
    /// is from sees to it, so that it is not done twice.
    fn tidy(&mut self, s: &mut Shared, r: &mut TileRenderer) -> anyhow::Result<()> {
        if s.merge.is_waiting() || self.drawing() || r.gathers() || self.any_at_it(s) {
            return Ok(());
        }
        let groups = std::mem::take(&mut s.untidy);
        let arrows = std::mem::take(&mut s.arrows);
        if groups.is_empty() {
            return Ok(());
        }
        // Layers that are gone.
        let layers: HashSet<Id> = self.doc.layers.iter().map(|l| l.id).collect();
        let homeless = |d: &Drawn| !layers.contains(&d.stroke().extra().layer);
        let mut before: Vec<Drawn> = r
            .document()
            .into_iter()
            .chain(self.hidden.clone())
            .collect();
        before.retain(homeless);
        if !before.is_empty() {
            let lowest = self.doc.layers[0].id;
            let one = |d: &Drawn| self.placed(with(d, |e| e.layer = lowest));
            let after = before.iter().map(one).collect();
            self.set_right(s, &before, after, r)?;
        }
        // Letters of a text that is another one by now, or gone.
        let groups: HashSet<Id> = groups.into_iter().filter(|g| g.is_some()).collect();
        let bad = groups
            .iter()
            .flat_map(|&g| s.merge.leftovers(g, letters_in));
        let bad: Vec<Drawn> = bad.filter_map(|i| self.find(i, r)).collect();
        s.merge.lose(&bad.iter().map(Drawn::id).collect::<Vec<_>>());
        self.set_right(s, &bad, Vec::new(), r)?;
        let gone: HashSet<Id> = bad.iter().map(Drawn::id).collect();
        let any = |g: Id| s.merge.group(g).any(|d| !gone.contains(&d.id()));
        // Arrows that hold on to nothing.
        let mut loose = Vec::new();
        let there = self.arrows_there(r);
        let near = |a: &bench_core::Arrow| groups.contains(&a.from) || groups.contains(&a.to);
        for (d, a) in &there {
            let lost = [a.from, a.to].into_iter().any(|g| g.is_some() && !any(g));
            if (near(a) || arrows.contains(&d.id())) && lost {
                loose.extend(words_beside(d, &r.document()));
                loose.push(d.clone());
            }
        }
        self.set_right(s, &loose, Vec::new(), r)?;
        // Those that point at where something was.
        let (old, new) = self.pointing(&groups, &HashSet::new(), r);
        let off = |(d, n): &(Drawn, Drawn)| !arrows.contains(&d.id()) || self.is_off(d, n);
        let both = old.into_iter().zip(new).filter(off);
        let (old, new): (Vec<_>, Vec<_>) = both.unzip();
        self.set_right(s, &old, new, r)
    }

    /// An arrow points somewhere else than it should. How close it comes to something depends on the zoom of whoever
    /// has moved it, so that does not count.
    pub(super) fn is_off(&self, d: &Drawn, right: &Drawn) -> bool {
        let near = 2.5 * GAP_PT * self.pt();
        let map = d.place.to(&right.place);
        let (a, b) = (&d.stroke().points, &right.stroke().points);
        let away = |i: usize| {
            let p = map.at(a[i].map(f64::from));
            (p[0] - f64::from(b[i][0])).hypot(p[1] - f64::from(b[i][1]))
        };
        a.len() != b.len() || (0..2).any(|i| away(i) > near)
    }

    /// As a change of the person here, but not one that can be taken back.
    fn set_right(
        &mut self,
        s: &mut Shared,
        before: &[Drawn],
        after: Vec<Drawn>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if before.is_empty() && after.is_empty() {
            return Ok(());
        }
        let me = self.doc.me;
        s.changed.extend(before.iter().map(|d| (d.id(), me)));
        let now: HashMap<Id, &Drawn> = after.iter().map(|d| (d.id(), d)).collect();
        for d in before {
            let parts = now.get(&d.id()).map_or(1 << THERE, |n| differs(d, n));
            for i in (0..=SHAPE).filter(|i| parts >> i & 1 != 0) {
                self.history.touched(me, d.id(), i);
            }
        }
        self.show_theirs(before, after, r)
    }

    // --- For the way to the others ---

    /// What the person here points at, and how much they see.
    pub fn pointed_at(&self, r: &TileRenderer) -> (Place, super::P, f64) {
        let at = self.world(self.pointer);
        let reach = self.size[0].max(self.size[1]) / self.cam.zoom;
        (r.place().clone(), at, reach)
    }

    pub fn shared_image(&self, name: &Name) -> Option<Arc<ImageData>> {
        self.shared.as_ref()?.merge.image(name)
    }
}

fn with_key_of(new: &HashMap<Id, u64>) -> impl Fn(&Drawn) -> Option<Drawn> {
    move |d| {
        let key = *new.get(&d.id())?;
        let rank = d.key & !PLACE_BITS;
        Some(d.clone().with_key(rank | key & PLACE_BITS))
    }
}
