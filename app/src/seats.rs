//! What is seen of others: who is there, where they point, what is new from them, and where something is new that
//! is not in view. None of it is in the way: only the seats and the signs at the edge take a press.

use crate::board::{
    Act, FOOT, Grip, HEAD, Question, SIDE, Scene, Seat, Sign, Tag, Way, Word, handles, is_told,
    says, span, step,
};
use crate::brand::{BLUE, PENS, clear, color};
use crate::controls::{Calls, Controls, Naming, Open, PADDING, Rect, Seen};
use crate::crew::{Helper, Model, Models, Order, Role, Seen as Crew, State as Is};
use crate::face::View;
use crate::panels::Skin;
use crate::settings::By;
use crate::{State, act, icons};
use rune::tok::type_;
use rune::{
    Color, Cursor, El, Icon, ScrollSpec, TextEdit, Transition, Tx, VectorScene, VectorShape,
    canvas_vector, col, el, icon, row, text, text_input,
};

/// In the upper right corner.
const SEAT: f32 = 28.0;
const APART: f32 = 6.0;
pub const EDGE: f32 = 16.0;
const TOP: f32 = 40.0;
/// Where panels begin.
pub const BELOW: f32 = TOP + SEAT + 12.0;
/// Of somebody who can be seen, and once they were made large. Panels begin below the first.
pub const FACE: f32 = 44.0;
const LARGE: f32 = 200.0;
/// Of so many, the others are left out.
const MOST: usize = 12;
const SIGN: [f32; 2] = [54.0, 26.0];
/// Around something new.
const ROOM: f32 = 6.0;

/// Which buttons there are beside the seats, and who can be seen.
#[derive(Clone, Copy, Default)]
pub struct With {
    /// Agents can be called.
    able: bool,
    /// Drawings can be shared. That button is at the very right.
    shares: bool,
    /// Somebody is there to talk with. The microphone and the camera are beside that button.
    talks: bool,
    /// The camera here is on.
    shows: bool,
    /// Who can be seen, one bit for each seat, and which of them is large.
    faces: u16,
    large: Option<usize>,
}

impl With {
    /// `large`: whose face was made large.
    pub fn new(
        scene: &Scene,
        crew: &Crew,
        people: &crate::people::Seen,
        shares: bool,
        large: Option<u16>,
    ) -> Self {
        let voices = people.voices();
        let seats = scene.seats.iter().take(MOST).enumerate();
        let seen = seats.filter(|(_, s)| people.face_of(s.who).is_some());
        let mut with = Self {
            able: crew.able(),
            shares,
            talks: voices.is_some(),
            shows: voices.is_some_and(|v| v.face.is_some()),
            ..Self::default()
        };
        for (i, s) in seen {
            with.faces |= 1 << i;
            with.large = with.large.or((Some(s.who) == large).then_some(i));
        }
        with
    }

    fn sees(self, i: usize) -> bool {
        self.faces >> i & 1 == 1
    }
}

/// Where all of them are, on one line.
struct Places {
    people: Rect,
    mic: Rect,
    camera: Rect,
    seats: Vec<Rect>,
    /// Calls somebody to the table.
    more: Rect,
    /// Takes back what agents have done.
    back: Rect,
}

/// From right to left. Whatever is not there takes no room.
fn places(window: [f32; 2], count: usize, with: With) -> Places {
    let mut right = window[0] - EDGE;
    let mut put = |there: bool, face: bool| {
        let size = if face { FACE } else { SEAT };
        let area = [right - size, TOP + (SEAT - size) / 2.0, size, size];
        if there {
            right -= size + APART;
        }
        area
    };
    let people = put(with.shares, false);
    let mic = put(with.talks, false);
    let camera = put(with.talks, with.shows);
    let mut seats: Vec<Rect> = (0..count.min(MOST))
        .rev()
        .map(|i| put(true, with.sees(i)))
        .collect();
    seats.reverse();
    Places {
        people,
        mic,
        camera,
        seats,
        more: put(with.able, false),
        back: put(true, false),
    }
}

/// Of a face that was made large, below its seat.
fn large_area(window: [f32; 2], [x, _, w, _]: Rect) -> Rect {
    let right = (window[0] - EDGE - LARGE).max(EDGE);
    let x = (x + (w - LARGE) / 2.0).clamp(EDGE.min(right), right);
    [x.round(), BELOW, LARGE, LARGE]
}

/// Of the button below it, that leads to where they are.
fn show_area([x, y, w, h]: Rect) -> Rect {
    [x + (w - 72.0) / 2.0, y + h + 8.0, 72.0, SEAT]
}

/// At the edge that is nearest to it, or right there if it is only too small to be seen.
fn sign_area(window: [f32; 2], s: &Sign, with: With) -> Rect {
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
        // Left of the first few seats, and of the buttons beside them.
        Way::Up => {
            let faces = with.faces.count_ones() + u32::from(with.shows);
            let buttons = 6 + u32::from(with.talks);
            let seats = EDGE + buttons as f32 * (SEAT + APART) + faces as f32 * (FACE - SEAT);
            let free = (window[0] - seats - w).min(window[0] * 0.6);
            [x.min(free.max(EDGE)), TOP]
        }
        Way::Down => [x, bottom],
        Way::In | Way::Here => [x, y],
        Way::Out => [EDGE, window[1] - EDGE - h],
    };
    [x.round(), y.round(), w, h]
}

