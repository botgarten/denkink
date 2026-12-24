//! What is seen of others: who is there, where they point, what is new from them, and where something is new that
//! is not in view. None of it is in the way: only the seats and the signs at the edge take a press.

use crate::board::{Act, Scene, Seat, Sign, Tag, Way};
use crate::brand::{BLUE, PENS, clear, color};
use crate::controls::Rect;
use crate::panels::Skin;
use crate::{State, act, icons};
use rune::tok::type_;
use rune::{
    Color, Cursor, El, Icon, TextEdit, Transition, Tx, VectorScene, VectorShape, canvas_vector,
    col, el, icon, row, text,
};

/// In the upper right corner.
const SEAT: f32 = 28.0;
const APART: f32 = 6.0;
const EDGE: f32 = 16.0;
const TOP: f32 = 40.0;
/// Of so many, the others are left out.
const MOST: usize = 12;
const SIGN: [f32; 2] = [54.0, 26.0];
/// Around something new.
const ROOM: f32 = 6.0;

fn seat_area(window: [f32; 2], i: usize, count: usize) -> Rect {
    let from_right = (count.min(MOST) - i) as f32 * (SEAT + APART) - APART;
    [window[0] - EDGE - from_right, TOP, SEAT, SEAT]
}

/// At the edge that is nearest to it, or right there if it is only too small to be seen.
fn sign_area(window: [f32; 2], s: &Sign) -> Rect {
    let [w, h] = SIGN;
    // Not over the seats, and not over the bar.
    let (x, y) = (
        (s.at[0] - w / 2.0).clamp(EDGE, (window[0] - EDGE - w).max(EDGE)),
        (s.at[1] - h / 2.0).clamp(84.0, (window[1] - 110.0).max(84.0)),
    );
    let (right, bottom) = (window[0] - EDGE - w, window[1] - 102.0);
    let [x, y] = match s.way {
        Way::Left => [EDGE, y],
        Way::Right => [right, y],
        Way::Up => [x.min(window[0] * 0.6), TOP],
        Way::Down => [x, bottom],
        Way::In | Way::Here => [x, y],
        Way::Out => [EDGE, window[1] - EDGE - h],
    };
    [x.round(), y.round(), w, h]
}

/// All that takes a press.
pub fn areas(scene: &Scene, window: [f32; 2]) -> Vec<Rect> {
    let count = scene.seats.len();
    let seats = (0..count.min(MOST)).map(|i| seat_area(window, i, count));
    let signs = scene.signs.iter().map(|s| sign_area(window, s));
    let knock = scene.knocking.first().map(|_| knock_area(window));
    seats.chain(signs).chain(knock).collect()
}

/// Of the question whether somebody may sit down.
fn knock_area(window: [f32; 2]) -> Rect {
    let w = 372.0f32.min(window[0] - 2.0 * EDGE);
    [((window[0] - w) / 2.0).round(), TOP, w, 52.0]
}

