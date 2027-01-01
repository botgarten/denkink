//! Another form for a text, and other colors for its words, whoever has written it.

use super::*;
use crate::board::styling::{Way, painted, texts_in};

/// What a text shall look like.
#[derive(Debug)]
pub struct Style {
    pub id: Id,
    pub way: Option<Way<Id>>,
    /// Words of it, and the color that they get.
    pub paint: Vec<(String, [u8; 4])>,
}

impl Board {
    /// None: there is no room for it yet.
    pub(super) fn style(
        &mut self,
        who: u16,
        s: &Style,
        r: &mut TileRenderer,
    ) -> Result<Option<Value>, String> {
        let things = self.things(r);
        let (id, thing) = (s.id, free(&things, s.id)?);
        if s.way.is_none() && s.paint.is_empty() {
            return Err("There is nothing to change.".into());
        }
        let texts = texts_in(&thing.strokes);
        if texts.is_empty() {
            return Err(format!("{id} has no text."));
        }
        let mut all: Vec<Drawn> = texts.iter().flatten().cloned().collect();
        // Of a form everything is new, and of a color only the letters that have it.
        let mut gone: Vec<Id> = Vec::new();
        if let Some(way) = &s.way {
            let way = self.way_of(thing, &texts, way, &things, r)?;
            let was = all;
            all = self.formed(who, &was, &way);
            // Along a line it has to be where that is.
            if !matches!(way, Way::Along(_)) {
                let Some(moved) = self.with_room(thing, &was, all, &things) else {
                    return Ok(None);
                };
                all = moved;
            }
            gone = was.iter().map(Drawn::id).collect();
        }
        let (mut new, mut missing) = (Vec::new(), Vec::new());
        for (words, [red, green, blue, _]) in &s.paint {
            // Strokes that are new have no key yet, so they are known by their ids.
            let Some((_, after)) = painted(&all, words, [*red, *green, *blue]) else {
                missing.push(words.as_str());
                continue;
            };
            for d in after {
                if let Some(old) = all.iter_mut().find(|a| a.id() == d.id()) {
                    old.clone_from(&d);
                }
                new.retain(|n: &Drawn| n.id() != d.id());
                new.push(d);
            }
        }
        if s.way.is_none() {
            if missing.len() == s.paint.len() {
                let all = missing.join("\", \"");
                return Err(format!(
                    "{id} does not say \"{all}\". Take the words as table_look tells them."
                ));
            }
            gone = new.iter().map(Drawn::id).collect();
        } else {
            new = all;
        }
        let mut done = true;
        if !new.is_empty() {
            self.point_at(who, &new);
            done = self.does(who, Deed::Change(gone, new), r)?;
        }
        let mut v = json!({ "id": (id.to_string()), "done": (done) });
        if let (Value::Object(v), false) = (&mut v, missing.is_empty()) {
            let missing = missing.into_iter().map(Value::from).collect();
            v.push(("does_not_say".into(), Value::Array(missing)));
        }
        Ok(Some(v))
    }

    /// Where the text of this thing shall go along, as points beside its first letter.
    fn way_of(
        &self,
        thing: &Thing,
        texts: &[Vec<Drawn>],
        way: &Way<Id>,
        things: &[Thing],
        r: &mut TileRenderer,
    ) -> Result<Way<(Vec<P>, f64)>, String> {
        let id = thing.id;
        if thing.card().is_some() {
            return Err(format!(
                "{id} is a card, and its text stays straight. Only its words can get a color. A text without a card comes with sketch_add."
            ));
        }
        let [text] = texts else {
            return Err(format!("{id} is more than one text."));
        };
        if !self.stands_alone(&text[0], r) {
            return Err(format!("{id} belongs to something, so it stays straight."));
        }
        Ok(match way {
            Way::Shape(s) => Way::Shape(*s),
            Way::Path(p) => Way::Path(p.clone()),
            Way::Along(line) => {
                let other = known(things, *line)?;
                let found = self.line_among(&other.strokes, &text[0].place);
                let found = found.filter(|_| other.id != id && other.card().is_none());
                Way::Along(
                    found
                        .ok_or_else(|| format!("{line} has no line that a text could go along."))?,
                )
            }
        })
    }

    /// The new strokes of a text, somewhere else if they would lie on something that the old ones did not lie on. None: there is no
    /// place for them.
    fn with_room(
        &self,
        thing: &Thing,
        was: &[Drawn],
        new: Vec<Drawn>,
        things: &[Thing],
    ) -> Option<Vec<Drawn>> {
        let t = self.table.as_ref()?;
        let around = |all: &[Drawn]| -> Option<Edges> {
            let one = |d: &Drawn| {
                let (b, map) = (bench_core::cull::bbox(d.stroke()), d.place.to(&t.place));
                let [x0, y0, x1, y1] = b.map(f64::from);
                let ([a, b], [c, d]) = (map.at([x0, y0]), map.at([x1, y1]));
                [a, b, c, d]
            };
            all.iter().map(one).reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
        };
        let (Some(before), Some(now)) = (around(was), around(&new)) else {
            return Some(new);
        };
        let hits = |a: &Edges, b: &Edges| a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
        let taken = self.taken(things, &HashSet::from([thing.id]));
        let others = taken.iter().any(|b| hits(b, &now) && !hits(b, &before));
        let outside = (0..2).any(|i| now[i] < t.area[i] || now[i + 2] > t.area[i + 2]);
        if !others && !outside {
            return Some(new);
        }
        let middle = [0, 1].map(|i| (now[i] + now[i + 2]) / 2.0);
        let size = [0, 1].map(|i| (now[i + 2] - now[i]) / t.pt);
        let at = self.place_near(size, t.pt, middle, &taken, false)?;
        let by = [0, 1].map(|i| at[i] - now[i]);
        Some(TileRenderer::shifted(&new, by, &t.place))
    }
}
