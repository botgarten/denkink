//! What is in the bar and the panels above it.

use crate::board::{Act, FORMS, Look, TextShape};
use crate::brand::{self, color};
use crate::controls::{
    BELOW, Controls, FIND, FOOT, GAP, HEAD, HIT, ITEM, LIST, Naming, Open, PADDING, Panel, ROW,
    RULE, STRIP,
};
use crate::controls::{Rect, Seen};
use crate::cursor::ERASERS_PT;
use crate::icons;
use crate::input::{Input, Inside, Tool, View};
use crate::settings::{MARKER, Nib};
use crate::wheel;
use crate::{State, act, push};
use backend_capsule::Pattern;
use rune::tok::type_;
use rune::{
    Color, Cursor, Drag, El, Icon, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, el, icon, row,
    text, text_input,
};
use std::time::Instant;

/// The widths as they are shown in the bar, where the thickest does not fit.
const LARGEST: f64 = 22.0;

pub use crate::skin::Skin;
use crate::skin::{self, words};

/// The title bar. The buttons of the window lie on its left end. `paper`: its color, if it is over the canvas.
/// On other systems they lie on the right. `beside`: how much room they take.
pub fn strip(skin: Skin, title: &str, width: f32, beside: f32, paper: Option<Color>) -> El {
    let name = text(title.to_string()).font(type_::LABEL);
    let bar = col()
        .key("strip")
        .size(width, STRIP)
        .absolute(0.0, 0.0)
        .cursor(Cursor::Default)
        .window_drag()
        .child(
            row()
                .size(width, STRIP - 1.0)
                .px(beside.max(84.0))
                .center()
                .child(name.color(skin.pale()).max_lines(1).min_w(0.0)),
        );
    let Some(paper) = paper else {
        return bar;
    };
    // Where strokes end.
    bar.fill(paper)
        .child(el().size(width, 1.0).fill(skin.edge()))
}

fn does(skin: Skin, key: &'static str, help: [&str; 2], i: &'static Icon, e: Input) -> El {
    skin.button(key, help, false, skin.sign(i))
        .on_press(move |s: &mut State| push(s, e))
}

fn rgba([r, g, b, a]: [u8; 4]) -> Color {
    Color::srgba_u8(r, g, b, a)
}

fn dot(size: f64, c: Color) -> El {
    let size = size as f32;
    el().size(size, size).radius(size / 2.0).fill(c)
}

fn cells() -> El {
    row().gap(GAP).items_center()
}

/// Strong enough to be seen on a button, whatever shines through on paper.
fn solid(look: Look, c: [u8; 4]) -> Color {
    let part = |v: u8| if c[3] < 255 { v - (v / 12) } else { v };
    let c = [part(c[0]), part(c[1]), part(c[2]), 255];
    rgba(if c[3] == 255 && look.pen() != MARKER {
        look.shown(c)
    } else {
        c
    })
}

pub fn tools(look: Look, images: bool, skin: Skin) -> El {
    let ink = solid(look, look.color);
    let brush = match look.nib {
        Nib::Marker => el().size(20.0, 11.0).radius(3.0).fill(ink),
        // As it looks on paper.
        Nib::Glow => {
            let size = look.width_pt().min(LARGEST * 0.6);
            dot(size, ink).shadow(0.0, 9.0, ink)
        }
        Nib::Pen => dot(look.width_pt().min(LARGEST), ink),
    };
    // Pressed again, a tool shows what it can be set to.
    let tool = |key: &'static str, help, tool, inside: El| {
        skin.button(key, help, look.tool == tool, inside)
            .on_press(move |s: &mut State| {
                if look.tool != tool || look.typing {
                    s.0.borrow_mut().controls.close();
                    push(s, Input::Use(tool));
                } else if look.folded {
                    // Shows again what can be done with what is chosen.
                    push(s, Input::Use(tool));
                } else if !matches!(tool, Tool::Select | Tool::Hand) {
                    s.0.borrow_mut().controls.toggle(Open::Tool);
                }
            })
    };
    let brush = match look.tool {
        Tool::Text | Tool::Card | Tool::Ask | Tool::Arrow => dot(9.0, skin.ink()),
        _ => brush,
    };
    let sign = |tool, i| skin.sign_if(look.tool == tool, i);
    let dashed = look.tool == Tool::Arrow && look.dashed == Some(true);
    let arrow = if dashed {
        &icons::DASHED
    } else {
        &icons::ARROW
    };
    let undo = skin.button("undo", ["Undo", "U"], false, skin.sign(&icons::UNDO));
    cells()
        .child(tool("brush", ["Brush", "B"], Tool::Brush, brush))
        .child(tool(
            "eraser",
            ["Eraser", "E"],
            Tool::Eraser,
            sign(Tool::Eraser, &icons::ERASER),
        ))
        .child(match look.tool {
            Tool::Card => tool(
                "text",
                ["Card", "W"],
                Tool::Card,
                sign(Tool::Card, &icons::CARD),
            ),
            Tool::Ask => tool(
                "text",
                ["Question to agents", "W"],
                Tool::Ask,
                sign(Tool::Ask, &icons::ASK),
            ),
            _ => tool(
                "text",
                ["Text", "W"],
                Tool::Text,
                sign(Tool::Text, &icons::TEXT),
            ),
        })
        .child(tool(
            "arrow",
            ["Arrow", "A"],
            Tool::Arrow,
            sign(Tool::Arrow, arrow),
        ))
        .children(images.then(|| {
            let help = ["Insert an image", "⇧⌘I"];
            skin.button("image", help, false, skin.sign(&icons::PICTURE))
                .on_press(crate::choose_images)
        }))
        .child(tool(
            "select",
            ["Select", "V"],
            Tool::Select,
            sign(Tool::Select, &icons::SELECT),
        ))
        .child(tool(
            "hand",
            ["Move and bend", "D"],
            Tool::Hand,
            sign(Tool::Hand, &icons::HAND),
        ))
        .child(
            undo.opacity(if look.can_undo { 1.0 } else { 0.3 })
                .on_press(|s: &mut State| push(s, Input::Undo)),
        )
        .child(
            skin.button("more", ["More", ""], false, skin.sign(&icons::MORE))
                .on_press(|s: &mut State| s.0.borrow_mut().controls.toggle(Open::Menu)),
        )
}

