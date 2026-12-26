//! Moving, coloring and rewriting what lies on the table, whoever has made it.

use super::*;

/// Things that go somewhere else together, as they lie to each other.
pub struct Shift {
    pub ids: Vec<Id>,
    pub near: Option<Id>,
    /// Parts of the table from the left and from the top, 0 to 1.
    pub to: Option<P>,
    pub scale: f64,
}

/// Lines of a hand that are close to each other become one thing: a word, a little drawing.
pub(super) fn drawings(all: Vec<Thing>, close: f64, area: Edges) -> Vec<Thing> {
    let huge =
        |t: &Thing| (0..2).all(|i| t.around[i + 2] - t.around[i] > (area[i + 2] - area[i]) * 0.6);
    let mut order: Vec<usize> = (0..all.len())
        .filter(|&i| all[i].is_drawing() && !all[i].locked() && !huge(&all[i]))
        .collect();
    if order.len() < 2 {
        return all;
    }
    order.sort_by(|&a, &b| all[a].around[0].total_cmp(&all[b].around[0]));
    // Which one each of them belongs to: always the lowest.
    let mut to: Vec<usize> = (0..all.len()).collect();
    fn root(to: &mut [usize], mut i: usize) -> usize {
        while to[i] != i {
            to[i] = to[to[i]];
            i = to[i];
        }
        i
    }
    // From the left to the right, with those that still reach here.
    let mut open: Vec<usize> = Vec::new();
    for i in order {
        let b = all[i].around;
        open.retain(|&k| all[k].around[2] + close > b[0]);
        for &k in &open {
            if meets(&all[k].around, &b, close) {
                let (a, b) = (root(&mut to, i), root(&mut to, k));
                to[a.max(b)] = a.min(b);
            }
        }
        open.push(i);
    }
    let mut out: Vec<Option<Thing>> = Vec::with_capacity(all.len());
    for (i, t) in all.into_iter().enumerate() {
        let first = root(&mut to, i);
        if first == i {
            out.push(Some(t));
            continue;
        }
        out.push(None);
        let one = out[first].as_mut().expect("the lowest comes first");
        let (a, b) = (one.around, t.around);
        one.around = [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ];
        one.strokes.extend(t.strokes);
    }
    out.into_iter().flatten().collect()
}

impl Board {
    /// None if there is no room.
    pub(super) fn shift(
        &mut self,
        who: u16,
        s: &Shift,
        r: &mut TileRenderer,
    ) -> Result<Option<Value>, String> {
        let things = self.things(r);
        let mut all: Vec<&Thing> = Vec::new();
        for id in &s.ids {
            let thing = free(&things, *id)?;
            if thing.arrow().is_some() {
                return Err(format!("{id} is an arrow. It goes where its things go."));
            }
            if all.iter().all(|t| t.id != thing.id) {
                all.push(thing);
            }
        }
        let boxes = all.iter().map(|t| t.around).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let b = boxes.ok_or("\"ids\" says what is moved.")?;
        let t = self.table.as_ref().expect("asked before");
        let (place, area, pt) = (t.place.clone(), t.area, t.pt);
        let was = middle_of(&b);
        let to = match (s.near, s.to) {
            (Some(id), _) => middle_of(&known(&things, id)?.around),
            (None, Some(p)) => {
                [0, 1].map(|i| area[i] + (area[i + 2] - area[i]) * p[i].clamp(0.0, 1.0))
            }
            (None, None) => was,
        };
        let size = [0, 1].map(|i| (b[i + 2] - b[i]) * s.scale / pt);
        let but: HashSet<Id> = all.iter().map(|t| t.id).collect();
        let taken = self.taken(&things, &but);
        let half = size.map(|v| v * pt / 2.0);
        let stays = [
            to[0] - half[0],
            to[1] - half[1],
            to[0] + half[0],
            to[1] + half[1],
        ];
        // Exactly there if nothing is in the way, otherwise as close as it gets.
        let inside = (0..2).all(|i| stays[i] >= area[i] && stays[i + 2] <= area[i + 2]);
        let middle = if inside && !taken.iter().any(|t| meets(t, &stays, 0.0)) {
            to
        } else {
            let Some(at) = self.place_near(size, pt, to, &taken, false) else {
                return Ok(None);
            };
            [0, 1].map(|i| at[i] + half[i])
        };
        let m = Motion {
            pivot: was,
            rotation: 0.0,
            scale: s.scale,
            shift: [middle[0] - was[0], middle[1] - was[1]],
        };
        let old: Vec<Id> = all.iter().flat_map(|t| t.ids()).collect();
        let strokes: Vec<Drawn> = all.iter().flat_map(|t| t.strokes.clone()).collect();
        let new = TileRenderer::after(&strokes, &m, &place);
        self.point_at(who, &new);
        let end = [middle[0], middle[1], middle[0], middle[1]];
        let where_it_is = self.place_of(&end);
        let done = self.does(who, Deed::Change(old, new), r)?;
        Ok(Some(json!({ "place": (where_it_is), "done": (done) })))
    }

    /// Another text or color for something that is no card.
    pub(super) fn change_other(
        &mut self,
        who: u16,
        thing: &Thing,
        [title, text, source]: [Option<&str>; 3],
        color: Option<[u8; 4]>,
        r: &mut TileRenderer,
    ) -> Result<Option<Value>, String> {
        let id = thing.id;
        if source.is_some() {
            return Err(format!("{id} is no card, so it has no source."));
        }
        let Some(text) = text.or(title) else {
            let Some(c) = color else {
                return Err("There is nothing to change.".into());
            };
            let done = self.does(who, Deed::Color(thing.ids(), c), r)?;
            return Ok(Some(json!({ "id": (id.to_string()), "done": (done) })));
        };
        check("", text)?;
        let written = |d: &&Drawn| d.stroke().extra().text.is_some();
        let old: Vec<&Drawn> = thing.strokes.iter().filter(written).collect();
        let Some(first) = old.first() else {
            return Err(format!(
                "{id} has no text. sketch_change draws another one in its place."
            ));
        };
        let same = |d: &&Drawn| d.stroke().extra().text == first.stroke().extra().text;
        if text.trim().is_empty() || !old.iter().all(same) {
            return Err(format!(
                "{id} is more than one text. sketch_change draws another one in its place."
            ));
        }
        let (s, e) = (first.stroke(), first.stroke().extra());
        let t = e.text.as_ref().expect("it has one");
        let (at, em) = (t.at.map(f64::from), t.em.map(f64::from));
        let line = (at, em[0].hypot(em[1]), f64::from(t.wrap));
        let new = self.letters(
            (who, e.group),
            &first.place,
            line,
            text,
            color.unwrap_or(s.color),
        );
        // As slanted as it was.
        let m = Motion {
            pivot: at,
            rotation: em[1].atan2(em[0]),
            scale: 1.0,
            shift: [0.0; 2],
        };
        let mut new = if m.rotation == 0.0 {
            new
        } else {
            TileRenderer::after(&new, &m, &first.place)
        };
        for d in &mut new {
            *d = with(d, |x| x.layer = e.layer);
        }
        if first.id() == id && !new.is_empty() {
            new[0] = named(&new[0], id);
        }
        self.point_at(who, &new);
        let ids = old.iter().map(|d| d.id()).collect();
        let done = self.does(who, Deed::Change(ids, new), r)?;
        Ok(Some(json!({ "id": (id.to_string()), "done": (done) })))
    }
}