fn sign_of(way: Way) -> Option<(&'static Icon, &'static str)> {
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

fn pen(i: usize, skin: Skin) -> Color {
    let c = PENS[i];
    // A little lighter on dark paper, so that white letters can still be read on it.
    skin.between(color(c), color(c.map(|v| v + (255 - v) / 8)))
}

/// Pointers and what shines, in the colors of who made it. Presses go through them.
pub fn on_paper(scene: &Scene, skin: Skin) -> Vec<El> {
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
    let table = scene.table.map(|area| table(area, scene, skin));
    let words = scene.words.iter().map(|w| {
        let color = if w.heard { skin.pale() } else { skin.accent() };
        text(w.text.clone())
            .font(type_::LABEL)
            .color(color)
            .max_lines(1)
            .absolute(w.at[0], w.at[1] + 5.0)
            .inert()
    });
    table
        .into_iter()
        .chain(words)
        .chain(shines)
        .chain(scene.tags.iter().map(|t| tag(t, skin)))
        .collect()
}

/// The edge of the table, and who sits there.
fn table([x, y, w, h]: Rect, scene: &Scene, skin: Skin) -> El {
    let names: Vec<&str> = scene
        .seats
        .iter()
        .filter(|s| s.agent)
        .map(|s| s.name.as_str())
        .collect();
    let name = if names.is_empty() {
        "Table, no agent here yet".to_string()
    } else {
        format!("Table with {}", names.join(", "))
    };
    el().key("table")
        .absolute(x, y)
        .size(w, h)
        .radius(14.0)
        .border(1.5, clear(BLUE, 0.35))
        .inert()
        .child(
            text(name)
                .font(type_::LABEL)
                .color(skin.accent())
                .max_lines(1)
                .absolute(12.0, -18.0),
        )
}

/// The question whether somebody may sit down.
fn knock(name: &str, area: Rect, skin: Skin) -> El {
    let answer = |key: &'static str, shown: &'static str, yes: bool| {
        let who = name.to_string();
        let e = el()
            .key(key)
            .role("button")
            .label(shown)
            .h(30.0)
            .px(12.0)
            .center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .on_press(move |s: &mut State| act(s, Act::LetIn(who.clone(), yes)));
        let style = text(shown).font(type_::BODY);
        if yes {
            e.fill(skin.accent()).child(style.color(Color::WHITE))
        } else {
            e.hover(skin.quiet()).child(style.color(skin.pale()))
        }
    };
    let question = format!("{name} wants to sit down");
    skin.surface("knock", area).child(
        row()
            .w_full()
            .h(40.0)
            .px(8.0)
            .gap(6.0)
            .items_center()
            .child(
                text(question)
                    .font(type_::BODY)
                    .color(skin.ink())
                    .max_lines(1)
                    .grow(1.0),
            )
            .child(answer("knock-no", "Not now", false))
            .child(answer("knock-yes", "Let in", true)),
    )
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

/// Who is there, and signs for what is new elsewhere.
pub fn at_the_edge(scene: &Scene, window: [f32; 2], skin: Skin) -> Vec<El> {
    let count = scene.seats.len();
    let seats = scene.seats.iter().take(MOST).enumerate();
    let seats = seats.map(|(i, s)| seat(s, seat_area(window, i, count), skin));
    let signs = scene.signs.iter().map(|s| sign(s, window, skin));
    let asks = scene.knocking.first();
    let asks = asks.map(|name| knock(name, knock_area(window), skin));
    seats.chain(signs).chain(asks).collect()
}

fn seat(s: &Seat, [x, y, w, h]: Rect, skin: Skin) -> El {
    let first: String = s
        .name
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    let away = s.way.and_then(sign_of);
    let kind = if s.agent { ", an agent" } else { "" };
    let help = match (s.way, away) {
        (None, _) => format!("{}{kind}", s.name),
        (_, None) => format!("{}{kind}, is here", s.name),
        (_, Some((_, place))) => format!("{}{kind}, is {place}", s.name),
    };
    let who = s.who;
    let mut e = el()
        .key(format!("seat-{who}"))
        .role("button")
        .label(help.clone())
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(if s.agent { 8.0 } else { SEAT / 2.0 })
        .fill(pen(s.color, skin))
        .shadow(1.0, 5.0, skin.shade())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State| act(s, Act::GoTo(who)))
        .child(
            text(first)
                .font(rune::TextStyle::new(13.0, 650.0))
                .color(Color::WHITE),
        );
    if let Some((i, _)) = away {
        e = e.child(
            el().absolute(w - 10.0, h - 10.0)
                .size(15.0, 15.0)
                .center()
                .radius(7.5)
                .fill(skin.fill())
                .border(1.0, skin.edge())
                .child(icon(i, 13.0).color(skin.ink())),
        );
    }
    e.transition(Transition::opacity())
}

fn sign(s: &Sign, window: [f32; 2], skin: Skin) -> El {
    let [x, y, w, h] = sign_area(window, s);
    let way = s.way;
    let (i, place) = sign_of(way).unwrap_or((&icons::DEEPER, "here"));
    let count = if s.count > 99 {
        "99+".into()
    } else {
        s.count.to_string()
    };
    let help = format!("{count} new, {place}");
    row()
        .key(format!("new-{way:?}"))
        .role("button")
        .label(help.clone())
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .items_center()
        .center()
        .gap(2.0)
        .radius(h / 2.0)
        .fill(skin.fill())
        .border(1.5, pen(s.color, skin))
        .shadow(2.0, 8.0, skin.shade())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State| act(s, Act::GoToNew(way)))
        .child(icon(i, 16.0).color(skin.ink()))
        .child(text(count).font(type_::LABEL).color(skin.ink()))
        .transition(Transition::opacity())
}

// --- Names after an @ ---

const NAME: [f32; 2] = [132.0, 28.0];
const NAMES: usize = 5;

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

/// The names of agents at the table that begin like that.
pub fn fitting(edit: &TextEdit, scene: &Scene) -> Vec<String> {
    let Some((_, word)) = begun(edit) else {
        return Vec::new();
    };
    let agents = scene.seats.iter().filter(|s| s.agent);
    let mut all: Vec<String> = agents.map(|s| s.name.clone()).collect();
    if scene.table.is_none() || all.is_empty() {
        return Vec::new();
    }
    if all.len() > 1 {
        all.push("all".into());
    }
    let word = word.to_lowercase();
    all.retain(|n| n.to_lowercase().starts_with(&word) && n.to_lowercase() != word);
    all.truncate(NAMES);
    all
}

