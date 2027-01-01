//! What somebody does on the canvas because the person tells them to: they say what belongs together and what shall become
//! of it, and here it is worked out where everything goes. All of it is one step for undoing.

use super::forms::{self, Form, Placed};
use super::styling::{
    Course, Looks, Way, courses, follows, is_led, line_among, one_course, painted, texts_in,
};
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
    /// It is an arrow that goes along with what it holds on to, or a line of a form.
    pub link: Option<Link>,
    /// What it is, in a word for whoever cannot see it.
    pub what: &'static str,
    /// How its words look.
    pub looks: Looks,
    /// The line that the words go along.
    pub along: Option<Led>,
    /// Of several lines, the one that was drawn last.
    pub newest: bool,
    /// What it is made of, if that can be told apart: lines that touch each other, and what is in a group.
    pub parts: Vec<Thing>,
    /// Of a part: the other part that it belongs to, by its place among them.
    pub within: Option<usize>,
}

/// What a text goes along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Led {
    /// Its place in the list, and that of a part of it.
    pub thing: usize,
    pub part: Option<usize>,
    /// The line or the text is not as it was then.
    pub changed: bool,
}

/// Where an arrow leads.
#[derive(Clone, Debug, Default)]
pub struct Link {
    /// The places in the list of what it holds on to. None: nothing there, or nothing that is in the list.
    pub ends: [Option<usize>; 2],
    /// Points along it, in pixels: the box around an arrow is mostly empty.
    pub way: Vec<P>,
}

/// The first number of things that are new. Before that are those of the list.
pub const NEW: usize = 1000;
/// From here on there are the parts of things, see `part`.
const PARTS: usize = 10_000;

/// The number of a part of something in the list. Both count from 0 on.
pub fn part(thing: usize, part: usize) -> usize {
    PARTS * (thing + 1) + part.min(PARTS - 1)
}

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
    /// So many times as large as now, all of it together and around its middle.
    Size(Vec<usize>, f64),
    /// Other lines in the place of those that are there, in a field of 100 by 100.
    Redraw(Vec<usize>, Vec<Vec<P>>),
    /// An arrow from the first to the second, a word beside it, or nothing, and whether it has gaps.
    Arrow([Vec<usize>; 2], String, bool),
    /// So many times as thick as now.
    Thick(Vec<usize>, f64),
    /// Arrows with gaps in their line, or without.
    Dashed(Vec<usize>, bool),
    /// What is inside of its lines: nothing, or whether it is hatched, and a color, or that of the line.
    Fill(Vec<usize>, Option<(bool, Option<[u8; 3]>)>),
    /// Lines, words, and where the middle goes.
    Draw(Vec<Vec<P>>, String, P),
    Write(String, P),
    /// Texts in another form, or along something that has a line.
    Bend(Vec<usize>, Way<usize>),
    /// Some of the words in another color.
    Paint(Vec<usize>, [u8; 3], Vec<String>),
    /// Something from the internet, on a card.
    Card(Found),
}

