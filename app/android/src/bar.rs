//! The controls: tools within reach of the thumb, what belongs to a tool above them, and the rest in the upper corner.
//! Nothing is smaller than a fingertip.

use crate::{Open, Shared, State, act, push};
use backend_capsule::Pattern;
use denkink_core::board::{Act, Look};
use denkink_core::cursor::ERASERS_PT;
use denkink_core::icons;
use denkink_core::input::{Input, Tool, View};
use denkink_core::settings::{MARKER, Nib};
use denkink_core::skin::{PADDING, Skin};
use rune::tok::type_;
use rune::{Color, El, Icon, Tx, col, el, icon, row, text};

/// A button, as Android asks for it, and the space around what floats over the canvas.
pub const CELL: f32 = 48.0;
const EDGE: f32 = 12.0;
const APART: f32 = 8.0;
/// The widest line or dot that is shown on a button.
const LARGEST: f64 = 26.0;

const NAMES: [[&str; 6]; 2] = [
    ["Ink", "Pink", "Orange", "Green", "Blue", "Violet"],
    ["Yellow", "Green", "Blue", "Pink", "Orange", "Violet"],
];

pub fn view(l: &Shared, window: [f32; 2], skin: Skin) -> Vec<El> {
    let look = l.look;
    let mut all = Vec::new();
    let top = l.safe[0] + APART;
    // Whoever types needs the letters, and the way out.
    let bottom = window[1] - (l.safe[2] + EDGE).max(l.keyboard + APART);
    let tools = if look.typing {
        typing(look, skin)
    } else {
        tools(look, skin)
    };
    let bar = float(skin, "bar", tools);
    all.push(at_bottom(bar, window, bottom - surface_height(1)));
    if !look.typing {
        all.push(corner(look, skin, l.open == Some(Open::Menu)).absolute(
            window[0] - EDGE - l.safe[1] - 3.0 * CELL - 2.0 * PADDING,
            top,
        ));
    }
    let panel = match l.open {
        Some(Open::Tool) => panel(look, skin),
        Some(Open::Menu) => None,
        None => {
            (look.tool == Tool::Select && look.chosen && !look.typing).then(|| chosen(look, skin))
        }
    };
    if let Some((rows, inside)) = panel {
        let y = bottom - surface_height(1) - APART - surface_height(rows);
        all.push(at_bottom(float(skin, "panel", inside), window, y));
    }
    if l.open == Some(Open::Menu) {
        let y = top + surface_height(1) + APART;
        let x = window[0] - EDGE - l.safe[1] - MENU - 2.0 * PADDING;
        all.push(float(skin, "menu", menu(look, skin)).absolute(x, y));
    }
    if let Some(note) = &l.note {
        all.push(told(note, window, top + surface_height(1) + APART, skin));
    }
    all
}

/// Of so many rows of buttons.
fn surface_height(rows: usize) -> f32 {
    rows as f32 * CELL + 2.0 * PADDING
}

