//! What is seen of others over the canvas, the same everywhere: where they point, what shines because it is new, the
//! table of agents and what was said to them, and names after an @.

use crate::board::cowriting::Caret;
use crate::board::{
    FOOT, Grip, HEAD, Question, SIDE, Scene, Tag, Way, Word, handles, is_told, says,
};
use crate::brand::{BLUE, PENS, clear, color};
use crate::busy;
use crate::face::View;
use crate::icons;
use crate::skin::Skin;
use bench_core::Id;
use rune::tok::type_;
use rune::{
    Color, Cursor, El, Icon, TextEdit, VectorScene, VectorShape, canvas_vector, el, icon, row, text,
};

type Rect = [f32; 4];

/// Around something new.
const ROOM: f32 = 6.0;
/// Of the button that takes away what was said, below the text.
const CLOSE: f32 = 18.0;
const NAMES: usize = 9;

pub fn close_area(w: &Word) -> Rect {
    [w.at[0] - 3.0, w.at[1] + 3.0, CLOSE, CLOSE]
}

/// The same for a question: in the upper right corner of its box.
pub fn end_area(q: &Question) -> Rect {
    let [x, y, w, _] = q.area;
    [x + w - CLOSE - 9.0, y + 9.0, CLOSE, CLOSE]
}

/// Of the button beside the name of a table of somebody else.
pub fn sign_of(way: Way) -> Option<(&'static Icon, &'static str)> {
    Some(match way {
        Way::Here => return None,
        Way::Left => (&icons::BEFORE, "to the left"),
        Way::Right => (&icons::NEXT, "to the right"),
        Way::Up => (&icons::UP, "above"),
        Way::Down => (&icons::DOWN, "below"),
        Way::In => (&icons::DEEPER, "deep inside of what you see"),
        Way::Out => (&icons::FARTHER, "far around what you see"),
    })
}

pub fn pen(i: usize, skin: Skin) -> Color {
    let c = PENS[i];
    // A little lighter on dark paper, so that white letters can still be read on it.
    skin.between(color(c), color(c.map(|v| v + (255 - v) / 8)))
}

/// Pointers and what shines, in the colors of who made it. Presses go through them. `keys`: whoever types has the keys
/// that a question names. `close`: takes away what was said to agents.
pub fn on_paper<S: 'static>(
    scene: &Scene,
    grip: Option<Grip>,
    keys: bool,
    close: fn(&S, Id),
    skin: Skin,
) -> Vec<El> {
    let shine = |([x, y, w, h], c, left): &(Rect, usize, f32)| {
        el().absolute(x - ROOM, y - ROOM)
            .size(w + 2.0 * ROOM, h + 2.0 * ROOM)
            .radius(9.0)
            .border(1.5, pen(*c, skin))
            .fill(clear(PENS[*c], 0.05))
            .opacity(*left)
            .inert()
    };
    let shines = scene.shines.iter().map(shine);
    let table = scene.table.map(|area| table(area, scene, grip, skin));
    let words = scene.words.iter().map(|w| {
        let color = if w.heard { skin.pale() } else { skin.accent() };
        let words = text(w.text.clone())
            .font(type_::LABEL)
            .color(color)
            .max_lines(1);
        row()
            .absolute(w.at[0] + CLOSE + 2.0, w.at[1] + 1.0)
            .h(busy::WIDE)
            .gap(7.0)
            .items_center()
            .inert()
            .child(words)
            .children(w.works.then(|| busy::dots(skin.accent())))
    });
    let own = scene.words.iter().map(|w| (close_area(w), w.group));
    let asked = scene.questions.iter().map(|q| (end_area(q), q.group));
    let crosses = own.chain(asked).map(|([x, y, width, height], group)| {
        el().key(format!("close-{group}"))
            .role("button")
            .label("Close")
            .help("Take this away")
            .absolute(x, y)
            .size(width, height)
            .center()
            .radius(CLOSE / 2.0)
            .hover(skin.quiet())
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .on_press(move |s: &mut S| close(s, group))
            .child(icon(&icons::CLOSE, 12.0).color(skin.pale()))
    });
    table
        .into_iter()
        .flatten()
        .chain(
            scene
                .questions
                .iter()
                .map(|q| question(q, scene, keys, skin)),
        )
        .chain(words)
        .chain(crosses)
        .chain(shines)
        .chain(scene.tags.iter().map(|t| tag(t, skin)))
        .chain(scene.carets.iter().flat_map(|c| caret(c, skin)))
        .collect()
}