/// All that takes a press.
pub fn areas(scene: &Scene, with: With, asked: bool, window: [f32; 2]) -> Vec<Rect> {
    let all = places(window, scene.seats.len(), with);
    let more = (with.able && scene.has_table()).then_some(all.more);
    let large = with.large.map(|i| large_area(window, all.seats[i]));
    let large = large.into_iter().flat_map(|a| [a, show_area(a)]);
    let signs = scene.signs.iter().map(|s| sign_area(window, s, with));
    let asks = scene.knocking.first().is_some() || scene.loading.is_some() || asked;
    let knock = asks.then(|| knock_area(window));
    let close = scene.words.iter().map(close_area);
    let close = close.chain(scene.questions.iter().map(end_area));
    let back = takes_back(scene).then_some(all.back);
    let people = with.shares.then_some(all.people);
    let seats = all.seats.into_iter().chain(large);
    let edge = seats.chain(signs).chain(knock).chain(more).chain(back);
    let take = with.able.then(|| take_area(scene)).flatten();
    let own = with.talks.then_some([all.mic, all.camera]);
    let own = own.into_iter().flatten();
    let edge = edge.chain(people).chain(own).chain(take);
    edge.chain(close).collect()
}

/// Of the button that takes away what was said, below the text.
const CLOSE: f32 = 18.0;
fn close_area(w: &Word) -> Rect {
    [w.at[0] - 3.0, w.at[1] + 3.0, CLOSE, CLOSE]
}

/// The same for a question: in the upper right corner of its box.
fn end_area(q: &Question) -> Rect {
    let [x, y, w, _] = q.area;
    [x + w - CLOSE - 9.0, y + 9.0, CLOSE, CLOSE]
}

/// Of the button beside the name of a table of somebody else.
fn take_area(scene: &Scene) -> Option<Rect> {
    let t = scene.tab.as_ref().filter(|_| scene.from.is_some())?;
    let [x, y, w, h] = t.area;
    Some([x + w + 6.0, y, 78.0, h])
}

fn takes_back(scene: &Scene) -> bool {
    scene.has_table() && scene.can_take_back
}

/// Of a question.
fn knock_area(window: [f32; 2]) -> Rect {
    let w = 452.0f32.min(window[0] - 2.0 * EDGE);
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

/// Below the seats for a moment: why somebody has done nothing. Otherwise that looks as if it did not work.
pub fn said(s: &Seen, large: Option<u16>, skin: Skin) -> Vec<El> {
    let (scene, crew, window) = (s.others, s.crew, s.window);
    if !scene.knocking.is_empty() || scene.loading.is_some() {
        return Vec::new();
    }
    let large = large.is_some_and(|who| s.people.face_of(who).is_some());
    let top = BELOW + if large { LARGE + SEAT + 18.0 } else { 0.0 };
    let fresh = crew.helpers.iter().filter(|h| h.fresh);
    let one = |(i, h): (usize, &Helper)| {
        row()
            .absolute(window[0] - EDGE - CREW, top + i as f32 * 66.0)
            .size(CREW, 60.0)
            .padding(8.0)
            .radius(8.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .inert()
            .child(
                text(format!("{}: {}", h.name, h.said))
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(3)
                    .min_w(0.0)
                    .grow(1.0),
            )
    };
    fresh.enumerate().map(one).collect()
}

/// Pointers and what shines, in the colors of who made it. Presses go through them.
pub fn on_paper(scene: &Scene, grip: Option<Grip>, skin: Skin) -> Vec<El> {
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
        text(w.text.clone())
            .font(type_::LABEL)
            .color(color)
            .max_lines(1)
            .absolute(w.at[0] + CLOSE + 2.0, w.at[1] + 5.0)
            .inert()
    });
    let own = scene.words.iter().map(|w| (close_area(w), w.group));
    let asked = scene.questions.iter().map(|q| (end_area(q), q.group));
    let close = own.chain(asked).map(|([x, y, width, height], group)| {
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
            .on_press(move |s: &mut State| act(s, Act::CloseWord(group)))
            .child(icon(&icons::CLOSE, 12.0).color(skin.pale()))
    });
    table
        .into_iter()
        .flatten()
        .chain(scene.questions.iter().map(|q| question(q, scene, skin)))
        .chain(words)
        .chain(close)
        .chain(shines)
        .chain(scene.tags.iter().map(|t| tag(t, skin)))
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
fn question(q: &Question, scene: &Scene, skin: Skin) -> El {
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
        () if q.typing && agents => "Question to … ⇥",
        () => "Question",
    };
    let foot = match () {
        () if !q.typing => q.state.clone(),
        () if !agents && scene.has_table() => "Nobody to ask yet: + calls an agent".into(),
        () if !agents => "Nobody to ask yet".into(),
        () => "⇥ ↑↓ agent    ↩ ask    ⇧↩ new line".into(),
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
        .child(line(h - FOOT + 4.0, FOOT - 8.0).child(small(foot, color)))
        .child(
            canvas_vector(&tail, 0.0)
                .absolute(26.0, h - 1.0)
                .size(16.0, 13.0),
        )
}

/// A question at the top of the window, with a quiet no and a yes.
fn asks(
    question: String,
    [no, yes]: [&'static str; 2],
    answer: impl Fn(&State, bool) + Clone + 'static,
    area: Rect,
    skin: Skin,
) -> El {
    let button = |key: &'static str, shown: &'static str, is: bool| {
        let answer = answer.clone();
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
            .on_press(move |s: &mut State| answer(s, is));
        let style = text(shown).font(type_::BODY);
        if is {
            e.fill(skin.accent()).child(style.color(Color::WHITE))
        } else {
            e.hover(skin.quiet()).child(style.color(skin.pale()))
        }
    };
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
                    .min_w(0.0)
                    .grow(1.0),
            )
            .child(button("knock-no", no, false))
            .child(button("knock-yes", yes, true)),
    )
}

