//! What agents draw besides cards: shapes, lines, letters and light with everything the pens of the canvas can do, and
//! marks around or on what lies there already.
//!
//! They draw on a sheet of their own, in points from its upper left corner. Where on the table that sheet goes is found
//! for them, as with a card.

use super::*;
use crate::cursor::{GLOWS, MARKERS};
use crate::settings::Nib;

/// The largest sheet, in points. A card is 220 wide.
const SHEET: P = [640.0, 480.0];
const PARTS: usize = 80;
const POINTS: usize = 1500;

/// Names for colors, those of the pens first.
const COLORS: [(&str, [u8; 3]); 9] = [
    ("ink", PENS[0]),
    ("pink", PENS[1]),
    ("orange", PENS[2]),
    ("green", PENS[3]),
    ("blue", PENS[4]),
    ("violet", PENS[5]),
    ("yellow", [250, 184, 0]),
    ("red", [214, 48, 49]),
    ("gray", [GRAY[0], GRAY[1], GRAY[2]]),
];
/// Those of `MARKERS` and `GLOWS`.
const BRIGHT: [&str; 6] = ["yellow", "green", "blue", "pink", "orange", "violet"];

/// A name, or #rrggbb.
pub fn color(name: &str, nib: Nib) -> Result<[u8; 4], String> {
    let name = name.trim().to_lowercase();
    let alpha = if nib == Nib::Marker { 110 } else { 255 };
    let bright = BRIGHT.iter().position(|b| *b == name);
    match (nib, bright) {
        (Nib::Marker, Some(i)) => return Ok(MARKERS[i]),
        (Nib::Glow, Some(i)) => return Ok(GLOWS[i]),
        _ => {}
    }
    let hex = |h: &str| {
        let v = u32::from_str_radix(h, 16).ok()?;
        (h.len() == 6).then_some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    };
    let known = COLORS.iter().find(|c| c.0 == name).map(|c| c.1);
    let known = known.or_else(|| hex(name.strip_prefix('#')?));
    let [r, g, b] = known.ok_or_else(|| {
        let all = COLORS.map(|c| c.0).join(", ");
        format!("There is no color {name}. There are {all}, and #rrggbb.")
    })?;
    Ok([r, g, b, alpha])
}

enum Form {
    /// Corner to corner, or a smooth line through all points.
    Line(Vec<P>, bool),
    /// Its last point is the tip. Bent smoothly through its points, or not.
    Arrow(Vec<P>, bool),
    Box(P, P),
    Ellipse(P, P),
    /// Its upper left corner, how high its letters are, and where its lines are broken. 0: nowhere.
    Text(P, f64, f64, String),
}

struct Part {
    form: Form,
    nib: Nib,
    /// None: the color of the agent.
    color: Option<[u8; 4]>,
    width: f64,
    fill: Option<Fill>,
}

/// Something to draw on a sheet of this size.
pub struct Sketch {
    size: P,
    parts: Vec<Part>,
    pub near: Option<Id>,
    pub on: Option<Id>,
}

impl Sketch {
    pub fn read(v: &Value, near: Option<Id>, on: Option<Id>) -> Result<Self, String> {
        let size = point(v.get("size")).ok_or("\"size\" is [width, height] in points.")?;
        if (0..2).any(|i| !(10.0..=SHEET[i]).contains(&size[i])) {
            return Err(format!(
                "The size is between [10, 10] and [{}, {}].",
                SHEET[0], SHEET[1]
            ));
        }
        let all = v.get("parts").and_then(Value::as_array).unwrap_or_default();
        if !(1..=PARTS).contains(&all.len()) {
            return Err(format!("A sketch has 1 to {PARTS} parts."));
        }
        let (mut parts, mut points) = (Vec::new(), 0);
        for (i, v) in all.iter().enumerate() {
            let part = Part::read(v).map_err(|e| format!("part {i}: {e}"))?;
            points += part.within(size).map_err(|e| format!("part {i}: {e}"))?;
            parts.push(part);
        }
        if points > POINTS {
            return Err(format!("A sketch has at most {POINTS} points."));
        }
        Ok(Self {
            size,
            parts,
            near,
            on,
        })
    }
}

fn point(v: Option<&Value>) -> Option<P> {
    let v = v?.as_array()?;
    let [x, y] = v else { return None };
    let p = [x.as_f64()?, y.as_f64()?];
    p.iter().all(|v| v.is_finite()).then_some(p)
}

