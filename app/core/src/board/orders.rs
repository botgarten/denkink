//! What somebody does on the canvas because the person tells them to: they say what belongs together and what shall become
//! of it, and here it is worked out where everything goes. All of it is one step for undoing.

use super::forms::{self, Form, Placed};
use super::*;
use std::collections::BTreeMap;

/// Strokes that are one thing for a person, such as a house with its door.
#[derive(Clone, Debug)]
pub struct Thing {
    keys: Vec<u64>,
    /// What is written on it, or empty.
    pub words: String,
    /// Nothing but words.
    pub written: bool,
    /// The box around it, in pixels.
    pub area: [f64; 4],
}

/// The first number of things that are new. Before that are those of the list.
pub const NEW: usize = 1000;

/// What shall be done. Things are known by their places in the list, and several of them stay as they are to each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Something new, by its number: lines in a field of 100 by 100, or none, and words that belong to it.
    New(usize, Vec<Vec<P>>, String),
    /// Other words in the place of those that are there.
    Words(Vec<usize>, String),
    Remove(Vec<usize>),
    /// A heading, or nothing, and forms below each other: each has lists of things.
    Arrange(Vec<usize>, Vec<(Form, Vec<Vec<Vec<usize>>>)>),
    /// Its middle goes there, in pixels.
    Move(Vec<usize>, P),
    Color(Vec<usize>, [u8; 3]),
    /// Lines, words, and where the middle goes.
    Draw(Vec<Vec<P>>, String, P),
    Write(String, P),
    /// Something from the internet, on a card.
    Card(Found),
}

impl Order {
    /// First there has to be everything, in its last size, and then it gets its place.
    fn turn(&self) -> u8 {
        match self {
            Self::New(..) => 0,
            Self::Words(..) => 1,
            Self::Remove(_) => 2,
            Self::Arrange(..) => 3,
            _ => 4,
        }
    }
}

/// Arrows and lines that only show a form have this color: nearly that of what comes from somebody, but nobody can choose it.
/// So they are known, and go when the form does. Everything else is told by what it is.
pub(super) const FORM: [u8; 4] = [236, 44, 125, 255];
/// How high the letters of a heading are at least, in points.
const HEADING: f64 = 28.0;

/// More than that is not looked at, and nobody could say anything sensible about it.
const STROKES: usize = 4000;
const THINGS: usize = 80;
/// Lines that come so close to each other belong together, in points.
const CLOSE: f64 = 9.0;
/// Which ones belong together: each points to another one, or to itself.
struct Joined(Vec<usize>);

impl Joined {
    fn of(&mut self, i: usize) -> usize {
        let mut i = i;
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }

    fn lists(&mut self) -> Vec<Vec<usize>> {
        let mut all: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..self.0.len() {
            all.entry(self.of(i)).or_default().push(i);
        }
        all.into_values().collect()
    }
}