pub fn panel(p: Panel, s: &Seen, c: &Controls, skin: Skin) -> El {
    match p {
        Panel::Brush => brush(s.look, skin),
        Panel::Letters(choice, sizes) => col()
            .gap(GAP)
            .children(choice.then(|| kinds(s.look, skin)))
            .child(colors(s.look, false, skin))
            .children(sizes.then(|| widths(s.look, skin)))
            .children((sizes && !choice).then(|| forms(skin))),
        Panel::Question => kinds(s.look, skin),
        Panel::Eraser => eraser(s.look, skin),
        Panel::Chosen => chosen(s.look, skin),
        Panel::Fill(_) => fill(s.look, skin),
        Panel::Locked => does(
            skin,
            "unlock",
            ["Unlock", "⇧⌘L"],
            &icons::LOCK,
            Input::Lock(false),
        ),
        Panel::Colors => col()
            .items_center()
            .gap(BELOW)
            .child(turning(s, c, skin))
            .child(colors(s.look, true, skin)),
        Panel::Menu(at) => menu(s, at.is_some(), skin),
        Panel::Paper => paper(s.look, skin),
        Panel::Layers => layers(s, c.naming.as_ref(), skin),
        Panel::Marks(_) => marks(s, c, skin),
        Panel::Search(_) => search(s, skin),
        Panel::Crew(_) => crate::seats::crew(s, c, skin),
        Panel::Helper(_) => crate::seats::helper(s, c, skin),
        Panel::People(_) => crate::people::panel(s.people, c, s.name, skin),
        Panel::Gallery | Panel::Keys => el(),
    }
}

/// The six of the pen, and the wheel for any other. `open`: that is above them.
fn colors(look: Look, open: bool, skin: Skin) -> El {
    let marker = look.paints() == MARKER;
    let palette = look.palette();
    let swatch = |(i, &c): (usize, &[u8; 4])| {
        let number = (i + 1).to_string();
        let on = look.current() == Some(c);
        let shown = if marker {
            // Strong enough to be seen on a button.
            rgba([c[0] - c[0] / 12, c[1] - c[1] / 12, c[2] - c[2] / 12, 255])
        } else {
            rgba(look.shown(c))
        };
        skin.button(
            format!("color-{i}"),
            [look.names()[i], number.as_str()],
            on,
            dot(20.0, shown),
        )
        .on_press(move |s: &mut State| push(s, Input::Color(i as u8)))
    };
    cells()
        .children(palette.iter().enumerate().map(swatch))
        .child(any_color(look, open, skin))
}

/// A text or a card, or a question if there is a table with somebody to ask.
fn kinds(look: Look, skin: Skin) -> El {
    let kind = |key, name, tool, i| {
        let on = look.tool == tool;
        skin.button(key, [name, "W"], on, skin.sign_if(on, i))
            .on_press(move |s: &mut State| push(s, Input::Use(tool)))
    };
    cells()
        .child(kind("a-text", "Text", Tool::Text, &icons::TEXT))
        .child(kind("a-card", "Card", Tool::Card, &icons::CARD))
        .children(
            (look.table || look.visits)
                .then(|| kind("a-question", "Question to agents", Tool::Ask, &icons::ASK)),
        )
}