impl Part {
    fn read(v: &Value) -> Result<Self, String> {
        let text = |key: &str| v.get(key).and_then(Value::as_str);
        let number = |key: &str| v.get(key).and_then(Value::as_f64).filter(|v| v.is_finite());
        let nib = match text("pen").unwrap_or("pen") {
            "pen" => Nib::Pen,
            "marker" => Nib::Marker,
            "glow" => Nib::Glow,
            other => return Err(format!("There is no pen {other}: pen, marker or glow.")),
        };
        let points = |least: usize| {
            let all = v.get("points").and_then(Value::as_array);
            let all = all.unwrap_or_default().iter().map(|p| point(Some(p)));
            let all: Option<Vec<P>> = all.collect();
            let all = all.filter(|a| a.len() >= least);
            all.ok_or_else(|| format!("\"points\" are at least {least} pairs [x, y]."))
        };
        let sides = || {
            let v = v.get("box").and_then(Value::as_array).unwrap_or_default();
            let v: Vec<f64> = v.iter().filter_map(Value::as_f64).collect();
            match v[..] {
                [x, y, w, h] if w > 0.0 && h > 0.0 => Ok(([x, y], [w, h])),
                _ => Err("\"box\" is [x, y, width, height].".to_string()),
            }
        };
        let mut closed = v.get("closed").and_then(Value::as_bool) == Some(true);
        let shape = text("shape").unwrap_or("");
        let form = match shape {
            "line" | "curve" => {
                let mut all = points(2)?;
                if closed {
                    all.push(all[0]);
                }
                Form::Line(all, shape == "curve")
            }
            "arrow" => Form::Arrow(
                points(2)?,
                v.get("curved").and_then(Value::as_bool) == Some(true),
            ),
            "box" | "ellipse" => {
                closed = true;
                let (at, size) = sides()?;
                if shape == "box" {
                    Form::Box(at, size)
                } else {
                    Form::Ellipse(at, size)
                }
            }
            "text" => {
                let said = text("text").unwrap_or("").trim_end();
                if said.trim().is_empty() || said.chars().count() > TEXT {
                    return Err(format!("\"text\" has 1 to {TEXT} letters."));
                }
                let at = point(v.get("at")).ok_or("\"at\" is the upper left corner, [x, y].")?;
                let em = number("letters").unwrap_or(SMALL).clamp(6.0, 120.0);
                let wide = number("wide").unwrap_or(0.0).max(0.0);
                Form::Text(at, em, wide, said.into())
            }
            other => {
                return Err(format!(
                    "There is no shape \"{other}\": line, curve, arrow, box, ellipse or text."
                ));
            }
        };
        let fill = match text("fill") {
            None | Some("none") => None,
            Some(_) if !closed => return Err("Only what is closed can be filled.".into()),
            Some(how @ ("plain" | "hatch")) => Some(Fill {
                hatch: how == "hatch",
                color: match text("fill_color") {
                    Some(c) => {
                        let [r, g, b, _] = color(c, Nib::Pen)?;
                        Some([r, g, b])
                    }
                    None => None,
                },
            }),
            Some(other) => return Err(format!("There is no fill {other}: plain or hatch.")),
        };
        let usual = if nib == Nib::Marker { 14.0 } else { 2.0 };
        Ok(Self {
            form,
            nib,
            color: text("color").map(|c| color(c, nib)).transpose()?,
            width: number("width").unwrap_or(usual).clamp(0.5, 60.0),
            fill,
        })
    }

    /// Whether it lies on the sheet, and how many points it has.
    fn within(&self, size: P) -> Result<usize, String> {
        let ends = |at: &P, by: &P| vec![*at, [at[0] + by[0], at[1] + by[1]]];
        let all = match &self.form {
            Form::Line(all, _) | Form::Arrow(all, _) => all.clone(),
            Form::Box(at, by) | Form::Ellipse(at, by) => ends(at, by),
            Form::Text(at, em, wide, text) => {
                let l = Layout::new(text, wide / em);
                let need = [l.size[0] * em, high(&l, *em)];
                let all = ends(at, &need);
                if (0..2).any(|i| all[1][i] > size[i] + 2.0) {
                    return Err(format!(
                        "The text needs [{:.0}, {:.0}] points from {:?} on, and the sheet ends at {:?}. Make it smaller, or break its lines with \"wide\".",
                        need[0].ceil(),
                        need[1].ceil(),
                        at,
                        size
                    ));
                }
                all
            }
        };
        let on = |p: &&P| (0..2).all(|i| (-1.0..=size[i] + 2.0).contains(&p[i]));
        match all.iter().find(|p| !on(p)) {
            Some(p) => Err(format!(
                "{p:?} is not on the sheet, which is {size:?} large."
            )),
            None => Ok(all.len()),
        }
    }
}