/// What of an address tells somebody whether they want it: the file and the host.
fn shown_address(a: &str) -> String {
    let a = a.split_once("://").map_or(a, |a| a.1);
    let host = a.split('/').next().unwrap_or(a);
    let file = a.split(['?', '#']).next().unwrap_or(a);
    let file = file.rsplit('/').next().unwrap_or("").trim();
    let cut = |s: &str, most: usize| {
        let start: String = s.chars().take(most).collect();
        if start.len() < s.len() {
            format!("{start}…")
        } else {
            start
        }
    };
    if file.is_empty() || file == host {
        return format!("an image from {}", cut(host, 34));
    }
    format!("{} from {}", cut(file, 20), cut(host, 26))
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
pub fn at_the_edge(s: &Seen, shares: bool, large: Option<u16>, skin: Skin) -> Vec<El> {
    let (scene, crew, people, window) = (s.others, s.crew, s.people, s.window);
    let voices = people.voices();
    let with = With::new(scene, crew, people, shares, large);
    let all = places(window, scene.seats.len(), with);
    // That somebody cannot be heard only matters once anybody can.
    let talks = voices.is_some_and(|v| v.on || v.others.iter().any(|o| o.on));
    let voice = |who: u16| {
        let voice = voices.and_then(|v| v.others.iter().find(|o| o.who == who));
        voice.filter(|_| talks).map(|o| (o.on, o.level))
    };
    let seats = scene.seats.iter().zip(&all.seats).map(|(s, area)| {
        let face = people.face_of(s.who);
        let from = scene.from.as_deref();
        seat(s, from, crew, (voice(s.who), face), *area, skin)
    });
    let large = with.large.map(|i| {
        let s = &scene.seats[i];
        let level = voice(s.who).map_or(0, |v| v.1);
        let view = people.face_of(s.who).expect("it is seen");
        large_face(s, view, level, large_area(window, all.seats[i]), skin)
    });
    let more = crew.able() && scene.has_table();
    let round = |key: &'static str, help: &'static str, i: &'static Icon, [x, y, w, h]: Rect| {
        el().key(key)
            .role("button")
            .label(help)
            .help(help)
            .absolute(x, y)
            .size(w, h)
            .center()
            .radius(SEAT / 2.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .hover(skin.quiet())
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .child(icon(i, 18.0).color(skin.ink()))
    };
    let more = more.then(|| {
        let help = "Call an agent to the table";
        round("call-agent", help, &icons::PLUS, all.more)
            .on_press(|s: &mut State| s.0.borrow_mut().controls.toggle(Open::Crew))
    });
    let back = takes_back(scene).then(|| {
        let help = "Take back the last change of an agent";
        round("take-back", help, &icons::UNDO, all.back)
            .on_press(|s: &mut State| act(s, Act::TakeBack))
    });
    let signs = (scene.signs.iter()).map(|s| sign(s, sign_area(window, s, with), skin));
    let area = knock_area(window);
    let asks = if let Some(name) = scene.knocking.first() {
        let who = name.clone();
        let answer = move |s: &State, yes| act(s, Act::LetIn(who.clone(), yes));
        let question = format!("{name} wants to sit down");
        Some(asks(question, ["Not now", "Let in"], answer, area, skin))
    } else if let Some((guest, name)) = s.people.asks() {
        let guest = *guest;
        let answer = move |s: &State, yes| {
            crate::order_people(s, crate::people::Order::LetIn(guest, yes));
        };
        let question = format!("{name} wants to draw with you");
        Some(asks(question, ["Not now", "Let in"], answer, area, skin))
    } else if let Some((number, name)) = s.people.table_asked() {
        let number = *number;
        let answer = move |s: &State, yes| {
            crate::order_people(s, crate::people::Order::HandOver(number, yes));
        };
        let question = format!("{name} wants to run the agents");
        Some(asks(question, ["Not now", "Hand over"], answer, area, skin))
    } else if let Some((name, address)) = &scene.loading {
        let from = address.clone();
        let answer = move |s: &State, yes| act(s, Act::MayLoad(from.clone(), yes));
        let question = format!("{name} wants to load {}", shown_address(address));
        Some(asks(question, ["No", "Load"], answer, area, skin))
    } else {
        None
    };
    let take = take_area(scene).filter(|_| crew.able());
    let take = take.map(|area| take_button(area, s.people.wants_table(), skin));
    let edge = seats.chain(signs).chain(more).chain(back).chain(take);
    let people = shares.then(|| crate::people::button(s.people, all.people, skin));
    let own = voices.map(|v| {
        let mic = crate::people::mic(v, all.mic, skin);
        [mic, crate::people::camera(v, all.camera, skin)]
    });
    let own = own.into_iter().flatten().chain(people);
    let large = large.into_iter().flatten();
    edge.chain(own).chain(large).chain(asks).collect()
}

/// Asks whoever has the table whether its agents may run here.
fn take_button([x, y, w, h]: Rect, asked: bool, skin: Skin) -> El {
    let (shown, help) = match asked {
        true => ("Asked …", "Waits for an answer"),
        false => ("Take over", "Run these agents here, with your limits"),
    };
    let e = el()
        .key("take-over")
        .role("button")
        .label(shown)
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .cursor(Cursor::Default)
        .keyboard_focus_only();
    let color = if asked { skin.pale() } else { skin.ink() };
    let e = e.child(text(shown).font(type_::LABEL).color(color).max_lines(1));
    if asked {
        return e;
    }
    e.hover(skin.quiet())
        .on_press(|s: &mut State| crate::order_people(s, crate::people::Order::AskTable))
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

/// Somebody who was made large, and the way to where they are.
fn large_face(s: &Seat, view: &View, level: u8, area: Rect, skin: Skin) -> [El; 2] {
    let ([x, y, w, h], who, color) = (area, s.who, pen(s.color, skin));
    let e = el()
        .key("face")
        .role("button")
        .label("Make smaller")
        .help(format!("{}: make smaller", s.name))
        .absolute(x, y)
        .size(w, h)
        .fill(color)
        .shadow(3.0, 16.0, skin.shade())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State| crate::enlarge(s, who));
    let e = face(e, view, w, color);
    let e = e.children(crate::people::ring(
        level,
        [w, h],
        w / 2.0,
        color.alpha(0.55),
    ));
    let [x, y, w, h] = show_area(area);
    let show = el()
        .key("face-show")
        .role("button")
        .label("Show")
        .help(format!("Go to where {} is", s.name))
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .hover(skin.quiet())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State| act(s, Act::GoTo(who)))
        .child(text("Show").font(type_::LABEL).color(skin.ink()));
    [e, show]
}