fn float(skin: Skin, key: &'static str, inside: El) -> El {
    el().key(key)
        .padding(PADDING)
        .radius(18.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow(4.0, 18.0, skin.shade())
        // A finger beside a button does not draw below it.
        .hit()
        .child(inside)
}

fn at_bottom(e: El, window: [f32; 2], y: f32) -> El {
    row()
        .absolute(0.0, y)
        .w(window[0])
        .justify_center()
        .child(e)
}

fn button(skin: Skin, key: impl Into<String>, name: &'static str, on: bool, inside: El) -> El {
    let e = skin.button(key, [name, ""], on, inside);
    e.size(CELL, CELL).radius(13.0)
}

fn sign(skin: Skin, on: bool, i: &'static Icon) -> El {
    icon(i, 24.0).color(if on { skin.accent() } else { skin.ink() })
}

fn does(skin: Skin, key: &'static str, name: &'static str, i: &'static Icon, e: Input) -> El {
    button(skin, key, name, false, sign(skin, false, i)).on_press(move |s: &mut State| push(s, e))
}

fn dot(size: f64, c: Color) -> El {
    el().size(size as f32, size as f32)
        .radius(size as f32 / 2.0)
        .fill(c)
}

fn rgba([r, g, b, a]: [u8; 4]) -> Color {
    Color::srgba_u8(r, g, b, a)
}

/// Strong enough to be seen on a button, whatever shines through on paper.
fn solid(look: Look, [r, g, b, _]: [u8; 4]) -> Color {
    let c = [r, g, b, 255];
    rgba(if look.pen() == MARKER {
        c
    } else {
        look.shown(c)
    })
}

/// Pressed again, a tool shows what it can be set to.
fn choose(s: &mut State, tool: Tool, look: Look) {
    let again = look.tool == tool;
    {
        let mut l = s.link.borrow_mut();
        let shows =
            again && !matches!(tool, Tool::Select | Tool::Hand) && l.open != Some(Open::Tool);
        l.open = shows.then_some(Open::Tool);
        l.wake();
    }
    if !again {
        push(s, Input::Use(tool));
    }
}

fn tools(look: Look, skin: Skin) -> El {
    let ink = solid(look, look.color);
    let brush = match (look.tool, look.nib) {
        (Tool::Brush | Tool::Eraser | Tool::Select | Tool::Hand, Nib::Marker) => {
            el().size(24.0, 13.0).radius(4.0).fill(ink)
        }
        (Tool::Brush | Tool::Eraser | Tool::Select | Tool::Hand, Nib::Glow) => {
            let size = look.width_pt().clamp(8.0, LARGEST * 0.6);
            dot(size, ink).shadow(0.0, 9.0, ink)
        }
        (Tool::Brush | Tool::Eraser | Tool::Select | Tool::Hand, Nib::Pen) => {
            dot(look.width_pt().clamp(6.0, LARGEST), ink)
        }
        // The color belongs to letters or arrows then.
        _ => dot(10.0, skin.ink()),
    };
    let tool = move |key: &'static str, name, tool: Tool, inside: El| {
        button(skin, key, name, look.tool == tool, inside)
            .on_press(move |s: &mut State| choose(s, tool, look))
    };
    let with = |key, name, t: Tool, i| tool(key, name, t, sign(skin, look.tool == t, i));
    let writes = match look.tool {
        Tool::Card => with("text", "Card", Tool::Card, &icons::CARD),
        Tool::Ask => with("text", "Question to agents", Tool::Ask, &icons::ASK),
        _ => with("text", "Text", Tool::Text, &icons::TEXT),
    };
    row()
        .child(tool("brush", "Brush", Tool::Brush, brush))
        .child(with("eraser", "Eraser", Tool::Eraser, &icons::ERASER))
        .child(writes)
        .child(with("arrow", "Arrow", Tool::Arrow, &icons::ARROW))
        .child(with("select", "Select", Tool::Select, &icons::SELECT))
        .child(with("hand", "Move and bend", Tool::Hand, &icons::HAND))
}

/// Colors for the letters, and the end of the text.
fn typing(look: Look, skin: Skin) -> El {
    let done = button(
        skin,
        "done",
        "Done",
        false,
        text("Done").font(type_::LABEL).color(skin.accent()),
    );
    colors(look, skin).child(done.on_press(|s: &mut State| push(s, Input::Leave)))
}

fn corner(look: Look, skin: Skin, open: bool) -> El {
    let undo = does(skin, "undo", "Undo", &icons::UNDO, Input::Undo);
    let redo = does(skin, "redo", "Redo", &icons::REDO, Input::Redo);
    let faint = |e: El, on: bool| e.opacity(if on { 1.0 } else { 0.3 });
    let more = button(skin, "more", "More", open, sign(skin, open, &icons::MORE)).on_press(
        |s: &mut State| {
            let mut l = s.link.borrow_mut();
            l.open = (l.open != Some(Open::Menu)).then_some(Open::Menu);
            l.wake();
        },
    );
    let all = row()
        .child(faint(undo, look.can_undo))
        .child(faint(redo, look.can_redo))
        .child(more);
    float(skin, "corner", all)
}

/// What belongs to the tool in use, and how many rows that is.
fn panel(look: Look, skin: Skin) -> Option<(usize, El)> {
    let below = |first: El| col().items_center().child(first);
    Some(match look.tool {
        Tool::Brush => (
            3,
            below(nibs(look, skin))
                .child(colors(look, skin))
                .child(widths(look, skin)),
        ),
        Tool::Arrow => (2, below(colors(look, skin)).child(widths(look, skin))),
        Tool::Text | Tool::Card | Tool::Ask => (
            3,
            below(kinds(look, skin))
                .child(colors(look, skin))
                .child(widths(look, skin)),
        ),
        Tool::Eraser => (1, eraser(look, skin)),
        Tool::Select | Tool::Hand | Tool::Pipette => return None,
    })
}

