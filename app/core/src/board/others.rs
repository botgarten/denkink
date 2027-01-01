//! What others do at the board, wherever they are: programs on this computer, and one day people elsewhere.
//!
//! What they change goes the way of all changes, between two frames and only as far as it touches nothing
//! that is in the hand here: that waits until it is let go. Who they are, where they point and what is new from
//! them is not a part of the drawing, and it is neither saved nor taken back.

use super::growing::Grows;
use super::hands::{Holds, Top};
use super::writing::{Block, Typing};
use super::{
    Board, P, Question, ROOM_PT, Tab, groups_of, keys_of, picture, styling, with, writing,
};
use crate::change::{SHAPE, Step};
use crate::font::Layout;
use backend_capsule::{Drawn, Motion, Shot, TileRenderer, around};
use bench_core::{
    Arrow, Form as TextForm, Id, ImageData,
    camera::Camera,
    deep::{Map, Place},
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So much time of a frame goes to what others change.
pub(super) const TIME: Duration = Duration::from_micros(1200);
/// Seconds: how fast a pointer follows, how long it stays when it rests, and how it goes away.
const FOLLOW: f64 = 0.07;
const REST: f64 = 6.0;
const LEAVE: f64 = 0.5;
/// How long something new shines, and the end of that.
const SHINE: f64 = 1.6;
const DIM: f64 = 0.7;
/// More than this is not remembered as new.
const MOST: usize = 300;
/// What is smaller than this, in points, cannot be seen. What is so many times larger than the window neither.
const SMALL: f64 = 3.0;
const LARGE: f64 = 24.0;

/// What somebody else changes. Strokes are known by their ids: they may have changed since they were seen.
#[derive(Clone)]
pub enum Deed {
    /// Bottom first, on top of their layers. Their ids come from `Board::id_for`.
    Add(Vec<Drawn>),
    Remove(Vec<Id>),
    /// In the coordinates of this world.
    Shift(Vec<Id>, P, Place),
    Color(Vec<Id>, [u8; 4]),
    /// Some strokes become others. Those that are still the same ones, by their ids, keep their place in the order.
    Change(Vec<Id>, Vec<Drawn>),
    Undo,
    Redo,
}

impl Deed {
    pub(super) fn ids(&self) -> &[Id] {
        match self {
            Self::Remove(ids) | Self::Shift(ids, ..) => ids,
            Self::Color(ids, _) | Self::Change(ids, _) => ids,
            Self::Add(_) | Self::Undo | Self::Redo => &[],
        }
    }
}

impl Scene {
    /// The table was opened here, so everything about its agents is decided here.
    pub fn has_table(&self) -> bool {
        self.table.is_some() && self.from.is_none()
    }
}

/// So many changes of others can be taken back.
const DEEDS: usize = 500;

pub(super) struct Somebody {
    pub(super) who: u16,
    name: String,
    /// One of `brand::PENS`.
    color: usize,
    /// Not a person.
    agent: bool,
    pointer: Option<Pointer>,
    /// What they are drawing.
    pub(super) grows: Vec<Grows>,
    /// What they hold in their hand, and up to which one it is empty again.
    pub(super) holds: Vec<Holds>,
    pub(super) emptied: u32,
    /// The last one whose change has come, and when.
    pub(super) done: (u32, f64),
}

struct Pointer {
    place: Place,
    /// Where it is shown, and where it is.
    at: P,
    to: P,
    /// How much of the canvas they see, or how large the thing is that they work on.
    reach: f64,
    /// Since when it is there.
    since: f64,
}

/// Something that somebody else has put there or changed.
struct New {
    who: u16,
    ids: Vec<Id>,
    place: Place,
    around: [f64; 4],
    /// When it was first seen. None: it was not in view yet.
    seen: Option<f64>,
    /// It is only a step on the way, so it is not worth a light if one can see it.
    step: bool,
}

#[derive(Default)]
pub struct Others {
    pub(super) all: Vec<Somebody>,
    /// When somebody has changed something last, by `Board::changes`.
    pub acted: HashMap<u16, u64>,
    waiting: Vec<(u16, Deed)>,
    /// Some of them could not come only because there was no time.
    pub(super) late: bool,
    new: Vec<New>,
    /// The time of the last frame, and whether something changes on its own.
    now: f64,
    pub(super) moves: bool,
    /// The table of one of them while it is moved.
    pub(super) top: Option<Top>,
    /// Nobody wants to see them at the moment.
    pub hidden: bool,
    /// Who has changed something, one after the other.
    did: Vec<u16>,
}

/// In which direction something is, or whether it is too small or too large to be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Here,
    Left,
    Right,
    Up,
    Down,
    /// Deep inside of what is seen.
    In,
    /// So large that one is deep inside of it.
    Out,
}

#[cfg(any(test, feature = "trial"))]
impl Way {
    pub const AWAY: [Self; 6] = [
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::In,
        Self::Out,
    ];
}

/// The pointer of somebody. Points of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub color: usize,
    pub agent: bool,
    pub at: [f32; 2],
    /// From 0 to 1.
    pub there: f32,
}

/// Who is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    pub who: u16,
    pub name: String,
    pub color: usize,
    pub agent: bool,
    /// It sits at the table here, so that it can be steered from here.
    pub here: bool,
    /// Where they work. None: nobody knows.
    pub way: Option<Way>,
}

/// How much is new where nobody looks, and in which color the last of it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub way: Way,
    pub count: usize,
    pub color: usize,
    pub at: [f32; 2],
}