/// `voice`: whether their microphone is on, and how loud they speak. `seen`: their face.
fn seat(
    s: &Seat,
    from: Option<&str>,
    crew: &Crew,
    (voice, seen): (Option<(bool, u8)>, Option<&View>),
    [x, y, w, h]: Rect,
    skin: Skin,
) -> El {
    let first: String = s
        .name
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    let away = s.way.and_then(sign_of);
    let kind = match (s.agent, from) {
        (true, Some(name)) => format!(", an agent of {name}"),
        (true, None) => ", an agent".into(),
        _ => String::new(),
    };
    let help = match (s.way, away) {
        (None, _) => format!("{}{kind}", s.name),
        (_, None) => format!("{}{kind}, is here", s.name),
        (_, Some((_, place))) => format!("{}{kind}, is {place}", s.name),
    };
    let who = s.who;
    // One that was started from here can be steered, the others only be found.
    let helper = (crew.helpers.iter()).position(|h| s.here && h.name == s.name);
    let state = helper.map(|i| &crew.helpers[i].state);
    let has_face = seen.is_some();
    let help = match helper.map(|i| &crew.helpers[i]) {
        Some(h) => format!("{} {}", h.name, state_of(h)),
        None => help,
    };
    let mut e = el()
        .key(format!("seat-{who}"))
        .role("button")
        .label(help.clone())
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(if s.agent { 8.0 } else { w / 2.0 })
        .fill(pen(s.color, skin))
        .shadow(1.0, 5.0, skin.shade())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State| match helper {
            Some(i) => s.0.borrow_mut().controls.toggle(Open::Helper(i)),
            None if has_face => crate::enlarge(s, who),
            None => act(s, Act::GoTo(who)),
        })
        .opacity(if state == Some(&Is::Paused) { 0.5 } else { 1.0 });
    e = match seen {
        Some(view) => face(e, view, w, pen(s.color, skin)),
        None => {
            let font = rune::TextStyle::new(13.0, 650.0);
            e.child(text(first).font(font).color(Color::WHITE))
        }
    };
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
    match voice {
        Some((true, level)) => {
            let c = pen(s.color, skin).alpha(0.55);
            e = e.children(crate::people::ring(level, [w, h], w / 2.0, c));
        }
        Some((false, _)) => {
            e = e.child(
                el().absolute(w - 10.0, -5.0)
                    .size(15.0, 15.0)
                    .center()
                    .radius(7.5)
                    .fill(skin.fill())
                    .border(1.0, skin.edge())
                    .child(icon(&icons::MIC_OFF, 11.0).color(skin.pale())),
            );
        }
        None => {}
    }
    // Below it: three dots that go on while it works, or one that needs somebody to look.
    let dot = |x: f32, c: Color| {
        el().absolute(w / 2.0 + x - 2.5, h + 5.0)
            .size(5.0, 5.0)
            .radius(2.5)
            .fill(c)
    };
    match helper.map(|i| &crew.helpers[i]) {
        Some(h) if h.state == Is::Works => {
            let one = |i: usize| {
                let lit = i == h.beat;
                let c = if lit {
                    skin.accent()
                } else {
                    skin.pale().alpha(0.45)
                };
                dot((i as f32 - 1.0) * 8.0, c)
            };
            e = e.children((0..3).map(one));
        }
        Some(h) if matches!(h.state, Is::Failed(_)) => e = e.child(dot(0.0, skin.alarm())),
        _ => {}
    }
    e.transition(Transition::opacity())
}

fn state_of(h: &Helper) -> String {
    match &h.state {
        // Thinking can take long. The seconds say that it goes on.
        Is::Works if h.since >= 3 => format!("{} · {} s", h.doing, h.since),
        Is::Works => h.doing.clone(),
        Is::Waits if h.doing.is_empty() && !h.said.is_empty() => {
            format!("has changed nothing: {}", h.said)
        }
        Is::Waits if h.doing.is_empty() && !h.keeps.is_empty() => {
            "keeps an eye on the table".into()
        }
        Is::Waits if h.doing.is_empty() => "waits for you".into(),
        Is::Waits => h.doing.clone(),
        Is::Paused => "is paused".into(),
        Is::Failed(why) => why.clone(),
    }
}