fn nibs(look: Look, skin: Skin) -> El {
    let nib = |key: &'static str, name, i, n: Nib| {
        button(skin, key, name, look.nib == n, sign(skin, look.nib == n, i))
            .on_press(move |s: &mut State| push(s, Input::Nib(n)))
    };
    let follows = button(
        skin,
        "pressure",
        "Thinner when quick",
        look.pressure,
        sign(skin, look.pressure, &icons::PRESSURE),
    );
    row()
        .child(nib("pen", "Pen", &icons::PEN, Nib::Pen))
        .child(nib("marker", "Marker", &icons::MARKER, Nib::Marker))
        .child(nib("glow", "Pen that glows", &icons::GLOW, Nib::Glow))
        .child(follows.on_press(move |s: &mut State| push(s, Input::UsePressure(!look.pressure))))
        .child(does(
            skin,
            "pipette",
            "Take a color",
            &icons::PIPETTE,
            Input::Use(Tool::Pipette),
        ))
}

fn kinds(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, name, i, t: Tool| {
        button(
            skin,
            key,
            name,
            look.tool == t,
            sign(skin, look.tool == t, i),
        )
        .on_press(move |s: &mut State| push(s, Input::Use(t)))
    };
    // Only where somebody has a table with agents.
    let ask = (look.table || look.visits)
        .then(|| kind("ask", "Question to agents", &icons::ASK, Tool::Ask));
    row()
        .child(kind("plain", "Text", &icons::TEXT, Tool::Text))
        .child(kind("card", "Card", &icons::CARD, Tool::Card))
        .children(ask)
}

fn colors(look: Look, skin: Skin) -> El {
    let names = NAMES[usize::from(look.pen() == MARKER)];
    let one = |(i, c): (usize, [u8; 4])| {
        let on = look.color == c;
        button(
            skin,
            format!("color-{i}"),
            names[i],
            on,
            dot(24.0, solid(look, c)),
        )
        .on_press(move |s: &mut State| push(s, Input::Color(i as u8)))
    };
    row().children(look.palette().into_iter().enumerate().map(one))
}

fn widths(look: Look, skin: Skin) -> El {
    const SIZES: [&str; 6] = ["Finest", "Fine", "Medium", "Broad", "Broader", "Broadest"];
    let letters = matches!(look.tool, Tool::Text | Tool::Card | Tool::Ask);
    let one = |(i, w): (usize, f64)| {
        let inside = if letters {
            text("A")
                .font(rune::TextStyle::new(11.0 + 3.0 * i as f32, 600.0))
                .color(skin.ink())
        } else {
            dot((w * 0.75).clamp(3.0, LARGEST), skin.ink())
        };
        button(
            skin,
            format!("width-{i}"),
            SIZES[i],
            look.width == i,
            inside,
        )
        .on_press(move |s: &mut State| push(s, Input::Size(i as u8)))
    };
    row().children(look.widths().into_iter().enumerate().map(one))
}

fn eraser(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, name, i, parts: bool| {
        button(
            skin,
            key,
            name,
            look.parts == parts,
            sign(skin, look.parts == parts, i),
        )
        .on_press(move |s: &mut State| push(s, Input::Parts(parts)))
    };
    let size = |(i, _): (usize, &f64)| {
        let across = [10.0, 17.0, 26.0][i];
        let inside = el()
            .size(across, across)
            .radius(14.0)
            .border(1.5, skin.ink());
        button(
            skin,
            format!("eraser-{i}"),
            ["Small", "Medium", "Large"][i],
            look.eraser == i,
            inside,
        )
        .on_press(move |s: &mut State| push(s, Input::Size(i as u8)))
    };
    row()
        .child(kind("whole", "Whole strokes", &icons::WHOLE, false))
        .child(kind("parts", "Only what is touched", &icons::PARTS, true))
        .children(ERASERS_PT.iter().enumerate().map(size))
}