/// How something is marked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Circle,
    Underline,
    Highlight,
    Cross,
    Glow,
    /// One around all of them, with a word above.
    Frame,
    /// Takes the marks on a card away.
    Nothing,
}

pub struct Mark {
    ids: Vec<Id>,
    how: How,
    color: Option<[u8; 4]>,
    word: String,
}

impl Mark {
    pub fn read(v: &Value, ids: Vec<Id>) -> Result<Self, String> {
        let text = |key: &str| v.get(key).and_then(Value::as_str);
        let how = match text("how").unwrap_or("") {
            "circle" => How::Circle,
            "underline" => How::Underline,
            "highlight" => How::Highlight,
            "cross" => How::Cross,
            "glow" => How::Glow,
            "frame" => How::Frame,
            "nothing" => How::Nothing,
            other => {
                return Err(format!(
                    "\"{other}\" is no mark: circle, underline, highlight, cross, glow, frame or nothing."
                ));
            }
        };
        if ids.is_empty() || ids.len() > 60 {
            return Err("\"ids\" says what is marked, 1 to 60 of them.".into());
        }
        let word = text("word").unwrap_or("").trim().to_string();
        check(&word, "")?;
        let nib = match how {
            How::Highlight => Nib::Marker,
            How::Glow => Nib::Glow,
            _ => Nib::Pen,
        };
        Ok(Self {
            ids,
            how,
            color: text("color").map(|c| color(c, nib)).transpose()?,
            word,
        })
    }
}

/// The box of a thing without what was marked on it.
fn core(thing: &Thing, place: &Place) -> Edges {
    let frame = thing.frame().and_then(|f| edges_at(f, place));
    frame.unwrap_or(thing.around)
}

impl Board {
    pub(super) fn color_of(&self, who: u16) -> [u8; 4] {
        let [r, g, b] = PENS[self.others.color(who)];
        [r, g, b, 255]
    }