fn sign(s: &Sign, [x, y, w, h]: Rect, skin: Skin) -> El {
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

// --- Agents that are started from here ---

const CREW: f32 = 340.0;
const ROLE: f32 = 50.0;
const LINE: f32 = 34.0;
/// Of what somebody does, while it is typed.
const FIELD: f32 = 92.0;
/// Above the rows, and the last line below them.
const FIRST: f32 = 36.0;
const LAST: f32 = 26.0;

pub fn crew_area(window: [f32; 2], calls: Calls) -> Rect {
    let h = 2.0 * PADDING
        + match calls {
            Calls::List(roles, lines) => {
                FIRST + roles as f32 * ROLE + (3 + lines) as f32 * LINE + 9.0 + LAST
            }
            Calls::Role => FIRST + LINE + FIELD + 2.0 * LINE + 18.0,
            Calls::Models => FIRST + LINE + 10.0 * LINE + 12.0,
        };
    let y = BELOW;
    let h = h.min(window[1] - y - 90.0);
    [window[0] - EDGE - CREW, y, CREW, h]
}

/// Of the lines that say what it does again and again.
const KEEPS: f32 = 32.0;

pub fn helper_area(window: [f32; 2], keeps: usize) -> Rect {
    let h = 116.0 + keeps as f32 * (KEEPS + 6.0);
    [window[0] - EDGE - CREW, BELOW, CREW, h]
}

/// Who may be called, a field for somebody else, and what they may do on their own.
pub fn crew(s: &Seen, c: &Controls, skin: Skin) -> El {
    if let Some(Naming::Role(old)) = &c.naming {
        return role_fields(s, c, old.as_deref(), skin);
    }
    if c.naming == Some(Naming::Model) {
        return models(s, skin);
    }
    let by = s.crew.by(s.look.by);
    let role = |r: &Role| {
        let there = (s.others.seats.iter()).any(|seat| seat.here && seat.name == r.name);
        let (start, free) = (r.clone(), !there && !s.crew.full);
        let line = row().w_full().h(ROLE).items_center().radius(8.0);
        if c.forget.as_ref() == Some(&r.name) {
            let (name, no) = (
                r.name.clone(),
                quiet_button("forget-no", "No", skin.ink(), skin),
            );
            let question = if there {
                format!("Send {} away and delete it?", r.name)
            } else {
                format!("Delete {}?", r.name)
            };
            let yes = quiet_button("forget-yes", "Delete", skin.alarm(), skin);
            return line
                .px(10.0)
                .gap(6.0)
                .child(
                    text(question)
                        .font(type_::BODY)
                        .color(skin.ink())
                        .max_lines(2)
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(no.on_press(|s: &mut State| s.0.borrow_mut().controls.forget = None))
                .child(yes.on_press(move |s: &mut State| {
                    s.0.borrow_mut().controls.forget = None;
                    crate::order(s, Order::Forget(name.clone()));
                }));
        }
        let mut e = col()
            .key(format!("role-{}", r.name))
            .role("button")
            .label(r.name.clone())
            .h(ROLE)
            .min_w(0.0)
            .grow(1.0)
            .px(10.0)
            .justify_center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .child(
                text(r.name.clone())
                    .font(type_::TITLE)
                    .color(skin.ink())
                    .max_lines(1),
            )
            .child(
                text(r.does.clone())
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(2),
            );
        e = if free {
            e.hover(skin.quiet()).on_press(move |s: &mut State| {
                s.0.borrow_mut().controls.close();
                crate::order(s, Order::Start(start.clone()));
            })
        } else {
            e.opacity(0.4)
        };
        if r.is_first() {
            return line.child(e);
        }
        let (old, name) = (r.clone(), r.name.clone());
        let change = skin
            .small(format!("change-{name}"), ["Change", ""], &icons::PEN)
            .on_press(move |s: &mut State, tx: &mut Tx| crate::begin_role(s, Some(&old), tx));
        let forget = skin
            .small(format!("forget-{name}"), ["Delete", ""], &icons::DELETE)
            .on_press(move |s: &mut State| {
                s.0.borrow_mut().controls.forget = Some(name.clone());
            });
        line.child(e).child(change).child(forget)
    };
    let own = row()
        .key("own-role")
        .role("button")
        .label("Somebody else")
        .w_full()
        .h(LINE)
        .px(10.0)
        .items_center()
        .radius(8.0)
        .cursor(Cursor::Default)
        .hover(skin.quiet())
        .on_press(|s: &mut State, tx: &mut Tx| crate::begin_role(s, None, tx))
        .child(text("Somebody else…").font(type_::BODY).color(skin.ink()));
    // Which model, if they are started with something that has several.
    let model = (by == By::OpenCode && s.crew.able()).then(|| {
        let now = s.crew.model.as_ref();
        let now = now.map_or("Last used there", |m| m.parts().1);
        row()
            .key("agents-model")
            .role("button")
            .label("Model")
            .help("Choose the model that they get")
            .w_full()
            .h(LINE)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(|s: &mut State, tx: &mut Tx| crate::begin_model(s, tx))
            .child(text("Model").font(type_::BODY).color(skin.ink()).grow(1.0))
            .child(
                text(now.to_string())
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(1)
                    .min_w(0.0),
            )
            .child(icon(&icons::NEXT, 14.0).color(skin.pale()))
    });
    let turn = |key: &'static str, shown: &'static str, on: bool, does: fn(bool) -> Act| {
        let knob = el().size(14.0, 14.0).radius(7.0).fill(Color::WHITE);
        let slot = el()
            .size(30.0, 18.0)
            .radius(9.0)
            .fill(if on { skin.accent() } else { skin.edge() })
            .child(knob.absolute(if on { 14.0 } else { 2.0 }, 2.0));
        row()
            .key(key)
            .role("switch")
            .label(shown)
            .w_full()
            .h(LINE)
            .px(10.0)
            .items_center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(move |s: &mut State| act(s, does(!on)))
            .child(text(shown).font(type_::BODY).color(skin.ink()).grow(1.0))
            .child(slot)
    };
    // One of two that stand side by side.
    let way = |key: &'static str, [shown, help]: [&'static str; 2], on: bool, does: Act| {
        let e = el()
            .key(key)
            .role("button")
            .label(shown)
            .help(help)
            .h(22.0)
            .px(9.0)
            .center()
            .radius(6.0)
            .cursor(Cursor::Default)
            .on_press(move |s: &mut State| act(s, does.clone()));
        let color = if on { skin.ink() } else { skin.pale() };
        let e = e.child(text(shown).font(type_::LABEL).color(color));
        if on { e.fill(skin.fill()) } else { e }
    };
    let two = |a: El, b: El| {
        let e = row().h(26.0).px(2.0).items_center().radius(8.0);
        e.fill(skin.quiet()).child(a).child(b)
    };
    // How those think that are called next, and with what they are started.
    let pace = |key, thorough| {
        let on = s.look.thorough == thorough;
        way(
            key,
            pace_of(by, thorough),
            on,
            Act::AgentsThorough(thorough),
        )
    };
    let pace = two(pace("agents-quick", false), pace("agents-thorough", true));
    let start = |key, with: By| {
        let help = match with {
            By::Claude => "Sonnet or Opus, with the plan you have there",
            By::OpenCode => "Any model that you have there",
        };
        way(key, [with.name(), help], by == with, Act::AgentsBy(with))
    };
    let start = s.crew.both().then(|| {
        let shown = text("Start them with")
            .font(type_::BODY)
            .color(skin.ink())
            .grow(1.0);
        let e = row().w_full().h(LINE).px(10.0).items_center().child(shown);
        e.child(two(
            start("agents-claude", By::Claude),
            start("agents-opencode", By::OpenCode),
        ))
    });
    let line = el()
        .w_full()
        .h(9.0)
        .py(4.0)
        .child(el().w_full().h(1.0).fill(skin.edge()));
    let foot = if s.crew.full {
        "Four at once is the most"
    } else if s.people.session.is_some() {
        "Everybody here can ask them, with your limits"
    } else {
        match by {
            By::Claude => "They use your Claude Code and its limits",
            By::OpenCode => "They use your opencode, its model and its limits",
        }
    };
    let label = |shown: &'static str, h: f32| {
        row()
            .w_full()
            .h(h)
            .px(10.0)
            .items_center()
            .child(text(shown).font(type_::LABEL).color(skin.pale()))
    };
    col()
        .w_full()
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .h(FIRST)
                .pr(6.0)
                .items_center()
                .child(label("Who shall sit down?", FIRST).grow(1.0))
                .child(pace),
        )
        .children(s.crew.roles.iter().map(role))
        .child(own)
        .child(line)
        .children(start)
        .children(model)
        .child(turn(
            "agents-auto",
            "Load images without asking",
            s.look.auto,
            Act::AgentsAuto,
        ))
        .child(turn(
            "agents-talk",
            "Go on without me after 5 cards",
            s.look.talk,
            Act::AgentsTalk,
        ))
        .child(label(foot, LAST))
}