fn around(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn overlap(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Goes along a line in steps of about this length, in the coordinates of this world.
fn along(d: &Drawn, step: f64, r: &TileRenderer, mut each: impl FnMut(P)) {
    let s = d.stroke();
    let map = d.place.to(r.place());
    if let [p] = s.points[..] {
        each(map.at(p.map(f64::from)));
    }
    for k in 0..s.points.len().saturating_sub(1) {
        let c = bench_core::curve::cubic(s, k).map(|p| map.at(p));
        let long = (c[3][0] - c[0][0]).hypot(c[3][1] - c[0][1]);
        let steps = (long / step).ceil().clamp(4.0, 500.0);
        for t in 0..=steps as usize {
            let t = t as f64 / steps;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            each([0, 1].map(|a| (0..4).map(|j| w[j] * c[j][a]).sum::<f64>()));
        }
    }
}

/// The box around these strokes as one sees them. That of the renderer has some room to spare.
fn extent(all: &[Drawn], step: f64, r: &TileRenderer) -> Option<[f64; 4]> {
    let mut out: Option<[f64; 4]> = None;
    for d in all {
        let half = f64::from(d.stroke().width) / 2.0 * d.place.to(r.place()).scale;
        along(d, step, r, |[x, y]| {
            let own = [x - half, y - half, x + half, y + half];
            out = Some(out.map_or(own, |o| around(o, own)));
        });
    }
    out
}

impl Board {
    fn extent_of(&self, keys: &[u64], r: &TileRenderer) -> Option<[f64; 4]> {
        let all: Vec<Drawn> = keys.iter().filter_map(|k| r.drawn(*k)).collect();
        extent(&all, CLOSE * self.pt(), r)
    }

    fn to_pixels(&self, [a, b, c, d]: [f64; 4]) -> [f64; 4] {
        let px = |v: f64, i: usize| (v - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0;
        [px(a, 0), px(b, 1), px(c, 0), px(d, 1)]
    }

    /// Everything that can be seen, in the order in which one reads. Without what is locked, and arrows that hold on to
    /// something, because they go along with that. None: there is too much of it.
    pub fn things_in_view(&self, r: &mut TileRenderer) -> Option<Vec<Thing>> {
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let view = [from[0], from[1], to[0], to[1]];
        let mut keys: Vec<u64> = r.look(&view).into_iter().map(|l| l.0).collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.len() > STROKES {
            return None;
        }
        let follows = |a: Arrow| a.from.is_some() || a.to.is_some();
        let free = |d: &Drawn| {
            let e = d.stroke().extra();
            !e.locked && !e.arrow.is_some_and(follows) && d.stroke().color != FORM
        };
        let mut all: Vec<Drawn> = keys
            .iter()
            .filter_map(|k| r.drawn(*k))
            .filter(free)
            .collect();
        // Groups are there as a whole, also if the window ends in the middle of them.
        let groups = groups_of(all.iter());
        if !groups.is_empty() {
            let there: HashSet<u64> = keys_of(&all).into_iter().collect();
            let rest = r.document().into_iter();
            let rest = rest.filter(|d| groups.contains(&d.stroke().extra().group));
            all.extend(rest.filter(|d| !there.contains(&d.key)).filter(free));
        }
        // What an arrow points at is a group too, but only the one line that was hit. The others are still a part of it.
        let mut sizes: HashMap<Id, usize> = HashMap::new();
        for d in &all {
            *sizes.entry(d.stroke().extra().group).or_default() += 1;
        }
        let mut joined = Joined((0..all.len()).collect());
        let mut first: HashMap<Id, usize> = HashMap::new();
        let mut cells: HashMap<[i64; 2], usize> = HashMap::new();
        let close = CLOSE * self.pt();
        for (i, d) in all.iter().enumerate() {
            let s = d.stroke();
            let group = s.extra().group;
            if group.is_some() && (sizes[&group] > 1 || s.extra().text.is_some()) {
                joined.join(i, *first.entry(group).or_insert(i));
                continue;
            }
            // Drawn by hand: what touches each other is one thing.
            along(d, close / 2.0, r, |p| {
                let [x, y] = p.map(|v| (v / close).floor() as i64);
                for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                    if let Some(&other) = cells.get(&[x + dx, y + dy]) {
                        joined.join(i, other);
                    }
                }
                cells.insert([x, y], i);
            });
        }
        let area = |list: &[usize]| {
            let keys: Vec<u64> = list.iter().map(|i| all[*i].key).collect();
            self.extent_of(&keys, r)
        };
        // What lies inside of something else belongs to it, as a window to its house. Not in a frame around nearly everything.
        let lists = joined.lists();
        let areas: Vec<_> = lists.iter().map(|l| area(l)).collect();
        let most = (to[0] - from[0]).max(to[1] - from[1]) * 0.45;
        let is_text = |l: &[usize]| l.iter().all(|i| all[*i].stroke().extra().text.is_some());
        for (a, outer) in areas.iter().enumerate() {
            let Some(o) = outer.filter(|o| (o[2] - o[0]).max(o[3] - o[1]) < most) else {
                continue;
            };
            if is_text(&lists[a]) {
                continue;
            }
            for (b, inner) in areas.iter().enumerate().filter(|(b, _)| *b != a) {
                let inside =
                    |i: &[f64; 4]| o[0] <= i[0] && o[1] <= i[1] && i[2] <= o[2] && i[3] <= o[3];
                if inner.as_ref().is_some_and(inside) {
                    joined.join(lists[a][0], lists[b][0]);
                }
            }
        }
        let lists = joined.lists();
        if lists.len() > THINGS {
            return None;
        }
        let thing = |l: &Vec<usize>| {
            let mut words: Vec<String> = Vec::new();
            for i in l {
                if let Some(t) = &all[*i].stroke().extra().text {
                    let t = t.content.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !words.contains(&t) {
                        words.push(t);
                    }
                }
            }
            Some(Thing {
                keys: l.iter().map(|i| all[*i].key).collect(),
                words: words.join(" / "),
                written: is_text(l),
                area: self.to_pixels(area(l)?),
            })
        };
        let mut things: Vec<Thing> = lists.iter().filter_map(thing).collect();
        let row = 60.0 * self.scale;
        let at = |t: &Thing| ((t.area[1] / row).floor(), t.area[0]);
        things.sort_by(|a, b| {
            let (a, b) = (at(a), at(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        Some(things)
    }

    /// Does all of it in one step. `room`: where there is nothing
    /// of the window over the canvas. Gives back where everything is that was touched, in pixels; None if nothing was done.
    pub fn obey(
        &mut self,
        things: &[Thing],
        orders: &[Order],
        room: [f64; 4],
        color: [u8; 4],
        r: &mut TileRenderer,
    ) -> anyhow::Result<Option<[f64; 4]>> {
        self.show_active(r);
        let mut step = Step::default();
        let mut touched: Vec<u64> = Vec::new();
        let mut all: BTreeMap<usize, Thing> = things.iter().cloned().enumerate().collect();
        let used: HashSet<usize> = orders.iter().flat_map(arranged).collect();
        let mut orders: Vec<&Order> = orders.iter().collect();
        orders.sort_by_key(|o| o.turn());
        let found: Vec<&Found> = (orders.iter())
            .filter_map(|o| match o {
                Order::Card(f) => Some(f),
                _ => None,
            })
            .collect();
        for o in orders {
            match o {
                Order::New(i, lines, words) => {
                    let (side, letters, wrap) = if lines.is_empty() {
                        (0.0, beside::LETTERS * 1.25, 16.0 * beside::LETTERS * 1.25)
                    } else {
                        (beside::SIDE, beside::LETTERS, beside::SIDE * 1.8)
                    };
                    let size = crate::font::Layout::new(words, wrap / letters).size;
                    let wide = (size[0] * letters).max(side);
                    let size = [wide, side + (size[1] + 1.5) * letters];
                    let there = (!used.contains(i)).then_some(&all);
                    let mut corner = self.spot_for(size, there, room, r);
                    if !lines.is_empty() {
                        // Its words are below its middle, and can be wider.
                        corner[0] += (wide - side) / 2.0 * self.scale;
                    }
                    let small = Small {
                        lines,
                        words,
                        corner,
                        side,
                        wrap,
                        right: false,
                        letters,
                    };
                    let new = self.strokes_of(&[small], 100.0, color, r);
                    let thing = Thing {
                        keys: keys_of(&new),
                        words: words.clone(),
                        written: lines.is_empty(),
                        area: [0.0; 4],
                    };
                    touched.extend(&thing.keys);
                    if !new.is_empty() && !all.contains_key(i) {
                        self.put(&mut step, Vec::new(), new, r)?;
                        all.insert(*i, thing);
                    }
                }
                Order::Words(list, words) => {
                    for i in list {
                        if let Some(t) = all.get_mut(i) {
                            self.reword(t, words, &mut step, r)?;
                            touched.extend(&t.keys);
                        }
                    }
                }
                Order::Remove(list) => {
                    let before = drawn_of(&all, list, r);
                    list.iter().for_each(|i| drop(all.remove(i)));
                    if !before.is_empty() {
                        self.put(&mut step, before, Vec::new(), r)?;
                    }
                }
                Order::Arrange(heading, parts) => {
                    touched.extend(self.arrange(&all, heading, parts, room, &mut step, r)?);
                }
                Order::Move(list, to) => {
                    let before = drawn_of(&all, list, r);
                    if let Some(b) = extent(&before, CLOSE * self.pt(), r) {
                        let to = self.world(*to);
                        let by = [0, 1].map(|i| to[i] - (b[i] + b[i + 2]) / 2.0);
                        touched.extend(self.bring(&before, 1.0, by, &mut step, r)?);
                    }
                }
                Order::Color(list, [red, green, blue]) => {
                    let before = drawn_of(&all, list, r);
                    let new =
                        |d: &Drawn| d.changed(|s| s.color = [*red, *green, *blue, s.color[3]]);
                    let after: Vec<Drawn> = before.iter().map(new).collect();
                    touched.extend(keys_of(&after));
                    if !before.is_empty() {
                        self.put(&mut step, before, after, r)?;
                    }
                }
                Order::Draw(lines, words, middle) => {
                    let (side, scale) = (beside::SIDE, self.scale);
                    let small = Small {
                        lines,
                        words,
                        corner: middle.map(|v| v - side / 2.0 * scale),
                        side,
                        wrap: side * 2.0,
                        right: false,
                        letters: beside::LETTERS,
                    };
                    let new = self.strokes_of(&[small], 100.0, color, r);
                    touched.extend(keys_of(&new));
                    self.put(&mut step, Vec::new(), new, r)?;
                }
                // All of them together, once everything else has its place.
                Order::Card(_) => {}
                Order::Write(words, middle) => {
                    let em = beside::LETTERS * 1.25;
                    let size = crate::font::Layout::new(words, 16.0).size;
                    let small = Small {
                        lines: &[],
                        words,
                        corner: [0, 1].map(|i| middle[i] - size[i] * em / 2.0 * self.scale),
                        side: 0.0,
                        wrap: 16.0 * em,
                        right: false,
                        letters: em,
                    };
                    let new = self.strokes_of(&[small], 100.0, color, r);
                    touched.extend(keys_of(&new));
                    self.put(&mut step, Vec::new(), new, r)?;
                }
            }
        }
        if !found.is_empty() {
            let taken = self.taken_by(&all, room, r);
            // The first four are outside of the room.
            let foot = taken.iter().skip(4).map(|t| t[3]);
            let under = foot.fold(room[1], f64::max);
            let new = self.found_cards(&found, &taken, under, color, r);
            touched.extend(keys_of(&new));
            self.put(&mut step, Vec::new(), new, r)?;
        }
        if step.pieces.is_empty() {
            return Ok(None);
        }
        let me = self.doc.me;
        self.pull_along(me, &mut step, r)?;
        self.drop_along(me, &mut step, r)?;
        self.note(step, r);
        self.refresh();
        touched.retain(|k| r.drawn(*k).is_some());
        let area = self.extent_of(&touched, r);
        Ok(Some(area.map_or(room, |b| self.to_pixels(b))))
    }

    /// Moves strokes, and makes them larger from their upper left corner on. The keys that they have then.
    fn bring(
        &self,
        before: &[Drawn],
        scale: f64,
        shift: P,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<u64>> {
        let Some(b) = extent(before, CLOSE * self.pt(), r) else {
            return Ok(Vec::new());
        };
        let m = Motion {
            pivot: [b[0], b[1]],
            rotation: 0.0,
            scale,
            shift,
        };
        let after = r.moved(&keys_of(before), &m);
        let keys = keys_of(&after);
        self.put(step, before.to_vec(), after, r)?;
        Ok(keys)
    }

    /// Where something new goes: as close to the middle as there is room beside everything. None there: it gets a place in a
    /// form later, so this one does not matter.
    fn spot_for(
        &self,
        size: P,
        there: Option<&BTreeMap<usize, Thing>>,
        room: [f64; 4],
        r: &mut TileRenderer,
    ) -> P {
        let Some(all) = there else {
            return [room[0], room[1]];
        };
        let size = size.map(|v| v * self.scale);
        let middle = [0, 1].map(|i| (room[i] + room[i + 2] - size[i]) / 2.0);
        let taken = self.taken_by(all, room, r);
        let free = self.room_beside(middle, size, &taken, r);
        free.unwrap_or([room[0], room[3] + 20.0 * self.scale])
    }

    /// Where nothing new goes, in pixels: outside of the room, and on what is there.
    fn taken_by(
        &self,
        all: &BTreeMap<usize, Thing>,
        room: [f64; 4],
        r: &TileRenderer,
    ) -> Vec<[f64; 4]> {
        let [w, h] = self.size;
        let mut taken = vec![
            [0.0, 0.0, room[0], h],
            [0.0, 0.0, w, room[1]],
            [room[2], 0.0, w, h],
            [0.0, room[3], w, h],
        ];
        // Their whole boxes: also an empty corner is a part of them.
        let areas = all.values().filter_map(|t| self.extent_of(&t.keys, r));
        taken.extend(areas.map(|b| self.to_pixels(b)));
        taken
    }

    /// Writes other words where there are some, as high and in the same color.
    fn reword(
        &mut self,
        t: &mut Thing,
        words: &str,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let all: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
        let is_text = |d: &&Drawn| d.stroke().extra().text.is_some();
        let old: Vec<Drawn> = all.iter().filter(is_text).cloned().collect();
        let Some(first) = old.first() else {
            return Ok(());
        };
        let (e, color) = (first.stroke().extra().clone(), first.stroke().color);
        let Some(was) = &e.text else { return Ok(()) };
        let em = f64::from(was.em[0]).hypot(f64::from(was.em[1]));
        // A line that was short enough to have no end may get a long one now.
        let wrap = match f64::from(was.wrap) {
            0.0 if words.chars().count() > 28 => 16.0,
            wrap => wrap,
        };
        let line = (was.at.map(f64::from), em, wrap);
        let new = self.letters((self.doc.me, e.group), &first.place, line, words, color);
        let keys = r.keys_at_end(new.len(), self.doc.rank(e.layer), true);
        let new = new.iter().zip(keys);
        let new: Vec<Drawn> = new
            .map(|(d, k)| with(d, |x| x.layer = e.layer).with_key(k))
            .collect();
        let gone = keys_of(&old);
        t.keys.retain(|k| !gone.contains(k));
        t.keys.extend(keys_of(&new));
        t.words = words.into();
        self.put(step, old, new, r)
    }

    /// Puts things into forms, about where they are now, and over nothing else. The keys of everything that belongs to it.
    fn arrange(
        &mut self,
        all: &BTreeMap<usize, Thing>,
        heading: &[usize],
        parts: &[(Form, Vec<Vec<Vec<usize>>>)],
        room: [f64; 4],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<u64>> {
        struct Cell {
            keys: Vec<u64>,
            area: [f64; 4],
            scale: f64,
        }
        let pt = self.scale;
        let joined = std::iter::once(heading).chain(
            parts
                .iter()
                .flat_map(|p| p.1.iter().flatten())
                .map(|c| &c[..]),
        );
        for list in joined.filter(|l| l.len() > 1) {
            self.come_together(all, list, step, r)?;
        }
        let mut moved: HashSet<usize> = HashSet::new();
        let mut cells: Vec<Cell> = Vec::new();
        let mut cell = |board: &Self, list: &[usize], heading: bool, r: &TileRenderer| {
            // Nothing can be in two places.
            let list = list
                .iter()
                .filter(|i| all.contains_key(i) && moved.insert(**i));
            let list: Vec<usize> = list.copied().collect();
            let drawn = drawn_of(all, &list, r);
            let area = board.to_pixels(extent(&drawn, CLOSE * board.pt(), r)?);
            let mut scale = 1.0;
            if heading && drawn.iter().all(|d| d.stroke().extra().text.is_some()) {
                let high = |d: &Drawn| {
                    let em = d.stroke().extra().text.as_ref().map_or([0.0; 2], |t| t.em);
                    f64::from(em[0].hypot(em[1])) * d.place.to(r.place()).scale / board.pt()
                };
                let high = drawn.iter().map(high).fold(0.0, f64::max);
                scale = (HEADING / high.max(1.0)).clamp(1.0, 3.0);
            }
            let size = [area[2] - area[0], area[3] - area[1]].map(|v| v * scale);
            cells.push(Cell {
                keys: keys_of(&drawn),
                area,
                scale,
            });
            Some((cells.len() - 1, size))
        };
        let wide = room[2] - room[0];
        let mut placed: Vec<Placed> = Vec::new();
        if let Some(c) = cell(self, heading, true, r) {
            placed.push(forms::place(Form::Rows, &[vec![c]], pt, wide));
        }
        for (form, lists) in parts {
            let mut lines: Vec<Vec<forms::Cell>> = Vec::new();
            for l in lists {
                lines.push(l.iter().filter_map(|c| cell(self, c, false, r)).collect());
            }
            placed.push(forms::place(*form, &lines, pt, wide));
        }
        let Some(now) = cells.iter().map(|c| c.area).reduce(around) else {
            return Ok(Vec::new());
        };
        // Above something round the heading stands in the middle, whichever of them is wider.
        let round = matches!(parts, [(Form::Ring | Form::Center, _)]);
        if let ([head, body], true) = (&mut placed[..], round) {
            let by = (body.size[0] - head.size[0]) / 2.0;
            head.at.iter_mut().for_each(|c| c.1[0] += by.max(0.0));
            body.at.iter_mut().for_each(|c| c.1[0] += (-by).max(0.0));
        }
        let whole = forms::stack(placed, pt);
        self.drop_forms(
            &cells.iter().flat_map(|c| c.keys.clone()).collect(),
            now,
            step,
            r,
        )?;
        // About where they are, but inside of what one sees, if they fit in there.
        let mut at = [0, 1].map(|i| now[i].min(room[i + 2] - whole.size[i]).max(room[i]));
        let stay = all.iter().filter(|(i, _)| !moved.contains(i));
        let stay: Vec<[f64; 4]> = stay
            .filter_map(|(_, t)| self.extent_of(&t.keys, r).map(|b| self.to_pixels(b)))
            .collect();
        for _ in 0..=stay.len() {
            let own = [at[0], at[1], at[0] + whole.size[0], at[1] + whole.size[1]];
            let below = stay.iter().filter(|s| overlap(s, &own)).map(|s| s[3]);
            let Some(below) = below.reduce(f64::max) else {
                break;
            };
            at[1] = below + 36.0 * pt;
        }
        let mut touched = Vec::new();
        for (i, p) in &whole.at {
            let c = &mut cells[*i];
            let by = [0, 1].map(|k| (at[k] + p[k] - c.area[k]) / self.cam.zoom);
            let before: Vec<Drawn> = c.keys.iter().filter_map(|k| r.drawn(*k)).collect();
            c.keys = self.bring(&before, c.scale, by, step, r)?;
            touched.extend(&c.keys);
        }
        let mut lines: Vec<([P; 2], Option<Arrow>)> = Vec::new();
        for (from, to) in &whole.links {
            let mut ends = [[0.0; 2]; 2];
            let mut held = [Id::NONE; 2];
            for (k, i) in [from, to].into_iter().enumerate() {
                held[k] = self.one_group(&cells[*i].keys, step, r)?;
                let b = self.extent_of(&cells[*i].keys, r).unwrap_or_default();
                ends[k] = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
            }
            let [from, to] = held;
            lines.push((ends, Some(Arrow { from, to })));
        }
        let world = |p: P| self.world([0, 1].map(|k| at[k] + p[k]));
        lines.extend(whole.lines.iter().map(|l| (l.map(world), None)));
        let layer = self.doc.active;
        let keys = r.keys_at_end(lines.len(), self.doc.rank(layer), true);
        let mut new = Vec::new();
        for ((ends, link), key) in lines.into_iter().zip(keys) {
            let mut s = self.arrow_stroke(ends);
            let width = (2.4 * self.pt()) as f32;
            s.points = shapes::arrow(ends[0], ends[1], width.into(), self.pt());
            (s.width, s.color, s.id) = (width, FORM, self.doc.new_id());
            s.handles.clear();
            shapes::straighten(&mut s);
            s.set_dashed(false);
            s.set_extra(|e| (e.layer, e.arrow) = (layer, Some(link.unwrap_or_default())));
            let d = Drawn::new(r.place().clone(), s).with_key(key);
            // Not from middle to middle, but from edge to edge.
            let short = link.and_then(|a| self.pointed_anew(&d, a, r));
            new.push(short.unwrap_or(d));
        }
        touched.extend(keys_of(&new));
        if !new.is_empty() {
            self.put(step, Vec::new(), new, r)?;
        }
        Ok(touched)
    }

    /// Brings things together that belong together, if they are far apart: drawings beside each other, and words below them.
    fn come_together(
        &self,
        all: &BTreeMap<usize, Thing>,
        list: &[usize],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        const NEAR: f64 = 28.0;
        let near = NEAR * self.pt();
        let some = list.iter().filter_map(|i| all.get(i));
        let boxes: Vec<(&Thing, [f64; 4])> = some
            .filter_map(|t| Some((t, self.extent_of(&t.keys, r)?)))
            .collect();
        let mut joined = Joined((0..boxes.len()).collect());
        for (i, (_, a)) in boxes.iter().enumerate() {
            let around = [a[0] - near, a[1] - near, a[2] + near, a[3] + near];
            for (k, (_, b)) in boxes[..i].iter().enumerate() {
                if overlap(&around, b) {
                    joined.join(i, k);
                }
            }
        }
        // What is close to each other already was put there on purpose.
        if joined.lists().len() < 2 {
            return Ok(());
        }
        let (words, drawn): (Vec<_>, Vec<_>) = boxes.into_iter().partition(|b| b.0.written);
        let width = |all: &[(&Thing, [f64; 4])], gap: f64| {
            let own: f64 = all.iter().map(|(_, b)| b[2] - b[0]).sum();
            own + gap * all.len().saturating_sub(1) as f64
        };
        let gap = 18.0 * self.pt();
        let start = drawn
            .first()
            .or(words.first())
            .map_or([0.0; 2], |b| [b.1[0], b.1[1]]);
        let long = width(&drawn, gap);
        let wide = words.iter().map(|(_, b)| b[2] - b[0]).fold(long, f64::max);
        let high = drawn.iter().map(|(_, b)| b[3] - b[1]).fold(0.0, f64::max);
        let mut x = start[0] + (wide - long) / 2.0;
        for (t, b) in &drawn {
            // They stand on the same ground.
            let by = [x - b[0], start[1] + high - b[3]];
            let before: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
            self.bring(&before, 1.0, by, step, r)?;
            x += b[2] - b[0] + gap;
        }
        let mut y = start[1]
            + if drawn.is_empty() {
                0.0
            } else {
                high + gap * 0.7
            };
        for (t, b) in &words {
            let by = [start[0] + (wide - (b[2] - b[0])) / 2.0 - b[0], y - b[1]];
            let before: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
            self.bring(&before, 1.0, by, step, r)?;
            y += b[3] - b[1] + gap * 0.5;
        }
        Ok(())
    }

    /// Takes away the arrows and lines of a form that things were in before.
    fn drop_forms(
        &self,
        keys: &HashSet<u64>,
        area: [f64; 4],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let all = r.document();
        let own = groups_of(all.iter().filter(|d| keys.contains(&d.key)));
        let goes = |d: &&Drawn| {
            if d.stroke().color != FORM {
                return false;
            }
            match d.stroke().extra().arrow {
                Some(a) if a.from.is_some() || a.to.is_some() => {
                    own.contains(&a.from) || own.contains(&a.to)
                }
                // The line of time is close to what stands on it.
                _ => {
                    let b = extent(std::slice::from_ref(*d), CLOSE * self.pt(), r);
                    let near = 40.0 * self.scale;
                    let area = [
                        area[0] - near,
                        area[1] - near,
                        area[2] + near,
                        area[3] + near,
                    ];
                    b.is_some_and(|b| overlap(&self.to_pixels(b), &area))
                }
            }
        };
        let old: Vec<Drawn> = all.iter().filter(goes).cloned().collect();
        if old.is_empty() {
            return Ok(());
        }
        self.put(step, old, Vec::new(), r)
    }

    /// The group that all of these are in, so that an arrow can hold on to it. If they are in none or in several, they get
    /// a new one, and arrows that held on to one of those hold on to that.
    fn one_group(
        &mut self,
        keys: &[u64],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Id> {
        let before: Vec<Drawn> = keys.iter().filter_map(|k| r.drawn(*k)).collect();
        let groups = groups_of(before.iter());
        let first = before
            .first()
            .map_or(Id::NONE, |d| d.stroke().extra().group);
        if first.is_some() && before.iter().all(|d| d.stroke().extra().group == first) {
            return Ok(first);
        }
        let group = self.doc.new_id();
        let after: Vec<Drawn> = before
            .iter()
            .map(|d| with(d, |e| e.group = group))
            .collect();
        self.put(step, before, after, r)?;
        let (mut old, mut new) = (Vec::new(), Vec::new());
        for (d, a) in self.arrows_there(r) {
            let to = |i: Id| if groups.contains(&i) { group } else { i };
            let held = Arrow {
                from: to(a.from),
                to: to(a.to),
            };
            if held != a {
                new.push(with(&d, |e| e.arrow = Some(held)));
                old.push(d);
            }
        }
        if !old.is_empty() {
            self.put(step, old, new, r)?;
        }
        Ok(group)
    }
}

/// The strokes of these things that are still there.
fn drawn_of(all: &BTreeMap<usize, Thing>, list: &[usize], r: &TileRenderer) -> Vec<Drawn> {
    let keys = list.iter().filter_map(|i| all.get(i)).flat_map(|t| &t.keys);
    keys.filter_map(|k| r.drawn(*k)).collect()
}

/// The things that get a place in a form.
fn arranged(o: &Order) -> Vec<usize> {
    let Order::Arrange(heading, parts) = o else {
        return Vec::new();
    };
    let parts = parts.iter().flat_map(|p| p.1.iter().flatten().flatten());
    heading.iter().chain(parts).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
        let mut b = Board::new(Camera {
            center: [0.0; 2],
            zoom: 1.0,
        });
        (b.size, b.scale) = ([1000.0, 800.0], 1.0);
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(1000, 800).unwrap();
        (b, r)
    }

    fn draw(b: &mut Board, r: &mut TileRenderer, way: &[P]) {
        let now = Instant::now();
        let mut all = vec![
            Input::Use(Tool::Brush),
            Input::Move(way[0]),
            Input::Primary(true),
        ];
        all.extend(way[1..].iter().map(|p| Input::Move(*p)));
        all.push(Input::Primary(false));
        all.into_iter().for_each(|e| b.handle(now, e, r).unwrap());
    }

    fn write(b: &mut Board, r: &mut TileRenderer, words: &str, corner: P) -> Id {
        let small = Small {
            lines: &[],
            words,
            corner,
            side: 0.0,
            wrap: 300.0,
            right: false,
            letters: 16.0,
        };
        let keys = b.put_pieces(&[small], 100.0, [9, 9, 9, 255], r).unwrap();
        r.drawn(keys[0]).unwrap().stroke().extra().group
    }

    /// A house of two lines that touch, with a window that does not, and a cross beside it.
    fn sketch(b: &mut Board, r: &mut TileRenderer) {
        draw(
            b,
            r,
            &[
                [300.0, 400.0],
                [300.0, 300.0],
                [400.0, 300.0],
                [400.0, 400.0],
            ],
        );
        draw(b, r, &[[300.0, 402.0], [350.0, 402.0], [400.0, 402.0]]);
        draw(b, r, &[[340.0, 340.0], [350.0, 345.0], [360.0, 340.0]]);
        draw(b, r, &[[620.0, 500.0], [640.0, 520.0], [660.0, 540.0]]);
        draw(b, r, &[[660.0, 500.0], [640.0, 520.0], [620.0, 540.0]]);
    }

    const ROOM: [f64; 4] = [120.0, 60.0, 980.0, 700.0];
    const PINK: [u8; 4] = [236, 44, 124, 255];

    #[test]
    fn things_are_what_a_person_sees() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [300.0, 200.0]);
        let all = b.things_in_view(&mut r).unwrap();
        let seen: Vec<_> = all
            .iter()
            .map(|t| (t.keys.len(), &t.words[..], t.written))
            .collect();
        assert_eq!(seen[0].1, "Garten");
        assert!(seen[0].2 && !seen[1].2, "{seen:?}");
        assert_eq!((seen.len(), seen[1].0, seen[2].0), (3, 3, 2), "{seen:?}");
        // The line goes round the corners, so it is a little wider than its four points.
        assert!(
            (285.0..300.0).contains(&all[1].area[0]),
            "{:?}",
            all[1].area
        );
        // Outside of the window there is nothing that anybody could mean.
        b.cam.center = [5000.0, 0.0];
        assert!(b.things_in_view(&mut r).unwrap().is_empty());
    }

    #[test]
    fn everything_is_put_in_order_in_one_step() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [420.0, 210.0]);
        write(&mut b, &mut r, "bleibt", [150.0, 90.0]);
        let picture = |r: &mut TileRenderer| -> Vec<Vec<[f32; 2]>> {
            r.document()
                .iter()
                .map(|d| d.stroke().points.clone())
                .collect()
        };
        let was = picture(&mut r);
        let things = b.things_in_view(&mut r).unwrap();
        let of = |w: &str| things.iter().position(|t| t.words == w).unwrap();
        let drawn: Vec<usize> = (0..things.len()).filter(|i| !things[*i].written).collect();
        let (title, stays) = (of("Garten"), of("bleibt"));
        // One of them is named twice, and another one is not there at all.
        let rows = vec![
            vec![vec![title]],
            vec![vec![drawn[1]], vec![drawn[0]], vec![drawn[1], 99]],
        ];
        let orders = [
            Order::Color(vec![drawn[0]], [1, 2, 3]),
            Order::Arrange(Vec::new(), vec![(Form::Rows, rows)]),
        ];
        let area = b
            .obey(&things, &orders, ROOM, PINK, &mut r)
            .unwrap()
            .unwrap();
        assert!(
            area[0] >= ROOM[0] - 1.0 && area[3] <= ROOM[3] + 1.0,
            "{area:?}"
        );
        let now = |i: usize| b.to_pixels(b.extent_of(&things[i].keys, &r).unwrap());
        let (t, a, c) = (now(title), now(drawn[1]), now(drawn[0]));
        assert!((t[0] - a[0]).abs() < 0.5 && t[3] < a[1], "{t:?} {a:?}");
        assert!((c[0] - a[2] - 44.0).abs() < 0.5, "{a:?} {c:?}");
        assert!(((a[1] + a[3]) - (c[1] + c[3])).abs() < 0.5);
        let (s, own) = (now(stays), around(around(t, a), c));
        assert!(!overlap(&s, &own) && s == things[stays].area);
        let color = |i: usize| r.drawn(things[i].keys[0]).unwrap().stroke().color;
        assert_eq!(color(drawn[0]), [1, 2, 3, 255]);
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(picture(&mut r), was);
    }

    /// Cards lie beside what they are about and on nothing, have their image and where it is from, and are one step.
    #[test]
    fn finds_lie_beside_what_they_are_about() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let room = [0.0, 0.0, b.size[0], b.size[1]];
        let things = b.things_in_view(&mut r).unwrap();
        let before = r.document().len();
        let image = ImageData {
            width: 4,
            height: 3,
            rgba: vec![200; 48],
            file: Vec::new(),
        };
        let image = Arc::new(image);
        // Once there is room for them in the window, and once there is hardly any.
        for (count, foot) in [(1, 0.0), (3, 0.0), (2, 350.0)] {
            let room = [room[0], room[1], room[2], room[3] - foot];
            let one = |i: usize| {
                Order::Card(Found {
                    title: format!("Grill {i}"),
                    text: "57 cm, 149 €".into(),
                    source: "https://shop.example.com/a".into(),
                    by: "Claude Code".into(),
                    image: (i != 1).then(|| image.clone()),
                    near: Some(things[0].area),
                    ..Found::default()
                })
            };
            let all: Vec<Order> = (0..count).map(one).collect();
            assert!(
                b.obey(&things, &all, room, [236, 44, 123, 255], &mut r)
                    .unwrap()
                    .is_some()
            );
            let all = r.document();
            let frames: Vec<&Drawn> = (all.iter())
                .filter(|d| d.stroke().extra().card.is_some())
                .collect();
            assert_eq!(frames.len(), count);
            for f in &frames {
                let card = f.stroke().extra().card.clone().unwrap();
                assert_eq!(card.source, "https://shop.example.com/a");
                assert!(card.agent && card.author == "Claude Code");
            }
            let images = all.iter().filter(|d| d.stroke().image().is_some()).count();
            assert_eq!(images, if count == 3 { 2 } else { 1 });
            let boxes: Vec<[f64; 4]> = (frames.iter())
                .map(|f| b.to_pixels(b.extent_of(&[f.key], &r).unwrap()))
                .collect();
            let low = things.iter().map(|t| t.area[3]).fold(0.0, f64::max);
            for (i, a) in boxes.iter().enumerate() {
                assert!(a[1] < low + 40.0, "{count}: far below");
                assert!(!things.iter().any(|t| overlap(a, &t.area)));
                assert!(!boxes[i + 1..].iter().any(|o| overlap(a, o)));
            }
            let me = b.doc.me;
            let there = r.document().len();
            assert!(b.undo(me, &mut r).unwrap());
            assert_eq!(r.document().len(), before, "of {there}, {count} cards");
        }
    }

    #[test]
    fn single_orders_are_followed() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let things = b.things_in_view(&mut r).unwrap();
        let count = r.document().len();
        let orders = [
            Order::Move(vec![0], [500.0, 200.0]),
            Order::Remove(vec![1]),
            Order::Draw(
                vec![vec![[4.0, 4.0], [96.0, 96.0]]],
                "Baum".into(),
                [700.0, 300.0],
            ),
            Order::Write("Fertig".into(), [300.0, 600.0]),
        ];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let a = b.to_pixels(b.extent_of(&things[0].keys, &r).unwrap());
        assert!(
            ((a[0] + a[2]) / 2.0 - 500.0).abs() < 0.5 && ((a[1] + a[3]) / 2.0 - 200.0).abs() < 0.5
        );
        assert!(things[1].keys.iter().all(|k| r.drawn(*k).is_none()));
        let new = b.things_in_view(&mut r).unwrap();
        assert!(new.iter().any(|t| t.words == "Baum") && new.iter().any(|t| t.words == "Fertig"));
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(r.document().len(), count);
        // Nothing that can be done is nothing to undo.
        let changes = b.changes;
        let none = [
            Order::Remove(vec![42]),
            Order::Arrange(vec![76], vec![(Form::Ring, vec![vec![vec![77]]])]),
        ];
        assert!(
            b.obey(&things, &none, ROOM, PINK, &mut r)
                .unwrap()
                .is_none()
        );
        assert_eq!(b.changes, changes);
    }

    #[test]
    fn arrows_come_along() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let now = Instant::now();
        for e in [
            Input::Use(Tool::Arrow),
            Input::Move([400.0, 350.0]),
            Input::Primary(true),
            Input::Move([500.0, 450.0]),
            Input::Move([640.0, 520.0]),
            Input::Primary(false),
        ] {
            b.handle(now, e, &mut r).unwrap();
        }
        b.land(&mut r);
        let arrow = |r: &mut TileRenderer| {
            let all = r.document();
            let mut all = all.iter().filter(|d| d.stroke().extra().arrow.is_some());
            let s = all.next().unwrap().stroke().clone();
            let a = s.extra().arrow.unwrap();
            assert!(a.from.is_some() && a.to.is_some(), "{a:?}");
            [s.points[0], s.points[1]]
        };
        let was = arrow(&mut r);
        let things = b.things_in_view(&mut r).unwrap();
        // The arrow is not one of them, because it goes along.
        assert_eq!(things.len(), 2);
        let i = usize::from(things[0].area[0] < things[1].area[0]);
        let orders = [Order::Move(vec![i], [850.0, 200.0])];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let new = arrow(&mut r);
        let tip = b.to_pixels([new[1][0], new[1][1], 0.0, 0.0].map(f64::from));
        assert!(
            (tip[0] - 850.0).abs() < 60.0 && (tip[1] - 200.0).abs() < 60.0,
            "{tip:?}"
        );
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(arrow(&mut r), was);
    }

    fn arrows(r: &mut TileRenderer) -> Vec<Drawn> {
        let all = r.document().into_iter();
        all.filter(|d| d.stroke().extra().arrow.is_some()).collect()
    }

    #[test]
    fn a_form_has_arrows_that_hold_on_and_go_with_it() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [420.0, 210.0]);
        let was = r.document().len();
        let cross = vec![
            vec![[4.0, 4.0], [96.0, 96.0]],
            vec![[96.0, 4.0], [4.0, 96.0]],
        ];
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!(things.len(), 3);
        let one = |i: usize| vec![i];
        let ring = vec![one(0), one(1), one(2), one(NEW)];
        let orders = [
            Order::Arrange(one(NEW + 1), vec![(Form::Ring, vec![ring])]),
            Order::New(NEW, cross, "Regen".into()),
            Order::New(NEW + 1, Vec::new(), "Unser Fest".into()),
        ];
        let area = b
            .obey(&things, &orders, ROOM, PINK, &mut r)
            .unwrap()
            .unwrap();
        let four = arrows(&mut r);
        assert_eq!(four.len(), 4);
        for d in &four {
            let a = d.stroke().extra().arrow.unwrap();
            assert!(a.from.is_some() && a.to.is_some() && d.stroke().color == FORM);
        }
        let text = |r: &mut TileRenderer, w: &str| -> Vec<Drawn> {
            let is =
                |d: &Drawn| (d.stroke().extra().text.as_ref()).is_some_and(|t| &*t.content == w);
            r.document().into_iter().filter(is).collect()
        };
        // The heading is the largest, and above everything.
        let head = text(&mut r, "Unser Fest");
        let em = |d: &Drawn| d.stroke().extra().text.as_ref().unwrap().em[0];
        assert!((em(&head[0]) - 28.0).abs() < 0.1);
        let top = b.to_pixels(extent(&head, 5.0, &r).unwrap());
        assert!((top[1] - area[1]).abs() < 1.0, "{top:?} {area:?}");
        // They are no things, and the house with its window is still one.
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!(now.len(), 5, "{now:?}");
        // In another form the old arrows are gone.
        let all = (0..5).map(one).collect();
        let line = [Order::Arrange(Vec::new(), vec![(Form::Time, vec![all])])];
        b.obey(&now, &line, ROOM, PINK, &mut r).unwrap();
        let axis = arrows(&mut r);
        assert_eq!(axis.len(), 1);
        assert_eq!(axis[0].stroke().extra().arrow, Some(Arrow::default()));
        // And so is the line of time in rows.
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!(now.len(), 5);
        let rows = [Order::Arrange(
            Vec::new(),
            vec![(Form::Rows, vec![(0..5).map(one).collect()])],
        )];
        b.obey(&now, &rows, ROOM, PINK, &mut r).unwrap();
        assert!(arrows(&mut r).is_empty());
        let me = b.doc.me;
        for n in [1, 4, 0] {
            assert!(b.undo(me, &mut r).unwrap());
            assert_eq!(arrows(&mut r).len(), n);
        }
        assert_eq!(r.document().len(), was);
    }

    #[test]
    fn what_belongs_together_comes_together() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [800.0, 650.0]);
        let things = b.things_in_view(&mut r).unwrap();
        let word = things.iter().position(|t| t.written).unwrap();
        let drawn: Vec<usize> = (0..3).filter(|i| *i != word).collect();
        let cell = vec![word, drawn[0], drawn[1]];
        let one = |cell: Vec<usize>| {
            [Order::Arrange(
                Vec::new(),
                vec![(Form::Rows, vec![vec![cell]])],
            )]
        };
        b.obey(&things, &one(cell.clone()), ROOM, PINK, &mut r)
            .unwrap();
        let now = |b: &Board, r: &TileRenderer, i: usize| {
            b.to_pixels(b.extent_of(&things[i].keys, r).unwrap())
        };
        let [w, a, c] = [word, drawn[0], drawn[1]].map(|i| now(&b, &r, i));
        assert!(
            (a[3] - c[3]).abs() < 0.5 && (c[0] - a[2] - 18.0).abs() < 0.5,
            "{a:?} {c:?}"
        );
        assert!(w[1] > a[3] && w[1] < a[3] + 20.0, "{w:?}");
        assert!(((w[0] + w[2]) - (a[0] + c[2])).abs() < 1.0);
        // Once they are close to each other they stay as they are.
        b.obey(&things, &one(cell), ROOM, PINK, &mut r).unwrap();
        for (i, was) in [(word, w), (drawn[0], a), (drawn[1], c)] {
            assert!((0..4).all(|k| (now(&b, &r, i)[k] - was[k]).abs() < 0.5));
        }
    }

    #[test]
    fn words_are_changed_where_they_are() {
        let (mut b, mut r) = board();
        let group = write(&mut b, &mut r, "Wir muessen noch einkaufen", [300.0, 300.0]);
        let things = b.things_in_view(&mut r).unwrap();
        let orders = [Order::Words(vec![0], "Einkaufen".into())];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!((now.len(), &now[0].words[..]), (1, "Einkaufen"));
        assert!((now[0].area[0] - things[0].area[0]).abs() < 3.0);
        let all = r.document();
        assert!(all.iter().all(|d| d.stroke().extra().group == group));
        assert!(all.iter().all(|d| d.stroke().color == [9, 9, 9, 255]));
        // A drawing has no words that could be others.
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let things = b.things_in_view(&mut r).unwrap();
        assert!(
            b.obey(&things, &orders, ROOM, PINK, &mut r)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn what_is_new_and_in_no_form_goes_where_there_is_room() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let things = b.things_in_view(&mut r).unwrap();
        let line = vec![vec![[4.0, 4.0], [96.0, 96.0]]];
        let orders: Vec<Order> = (0..3)
            .map(|i| Order::New(NEW + i, line.clone(), format!("Neu {i}")))
            .collect();
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!(now.len(), 5);
        for (i, a) in now.iter().enumerate() {
            assert!(
                now[..i].iter().all(|c| !overlap(&a.area, &c.area)),
                "{now:?}"
            );
        }
    }
}