/// Whether somebody has heard what was said to them.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub at: [f32; 2],
    pub text: String,
    pub heard: bool,
    /// Something still comes for it.
    pub works: bool,
    /// Of the text itself.
    pub group: Id,
}

/// All that the window shows of others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// How many there are, also while they are hidden.
    pub count: usize,
    pub seats: Vec<Seat>,
    pub tags: Vec<Tag>,
    pub signs: Vec<Sign>,
    /// Below what was said to agents: whether they have heard it.
    pub words: Vec<Word>,
    pub questions: Vec<Question>,
    /// Where the next one belongs, if the person has pointed there. Points.
    pub ask_at: Option<[f32; 2]>,
    /// Somebody else has changed something, see `Act::TakeBack`.
    pub can_take_back: bool,
    /// Where the table is with its name, and who wants to sit down there.
    pub table: Option<[f32; 4]>,
    pub tab: Option<Tab>,
    /// Whose table it is, if that is somebody else.
    pub from: Option<String>,
    /// The agents who sit there.
    pub names: Vec<String>,
    pub knocking: Vec<String>,
    /// Who wants to load an image, and from where.
    pub loading: Option<(String, String)>,
    /// Boxes around what is new, with the color of who made it and how strong they are.
    pub shines: Vec<([f32; 4], usize, f32)>,
    /// Of those who write in the same text.
    pub carets: Vec<super::cowriting::Caret>,
}

impl Others {
    /// All who are there besides the person here.
    pub(super) fn who(&self) -> impl Iterator<Item = u16> {
        self.all.iter().map(|s| s.who)
    }

    pub(super) fn color(&self, who: u16) -> usize {
        self.all
            .iter()
            .find(|s| s.who == who)
            .map_or(1, |s| s.color)
    }

    /// The next frame looks different.
    pub fn moving(&self) -> bool {
        self.moves && !self.hidden || self.late
    }

    /// So many seconds until something begins to change on its own.
    pub fn rests_for(&self) -> Option<f64> {
        let left = |p: &Pointer| p.since + REST - self.now;
        let all = self.all.iter().filter_map(|s| s.pointer.as_ref());
        let grows = self.all.iter().flat_map(|s| &s.grows);
        let all = all.map(left).chain(grows.map(|g| g.left(self.now)));
        let holds = self.all.iter().flat_map(|s| &s.holds);
        let all = all.chain(holds.map(|h| h.left(self.now)));
        let all = all.filter(|l| *l > 0.0);
        all.reduce(f64::min).filter(|_| !self.hidden)
    }

    /// Remembers what `who` has changed, to show it.
    /// `step`: they are not done with it yet.
    pub fn tell(&mut self, who: u16, strokes: &[Drawn], step: bool) {
        let Some((place, around)) = around(strokes) else {
            return;
        };
        let ids: Vec<Id> = strokes.iter().map(Drawn::id).collect();
        // Of what is changed again and again, only the last time counts.
        self.new.retain(|n| n.ids.first() != ids.first());
        if self.new.len() >= MOST {
            self.new.remove(0);
        }
        self.new.push(New {
            who,
            ids,
            place,
            around,
            seen: None,
            step,
        });
        self.moves = true;
    }

    /// These strokes were there before a change, and those after it. What is gone is not new any more.
    pub fn forget<'a>(
        &mut self,
        old: impl Iterator<Item = &'a Drawn>,
        now: impl Iterator<Item = &'a Drawn>,
    ) {
        if self.new.is_empty() {
            return;
        }
        let mut gone: HashSet<Id> = old.map(Drawn::id).collect();
        now.for_each(|d| {
            gone.remove(&d.id());
        });
        if !gone.is_empty() {
            self.new.retain(|n| !n.ids.iter().all(|i| gone.contains(i)));
        }
    }

    /// What lies in `area` at `at` moves like this, and with it what is known about it.
    pub(super) fn go_along(&mut self, m: &Motion, area: [f64; 4], at: &Place) {
        let inside = |p: P| (0..2).all(|i| p[i] >= area[i] && p[i] <= area[i + 2]);
        for n in &mut self.new {
            let map = n.place.to(at);
            let [x, y, right, bottom] = n.around;
            let (a, b) = (map.at([x, y]), map.at([right, bottom]));
            if inside([0, 1].map(|i| (a[i] + b[i]) / 2.0)) {
                let (a, b) = (m.at(a), m.at(b));
                (n.place, n.around) = (at.clone(), [a[0], a[1], b[0], b[1]]);
            }
        }
        for p in self.all.iter_mut().filter_map(|s| s.pointer.as_mut()) {
            let map = p.place.to(at);
            if inside(map.at(p.to)) {
                (p.at, p.to) = (m.at(map.at(p.at)), m.at(map.at(p.to)));
                p.reach *= map.scale * m.scale;
                p.place = at.clone();
            }
        }
    }
}

/// How a view of the canvas shows other places. px, and points in the end.
struct Eye<'a> {
    here: &'a Place,
    cam: Camera,
    size: P,
    scale: f64,
}