fn quiet_button(key: &'static str, shown: &'static str, color: Color, skin: Skin) -> El {
    el().key(key)
        .role("button")
        .label(shown)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .fill(skin.quiet())
        .hover(skin.edge())
        .cursor(Cursor::Default)
        .child(text(shown).font(type_::BODY).color(color))
}

/// The models of opencode, and a field to look for one.
fn models(s: &Seen, skin: Skin) -> El {
    let field = text_input(s.name, type_::BODY)
        .key("name")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder("Search", skin.pale())
        .w_full()
        .single_line()
        .on_edit(|s: &mut State| &mut s.1.name)
        .on_submit(|s: &mut State, _| {
            // The first that fits. Without a word nobody has chosen anything.
            let words = s.1.name.text.trim().to_string();
            let first = match &s.0.borrow().helpers.models {
                Models::There(all) => all.iter().find(|m| m.fits(&words)).cloned(),
                _ => None,
            };
            if first.is_some() && !words.is_empty() {
                crate::choose_model(s, first);
            }
        });
    let words = s.name.text.trim();
    let one = |model: Option<&Model>| {
        let (of, name) = model.map_or(("", "Last used in opencode"), Model::parts);
        let (id, to) = (model.map_or("", |m| &m.id), model.cloned());
        let e = row()
            .key(format!("model-{id}"))
            .role("button")
            .label(name.to_string())
            .w_full()
            .h(LINE)
            .px(10.0)
            .gap(8.0)
            .items_center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(move |s: &mut State| crate::choose_model(s, to.clone()))
            .child(
                text(name.to_string())
                    .font(type_::BODY)
                    .color(skin.ink())
                    .max_lines(1)
                    .min_w(0.0)
                    .grow(1.0),
            )
            .child(
                text(of.to_string())
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(1),
            );
        // The one that is chosen now.
        if s.crew.model.as_ref().map(|m| &m.id) == model.map(|m| &m.id) {
            e.fill(skin.chosen()).hover(skin.chosen())
        } else {
            e
        }
    };
    let says = |shown: String, color: Color| {
        row().w_full().h(LINE).px(10.0).items_center().child(
            text(shown)
                .font(type_::LABEL)
                .color(color)
                .max_lines(2)
                .min_w(0.0)
                .grow(1.0),
        )
    };
    let mut rows = Vec::new();
    if words.is_empty() {
        rows.push(one(None));
    }
    match &s.crew.models {
        Models::Unknown | Models::Looks => {
            rows.push(says("Asks opencode for its models…".into(), skin.pale()));
        }
        Models::Failed(why) => rows.push(says(why.clone(), skin.alarm())),
        Models::There(all) => {
            let fit: Vec<El> = all
                .iter()
                .filter(|m| m.fits(words))
                .map(|m| one(Some(m)))
                .collect();
            if fit.is_empty() {
                rows.push(says("No model is called like that".into(), skin.pale()));
            }
            rows.extend(fit);
        }
    }
    let back = quiet_button("model-back", "Back", skin.ink(), skin)
        .h(24.0)
        .on_press(|s: &mut State| crate::end_naming(s));
    col()
        .w_full()
        .h_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .h(FIRST - 6.0)
                .pl(10.0)
                .pr(6.0)
                .items_center()
                .child(
                    text("Model for new agents")
                        .font(type_::LABEL)
                        .color(skin.pale())
                        .grow(1.0),
                )
                .child(back),
        )
        .child(
            el().w_full()
                .h(LINE)
                .px(10.0)
                .py(7.0)
                .radius(8.0)
                .border(1.0, skin.edge())
                .child(field),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .children(rows),
        )
}