fn chosen(look: Look, skin: Skin) -> (usize, El) {
    if look.locked {
        return (
            1,
            does(skin, "unlock", "Unlock", &icons::LOCK, Input::Lock(false)),
        );
    }
    let group = match look.grouped {
        true => does(
            skin,
            "group",
            "Ungroup",
            &icons::UNGROUP,
            Input::Group(false),
        ),
        false => does(skin, "group", "Group", &icons::GROUP, Input::Group(true)),
    };
    let first = row()
        .child(does(
            skin,
            "thinner",
            "Thinner",
            &icons::THINNER,
            Input::Width(false),
        ))
        .child(does(
            skin,
            "thicker",
            "Thicker",
            &icons::THICKER,
            Input::Width(true),
        ))
        .child(does(
            skin,
            "front",
            "To the front",
            &icons::FRONT,
            Input::Front(true),
        ))
        .child(does(
            skin,
            "back",
            "To the back",
            &icons::BACK,
            Input::Front(false),
        ))
        .child(group)
        .child(does(
            skin,
            "lock",
            "Lock",
            &icons::UNLOCK,
            Input::Lock(true),
        ));
    let cards = look.words.then(|| {
        button(
            skin,
            "into-cards",
            "Make a card",
            false,
            sign(skin, false, &icons::CARD),
        )
        .on_press(|s: &mut State| act(s, Act::IntoCards))
    });
    let last = row()
        .children(cards)
        .child(does(skin, "copy", "Copy", &icons::COPY, Input::Copy))
        .child(does(
            skin,
            "delete",
            "Delete",
            &icons::DELETE,
            Input::Delete,
        ))
        .child(does(
            skin,
            "nothing",
            "Choose nothing",
            &icons::CLOSE,
            Input::Leave,
        ));
    (
        3,
        col()
            .items_center()
            .child(first)
            .child(colors(look, skin))
            .child(last),
    )
}

const MENU: f32 = 232.0;

type Action = fn(&mut State, &mut Tx);

fn menu(look: Look, skin: Skin) -> El {
    let item = |name: &'static str, on: bool, action: Action| {
        let e = row()
            .key(name)
            .role("menuitem")
            .label(name)
            .size(MENU, CELL)
            .items_center()
            .px(12.0)
            .radius(12.0)
            .child(text(name).font(type_::BODY).color(skin.ink()));
        if !on {
            return e.opacity(0.35);
        }
        e.on_press(move |s: &mut State, tx: &mut Tx| {
            s.link.borrow_mut().open = None;
            action(s, tx);
        })
    };
    let pattern = |key: &'static str, name, p: Pattern| {
        let on = look.pattern == p;
        let label =
            text(name)
                .font(type_::LABEL)
                .color(if on { skin.accent() } else { skin.ink() });
        let e = button(skin, key, name, on, label).size(MENU / 4.0, CELL);
        e.on_press(move |s: &mut State| act(s, Act::Pattern(p)))
    };
    let dark = if look.dark {
        "White paper"
    } else {
        "Dark paper"
    };
    col()
        .role("menu")
        .child(item("Show everything", true, |s, _| {
            push(s, Input::Go(View::All))
        }))
        .child(item("Paste", look.can_paste, |s, _| {
            push(s, Input::Paste(false))
        }))
        .child(item(dark, true, |s, _| {
            let dark = s.link.borrow().look.dark;
            act(s, Act::Dark(!dark));
        }))
        .child(
            row()
                .child(pattern("no-pattern", "Plain", Pattern::None))
                .child(pattern("lines", "Lines", Pattern::Lines))
                .child(pattern("squares", "Grid", Pattern::Squares))
                .child(pattern("dots", "Dots", Pattern::Dots)),
        )
}

/// What went wrong, until it is touched.
fn told(note: &str, window: [f32; 2], y: f32, skin: Skin) -> El {
    let words = text(note.to_string())
        .font(type_::BODY)
        .color(skin.ink())
        .w(window[0] - 4.0 * EDGE);
    let box_ = float(skin, "note", words.max_lines(6))
        .role("button")
        .label("Close this message");
    let e = box_.on_press(|s: &mut State| {
        let mut l = s.link.borrow_mut();
        l.note = None;
        l.wake();
    });
    at_bottom(e, window, y)
}