fn widths(look: Look, skin: Skin) -> El {
    let all = look.widths();
    let most = all[5];
    let width = |(i, &w): (usize, &f64)| {
        let name = format!("{w} points");
        let inside = match look.pen() {
            2 => text("A")
                .font(rune::TextStyle::new((10.0 + w * 0.24) as f32, 500.0))
                .color(skin.ink()),
            MARKER => {
                let h = (4.0 + w / most * 18.0) as f32;
                el().size(22.0, h).radius(3.0).fill(skin.ink())
            }
            _ => dot(w.min(LARGEST + 6.0), skin.ink()),
        };
        skin.button(
            format!("width-{i}"),
            [&name, "+ -"],
            i == look.width,
            inside,
        )
        .on_press(move |s: &mut State| push(s, Input::Size(i as u8)))
    };
    // As wide as the colors above them.
    cells()
        .w_full()
        .justify_between()
        .children(all.iter().enumerate().map(width))
}

fn any_color(look: Look, open: bool, skin: Skin) -> El {
    let on = open || wheel::own(&look).is_some();
    let help = [if open { "Back" } else { "Any color" }, ""];
    skin.button("colors", help, on, wheel::sign(&look, 22.0))
        .on_press(move |s: &mut State| {
            let back = (!look.chosen && !look.typing).then_some(Open::Tool);
            s.0.borrow_mut().controls.open = if open { back } else { Some(Open::Colors) };
        })
}

fn turning(s: &Seen, c: &Controls, skin: Skin) -> El {
    let look = s.look;
    let size = crate::controls::wheel(s.window);
    wheel::view(&c.wheel, &look, size, skin).on_drag(move |s: &mut State, d: &mut Drag, _| {
        let l = &mut *s.0.borrow_mut();
        if let Some(ink) = l.controls.wheel.drag(&look, d) {
            // Only the last one of a picture is seen.
            l.queue.pop_if(|e| matches!(e.1, Input::Ink(_)));
            l.queue.push((Instant::now(), ink));
        }
    })
}

fn brush(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, help, i, nib: Nib| {
        skin.button(key, help, look.nib == nib, skin.sign_if(look.nib == nib, i))
            .on_press(move |s: &mut State| push(s, Input::Nib(nib)))
    };
    let mut head = cells().w_full();
    if look.tool == Tool::Brush {
        head = head
            .child(kind("pen", ["Pen", "B"], &icons::PEN, Nib::Pen))
            .child(kind("marker", ["Marker", "M"], &icons::MARKER, Nib::Marker))
            .child(kind("glow", ["Glowing pen", "S"], &icons::GLOW, Nib::Glow));
    }
    if look.tool == Tool::Arrow {
        head = head.children(lines(look, skin));
    }
    if look.tool == Tool::Brush && look.nib != Nib::Marker {
        let help = [
            "Lines get thicker when you press, thinner when you hurry",
            "",
        ];
        let on = look.pressure;
        head = head.child(
            skin.button("pressure", help, on, skin.sign_if(on, &icons::PRESSURE))
                .on_press(move |s: &mut State| push(s, Input::UsePressure(!on))),
        );
    }
    let pick = skin
        .button(
            "pipette",
            ["Take a color", "I"],
            false,
            skin.sign(&icons::PIPETTE),
        )
        .on_press(|s: &mut State| {
            s.0.borrow_mut().controls.close();
            push(s, Input::Use(Tool::Pipette));
        });
    let head = head.child(el().grow(1.0)).child(pick);
    col()
        .gap(GAP)
        .child(head)
        .child(colors(look, false, skin))
        .child(widths(look, skin))
}

/// Of an arrow: whole, or with gaps.
fn lines(look: Look, skin: Skin) -> Vec<El> {
    let kind = |(key, name, i, dashed): (&'static str, &str, &'static rune::Icon, bool)| {
        let on = look.dashed == Some(dashed);
        skin.button(key, [name, "A"], on, skin.sign_if(on, i))
            .on_press(move |s: &mut State| push(s, Input::Dashed(dashed)))
    };
    let all = [
        ("whole-arrow", "Arrow", &icons::ARROW, false),
        ("dashed-arrow", "Dashed arrow", &icons::DASHED, true),
    ];
    all.into_iter().map(kind).collect()
}

fn eraser(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, help, i, parts: bool| {
        skin.button(
            key,
            help,
            look.parts == parts,
            skin.sign_if(look.parts == parts, i),
        )
        .on_press(move |s: &mut State| push(s, Input::Parts(parts)))
    };
    let size = |(i, _): (usize, &f64)| {
        let inside = el()
            .size([8.0, 14.0, 22.0][i], [8.0, 14.0, 22.0][i])
            .radius(12.0)
            .border(1.5, skin.ink());
        let help = [["Small", "Medium", "Large"][i], "+ -"];
        skin.button(format!("eraser-{i}"), help, look.eraser == i, inside)
            .on_press(move |s: &mut State| push(s, Input::Size(i as u8)))
    };
    cells()
        .child(kind("whole", ["Whole strokes", ""], &icons::WHOLE, false))
        .child(kind(
            "parts",
            ["Only what is touched", ""],
            &icons::PARTS,
            true,
        ))
        .children(ERASERS_PT.iter().enumerate().map(size))
}