impl Eye<'_> {
    fn pixels(&self, map: &Map, p: P) -> P {
        let p = map.at(p);
        [0, 1].map(|i| (p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0)
    }

    fn points(&self, p: P) -> [f32; 2] {
        p.map(|v| (v / self.scale * 2.0).round() as f32 / 2.0)
    }

    /// Where a box is that is seen this large, and its middle.
    fn way(&self, [x, y, right, bottom]: [f64; 4], large: f64) -> (Way, P) {
        let middle = [(x + right) / 2.0, (y + bottom) / 2.0];
        let [w, h] = self.size;
        let inside = x < w && y < h && right > 0.0 && bottom > 0.0;
        let window = w.max(h);
        // Numbers beyond all bounds are far away, whatever they are.
        let whole = [x, y, right, bottom].iter().all(|v| v.is_finite());
        let way = if inside && large > window * LARGE || !whole {
            Way::Out
        } else if inside && large < SMALL * self.scale {
            Way::In
        } else if inside {
            Way::Here
        } else {
            let off = [
                (middle[0] - w / 2.0) / w.max(1.0),
                (middle[1] - h / 2.0) / h.max(1.0),
            ];
            match off {
                [a, b] if a.abs() > b.abs() && a < 0.0 => Way::Left,
                [a, b] if a.abs() > b.abs() => Way::Right,
                [_, b] if b < 0.0 => Way::Up,
                _ => Way::Down,
            }
        };
        (way, middle)
    }
}

impl Board {
    /// Somebody sits down at the board. `number`: as for participants of the drawing.
    pub fn sit(&mut self, name: &str, agent: bool, number: u64) -> u16 {
        let who = self.doc.seat(number);
        self.leave(who);
        // The first one is ink, and blue is what is chosen here.
        let order = [1, 3, 2, 5];
        let taken = |c: &usize| self.others.all.iter().filter(|s| s.color == *c).count();
        let color = order.into_iter().min_by_key(taken).unwrap_or(1);
        self.others.all.push(Somebody {
            who,
            name: name.into(),
            color,
            agent,
            pointer: None,
            grows: Vec::new(),
            holds: Vec::new(),
            emptied: 0,
            done: (0, 0.0),
        });
        who
    }

    /// Somebody at another computer sits down, in the color that they have there.
    pub fn sit_as(&mut self, name: &str, agent: bool, number: u64, color: Option<usize>) -> u16 {
        let who = self.sit(name, agent, number);
        let s = self.others.all.last_mut().expect("just came");
        s.color = color.map_or(s.color, |c| c % crate::brand::PENS.len());
        who
    }

    /// Everybody at the board but the person here, with the number, the name, whether it is an agent, and the color.
    pub fn seated(&self) -> impl Iterator<Item = (u16, u64, &str, bool, usize)> {
        self.others.all.iter().map(|s| {
            let number = self.doc.people[usize::from(s.who)].number;
            (s.who, number, &s.name[..], s.agent, s.color)
        })
    }

    /// Where somebody points, how much they see there, and since when, in seconds.
    pub fn points_at(&self, who: u16) -> Option<(&Place, P, f64, f64)> {
        let s = self.others.all.iter().find(|s| s.who == who)?;
        let p = s.pointer.as_ref()?;
        Some((&p.place, p.to, p.reach, p.since))
    }

    /// What they did stays, and so does what they still wanted to do.
    pub fn leave(&mut self, who: u16) {
        self.others.all.retain(|s| s.who != who);
    }

    /// The next id for something that `who` makes.
    pub fn id_for(&mut self, who: u16) -> Id {
        self.doc.id_of(who)
    }

    /// A text of `who`, for `Deed::Add`. `at`: where its first line begins, `em`: how high its letters are.
    pub fn written(
        &mut self,
        who: u16,
        place: &Place,
        at: P,
        em: f64,
        text: &str,
        color: [u8; 4],
    ) -> Vec<Drawn> {
        let group = self.id_for(who);
        self.letters((who, group), place, (at, em, 40.0), text, color)
    }

    /// The same in a group that is there already, and with lines that are broken at `wrap` times the height of the
    /// letters.
    pub(super) fn letters(
        &mut self,
        (who, group): (u16, Id),
        place: &Place,
        (at, em, wrap): (P, f64, f64),
        text: &str,
        color: [u8; 4],
    ) -> Vec<Drawn> {
        let block = Block {
            part: 0,
            start: 0,
            at,
            em: [em, 0.0],
            wrap,
            color,
            inks: Default::default(),
            text: text.into(),
            layout: Layout::new(text, wrap).into(),
            form: None,
        };
        self.lettered((who, group), place, &block)
    }

    /// Other words in the place of a text, turned and bent like that, and with its colors. `old`: all of its strokes. `color`: for all of it.
    pub(super) fn letters_as(
        &mut self,
        old: &[Drawn],
        who: u16,
        wrap: f64,
        text: &str,
        color: Option<[u8; 4]>,
    ) -> Vec<Drawn> {
        let Some(first) = old.first() else {
            return Vec::new();
        };
        let (place, e) = (&first.place, first.stroke().extra());
        let Some(was) = &e.text else {
            return Vec::new();
        };
        let (base, mut inks) = styling::inks_of(old, None);
        match color {
            Some(_) => inks = Default::default(),
            None => inks.follow_words(&was.content, text),
        }
        let block = Block {
            part: 0,
            start: 0,
            at: was.at.map(f64::from),
            em: was.em.map(f64::from),
            wrap,
            color: color.unwrap_or(base),
            inks,
            text: text.into(),
            layout: Layout::new(text, wrap).into(),
            form: was.form.clone(),
        };
        let mut block = block.as_form();
        if let Some(TextForm::Block(c)) = block.form.as_deref() {
            // Longer words are not squeezed into it, if its edges are straight.
            let (before, now) = (writing::laid_out(was).size, block.layout.size);
            if let Some(c) = crate::bent::grown(c, before, now) {
                block.form = Some(Arc::new(TextForm::Block(c)));
            }
        }
        self.lettered((who, e.group), place, &block)
    }