impl Order {
    /// First there has to be everything, in its last size, and then it gets its place.
    fn turn(&self) -> u8 {
        match self {
            Self::New(..) => 0,
            Self::Words(..) | Self::Redraw(..) => 1,
            // What goes along a line waits until that is where it stays.
            Self::Bend(_, Way::Along(_)) | Self::Paint(..) => 5,
            Self::Bend(..) => 1,
            Self::Remove(_) | Self::Size(..) => 2,
            Self::Arrange(..) => 3,
            // What it leads to has to be where it stays.
            Self::Arrow(..) => 6,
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
const LINKS: usize = 160;
/// So many parts of one thing are told, the largest ones, and so many of all of them.
const PIECES: usize = 16;
const ALL_PIECES: usize = 200;
/// How thick the arrows between things are, in points.
const LINK: f64 = 2.4;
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

    /// Everything that can be seen, in the order in which one reads, and after that the arrows between it, which go along.
    /// Without what is locked. None: there is too much of it.
    pub fn things_in_view(&self, r: &mut TileRenderer) -> Option<Vec<Thing>> {
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let view = [from[0], from[1], to[0], to[1]];
        let mut keys: Vec<u64> = r.look(&view).into_iter().map(|l| l.0).collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.len() > STROKES {
            return None;
        }
        let seen: Vec<Drawn> = keys.iter().filter_map(|k| r.drawn(*k)).collect();
        let links = seen
            .iter()
            .filter(|d| is_link(d) && !d.stroke().extra().locked);
        let links: Vec<Drawn> = links.take(LINKS).cloned().collect();
        // The word beside an arrow is a part of it.
        let mut named: HashSet<u64> = HashSet::new();
        let mut arrows: Vec<Vec<Drawn>> = Vec::new();
        if !links.is_empty() {
            let there = r.document();
            for d in links {
                let mut own = words_beside(&d, &there);
                own.retain(|w| !w.stroke().extra().locked);
                named.extend(own.iter().map(|w| w.key));
                own.insert(0, d);
                arrows.push(own);
            }
        }
        let free = |d: &Drawn| !d.stroke().extra().locked && !is_link(d) && !named.contains(&d.key);
        let mut all: Vec<Drawn> = seen.into_iter().filter(free).collect();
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
                // A text along a line lies beside lines, and not in them.
                let own = |l: &[usize]| l.iter().map(|i| all[*i].clone()).collect::<Vec<_>>();
                let led = lists[b].iter().all(|i| is_led(&all[*i])) && {
                    let lines = courses(&own(&lists[a]), r.place());
                    !lines.is_empty() && lines.iter().all(Course::is_open)
                };
                if !led && inner.as_ref().is_some_and(inside) {
                    joined.join(lists[a][0], lists[b][0]);
                }
            }
        }
        let lists = joined.lists();
        if lists.len() > THINGS {
            return None;
        }
        let thing = |l: &[usize]| {
            let own: Vec<Drawn> = l.iter().map(|i| all[*i].clone()).collect();
            Some(Thing {
                keys: keys_of(&own),
                words: words_on(&own),
                written: is_text(l),
                area: self.to_pixels(area(l)?),
                link: None,
                what: what(&own),
                looks: Looks::of(&own),
                along: None,
                newest: false,
                parts: Vec::new(),
                within: None,
            })
        };
        let long = |t: &Thing| (t.area[2] - t.area[0]).hypot(t.area[3] - t.area[1]);
        // With the lines of its groups, if there is more in it than those.
        let whole = |l: &Vec<usize>| {
            let mut t = thing(l)?;
            // Groups stay whole, and every other line is a part of its own.
            let mut parts: BTreeMap<(Id, usize), Vec<usize>> = BTreeMap::new();
            for &i in l {
                let group = all[i].stroke().extra().group;
                let alone = group.is_none()
                    || (sizes[&group] < 2 && all[i].stroke().extra().text.is_none());
                let own = if alone { (Id::NONE, i) } else { (group, 0) };
                parts.entry(own).or_default().push(i);
            }
            let inside = |l: &[usize]| -> Vec<Thing> {
                let all = pieces(&all, l, close, r);
                let mut all: Vec<Thing> = all.iter().filter_map(|l| thing(l)).collect();
                all.sort_by(|a, b| long(b).total_cmp(&long(a)));
                all.truncate(PIECES);
                all
            };
            let mut inner = Vec::new();
            if parts.len() > 1 {
                let own = parts.values().filter_map(|l| Some((thing(l)?, l)));
                let mut own: Vec<(Thing, &Vec<usize>)> = own.collect();
                own.sort_by(|a, b| long(&b.0).total_cmp(&long(&a.0)));
                own.truncate(PIECES);
                for (k, (_, l)) in own.iter().enumerate() {
                    let all = inside(l).into_iter();
                    inner.extend(all.map(|p| Thing {
                        within: Some(k),
                        ..p
                    }));
                }
                t.parts = own.into_iter().map(|o| o.0).collect();
            } else {
                t.parts = inside(l);
            }
            Some((t, inner))
        };
        let mut things: Vec<(Thing, Vec<Thing>)> = lists.iter().filter_map(whole).collect();
        let row = 60.0 * self.scale;
        let at = |t: &Thing| ((t.area[1] / row).floor(), t.area[0]);
        let reads = |a: &Thing, b: &Thing| {
            let (a, b) = (at(a), at(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        };
        things.sort_by(|a, b| reads(&a.0, &b.0));
        let mut left = ALL_PIECES;
        for (t, _) in &mut things {
            // Some of them alone would look as if that were all.
            if t.parts.len() > left {
                t.parts.clear();
            }
            left -= t.parts.len();
        }
        for (t, inner) in &mut things {
            if !t.parts.is_empty() && inner.len() <= left {
                left -= inner.len();
                t.parts.append(inner);
            }
        }
        let mut things: Vec<Thing> = things.into_iter().map(|t| t.0).collect();
        let mut holds: HashMap<Id, usize> = HashMap::new();
        for (i, t) in things.iter().enumerate() {
            let own: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
            holds.extend(groups_of(own.iter()).into_iter().map(|g| (g, i)));
        }
        let arrow = |own: &Vec<Drawn>| {
            let mut way = Vec::new();
            along(&own[0], close, r, |[x, y]| {
                let b = self.to_pixels([x, y, x, y]);
                way.push([b[0], b[1]]);
            });
            let a = own[0].stroke().extra().arrow.unwrap_or_default();
            Some(Thing {
                keys: keys_of(own),
                words: words_on(own),
                written: false,
                area: self.to_pixels(extent(own, close, r)?),
                link: Some(Link {
                    ends: [a.from, a.to].map(|g| holds.get(&g).copied()),
                    way,
                }),
                what: "arrow",
                looks: Looks::of(own),
                along: None,
                newest: false,
                parts: Vec::new(),
                within: None,
            })
        };
        let mut arrows: Vec<Thing> = arrows.iter().filter_map(arrow).collect();
        arrows.sort_by(reads);
        things.extend(arrows);
        self.tell_lines(&mut things, r);
        Some(things)
    }

    /// Which line each text goes along, and which one was drawn last: whoever hears "the line" has to know which one is meant.
    fn tell_lines(&self, things: &mut [Thing], r: &TileRenderer) {
        type At = (usize, Option<usize>);
        let mut all: Vec<(At, Vec<Drawn>)> = Vec::new();
        for (i, t) in things.iter().enumerate() {
            let parts = t.parts.iter().enumerate().map(|(k, p)| ((i, Some(k)), p));
            for (at, t) in [((i, None), t)].into_iter().chain(parts) {
                let mut own: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
                own.sort_by_key(|d| d.key);
                all.push((at, own));
            }
        }
        let lines: Vec<&(At, Vec<Drawn>)> = all
            .iter()
            .filter(|(_, own)| one_course(own, r.place()).is_some())
            .collect();
        fn of(things: &mut [Thing], (i, k): (usize, Option<usize>)) -> &mut Thing {
            match k {
                Some(k) => &mut things[i].parts[k],
                None => &mut things[i],
            }
        }
        for (at, own) in &all {
            if !own.is_empty() && own.iter().all(is_led) {
                let how = |l: &&(At, Vec<Drawn>)| {
                    let same = follows(own, &one_course(&l.1, &own[0].place)?)?;
                    Some(Led {
                        thing: l.0.0,
                        part: l.0.1,
                        changed: !same,
                    })
                };
                let found = lines.iter().filter_map(|l| how(l));
                of(things, *at).along = found.min_by_key(|l| l.changed);
            }
        }
        let open = lines.iter().filter_map(|(at, own)| {
            let line = one_course(own, r.place())?;
            (line.is_open() && !own.iter().any(is_link)).then_some((line.key, *at))
        });
        let mut open: Vec<(u64, At)> = open.collect();
        // A part that is all of a thing is the same line.
        open.sort_unstable();
        open.dedup_by_key(|l| l.0);
        if let [_, .., last] = open[..] {
            of(things, last.1).newest = true;
        }
    }

    /// Where something is that the person has locked, in pixels: nobody else may change it. At most eight.
    pub fn locked_in_view(&self, r: &mut TileRenderer) -> Vec<[f64; 4]> {
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let mut all: BTreeMap<(Id, u64), Vec<u64>> = BTreeMap::new();
        let there = r.look(&[from[0], from[1], to[0], to[1]]);
        let mut keys: Vec<u64> = there.into_iter().map(|l| l.0).collect();
        keys.sort_unstable();
        keys.dedup();
        for k in keys {
            let Some(d) = r.drawn(k).filter(|d| d.stroke().extra().locked) else {
                continue;
            };
            let group = d.stroke().extra().group;
            let alone = if group.is_some() { 0 } else { k };
            all.entry((group, alone)).or_default().push(k);
        }
        let areas = all.values().filter_map(|l| self.extent_of(l, r));
        areas.take(8).map(|a| self.to_pixels(a)).collect()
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
        let mut thicker: Vec<u64> = Vec::new();
        let mut all: BTreeMap<usize, Thing> = things.iter().cloned().enumerate().collect();
        for (i, t) in things.iter().enumerate() {
            let own = t.parts.iter().cloned().enumerate();
            all.extend(own.map(|(k, p)| (part(i, k), p)));
        }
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
                        link: None,
                        what: "drawing",
                        looks: Looks::default(),
                        along: None,
                        newest: false,
                        parts: Vec::new(),
                        within: None,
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
                            let other = self.reword(t, words, &mut step, r)?;
                            touched.extend(&t.keys);
                            come_instead(&mut all, &other);
                        }
                    }
                }
                Order::Remove(list) => {
                    // Without its title or its text, a card is as high as what is left of it.
                    let mut on_cards: BTreeMap<Id, (Vec<usize>, Vec<u64>)> = BTreeMap::new();
                    for i in list {
                        let Some(t) = all.get(i).filter(|t| t.written) else {
                            continue;
                        };
                        let first = t.keys.first().and_then(|k| r.drawn(*k));
                        let group = first.map_or(Id::NONE, |d| d.stroke().extra().group);
                        let own = on_cards.entry(group).or_default();
                        own.0.push(*i);
                        own.1.extend(&t.keys);
                    }
                    for (group, (own, keys)) in on_cards {
                        if group.is_some()
                            && let Some(new) = self.rewritten(group, &keys, "", r)
                        {
                            own.iter().for_each(|i| drop(all.remove(i)));
                            if let Some(new) = new {
                                touched.extend(keys_of(&new.after));
                                let other = self.put_card(new, &mut step, r)?;
                                come_instead(&mut all, &other);
                            }
                        }
                    }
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
                    let before = drawn_of(&all, &moved_with(&all, list), r);
                    if let Some(b) = extent(&before, CLOSE * self.pt(), r) {
                        let to = self.world(*to);
                        let by = [0, 1].map(|i| to[i] - (b[i] + b[i + 2]) / 2.0);
                        touched.extend(self.bring(&before, 1.0, by, &mut step, r)?);
                    }
                }
                Order::Color(list, [red, green, blue]) => {
                    let before = drawn_of(&all, list, r);
                    let new =
                        |d: &Drawn| d.changed(|s| recolor(s, |alpha| [*red, *green, *blue, alpha]));
                    let after: Vec<Drawn> = before.iter().map(new).collect();
                    touched.extend(keys_of(&after));
                    if !before.is_empty() {
                        self.put(&mut step, before, after, r)?;
                    }
                }
                Order::Paint(list, color, words) => {
                    for w in words {
                        let there = drawn_of(&all, list, r);
                        let Some((before, after)) = painted(&there, w, *color) else {
                            continue;
                        };
                        touched.extend(keys_of(&after));
                        if !before.is_empty() {
                            self.put(&mut step, before, after, r)?;
                        }
                    }
                }
                Order::Bend(list, way) => {
                    let line = match way {
                        Way::Along(i) => drawn_of(&all, &[*i], r),
                        _ => Vec::new(),
                    };
                    for i in list {
                        let moves = !used.contains(i);
                        for own in texts_in(&drawn_of(&all, &[*i], r)) {
                            let other = self.bend(&all, &own, way, &line, moves, &mut step, r)?;
                            touched.extend(&other.1);
                            come_instead(&mut all, &other);
                        }
                    }
                }
                Order::Size(list, by) => {
                    let before = drawn_of(&all, &moved_with(&all, list), r);
                    if let Some(b) = extent(&before, CLOSE * self.pt(), r) {
                        let shift = [0, 1].map(|i| (b[i + 2] - b[i]) * (1.0 - by) / 2.0);
                        let keys = self.bring(&before, *by, shift, &mut step, r)?;
                        // A line that becomes shorter is still as thick.
                        let (mut old, mut new) = (Vec::new(), Vec::new());
                        for i in list {
                            let own = drawn_of(&all, &[*i], r);
                            if one_course(&own, r.place()).is_none() {
                                continue;
                            }
                            for d in own.into_iter().filter(|d| keys.contains(&d.key)) {
                                new.push(d.changed(|s| s.width = (f64::from(s.width) / by) as f32));
                                old.push(d);
                            }
                        }
                        if !old.is_empty() {
                            self.put(&mut step, old, new, r)?;
                        }
                        touched.extend(keys);
                    }
                }
                Order::Redraw(list, lines) => {
                    for i in list {
                        if let Some(t) = all.get_mut(i).filter(|t| t.link.is_none()) {
                            let other = self.redraw(t, lines, &mut step, r)?;
                            touched.extend(&t.keys);
                            come_instead(&mut all, &other);
                        }
                    }
                }
                Order::Thick(list, by) => {
                    let before = drawn_of(&all, list, r);
                    let is_line = |d: &&Drawn| {
                        let e = d.stroke().extra();
                        e.text.is_none() && d.stroke().image().is_none()
                    };
                    // Words get bold only if they are meant alone.
                    let lines: Vec<Drawn> = before.iter().filter(is_line).cloned().collect();
                    let before = if lines.is_empty() { before } else { lines };
                    let new = |d: &Drawn| d.changed(|s| s.width *= *by as f32);
                    let after: Vec<Drawn> = before.iter().map(new).collect();
                    thicker.extend(keys_of(&after));
                    touched.extend(keys_of(&after));
                    if !before.is_empty() {
                        self.put(&mut step, before, after, r)?;
                    }
                }
                Order::Dashed(list, on) => {
                    let mut before = drawn_of(&all, list, r);
                    before.retain(|d| d.stroke().extra().arrow.is_some());
                    let new = |d: &Drawn| d.changed(|s| s.set_dashed(*on));
                    let after: Vec<Drawn> = before.iter().map(new).collect();
                    touched.extend(keys_of(&after));
                    if !before.is_empty() {
                        self.put(&mut step, before, after, r)?;
                    }
                }
                Order::Fill(list, inside) => {
                    for i in list {
                        let own = drawn_of(&all, &[*i], r);
                        if let Some((by, new)) = self.fill_in(&own, *inside, &mut step, r)? {
                            touched.push(new);
                            come_instead(&mut all, &(vec![by], vec![by, new]));
                        }
                        touched.extend(keys_of(&own));
                    }
                }
                Order::Arrow(ends, words, dashed) => {
                    let ends = ends.each_ref().map(|l| {
                        let own = drawn_of(&all, &without_links(&all, l), r);
                        keys_of(&own)
                    });
                    let others = things_of(&all).filter(|(_, t)| {
                        let own = |k| ends.iter().any(|e| e.contains(k));
                        !t.keys.iter().any(own)
                    });
                    let others = others.filter_map(|(_, t)| self.extent_of(&t.keys, r));
                    let others: Vec<[f64; 4]> = others.collect();
                    let how = (color, *dashed);
                    touched.extend(self.link(ends, words, how, &others, &mut step, r)?);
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
        // The head of an arrow is as large as its line is thick. Only now: before, it would look as if it had been moved.
        for k in thicker {
            let Some(d) = r.drawn(k) else { continue };
            let link = d.stroke().extra().arrow.filter(|_| is_link(&d));
            if let Some(new) = link.and_then(|a| self.pointed_anew(&d, a, r)) {
                self.put(&mut step, vec![d], vec![new], r)?;
            }
        }
        self.drop_along(me, &mut step, r)?;
        self.note(step, r);
        self.refresh();
        touched.retain(|k| r.drawn(*k).is_some());
        let area = self.extent_of(&touched, r);
        Ok(Some(area.map_or(room, |b| self.to_pixels(b))))
    }