/// What is inside of a shape, and its color once there is something.
fn fill(look: Look, skin: Skin) -> El {
    let now = look.fill.flatten();
    let kind = |key: &'static str, name, i, on: bool, what: Inside| {
        skin.button(key, [name, "C"], on, skin.sign_if(on, i))
            .on_press(move |s: &mut State| push(s, Input::Fill(what)))
    };
    let hatch = now.map(|f| f.hatch);
    let (none, plain, lines) = (hatch.is_none(), hatch == Some(false), hatch == Some(true));
    let kinds = cells()
        .child(kind("empty", "Empty", &icons::EMPTY, none, Inside::Nothing))
        .child(kind("plain", "Color", &icons::FILL, plain, Inside::Color))
        .child(kind(
            "hatch",
            "Hatching",
            &icons::HATCH,
            lines,
            Inside::Hatching,
        ));
    let Some(f) = now else { return kinds };
    let swatch = |(i, c): (usize, &[u8; 4])| {
        let name = ["Ink", "Pink", "Orange", "Green", "Blue", "Violet"][i];
        let on = f.color == Some([c[0], c[1], c[2]]);
        let inside = dot(20.0, rgba(look.shown(*c)));
        skin.button(format!("inside-{i}"), [name, ""], on, inside)
            .on_press(move |s: &mut State| push(s, Input::FillColor(i as u8)))
    };
    let colors = crate::cursor::COLORS.iter().enumerate().map(swatch);
    col()
        .gap(GAP)
        .items_center()
        .child(kinds)
        .child(cells().children(colors))
}

/// What the text that is being written goes along.
fn forms(skin: Skin) -> El {
    let form = |(key, name, i, shape): (&'static str, &'static str, &'static Icon, TextShape)| {
        skin.button(key, [name, ""], false, skin.sign(i))
            .on_press(move |s: &mut State| crate::act(s, Act::Bend(shape)))
    };
    let all = FORMS.into_iter().filter(|f| f.3 != TextShape::Along);
    cells().w_full().children(all.map(form))
}

fn chosen(look: Look, skin: Skin) -> El {
    let group = if look.grouped {
        does(
            skin,
            "group",
            ["Ungroup", "⇧⌘G"],
            &icons::UNGROUP,
            Input::Group(false),
        )
    } else {
        does(
            skin,
            "group",
            ["Group", "⌘G"],
            &icons::GROUP,
            Input::Group(true),
        )
    };
    // Only for what goes around something.
    let inside = look.fill.map(|f| {
        let sign = skin.sign(match f {
            None => &icons::EMPTY,
            Some(f) if f.hatch => &icons::HATCH,
            Some(_) => &icons::FILL,
        });
        skin.button("fill", ["Color inside", "C"], f.is_some(), sign)
            .on_press(|s: &mut State| s.0.borrow_mut().controls.open = Some(Open::Fill))
    });
    let first = cells()
        .w_full()
        .child(does(
            skin,
            "thinner",
            ["Thinner", "-"],
            &icons::THINNER,
            Input::Width(false),
        ))
        .child(does(
            skin,
            "thicker",
            ["Thicker", "+"],
            &icons::THICKER,
            Input::Width(true),
        ))
        .child(el().grow(1.0))
        .children(inside)
        .child(does(
            skin,
            "copy",
            ["Copy", "⌘C"],
            &icons::COPY,
            Input::Copy,
        ))
        .child(does(
            skin,
            "delete",
            ["Delete", "⌫"],
            &icons::DELETE,
            Input::Delete,
        ));
    let second = cells()
        .w_full()
        .child(group)
        .child(does(
            skin,
            "lock",
            ["Lock", "⇧⌘L"],
            &icons::UNLOCK,
            Input::Lock(true),
        ))
        .children(look.words.then(|| {
            skin.button("card", ["Make a card", ""], false, skin.sign(&icons::CARD))
                .on_press(|s: &mut State| crate::act(s, Act::IntoCards))
        }))
        .children(look.along.then(|| {
            let (key, name, i, shape) = FORMS[FORMS.len() - 1];
            skin.button(key, [name, ""], false, skin.sign(i))
                .on_press(move |s: &mut State| crate::act(s, Act::Bend(shape)))
        }))
        .children(look.dashed.map(|on| {
            let help = ["Dashed arrow", ""];
            skin.button("dashed", help, on, skin.sign_if(on, &icons::DASHED))
                .on_press(move |s: &mut State| push(s, Input::Dashed(!on)))
        }))
        .child(el().grow(1.0))
        .child(does(
            skin,
            "front",
            ["To the front", "⌘]"],
            &icons::FRONT,
            Input::Front(true),
        ))
        .child(does(
            skin,
            "back",
            ["To the back", "⌘["],
            &icons::BACK,
            Input::Front(false),
        ));
    col()
        .gap(GAP)
        .child(colors(look, false, skin))
        .child(first)
        .child(second)
}

type Action = fn(&mut State, &mut Tx);

fn open(s: &mut State, what: Open) {
    s.0.borrow_mut().controls.show(what);
}

