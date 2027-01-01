//! Texts and cards while the person writes them. The first line of a card is its title, and what follows is the text
//! below it. So a card is written like any other text, and grows with it.

use super::cards::{self, Form, LARGE, ROOM, SMALL, Sizes, TINY, WIDE};
use super::inks::{Color, Inks};
use super::{Also, Board, P, Typed, asking::Asked, with};
use crate::bent::{self, Bent};
use crate::change::Step;
use crate::cursor::{COLORS, LETTERS_PT};
use crate::font::{self, Layout};
use crate::input::{Input, Tool};
use crate::script::{Say, Shared, Spot};
use crate::select;
use crate::settings::{CARDS, LETTERS};
use crate::shapes;
use backend_capsule::{Drawn, Face, Lines, TileRenderer, in_parallel};
use bench_core::{
    Card, Fill, Form as TextForm, Id, Image, ImageData, Stroke, Text,
    deep::{BITS, CELL, Map, Place},
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation as _;

/// Between a card and the next one that is written below it, in its points.
const APART: f64 = 20.0;

/// What is marked is shown with so many areas at the most.
const MOST_FACES: usize = 400;

/// A finger so near to an end of what is marked takes it.
pub const GRIP_PT: f64 = 26.0;

/// A text as it stands on the canvas: all of one, or a part of a card.
#[derive(Clone)]
pub struct Block {
    /// Which part of a card. A text is only the first one.
    pub part: usize,
    /// The byte that it begins with in everything that is typed.
    pub start: usize,
    /// As in `Text`.
    pub at: P,
    pub em: P,
    pub wrap: f64,
    pub color: [u8; 4],
    /// Parts of it that have another one.
    pub inks: Inks,
    pub text: String,
    pub layout: Arc<Layout>,
    /// How it is bent, as in `Text`.
    pub form: Option<Arc<TextForm>>,
}

/// A text or a card that is being typed.
pub struct Typing {
    pub(super) blocks: Vec<Block>,
    group: Id,
    /// The world that all places are given in.
    place: Place,
    pub text: String,
    /// Parts with a color of their own, and the text that they are about.
    inks: Inks,
    inked: String,
    /// Something was painted since it was opened.
    painted: bool,
    /// Bytes in the text: the other end of what is marked, and the caret.
    pub marks: [usize; 2],
    card: Option<OnCard>,
    /// It is a question to agents, see `asking`.
    pub question: bool,
    /// Its strokes before, and now.
    pub(super) old: Vec<Drawn>,
    now: Vec<Now>,
    /// How the letters in `now` were laid out, and how many of the first ones are still right.
    how: Option<How>,
    keep: usize,
    /// What it was, to see whether it is something else.
    was: (String, Style),
    /// Others may write in it, too, see `cowriting`.
    pub(super) shared: Option<Shared>,
    /// The letters that the ends of `marks` are behind, for everybody.
    pub(super) spots: [Option<Spot>; 2],
    /// What the others knew of it when the line to them was cut.
    pub(super) base: Option<String>,
}

/// One stroke of what is typed, and the part it belongs to.
struct Now {
    key: u64,
    part: usize,
    stroke: Stroke,
    place: Place,
}

/// A stroke of what is laid out, with its part and the world that it is in.
type Laid = (usize, Stroke, Place);

type Style = (P, [u8; 4], Option<Arc<TextForm>>, Inks);

/// Everything that the place and the look of a letter depends on, besides the letters before it.
#[derive(PartialEq)]
struct How {
    at: P,
    em: P,
    color: [u8; 4],
    line: Option<Arc<TextForm>>,
    here: Place,
    layer: Id,
}

/// Strokes of a text with their keys and ids.
pub(super) fn named(
    laid: impl Iterator<Item = (Stroke, Place)>,
    names: impl Iterator<Item = (u64, Id)>,
    said: &Said,
) -> Vec<Drawn> {
    // Nearly all are in the same world as the one before.
    let mut last: Option<(Place, Text)> = None;
    let one = |((mut stroke, place), (key, id)): ((Stroke, Place), (u64, Id))| {
        stroke.id = id;
        if last.as_ref().is_none_or(|l| l.0 != place) {
            last = Some((place.clone(), said.of(&place)));
        }
        let text = last.as_ref().map(|l| l.1.clone());
        stroke.set_extra(|e| e.text = text);
        Drawn::new(place, stroke).with_key(key)
    };
    laid.zip(names).map(one).collect()
}

/// Which strokes are one text, and which one.
#[derive(Clone)]
pub struct Said {
    keys: HashSet<u64>,
    text: Text,
    /// Where it is, as exactly as it is known.
    place: Place,
    at: P,
    em: P,
}

impl Said {
    /// The same words as in strokes that were there before are not there twice. Then nobody has to compare them letter by letter,
    /// for every letter.
    pub(super) fn as_in(mut self, old: &[Drawn]) -> Self {
        let was = old.first().and_then(|d| d.stroke().extra().text.as_ref());
        if let Some(t) = was.filter(|t| t.content == self.text.content) {
            self.text.content = t.content.clone();
        }
        self
    }

    /// As it is for strokes of this world. Those of a spiral are in many.
    pub fn of(&self, place: &Place) -> Text {
        if *place == self.place {
            return self.text.clone();
        }
        let (there, at) = self.place.lead(self.at, place.depth);
        let scale = self.place.to(place).scale;
        Text {
            at: there.to(place).at(at).map(|v| v as f32),
            em: self.em.map(|v| (v * scale) as f32),
            ..self.text.clone()
        }
    }
}

/// What a card has besides its text.
struct OnCard {
    id: Id,
    form: Form,
    card: Card,
    color: [u8; 4],
    image: Option<(Id, Arc<ImageData>)>,
    /// What its frame has that is not as in a new one: what is inside of it, and how thick it is, in points of the card.
    looks: Option<(Option<Fill>, f64)>,
}

/// The system draws emojis, and only for the thread of the window.
fn each<'a, R: Send>(
    lines: Vec<(&'a font::Line, Color)>,
    f: impl Fn((&'a font::Line, Color)) -> R + Sync,
) -> Vec<R> {
    if lines.iter().any(|l| l.0.emoji.is_some()) {
        return lines.into_iter().map(f).collect();
    }
    in_parallel(lines, f)
}

/// A word of a text, for what shows a picture of it and still finds it.
pub struct Word {
    pub text: String,
    /// It is read from right to left.
    pub back: bool,
    /// Where it begins and ends on the line that it stands on, in the world of the stroke.
    pub from: P,
    pub to: P,
    /// The height of its letters.
    pub high: f64,
}

pub fn words(t: &Text) -> Vec<Word> {
    let b = Block::of(t, [0; 4]);
    let bent = b.bent();
    let put = |p: P| b.put(bent.as_ref().map_or(p, |f| f.at(p)));
    let gap = |c: &font::Cell| b.text[c.from..c.to].trim().is_empty();
    let mut out = Vec::new();
    let cells = &b.layout.cells;
    let same = |a: &font::Cell, c: &font::Cell| !gap(a) && a.y == c.y && a.back == c.back;
    for own in cells.chunk_by(same) {
        // A gap belongs to what is before it.
        let mut own: Vec<&font::Cell> = own.iter().filter(|c| !gap(c)).collect();
        own.sort_by_key(|c| c.from);
        let text: String = own.iter().map(|c| &b.text[c.from..c.to]).collect();
        own.sort_by(|a, c| a.x[0].total_cmp(&c.x[0]));
        let (Some(first), Some(last)) = (own.first(), own.last()) else {
            continue;
        };
        let (from, to) = (put([first.x[0], first.y]), put([last.x[1], last.y]));
        let top = put([first.x[0], first.y - 1.0]);
        out.push(Word {
            text,
            back: first.back,
            from,
            to,
            high: (top[0] - from[0]).hypot(top[1] - from[1]),
        });
    }
    out
}

/// As it is written, before it is bent.
pub(crate) fn laid_out(t: &Text) -> Arc<Layout> {
    /// The last ones. Whoever points at a text, takes it and lets it go needs the same one again and again.
    const KEPT: usize = 4;
    thread_local!(static LAST: RefCell<Vec<Arc<Layout>>> = const { RefCell::new(Vec::new()) });
    LAST.with_borrow_mut(|all| {
        let made = |l: &Arc<Layout>| l.is_of(&t.content, edge_of(t.wrap.into(), t.form.as_deref()));
        let old = match all.iter().position(made) {
            Some(i) => all.remove(i),
            None => layout_in(Arc::default(), &t.content, t.wrap.into(), t.form.as_deref()).0,
        };
        all.truncate(KEPT - 1);
        all.insert(0, old.clone());
        old
    })
}

/// What has a form other than a block has no edge that the text could run into.
fn edge_of(wrap: f64, form: Option<&TextForm>) -> f64 {
    match form {
        Some(TextForm::Spiral(_) | TextForm::Line(_)) => 0.0,
        _ => wrap,
    }
}

/// `old`: what it was before. With how many of its first lines stay as they are.
fn layout_in(
    old: Arc<Layout>,
    text: &str,
    wrap: f64,
    form: Option<&TextForm>,
) -> (Arc<Layout>, usize) {
    let wrap = edge_of(wrap, form);
    match form {
        // All in one line.
        Some(TextForm::Spiral(_)) if text.contains('\n') => {
            Layout::next(old, &text.replace('\n', " "), wrap)
        }
        _ => Layout::next(old, text, wrap),
    }
}

/// How many strokes a text has.
pub(crate) fn letters_in(t: &Text) -> usize {
    if t.strokes > 0 {
        return t.strokes as usize;
    }
    Layout::new(&t.content, f64::from(t.wrap)).lines.len()
}

impl Block {
    /// Down, as long as the letters are high.
    fn down(&self) -> P {
        [-self.em[1], self.em[0]]
    }

    /// A text of one of its strokes, in the world of that.
    pub fn of(t: &Text, color: [u8; 4]) -> Self {
        Self {
            part: 0,
            start: 0,
            at: t.at.map(f64::from),
            em: t.em.map(f64::from),
            wrap: t.wrap.into(),
            color,
            inks: Inks::default(),
            text: t.content.to_string(),
            layout: laid_out(t),
            form: t.form.clone(),
        }
    }

    /// Gives it a form around the place where its middle is. `line`: on the canvas. `view`: what is seen of that. A long text
    /// has its middle far below, and nobody would find the spiral there.
    pub fn bend_into(&mut self, shape: bent::Shape, line: Option<&[P]>, view: [f64; 4]) {
        if shape == bent::Shape::Free && matches!(self.form.as_deref(), Some(TextForm::Line(_))) {
            return;
        }
        let edge: Vec<P> = self.edge().into_iter().map(|p| self.taken(p)).collect();
        let middle = match self.form.as_deref() {
            Some(TextForm::Spiral(_)) => [0.0; 2],
            _ => [0, 1].map(|i| {
                let all = || edge.iter().map(|p| p[i]);
                let (a, b) = (
                    all().fold(f64::MAX, f64::min),
                    all().fold(f64::MIN, f64::max),
                );
                (a + b) / 2.0
            }),
        };
        let there = self.put(middle);
        let seen = (0..2).all(|i| there[i] > view[i] && there[i] < view[i + 2]);
        let middle = if seen || shape == bent::Shape::Plain {
            middle
        } else {
            self.taken([0, 1].map(|i| (view[i] + view[i + 2]) / 2.0))
        };
        let long = match shape {
            bent::Shape::Plain => None,
            bent::Shape::Spiral => Some(TextForm::Spiral(Default::default())),
            _ => Some(TextForm::Line(Vec::new())),
        };
        // Without an edge to run into, it has another size.
        let old = std::mem::take(&mut self.layout);
        self.layout = layout_in(old, &self.text, self.wrap, long.as_ref()).0;
        let size = self.layout.size;
        let form = match (shape, line) {
            (bent::Shape::Along, Some(line)) => {
                let line: Vec<P> = line.iter().map(|p| self.taken(*p)).collect();
                Some(TextForm::Line(bent::along(&line)))
            }
            _ => bent::shaped(shape, size, middle, self.layout.back),
        };
        match &form {
            Some(TextForm::Spiral(_)) => self.at = self.put(middle),
            None => {
                let [x0, y0, x1, y1] = bent::around(size);
                let from = [middle[0] - (x0 + x1) / 2.0, middle[1] - (y0 + y1) / 2.0];
                self.at = self.put(from);
            }
            _ => {}
        }
        self.form = form.map(Arc::new);
    }

    /// From heights of the letters, as its form has them, to the canvas.
    pub fn put(&self, p: P) -> P {
        let down = self.down();
        [0, 1].map(|i| self.at[i] + self.em[i] * p[0] + down[i] * p[1])
    }

    pub fn taken(&self, p: P) -> P {
        let (d, q) = (self.down(), [p[0] - self.at[0], p[1] - self.at[1]]);
        let long = self.em[0] * self.em[0] + self.em[1] * self.em[1];
        [self.em, d].map(|e| (q[0] * e[0] + q[1] * e[1]) / long)
    }

    pub fn bent(&self) -> Option<Bent> {
        let form = self.form.as_ref()?;
        Some(Bent::new(form, self.layout.size, self.layout.back))
    }

    /// From the coordinates of the layout to the canvas.
    fn place(&self, p: P) -> P {
        self.put(self.bent().map_or(p, |b| b.at(p)))
    }

    fn back(&self, p: P) -> P {
        let p = self.taken(p);
        self.bent().map_or(p, |b| b.back(p))
    }

    fn holds(&self, p: P) -> bool {
        let [x, y] = self.back(p);
        let size = self.layout.size;
        x > -0.5 && x < size[0].max(1.0) + 1.0 && y > -1.2 && y < size[1] + 0.6
    }

    /// Laid out as its form needs it: what is bent along a line has no edge to run into.
    pub fn as_form(mut self) -> Self {
        let old = std::mem::take(&mut self.layout);
        self.layout = layout_in(old, &self.text, self.wrap, self.form.as_deref()).0;
        self
    }

    /// Around it, in the order of a hand that draws it.
    pub fn edge(&self) -> Vec<P> {
        let size = self.layout.size;
        match self.bent() {
            Some(b) => b.edge(size).into_iter().map(|p| self.put(p)).collect(),
            None => {
                let [x0, y0, x1, y1] = crate::bent::around(size);
                let all = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
                all.map(|p| self.put(p)).to_vec()
            }
        }
    }

    pub fn as_text(&self) -> Text {
        Text {
            content: self.text.trim_end().into(),
            at: self.at.map(|v| v as f32),
            em: self.em.map(|v| v as f32),
            wrap: self.wrap as f32,
            strokes: match self.layout.differs || self.form.is_some() {
                true => self.layout.lines.len() as u32,
                false => 0,
            },
            form: self.form.clone(),
        }
    }

    /// What its strokes say once they are there. `here`: the world that it is given in.
    pub fn said(&self, here: &Place, keys: HashSet<u64>) -> Said {
        Said {
            keys,
            text: self.as_text(),
            place: here.clone(),
            at: self.at,
            em: self.em,
        }
    }

    /// Its strokes, and the world of each. They do not know yet that they are one text.
    pub fn strokes(&self, here: &Place, group: Id, layer: Id) -> Vec<(Stroke, Place)> {
        self.strokes_from(0, here, group, layer)
    }

    /// Without so many of the first ones. A spiral always has all.
    fn strokes_from(
        &self,
        first: usize,
        here: &Place,
        group: Id,
        layer: Id,
    ) -> Vec<(Stroke, Place)> {
        let bent = self.bent();
        let lines = self.inked_lines(first);
        let named = |mut s: Stroke| {
            s.set_extra(|e| (e.group, e.layer) = (group, layer));
            s
        };
        match &bent {
            None => each(lines, |(l, c)| (named(self.letter(l, c)), here.clone())),
            Some(Bent::Spiral(s)) => self.turning(s, here, named),
            Some(b) => each(lines, |(l, c)| {
                let l = bent::line(l, |p| b.at(p));
                (named(self.letter(&l, c)), here.clone())
            }),
        }
    }

    /// The letters of a spiral become smaller than anything that fits into one world, so each is in one where it has about
    /// the size of letters that are written there.
    fn turning(
        &self,
        turning: &bent::Turning,
        here: &Place,
        named: impl Fn(Stroke) -> Stroke + Sync,
    ) -> Vec<(Stroke, Place)> {
        let high = self.em[0].hypot(self.em[1]).log2();
        let depth_of = |size: f64| {
            let power = high + size / std::f64::consts::LN_2;
            // Nothing that somebody can write goes deeper.
            (-power / f64::from(BITS)).ceil().clamp(0.0, 24.0) as i32
        };
        let begins = |l: &font::Line| turning.size(l.points.first().map_or(0.0, |p| p[0]));
        // The middle in each of the worlds.
        let mut middles: HashMap<i32, (Place, P)> = HashMap::new();
        for l in &self.layout.lines {
            let deeper = depth_of(begins(l));
            let lead = || here.lead(self.at, here.depth + deeper);
            middles.entry(deeper).or_insert_with(lead);
        }
        let one = |(l, color): (&font::Line, Color)| {
            let size = begins(l);
            let l = bent::line(l, |p| {
                let by = (turning.size(p[0]) - size).exp();
                turning.from_middle(p).map(|v| v * by)
            });
            let deeper = depth_of(size);
            let (place, middle) = &middles[&deeper];
            // As many doublings as the numbers there are larger.
            let by = (size + f64::from(BITS * deeper) * std::f64::consts::LN_2).exp();
            let mut there = Self {
                em: self.em.map(|v| v * by),
                at: *middle,
                part: self.part,
                start: self.start,
                wrap: self.wrap,
                color,
                inks: Inks::default(),
                text: String::new(),
                layout: Arc::default(),
                form: None,
            };
            // A world shows what is around it, too. One more for a few letters that lie a little beside it would have to be
            // filled with all that is there.
            let on = there.put(l.points[0]);
            let own = match on.iter().all(|v| v.abs() < CELL) {
                true => place.clone(),
                false => place.beside(on),
            };
            there.at = place.to(&own).at(there.at);
            (named(there.letter(&l, color)), own)
        };
        each(self.inked_lines(0), one)
    }

    /// The color of each of its strokes. None: all have the same.
    pub fn colors(&self) -> Option<Vec<Color>> {
        if self.inks.is_empty() {
            return None;
        }
        let cells = &self.layout.cells;
        let of = |c: &font::Cell| self.inks.of(c.from).unwrap_or(self.color);
        let of: Vec<Color> = cells.iter().map(of).collect();
        let all = self.layout.cells_of_lines().into_iter();
        Some(
            all.map(|i| of.get(i).copied().unwrap_or(self.color))
                .collect(),
        )
    }

    /// Without so many of the first ones.
    fn inked_lines(&self, first: usize) -> Vec<(&font::Line, Color)> {
        let lines = self.layout.lines[first..].iter();
        match self.colors() {
            Some(c) => lines.zip(c.into_iter().skip(first)).collect(),
            None => lines.map(|l| (l, self.color)).collect(),
        }
    }

    fn letter(&self, l: &font::Line, color: Color) -> Stroke {
        let down = self.down();
        let turn = |x: f64, y: f64| [0, 1].map(|i| (self.em[i] * x + down[i] * y) as f32);
        let picture = l.emoji.as_ref().map(|e| crate::photo::emoji(e));
        let mut s = Stroke {
            points: l
                .points
                .iter()
                .map(|p| self.put(*p).map(|v| v as f32))
                .collect(),
            width: (l.thick * self.em[0].hypot(self.em[1])) as f32,
            color,
            pressure: Vec::new(),
            curve: true,
            handles: l
                .handles
                .iter()
                .map(|h| {
                    let (a, b) = (turn(h[0], h[1]), turn(h[2], h[3]));
                    [a[0], a[1], b[0], b[1]]
                })
                .collect(),
            id: Id::NONE,
            extra: None,
        };
        match picture {
            Some(Some(data)) => {
                (s.width, s.curve) = (0.0, false);
                let uv = [0.0, 0.0, 1.0, 1.0];
                s.set_extra(|e| e.image = Some(Image { data, uv }));
            }
            // An empty box says that there is something.
            Some(None) => {
                s.points.push(s.points[0]);
                shapes::straighten(&mut s);
            }
            None => {}
        }
        s.tidy();
        s
    }
}

impl Typing {
    fn style(&self) -> Style {
        match &self.card {
            Some(c) => (c.form.unit, c.color, None, self.inks.clone()),
            None => {
                let b = &self.blocks[0];
                (b.em, b.color, b.form.clone(), self.inks.clone())
            }
        }
    }

    /// Whether it says something else, or looks different.
    pub(super) fn is_changed(&self) -> bool {
        self.was != (self.text.clone(), self.style())
    }

    /// Takes back how it was bent.
    pub(super) fn as_before(&mut self) {
        self.blocks[0].form = self.was.1.2.clone();
    }

    /// The parts that are typed. The line that says where a card is from is not.
    fn typed(&self) -> impl DoubleEndedIterator<Item = &Block> {
        self.blocks.iter().filter(|b| b.part != cards::SOURCE)
    }

    /// The part with this byte.
    fn block(&self, byte: usize) -> &Block {
        let own = self.typed().rev().find(|b| b.start <= byte);
        own.unwrap_or(&self.blocks[0])
    }

    fn byte_at(&self, p: P) -> usize {
        // The lowest one that does not begin below it.
        let above = |b: &&Block| b.back(p)[1] > -1.1;
        let b = self.typed().rev().find(above).unwrap_or(&self.blocks[0]);
        b.start + b.layout.byte_at(b.back(p))
    }

    fn holds(&self, p: P) -> bool {
        let Some(c) = &self.card else {
            return self.blocks[0].holds(p);
        };
        let size = self.sizes(c, [true; 2]).size;
        let q = c.form.back(p);
        (0..2).all(|i| q[i] >= 0.0 && q[i] <= size[i])
    }

    /// The first line, and everything below it.
    fn parts(&self) -> [&str; 2] {
        let (title, text) = self.text.split_once('\n').unwrap_or((&self.text, ""));
        [title, text]
    }

    fn sizes(&self, c: &OnCard, open: [bool; 2]) -> Sizes {
        let image = c.image.as_ref().map(|i| &*i.1);
        Sizes::new(self.parts(), &c.card.source, image, open)
    }

    /// Lays the text out again and returns all strokes, with their parts. `open`: it is still being typed, so also an
    /// empty line has its place.
    fn laid(&mut self, here: &Place, layer: Id, open: bool) -> Vec<Laid> {
        self.how = None;
        self.laid_on(here, layer, open)
    }

    /// The same without the first `keep` ones, which are in `now` as they should be.
    fn laid_on(&mut self, here: &Place, layer: Id, open: bool) -> Vec<Laid> {
        self.ink_follows();
        let how = self.how.take();
        self.keep = 0;
        self.place = here.clone();
        let mut all: Vec<Laid> = Vec::new();
        if let Some(c) = &self.card {
            let sizes = self.sizes(c, [open, open && self.text.contains('\n')]);
            let parts = self.parts();
            let blocks = sizes.blocks(&c.form, parts, [0, parts[0].len() + 1]);
            let mut frame = sizes.frame(&c.form, c.id, c.color, c.card.clone());
            if let Some((fill, wide)) = c.looks {
                frame.width = (wide * c.form.pt()) as f32;
                frame.set_extra(|e| e.fill = fill);
            }
            all.push((cards::FRAME, frame, here.clone()));
            if let Some((id, data)) = &c.image {
                let image = sizes.picture(&c.form, *id, data.clone());
                all.push((cards::IMAGE, image, here.clone()));
            }
            for (_, s, _) in &mut all {
                s.set_extra(|e| (e.group, e.layer) = (self.group, layer));
            }
            self.blocks = blocks;
            for b in self.blocks.iter_mut().filter(|b| b.part != cards::SOURCE) {
                b.inks = self.inks.part(b.start, b.text.len());
            }
        } else {
            let b = &mut self.blocks[0];
            b.inks.clone_from(&self.inks);
            let before = b.layout.size;
            let (layout, same);
            (layout, same) = layout_in(
                std::mem::take(&mut b.layout),
                &self.text,
                b.wrap,
                b.form.as_deref(),
            );
            b.layout = layout;
            let now = b.layout.size;
            match b.form.as_deref() {
                // What is read from right to left grows to the left.
                None if b.layout.back => {
                    b.at = [0, 1].map(|i| b.at[i] + b.em[i] * (before[0] - now[0]));
                }
                Some(TextForm::Block(c)) if before != now => {
                    if let Some(c) = bent::grown(c, before, now) {
                        b.form = Some(Arc::new(TextForm::Block(c)));
                    }
                }
                _ => {}
            }
            b.text.clone_from(&self.text);
            // In a block or a spiral, all letters go elsewhere when there are more of them.
            if matches!(b.form.as_deref(), None | Some(TextForm::Line(_))) {
                let now = How {
                    at: b.at,
                    em: b.em,
                    color: b.color,
                    line: b.form.clone(),
                    here: here.clone(),
                    layer,
                };
                if how.as_ref() == Some(&now) {
                    self.keep = same.min(self.now.len());
                }
                self.how = Some(now);
            }
        }
        for b in &self.blocks {
            let own = b
                .strokes_from(self.keep, here, self.group, layer)
                .into_iter();
            all.extend(own.map(|(s, place)| (b.part, s, place)));
        }
        all
    }

    /// Which strokes are one text, and which one. They do not know it yet.
    pub fn texts(&self) -> Vec<Said> {
        let one = |b: &Block| {
            let own = self.now.iter().filter(|n| n.part == b.part);
            b.said(&self.place, own.map(|n| n.key).collect())
        };
        self.blocks.iter().map(one).collect()
    }

    /// Where the letters stand now, to compare.
    #[cfg(any(test, feature = "trial"))]
    pub fn stands(&self) -> Vec<(P, P)> {
        self.blocks.iter().map(|b| (b.at, b.em)).collect()
    }

    pub fn group(&self) -> Id {
        self.group
    }

    /// It was a stroke of this text, or is one now.
    pub(super) fn has(&self, id: Id) -> bool {
        self.old.iter().any(|d| d.id() == id) || self.ids().any(|i| i == id)
    }

    /// As it was when it was opened.
    pub(super) fn was_text(&self) -> &str {
        &self.was.0
    }

    /// It was opened anew, and is written on as `old` was.
    pub(super) fn go_on_from(&mut self, old: Self) {
        if old.painted {
            (self.inks, self.inked, self.painted) = (old.inks, old.inked, true);
        }
        (self.text, self.marks) = (old.text, old.marks);
        (self.shared, self.spots) = (old.shared, old.spots);
    }

    /// Nothing of it is in the drawing any more, so all of it is new.
    pub(super) fn without_strokes(mut self) -> Self {
        (self.old, self.now) = (Vec::new(), Vec::new());
        self
    }

    /// What so many taps at a byte mean: the place itself, its word, or everything up to the next lines.
    fn unit(&self, at: usize, taps: u8) -> [usize; 2] {
        let text = &self.text[..];
        let begin = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        match taps {
            1 => [at; 2],
            2 => {
                let words = text[begin..end].split_word_bound_indices();
                let words = words.map(|(i, w)| (begin + i, begin + i + w.len(), w));
                let near = words.filter(|w| w.0 <= at && at <= w.1);
                // Between a word and a space, the word is meant.
                let says = |w: &str| w.chars().any(char::is_alphanumeric);
                let word = near.max_by_key(|w| (says(w.2), w.0));
                word.map_or([at; 2], |w| [w.0, w.1])
            }
            _ => [begin, end],
        }
    }

    /// The lower and the upper end of a caret before this byte.
    pub(super) fn caret_at(&self, byte: usize) -> [P; 2] {
        let on = self.block(byte);
        let c = on.layout.caret(byte - on.start.min(byte));
        [on.place([c[0], c[1] + 0.22]), on.place([c[0], c[1] - 0.82])]
    }

    pub(super) fn restyle(&mut self, color: [u8; 4], by: f64) {
        if let Some(c) = &mut self.card {
            c.color = color;
        } else {
            let b = &mut self.blocks[0];
            b.em = b.em.map(|v| v * by);
            b.wrap /= by;
            b.color = color;
            if by == 1.0 {
                // All of it has this color now.
                (self.inks, self.painted, self.how) = (Inks::default(), true, None);
            }
        }
    }

    /// The colors stay at their letters, whatever was written since.
    fn ink_follows(&mut self) {
        if !self.inks.is_empty() && self.inked != self.text {
            self.inks.follow(&self.inked, &self.text);
            self.inked.clone_from(&self.text);
        }
    }

    /// Gives a part of it a color.
    pub(super) fn paint(&mut self, [a, b]: [usize; 2], color: Color) {
        self.ink_follows();
        let end = self.text.len();
        let base = self.base();
        self.inks.paint(a.min(b), a.max(b).min(end), color, base);
        self.inked.clone_from(&self.text);
        (self.painted, self.how) = (true, None);
    }

    /// What letters have without a color of their own.
    fn base(&self) -> Color {
        match &self.card {
            Some(_) => cards::INK,
            None => self.blocks[0].color,
        }
    }

    /// The color at the beginning of what is marked. None: nothing is.
    pub(super) fn marked_color(&self) -> Option<Color> {
        let [a, b] = self.marks;
        (a != b).then(|| self.inks.of(a.min(b)).unwrap_or(self.base()))
    }

    /// What was painted since it was opened, for others who did not see that.
    pub(super) fn new_inks(&self) -> Vec<(usize, usize, Color)> {
        let all = self.inks.runs().filter(|_| self.painted);
        all.collect()
    }

    /// As it would be if it ended now.
    pub(super) fn as_drawn(&self, r: &TileRenderer) -> Vec<Drawn> {
        let mut now: Vec<Drawn> = self.now.iter().filter_map(|n| r.drawn(n.key)).collect();
        say(&mut now, &self.texts());
        now
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> {
        self.now.iter().map(|n| n.stroke.id)
    }

    /// Its strokes are changed from here on.
    pub(super) fn takes_over(&mut self) {
        let one = |d: &Drawn| Now {
            key: d.key,
            part: 0,
            stroke: Stroke::clone(d.stroke()),
            place: d.place.clone(),
        };
        self.now = self.old.iter().map(one).collect();
    }

    /// Its strokes as they were.
    pub fn before(&self) -> &[Drawn] {
        &self.old
    }

    /// Without empty lines around it. Each of them goes alone, so that the colors stay at their letters.
    fn tidy(&mut self) {
        let end = self.text.trim_end().len();
        self.text.truncate(end);
        self.ink_follows();
        self.text = self.text.trim_start().into();
        self.ink_follows();
        self.text = tidied(&self.text);
        self.ink_follows();
    }

    /// The colors of what is written on a card that was just opened.
    fn read_card(&mut self) {
        let written = [cards::TITLE, cards::TEXT];
        let colors = |p: usize| -> Vec<Color> {
            let own = self.now.iter().filter(|n| n.part == p);
            own.map(|n| n.stroke.color).collect()
        };
        let all = written.map(colors);
        if all.iter().flatten().all(|c| *c == cards::INK) {
            return;
        }
        let Some(c) = &self.card else { return };
        let (parts, mut inks) = (self.parts(), Inks::default());
        let blocks = self
            .sizes(c, [false; 2])
            .blocks(&c.form, parts, [0, parts[0].len() + 1]);
        for (part, colors) in written.into_iter().zip(all) {
            if let Some(b) = blocks.iter().find(|b| b.part == part) {
                inks.add(b.start, &Inks::read(&b.layout, &colors, Some(cards::INK)).1);
            }
        }
        self.was.1.3.clone_from(&inks);
        self.inks = inks;
    }

    /// A new card gets its text from these, one below the other, and keeps the colors that only parts of them have.
    fn inks_of(&mut self, texts: &[(Text, P, P)], all: &[(Drawn, Map)]) {
        let (mut inks, mut at) = (Inks::default(), 0);
        for (t, ..) in texts {
            let own = all.iter().map(|a| a.0.stroke());
            let own = own.filter(|s| s.extra().text.as_ref() == Some(t));
            let colors: Vec<Color> = own.map(|s| s.color).collect();
            let read = Inks::read(&laid_out(t), &colors, None).1;
            let (from, long) = (
                t.content.len() - t.content.trim_start().len(),
                t.content.trim().len(),
            );
            inks.add(at, &read.part(from, long));
            at += long + 1;
        }
        self.inks = inks;
        self.inked.clone_from(&self.text);
    }

    pub fn is_card(&self) -> bool {
        self.card.is_some()
    }

    /// The id of its first stroke.
    pub(super) fn first(&self) -> Option<Id> {
        self.now.first().map(|n| n.stroke.id)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.card.as_ref().is_none_or(|c| c.image.is_none())
    }
}

/// Lets strokes know what they say.
pub fn say(all: &mut [Drawn], texts: &[Said]) {
    for t in texts.iter().filter(|t| !t.text.content.is_empty()) {
        for d in all.iter_mut().filter(|d| t.keys.contains(&d.key)) {
            let text = t.of(&d.place);
            *d = with(d, |e| e.text = Some(text));
        }
    }
}

/// Without empty lines around it, so there is always a title if there is a text.
fn tidied(text: &str) -> String {
    let text = text.trim();
    match text.split_once('\n') {
        Some((title, text)) => {
            format!("{}\n{}", title.trim_end(), text.trim_start_matches('\n'))
        }
        None => text.into(),
    }
}

/// A card with other words, see `Board::rewritten`.
pub(super) struct Rewritten {
    pub before: Vec<Drawn>,
    pub after: Vec<Drawn>,
    /// The keys of what was meant, as it is now.
    pub own: Vec<u64>,
    /// The cards below it that have to go down, and how far.
    pub down: Vec<(Vec<Drawn>, f64)>,
}

/// The texts of some strokes, each once, the largest letters first, with where they are on the canvas.
fn texts_of(all: &[(Drawn, Map)]) -> Vec<(Text, P, P)> {
    let mut texts: Vec<(Text, P, P)> = Vec::new();
    for (d, map) in all {
        let Some(t) = &d.stroke().extra().text else {
            continue;
        };
        if texts.iter().all(|o| o.0 != *t) {
            let em = t.em.map(|v| f64::from(v) * map.scale);
            texts.push((t.clone(), map.at(t.at.map(f64::from)), em));
        }
    }
    let high = |em: P| em[0].hypot(em[1]);
    texts.sort_by(|a, b| {
        let larger = high(b.2).total_cmp(&high(a.2));
        larger.then(a.1[1].total_cmp(&b.1[1]))
    });
    texts
}

/// As it is typed: the first one is the title, in one line.
fn joined(texts: &[(Text, P, P)]) -> String {
    let mut all = texts.iter().map(|t| t.0.content.to_string());
    let mut text = all.next().unwrap_or_default().replace('\n', " ");
    for t in all {
        text.push('\n');
        text.push_str(&t);
    }
    text
}

impl Board {
    /// The text at a place: one of its strokes.
    pub(super) fn text_at(&self, at: P, r: &mut TileRenderer) -> Option<Drawn> {
        self.text_near(at, 40.0, r)
    }

    /// The same for a text that has a letter so many points from there.
    pub(super) fn text_near(&self, at: P, pt: f64, r: &mut TileRenderer) -> Option<Drawn> {
        let near = pt * self.pt();
        let view = [at[0] - near, at[1] - near, at[0] + near, at[1] + near];
        let keys: Vec<u64> = r.look(&view).into_iter().map(|l| l.0).collect();
        let mut seen = HashSet::new();
        for k in keys.into_iter().rev() {
            let Some(d) = r.drawn(k) else { continue };
            let e = d.stroke().extra();
            if e.text.is_none()
                || e.locked
                || !seen.insert((e.group, e.text.as_ref().map(|t| t.content.clone())))
            {
                continue;
            }
            let room = 6.0 * self.pt();
            if let Some(b) = self.box_of(k, r)
                && (0..2).all(|i| at[i] > b[i] - room && at[i] < b[i + 2] + room)
            {
                return Some(d);
            }
        }
        None
    }

    /// The group of the card at a place, whether something is written there or not.
    fn card_at(&self, at: P, r: &mut TileRenderer) -> Option<Id> {
        let keys = r.filled_at(at);
        let all = keys.into_iter().rev().filter_map(|k| r.drawn(k));
        let mut cards = all.filter(|d| d.stroke().extra().card.is_some());
        let e = cards.next()?;
        let e = e.stroke().extra();
        (!e.locked).then_some(e.group)
    }

    /// The strokes of a group from the bottom up, and how each lies on the canvas.
    pub(super) fn of_group(&self, group: Id, r: &mut TileRenderer) -> Vec<(Drawn, Map)> {
        let mut all = r.document();
        all.retain(|d| d.stroke().extra().group == group);
        all.sort_by_key(|d| d.key);
        // Nearly all are in the same world as the one before.
        let mut last: Option<(Place, Map)> = None;
        let map = |d: Drawn| {
            let map = match &last {
                Some((place, map)) if *place == d.place => *map,
                _ => d.place.to(r.place()),
            };
            last = Some((d.place.clone(), map));
            (d, map)
        };
        all.into_iter().map(map).collect()
    }

    /// Opens a card that is there. None: this group is not one card, or something is locked.
    pub(super) fn open_card(&self, group: Id, r: &mut TileRenderer) -> Option<Typing> {
        let all = self.of_group(group, r);
        let mut frames = all
            .iter()
            .filter(|(d, _)| d.stroke().extra().card.is_some());
        let (frame, map) = frames.next()?;
        let locked = |(d, _): &(Drawn, Map)| d.stroke().extra().locked;
        if frames.next().is_some() || all.iter().any(locked) {
            return None;
        }
        let card = Card::clone(frame.stroke().extra().card.as_ref()?);
        let shown = cards::shown_source(&card.source);
        let (sources, texts): (Vec<_>, Vec<_>) = texts_of(&all)
            .into_iter()
            .partition(|t| !shown.is_empty() && *t.0.content == *shown);
        let points: Vec<P> = frame
            .stroke()
            .points
            .iter()
            .map(|p| map.at(p.map(f64::from)))
            .collect();
        // Which way it is turned is best seen in what is written on it. The frame can be bent.
        let written = texts.first().or(sources.first()).map(|t| t.2);
        let way = written.unwrap_or_else(|| {
            let (a, b) = (points[0], points.get(1).copied().unwrap_or(points[0]));
            [b[0] - a[0], b[1] - a[1]]
        });
        let long = way[0].hypot(way[1]);
        let way = if long > 0.0 {
            way.map(|v| v / long)
        } else {
            [1.0, 0.0]
        };
        let turned = Form {
            corner: [0.0; 2],
            unit: way,
        };
        let points: Vec<P> = points.iter().map(|p| turned.back(*p)).collect();
        let edge = |i: usize, f: fn(f64, f64) -> f64| points.iter().map(|p| p[i]).reduce(f);
        let least = [edge(0, f64::min)?, edge(1, f64::min)?];
        let wide = (edge(0, f64::max)? - least[0]) / WIDE;
        // How large it is as well.
        let as_written = texts.iter().chain(&sources).flat_map(|t| {
            let em = t.2[0].hypot(t.2[1]);
            [LARGE, SMALL, TINY].map(|v| em / v)
        });
        let far = |v: &f64| (v / wide).ln().abs();
        let pt = as_written.min_by(|a, b| far(a).total_cmp(&far(b)));
        let pt = pt.filter(|v| *v > 0.0).unwrap_or(wide);
        let left = texts.first().or(sources.first());
        let left = left.map_or(least[0], |t| turned.back(t.1)[0] - ROOM * pt);
        let form = Form {
            corner: turned.at(left, least[1]),
            unit: way.map(|v| v * pt),
        };
        let is_image =
            |d: &Drawn| d.stroke().image().is_some() && d.stroke().extra().text.is_none();
        let image = all.iter().find(|a| is_image(&a.0));
        let image = image.and_then(|(d, _)| Some((d.id(), d.stroke().image()?.data.clone())));
        // What else is in the group, such as something that was drawn on it, stays as it is.
        let part = |d: &Drawn| {
            let e = d.stroke().extra();
            Some(match () {
                () if e.card.is_some() => cards::FRAME,
                () if image.as_ref().is_some_and(|i| i.0 == d.id()) => cards::IMAGE,
                () => {
                    let t = e.text.as_ref()?;
                    let is = |a: &&(Text, P, P)| a.0 == *t;
                    match () {
                        () if sources.iter().any(|s| is(&s)) => cards::SOURCE,
                        () if texts.first().is_some_and(|s| is(&s)) => cards::TITLE,
                        () => cards::TEXT,
                    }
                }
            })
        };
        let (mut old, mut now) = (Vec::new(), Vec::new());
        for (d, _) in &all {
            let Some(part) = part(d) else { continue };
            let (key, stroke) = (d.key, Stroke::clone(d.stroke()));
            let place = d.place.clone();
            now.push(Now {
                key,
                part,
                stroke,
                place,
            });
            old.push(d.clone());
        }
        let wide = f64::from(frame.stroke().width) * map.scale / form.pt();
        // The same number for everybody who writes in it.
        let usual = (wide / cards::FRAME_WIDE - 1.0).abs() < 0.05;
        let wide = if usual { cards::FRAME_WIDE } else { wide };
        let on = OnCard {
            id: frame.id(),
            form,
            card,
            color: frame.stroke().color,
            image,
            looks: Some((frame.stroke().extra().fill, wide)),
        };
        let text = joined(&texts);
        let unit = on.form.unit;
        let mut t = Typing {
            was: (text.clone(), (unit, on.color, None, Inks::default())),
            blocks: Vec::new(),
            group,
            place: r.place().clone(),
            inks: Inks::default(),
            inked: text.clone(),
            painted: false,
            text,
            marks: [0; 2],
            shared: None,
            spots: [None, None],
            base: None,
            how: None,
            keep: 0,
            card: Some(on),
            question: false,
            old,
            now,
        };
        t.read_card();
        Some(t)
    }

    /// Opens a text that is there.
    pub(super) fn open_text(&self, d: &Drawn, r: &mut TileRenderer) -> Option<Typing> {
        let mut t = self.open_apart(d, r)?;
        t.takes_over();
        Some(t)
    }

    /// The same for somebody who does not change its strokes one by one. Of a long text, it takes a while to copy them.
    pub(super) fn open_apart(&self, d: &Drawn, r: &mut TileRenderer) -> Option<Typing> {
        let e = d.stroke().extra();
        let t = e.text.clone()?;
        let map = d.place.to(r.place());
        let old: Vec<Drawn> = self
            .of_group(e.group, r)
            .into_iter()
            .map(|a| a.0)
            // There can be several in one group.
            .filter(|d| d.stroke().extra().text.as_ref() == Some(&t))
            .collect();
        let layout = laid_out(&t);
        let colors: Vec<Color> = old.iter().map(|d| d.stroke().color).collect();
        let (color, inks) = Inks::read(&layout, &colors, None);
        let color = color.unwrap_or(d.stroke().color);
        let block = Block {
            part: 0,
            start: 0,
            at: map.at(t.at.map(f64::from)),
            em: t.em.map(|v| f64::from(v) * map.scale),
            wrap: t.wrap.into(),
            color,
            inks: inks.clone(),
            text: t.content.to_string(),
            // Where its right edge is counts, if it is read from there.
            layout,
            form: t.form.clone(),
        };
        let text = t.content.to_string();
        Some(Typing {
            group: e.group,
            was: (
                text.clone(),
                (block.em, block.color, block.form.clone(), inks.clone()),
            ),
            blocks: vec![block],
            place: r.place().clone(),
            inks,
            inked: text.clone(),
            painted: false,
            text,
            marks: [0; 2],
            shared: None,
            spots: [None, None],
            base: None,
            how: None,
            keep: 0,
            card: None,
            question: self.is_question(e.group),
            now: Vec::new(),
            old,
        })
    }

    pub(super) fn new_text(&mut self, at: P) -> Typing {
        let pen = self.settings.pens[LETTERS];
        let em = LETTERS_PT[pen.width] * self.pt();
        let right = (self.size[0] / self.scale - 24.0) * self.pt();
        let left = self.world([0.0; 2])[0];
        let block = Block {
            part: 0,
            start: 0,
            // The pointer is in the middle of the letters.
            at: [at[0], at[1] + em * 0.3],
            em: [em, 0.0],
            wrap: ((left + right - at[0]) / em).clamp(8.0, 40.0),
            color: pen.color,
            inks: Inks::default(),
            text: String::new(),
            layout: Arc::new(Layout::new("", 0.0)),
            form: None,
        };
        Typing {
            was: (
                String::new(),
                (block.em, block.color, None, Inks::default()),
            ),
            blocks: vec![block],
            group: self.doc.new_id(),
            // It is known once it is laid out.
            place: Place::root(),
            text: String::new(),
            inks: Inks::default(),
            inked: String::new(),
            painted: false,
            marks: [0; 2],
            shared: None,
            spots: [None, None],
            base: None,
            how: None,
            keep: 0,
            card: None,
            question: false,
            old: Vec::new(),
            now: Vec::new(),
        }
    }

    fn new_card(&mut self, form: Form) -> Typing {
        let card = OnCard {
            id: self.doc.new_id(),
            form,
            // Without a name, it is of whoever draws here.
            card: Card::default(),
            color: self.settings.pens[CARDS].color,
            image: None,
            looks: None,
        };
        Typing {
            was: (
                String::new(),
                (form.unit, card.color, None, Inks::default()),
            ),
            blocks: Vec::new(),
            group: self.doc.new_id(),
            // It is known once it is laid out.
            place: Place::root(),
            text: String::new(),
            inks: Inks::default(),
            inked: String::new(),
            painted: false,
            marks: [0; 2],
            shared: None,
            spots: [None, None],
            base: None,
            how: None,
            keep: 0,
            card: Some(card),
            question: false,
            old: Vec::new(),
            now: Vec::new(),
        }
    }

    /// Opens the text or the card at the pointer, or a new one.
    pub(super) fn begin_typing(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let asks = self.look.tool == Tool::Ask;
        if asks && self.asks_below {
            self.point_question(r);
            return Ok(());
        }
        self.show_active(r);
        let at = self.world(self.pointer);
        let found = if asks {
            // Beside other questions there is always a new one, also on a card.
            let group = self.question_at(r);
            let first = group.and_then(|g| self.typed.get(&g)?.ids.first().copied());
            first.and_then(|i| self.find_shown(i, r))
        } else {
            self.text_at(at, r)
        };
        let group = found.as_ref().map(|d| d.stroke().extra().group);
        let group = group.or_else(|| self.card_at(at, r).filter(|_| !asks));
        let card = group.filter(|g| g.is_some());
        let card = card.and_then(|g| self.open_card(g, r));
        let text = found.filter(|_| card.is_none());
        let there = card.or_else(|| self.open_text(&text?, r));
        let typing = match there {
            Some(t) => t,
            None if self.look.tool == Tool::Card => {
                let pt = self.card_pt(at, r);
                // The pointer is where the title begins.
                let corner = [at[0] - ROOM * pt, at[1] - (ROOM + 0.5 * LARGE) * pt];
                self.new_card(Form::flat(corner, pt))
            }
            None if asks => self.begin_question(at),
            None => self.new_text(at),
        };
        self.look.tool = match () {
            () if typing.is_card() => Tool::Card,
            () if typing.question => Tool::Ask,
            () => Tool::Text,
        };
        let begun = typing.old.is_empty();
        self.select.set(Vec::new(), r);
        self.typing = Some(typing);
        self.lay(true, r)?;
        let t = self.typing.as_mut().expect("just set");
        // What is there already of a new one is for whom it is.
        let caret = if begun { t.text.len() } else { t.byte_at(at) };
        t.marks = [caret; 2];
        self.opened = Some((t.text.clone(), t.marks));
        Ok(())
    }

    /// How large a new card is: as those on the table around it, or as one sees it best.
    fn card_pt(&self, at: P, r: &TileRenderer) -> f64 {
        let on_table = self.pt_on_table(at, r.place());
        on_table.unwrap_or(self.pt())
    }

    /// Shows a text as it is typed.
    pub(super) fn write(
        &mut self,
        text: &str,
        anchor: usize,
        focus: usize,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if self.write_shared(text, [anchor, focus], r)? {
            return Ok(());
        }
        let Some(t) = &mut self.typing else {
            return Ok(());
        };
        t.marks = [anchor, focus];
        if t.text == text && !t.now.is_empty() {
            return Ok(());
        }
        t.text = text.into();
        self.lay(true, r)
    }

    /// Lays out what is typed. Only the strokes that look different now are new. See `Typing::laid`.
    pub(super) fn lay(&mut self, open: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        let layer = self.doc.active;
        let Some(t) = &mut self.typing else {
            return Ok(());
        };
        let layer = t.old.first().map_or(layer, |d| d.stroke().extra().layer);
        let here = r.place().clone();
        let new = t.laid_on(&here, layer, open);
        let same = |a: &Stroke, b: &Stroke| {
            let shape = a.points == b.points && a.handles == b.handles;
            shape && a.color == b.color && a.image() == b.image()
        };
        let mut before: HashMap<usize, VecDeque<Now>> = HashMap::new();
        for n in t.now.drain(t.keep..) {
            before.entry(n.part).or_default().push_back(n);
        }
        let (mut gone, mut add) = (Vec::new(), Vec::new());
        let mut fresh = Vec::new();
        for (part, mut stroke, place) in new {
            // A line in the place of another one is that one, changed.
            let was = before.get_mut(&part).and_then(VecDeque::pop_front);
            let key = match was {
                Some(n) if same(&n.stroke, &stroke) && n.place == place => {
                    t.now.push(n);
                    continue;
                }
                Some(n) => {
                    stroke.id = n.stroke.id;
                    gone.push(n.key);
                    add.push(Drawn::new(place.clone(), stroke.clone()).with_key(n.key));
                    n.key
                }
                None => {
                    if stroke.id.is_none() {
                        stroke.id = self.doc.new_id();
                    }
                    fresh.push(t.now.len());
                    0
                }
            };
            t.now.push(Now {
                key,
                part,
                stroke,
                place,
            });
        }
        gone.extend(before.into_values().flatten().map(|n| n.key));
        let keys = r.keys_at_end(fresh.len(), self.doc.rank(layer), true);
        for (i, key) in fresh.into_iter().zip(keys) {
            let n = &mut t.now[i];
            n.key = key;
            add.push(Drawn::new(n.place.clone(), n.stroke.clone()).with_key(key));
        }
        if !gone.is_empty() || !add.is_empty() {
            r.erase(&gone, &add)?;
            self.changes += 1;
        }
        Ok(())
    }

    /// What is typed looks as if all of it was laid out anew.
    #[cfg(any(test, feature = "trial"))]
    pub fn typed_is_right(&self, r: &TileRenderer) {
        let Some(t) = self.typing.as_ref().filter(|t| t.how.is_some()) else {
            return;
        };
        let b = &t.blocks[0];
        let new = Layout::new(&t.text, edge_of(b.wrap, b.form.as_deref()));
        let new = Block {
            layout: Arc::new(new),
            inks: b.inks.clone(),
            ..Block::of(&b.said(r.place(), HashSet::new()).of(r.place()), b.color)
        };
        let new = Block {
            at: b.at,
            em: b.em,
            wrap: b.wrap,
            form: b.form.clone(),
            ..new
        };
        let all = new.strokes(&t.place, t.group, Id::NONE);
        assert_eq!(all.len(), t.now.len(), "{:?}", t.text);
        for ((s, _), n) in all.iter().zip(&t.now) {
            let same = s.points == n.stroke.points && s.handles == n.stroke.handles;
            assert!(same && s.color == n.stroke.color, "{:?}", t.text);
            let there = r.drawn(n.key).expect("a letter");
            assert_eq!(there.stroke().points, s.points, "{:?}", t.text);
        }
    }

    /// Makes one step of everything that was typed.
    pub fn end_typing(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if self.typing.is_none() {
            return Ok(());
        }
        if self.bends_apart() {
            return self.end_bend(true, r);
        }
        r.overlay(None);
        (self.opened, self.cowriting.retyped, self.marking) = (None, None, None);
        let t = self.typing.as_ref().expect("just seen");
        if let Some(s) = &t.shared {
            // What is written here is in the drawing once this is heard: the strokes go first.
            let left = t.holds_pen().then(|| s.text());
            self.cowriting.mail.push((t.group, Say::Ends(left)));
        }
        if !t.holds_pen() {
            return self.put_away(r).map(drop);
        }
        if let Some(s) = self.shared.as_mut().filter(|_| t.shared.is_some()) {
            s.whole.insert(t.group);
        }
        let t = self.typing.as_mut().expect("just seen");
        let same = !t.old.is_empty() && t.was == (t.text.clone(), t.style());
        if !same && t.question {
            self.tidy_question();
            self.lay(false, r)?;
        }
        let t = self.typing.as_mut().expect("just seen");
        if !same && t.is_card() {
            t.tidy();
            self.lay(false, r)?;
        }
        let t = self.typing.take().expect("just seen");
        let now = t.as_drawn(r);
        let keys = super::keys_of(&now);
        if same {
            let (me, sends) = (self.number(), self.sends);
            let typed = self.typed.get_mut(&t.group).filter(|_| sends);
            if let Some(t) = typed.filter(|t| t.question.is_some_and(|q| !q.sent)) {
                t.question.iter_mut().for_each(|q| q.sent = true);
                (t.by, t.turn) = (me, t.turn + 1);
                self.says += 1;
            }
            return r.replace(&keys, &t.old);
        }
        let after = if t.is_empty() { Vec::new() } else { now };
        r.replace(&keys, &after)?;
        self.said(&t, &after);
        if !t.old.is_empty() || !after.is_empty() {
            let mut step = Step::default();
            let down = self.pushed_down(&t, r);
            step.add(t.old, after);
            for (all, by) in down {
                let new = TileRenderer::shifted(&all, [0.0, by], &r.place().clone());
                self.put(&mut step, all, new, r)?;
            }
            self.pull_along(self.doc.me, &mut step, r)?;
            self.note(step, r);
        }
        Ok(())
    }

    /// A card in which something else is written, laid out anew like one that somebody has typed in. `own`: what is meant of it, the title,
    /// the text or all of it, which has only a title then. None: this group is no card. Nothing changes where it is from.
    pub(super) fn rewritten(
        &mut self,
        group: Id,
        own: &[u64],
        words: &str,
        r: &mut TileRenderer,
    ) -> Option<Option<Rewritten>> {
        let mut t = self.open_card(group, r)?;
        let named = |p: usize| t.now.iter().any(|n| n.part == p && own.contains(&n.key));
        let is = [cards::TITLE, cards::TEXT, cards::FRAME].map(named);
        let [title, text] = t.parts();
        let new = match is {
            [true, false, _] => format!("{words}\n{text}"),
            [false, true, _] => format!("{title}\n{words}"),
            [true, true, _] => words.into(),
            // One with nothing but an image gets a title.
            [false, false, true] => format!("{words}\n{text}"),
            _ => return Some(None),
        };
        t.text = tidied(&new);
        t.inks.follow_words(&t.inked, &t.text);
        t.inked.clone_from(&t.text);
        let mut there: HashMap<usize, VecDeque<(u64, Id)>> = HashMap::new();
        for n in &t.now {
            let one = (n.key, n.stroke.id);
            there.entry(n.part).or_default().push_back(one);
        }
        let layer = t.old.first()?.stroke().extra().layer;
        let laid = t.laid(r.place(), layer, false);
        let keys = r.keys_at_end(laid.len(), self.doc.rank(layer), true);
        let (mut after, mut now) = (Vec::new(), Vec::new());
        for ((part, mut stroke, place), fresh) in laid.into_iter().zip(keys) {
            // A line in the place of another one is that one, changed.
            let was = there.get_mut(&part).and_then(VecDeque::pop_front);
            let (key, id) = was.unwrap_or_else(|| (fresh, self.doc.new_id()));
            stroke.id = id;
            if let Some(b) = t.blocks.iter().find(|b| b.part == part) {
                stroke.set_extra(|e| e.text = Some(b.as_text()));
            }
            let meant = match part {
                cards::TITLE => is[0] || is[2] && !is[1],
                cards::TEXT => is[1],
                _ => own.contains(&key),
            };
            if meant {
                now.push(key);
            }
            after.push(Drawn::new(place, stroke).with_key(key));
        }
        let down = self.pushed_down(&t, r);
        Some(Some(Rewritten {
            before: t.old,
            after,
            own: now,
            down,
        }))
    }

    /// The strokes of a text that somebody has changed without typing. Each takes the place of an old one.
    pub(super) fn anew(&mut self, t: &mut Typing, r: &mut TileRenderer) -> Vec<Drawn> {
        let Some(first) = t.old.first() else {
            return Vec::new();
        };
        let layer = first.stroke().extra().layer;
        let laid = t.laid(r.place(), layer, false);
        let more = laid.len().saturating_sub(t.old.len());
        let mut keys = r.keys_at_end(more, self.doc.rank(layer), true).into_iter();
        let said = t.blocks[0].said(r.place(), HashSet::new()).as_in(&t.old);
        let more = (0..more).map(|_| (keys.next().unwrap_or(0), self.doc.new_id()));
        let names = t.old.iter().map(|d| (d.key, d.id())).chain(more);
        let laid = laid.into_iter().map(|(_, s, p)| (s, p));
        named(laid, names, &said)
    }

    /// How the strokes of the text that is being bent are made anew, for another thread, and their keys.
    pub(super) fn bent_beside(
        &self,
        r: &TileRenderer,
    ) -> Option<(Vec<u64>, impl FnOnce() -> Vec<Drawn> + Send + 'static)> {
        let t = self.typing.as_ref().filter(|t| t.is_changed())?;
        self.bending.as_ref().filter(|b| b.has_moved())?;
        let layer = t.old.first()?.stroke().extra().layer;
        let names: Vec<(u64, Id)> = t.old.iter().map(|d| (d.key, d.id())).collect();
        let keys = names.iter().map(|n| n.0).collect();
        let (block, here, group) = (t.blocks[0].clone(), r.place().clone(), t.group);
        let first = t.old[..1].to_vec();
        let work = move || {
            let laid = block.strokes(&here, group, layer);
            let said = block.said(&here, HashSet::new()).as_in(&first);
            named(laid.into_iter(), names.into_iter(), &said)
        };
        Some((keys, work))
    }

    /// The text that is being bent as it is now, for the others. None: nobody bends any, or not yet.
    pub(super) fn being_bent(&self, r: &TileRenderer) -> Option<Vec<Drawn>> {
        let b = self.bending.as_ref().filter(|b| b.is_apart())?;
        let t = self.typing.as_ref().filter(|_| b.has_moved())?;
        let layer = t.old.first()?.stroke().extra().layer;
        let laid = t.blocks[0].strokes(r.place(), t.group, layer);
        if laid.len() != t.old.len() {
            return None;
        }
        let said = t.blocks[0].said(r.place(), HashSet::new()).as_in(&t.old);
        let names = t.old.iter().map(|d| (d.key, d.id()));
        Some(named(laid.into_iter(), names, &said))
    }

    /// The cards that this one has grown into, or that would be pushed into by those: their strokes, and how far
    /// down they have to go. Only those below it, and what lay on each other before stays like that.
    fn pushed_down(&self, t: &Typing, r: &mut TileRenderer) -> Vec<(Vec<Drawn>, f64)> {
        let Some(c) = t
            .card
            .as_ref()
            .filter(|c| c.form.unit[1].abs() < 1e-3 * c.form.unit[0])
        else {
            return Vec::new();
        };
        let (pt, [x, y]) = (c.form.pt(), c.form.corner);
        let high = |s: Sizes| s.size[1];
        let before = match t.was.0.split_once('\n').unwrap_or((&t.was.0, "")) {
            _ if t.old.is_empty() => 2.0 * ROOM + LARGE,
            (title, text) => {
                let image = c.image.as_ref().map(|i| &*i.1);
                high(Sizes::new([title, text], &c.card.source, image, [false; 2]))
            }
        };
        let now = high(t.sizes(c, [false; 2]));
        if t.is_empty() || now <= before {
            return Vec::new();
        }
        let mut others: Vec<(Id, [f64; 4])> = Vec::new();
        for d in r.document() {
            let e = d.stroke().extra();
            if e.card.is_some() && !e.locked && e.group.is_some() && e.group != t.group {
                others.extend(r.bounds(&[d.key]).map(|b| (e.group, b)));
            }
        }
        others.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        // Left and right edge, where it ended, and where it ends now.
        let mut pushing = vec![[x, x + WIDE * pt, y + before * pt, y + now * pt]];
        let mut down = Vec::new();
        let mut gone = HashSet::new();
        for (group, b) in others {
            let hit = |p: &&[f64; 4]| b[0] < p[1] && b[2] > p[0] && b[1] >= p[2] && b[1] < p[3];
            let far = pushing.iter().filter(hit).map(|p| {
                let room = (b[1] - p[2]).min(APART * 3.0 * pt);
                p[3] + room - b[1]
            });
            let Some(by) = far.reduce(f64::max) else {
                continue;
            };
            // Several cards can be one group.
            if !gone.insert(group) {
                continue;
            }
            pushing.push([b[0], b[2], b[3], b[3] + by]);
            let all = self.of_group(group, r).into_iter().map(|a| a.0).collect();
            down.push((all, by));
        }
        down
    }

    pub(super) fn is_question(&self, group: Id) -> bool {
        let typed = self.typed.get(&group);
        typed.is_some_and(|t| t.question.is_some())
    }

    /// Remembers what the person has typed, for those who are named in it.
    fn said(&mut self, t: &Typing, after: &[Drawn]) {
        // What came from elsewhere may name somebody as well, and nobody here has said that.
        let foreign = t.was.0.contains('@');
        let old = self.typed.remove(&t.group);
        let own = old.is_some() || !foreign;
        self.says += 1;
        // What tells that it is still there comes first.
        let words = |d: &&Drawn| d.stroke().extra().text.is_some();
        let first = after.iter().find(words);
        let Some(first) = first.filter(|_| own && !self.pasting) else {
            return;
        };
        let mut ids = vec![first.id()];
        ids.extend(after.iter().map(Drawn::id).filter(|i| *i != first.id()));
        let begins = first.stroke().extra().text.as_ref();
        let typed = Typed {
            ids,
            begins: begins.map_or_else(String::new, |t| t.content.to_string()),
            text: t.text.trim_end().into(),
            // A card that somebody else has written is more than what was said on it.
            stays: t.card.as_ref().is_some_and(|c| !c.card.author.is_empty()),
            question: t.question.then(|| Asked::new(&t.blocks[0], self.sends)),
            by: self.number(),
            turn: old.filter(Typed::is_told).map_or(0, |t| t.turn + 1),
        };
        self.typed.insert(t.group, typed);
    }

    /// Ends this card and begins another one below it, or below what lies there.
    pub(super) fn next_card(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some(t) = &self.typing else {
            return Ok(());
        };
        let Some(c) = t.card.as_ref().filter(|_| !t.is_empty()) else {
            return Ok(());
        };
        let form = c.form;
        self.end_typing(r)?;
        // With room for a title and a line.
        let high = 2.0 * ROOM + LARGE + 2.0 * SMALL;
        let corners = |y: f64| {
            let all = [[0.0, y], [WIDE, y], [0.0, y + high], [WIDE, y + high]];
            all.map(|[x, y]| form.at(x, y))
        };
        let around = |y: f64| {
            let c = corners(y);
            let edge = |i: usize, f: fn(f64, f64) -> f64| c.iter().map(|p| p[i]).reduce(f);
            let least = [0, 1].map(|i| edge(i, f64::min).expect("four"));
            let most = [0, 1].map(|i| edge(i, f64::max).expect("four"));
            [least[0], least[1], most[0], most[1]]
        };
        let steps = (1..400).map(|i| f64::from(i) * APART / 2.0);
        let mut free = steps.filter(|&y| {
            let [x0, y0, x1, y1] = around(y);
            let room = 0.4 * APART * form.pt();
            r.look(&[x0, y0 - room, x1, y1 + room]).is_empty()
        });
        let y = free.next().unwrap_or(high);
        let form = Form {
            corner: form.at(0.0, y),
            unit: form.unit,
        };
        // Whoever writes sees it.
        let b = around(y);
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let room = 90.0 * self.pt();
        let below = (b[3] + room - to[1]).max(0.0);
        let above = (b[1] - room - from[1] - below).min(0.0);
        self.cam.center[1] += below + above;
        let t = self.new_card(form);
        self.typing = Some(t);
        self.look.tool = Tool::Card;
        self.lay(true, r)
    }

    /// Makes a card of each text that is chosen, as large as its letters are.
    pub(super) fn into_cards(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let chosen = self.select.keys.iter().filter_map(|&k| r.drawn(k));
        let mut groups: Vec<Id> = Vec::new();
        for d in chosen {
            let e = d.stroke().extra();
            if e.text.is_some() && e.group.is_some() && !groups.contains(&e.group) {
                groups.push(e.group);
            }
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for g in groups {
            let all = self.of_group(g, r);
            // The word on an arrow is none, and in a card there is no other one.
            let other = |(d, _): &(Drawn, Map)| {
                let e = d.stroke().extra();
                e.card.is_some() || e.arrow.is_some() || e.locked
            };
            let texts = texts_of(&all);
            let Some(first) = texts.first().filter(|_| !all.iter().any(other)) else {
                continue;
            };
            let old: Vec<Drawn> = all
                .iter()
                .filter(|(d, _)| d.stroke().extra().text.is_some())
                .map(|a| a.0.clone())
                .collect();
            let unit = first.2.map(|v| v / LARGE);
            let up = Form {
                corner: first.1,
                unit,
            };
            let corner = up.at(-ROOM, -ROOM - 0.82 * LARGE);
            let mut t = self.new_card(Form { corner, unit });
            let mut content = texts.iter().map(|t| t.0.content.trim().to_string());
            t.text = content.next().unwrap_or_default();
            content.for_each(|c| t.text = format!("{}\n{c}", t.text));
            t.inks_of(&texts, &all);
            t.group = g;
            let layer = old[0].stroke().extra().layer;
            let new = t.laid(r.place(), layer, false);
            let keys = r.keys_at_end(after.len() + new.len(), self.doc.rank(layer), true);
            for ((part, mut stroke, place), key) in
                new.into_iter().zip(keys.into_iter().skip(after.len()))
            {
                if stroke.id.is_none() {
                    stroke.id = self.doc.new_id();
                }
                let text = t.blocks.iter().find(|b| b.part == part);
                if let Some(b) = text {
                    stroke.set_extra(|e| e.text = Some(b.as_text()));
                }
                after.push(Drawn::new(place, stroke).with_key(key));
            }
            before.extend(old);
        }
        if before.is_empty() {
            return Ok(());
        }
        let keys = super::keys_of(&after);
        let mut step = Step::default();
        self.put(&mut step, before, after, r)?;
        self.pull_along(self.doc.me, &mut step, r)?;
        self.note(step, r);
        self.select.set(keys, r);
        Ok(())
    }

    /// The caret, or what is marked: its area, and a line below it.
    pub(super) fn caret(&self) -> (Vec<Face>, Vec<Lines>) {
        let Some(t) = &self.typing else {
            return (Vec::new(), Vec::new());
        };
        let [a, b] = t.marks;
        let ([red, green, blue, _], view) = (select::COLOR, self.seen_box());
        let (mut runs, mut faces) = (Vec::new(), Vec::new());
        if a == b {
            runs.push(t.caret_at(b).to_vec());
        }
        let (first, last) = (a.min(b), a.max(b));
        for on in t.typed().filter(|_| a != b) {
            let end = on.start + on.text.len();
            let (from, to) = (first.max(on.start), last.min(end));
            if from >= to {
                continue;
            }
            let bent = on.bent();
            for ([x0, x1], y) in on.layout.marked(from - on.start, to - on.start) {
                let n = bent.as_ref().map_or(1, |_| 1 + ((x1 - x0) * 3.0) as usize);
                let run = |down: f64| -> Vec<P> {
                    let at = |i: usize| {
                        let p = [x0 + (x1 - x0) * i as f64 / n as f64, y + down];
                        on.put(bent.as_ref().map_or(p, |b| b.at(p)))
                    };
                    (0..=n).map(at).collect()
                };
                let (top, low) = (run(-0.86), run(0.26));
                let pieces = top.windows(2).zip(low.windows(2));
                let seen = pieces.filter(|(a, b)| {
                    let all = [a[0], a[1], b[0], b[1]];
                    let within = |i: usize| {
                        all.iter().any(|p| p[i] > view[i]) && all.iter().any(|p| p[i] < view[i + 2])
                    };
                    let high = (a[0][0] - b[0][0]).hypot(a[0][1] - b[0][1]);
                    within(0) && within(1) && high > 2.0 * self.pt()
                });
                faces.extend(seen.map(|(a, b)| Face {
                    corners: [a[0], a[1], b[1], b[0]],
                    color: [red, green, blue, 48],
                }));
                runs.push(low);
            }
        }
        // The line says it as well, and each area takes its time.
        if faces.len() > MOST_FACES {
            faces.clear();
        }
        let mut out = vec![Lines {
            runs,
            width: 1.6 * self.pt(),
            color: select::COLOR,
        }];
        if let Some(ends) = self.mark_ends() {
            let dot = |p: P| select::dots(&[self.world(p)], self.pt());
            out.extend(ends.into_iter().flat_map(dot));
        }
        (faces, out)
    }

    /// Where the field for typing has to be, so that the system's help appears there. Points.
    pub fn caret_pt(&self) -> Option<P> {
        let t = self.typing.as_ref()?;
        let on = t.block(t.marks[1]);
        let at = on.place(on.layout.caret(t.marks[1] - on.start.min(t.marks[1])));
        Some([0, 1].map(|i| {
            ((at[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0) / self.scale
        }))
    }

    /// The box around all that is typed, or around its card: its upper left and lower right corner, in points of the
    /// window.
    pub fn typed_pt(&self) -> Option<[P; 2]> {
        let t = self.typing.as_ref()?;
        let corners = match &t.card {
            Some(c) => {
                let [w, h] = t.sizes(c, [true, t.text.contains('\n')]).size;
                [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]]
                    .map(|[x, y]| c.form.at(x, y))
                    .to_vec()
            }
            None => t.blocks[0].edge(),
        };
        let pt = corners.iter().map(|p| {
            [0, 1].map(|i| {
                ((p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0) / self.scale
            })
        });
        let pt: Vec<P> = pt.collect();
        let ends = |f: fn(f64, f64) -> f64| {
            [0, 1].map(|i| pt.iter().map(|p| p[i]).reduce(f).expect("four corners"))
        };
        Some([ends(f64::min), ends(f64::max)])
    }

    /// Moves the caret to the pointer, or takes an end of what is marked. Twice marks a word, and three times all up to the next
    /// line. False: that is not in what is typed.
    pub(super) fn point_caret(&mut self, at: Instant) -> bool {
        let p = self.world(self.pointer);
        let again = self.taps_near(at, 8.0);
        let by_finger = self.mark_ends();
        let own = matches!(self.look.tool, Tool::Text | Tool::Card | Tool::Ask);
        let Some(t) = self.typing.as_mut().filter(|_| own) else {
            return false;
        };
        let px = self.pointer;
        let held = by_finger.and_then(|ends| {
            let far = |i: &usize| (ends[*i][0] - px[0]).hypot(ends[*i][1] - px[1]);
            let near = (0..2).min_by(|a, b| far(a).total_cmp(&far(b)))?;
            (far(&near) < GRIP_PT * self.scale).then_some(near)
        });
        if let Some(i) = held {
            // The other one stays.
            let [a, b] = t.marks;
            let other = [a.max(b), a.min(b)][i];
            self.taps = 1;
            self.marking = Some([other; 2]);
            return true;
        }
        if !t.holds(p) {
            return false;
        }
        self.taps = if again { self.taps % 3 + 1 } else { 1 };
        self.last_tap = Some((at, px));
        let at = t.byte_at(p);
        let whole = match self.select.also {
            Also::Add => [t.marks[0], at],
            _ => t.unit(at, self.taps),
        };
        self.marking = Some(match self.select.also {
            Also::Add => [t.marks[0]; 2],
            _ => whole,
        });
        self.mark_text(whole);
        true
    }

    /// The pointer moves while it marks.
    pub(super) fn mark_on(&mut self) {
        let p = self.world(self.pointer);
        let (Some([from, to]), Some(t)) = (self.marking, &self.typing) else {
            return;
        };
        let [a, b] = t.unit(t.byte_at(p), self.taps);
        let new = if a < from { [to, a] } else { [from, b.max(to)] };
        if new != t.marks {
            self.mark_text(new);
        }
    }

    fn mark_text(&mut self, marks: [usize; 2]) {
        let Some(t) = &mut self.typing else { return };
        t.marks = marks;
        self.opened = Some((t.text.clone(), marks));
        self.point_shared();
    }

    /// Where a finger finds the first and the last end of what is marked, in pixels. None: nothing is, or there is a mouse.
    pub fn mark_ends(&self) -> Option<[P; 2]> {
        let t = self.typing.as_ref()?;
        let [a, b] = t.marks;
        let shows = self.steady > super::STILL_PT && a != b;
        shows.then(|| [a.min(b), a.max(b)].map(|i| self.pixel(t.caret_at(i)[0])))
    }

    /// Another color or size for what is typed, and for what will be.
    pub(super) fn restyle(&mut self, e: Input, r: &mut TileRenderer) -> anyhow::Result<()> {
        // All questions look the same.
        if self.typing.as_ref().is_some_and(|t| t.question) {
            return Ok(());
        }
        let on_card = self.typing.as_ref().is_some_and(Typing::is_card);
        let meant = match e {
            Input::Color(i) => Some(COLORS[usize::from(i).min(COLORS.len() - 1)]),
            Input::Ink(c) => {
                let [red, green, blue, _] = c.to_be_bytes();
                Some([red, green, blue, 255])
            }
            _ => None,
        };
        let marked = self.typing.as_mut().filter(|t| t.marks[0] != t.marks[1]);
        if let (Some(color), Some(t)) = (meant, marked) {
            // Only this part, and the pen stays as it is.
            let marks = t.marks;
            t.paint(marks, color);
            self.tell_paint(marks, color);
            return self.lay(true, r);
        }
        let pen = &mut self.settings.pens[if on_card { CARDS } else { LETTERS }];
        let was = pen.width;
        match e {
            Input::Color(_) | Input::Ink(_) => pen.color = meant.unwrap_or(pen.color),
            Input::Width(up) if !on_card => {
                let i = was as i32 + if up { 1 } else { -1 };
                pen.width = i.clamp(0, LETTERS_PT.len() as i32 - 1) as usize;
            }
            Input::Size(i) if !on_card => pen.width = usize::from(i).min(LETTERS_PT.len() - 1),
            _ => return Ok(()),
        }
        let (color, by) = (pen.color, LETTERS_PT[pen.width] / LETTERS_PT[was]);
        let Some(t) = &mut self.typing else {
            return Ok(());
        };
        // Larger letters keep their colors.
        let color = if meant.is_none() { t.style().1 } else { color };
        t.restyle(color, by);
        self.tell_style(color, by);
        self.lay(true, r)
    }
}