    pub(super) fn lettered(
        &mut self,
        (who, group): (u16, Id),
        place: &Place,
        block: &Block,
    ) -> Vec<Drawn> {
        let layer = self.doc.layers[0].id;
        let said = block.said(place, HashSet::new());
        let one = |(mut s, place): (bench_core::Stroke, Place)| {
            s.id = self.doc.id_of(who);
            s.set_extra(|e| e.text = Some(said.of(&place)));
            Drawn::new(place, s)
        };
        let all = block.strokes(place, group, layer);
        all.into_iter().map(one).collect()
    }

    /// An image of `who`, for `Deed::Add`. `middle` and `half`: where it is, and how far it reaches to each side.
    pub fn pictured(
        &mut self,
        who: u16,
        place: &Place,
        middle: P,
        half: P,
        data: Arc<ImageData>,
    ) -> Drawn {
        let mut s = picture(data, middle, half);
        s.id = self.id_for(who);
        Drawn::new(place.clone(), s)
    }

    /// The box around strokes as they are now, in the coordinates of `place`. None: none of them is there.
    pub fn box_at(&self, ids: &[Id], place: &Place, r: &TileRenderer) -> Option<[f64; 4]> {
        let all: Vec<Drawn> = ids.iter().filter_map(|&i| self.find(i, r)).collect();
        let (from, [x, y, right, bottom]) = around(&all)?;
        let map = from.to(place);
        let ([x, y], [right, bottom]) = (map.at([x, y]), map.at([right, bottom]));
        Some([x, y, right, bottom])
    }

    /// `who` points at something. `reach`: how much of the canvas they see there, or how large it is.
    pub fn point(&mut self, who: u16, place: &Place, to: P, reach: f64) {
        let now = self.now;
        let Some(s) = self.others.all.iter_mut().find(|s| s.who == who) else {
            return;
        };
        let at = match &s.pointer {
            // One that went away does not come from where it was.
            Some(p) if now - p.since < REST => {
                let at = p.place.to(place).at(p.at);
                if at.iter().all(|v| v.is_finite()) {
                    at
                } else {
                    to
                }
            }
            _ => to,
        };
        s.pointer = Some(Pointer {
            place: place.clone(),
            at,
            to,
            reach,
            since: now,
        });
        self.others.moves = true;
    }

    /// `who` wants to change something. It comes before one of the next frames.
    pub fn ask(&mut self, who: u16, deed: Deed) {
        self.others.waiting.push((who, deed));
        self.others.late = true;
    }

    /// Takes back the last change of all others, whoever has done it. In this order nothing of it is left, also where
    /// one has changed what another one did.
    pub(super) fn take_back_others(&mut self) {
        if let Some(who) = self.others.did.pop() {
            self.ask(who, Deed::Undo);
        }
    }

    // --- Finding strokes by their ids ---