/// Name, keys, whether it needs a file, and what it does. None: a line between groups.
pub const ITEMS: [Option<(&str, &str, bool, Action)>; 21] = [
    Some(("Search…", "⌘F", false, crate::open_search)),
    Some(("Show everything", "F", false, |s, _| {
        push(s, Input::Go(View::All))
    })),
    Some(("Actual size", "0", false, |s, _| {
        push(s, Input::Go(View::Full))
    })),
    Some(("Places", "K", false, |s, _| open(s, Open::Marks))),
    Some(("Layers", "L", false, |s, _| open(s, Open::Layers))),
    Some(("Paper", "P", false, |s, _| open(s, Open::Paper))),
    Some((ALONG, "", false, |s, _| {
        crate::along::turn(&mut s.0.borrow_mut())
    })),
    Some((TABLE, "J", false, |s, _| crate::turn_table(s))),
    Some(("Draw together…", "⇧J", true, |s, _| {
        open(s, Open::People)
    })),
    None,
    Some(("All drawings", "G", true, |s, _| crate::gallery::open(s))),
    Some(("New drawing", "⌘N", true, |s, _| {
        crate::ask(&s.0, crate::Command::New)
    })),
    Some(("Open…", "⌘O", true, crate::choose_file)),
    Some(("Insert image…", "⇧⌘I", true, crate::choose_images)),
    Some(("Save as…", "⇧⌘S", true, crate::save_as)),
    Some((EXPORT, "⇧⌘E", true, crate::save_picture)),
    None,
    Some(("Redo", "⇧U", false, |s, _| push(s, Input::Redo))),
    Some((PASTE, "⌘V", false, |s, _| {
        crate::paste(s, crate::Put::Middle)
    })),
    Some(("Draw with the trackpad", "T", false, |s, tx| {
        crate::use_pad(s, true, tx)
    })),
    Some(("Hide controls", "H", false, |s, _| {
        s.0.borrow_mut().controls.hidden = true
    })),
];
const PASTE: &str = "Paste";
const EXPORT: &str = "Export…";
/// Agents may work where one looks now.
/// Somebody looks at this drawing and says what they think, see `along`.
const ALONG: &str = "Think along…";
const TABLE: &str = "Open a table for agents";

/// `here`: it was opened at a place on the canvas, and what is pasted goes there.
fn menu(s: &Seen, here: bool, skin: Skin) -> El {
    let look = s.look;
    let files = s.files;
    let item = |i: &Option<(&'static str, &'static str, bool, Action)>| {
        let Some((name, keys, file, action)) = *i else {
            let line = el().w_full().h(1.0).fill(skin.edge());
            return el()
                .w_full()
                .h(RULE)
                .py((RULE - 1.0) / 2.0)
                .px(10.0)
                .child(line);
        };
        let shown = match name {
            EXPORT if look.chosen => "Export what is chosen…",
            ALONG => &s.along.0,
            TABLE if look.table => "Close the table",
            TABLE if look.visits => "Go to the table",
            _ => name,
        };
        // These open another panel.
        let more = matches!(name, "Places" | "Layers" | "Paper");
        let mut e = row()
            .key(name)
            .role("menuitem")
            .label(shown)
            .size(ITEM[0], ITEM[1])
            .items_center()
            .px(10.0)
            .radius(8.0)
            .cursor(Cursor::Default)
            .child(
                text(words(shown).to_string())
                    .font(type_::BODY)
                    .color(skin.ink())
                    .grow(1.0),
            )
            .child(
                text(skin::keys(keys).to_string())
                    .font(type_::LABEL)
                    .color(skin.pale()),
            );
        if more {
            e = e.child(icon(&icons::NEXT, 14.0).color(skin.pale()));
        }
        let barred = name == ALONG && !s.along.1;
        if file && !files || barred || name == "Redo" && !look.can_redo {
            return e.opacity(0.35);
        }
        e.hover(skin.quiet())
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.0.borrow_mut().controls.close();
                if here && name == PASTE {
                    return crate::paste_at_menu(s);
                }
                action(s, tx);
            })
    };
    col()
        .role("menu")
        .w_full()
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(ITEMS.iter().map(item))
}