/// A field for the name and one for what they do.
fn role_fields(s: &Seen, c: &Controls, old: Option<&str>, skin: Skin) -> El {
    let boxed = |h: f32| {
        el().w_full()
            .h(h)
            .px(10.0)
            .py(7.0)
            .radius(8.0)
            .border(1.0, skin.edge())
    };
    let name = text_input(s.name, type_::BODY)
        .key("name")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder("Name", skin.pale())
        .w_full()
        .single_line()
        .on_edit(|s: &mut State| &mut s.1.name)
        .on_submit(|_: &mut State, tx| tx.focus_when_shown("does", false));
    let does = text_input(s.does, type_::BODY)
        .key("does")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder(
            "What they do at the table, in one or two sentences",
            skin.pale(),
        )
        .w_full()
        .on_edit(|s: &mut State| &mut s.1.does)
        .on_submit(|s: &mut State, _| crate::keep_role(s));
    let head = old.map_or("Somebody else".to_string(), |n| format!("Change {n}"));
    let yes = if old.is_some() || s.crew.full {
        "Save"
    } else {
        "Call to the table"
    };
    let hint = match (c.wrong, old) {
        (Some(wrong), _) => (wrong, skin.alarm()),
        (None, Some(_)) => ("Holds when they are called next", skin.pale()),
        (None, None) => ("Kept in this list for later", skin.pale()),
    };
    col()
        .w_full()
        .h_full()
        .px(6.0)
        .gap(6.0)
        .child(
            row().h(FIRST - 6.0).items_center().child(
                text(head)
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(1),
            ),
        )
        .child(boxed(LINE).child(name))
        .child(
            boxed(FIELD).child(
                col()
                    .w_full()
                    .h_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(does),
            ),
        )
        .child(
            row()
                .h(20.0)
                .items_center()
                .child(text(hint.0).font(type_::LABEL).color(hint.1).max_lines(1)),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(el().grow(1.0))
                .child(
                    quiet_button("role-back", "Back", skin.ink(), skin)
                        .on_press(|s: &mut State| crate::end_naming(s)),
                )
                .child(
                    quiet_button("role-keep", yes, Color::WHITE, skin)
                        .fill(skin.accent())
                        .hover(skin.accent())
                        .on_press(|s: &mut State| crate::keep_role(s)),
                ),
        )
}

/// What the two ways to think are called, and what they are.
fn pace_of(by: By, thorough: bool) -> [&'static str; 2] {
    match (by, thorough) {
        (By::Claude, true) => [
            "Thorough",
            "Opus, high effort: to doubt, to order and to sum up",
        ],
        (By::Claude, false) => ["Quick", "Sonnet, low effort: to search and for short cards"],
        (By::OpenCode, true) => ["Thorough", "High effort: to doubt, to order and to sum up"],
        (By::OpenCode, false) => ["Quick", "Low effort: to search and for short cards"],
    }
}

/// What one does at the moment, and how to steer it.
pub fn helper(s: &Seen, c: &Controls, skin: Skin) -> El {
    let Some(Open::Helper(i)) = c.open else {
        return el();
    };
    let Some(h) = s.crew.helpers.get(i) else {
        return el();
    };
    let button = |key: &'static str, shown: &'static str, alarm: bool| {
        el().key(key)
            .role("button")
            .label(shown)
            .h(32.0)
            .grow(1.0)
            .center()
            .radius(8.0)
            .fill(skin.quiet())
            .hover(skin.edge())
            .cursor(Cursor::Default)
            .child(text(shown).font(type_::BODY).color(if alarm {
                skin.alarm()
            } else {
                skin.ink()
            }))
    };
    let orders = |key, shown, alarm, o: Order| {
        button(key, shown, alarm).on_press(move |s: &mut State| crate::order(s, o.clone()))
    };
    let name = h.name.clone();
    let turn = match h.state {
        Is::Paused => Some(orders(
            "helper-go-on",
            "Go on",
            false,
            Order::GoOn(name.clone()),
        )),
        Is::Failed(_) if h.again => Some(orders(
            "helper-go-on",
            "Try again",
            false,
            Order::GoOn(name.clone()),
        )),
        Is::Failed(_) => None,
        _ => Some(orders(
            "helper-pause",
            "Pause",
            false,
            Order::Pause(name.clone()),
        )),
    };
    let who = s
        .others
        .seats
        .iter()
        .find(|seat| seat.name == h.name)
        .map(|seat| seat.who);
    let find = who.map(|who| {
        button("helper-find", "Show", false).on_press(move |s: &mut State| act(s, Act::GoTo(who)))
    });
    // How often it looks: shorter, the time, longer.
    let often = |number: u32, every: Option<f64>| {
        let turn = |longer: bool| {
            let to = step(every, longer);
            let (key, help, sign) = match longer {
                true => ("more", "Less often", &icons::THICKER),
                false => ("less", "More often", &icons::THINNER),
            };
            let there = every != Some(to) && (longer || every.is_some());
            let color = if there { skin.ink() } else { skin.edge() };
            let e = el()
                .key(format!("helper-{key}-{number}"))
                .role("button")
                .label(help)
                .size(24.0, 24.0)
                .center()
                .radius(12.0)
                .cursor(Cursor::Default)
                .child(icon(sign, 14.0).color(color));
            if !there {
                return e;
            }
            let order = Order::Every(name.clone(), number, to);
            e.help(if every.is_some() {
                help
            } else {
                "Look from time to time"
            })
            .hover(skin.quiet())
            .on_press(move |s: &mut State| crate::order(s, order.clone()))
        };
        let shown = every.map_or("Off".into(), span);
        row()
            .items_center()
            .child(turn(false))
            .child(
                row().w(46.0).justify_center().child(
                    text(shown)
                        .font(type_::LABEL)
                        .color(if every.is_some() {
                            skin.ink()
                        } else {
                            skin.pale()
                        })
                        .max_lines(1),
                ),
            )
            .child(turn(true))
    };
    let off = (!h.looks()).then(|| {
        row()
            .w_full()
            .h(KEEPS)
            .items_center()
            .child(
                text("Looks again on its own")
                    .font(type_::LABEL)
                    .color(skin.ink())
                    .grow(1.0),
            )
            .child(often(0, None))
    });
    let keeps = h.keeps.iter().map(|k| {
        let end = Order::EndKeep(name.clone(), k.number);
        row()
            .w_full()
            .h(KEEPS)
            .items_center()
            .gap(6.0)
            .child(
                text(k.words.clone())
                    .font(type_::LABEL)
                    .color(skin.ink())
                    .max_lines(2)
                    .min_w(0.0)
                    .grow(1.0)
                    .help(k.words.clone()),
            )
            .children(k.every.map(|e| often(k.number, Some(e))))
            .child(
                el().key(format!("helper-end-{}", k.number))
                    .role("button")
                    .label("End this task")
                    .help("End this task")
                    .size(24.0, 24.0)
                    .center()
                    .radius(12.0)
                    .hover(skin.quiet())
                    .cursor(Cursor::Default)
                    .on_press(move |s: &mut State| crate::order(s, end.clone()))
                    .child(icon(&icons::CLOSE, 12.0).color(skin.pale())),
            )
    });
    let failed = matches!(h.state, Is::Failed(_));
    col()
        .w_full()
        .gap(6.0)
        .padding(4.0)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(h.name.clone())
                        .font(type_::TITLE)
                        .color(skin.ink())
                        .max_lines(1)
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        if h.thorough { "Thorough" } else { "Quick" },
                        h.model
                    ))
                    .font(type_::LABEL)
                    .color(skin.pale()),
                ),
        )
        .child(
            row().w_full().h(34.0).child(
                text(state_of(h))
                    .font(type_::LABEL)
                    .color(if failed { skin.alarm() } else { skin.pale() })
                    .max_lines(2)
                    .min_w(0.0)
                    .grow(1.0),
            ),
        )
        .children(keeps)
        .children(off)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .children(find)
                .children(turn)
                .child(orders("helper-stop", "Stop", true, Order::Stop(name))),
        )
}

