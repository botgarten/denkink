//! Somebody else in the session lets a program think along for all, and what it says is seen here, too: one thought,
//! which one can agree with or not. There is no program for that on a phone, and no shelf.

use crate::bar::CELL;
use crate::desk::say;
use crate::{Shared, State};
use backend_capsule::TileRenderer;
use denkink_core::board::Board;
use denkink_core::brand::{PENS, color};
use denkink_core::icons;
use denkink_core::settings::By;
use denkink_core::skin::Skin;
use denkink_core::soft::ease;
use denkink_core::thinking::{self, Answer, Wish};
use rune::tok::type_;
use rune::{El, Tx, col, el, icon, row, text};
use std::time::{Duration, Instant};

/// Of a thought, points.
const SIZE: [f32; 2] = [330.0, 2.0 * CELL];
const SKETCH: f32 = 68.0;
const POINT: f32 = 10.0;
/// The buttons take a place of their own at the right.
const WORDS: f32 = SIZE[0] - CELL;
/// It draws itself in this time, in seconds.
const DRAWS: f64 = 0.7;
/// What moves is shown so often.
pub const BEAT: Duration = Duration::from_millis(50);

pub struct Visit {
    number: u64,
    name: String,
    /// As it was told, and what that means.
    told: Vec<u8>,
    state: thinking::State,
    since: Instant,
    /// A thought that one has answered, or does not want to see here any more.
    hidden: String,
    /// Where the thought is, and where something is being done. Points.
    at: Option<[f32; 2]>,
    busy: Option<[f32; 4]>,
}

impl Visit {
    /// What is said, and not answered yet.
    fn question(&self) -> Option<&str> {
        let (t, _) = self.state.thought.as_ref()?;
        Some(&t.question[..]).filter(|q| *q != self.hidden)
    }

    /// Something of it is moving.
    pub fn moves(&self, calm: bool) -> bool {
        let new = self.question().is_some() && self.since.elapsed().as_secs_f64() < DRAWS + 0.1;
        !calm && (new || self.busy.is_some())
    }
}

/// Once in each picture.
pub fn step(l: &mut Shared, b: &Board, r: &TileRenderer) {
    let answers = l.session.as_mut().map(|s| s.answers()).unwrap_or_default();
    for a in answers.iter().filter_map(|a| Answer::decode(a).ok()) {
        if let Answer::Say(words) | Answer::Back(_, words) = a {
            say(l, words);
        }
    }
    look_around(l);
    let Some(v) = &mut l.thinks else { return };
    let pt = |spot| {
        let (px, large) = b.look_beside(spot, r);
        (px.map(|v| (v / b.scale) as f32), large as f32)
    };
    let at = v.state.thought.as_ref().map(|(_, spot)| pt(spot).0);
    let busy = v.state.spot.as_ref().map(|(spot, size)| {
        let ([x, y], large) = pt(spot);
        [x, y, size[0] * large, size[1] * large]
    });
    if (at, busy) != (v.at, v.busy) {
        (v.at, v.busy) = (at, busy);
        l.wake();
    }
}

fn look_around(l: &mut Shared) {
    let there = l.session.as_ref().and_then(|s| s.thinker());
    let Some(t) = there else {
        if let Some(v) = l.thinks.take() {
            if l.session.as_ref().is_some_and(|s| s.is_ready()) {
                say(l, format!("Nobody thinks along at {} any more.", v.name));
            }
            l.wake();
        }
        return;
    };
    let known = l.thinks.as_ref().filter(|v| v.number == t.number);
    if known.is_some_and(|v| v.told == t.state) {
        return;
    }
    let Ok(state) = thinking::State::decode(t.state) else {
        return;
    };
    let question = |s: &thinking::State| s.thought.as_ref().map(|t| t.0.question.clone());
    let since = known.filter(|v| question(&v.state) == question(&state));
    let new = Visit {
        number: t.number,
        name: t.name.into(),
        told: t.state.to_vec(),
        since: since.map_or_else(Instant::now, |v| v.since),
        hidden: known.map_or(String::new(), |v| v.hidden.clone()),
        at: known.and_then(|v| v.at),
        busy: known.and_then(|v| v.busy),
        state,
    };
    let hears = known.is_none().then(|| hello(new.state.by, &new.name));
    l.thinks = Some(new);
    // Whoever is in the drawing knows who gets to see it.
    hears.into_iter().for_each(|words| say(l, words));
    l.wake();
}