fn paper(look: Look, skin: Skin) -> El {
    let pattern = |i: usize, name: &'static str, p: Pattern| {
        // A small piece of it.
        let (ink, n) = (skin.pale(), 3);
        let mut inside = el().size(22.0, 22.0).radius(4.0).border(1.0, skin.edge());
        for a in 0..n {
            let at = 4.0 + a as f32 * 6.5;
            if matches!(p, Pattern::Lines | Pattern::Squares) {
                inside = inside.child(el().absolute(1.0, at).size(20.0, 1.0).fill(ink));
            }
            if p == Pattern::Squares {
                inside = inside.child(el().absolute(at, 1.0).size(1.0, 20.0).fill(ink));
            }
            if p == Pattern::Dots {
                let dots = (0..n).map(|b| {
                    let x = 4.0 + b as f32 * 6.5;
                    el().absolute(x, at).size(2.0, 2.0).radius(1.0).fill(ink)
                });
                inside = inside.children(dots);
            }
        }
        skin.button(
            format!("pattern-{i}"),
            [name, ""],
            look.pattern == p,
            inside,
        )
        .on_press(move |s: &mut State| act(s, Act::Pattern(p)))
    };
    let dark = look.dark;
    let half = el().size(18.0, 18.0).radius(9.0).fill(if dark {
        Color::WHITE
    } else {
        color(brand::NIGHT)
    });
    let name = if dark { "White paper" } else { "Dark paper" };
    cells()
        .child(pattern(0, "Plain", Pattern::None))
        .child(pattern(1, "Dots", Pattern::Dots))
        .child(pattern(2, "Lines", Pattern::Lines))
        .child(pattern(3, "Squares", Pattern::Squares))
        .child(
            skin.button("dark", [name, "N"], false, half)
                .on_press(move |s: &mut State| act(s, Act::Dark(!dark))),
        )
}

/// The head of a list: back to the menu, its name, and a button that adds something.
fn head(skin: Skin, name: &'static str, key: &'static str, help: [&str; 2], list: Open) -> El {
    row()
        .w_full()
        .h(HEAD)
        .items_center()
        .gap(2.0)
        .child(
            skin.small(format!("{key}-back"), ["Back", ""], &icons::BEFORE)
                .on_press(|s: &mut State| open(s, Open::Menu)),
        )
        .child(text(name).font(type_::LABEL).color(skin.pale()).grow(1.0))
        .child(
            skin.small(key.into(), help, &icons::PLUS)
                .on_press(move |s: &mut State, tx: &mut Tx| crate::add_to(s, list, tx)),
        )
}

/// A name, or the field for another one.
pub fn name_or_field(shown: &str, naming: bool, edit: &TextEdit, on: bool, skin: Skin) -> El {
    let style = type_::BODY;
    if naming {
        return el()
            .grow(1.0)
            .min_w(0.0)
            .px(6.0)
            .py(3.0)
            .radius(6.0)
            .fill(skin.quiet())
            .child(
                text_input(edit, style)
                    .key("name")
                    .color(skin.ink())
                    .caret(skin.accent(), skin.chosen())
                    .w_full()
                    .single_line()
                    .on_edit(|s: &mut State| &mut s.1.name)
                    .on_submit(|s: &mut State, _| crate::end_naming(s)),
            );
    }
    let ink = if on { skin.ink() } else { skin.pale() };
    text(shown.to_string())
        .font(style)
        .color(ink)
        .grow(1.0)
        .min_w(0.0)
        .max_lines(1)
}

fn list(rows: Vec<El>) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(rows)
}

/// The keys that do the same as the buttons.
/// What is on or off.
pub fn switch(
    key: &'static str,
    shown: &'static str,
    on: bool,
    does: fn(bool) -> Act,
    height: f32,
    skin: Skin,
) -> El {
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
        .h(height)
        .px(10.0)
        .items_center()
        .radius(8.0)
        .cursor(Cursor::Default)
        .hover(skin.quiet())
        .on_press(move |s: &mut State| act(s, does(!on)))
        .child(text(shown).font(type_::BODY).color(skin.ink()).grow(1.0))
        .child(slot)
}

fn foot(keys: &'static str, skin: Skin) -> El {
    row().w_full().h(FOOT).items_center().center().child(
        text(skin::keys(keys).to_string())
            .font(type_::LABEL)
            .color(skin.pale())
            .max_lines(1),
    )
}

fn line(key: String, on: bool, skin: Skin) -> El {
    let e = row()
        .key(key)
        .w(LIST - 2.0 * PADDING)
        .h(ROW)
        .items_center()
        .gap(2.0)
        .px(4.0)
        .radius(8.0)
        .cursor(Cursor::Default)
        .hover(skin.quiet());
    if on {
        e.fill(skin.chosen()).hover(skin.chosen())
    } else {
        e
    }
}