    /// Notes which keys these strokes have now. Whoever gives strokes to the renderer calls it, except for a text that
    /// is still being typed.
    pub(super) fn know<'a>(&mut self, strokes: impl IntoIterator<Item = &'a Drawn>) {
        for d in strokes {
            self.keys.insert(d.id(), d.key);
            if d.stroke().extra().arrow.is_some() {
                self.arrows.insert(d.id());
            }
            if let Some(s) = &mut self.shared {
                s.changed.entry(d.id()).or_insert(self.doc.me);
            }
        }
    }

    /// A stroke as it is now, if it can be seen.
    pub fn find_shown(&self, id: Id, r: &TileRenderer) -> Option<Drawn> {
        let d = r.drawn(*self.keys.get(&id)?)?;
        (d.id() == id).then_some(d)
    }

    pub(super) fn find(&self, id: Id, r: &TileRenderer) -> Option<Drawn> {
        let hidden = self.hidden.iter().find(|d| d.id() == id).cloned();
        hidden.or_else(|| self.find_shown(id, r))
    }

    // --- What is in the hand ---

    /// Somebody holds this here, or works on it.
    pub(super) fn in_hand(&self, d: &Drawn) -> bool {
        let id = d.id();
        let group = d.stroke().extra().group;
        // An arrow that follows what is moved is shown between that and its other end.
        let ends = |a: &Arrow| group.is_some() && [a.from, a.to].contains(&group);
        let along = || {
            let mut all = self.along.iter().map(|a| a.arrow.stroke());
            all.any(|s| s.id == id || s.extra().arrow.as_ref().is_some_and(ends))
        };
        self.select.holds() && (self.select.keys.contains(&d.key) || along())
            || self
                .typing
                .as_ref()
                .is_some_and(|t| group.is_some() && t.group() == group || t.ids().any(|i| i == id))
            || self.held.as_ref().is_some_and(|h| h.old.id() == id)
            || self.erasing.as_ref().is_some_and(|e| {
                let mut all = e.gone.iter().chain(&e.left);
                all.any(|d| d.id() == id)
            })
    }

    /// The same for one of several strokes, or an arrow that would follow them.
    pub(super) fn any_in_hand(&mut self, all: &[Drawn], r: &mut TileRenderer) -> bool {
        if !self.drawing() {
            return false;
        }
        if all.iter().any(|d| self.in_hand(d)) {
            return true;
        }
        let groups = groups_of(all.iter());
        let holds = |a: &Arrow| groups.contains(&a.from) || groups.contains(&a.to);
        !groups.is_empty()
            && !self.arrows.is_empty()
            && (self.arrows_there(r).iter()).any(|(d, a)| holds(a) && self.in_hand(d))
    }

    /// A step of somebody else cannot be taken back or done again now. `from`: as in `current`.
    pub(super) fn is_held(&mut self, step: &Step, from: usize, r: &mut TileRenderer) -> bool {
        if !self.drawing() {
            return false;
        }
        // What is above what changes for everything.
        if step.docs.is_some() {
            return true;
        }
        let now: Vec<Drawn> = self.current(step, from, r).into_iter().flatten().collect();
        // What is held by the hand or erased is not in the drawing at the moment.
        let then: Vec<Drawn> = step.strokes(0).chain(step.strokes(1)).cloned().collect();
        self.any_in_hand(&now, r) || then.iter().any(|d| self.in_hand(d))
    }

    // --- Changes ---

    /// Shows a change of somebody else. What is in the hand here stays there, and what is chosen too.
    pub(super) fn take_in(
        &mut self,
        old: &[Drawn],
        new: &[Drawn],
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        r.take_in(&keys_of(old), new)?;
        if let Some(s) = &mut self.shared {
            for d in old.iter().chain(new) {
                s.changed.entry(d.id()).or_insert(self.doc.me);
            }
        }
        // Its style lies behind those of all strokes, where new ones have come.
        self.drawn = 0;
        if !self.select.keys.is_empty() {
            let now: HashMap<Id, u64> = new.iter().map(|d| (d.id(), d.key)).collect();
            let of = |d: &Drawn| (d.key, now.get(&d.id()).copied());
            self.select.follow(&old.iter().map(of).collect(), r);
        }
        Ok(())
    }

    /// Lets the changes of others come, as many as there is time for. Before every frame.
    pub fn let_others(&mut self, r: &mut TileRenderer) {
        self.others.late = false;
        if let Err(e) = self.bring_in(r) {
            eprintln!("what others did: {e:#}");
        }
        if let Err(e) = self.finish_texts(r) {
            eprintln!("a text that was written together: {e:#}");
        }
        if self.others.waiting.is_empty() {
            return;
        }
        // A picture that is only shown once it is complete would never be.
        if r.gathers() {
            self.others.late = true;
            return;
        }
        let start = Instant::now();
        let mut left: Vec<(u16, Deed)> = Vec::new();
        // What waits, by whom: whatever comes after it waits as well if it is about the same.
        let mut held: HashSet<(u16, Id)> = HashSet::new();
        for (who, deed) in std::mem::take(&mut self.others.waiting) {
            let any = |held: &HashSet<(u16, Id)>| match deed {
                Deed::Undo | Deed::Redo => left.iter().any(|l| l.0 == who),
                _ => deed.ids().iter().any(|&i| held.contains(&(who, i))),
            };
            let late = start.elapsed() > TIME;
            let done = !late
                && !any(&held)
                && self.do_deed(who, &deed, r).unwrap_or_else(|e| {
                    eprintln!("what {who} did: {e:#}");
                    true
                });
            if !done {
                held.extend(deed.ids().iter().map(|&i| (who, i)));
                self.others.late |= late;
                left.push((who, deed));
            }
        }
        self.others.waiting = left;
        self.look.can_undo = !self.history.of(self.doc.me, 0).is_empty();
    }

    /// False if it touches what is in the hand.
    pub(super) fn do_deed(
        &mut self,
        who: u16,
        deed: &Deed,
        r: &mut TileRenderer,
    ) -> anyhow::Result<bool> {
        let ids: HashSet<Id> = deed.ids().iter().copied().collect();
        let mut before: Vec<Drawn> = ids.into_iter().filter_map(|i| self.find(i, r)).collect();
        // What the hand has or the eraser takes away is not found, but it can come back.
        let gone = |i: &Id| before.iter().all(|d| d.id() != *i);
        let missing: Vec<Id> = deed.ids().iter().copied().filter(gone).collect();
        if !missing.is_empty() && self.is_away(&missing) || self.any_in_hand(&before, r) {
            return Ok(false);
        }
        before.retain(|d| !d.stroke().extra().locked);
        before.sort_by_key(|d| d.key);
        let after: Vec<Drawn> = match deed {
            Deed::Undo => return self.undo(who, r),
            Deed::Redo => return self.redo(who, r),
            Deed::Add(new) | Deed::Change(_, new) => {
                let keys = r.keys_at_end(new.len(), 0, true);
                let old: HashMap<Id, u64> = before.iter().map(|d| (d.id(), d.key)).collect();
                let there = |id: Id| self.doc.layers.iter().any(|l| l.id == id);
                let lowest = self.doc.layers[0].id;
                let one = |(d, key): (&Drawn, u64)| {
                    let key = old.get(&d.id()).copied().unwrap_or(key);
                    let d = d.clone().with_key(key);
                    if there(d.stroke().extra().layer) {
                        self.placed(d)
                    } else {
                        self.placed(with(&d, |e| e.layer = lowest))
                    }
                };
                let new: Vec<Drawn> = new.iter().zip(keys).map(one).collect();
                let hidden = |d: &&Drawn| !self.doc.is_visible(d.stroke().extra().layer);
                let hidden: Vec<Drawn> = new.iter().filter(hidden).cloned().collect();
                if !hidden.is_empty() {
                    // Nobody sees them, but their keys are taken only once the renderer has had them.
                    r.take_in(&[], &hidden)?;
                    r.take_in(&keys_of(&hidden), &[])?;
                }
                new
            }
            Deed::Remove(_) => Vec::new(),
            Deed::Shift(_, by, at) => TileRenderer::shifted(&before, *by, at),
            Deed::Color(_, c) => {
                let color = |d: &Drawn| d.changed(|s| s.color = [c[0], c[1], c[2], s.color[3]]);
                before.iter().map(color).collect()
            }
        };
        if before.is_empty() && after.is_empty() {
            return Ok(true);
        }
        let mut step = Step::default();
        self.put_for(who, &mut step, before, after, r)?;
        if let Deed::Shift(..) | Deed::Change(..) = deed {
            self.pull_along(who, &mut step, r)?;
        }
        self.drop_along(who, &mut step, r)?;
        let new: Vec<Drawn> = step.strokes(1).cloned().collect();
        self.others.tell(who, &new, false);
        self.note_of(who, step, r);
        self.others.did.push(who);
        if self.others.did.len() > DEEDS {
            self.others.did.remove(0);
        }
        Ok(true)
    }

    /// Some of these are not found only because they are in the hand.
    pub(super) fn is_away(&self, ids: &[Id]) -> bool {
        let gone = self.erasing.iter().flat_map(|e| &e.gone);
        let held = self.held.iter().map(|h| &h.old);
        let old = self.typing.iter().flat_map(Typing::before);
        let typed = self.typing.iter().flat_map(Typing::ids);
        let mut all = gone.chain(held).chain(old).map(Drawn::id).chain(typed);
        all.any(|i| ids.contains(&i))
    }

    /// As `put`, but it can also be somebody else who does it. Some of their strokes may be in layers that are not
    /// shown.
    pub(super) fn put_for(
        &mut self,
        who: u16,
        step: &mut Step,
        before: Vec<Drawn>,
        after: Vec<Drawn>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if who == self.doc.me {
            return self.put(step, before, after, r);
        }
        if !self.hidden.is_empty() {
            let gone: HashSet<Id> = before.iter().map(Drawn::id).collect();
            self.hidden.retain(|d| !gone.contains(&d.id()));
        }
        let seen = |d: &&Drawn| self.doc.is_visible(d.stroke().extra().layer);
        let (shown, hidden): (Vec<&Drawn>, Vec<&Drawn>) = after.iter().partition(seen);
        self.hidden.extend(hidden.into_iter().cloned());
        let shown: Vec<Drawn> = shown.into_iter().cloned().collect();
        self.take_in(&before, &shown, r)?;
        step.add(before, after);
        Ok(())
    }

    /// The arrows that hold on to one of these groups, as they are and as they have to be. Without those in `own`,
    /// and only where that can be seen.
    pub(super) fn pointing(
        &mut self,
        groups: &HashSet<Id>,
        own: &HashSet<Id>,
        r: &mut TileRenderer,
    ) -> (Vec<Drawn>, Vec<Drawn>) {
        if groups.is_empty() || self.arrows.is_empty() {
            return Default::default();
        }
        let mut all = self.arrows_there(r);
        all.retain(|(d, a)| {
            !own.contains(&d.id()) && [a.from, a.to].iter().any(|g| groups.contains(g))
        });
        let mut both = Vec::new();
        for (d, a) in all {
            let Some(new) = self.pointed_anew(&d, a, r) else {
                continue;
            };
            let map = d.place.to(&new.place);
            let (old, s) = (d.stroke(), new.stroke());
            let far = |(p, q): (&[f32; 2], &[f32; 2])| {
                let p = map.at(p.map(f64::from));
                (p[0] - f64::from(q[0])).hypot(p[1] - f64::from(q[1])) > f64::from(s.width) * 0.1
            };
            if old.points.len() != s.points.len() || old.points.iter().zip(&s.points).any(far) {
                both.push((d, new));
            }
        }
        both.into_iter().unzip()
    }

    /// After an undo or a redo of `who`: arrows that somebody else has changed since still have to point at what they
    /// hold on to. That is no step of its own.
    pub(super) fn point_again(
        &mut self,
        who: u16,
        old: &[Drawn],
        new: &[Drawn],
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let groups = groups_of(old.iter().chain(new));
        let own: HashSet<Id> = new.iter().map(Drawn::id).collect();
        let (mut before, mut after) = self.pointing(&groups, &own, r);
        // An arrow came back, and somebody has moved or deleted in the meantime what it holds on to. Or that went.
        let back = new.iter().filter_map(|d| d.stroke().extra().arrow);
        let ends: HashSet<Id> = back.flat_map(|a| [a.from, a.to]).collect();
        let near = |a: &Arrow| {
            [a.from, a.to]
                .iter()
                .any(|g| ends.contains(g) || groups.contains(g))
        };
        let mut arrows = self.arrows_there(r);
        arrows.retain(|(_, a)| near(a));
        if !arrows.is_empty() {
            let all = r.document();
            let there = groups_of(all.iter().chain(&self.hidden));
            let gone = |g: Id| g.is_some() && !there.contains(&g);
            for (d, a) in arrows.iter().filter(|(_, a)| gone(a.from) || gone(a.to)) {
                // Somebody else may have made it, so it stays and only lets go.
                let holds = |g: Id| if gone(g) { Id::NONE } else { g };
                let (from, to) = (holds(a.from), holds(a.to));
                let lets_go = |d: &Drawn| {
                    with(d, |e| {
                        if let Some(a) = &mut e.arrow {
                            (a.from, a.to) = (from, to);
                        }
                    })
                };
                if let Some(n) = after.iter_mut().find(|n| n.id() == d.id()) {
                    *n = lets_go(n);
                } else {
                    after.push(lets_go(d));
                    before.push(d.clone());
                }
            }
        }
        for d in &after {
            self.history.touched(who, d.id(), SHAPE);
        }
        let (all, right) = self.pointing(&ends, &HashSet::new(), r);
        for (d, n) in all.into_iter().zip(right) {
            let stays = before.iter().all(|b| b.id() != d.id());
            if stays && own.contains(&d.id()) && self.is_off(&d, &n) {
                before.push(d);
                after.push(n);
            }
        }
        if before.is_empty() {
            return Ok(());
        }
        if let Some(s) = &mut self.shared {
            s.changed.extend(before.iter().map(|d| (d.id(), who)));
        }
        self.know(&after);
        if who == self.doc.me {
            r.replace(&keys_of(&before), &after)
        } else {
            self.take_in(&before, &after, r)
        }
    }

    // --- What is seen of them ---

    fn eye<'a>(&self, here: &'a Place) -> Eye<'a> {
        Eye {
            here,
            cam: self.cam,
            size: self.size,
            scale: self.scale,
        }
    }

    /// What the window shows of others in this frame.
    pub fn scene(&mut self, r: &TileRenderer) -> Scene {
        let mut scene = self.scene_there(r);
        if self.warps() {
            // Whatever belongs to a place on the canvas would already be where that is not seen yet.
            (scene.tab, scene.ask_at) = (None, None);
            scene.tags.clear();
            scene.signs.clear();
            scene.words.clear();
            scene.questions.clear();
            scene.shines.clear();
            scene.carets.clear();
        }
        scene
    }

    fn scene_there(&mut self, r: &TileRenderer) -> Scene {
        let glides = self.follow_top();
        let table = self.table_on_screen(r);
        let tab = self.table_tab(r);
        let (words, questions) = (self.words(r), self.questions(r));
        let ask_at = self.question_pt(r);
        let loading = self.loading();
        let knocking = self.table.as_ref().map(|t| t.knocking.clone());
        let (from, names) = (self.table_from().map(String::from), self.table_names());
        let eye = self.eye(r.place());
        let carets = self.carets();
        let table_here = self.table.as_ref();
        let o = &mut self.others;
        let step = (self.now - o.now).clamp(0.0, 0.1);
        o.now = self.now;
        o.moves = glides;
        let mut scene = Scene {
            count: o.all.len(),
            loading,
            words,
            questions,
            ask_at,
            can_take_back: !o.did.is_empty(),
            table,
            tab,
            from,
            names,
            knocking: knocking.unwrap_or_default(),
            carets,
            ..Scene::default()
        };
        if o.hidden {
            // What is new now is not new when they are seen again.
            o.new.clear();
            return scene;
        }
        for s in &mut o.all {
            let mut way = None;
            o.moves |= s.grows.iter().any(Grows::moves) || s.holds.iter().any(Holds::moves);
            if let Some(p) = &mut s.pointer {
                // The pen is where its line ends.
                let tip = s.grows.last().and_then(|g| g.tip(p.since));
                if let Some((place, at)) = tip {
                    p.at = place.to(&p.place).at(at);
                }
                let part = 1.0 - (-step / FOLLOW).exp();
                p.at = [0, 1].map(|i| p.at[i] + (p.to[i] - p.at[i]) * part);
                let map = p.place.to(eye.here);
                let at = eye.pixels(&map, p.at);
                let to = eye.pixels(&map, p.to);
                let seen = p.reach * map.scale * eye.cam.zoom;
                let (w, _) = eye.way([at[0], at[1], at[0], at[1]], seen);
                way = Some(w);
                for g in &mut s.grows {
                    g.watched |= w == Way::Here;
                }
                let rested = self.now - p.since - REST;
                let there = 1.0 - (rested / LEAVE).clamp(0.0, 1.0);
                if w == Way::Here && there > 0.0 {
                    if (at[0] - to[0]).hypot(at[1] - to[1]) > 0.25 {
                        o.moves = true;
                    } else {
                        p.at = p.to;
                    }
                    o.moves |= rested > 0.0;
                    scene.tags.push(Tag {
                        name: s.name.clone(),
                        color: s.color,
                        agent: s.agent,
                        at: eye.points(at),
                        there: there as f32,
                    });
                }
            }
            scene.seats.push(Seat {
                who: s.who,
                name: s.name.clone(),
                color: s.color,
                agent: s.agent,
                here: s.agent && table_here.is_some_and(|t| t.has(s.who)),
                way,
            });
        }
        let now = self.now;
        o.new
            .retain(|n| n.seen.is_none_or(|t| now - t < SHINE + DIM));
        let mut new = std::mem::take(&mut o.new);
        // Mostly all are in one world, and the way from one to another takes long.
        let mut last: Option<(Place, Map)> = None;
        for n in &mut new {
            let known = last.as_ref().filter(|l| l.0 == n.place).map(|l| l.1);
            let map = known.unwrap_or_else(|| n.place.to(eye.here));
            if known.is_none() {
                last = Some((n.place.clone(), map));
            }
            let [x, y, right, bottom] = n.around;
            let (from, to) = (eye.pixels(&map, [x, y]), eye.pixels(&map, [right, bottom]));
            let large = (to[0] - from[0]).max(to[1] - from[1]);
            let (way, middle) = eye.way([from[0], from[1], to[0], to[1]], large);
            let color = o.color(n.who);
            if way == Way::Here && n.step {
                n.seen = Some(f64::NEG_INFINITY);
            } else if way == Way::Here {
                let since = *n.seen.get_or_insert(now);
                let left = (1.0 - (now - since - SHINE) / DIM).clamp(0.0, 1.0);
                let ([x, y], [right, bottom]) = (eye.points(from), eye.points(to));
                o.moves |= left < 1.0;
                scene
                    .shines
                    .push(([x, y, right - x, bottom - y], color, left as f32));
            } else if n.seen.is_none() {
                let at = eye.points(middle);
                match scene.signs.iter_mut().find(|s| s.way == way) {
                    Some(s) => (s.count, s.color, s.at) = (s.count + 1, color, at),
                    None => scene.signs.push(Sign {
                        way,
                        count: 1,
                        color,
                        at,
                    }),
                }
            }
        }
        // It begins to dim on its own.
        o.moves |= !scene.shines.is_empty();
        o.new = new;
        scene
    }

    /// Flies to where somebody works.
    pub(super) fn go_to(&mut self, who: u16, r: &mut TileRenderer) -> anyhow::Result<()> {
        let found = self.others.all.iter().find(|s| s.who == who);
        let Some(p) = found.and_then(|s| s.pointer.as_ref()) else {
            return Ok(());
        };
        let (place, center) = (p.place.clone(), p.to);
        let size = self.size[0].min(self.size[1]);
        let map = place.to(r.place());
        let seen = p.reach * map.scale * self.cam.zoom;
        // As it is, if one can see there what they do.
        let zoom = if (size / 8.0..size * 2.0).contains(&seen) {
            self.cam.zoom * map.scale
        } else {
            size * 0.6 / p.reach
        };
        self.fly(place, Camera { center, zoom }, r)
    }

    /// Flies to what is new in this direction, all of it.
    pub(super) fn go_to_new(&mut self, way: Way, r: &mut TileRenderer) -> anyhow::Result<()> {
        let here = r.place().clone();
        let eye = self.eye(&here);
        let there = |n: &&New| {
            let map = n.place.to(eye.here);
            let [x, y, right, bottom] = n.around;
            let (a, b) = (eye.pixels(&map, [x, y]), eye.pixels(&map, [right, bottom]));
            let large = (b[0] - a[0]).max(b[1] - a[1]);
            n.seen.is_none() && eye.way([a[0], a[1], b[0], b[1]], large).0 == way
        };
        let ids: Vec<Id> = (self.others.new.iter().filter(there))
            .flat_map(|n| n.ids.iter().copied())
            .collect();
        let all: Vec<Drawn> = ids.iter().filter_map(|&i| self.find_shown(i, r)).collect();
        let (Some(shot), Some((world, around))) = (Shot::new(&all, None), around(&all)) else {
            // It is in a layer that is not shown.
            self.others.new.retain(|n| !ids.contains(&n.ids[0]));
            return Ok(());
        };
        let (place, mut cam) = shot.view(self.size, 3.0 * ROOM_PT * self.scale);
        // As large as it is now, if that can be seen well.
        let now = self.cam.zoom / here.to(&place).scale;
        let large = (around[2] - around[0]).max(around[3] - around[1]) * world.to(&place).scale;
        if large * now > 4.0 * SMALL * self.scale {
            cam.zoom = cam.zoom.min(now);
        }
        self.fly(place, cam, r)
    }
}