/// The edge of the table with its handles, and its name with who sits there. `grip`: what of it the pointer is on. The
/// canvas takes the presses, see `Board::take_table`.
fn table(area: Rect, scene: &Scene, grip: Option<Grip>, skin: Skin) -> Vec<El> {
    let [x, y, w, h] = area;
    let line = el()
        .key("table")
        .absolute(x, y)
        .size(w, h)
        .radius(14.0)
        .border(1.5, clear(BLUE, if grip.is_some() { 0.7 } else { 0.35 }))
        .inert();
    let handle = |(g, [x, y, w, h]): (Grip, Rect)| {
        let on = grip == Some(g);
        let size = match g {
            Grip::Pull([0, _]) => [28.0, 6.0],
            Grip::Pull([_, 0]) => [6.0, 28.0],
            _ => [10.0, 10.0],
        };
        let [wide, high] = size;
        el().absolute(x + (w - wide) / 2.0, y + (h - high) / 2.0)
            .size(wide, high)
            .radius(5.0f32.min(wide / 2.0).min(high / 2.0))
            .fill(if on { skin.accent() } else { skin.fill() })
            .border(1.5, clear(BLUE, if on { 1.0 } else { 0.55 }))
            .inert()
    };
    let tab = scene.tab.as_ref().map(|t| {
        let ([x, y, w, h], on) = (t.area, grip == Some(Grip::Move));
        let color = if on { Color::WHITE } else { skin.accent() };
        let dot = |i: usize| {
            let (a, b) = ((i % 2) as f32 * 4.5, (i / 2) as f32 * 4.5);
            el().absolute(a, b).size(2.5, 2.5).radius(1.25).fill(color)
        };
        row()
            .key("table-name")
            .absolute(x, y)
            .size(w, h)
            .px(9.0)
            .gap(7.0)
            .items_center()
            .radius(h / 2.0)
            .fill(if on { skin.accent() } else { skin.fill() })
            .border(1.0, clear(BLUE, 0.35))
            .inert()
            .children((scene.has_table()).then(|| el().size(7.0, 11.5).children((0..6).map(dot))))
            .child(
                text(t.name.clone())
                    .font(type_::LABEL)
                    .color(color)
                    .max_lines(1)
                    .min_w(0.0)
                    .grow(1.0),
            )
    });
    // That of somebody else stays where it is.
    let handles = scene.has_table().then(|| handles(area));
    let handles = handles.into_iter().flatten().map(handle);
    std::iter::once(line).chain(handles).chain(tab).collect()
}

/// The box around a question to agents: whom it is for above the letters, and below what the keys do or who has heard
/// it. The letters themselves are on the canvas.
fn question(q: &Question, scene: &Scene, keys: bool, skin: Skin) -> El {
    let [x, y, w, h] = q.area;
    let small = |s: String, c: Color| text(s).font(type_::LABEL).color(c).max_lines(1);
    let name = |(name, c): &(String, usize)| {
        row()
            .h(20.0)
            .px(8.0)
            .items_center()
            .radius(6.0)
            .fill(pen(*c, skin))
            .child(small(name.clone(), Color::WHITE))
    };
    let agents = !scene.names.is_empty();
    let head = match () {
        () if !q.to.is_empty() => "Question to",
        () if q.typing && agents && keys => "Question to … ⇥",
        () => "Question",
    };
    let foot = match () {
        () if !q.typing => q.state.clone(),
        () if !agents && scene.has_table() => "Nobody to ask yet: + calls an agent".into(),
        () if !agents => "Nobody to ask yet".into(),
        () if !keys => "Choose who is to answer".into(),
        () => crate::skin::keys("⇥ ↑↓ agent    ↩ ask    ⇧↩ new line").into_owned(),
    };
    let waits = !q.typing && !q.heard;
    let color = if waits { skin.accent() } else { skin.pale() };
    let line = |y: f32, h: f32| {
        row()
            .absolute(SIDE, y)
            .size((w - 2.0 * SIDE).max(0.0), h)
            .items_center()
            .gap(5.0)
    };
    let tail = VectorShape::svg("M0 0H16L2 13Z").fill(rune::VectorFill::new(clear(BLUE, 0.5)));
    let tail = VectorScene::new(16.0, 13.0).shape(tail);
    el().key(format!("question-{}", q.group))
        .absolute(x, y)
        .size(w, h)
        .radius(16.0)
        .fill(clear(BLUE, 0.08))
        .border(
            if q.typing { 2.0 } else { 1.5 },
            clear(BLUE, if q.typing { 0.9 } else { 0.5 }),
        )
        .inert()
        .child(
            line(4.0, HEAD - 10.0)
                .pr(CLOSE)
                .child(small(head.into(), skin.accent()))
                .children(q.to.iter().map(name)),
        )
        .child(
            line(h - FOOT + 4.0, FOOT - 8.0)
                .gap(8.0)
                .child(small(foot, color))
                .children(q.works.then(|| busy::dots(skin.accent()))),
        )
        .child(
            canvas_vector(&tail, 0.0)
                .absolute(26.0, h - 1.0)
                .size(16.0, 13.0),
        )
}

/// Where somebody writes in the text that is being typed here, with their name above it.
fn caret(c: &Caret, skin: Skin) -> impl Iterator<Item = El> {
    const WIDE: f32 = 2.0;
    let color = pen(c.color, skin);
    let [low, top] = c.ends;
    let (x, y) = (low[0].min(top[0]), low[1].min(top[1]));
    let (w, h) = ((low[0] - top[0]).abs(), (low[1] - top[1]).abs());
    let line = el()
        .key(format!("caret-{}", c.name))
        .absolute(x - WIDE / 2.0, y)
        .size(w.max(WIDE), h.max(WIDE))
        .radius(WIDE / 2.0)
        .fill(color)
        .inert();
    let name = c.named.then(|| {
        row()
            .absolute(x - WIDE / 2.0, y - 19.0)
            .h(18.0)
            .px(6.0)
            .items_center()
            .radius(5.0)
            .fill(color)
            .inert()
            .child(
                text(c.name.clone())
                    .font(type_::LABEL)
                    .color(Color::WHITE)
                    .max_lines(1),
            )
    });
    std::iter::once(line).chain(name)
}