    /// The strokes of a sketch whose upper left corner is at `at`, all in one group.
    fn sketched(&mut self, who: u16, group: Id, parts: &[Part], at: P) -> Vec<Drawn> {
        let t = self.table.as_ref().expect("asked before");
        let (place, pt) = (t.place.clone(), t.pt);
        let (own, layer) = (self.color_of(who), self.doc.layers[0].id);
        let to = |p: &P| [at[0] + p[0] * pt, at[1] + p[1] * pt];
        let mut all = Vec::new();
        for part in parts {
            let mut color = part.color.unwrap_or(own);
            if part.color.is_none() && part.nib == Nib::Marker {
                color[3] = 110;
            }
            let mut s = Stroke {
                points: Vec::new(),
                width: (part.width * pt) as f32,
                color,
                pressure: Vec::new(),
                curve: true,
                handles: Vec::new(),
                id: Id::NONE,
                extra: None,
            };
            match &part.form {
                Form::Text(p, em, wide, text) => {
                    let p = to(p);
                    let line = ([p[0], p[1] + 0.82 * em * pt], em * pt, wide / em);
                    all.extend(self.letters((who, group), &place, line, text, color));
                    continue;
                }
                Form::Line(p, true) => {
                    s.points = p.iter().map(|p| to(p).map(|v| v as f32)).collect();
                }
                Form::Line(p, false) => {
                    shapes::put(&Shape::Lines(p.iter().map(to).collect()), &mut s);
                }
                Form::Arrow(p, curved) => {
                    let p: Vec<P> = p.iter().map(to).collect();
                    let last = p.len() - 1;
                    // The way from one point to the next, as a smooth line has it there.
                    let way = |i: usize| {
                        let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(last)]);
                        [0, 1].map(|k| (b[k] - a[k]) / 6.0)
                    };
                    let mut from = p[last - 1];
                    if *curved {
                        let long = |v: P| v[0].hypot(v[1]).max(f64::MIN_POSITIVE);
                        let (end, all) = (way(last), [0, 1].map(|k| p[last][k] - from[k]));
                        from = [0, 1].map(|k| p[last][k] - end[k] / long(end) * long(all));
                    }
                    let head = shapes::arrow(from, p[last], part.width * pt, pt);
                    s.points = p[..last - 1].iter().map(|p| p.map(|v| v as f32)).collect();
                    s.points.extend(head);
                    shapes::straighten(&mut s);
                    s.points[last - 1] = p[last - 1].map(|v| v as f32);
                    if *curved {
                        for (i, h) in s.handles.iter_mut().enumerate().take(last + 1) {
                            let [x, y] = way(i).map(|v| v as f32);
                            *h = [-x, -y, x, y];
                        }
                        // Its head is straight.
                        s.handles[0][..2].fill(0.0);
                        s.handles[last][2..].fill(0.0);
                    }
                }
                Form::Box(p, size) => {
                    let [[x, y], [r, b]] = [to(p), to(&[p[0] + size[0], p[1] + size[1]])];
                    let c = vec![[x, y], [r, y], [r, b], [x, b], [x, y]];
                    shapes::put(&Shape::Lines(c), &mut s);
                }
                Form::Ellipse(p, size) => {
                    let half = size.map(|v| v / 2.0);
                    let middle = to(&[p[0] + half[0], p[1] + half[1]]);
                    shapes::put(&Shape::Ellipse(middle, half.map(|v| v * pt)), &mut s);
                }
            }
            s.tidy();
            s.id = self.id_for(who);
            s.set_extra(|e| {
                (e.group, e.layer) = (group, layer);
                (e.fill, e.glow) = (part.fill, part.nib == Nib::Glow);
            });
            all.push(Drawn::new(place.clone(), s));
        }
        all
    }

    pub(super) fn add_sketch(
        &mut self,
        agent: &str,
        who: u16,
        new: &Sketch,
        r: &mut TileRenderer,
    ) -> Result<Option<Value>, String> {
        if self.has_said_enough(agent) {
            return Err(enough());
        }
        let things = self.things(r);
        let ([near, on], note) = still_there(&things, [new.near, new.on]);
        let Some(spot) = self.spot(&things, new.size, near, on)? else {
            return Ok(None);
        };
        let group = self.id_for(who);
        let strokes = self.sketched(who, group, &new.parts, spot.at);
        let id = strokes[0].id();
        let v = self.lay_down(agent, who, id, strokes, spot, on, &things, r)?;
        Ok(Some(noted(v, note)))
    }

    /// Draws another one in its place.
    pub(super) fn change_sketch(
        &mut self,
        who: u16,
        id: Id,
        new: &Sketch,
        r: &mut TileRenderer,
    ) -> Result<Option<Value>, String> {
        let things = self.things(r);
        let thing = free(&things, id)?;
        if thing.card().is_some() || thing.arrow().is_some() || thing.image().is_some() {
            return Err(format!("{id} is no sketch. card_change changes a card."));
        }
        let group = groups_of(thing.strokes.iter()).into_iter().next();
        let group = group.unwrap_or_else(|| self.id_for(who));
        let corner = [thing.around[0], thing.around[1]];
        let mut strokes = self.sketched(who, group, &new.parts, corner);
        // The same one, for whoever knows its id.
        strokes[0] = named(&strokes[0], thing.id);
        let t = self.table.as_ref().expect("asked before");
        let (place, pt, area) = (t.place.clone(), t.pt, t.area);
        let b = own_box(&strokes);
        let mut by = [corner[0] - b[0], corner[1] - b[1]];
        let taken = self.taken(&things, &HashSet::from([thing.id]));
        let end = [b[2] + by[0], b[3] + by[1]];
        let hits =
            |t: &Edges| t[0] < end[0] && t[2] > corner[0] && t[1] < end[1] && t[3] > corner[1];
        if end[0] > area[2] || end[1] > area[3] || taken.iter().any(hits) {
            let size = [(b[2] - b[0]) / pt, (b[3] - b[1]) / pt];
            let to = [0, 1].map(|i| (corner[i] + end[i]) / 2.0);
            let Some(at) = self.place_near(size, pt, to, &taken, false) else {
                return Ok(None);
            };
            by = [at[0] - b[0], at[1] - b[1]];
        }
        let new = TileRenderer::shifted(&strokes, by, &place);
        self.point_at(who, &new);
        let done = self.does(who, Deed::Change(thing.ids(), new), r)?;
        Ok(Some(
            json!({ "id": (thing.id.to_string()), "done": (done) }),
        ))
    }

    pub(super) fn mark(
        &mut self,
        who: u16,
        m: &Mark,
        r: &mut TileRenderer,
    ) -> Result<Value, String> {
        let things = self.things(r);
        let mut to: Vec<&Thing> = Vec::new();
        for id in &m.ids {
            let thing = known(&things, *id)?;
            if to.iter().all(|t| t.id != thing.id) {
                to.push(thing);
            }
        }
        if m.how == How::Nothing {
            let is = |d: &&Drawn| {
                let e = d.stroke().extra();
                e.card.is_none() && e.text.is_none() && e.image.is_none()
            };
            let mut gone: Vec<Id> = Vec::new();
            for t in &to {
                if t.card().is_some() && !t.locked() {
                    gone.extend(t.strokes.iter().filter(is).map(Drawn::id));
                }
            }
            if gone.is_empty() {
                return Err("There is no mark on it. What has an id of its own, like a frame, is taken away with card_remove.".into());
            }
            self.does(who, Deed::Remove(gone), r)?;
            return Ok(json!({ "done": true }));
        }
        let t = self.table.as_ref().expect("asked before");
        let (place, pt) = (t.place.clone(), t.pt);
        let seated: HashSet<u16> = t.seats.values().map(|s| s.who).collect();
        let targets: Vec<(Edges, Option<Id>)> = if m.how == How::Frame {
            let all = to.iter().map(|t| core(t, &place));
            let all = all.reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            });
            vec![(all.expect("at least one"), None)]
        } else {
            let one = |t: &&Thing| {
                // It goes where the card goes. What is of the person stays as it is.
                let holds = t.card().is_some() || seated.contains(&t.id.who);
                let group = groups_of(t.strokes.iter()).into_iter().next();
                (core(t, &place), group.filter(|_| holds))
            };
            to.iter().map(one).collect()
        };
        let (mut all, mut ids) = (Vec::new(), Vec::new());
        for (b, group) in targets {
            let size = [(b[2] - b[0]) / pt, (b[3] - b[1]) / pt];
            let own = group.unwrap_or_else(|| self.id_for(who));
            let strokes = self.sketched(who, own, &m.parts(size), [b[0], b[1]]);
            if group.is_none() {
                ids.push(Value::from(strokes[0].id().to_string()));
            }
            all.extend(strokes);
        }
        self.point_at(who, &all);
        self.does(who, Deed::Add(all), r)?;
        Ok(json!({ "done": true, "ids": (Value::Array(ids)) }))
    }
}

