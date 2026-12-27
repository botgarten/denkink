//! What somebody does on the canvas because the person tells them to: they say what belongs together and what shall become
//! of it, and here it is worked out where everything goes. All of it is one step for undoing.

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

/// What shall be done. Things are known by their places in the list, and several of them stay as they are to each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Below each other, each from left to right.
    Rows(Vec<Vec<Vec<usize>>>),
    /// Its middle goes there, in pixels.
    Move(Vec<usize>, P),
    Color(Vec<usize>, [u8; 3]),
    Remove(Vec<usize>),
    /// Lines in a field of 100 by 100, words that belong to them, and where the middle goes.
    Draw(Vec<Vec<P>>, String, P),
    Write(String, P),
}

/// More than that is not looked at, and nobody could say anything sensible about it.
const STROKES: usize = 4000;
const THINGS: usize = 80;
/// Lines that come so close to each other belong together, in points.
const CLOSE: f64 = 9.0;
/// Between things in a row, and between rows, in points.
const GAP: P = [44.0, 36.0];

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

/// The upper left corners of boxes with these sizes, in rows below each other. What is below each other begins at the same
/// place, and what is beside each other has its middle at the same height. Rows that are too long are broken.
fn grid(mut rows: Vec<Vec<(usize, P)>>, gap: P, wide: f64) -> (Vec<(usize, P)>, P) {
    let columns = |rows: &[Vec<(usize, P)>]| {
        // A heading alone in its row is no column.
        let mut all: Vec<f64> = Vec::new();
        for row in rows.iter().filter(|r| r.len() > 1) {
            for (i, (_, size)) in row.iter().enumerate() {
                match all.get_mut(i) {
                    Some(w) => *w = w.max(size[0]),
                    None => all.push(size[0]),
                }
            }
        }
        all
    };
    let long = |all: &[f64]| all.iter().sum::<f64>() + gap[0] * all.len().saturating_sub(1) as f64;
    while long(&columns(&rows)) > wide
        && let Some(i) = (0..rows.len()).max_by_key(|i| (rows[*i].len(), usize::MAX - i))
        && rows[i].len() > 1
    {
        let half = rows[i].len().div_ceil(2);
        let rest = rows[i].split_off(half);
        rows.insert(i + 1, rest);
    }
    let columns = columns(&rows);
    let (mut out, mut size, mut y) = (Vec::new(), [0.0f64; 2], 0.0);
    for row in rows.iter().filter(|r| !r.is_empty()) {
        let high = row.iter().map(|(_, s)| s[1]).fold(0.0, f64::max);
        let mut x = 0.0;
        for (i, (of, s)) in row.iter().enumerate() {
            out.push((*of, [x, y + (high - s[1]) / 2.0]));
            size[0] = size[0].max(x + s[0]);
            x += columns.get(i).copied().unwrap_or(s[0]).max(s[0]) + gap[0];
        }
        size[1] = y + high;
        y += high + gap[1];
    }
    (out, size)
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

    /// Everything that can be seen, in the order in which one reads. Without the text `but`, what is locked, and arrows that
    /// hold on to something, because they go along with that. None: there is too much of it.
    pub fn things_in_view(&self, but: Id, r: &mut TileRenderer) -> Option<Vec<Thing>> {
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
            !e.locked && !e.arrow.is_some_and(follows) && (e.group != but || but.is_none())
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

    /// Does all of it in one step, and takes away the text `said` in which it was asked for. `room`: where there is nothing
    /// of the window over the canvas. Gives back where everything is that was touched, in pixels; None if nothing was done.
    pub fn obey(
        &mut self,
        things: &[Thing],
        orders: &[Order],
        said: Id,
        room: [f64; 4],
        color: [u8; 4],
        r: &mut TileRenderer,
    ) -> anyhow::Result<Option<[f64; 4]>> {
        self.show_active(r);
        let mut step = Step::default();
        let mut touched: Vec<u64> = Vec::new();
        let mut moved: HashSet<usize> = HashSet::new();
        let keys = |list: &[usize]| -> Vec<u64> {
            let there = list.iter().filter_map(|i| things.get(*i));
            there.flat_map(|t| t.keys.iter().copied()).collect()
        };
        for o in orders {
            let mut shifts: Vec<(Vec<u64>, P)> = Vec::new();
            match o {
                Order::Rows(rows) => shifts = self.rows(things, rows, &mut moved, room, r),
                Order::Move(list, to) => {
                    let keys = keys(list);
                    if let Some(b) = self.extent_of(&keys, r) {
                        let to = self.world(*to);
                        let by = [0, 1].map(|i| to[i] - (b[i] + b[i + 2]) / 2.0);
                        shifts.push((keys, by));
                    }
                }
                Order::Color(list, [red, green, blue]) => {
                    let keys = keys(list);
                    let before: Vec<Drawn> = keys.iter().filter_map(|k| r.drawn(*k)).collect();
                    let new =
                        |d: &Drawn| d.changed(|s| s.color = [*red, *green, *blue, s.color[3]]);
                    let after: Vec<Drawn> = before.iter().map(new).collect();
                    touched.extend(keys);
                    if !before.is_empty() {
                        self.put(&mut step, before, after, r)?;
                    }
                }
                Order::Remove(list) => {
                    let before: Vec<Drawn> =
                        keys(list).iter().filter_map(|k| r.drawn(*k)).collect();
                    if !before.is_empty() {
                        self.put(&mut step, before, Vec::new(), r)?;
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
            for (keys, shift) in shifts {
                let before: Vec<Drawn> = keys.iter().filter_map(|k| r.drawn(*k)).collect();
                let m = Motion {
                    pivot: [0.0; 2],
                    rotation: 0.0,
                    scale: 1.0,
                    shift,
                };
                let after = r.moved(&keys_of(&before), &m);
                touched.extend(keys_of(&after));
                if !before.is_empty() {
                    self.put(&mut step, before, after, r)?;
                }
            }
        }
        if step.pieces.is_empty() {
            return Ok(None);
        }
        let me = self.doc.me;
        self.pull_along(me, &mut step, r)?;
        // The person has said it, and it is done.
        let own = |d: &Drawn| said.is_some() && d.stroke().extra().group == said;
        let before: Vec<Drawn> = r.document().into_iter().filter(own).collect();
        if !before.is_empty() {
            self.put(&mut step, before, Vec::new(), r)?;
        }
        self.drop_along(me, &mut step, r)?;
        self.note(step, r);
        self.refresh();
        let there: Vec<u64> = touched
            .into_iter()
            .filter(|k| r.drawn(*k).is_some())
            .collect();
        Ok(Some(
            self.extent_of(&there, r)
                .map_or(room, |b| self.to_pixels(b)),
        ))
    }

    /// How far each has to go so that they stand in rows, about where they are now, and over nothing else.
    fn rows(
        &self,
        things: &[Thing],
        rows: &[Vec<Vec<usize>>],
        moved: &mut HashSet<usize>,
        room: [f64; 4],
        r: &TileRenderer,
    ) -> Vec<(Vec<u64>, P)> {
        let bounds = |list: &[usize]| {
            let keys: Vec<u64> = list.iter().flat_map(|i| things[*i].keys.clone()).collect();
            let area = self.extent_of(&keys, r).map(|b| self.to_pixels(b));
            area.map(|a| (keys, a))
        };
        let mut cells: Vec<(Vec<u64>, [f64; 4])> = Vec::new();
        let mut all: Vec<Vec<(usize, P)>> = Vec::new();
        for row in rows {
            let mut line = Vec::new();
            for list in row {
                // Nothing can be in two places.
                let list: Vec<usize> = list.iter().copied().filter(|i| *i < things.len()).collect();
                let list: Vec<usize> = list.into_iter().filter(|i| moved.insert(*i)).collect();
                if let Some((keys, a)) = bounds(&list) {
                    line.push((cells.len(), [a[2] - a[0], a[3] - a[1]]));
                    cells.push((keys, a));
                }
            }
            all.push(line);
        }
        let Some(now) = cells.iter().map(|c| c.1).reduce(around) else {
            return Vec::new();
        };
        let gap = GAP.map(|v| v * self.scale);
        let (places, size) = grid(all, gap, room[2] - room[0]);
        // About where they are, but inside of what one sees, if they fit in there.
        let start = [0, 1].map(|i| now[i].min(room[i + 2] - size[i]).max(room[i]));
        let mut at = start;
        let stay: Vec<[f64; 4]> = (0..things.len())
            .filter(|i| !moved.contains(i))
            .filter_map(|i| bounds(&[i]).map(|b| b.1))
            .collect();
        for _ in 0..=stay.len() {
            let own = [at[0], at[1], at[0] + size[0], at[1] + size[1]];
            let below = stay.iter().filter(|s| overlap(s, &own)).map(|s| s[3]);
            let Some(below) = below.reduce(f64::max) else {
                break;
            };
            at[1] = below + gap[1];
        }
        let shift = |(i, p): (usize, P)| {
            let (keys, a) = &cells[i];
            let by = [0, 1].map(|k| (at[k] + p[k] - a[k]) / self.cam.zoom);
            (keys.clone(), by)
        };
        places.into_iter().map(shift).collect()
    }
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
        let said = write(&mut b, &mut r, "Sortier alles!", [600.0, 200.0]);
        let all = b.things_in_view(said, &mut r).unwrap();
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
        assert!(b.things_in_view(said, &mut r).unwrap().is_empty());
    }

    #[test]
    fn everything_is_put_in_order_in_one_step() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        write(&mut b, &mut r, "Garten", [420.0, 210.0]);
        write(&mut b, &mut r, "bleibt", [150.0, 90.0]);
        let said = write(&mut b, &mut r, "Sortier alles!", [600.0, 200.0]);
        let picture = |r: &mut TileRenderer| -> Vec<Vec<[f32; 2]>> {
            r.document()
                .iter()
                .map(|d| d.stroke().points.clone())
                .collect()
        };
        let was = picture(&mut r);
        let things = b.things_in_view(said, &mut r).unwrap();
        let of = |w: &str| things.iter().position(|t| t.words == w).unwrap();
        let drawn: Vec<usize> = (0..things.len()).filter(|i| !things[*i].written).collect();
        let (title, stays) = (of("Garten"), of("bleibt"));
        // One of them is named twice, and another one is not there at all.
        let rows = vec![
            vec![vec![title]],
            vec![vec![drawn[1]], vec![drawn[0]], vec![drawn[1], 99]],
        ];
        let orders = [Order::Rows(rows), Order::Color(vec![drawn[0]], [1, 2, 3])];
        let area = b
            .obey(&things, &orders, said, ROOM, PINK, &mut r)
            .unwrap()
            .unwrap();
        assert!(
            area[0] >= ROOM[0] - 1.0 && area[3] <= ROOM[3] + 1.0,
            "{area:?}"
        );
        let now = |i: usize| b.to_pixels(b.extent_of(&things[i].keys, &r).unwrap());
        let (t, a, c) = (now(title), now(drawn[1]), now(drawn[0]));
        assert!((t[0] - a[0]).abs() < 0.5 && t[3] < a[1], "{t:?} {a:?}");
        assert!((c[0] - a[2] - GAP[0]).abs() < 0.5, "{a:?} {c:?}");
        assert!(((a[1] + a[3]) - (c[1] + c[3])).abs() < 0.5);
        let (s, own) = (now(stays), around(around(t, a), c));
        assert!(!overlap(&s, &own) && s == things[stays].area);
        let color = |i: usize| r.drawn(things[i].keys[0]).unwrap().stroke().color;
        assert_eq!(color(drawn[0]), [1, 2, 3, 255]);
        // What was asked for is done, so it is not there any more.
        let said_there = |r: &mut TileRenderer| {
            let all = r.document();
            all.iter().any(|d| d.stroke().extra().group == said)
        };
        assert!(!said_there(&mut r) && b.look.can_undo);
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert!(said_there(&mut r));
        assert_eq!(picture(&mut r), was);
    }

    #[test]
    fn single_orders_are_followed() {
        let (mut b, mut r) = board();
        sketch(&mut b, &mut r);
        let things = b.things_in_view(Id::NONE, &mut r).unwrap();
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
        b.obey(&things, &orders, Id::NONE, ROOM, PINK, &mut r)
            .unwrap();
        let a = b.to_pixels(b.extent_of(&things[0].keys, &r).unwrap());
        assert!(
            ((a[0] + a[2]) / 2.0 - 500.0).abs() < 0.5 && ((a[1] + a[3]) / 2.0 - 200.0).abs() < 0.5
        );
        assert!(things[1].keys.iter().all(|k| r.drawn(*k).is_none()));
        let new = b.things_in_view(Id::NONE, &mut r).unwrap();
        assert!(new.iter().any(|t| t.words == "Baum") && new.iter().any(|t| t.words == "Fertig"));
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(r.document().len(), count);
        // Nothing that can be done is nothing to undo.
        let changes = b.changes;
        let none = [Order::Remove(vec![42]), Order::Rows(vec![vec![vec![77]]])];
        assert!(
            b.obey(&things, &none, Id::NONE, ROOM, PINK, &mut r)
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
        let things = b.things_in_view(Id::NONE, &mut r).unwrap();
        // The arrow is not one of them, because it goes along.
        assert_eq!(things.len(), 2);
        let i = usize::from(things[0].area[0] < things[1].area[0]);
        let orders = [Order::Move(vec![i], [850.0, 200.0])];
        b.obey(&things, &orders, Id::NONE, ROOM, PINK, &mut r)
            .unwrap();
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

    #[test]
    fn a_grid_is_even_and_fits() {
        let sizes = |n: usize| {
            (0..n)
                .map(|i| (i, [50.0 + 10.0 * (i % 3) as f64, 40.0]))
                .collect()
        };
        let (all, size) = grid(
            vec![vec![(99, [400.0, 20.0])], sizes(3), sizes(3)],
            [10.0, 5.0],
            900.0,
        );
        assert_eq!(all.len(), 7);
        assert_eq!((all[1].1, all[4].1), ([0.0, 25.0], [0.0, 70.0]));
        assert_eq!(all[2].1[0], all[5].1[0]);
        assert_eq!(size, [400.0, 110.0]);
        // Too long for the window, so it goes on in the next row.
        let (all, size) = grid(vec![sizes(9)], [10.0, 5.0], 200.0);
        assert!(size[0] <= 200.0 && all.len() == 9, "{size:?}");
        // Something that is wider than the window alone cannot be broken.
        let (all, _) = grid(vec![vec![(0, [500.0, 5.0])]], [10.0, 5.0], 200.0);
        assert_eq!(all, [(0, [0.0, 0.0])]);
    }
}