pub fn complete(edit: &mut TextEdit, name: &str) {
    let Some((at, _)) = begun(edit) else { return };
    let end = edit.focus;
    edit.text.replace_range(at..end, &format!("@{name} "));
    (edit.anchor, edit.focus) = (at + name.len() + 2, at + name.len() + 2);
}

/// Below the caret, or above it if there is no room.
pub fn name_areas(count: usize, [x, y]: [f64; 2], window: [f32; 2]) -> Vec<Rect> {
    let [w, h] = NAME;
    let high = count as f32 * h + 8.0;
    let x = (x as f32).clamp(8.0, (window[0] - w - 8.0).max(8.0));
    let below = y as f32 + 14.0;
    let y = if below + high < window[1] - 90.0 {
        below
    } else {
        y as f32 - high - 34.0
    };
    let one = |i: usize| [x.round(), (y + 4.0 + i as f32 * h).round(), w, h];
    (0..count).map(one).collect()
}

pub fn names(all: &[String], caret: [f64; 2], window: [f32; 2], skin: Skin) -> Option<El> {
    let areas = name_areas(all.len(), caret, window);
    let [x, y, w, h] = *areas.first()?;
    let one = |(i, name): (usize, &String)| {
        let who = name.clone();
        let hint = if i == 0 { "Tab" } else { "" };
        let e = row()
            .key(format!("name-{name}"))
            .role("button")
            .label(name.clone())
            .size(w, h)
            .px(10.0)
            .items_center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(move |s: &mut State, tx: &mut Tx| crate::write_name(s, &who, tx))
            .child(
                text(name.clone())
                    .font(type_::BODY)
                    .color(skin.ink())
                    .max_lines(1)
                    .grow(1.0),
            )
            .child(text(hint).font(type_::LABEL).color(skin.pale()));
        if i == 0 { e.fill(skin.quiet()) } else { e }
    };
    Some(
        col()
            .key("names")
            .absolute(x - 4.0, y - 4.0)
            .size(w + 8.0, all.len() as f32 * h + 8.0)
            .padding(4.0)
            .radius(12.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .shadow(4.0, 18.0, skin.shade())
            .children(all.iter().enumerate().map(one)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_completed() {
        let seat = |name: &str, agent| Seat {
            who: 1,
            name: name.into(),
            color: 1,
            agent,
            way: None,
        };
        let scene = Scene {
            table: Some([0.0; 4]),
            seats: vec![
                seat("scout", true),
                seat("skeptic", true),
                seat("Mia", false),
            ],
            ..Scene::default()
        };
        let fits = |text: &str, at: usize| {
            let mut e = TextEdit::new(text);
            (e.anchor, e.focus) = (at, at);
            fitting(&e, &scene).join(" ")
        };
        assert_eq!(fits("@", 1), "scout skeptic all");
        assert_eq!(fits("Äh, @S und", 7), "scout skeptic");
        assert_eq!(fits("@sk", 3), "skeptic");
        for (text, at) in [
            ("@scout", 6),
            ("@scout such", 11),
            ("ich@s", 5),
            ("sk", 2),
            ("@x", 2),
        ] {
            assert_eq!(fits(text, at), "", "{text}");
        }
        let mut e = TextEdit::new("Äh, @sk mehr");
        (e.anchor, e.focus) = (8, 8);
        complete(&mut e, "skeptic");
        assert_eq!((&*e.text, e.focus), ("Äh, @skeptic  mehr", 14));
        for [x, y, w, h] in name_areas(3, [1270.0, 700.0], [1280.0, 800.0]) {
            assert!(x + w <= 1280.0 && y + h < 700.0);
        }
    }

    #[test]
    fn signs_stay_in_the_window_and_apart_from_the_seats() {
        for window in [[1280.0, 800.0], [500.0, 400.0]] {
            let far = [-1e6, 0.0, 300.0, 1e6];
            let all = Way::AWAY.into_iter();
            let all = all.flat_map(|w| far.iter().map(move |x| (w, *x)));
            for (way, x) in all.flat_map(|(w, x)| far.map(|y| (w, [x, y]))) {
                let s = Sign {
                    way,
                    count: 3,
                    color: 1,
                    at: x,
                };
                let [x, y, w, h] = sign_area(window, &s);
                assert!(x >= 0.0 && y >= 0.0, "{s:?}");
                assert!(x + w <= window[0] && y + h <= window[1], "{s:?}");
                for i in 0..4 {
                    let [a, b, c, d] = seat_area(window, i, 4);
                    let apart = x + w <= a || a + c <= x || y + h <= b || b + d <= y;
                    assert!(apart, "{s:?}");
                }
            }
        }
    }
}