fn layers(s: &Seen, naming: Option<&Naming>, skin: Skin) -> El {
    let (doc, look) = (s.doc, s.look);
    let row = |l: &crate::doc::Layer| {
        let (id, on, seen) = (l.id, l.id == doc.active, l.visible);
        let named = naming == Some(&Naming::Layer(id));
        let eye = if seen { &icons::EYE } else { &icons::HIDDEN };
        let help = if seen { "Hide" } else { "Show" };
        let mut e = line(format!("layer-{id}"), on, skin)
            .role("button")
            .label(l.name.clone())
            .on_press(move |s: &mut State| {
                if !named {
                    act(s, Act::UseLayer(id));
                }
            })
            .child(
                skin.small(format!("eye-{id}"), [help, "Space"], eye)
                    .on_press(move |s: &mut State| act(s, Act::ShowLayer(id, !seen))),
            )
            .child(name_or_field(&l.name, named, s.name, seen, skin));
        let button = |key: &str, help: [&str; 2], i: &'static Icon, a: Act| {
            skin.small(format!("layer-{key}-{id}"), help, i)
                .on_press(move |s: &mut State| act(s, a.clone()))
        };
        if look.chosen && !look.locked {
            e = e.child(button(
                "into",
                ["Put what is chosen here", if on { "⇧↩" } else { "" }],
                &icons::INTO,
                Act::IntoLayer(id),
            ));
        }
        if on && !named {
            let name = l.name.clone();
            e = e.child(
                skin.small(format!("layer-name-{id}"), ["Rename", "↩"], &icons::PEN)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        crate::begin_naming(s, Naming::Layer(id), &name, tx);
                    }),
            );
            if doc.layers.len() > 1 {
                e = e
                    .child(button(
                        "up",
                        ["Up", "⌥↑"],
                        &icons::UP,
                        Act::MoveLayer(id, true),
                    ))
                    .child(button(
                        "down",
                        ["Down", "⌥↓"],
                        &icons::DOWN,
                        Act::MoveLayer(id, false),
                    ))
                    .child(button(
                        "remove",
                        ["Delete with its strokes", "⌫"],
                        &icons::DELETE,
                        Act::RemoveLayer(id),
                    ));
            }
        }
        e
    };
    col()
        .w_full()
        .h_full()
        .child(head(
            skin,
            "Layers",
            "add-layer",
            ["New layer", "+"],
            Open::Layers,
        ))
        // The uppermost first, as they lie.
        .child(list(doc.layers.iter().rev().map(row).collect()))
        .child(foot("⌥↑↓ sort  ↩ name  Space hide  ⌫ delete", skin))
}

fn marks(s: &Seen, c: &Controls, skin: Skin) -> El {
    let doc = s.doc;
    let row = |(i, m): (usize, &crate::doc::Mark)| {
        let named = c.naming == Some(Naming::Mark(i));
        let on = c.mark == Some(i);
        let old = m.name.clone();
        let button = |key: &str, help: [&str; 2], sign: &'static Icon, a: Act| {
            skin.small(format!("mark-{key}-{i}"), help, sign)
                .on_press(move |s: &mut State| act(s, a.clone()))
        };
        let number = if i < 9 {
            (i + 1).to_string()
        } else {
            String::new()
        };
        let number = text(number).font(type_::LABEL).color(skin.pale());
        let mut e = line(format!("mark-{i}"), on, skin)
            .role("button")
            .label(m.name.clone())
            .on_press(move |s: &mut State| {
                if !named {
                    act(s, Act::GoToMark(i));
                }
            })
            .child(el().w(20.0).center().child(number))
            .child(name_or_field(&m.name, named, s.name, true, skin));
        if named {
            return e;
        }
        e = e.child(
            skin.small(format!("mark-name-{i}"), ["Rename", "↩"], &icons::PEN)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    crate::begin_naming(s, Naming::Mark(i), &old, tx);
                }),
        );
        if on && doc.marks.len() > 1 {
            let (up, down) = (Act::MoveMark(i, true), Act::MoveMark(i, false));
            e = e
                .child(button("up", ["Up", "⌥↑"], &icons::UP, up))
                .child(button("down", ["Down", "⌥↓"], &icons::DOWN, down));
        }
        let forget = Act::RemoveMark(i);
        e.child(button("remove", ["Forget", "⌫"], &icons::DELETE, forget))
    };
    let rows: Vec<El> = if doc.marks.is_empty() {
        let hint = "Press + to remember what you see now.";
        vec![
            el().h(ROW)
                .px(10.0)
                .py(8.0)
                .child(text(hint).font(type_::LABEL).color(skin.pale())),
        ]
    } else {
        doc.marks.iter().enumerate().map(row).collect()
    };
    col()
        .w_full()
        .h_full()
        .child(head(
            skin,
            "Places",
            "add-mark",
            ["Remember this place", "+"],
            Open::Marks,
        ))
        .child(list(rows))
        .children(s.look.flies.map(|on| {
            // Only there if the system is set to reduce motion.
            switch("fly", "Fly between places", on, Act::Fly, ROW, skin)
        }))
        .child(foot("↑↓ fly   ⌥↑↓ sort   ↩ name   ⌫ forget", skin))
}

/// The name of a drawing beside something else.
pub fn short(name: &str) -> String {
    const MOST: usize = 18;
    if name.chars().count() <= MOST {
        return name.into();
    }
    let start: String = name.chars().take(MOST - 1).collect();
    format!("{}…", start.trim_end())
}

