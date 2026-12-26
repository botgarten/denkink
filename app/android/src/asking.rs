//! A question to agents, as one writes it on a phone: in a field at the tools, or at the keyboard while that is there.
//! On the canvas it would be below the keyboard, or everything else would be below it.

use crate::bar::{self, CELL};
use crate::{Open, Shared, State, act};
use denkink_core::board::{Act, is_told, says};
use denkink_core::icons;
use denkink_core::input::Tool;
use denkink_core::skin::Skin;
use rune::{Color, El, TextEdit, TextStyle, Tx, col, el, icon, row, text};

/// Of the letters, and of a line of them.
const LETTERS: f32 = 16.0;
const LINE: f32 = 21.0;

/// The field is there. While one is busy with something else, it makes room.
pub fn shows(l: &Shared) -> bool {
    let free = matches!(l.open, None | Some(Open::Tool)) && l.naming.is_none();
    l.look.tool == Tool::Ask && !l.look.typing && free
}

/// What is sent: the words, and for whom they are. None: something is missing.
pub fn said(words: &str, to: &[String], names: &[String]) -> Option<String> {
    let words = words.trim();
    if says(words, names) {
        return Some(words.into());
    }
    let mut to: Vec<&String> = to.iter().filter(|n| is_there(n, names)).collect();
    if let ([], [one]) = (&to[..], names) {
        to.push(one);
    }
    let all: String = to.iter().map(|n| format!("@{n} ")).collect();
    let text = all + words;
    says(&text, names).then_some(text)
}

fn is_there(name: &str, names: &[String]) -> bool {
    name == "all" && names.len() > 1 || names.iter().any(|n| n == name)
}

/// Who is chosen besides by writing the name. Everybody is nobody in particular.
fn choose(to: &mut Vec<String>, name: &str) {
    if to.iter().any(|n| n == name) {
        to.retain(|n| n != name);
    } else {
        to.retain(|n| (n == "all") == (name == "all"));
        to.push(name.into());
    }
}

fn send(s: &mut State, tx: &mut Tx) {
    let said = said(&s.question.text, &s.to, &s.link.borrow().others.names);
    if let Some(text) = said {
        s.question = TextEdit::default();
        act(s, Act::Question(text));
        // The keyboard goes, so that the answer can be seen.
        tx.blur();
    }
}

/// `lies`: there is width, but little height, so the names are beside the words then, and not above them.
pub fn view(
    l: &Shared,
    (words, to): (&TextEdit, &[String]),
    width: f32,
    lies: bool,
    skin: Skin,
) -> El {
    let names = &l.others.names;
    let lines = if lies { 2 } else { 5 };
    let ready = said(&words.text, to, names).is_some();
    let hint = match &names[..] {
        [] => "Nobody to ask yet".into(),
        [one] => format!("Ask {one}…"),
        _ => match to.iter().find(|n| is_there(n, names)) {
            Some(n) if n == "all" => "Ask all…".into(),
            Some(_) => "Ask…".into(),
            None => "Choose who is to answer".into(),
        },
    };
    let mut letters = TextStyle::new(LETTERS, 400.0);
    letters.line_height = LINE;
    let field = rune::text_input(words, letters)
        .key("question")
        .label("Question to agents")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder(hint, skin.pale())
        .return_inserts_newline(true)
        .px(10.0)
        .py((CELL - LINE) / 2.0)
        .max_h(lines as f32 * LINE + CELL - LINE)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut State| &mut s.question);
    let (back, ink) = if ready {
        (skin.accent(), Color::WHITE)
    } else {
        (skin.quiet(), skin.pale())
    };
    let round = el()
        .size(36.0, 36.0)
        .center()
        .radius(18.0)
        .fill(back)
        .child(icon(&icons::UP, 22.0).color(ink));
    let send = bar::button(skin, "ask-send", "Send", false, round).on_press(send);
    let one = |name: String| {
        let on = to.contains(&name) || is_told(&words.text, std::slice::from_ref(&name));
        let ink = if on { skin.accent() } else { skin.ink() };
        let shown = text(format!("@{name}"))
            .font(rune::tok::type_::BODY)
            .color(ink)
            .max_lines(1);
        let inside = el()
            .h(32.0)
            .px(12.0)
            .center()
            .radius(16.0)
            .fill(if on { skin.chosen() } else { skin.quiet() })
            .child(shown);
        el().key(format!("to-{name}"))
            .role("button")
            .label(name.clone())
            .h(CELL - 6.0)
            .center()
            .child(inside)
            .on_press(move |s: &mut State| {
                choose(&mut s.to, &name);
                s.link.borrow().wake();
            })
    };
    let several = names.len() > 1;
    let all = names.iter().cloned().chain(["all".to_string()]);
    let whom = several.then(|| {
        row()
            .max_w(if lies { width * 0.4 } else { width })
            .gap(6.0)
            .px(4.0)
            .scroll_x()
            .children(all.map(one))
    });
    let last = row().w_full().items_end();
    let inside = if lies {
        last.w(width).children(whom).child(field).child(send)
    } else {
        let last = last.child(field).child(send);
        col().w(width).children(whom).child(last)
    };
    bar::float(skin, "asking", inside)
}

/// Where the question will be, if one has pointed there.
pub fn place([x, y]: [f32; 2], skin: Skin) -> El {
    const SIZE: f32 = 30.0;
    el().key("ask-at")
        .absolute(x - SIZE / 2.0, y - SIZE / 2.0)
        .size(SIZE, SIZE)
        .center()
        .radius(SIZE / 2.0)
        .fill(skin.accent())
        .shadow(2.0, 8.0, skin.shade())
        .inert()
        .child(icon(&icons::ASK, 18.0).color(Color::WHITE))
}