fn tag(t: &Tag, skin: Skin) -> El {
    const SIZE: f32 = 18.0;
    let c = pen(t.color, skin);
    let arrow = VectorShape::svg("M1.5 1.5L16 7.2L9.600 9.600L7.200 16Z");
    let edge = rune::VectorStroke::new(skin.fill(), 1.5);
    let scene =
        VectorScene::new(SIZE, SIZE).shape(arrow.fill(rune::VectorFill::new(c)).stroke(edge));
    // An agent has corners, a person is round.
    let round = if t.agent { 5.0 } else { 10.0 };
    let name = row()
        .absolute(13.0, 15.0)
        .h(20.0)
        .px(7.0)
        .items_center()
        .radius(round)
        .fill(c)
        .child(
            text(t.name.clone())
                .font(type_::LABEL)
                .color(Color::WHITE)
                .max_lines(1),
        );
    el().absolute(t.at[0] - 1.5, t.at[1] - 1.5)
        .size(SIZE, SIZE)
        .opacity(t.there)
        .inert()
        .child(canvas_vector(&scene, 0.0).size(SIZE, SIZE))
        .child(name)
}

/// The word after an @ that ends at the caret: where it begins, and what is there of it.
fn begun(edit: &TextEdit) -> Option<(usize, &str)> {
    if edit.anchor != edit.focus {
        return None;
    }
    let before = edit.text.get(..edit.focus)?;
    let (at, _) = before.char_indices().rev().find(|c| c.1 == '@')?;
    // An address is no name.
    let free = before[..at].chars().next_back();
    let free = free.is_none_or(|c| !c.is_alphanumeric());
    let word = &before[at + 1..];
    (free && !word.contains(char::is_whitespace)).then_some((at, word))
}

/// The names of agents at the table that begin like that. `once`: without those that are named already.
pub fn fitting(edit: &TextEdit, scene: &Scene, once: bool) -> Vec<String> {
    let Some((at, word)) = begun(edit) else {
        return Vec::new();
    };
    let mut all = scene.names.clone();
    if scene.table.is_none() || all.is_empty() {
        return Vec::new();
    }
    if once {
        let rest = format!("{} {}", &edit.text[..at], &edit.text[edit.focus..]);
        all.retain(|n| !is_told(&rest, std::slice::from_ref(n)));
    }
    if all.len() > 1 {
        all.push("all".into());
    }
    let word = word.to_lowercase();
    all.retain(|n| n.to_lowercase().starts_with(&word) && n.to_lowercase() != word);
    all.truncate(NAMES);
    all
}

/// Writes an @ at the caret, so that names can be chosen.
pub fn begin_name(edit: &mut TextEdit) {
    let (from, to) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let before = edit.text[..from].chars().next_back();
    let at = if before.is_none_or(char::is_whitespace) {
        "@"
    } else {
        " @"
    };
    edit.text.replace_range(from..to, at);
    (edit.anchor, edit.focus) = (from + at.len(), from + at.len());
}

/// Takes away the name that has begun at the caret.
pub fn drop_name(edit: &mut TextEdit) {
    if let Some((at, _)) = begun(edit) {
        edit.text.replace_range(at..edit.focus, "");
        (edit.anchor, edit.focus) = (at, at);
    }
}

/// Whether a text says something to an agent at the table, so that Return sends it.
pub fn is_said(text: &str, scene: &Scene) -> bool {
    scene.table.is_some() && says(text, &scene.names)
}

pub fn complete(edit: &mut TextEdit, name: &str) {
    let Some((at, _)) = begun(edit) else { return };
    let end = edit.focus;
    edit.text.replace_range(at..end, &format!("@{name} "));
    (edit.anchor, edit.focus) = (at + name.len() + 2, at + name.len() + 2);
}

/// A face, round and with an edge in the color of whoever it is.
pub fn face(e: El, view: &View, size: f32, color: Color) -> El {
    e.radius(size / 2.0)
        .native_surface(&view.on, rune::SurfaceFit::Fill)
        .child(
            el().absolute(0.0, 0.0)
                .size(size, size)
                .radius(size / 2.0)
                .border(2.0, color)
                .inert(),
        )
}

/// Around somebody who speaks, as wide as they are loud.
pub fn ring(level: u8, [w, h]: [f32; 2], radius: f32, color: Color) -> Option<El> {
    let out = 1.0 + f32::from(level);
    (level > 0).then(|| {
        el().absolute(-out, -out)
            .size(w + 2.0 * out, h + 2.0 * out)
            .radius(radius + out)
            .border(out.min(3.0), color)
            .inert()
    })
}