/// A find in another drawing, as it looks there.
pub fn peek(s: &Seen, area: Rect, skin: Skin) -> Option<El> {
    let crate::search::Kind::Far(source, spot) = &s.search.chosen()?.kind else {
        return None;
    };
    let [w, h] = crate::controls::peek_picture(area);
    let mut paper = el()
        .size(w, h)
        .radius(9.0)
        .border(1.0, skin.edge())
        .fill(skin.paper());
    let made = s.peek.filter(|p| p.source == *source && p.spot == *spot);
    if let Some(px) = made.and_then(|p| p.picture.as_ref()) {
        paper = paper.child(
            el().size(w, h)
                .radius(9.0)
                .pixels_fit(px, rune::SurfaceFit::Fit),
        );
    }
    let at = s.search.at;
    let head = row()
        .w_full()
        .h(HEAD)
        .items_center()
        .gap(8.0)
        .px(8.0)
        .child(icon(&icons::DRAWING, 18.0).color(skin.pale()))
        .child(
            text(source.name.clone())
                .font(TextStyle::new(14.0, 600.0))
                .color(skin.ink())
                .grow(1.0)
                .min_w(0.0)
                .max_lines(1),
        )
        .child(text("↩ open").font(type_::LABEL).color(skin.pale()));
    let inside = col()
        .key("peek-open")
        .role("button")
        .label(format!("Open {}", source.name))
        .w_full()
        .h_full()
        .cursor(Cursor::Default)
        .on_press(move |s: &mut State| crate::go_to_hit(s, at))
        .child(head)
        .child(paper);
    Some(skin.surface("peek", area).child(inside))
}

/// The field, and below it what fits best.
fn search(s: &Seen, skin: Skin) -> El {
    let found = s.search;
    let blue = skin.accent();
    let asked = !s.find.text.trim().is_empty();
    let count = match found.count {
        n if asked && n > 0 && found.seen => format!("{} of {n}", found.at + 1),
        n if asked && n > 0 => n.to_string(),
        _ => String::new(),
    };
    let field = row()
        .w_full()
        .h(FIND[1])
        .items_center()
        .gap(8.0)
        .px(8.0)
        .child(icon(&icons::SEARCH, 19.0).color(skin.pale()))
        .child(
            text_input(s.find, TextStyle::new(16.0, 400.0))
                .key("find")
                .label("Search")
                .color(skin.ink())
                .caret(skin.accent(), skin.chosen())
                .placeholder("Search in all drawings", skin.pale())
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .on_edit(|s: &mut State| &mut s.1.find),
        )
        .child(text(count).font(type_::LABEL).color(skin.pale()));
    let hit = |(i, h): (usize, &crate::search::Hit)| {
        use crate::library::Spot;
        use crate::search::Kind;
        let e = &found.entries[h.entry];
        let (sign, mut about) = match &e.kind {
            Kind::Text(_, layer) => (&icons::TEXT, layer.clone().unwrap_or_default()),
            Kind::Place(_) => (&icons::PLACE, "Place".into()),
            Kind::Layer(_) => (&icons::LAYERS, "Layer".into()),
            Kind::Far(_, Spot::Whole) => (&icons::DRAWING, "Drawing".into()),
            Kind::Far(s, Spot::Text(..)) => (&icons::TEXT, short(&s.name)),
            Kind::Far(s, Spot::Place(_)) => (&icons::PLACE, short(&s.name)),
            Kind::Far(s, Spot::Layer(_)) => (&icons::LAYERS, short(&s.name)),
        };
        if e.hidden {
            about += if about.is_empty() {
                "hidden"
            } else {
                ", hidden"
            };
        }
        let on = i == found.at;
        let marks = h.marks.iter();
        let marks = marks.map(|m| Span::new(m.start, m.end).bold().color(blue));
        let ink = if e.hidden { skin.pale() } else { skin.ink() };
        let name = text(h.shown.clone())
            .font(TextStyle::new(14.0, 400.0))
            .color(ink)
            .spans(marks.collect::<Vec<_>>())
            .grow(1.0)
            .min_w(0.0)
            .max_lines(1);
        let e = row()
            .key(format!("hit-{i}"))
            .role("button")
            .label(h.shown.clone())
            .w_full()
            .h(HIT)
            .items_center()
            .gap(8.0)
            .px(8.0)
            .radius(9.0)
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(move |s: &mut State| crate::go_to_hit(s, i))
            .child(icon(sign, 17.0).color(if on { blue } else { skin.pale() }))
            .child(name)
            .child(
                text(about)
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(1),
            );
        if on {
            e.fill(skin.chosen()).hover(skin.chosen())
        } else {
            e
        }
    };
    let rows = if found.hits.is_empty() {
        let nothing = if !found.ready || found.reading {
            ""
        } else if asked {
            "Nothing like this in any drawing"
        } else {
            "No texts, places or layers yet"
        };
        let nothing = text(nothing).font(type_::BODY).color(skin.pale());
        vec![row().w_full().h(HIT).center().child(nothing)]
    } else {
        found.hits.iter().enumerate().map(hit).collect()
    };
    col()
        .w_full()
        .h_full()
        .child(field)
        .child(el().w_full().h(1.0).fill(skin.edge()))
        .child(el().h(GAP - 1.0))
        .child(list(rows))
        .child(foot("↑↓ look around  ↩ go there  Esc back", skin))
}