// --- Names after an @ ---

const NAME: [f32; 2] = [132.0, 28.0];
const NAMES: usize = 9;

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

pub const SENDS: &str = "↩ send   ⇧↩ new line";
pub const WRITES: &str = "↩ text   ⌘↩ next card";

/// Below the caret: what Return does now.
pub fn hint(words: &'static str, caret: [f64; 2], window: [f32; 2], skin: Skin) -> El {
    let [x, y, ..] = name_areas(1, caret, window)[0];
    let [w, h] = [176.0, 24.0];
    row()
        .key("hint")
        .absolute(x.min(window[0] - w - 8.0), y)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .child(text(words).font(type_::LABEL).color(skin.pale()))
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

/// `at`: the one that Return and Tab take.
pub fn names(
    all: &[String],
    at: usize,
    caret: [f64; 2],
    window: [f32; 2],
    skin: Skin,
) -> Option<El> {
    let areas = name_areas(all.len(), caret, window);
    let [x, y, w, h] = *areas.first()?;
    let one = |(i, name): (usize, &String)| {
        let who = name.clone();
        let hint = if i == at { "⇥" } else { "" };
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
        if i == at { e.fill(skin.quiet()) } else { e }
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
            here: agent,
            way: None,
        };
        let scene = Scene {
            table: Some([0.0; 4]),
            seats: vec![
                seat("scout", true),
                seat("skeptic", true),
                seat("Mia", false),
                // Somebody from elsewhere without a seat at the table is not one to ask.
                seat("sketcher", true),
            ],
            names: vec!["scout".into(), "skeptic".into()],
            ..Scene::default()
        };
        let fits = |text: &str, at: usize| {
            let mut e = TextEdit::new(text);
            (e.anchor, e.focus) = (at, at);
            fitting(&e, &scene, false).join(" ")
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
        // Return sends only what says something to somebody who is there.
        for (text, said) in [
            ("@scout such drei Beispiele", true),
            ("Bitte, @Skeptic: stimmt das", true),
            ("@all weiter", true),
            ("@scout\nsuch", true),
            ("@scout ?", true),
            ("@scout ", false),
            ("@all", false),
            ("@kim such", false),
            ("@scouting ist toll", false),
            ("ich@scout.de", false),
            ("scout such", false),
        ] {
            assert_eq!(is_said(text, &scene), said, "{text}");
        }
        let closed = Scene {
            table: None,
            ..scene.clone()
        };
        assert!(!is_said("@scout such", &closed));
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
            let all = all.flat_map(|(w, x)| far.map(|y| (w, [x, y])));
            // With nobody to be seen, and with everybody.
            for ((way, x), seen) in all.flat_map(|a| [(a, false), (a, true)]) {
                let with = With {
                    able: true,
                    shares: true,
                    talks: true,
                    shows: seen,
                    faces: if seen { 0b1111 } else { 0 },
                    large: None,
                };
                let s = Sign {
                    way,
                    count: 3,
                    color: 1,
                    at: x,
                };
                let [x, y, w, h] = sign_area(window, &s, with);
                assert!(x >= 0.0 && y >= 0.0, "{s:?}");
                assert!(x + w <= window[0] && y + h <= window[1], "{s:?}");
                for [a, b, c, d] in places(window, 4, with).seats {
                    let apart = x + w <= a || a + c <= x || y + h <= b || b + d <= y;
                    assert!(apart, "{s:?}");
                }
            }
        }
    }
}