/// For tests: what somebody has in the hand, and what is chosen.
#[cfg(any(test, feature = "trial"))]
impl Board {
    pub fn is_waiting(&self) -> bool {
        !self.others.waiting.is_empty()
    }

    /// Strokes that nobody else may touch now.
    pub fn held_ids(&self, r: &TileRenderer) -> Vec<Id> {
        let mut all: Vec<Id> = Vec::new();
        if self.select.holds() {
            let keys = self.select.keys.iter().filter_map(|&k| r.drawn(k));
            all.extend(keys.map(|d| d.id()));
            all.extend(self.along.iter().map(|a| a.arrow.id()));
        }
        all.extend(self.held.iter().map(|h| h.old.id()));
        all.extend(self.typing.iter().flat_map(Typing::ids));
        let erased = self
            .erasing
            .iter()
            .flat_map(|e| e.gone.iter().chain(&e.left));
        all.extend(erased.map(Drawn::id));
        all
    }

    /// All of it as text, to compare.
    pub fn hand(&self, r: &TileRenderer) -> String {
        let line = |s: &bench_core::Stroke| (s.points.clone(), s.width, s.color);
        let live = self.live.as_ref().map(line);
        let held = self.held.as_ref();
        let held = held.map(|h| (h.old.id(), h.new.as_ref().map(line), h.from));
        let typing = self.typing.as_ref();
        let typing = typing.map(|t| (&t.text, t.marks, t.stands()));
        let erased = (self.erasing.as_ref()).map(|e| (e.way.len(), e.gone.len(), e.left.len()));
        let arrow = self.arrow.as_ref().map(|a| (a.from, a.done));
        let moving = (self.select.holds(), self.select.moving(), r.is_picked());
        format!(
            "{live:?} {held:?} {typing:?} {erased:?} {arrow:?} {moving:?} {:?} {:?} {:?} {:?}",
            self.held_ids(r),
            self.cam,
            self.look.tool,
            self.flight.is_some()
        )
    }

    /// What is chosen and still there.
    pub fn chosen(&self, r: &TileRenderer) -> Vec<Id> {
        let all = self.select.keys.iter().filter_map(|&k| r.drawn(k));
        all.map(|d| d.id()).collect()
    }
}