impl Mark {
    /// What is drawn for something of this size, from its upper left corner.
    fn parts(&self, [w, h]: P) -> Vec<Part> {
        let line = |form: Form, width: f64| Part {
            form,
            nib: Nib::Pen,
            color: self.color,
            width,
            fill: None,
        };
        let around = |by: f64| ([-by, -by], [w + 2.0 * by, h + 2.0 * by]);
        match self.how {
            How::Circle => {
                // Wide enough that it does not go through the letters.
                let by = [w * 0.09 + 8.0, h * 0.12 + 8.0];
                let size = [w + 2.0 * by[0], h + 2.0 * by[1]];
                vec![line(Form::Ellipse(by.map(|v| -v), size), 3.0)]
            }
            How::Underline => {
                let y = h + 6.0;
                vec![line(Form::Line(vec![[0.0, y], [w, y]], false), 4.0)]
            }
            How::Highlight => {
                let (at, size) = around(3.0);
                let color = self.color.unwrap_or(MARKERS[0]);
                let [r, g, b, _] = color;
                vec![Part {
                    form: Form::Box(at, size),
                    nib: Nib::Marker,
                    color: Some([r, g, b, 255]),
                    width: 0.5,
                    fill: Some(Fill {
                        hatch: false,
                        color: None,
                    }),
                }]
            }
            How::Cross => {
                let one = Form::Line(vec![[0.0, 0.0], [w, h]], false);
                let other = Form::Line(vec![[w, 0.0], [0.0, h]], false);
                vec![line(one, 3.0), line(other, 3.0)]
            }
            How::Glow => {
                let (at, size) = around(5.0);
                vec![Part {
                    nib: Nib::Glow,
                    ..line(Form::Box(at, size), 2.5)
                }]
            }
            How::Frame | How::Nothing => {
                let top = if self.word.is_empty() { 14.0 } else { 36.0 };
                let size = [w + 28.0, h + top + 14.0];
                // Without a fill: it lies on top of what it goes around.
                let mut all = vec![line(Form::Box([-14.0, -top], size), 2.0)];
                if !self.word.is_empty() {
                    // On one line, as large as fits.
                    let long = Layout::new(&self.word, 0.0).size[0].max(1.0);
                    let em = (LARGE * 1.1).min((w + 10.0) / long);
                    let at = [-5.0, -top + 8.0];
                    all.push(line(Form::Text(at, em, 0.0, self.word.clone()), 1.0));
                }
                all
            }
        }
    }
}