    /// Gives a text another form, if it stands for itself. `moves`: to where there is room, if it would lie on something then.
    #[allow(clippy::too_many_arguments)]
    fn bend(
        &mut self,
        all: &BTreeMap<usize, Thing>,
        own: &[Drawn],
        way: &Way<usize>,
        line: &[Drawn],
        moves: bool,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Instead> {
        if !self.stands_alone(&own[0], r) {
            return Ok(Instead::default());
        }
        let way = match way {
            Way::Shape(s) => Way::Shape(*s),
            Way::Path(p) => Way::Path(p.clone()),
            Way::Along(_) => match line_among(line, own) {
                Some(l) => Way::Along(l),
                None => return Ok(Instead::default()),
            },
        };
        let mut new = self.formed(self.doc.me, own, &way);
        let more = new.iter().filter(|d| d.key == 0).count();
        let layer = own[0].stroke().extra().layer;
        let mut keys = r.keys_at_end(more, self.doc.rank(layer), true).into_iter();
        for d in new.iter_mut().filter(|d| d.key == 0) {
            *d = d.clone().with_key(keys.next().unwrap_or_default());
        }
        let gone = keys_of(own);
        let before = extent(own, CLOSE * self.pt(), r);
        self.put(step, own.to_vec(), new.clone(), r)?;
        let mut there = keys_of(&new);
        let now = extent(&new, CLOSE * self.pt(), r);
        if let (Some(before), Some(now)) = (before, now)
            && moves
            && !matches!(way, Way::Along(_))
        {
            let others = things_of(all).filter(|(_, t)| !t.keys.iter().any(|k| gone.contains(k)));
            let others: Vec<[f64; 4]> = others
                .filter_map(|(_, t)| self.extent_of(&t.keys, r))
                .collect();
            let lies = |o: &[f64; 4]| overlap(o, &now) && !overlap(o, &before);
            if others.iter().any(lies) {
                let taken: Vec<[f64; 4]> = others.iter().map(|o| self.to_pixels(*o)).collect();
                let [x, y, right, foot] = self.to_pixels(now);
                let size = [right - x, foot - y];
                if let Some(free) = self.room_beside([x, y], size, &taken, r) {
                    let by = [free[0] - x, free[1] - y].map(|v| v / self.cam.zoom);
                    there = self.bring(&new, 1.0, by, step, r)?;
                }
            }
        }
        Ok((gone, there))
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
        let after = bending::moved(r.moving(&keys_of(before), &m), r.place().depth);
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
        let areas = things_of(all).filter_map(|(_, t)| self.extent_of(&t.keys, r));
        taken.extend(areas.map(|b| self.to_pixels(b)));
        taken
    }

    /// Color inside of these lines, or none. What none of them goes around alone they may go around together: then there is
    /// something new, and the key of a line that it belongs to comes with it.
    fn fill_in(
        &mut self,
        own: &[Drawn],
        inside: Option<(bool, Option<[u8; 3]>)>,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Option<(u64, u64)>> {
        let mut before: Vec<Drawn> = own.to_vec();
        before.retain(|d| select::can_be_filled(d.stroke()));
        let mut after = Vec::new();
        let Some((hatch, color)) = inside else {
            before.retain(|d| d.stroke().extra().fill.is_some());
            for d in before.iter().filter(|d| !select::only_fill(d.stroke())) {
                after.push(with(d, |e| e.fill = None));
            }
            if !before.is_empty() {
                self.put(step, before, after, r)?;
            }
            return Ok(None);
        };
        if before.is_empty() {
            let Some((outline, by)) = select::figure(&keys_of(own), r) else {
                return Ok(None);
            };
            let Some(new) = self.filled_between(&outline, by, hatch, color, r) else {
                return Ok(None);
            };
            let group = r.drawn(by).map_or(Id::NONE, |d| d.stroke().extra().group);
            let new = with(&new, |e| e.group = group);
            let key = new.key;
            self.put(step, Vec::new(), vec![new], r)?;
            return Ok(Some((by, key)));
        }
        for d in &before {
            let was = d.stroke().extra().fill.and_then(|f| f.color);
            let line = d.stroke().color;
            let color = color.or(was);
            let color = color.filter(|c| select::only_fill(d.stroke()) || c[..] != line[..3]);
            after.push(with(d, |e| e.fill = Some(Fill { hatch, color })));
        }
        self.put(step, before, after, r)?;
        Ok(None)
    }

    /// Puts a card there that has other words, and those below it further down. What was there, and what is there now.
    fn put_card(
        &self,
        new: writing::Rewritten,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Instead> {
        let other = (keys_of(&new.before), keys_of(&new.after));
        self.put(step, new.before, new.after, r)?;
        for (all, by) in new.down {
            let after = TileRenderer::shifted(&all, [0.0, by], &r.place().clone());
            self.put(step, all, after, r)?;
        }
        Ok(other)
    }

    /// Writes other words where there are some, as high and in the same color.
    fn reword(
        &mut self,
        t: &mut Thing,
        words: &str,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Instead> {
        let nothing = Instead::default();
        let all: Vec<Drawn> = t.keys.iter().filter_map(|k| r.drawn(*k)).collect();
        let is_text = |d: &&Drawn| d.stroke().extra().text.is_some();
        let old: Vec<Drawn> = all.iter().filter(is_text).cloned().collect();
        let on_card = |d: &&Drawn| d.stroke().extra().card.is_some();
        let on = all.iter().find(on_card).or(old.first());
        let group = on.map_or(Id::NONE, |d| d.stroke().extra().group);
        if group.is_some()
            && let Some(new) = self.rewritten(group, &t.keys, words, r)
        {
            let Some(new) = new else { return Ok(nothing) };
            // Something else that belongs to it stays.
            let before = keys_of(&new.before);
            t.keys.retain(|k| !before.contains(k));
            t.keys.extend(&new.own);
            t.words = words.into();
            return self.put_card(new, step, r);
        }
        let Some(first) = old.first() else {
            // An arrow can get a word that it did not have.
            if let (Some(_), [arrow]) = (&t.link, &all[..])
                && arrow.stroke().extra().arrow.is_some()
            {
                t.keys = self.name_link(arrow, words, step, r)?;
                t.words = words.into();
            }
            return Ok(nothing);
        };
        let e = first.stroke().extra().clone();
        let Some(was) = &e.text else {
            return Ok(nothing);
        };
        // A line that was short enough to have no end may get a long one now.
        let wrap = match f64::from(was.wrap) {
            0.0 if words.chars().count() > 28 => 16.0,
            wrap => wrap,
        };
        let same = |d: &&Drawn| d.stroke().extra().text == e.text;
        let own: Vec<Drawn> = old.iter().filter(same).cloned().collect();
        let new = self.letters_as(&own, self.doc.me, wrap, words, None);
        let keys = r.keys_at_end(new.len(), self.doc.rank(e.layer), true);
        let new = new.iter().zip(keys);
        let new: Vec<Drawn> = new
            .map(|(d, k)| with(d, |x| x.layer = e.layer).with_key(k))
            .collect();
        let gone = keys_of(&old);
        t.keys.retain(|k| !gone.contains(k));
        t.keys.extend(keys_of(&new));
        t.words = words.into();
        let other = (gone, keys_of(&new));
        self.put(step, old, new, r)?;
        Ok(other)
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
        // By their strokes: something and a part of it have different numbers.
        let mut moved: HashSet<u64> = HashSet::new();
        let mut cells: Vec<Cell> = Vec::new();
        let mut cell = |board: &Self, list: &[usize], heading: bool, r: &TileRenderer| {
            let mut drawn = drawn_of(all, &without_links(all, list), r);
            // Nothing can be in two places.
            drawn.retain(|d| moved.insert(d.key));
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
        let stay = things_of(all).filter_map(|(_, t)| {
            let own = t.keys.iter().filter(|k| !moved.contains(k));
            let own: Vec<u64> = own.copied().collect();
            Some(self.to_pixels(self.extent_of(&own, r)?))
        });
        let stay: Vec<[f64; 4]> = stay.collect();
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
            // Two parts of one group: an arrow would hold on to the same thing with both ends.
            if from == to {
                continue;
            }
            lines.push((ends, Some(Arrow { from, to })));
        }
        let world = |p: P| self.world([0, 1].map(|k| at[k] + p[k]));
        lines.extend(whole.lines.iter().map(|l| (l.map(world), None)));
        let layer = self.doc.active;
        let keys = r.keys_at_end(lines.len(), self.doc.rank(layer), true);
        let mut new = Vec::new();
        for ((ends, link), key) in lines.into_iter().zip(keys) {
            new.push(self.link_line(ends, link, None, FORM, key, r));
        }
        touched.extend(keys_of(&new));
        if !new.is_empty() {
            self.put(step, Vec::new(), new, r)?;
        }
        Ok(touched)
    }

    /// An arrow between two things, or a line of a form if it holds on to nothing.
    fn link_line(
        &mut self,
        ends: [P; 2],
        link: Option<Arrow>,
        bend: Option<Bend>,
        color: [u8; 4],
        key: u64,
        r: &mut TileRenderer,
    ) -> Drawn {
        let layer = self.doc.active;
        let mut s = self.arrow_stroke(ends);
        let width = (LINK * self.pt()) as f32;
        s.points = shapes::arrow(ends[0], ends[1], width.into(), self.pt());
        (s.width, s.color, s.id) = (width, color, self.doc.new_id());
        s.handles.clear();
        shapes::straighten(&mut s);
        if let Some(b) = bend {
            (s.points, s.handles) = b.arrow(ends, width.into(), self.pt());
        }
        s.set_dashed(false);
        s.set_extra(|e| (e.layer, e.arrow) = (layer, Some(link.unwrap_or_default())));
        let d = Drawn::new(r.place().clone(), s).with_key(key);
        // Not from middle to middle, but from edge to edge.
        let short = link.and_then(|a| self.pointed_anew(&d, a, r));
        short.unwrap_or(d)
    }

    /// An arrow from some strokes to others, with a word beside it. If there is one already, it stays and only gets the word.
    /// `others`: the boxes that it goes around, if it can.
    fn link(
        &mut self,
        ends: [Vec<u64>; 2],
        words: &str,
        (color, dashed): ([u8; 4], bool),
        others: &[[f64; 4]],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<u64>> {
        let [a, b] = &ends;
        if a.is_empty() || b.is_empty() || a.iter().any(|k| b.contains(k)) {
            return Ok(Vec::new());
        }
        let from = self.one_group(a, step, r)?;
        let to = self.one_group(b, step, r)?;
        if from == to {
            return Ok(Vec::new());
        }
        let link = Arrow { from, to };
        let there = r.document().into_iter().find(|d| {
            let e = d.stroke().extra();
            e.arrow == Some(link) && !e.locked
        });
        let arrow = match there {
            Some(d) => d,
            None => {
                let middle = |keys: &[u64]| {
                    let b = self.extent_of(keys, r).unwrap_or_default();
                    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
                };
                let ends = [middle(a), middle(b)];
                let keys = r.keys_at_end(1, self.doc.rank(self.doc.active), true);
                let Some(key) = keys.into_iter().next() else {
                    return Ok(Vec::new());
                };
                let mut best: Option<(usize, Drawn)> = None;
                for by in [0.0, 0.15, -0.15, 0.25, -0.25, 0.4, -0.4] {
                    let bend = (by != 0.0).then(|| Bend::to_side(by));
                    let d = self.link_line(ends, Some(link), bend, color, key, r);
                    let mut on = 0;
                    along(&d, CLOSE / 2.0 * self.pt(), r, |[x, y]| {
                        let lies = |o: &[f64; 4]| overlap(&[x, y, x, y], o);
                        on += usize::from(others.iter().any(lies));
                    });
                    if best.as_ref().is_none_or(|b| on < b.0) {
                        best = Some((on, d));
                    }
                    if on == 0 {
                        break;
                    }
                }
                let Some((_, mut d)) = best else {
                    return Ok(Vec::new());
                };
                if dashed {
                    d = d.changed(|s| s.set_dashed(true));
                }
                self.put(step, Vec::new(), vec![d.clone()], r)?;
                d
            }
        };
        if words.is_empty() {
            return Ok(vec![arrow.key]);
        }
        self.name_link(&arrow, words, step, r)
    }

    /// Writes a word beside the middle of an arrow, instead of the one that is there. The keys of both.
    fn name_link(
        &mut self,
        arrow: &Drawn,
        words: &str,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<u64>> {
        let old = words_beside(arrow, &r.document());
        let e = arrow.stroke().extra().clone();
        let group = if old.is_empty() {
            self.doc.new_id()
        } else {
            e.group
        };
        let (place, pt) = (r.place().clone(), self.pt());
        let map = arrow.place.to(&place);
        let on = |p: P| map.at(p);
        let s = arrow.stroke();
        let line = [0, 1].map(|i| on(s.points[i].map(f64::from)));
        let em = beside::LETTERS * pt;
        let wide = crate::font::Layout::new(words, 0.0).size[0] * em;
        let at = shapes::beside_middle(line, on(shapes::at(s, 0.5)), wide, em, pt);
        let new = self.letters(
            (self.doc.me, group),
            &place,
            (at, em, 0.0),
            words,
            cards::GRAY,
        );
        let keys = r.keys_at_end(new.len(), self.doc.rank(e.layer), true);
        let new = new.iter().zip(keys);
        let mut new: Vec<Drawn> = new
            .map(|(d, k)| with(d, |x| x.layer = e.layer).with_key(k))
            .collect();
        let mut before = old;
        before.push(arrow.clone());
        new.push(with(arrow, |x| x.group = group));
        let keys = keys_of(&new);
        self.put(step, before, new, r)?;
        Ok(keys)
    }

    /// Another course for something that is one line: as long as it was, as thick, and still the same one. None: it is more than that.
    fn redraw_line(&self, old: &[Drawn], line: &[P], r: &TileRenderer) -> Option<Drawn> {
        let first = old.iter().find(|d| !select::is_shadow(d.stroke()))?;
        let was = one_course(old, &first.place).filter(Course::is_open)?;
        if old.iter().any(is_link) {
            return None;
        }
        let b = extent(old, CLOSE * self.pt(), r)?;
        let map = r.place().to(&first.place);
        let (a, c) = (map.at([b[0], b[1]]), map.at([b[2], b[3]]));
        // Without the thickness, which comes on top of it.
        let side = (c[0] - a[0]).max(c[1] - a[1]) - 2.0 * was.half;
        let edge = |i: usize| {
            let all = || line.iter().map(|p| p[i]);
            (
                all().fold(f64::MAX, f64::min),
                all().fold(f64::MIN, f64::max),
            )
        };
        let (x, y) = (edge(0), edge(1));
        let long = (x.1 - x.0).max(y.1 - y.0);
        if long <= 0.0 || side <= 0.0 {
            return None;
        }
        let middle = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0];
        let of = [(x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0];
        let at = |p: &P| [0, 1].map(|i| (middle[i] + (p[i] - of[i]) * side / long) as f32);
        Some(first.changed(|s| {
            s.points = line.iter().map(at).collect();
            // Smooth through all points.
            (s.curve, s.handles, s.pressure) = (true, Vec::new(), Vec::new());
            s.tidy();
        }))
    }

    /// Draws something anew where it is, as large and in the same color. Its words stay, and arrows hold on to it as before.
    fn redraw(
        &mut self,
        t: &mut Thing,
        lines: &[Vec<P>],
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Instead> {
        let is_drawn = |d: &Drawn| {
            let e = d.stroke().extra();
            e.text.is_none() && e.card.is_none()
        };
        let there = |r: &TileRenderer| {
            let all = t.keys.iter().filter_map(|k| r.drawn(*k));
            all.filter(is_drawn).collect::<Vec<Drawn>>()
        };
        if lines.is_empty() || there(r).is_empty() {
            return Ok(Instead::default());
        }
        if let [line] = lines
            && let Some(one) = self.redraw_line(&there(r), line, r)
        {
            // A line stays one that the hand can bend, and that a text can go along.
            let old = there(r);
            let gone = keys_of(&old);
            t.keys.retain(|k| !gone.contains(k));
            t.keys.push(one.key);
            let other = (gone, vec![one.key]);
            self.put(step, old, vec![one], r)?;
            return Ok(other);
        }
        let group = self.one_group(&t.keys, step, r)?;
        let old = there(r);
        let Some(b) = extent(&old, CLOSE * self.pt(), r) else {
            return Ok(Instead::default());
        };
        let [x, y, right, foot] = self.to_pixels(b);
        let side = (right - x).max(foot - y);
        let shaded = old.iter().any(|d| select::is_shadow(d.stroke()));
        let first = old.iter().find(|d| !select::is_shadow(d.stroke()));
        let [red, green, blue, _] = first.unwrap_or(&old[0]).stroke().color;
        let small = Small {
            lines,
            words: "",
            corner: [(x + right - side) / 2.0, (y + foot - side) / 2.0],
            side: side / self.scale,
            wrap: 0.0,
            right: false,
            letters: beside::LETTERS,
        };
        let layer = old[0].stroke().extra().layer;
        let mut new = self.strokes_of(&[small], 100.0, [red, green, blue, 255], r);
        new.retain(|d| shaded || !select::is_shadow(d.stroke()));
        // As thick as it was, as far as that fits something so large.
        let wide = |d: &Drawn| f64::from(d.stroke().width) * d.place.to(r.place()).scale;
        let plain = |d: &&Drawn| !select::is_shadow(d.stroke());
        let mut was: Vec<f64> = old.iter().filter(plain).map(wide).collect();
        was.sort_by(f64::total_cmp);
        let made = new.iter().find(plain).map_or(0.0, wide);
        let most = made.max(0.04 * side / self.cam.zoom);
        let thicker = match was.get(was.len() / 2) {
            Some(w) if made > 0.0 => (w.min(most) / made) as f32,
            _ => 1.0,
        };
        let new: Vec<Drawn> = new
            .iter()
            .map(|d| d.changed(|s| s.width *= thicker))
            .map(|d| with(&d, |e| (e.layer, e.group) = (layer, group)))
            .collect();
        let gone = keys_of(&old);
        t.keys.retain(|k| !gone.contains(k));
        t.keys.extend(keys_of(&new));
        let other = (gone, keys_of(&new));
        self.put(step, old, new, r)?;
        Ok(other)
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
        let list = without_links(all, list);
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

/// It goes along with what it holds on to, or shows a form.
fn is_link(d: &Drawn) -> bool {
    let follows = |a: Arrow| a.from.is_some() || a.to.is_some();
    d.stroke().extra().arrow.is_some_and(follows) || d.stroke().color == FORM
}

/// The keys that were there, and those that are there now.
type Instead = (Vec<u64>, Vec<u64>);

/// Whatever had all of those strokes, such as the thing that they were a part of, has the new ones now.
fn come_instead(all: &mut BTreeMap<usize, Thing>, (gone, new): &Instead) {
    if gone.is_empty() {
        return;
    }
    for t in all.values_mut() {
        if gone.iter().all(|k| t.keys.contains(k)) {
            t.keys.retain(|k| !gone.contains(k));
            t.keys.extend(new);
        }
    }
}

fn what(all: &[Drawn]) -> &'static str {
    let is = |f: fn(&Stroke) -> bool| all.iter().all(|d| f(d.stroke()));
    let has_card = all.iter().any(|d| d.stroke().extra().card.is_some());
    let lines = all.iter().filter(|d| !select::is_shadow(d.stroke()));
    match lines.count() {
        _ if is(|s| s.extra().text.is_some()) => "words",
        _ if is(|s| s.image().is_some()) => "image",
        _ if is(select::only_fill) => "color",
        2.. if !has_card && one_course(all, &all[0].place).is_some() => "line",
        1 if has_card => "frame",
        _ if has_card => "card",
        1 => "line",
        _ => "drawing",
    }
}

/// What a group is made of: each text, and each line with its shadow. Nothing if that is all the same.
fn pieces(all: &[Drawn], list: &[usize], step: f64, r: &TileRenderer) -> Vec<Vec<usize>> {
    /// With more it is a drawing by hand that somebody has put into a group, and nobody can tell its lines apart.
    const MANY: usize = 200;
    if !(2..=MANY).contains(&list.len()) {
        return Vec::new();
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut lines: Vec<(usize, [f64; 4])> = Vec::new();
    let around = |i: usize| extent(std::slice::from_ref(&all[i]), step, r);
    for &i in list
        .iter()
        .filter(|i| !select::is_shadow(all[**i].stroke()))
    {
        let text = &all[i].stroke().extra().text;
        let same = |l: &&mut Vec<usize>| all[l[0]].stroke().extra().text == *text;
        match out.iter_mut().find(same).filter(|_| text.is_some()) {
            Some(l) => l.push(i),
            None => {
                if let (None, Some(b)) = (text, around(i)) {
                    lines.push((out.len(), b));
                }
                out.push(vec![i]);
            }
        }
    }
    for &i in list.iter().filter(|i| select::is_shadow(all[**i].stroke())) {
        let Some(b) = around(i) else { continue };
        // It has the shape of its line, only a little beside it.
        let far = |a: &[f64; 4]| (0..4).map(|k| (a[k] - b[k]).abs()).sum::<f64>();
        let own = lines.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
        if let Some((l, _)) = own {
            out[*l].push(i);
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// What is written there, each text once.
fn words_on(all: &[Drawn]) -> String {
    let mut words: Vec<String> = Vec::new();
    for t in all.iter().filter_map(|d| d.stroke().extra().text.as_ref()) {
        let t = t.content.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.contains(&t) {
            words.push(t);
        }
    }
    words.join(" / ")
}

/// Without the parts, which would count twice, and without the arrows, which take no place.
fn things_of(all: &BTreeMap<usize, Thing>) -> impl Iterator<Item = (&usize, &Thing)> {
    all.iter().filter(|(i, t)| **i < PARTS && t.link.is_none())
}

fn without_links(all: &BTreeMap<usize, Thing>, list: &[usize]) -> Vec<usize> {
    let is = |i: &&usize| all.get(i).is_some_and(|t| t.link.is_none());
    list.iter().filter(is).copied().collect()
}

/// Arrows go along anyway with what they hold on to. Moved with only a part of that, they would let go of the rest. Alone, they are
/// meant themselves.
fn moved_with(all: &BTreeMap<usize, Thing>, list: &[usize]) -> Vec<usize> {
    let things = without_links(all, list);
    if things.is_empty() {
        list.to_vec()
    } else {
        things
    }
}

/// The strokes of these things that are still there.
fn drawn_of(all: &BTreeMap<usize, Thing>, list: &[usize], r: &TileRenderer) -> Vec<Drawn> {
    let keys = list.iter().filter_map(|i| all.get(i)).flat_map(|t| &t.keys);
    // Something and a part of it may both be meant.
    let mut had = HashSet::new();
    let keys = keys.filter(|k| had.insert(**k));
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
        // The arrow comes after them, and one knows where it leads.
        assert_eq!(things.len(), 3);
        let ends = things[2].link.as_ref().unwrap().ends;
        assert!(ends == [Some(0), Some(1)] || ends == [Some(1), Some(0)]);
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
        // They come after the things, and the house with its window is still one.
        let now = b.things_in_view(&mut r).unwrap();
        let count = |all: &[Thing]| all.iter().filter(|t| t.link.is_none()).count();
        assert_eq!((count(&now), now.len()), (5, 9), "{now:?}");
        assert!(now[..5].iter().all(|t| t.link.is_none()));
        // In another form the old arrows are gone.
        let all = (0..5).map(one).collect();
        let line = [Order::Arrange(Vec::new(), vec![(Form::Time, vec![all])])];
        b.obey(&now, &line, ROOM, PINK, &mut r).unwrap();
        let axis = arrows(&mut r);
        assert_eq!(axis.len(), 1);
        assert_eq!(axis[0].stroke().extra().arrow, Some(Arrow::default()));
        // And so is the line of time in rows.
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!((count(&now), now.len()), (5, 6));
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

    /// Pulled by hand from the house to the cross.
    fn pull_arrow(b: &mut Board, r: &mut TileRenderer) {
        for e in [
            Input::Use(Tool::Arrow),
            Input::Move([400.0, 350.0]),
            Input::Primary(true),
            Input::Move([500.0, 450.0]),
            Input::Move([640.0, 520.0]),
            Input::Primary(false),
        ] {
            b.handle(Instant::now(), e, r).unwrap();
        }
        b.land(r);
    }

    fn held(d: &Drawn) -> [bool; 2] {
        let a = d.stroke().extra().arrow.unwrap();
        [a.from.is_some(), a.to.is_some()]
    }

    #[test]
    fn arrows_can_be_changed_and_taken_away() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        pull_arrow(&mut b, &mut r);
        let was = r.document().len();
        let me = b.doc.me;
        let obey = |b: &mut Board, r: &mut TileRenderer, all: &[Order]| {
            let things = b.things_in_view(r).unwrap();
            assert!(b.obey(&things, all, ROOM, PINK, r).unwrap().is_some());
        };
        let red = [200, 10, 20];
        // Another color or a word is no reason to let go.
        obey(
            &mut b,
            &mut r,
            &[
                Order::Color(vec![2], red),
                Order::Words(vec![2], "führt zu".into()),
            ],
        );
        let now = arrows(&mut r);
        assert_eq!((now.len(), held(&now[0])), (1, [true; 2]));
        assert_eq!(now[0].stroke().color, [200, 10, 20, 255]);
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((things.len(), &things[2].words[..]), (3, "führt zu"));
        // Another word comes in the place of the first, and all of it goes at once.
        obey(&mut b, &mut r, &[Order::Words(vec![2], "dann".into())]);
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((things.len(), &things[2].words[..]), (3, "dann"));
        // Moved with only one of its things, it goes along and still holds on to both.
        obey(&mut b, &mut r, &[Order::Move(vec![0, 2], [800.0, 150.0])]);
        assert_eq!(held(&arrows(&mut r)[0]), [true; 2]);
        obey(&mut b, &mut r, &[Order::Remove(vec![2])]);
        assert_eq!((arrows(&mut r).len(), r.document().len()), (0, was - 1));
        assert_eq!(b.things_in_view(&mut r).unwrap().len(), 2);
        for _ in 0..4 {
            assert!(b.undo(me, &mut r).unwrap());
        }
        assert_eq!((arrows(&mut r).len(), r.document().len()), (1, was));
        // What is locked stays, and one is told where it is.
        assert!(b.locked_in_view(&mut r).is_empty());
        let key = arrows(&mut r)[0].key;
        let lock = |d: &Drawn| with(d, |e| e.locked = true);
        let (old, new) = (r.drawn(key).unwrap(), lock(&r.drawn(key).unwrap()));
        r.replace(&[old.key], &[new]).unwrap();
        assert_eq!(b.things_in_view(&mut r).unwrap().len(), 2);
        assert_eq!(b.locked_in_view(&mut r).len(), 1);
    }

    /// Those that came with a form can go without it.
    #[test]
    fn the_arrows_of_a_form_can_be_taken_away() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [420.0, 210.0]);
        let things = b.things_in_view(&mut r).unwrap();
        let chain = vec![vec![vec![0], vec![1], vec![2]]];
        let chain = [Order::Arrange(Vec::new(), vec![(Form::Chain, chain)])];
        b.obey(&things, &chain, ROOM, PINK, &mut r).unwrap();
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((arrows(&mut r).len(), things.len()), (2, 5));
        // Also if somebody puts them into the form as if they were things.
        let again = vec![vec![vec![0], vec![3], vec![1], vec![4], vec![2]]];
        let again = [Order::Arrange(Vec::new(), vec![(Form::Chain, again)])];
        b.obey(&things, &again, ROOM, PINK, &mut r).unwrap();
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((arrows(&mut r).len(), things.len()), (2, 5));
        let first = [Order::Remove(vec![3])];
        b.obey(&things, &first, ROOM, PINK, &mut r).unwrap();
        assert_eq!(arrows(&mut r).len(), 1);
    }

    #[test]
    fn arrows_are_drawn_from_one_thing_to_another() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let things = b.things_in_view(&mut r).unwrap();
        let link = |words: &str| [Order::Arrow([vec![0], vec![1]], words.into(), false)];
        b.obey(&things, &link(""), ROOM, PINK, &mut r).unwrap();
        let now = arrows(&mut r);
        assert_eq!((now.len(), held(&now[0])), (1, [true; 2]));
        assert_eq!(now[0].stroke().color, PINK);
        // From edge to edge, and not across what it leads to.
        let [from, to] = [0, 1].map(|i| {
            let p = now[0].stroke().points[i].map(f64::from);
            let b = b.to_pixels([p[0], p[1], 0.0, 0.0]);
            [b[0], b[1]]
        });
        let far =
            |p: P, a: [f64; 4]| (p[0] - (a[0] + a[2]) / 2.0).hypot(p[1] - (a[1] + a[3]) / 2.0);
        let ends = [far(from, things[0].area), far(to, things[1].area)];
        assert!(ends[0] > 50.0 && ends[1] > 15.0, "{ends:?}");
        // Once more it is the same one, now with a word.
        let things = b.things_in_view(&mut r).unwrap();
        b.obey(&things, &link("dann"), ROOM, PINK, &mut r).unwrap();
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((things.len(), arrows(&mut r).len()), (3, 1));
        assert_eq!(things[2].words, "dann");
        assert_eq!(things[2].link.as_ref().unwrap().ends, [Some(0), Some(1)]);
        // Nothing leads to itself.
        let own = [Order::Arrow([vec![0], vec![0, 1]], String::new(), false)];
        assert!(b.obey(&things, &own, ROOM, PINK, &mut r).unwrap().is_none());
    }

    #[test]
    fn an_arrow_goes_around_what_is_in_its_way() {
        let (mut b, mut r) = board();
        for (i, w) in ["Fleisch", "Tisch", "Grillen"].into_iter().enumerate() {
            write(&mut b, &mut r, w, [200.0 + 200.0 * i as f64, 300.0]);
        }
        let things = b.things_in_view(&mut r).unwrap();
        let link = |to: usize| [Order::Arrow([vec![0], vec![to]], String::new(), false)];
        for (to, straight) in [(2, false), (1, true)] {
            b.obey(&things, &link(to), ROOM, PINK, &mut r).unwrap();
            let now = b.things_in_view(&mut r).unwrap();
            let is = |t: &&Thing| t.link.as_ref().is_some_and(|l| l.ends[1] == Some(to));
            let arrow = now.iter().find(is).unwrap();
            let on = |p: &P| overlap(&[p[0], p[1], p[0], p[1]], &things[3 - to].area);
            assert!(!arrow.link.as_ref().unwrap().way.iter().any(on));
            assert_eq!(
                arrow.area[3] - arrow.area[1] < 20.0,
                straight,
                "{:?}",
                arrow.area
            );
        }
    }

    #[test]
    fn title_and_text_of_a_card_are_changed_alone() {
        let (mut b, mut r) = board();
        let card = |i: usize| {
            Order::Card(Found {
                title: format!("Grill {i}"),
                text: "57 cm, 149 €".into(),
                source: "https://shop.example.com/a".into(),
                by: "Claude Code".into(),
                near: Some([300.0, 200.0, 320.0, 220.0]),
                ..Found::default()
            })
        };
        b.obey(&[], &[card(1)], ROOM, PINK, &mut r).unwrap();
        let there = |b: &mut Board, r: &mut TileRenderer| {
            let all = b.things_in_view(r).unwrap();
            assert_eq!((all.len(), all[0].what), (1, "card"));
            all
        };
        let find = |t: &Thing, w: &str| t.parts.iter().position(|p| p.words == w);
        let high = |t: &Thing| t.area[3] - t.area[1];
        let was = there(&mut b, &mut r);
        let inside = |r: &mut TileRenderer| {
            let all = r.document().into_iter();
            let mut all = all.filter(|d| d.stroke().extra().card.is_some());
            all.next().unwrap().stroke().extra().fill
        };
        let pale = inside(&mut r);
        assert!(pale.unwrap().color.is_some());
        assert_eq!(was[0].parts.len(), 4, "frame, title, text and source");
        let text = part(0, find(&was[0], "57 cm, 149 €").unwrap());
        let long =
            "Ein Grill mit Deckel, 57 cm breit, für 149 €, und dazu noch eine Haube gegen Regen";
        let orders = [
            Order::Words(vec![text], long.into()),
            // All of it goes along, also what is new.
            Order::Move(vec![0], [600.0, 500.0]),
        ];
        b.obey(&was, &orders, ROOM, PINK, &mut r).unwrap();
        let now = there(&mut b, &mut r);
        assert!(find(&now[0], "Grill 1").is_some() && find(&now[0], long).is_some());
        assert!(high(&now[0]) > high(&was[0]) + 10.0);
        assert_eq!(inside(&mut r), pale);
        // What is written stays inside of the frame.
        let frame = now[0]
            .parts
            .iter()
            .find(|p| p.what == "frame")
            .unwrap()
            .area;
        for p in &now[0].parts {
            assert!(
                p.area[1] >= frame[1] - 0.5 && p.area[3] <= frame[3] + 0.5,
                "{p:?}"
            );
        }
        let title = part(0, find(&now[0], "Grill 1").unwrap());
        b.obey(
            &now,
            &[Order::Words(vec![title], "Kugelgrill".into())],
            ROOM,
            PINK,
            &mut r,
        )
        .unwrap();
        let now = there(&mut b, &mut r);
        assert!(find(&now[0], "Kugelgrill").is_some() && find(&now[0], long).is_some());
        // Where it is from stays, whatever somebody says.
        let source = now[0]
            .parts
            .iter()
            .position(|p| p.words.contains("example"))
            .unwrap();
        let none = [Order::Words(vec![part(0, source)], "anderswo".into())];
        assert!(b.obey(&now, &none, ROOM, PINK, &mut r).unwrap().is_none());
        // Without its text it is lower.
        let text = part(0, find(&now[0], long).unwrap());
        b.obey(&now, &[Order::Remove(vec![text])], ROOM, PINK, &mut r)
            .unwrap();
        let last = there(&mut b, &mut r);
        assert_eq!(last[0].parts.len(), 3);
        assert!(high(&last[0]) < high(&now[0]) - 10.0);
        let me = b.doc.me;
        for _ in 0..3 {
            assert!(b.undo(me, &mut r).unwrap());
        }
        let back = there(&mut b, &mut r);
        assert_eq!((back[0].area, &back[0].words), (was[0].area, &was[0].words));
    }

    #[test]
    fn single_lines_of_a_small_drawing_can_be_reached() {
        let (mut b, mut r) = board();
        let house = vec![
            vec![
                [10.0, 40.0],
                [90.0, 40.0],
                [90.0, 95.0],
                [10.0, 95.0],
                [10.0, 40.0],
            ],
            vec![[5.0, 40.0], [50.0, 5.0], [95.0, 40.0]],
        ];
        let draw = [Order::Draw(house, "Haus".into(), [400.0, 300.0])];
        b.obey(&[], &draw, ROOM, PINK, &mut r).unwrap();
        let count = r.document().len();
        let all = b.things_in_view(&mut r).unwrap();
        assert_eq!((all.len(), all[0].parts.len()), (1, 3));
        let roof = |t: &Thing| {
            let is = |p: &Thing| p.what == "line" && p.area[3] - p.area[1] < 28.0;
            t.parts.iter().position(is)
        };
        let k = roof(&all[0]).unwrap();
        // With its shadow, which stays gray.
        assert_eq!(all[0].parts[k].keys.len(), 2);
        let red = [Order::Color(vec![part(0, k)], [200, 0, 0])];
        b.obey(&all, &red, ROOM, PINK, &mut r).unwrap();
        let colors = |r: &mut TileRenderer, c: [u8; 4]| {
            r.document()
                .iter()
                .filter(|d| d.stroke().color == c)
                .count()
        };
        assert_eq!(
            (
                colors(&mut r, [200, 0, 0, 255]),
                colors(&mut r, SHADOW_COLOR)
            ),
            (1, 2)
        );
        // Color inside of the walls only: the shadow is no shape.
        let fill = [Order::Fill(vec![0], Some((true, Some([0, 200, 0]))))];
        b.obey(&all, &fill, ROOM, PINK, &mut r).unwrap();
        let filled = |r: &mut TileRenderer| {
            let all = r.document();
            let all = all.iter().filter_map(|d| d.stroke().extra().fill);
            all.collect::<Vec<Fill>>()
        };
        let green = Fill {
            hatch: true,
            color: Some([0, 200, 0]),
        };
        assert_eq!(filled(&mut r), [green]);
        b.obey(&all, &[Order::Fill(vec![0], None)], ROOM, PINK, &mut r)
            .unwrap();
        assert!(filled(&mut r).is_empty());
        let gone = [Order::Remove(vec![part(0, k)])];
        b.obey(&all, &gone, ROOM, PINK, &mut r).unwrap();
        assert_eq!(r.document().len(), count - 2);
        // One line is left, and the name.
        let all = b.things_in_view(&mut r).unwrap();
        assert_eq!((all.len(), all[0].parts.len(), roof(&all[0])), (1, 2, None));
    }

    #[test]
    fn lines_get_thicker_and_arrows_get_gaps() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [420.0, 210.0]);
        let things = b.things_in_view(&mut r).unwrap();
        let widths = |r: &TileRenderer, t: &Thing| -> Vec<f32> {
            let all = t.keys.iter().filter_map(|k| r.drawn(*k));
            all.map(|d| d.stroke().width).collect()
        };
        let house = things.iter().position(|t| t.keys.len() == 3).unwrap();
        let cross = things.iter().position(|t| t.keys.len() == 2).unwrap();
        let was = widths(&r, &things[house]);
        let orders = [
            Order::Thick(vec![house], 2.0),
            Order::Arrow([vec![house], vec![cross]], String::new(), true),
        ];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let now = widths(&r, &things[house]);
        assert!(
            was.iter()
                .zip(&now)
                .all(|(a, b)| (b / a - 2.0).abs() < 0.01)
        );
        let arrow = arrows(&mut r).remove(0);
        assert!(arrow.stroke().is_dashed());
        let things = b.things_in_view(&mut r).unwrap();
        let orders = [
            Order::Dashed(vec![3, house], false),
            Order::Thick(vec![3], 2.0),
        ];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        let new = arrows(&mut r).remove(0);
        assert!(!new.stroke().is_dashed() && held(&new) == [true; 2]);
        assert!((new.stroke().width / arrow.stroke().width - 2.0).abs() < 0.01);
        // The three lines of the house go around something only together.
        let fill = [Order::Fill(vec![house], Some((false, Some([0, 0, 200]))))];
        let count = r.document().len();
        b.obey(&things, &fill, ROOM, PINK, &mut r).unwrap();
        assert_eq!(r.document().len(), count + 1);
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!(things.len(), 4);
        let is = |p: &&Thing| p.what == "color";
        assert!(things.iter().flat_map(|t| &t.parts).any(|p| is(&p)));
        let none = [Order::Fill(vec![house], None)];
        b.obey(&things, &none, ROOM, PINK, &mut r).unwrap();
        assert_eq!(r.document().len(), count);
    }

    /// An arrow that somebody has drawn by hand touches what it leads to.
    #[test]
    fn a_part_of_something_can_go_alone() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        draw(
            &mut b,
            &mut r,
            &[[402.0, 350.0], [450.0, 352.0], [520.0, 350.0]],
        );
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!((things.len(), things[0].parts.len()), (2, 4));
        let line = |t: &Thing| t.area[0] > 390.0;
        let k = things[0].parts.iter().position(line).unwrap();
        let count = r.document().len();
        let orders = [
            Order::Remove(vec![part(0, k)]),
            Order::Color(vec![0], [1, 2, 3]),
        ];
        b.obey(&things, &orders, ROOM, PINK, &mut r).unwrap();
        assert_eq!(r.document().len(), count - 1);
        let now = b.things_in_view(&mut r).unwrap();
        assert_eq!((now.len(), now[0].parts.len()), (2, 3));
        assert!(now[0].area[2] < 415.0, "{:?}", now[0].area);
        // In a form a part is not there twice, and what is left of the thing is not in its way.
        let cells = vec![vec![vec![0], vec![part(0, 0)], vec![1]]];
        let rows = [Order::Arrange(Vec::new(), vec![(Form::Rows, cells)])];
        let area = b.obey(&now, &rows, ROOM, PINK, &mut r).unwrap().unwrap();
        assert!((area[1] - now[0].area[1]).abs() < 30.0, "{area:?}");
        assert_eq!(b.things_in_view(&mut r).unwrap().len(), 2);
    }

    #[test]
    fn things_get_another_size_and_are_drawn_anew() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        pull_arrow(&mut b, &mut r);
        let things = b.things_in_view(&mut r).unwrap();
        let was = things[0].area;
        let size = |a: [f64; 4]| (a[2] - a[0]).max(a[3] - a[1]);
        let middle = |a: [f64; 4]| [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0];
        let near = |a: P, b: P, far: f64| (a[0] - b[0]).hypot(a[1] - b[1]) < far;
        let larger = [Order::Size(vec![0, 2], 1.5)];
        b.obey(&things, &larger, ROOM, PINK, &mut r).unwrap();
        let things = b.things_in_view(&mut r).unwrap();
        let now = things[0].area;
        assert!(
            (size(now) / size(was) - 1.5).abs() < 0.02,
            "{was:?} {now:?}"
        );
        assert!(near(middle(now), middle(was), 1.0));
        let cross = vec![
            vec![[4.0, 4.0], [96.0, 96.0]],
            vec![[96.0, 4.0], [4.0, 96.0]],
        ];
        let anew = [Order::Redraw(vec![0], cross)];
        b.obey(&things, &anew, ROOM, PINK, &mut r).unwrap();
        let things = b.things_in_view(&mut r).unwrap();
        assert_eq!(things.len(), 3);
        let new = things[0].area;
        assert!(near(middle(new), middle(now), 4.0) && size(new) > size(now) * 0.85);
        let strokes: Vec<Drawn> = things[0].keys.iter().filter_map(|k| r.drawn(*k)).collect();
        assert_eq!(strokes.len(), 2);
        // Ink, as the house was, and the arrow still leads from there.
        assert!(strokes.iter().all(|d| d.stroke().color != PINK));
        assert_eq!(held(&arrows(&mut r)[0]), [true; 2]);
        assert_eq!(things[2].link.as_ref().unwrap().ends, [Some(0), Some(1)]);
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