fn hello(by: By, name: &str) -> String {
    let by = by.name();
    format!(
        "{by} of {name} thinks along for all. It gets pictures of this drawing, and searches the web if somebody asks."
    )
}

/// The answer to what is said. It is gone here at once.
fn answers(s: &mut State, agrees: bool) {
    let mut l = s.link.borrow_mut();
    let Some(v) = &mut l.thinks else { return };
    let Some(question) = v.question().map(String::from) else {
        return;
    };
    v.hidden.clone_from(&question);
    if let Some(n) = l.session.as_ref().filter(|_| agrees) {
        n.wish(&Wish::Keep(question).encode());
    }
    l.wake();
}

/// Between these two corners. What is said is always at the lower edge, where the thumb is and where it covers little. A
/// point shows what it is about, if that can be seen.
pub fn view(l: &Shared, [from, to]: [[f32; 2]; 2], skin: Skin) -> Vec<El> {
    let Some(v) = &l.thinks else {
        return Vec::new();
    };
    let pink = color(PENS[1]);
    let mut all = Vec::new();
    if let Some([x, y, w, h]) = v.busy {
        let does = v.state.does.as_deref();
        let [mut x, mut y] = [x + w + 10.0, y + h / 2.0 - 3.0];
        if does.is_some() {
            // All of it can be read.
            let far = (to[0] - thinking::DOES).max(from[0]);
            (x, y) = (x.clamp(from[0], far), y - 10.0);
        }
        if x > from[0] && x < to[0] && y > from[1] && y < to[1] {
            let t = v.since.elapsed().as_secs_f64();
            let dots = thinking::waiting(t, does, pink, l.calm, skin);
            all.push(el().key("thinks").absolute(x, y).inert().child(dots));
        }
    }
    let (Some(at), Some((t, _)), Some(_)) = (v.at, &v.state.thought, v.question()) else {
        return all;
    };
    let wide = SIZE[0].min(to[0] - from[0]);
    if to[1] - from[1] < SIZE[1] {
        return all;
    }
    let size = [wide, SIZE[1]];
    let [x, y] = [(from[0] + to[0] - wide) / 2.0, to[1] - size[1]];
    let seen = |i: usize| at[i] > from[i] && at[i] < [to[0], y][i];
    if seen(0) && seen(1) {
        let point = el().size(POINT, POINT).radius(POINT / 2.0).fill(pink);
        let [x, y] = at.map(|v| v - POINT / 2.0);
        all.push(el().key("about").absolute(x, y).inert().child(point));
    }
    let words = text(t.question.clone())
        .font(type_::BODY)
        .color(pink)
        .max_lines(4);
    let mut inside = row()
        .absolute(0.0, 0.0)
        .size(wide - SIZE[0] + WORDS, SIZE[1])
        .items_center()
        .gap(8.0)
        .px(10.0)
        .inert();
    if !t.drawing.is_empty() {
        let there = v.since.elapsed().as_secs_f64() / DRAWS;
        let there = if l.calm { 1.0 } else { ease(there) };
        let shown = thinking::part(&t.drawing, [0.0, there]);
        inside = inside.child(thinking::sketch(&shown, [SKETCH, SKETCH], pink, 2.0));
    }
    let button = |key: &'static str, name: &'static str, sign, y: f32, agrees: bool| {
        el().key(key)
            .role("button")
            .label(name)
            .absolute(wide - CELL, y)
            .size(CELL, CELL)
            .center()
            .on_press(move |s: &mut State, _: &mut Tx| answers(s, agrees))
            .child(icon(sign, 20.0).color(skin.ink()))
    };
    let keep = "Good point. What could be done?";
    all.push(
        el().key("thought")
            .label(t.question.clone())
            .absolute(x, y)
            .size(size[0], size[1])
            .radius(18.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .shadow(4.0, 18.0, skin.shade())
            // A finger beside a button does not draw below it.
            .hit()
            .child(inside.child(col().grow(1.0).min_w(0.0).child(words)))
            .child(button("thought-close", "No", &icons::CLOSE, 0.0, false))
            .child(button("thought-keep", keep, &icons::DONE, CELL, true)),
    );
    all
}
