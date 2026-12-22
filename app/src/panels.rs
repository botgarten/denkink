//! What is in the bar and the panels above it.

use crate::board::{Act, Look};
use crate::controls::{
    CELL, Controls, FIELD, FIND, FOOT, GAP, HEAD, HIT, ITEM, LIST, Naming, Open, PADDING, Panel,
    ROW, RULE,
};
use crate::controls::{Rect, Seen};
use crate::cursor::ERASERS_PT;
use crate::icons;
use crate::input::{Input, Tool, View};
use crate::{State, act, push};
use backend_capsule::Pattern;
use rune::tok::type_;
use rune::{
    Color, Cursor, El, Icon, Pixels, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, el, icon,
    oklch, oklcha, row, text, text_input,
};
use std::sync::OnceLock;

/// The widths as they are shown in the bar, where the thickest does not fit.
const LARGEST: f64 = 22.0;

/// The colors of the controls.
#[derive(Clone, Copy)]
pub struct Skin {
    pub dark: bool,
}

impl Skin {
    pub fn ink(self) -> Color {
        if self.dark {
            oklch(0.92, 0.005, 280.0)
        } else {
            oklch(0.32, 0.01, 280.0)
        }
    }

    pub fn pale(self) -> Color {
        oklch(if self.dark { 0.68 } else { 0.55 }, 0.01, 280.0)
    }

    pub fn fill(self) -> Color {
        if self.dark {
            oklch(0.29, 0.008, 280.0)
        } else {
            Color::WHITE
        }
    }

    pub fn quiet(self) -> Color {
        if self.dark {
            oklcha(1.0, 0.0, 0.0, 0.10)
        } else {
            oklcha(0.2, 0.01, 280.0, 0.06)
        }
    }

    pub fn edge(self) -> Color {
        if self.dark {
            oklcha(1.0, 0.0, 0.0, 0.10)
        } else {
            oklcha(0.2, 0.01, 280.0, 0.08)
        }
    }

    pub fn surface(self, key: &'static str, [x, y, w, h]: Rect) -> El {
        let shade = if self.dark { 0.45 } else { 0.10 };
        el().key(key)
            .size(w, h)
            .absolute(x, y)
            .padding(PADDING)
            .radius(14.0)
            .fill(self.fill())
            .border(1.0, self.edge())
            .shadow(4.0, 16.0, oklcha(0.1, 0.01, 280.0, shade))
    }

    fn sign(self, i: &'static Icon) -> El {
        icon(i, 20.0).color(self.ink())
    }

    /// `help`: what it does, and the key that does the same.
    pub fn button(self, key: impl Into<String>, help: [&str; 2], on: bool, inside: El) -> El {
        let e = el()
            .key(key.into())
            .role("button")
            .label(help[0])
            .help(help[0])
            .help_keys([help[1]])
            .help_above()
            .size(CELL, CELL)
            .center()
            .radius(9.0)
            .hover(self.quiet())
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .child(inside);
        if on { e.fill(self.quiet()) } else { e }
    }

    fn does(self, key: &'static str, help: [&str; 2], i: &'static Icon, e: Input) -> El {
        self.button(key, help, false, self.sign(i))
            .on_press(move |s: &mut State| push(s, e))
    }

    fn small(self, key: String, help: [&str; 2], i: &'static Icon) -> El {
        let e = self.button(key, help, false, icon(i, 17.0).color(self.pale()));
        e.size(26.0, 26.0).radius(7.0)
    }
}

fn color([r, g, b, a]: [u8; 4]) -> Color {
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
    color(if c[3] == 255 && look.pen() != 1 {
        look.shown(c)
    } else {
        c
    })
}

pub fn tools(look: Look, skin: Skin) -> El {
    let ink = solid(look, look.color);
    let brush = if look.marker && look.tool != Tool::Text && look.tool != Tool::Arrow {
        el().size(20.0, 11.0).radius(3.0).fill(ink)
    } else {
        dot(look.width_pt().min(LARGEST), ink)
    };
    // Pressed again, a tool shows what it can be set to.
    let tool = |key: &'static str, help, tool, inside: El| {
        skin.button(key, help, look.tool == tool, inside)
            .on_press(move |s: &mut State| {
                if look.tool != tool || look.typing {
                    s.0.borrow_mut().controls.close();
                    push(s, Input::Use(tool));
                } else if !matches!(tool, Tool::Select | Tool::Hand) {
                    s.0.borrow_mut().controls.toggle(Open::Tool);
                }
            })
    };
    let brush = match look.tool {
        Tool::Text | Tool::Arrow => dot(9.0, skin.ink()),
        _ => brush,
    };
    let undo = skin.button("undo", ["Undo", "U"], false, skin.sign(&icons::UNDO));
    cells()
        .child(tool("brush", ["Brush", "B"], Tool::Brush, brush))
        .child(tool(
            "eraser",
            ["Eraser", "E"],
            Tool::Eraser,
            skin.sign(&icons::ERASER),
        ))
        .child(tool(
            "text",
            ["Text", "W"],
            Tool::Text,
            skin.sign(&icons::TEXT),
        ))
        .child(tool(
            "arrow",
            ["Arrow", "A"],
            Tool::Arrow,
            skin.sign(&icons::ARROW),
        ))
        .child(tool(
            "select",
            ["Select", "V"],
            Tool::Select,
            skin.sign(&icons::SELECT),
        ))
        .child(tool(
            "hand",
            ["Move and bend", "D"],
            Tool::Hand,
            skin.sign(&icons::HAND),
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
        Panel::Letters => col()
            .gap(GAP)
            .child(colors(s.look, skin))
            .child(widths(s.look, skin)),
        Panel::Eraser => eraser(s.look, skin),
        Panel::Chosen => chosen(s.look, skin),
        Panel::Locked => skin.does(
            "unlock",
            ["Unlock", "⇧⌘L"],
            &icons::LOCK,
            Input::Lock(false),
        ),
        Panel::Colors => field(),
        Panel::Menu => menu(s, skin),
        Panel::Paper => paper(s.look, skin),
        Panel::Layers => layers(s, c.naming.as_ref(), skin),
        Panel::Marks => marks(s, c, skin),
        Panel::Search(_) => search(s, skin),
        Panel::Gallery => el(),
    }
}

fn colors(look: Look, skin: Skin) -> El {
    const NAMES: [[&str; 6]; 2] = [
        ["Black", "Red", "Orange", "Green", "Blue", "Violet"],
        ["Yellow", "Green", "Blue", "Pink", "Orange", "Violet"],
    ];
    let marker = look.pen() == 1 && !look.chosen;
    let palette = if look.chosen {
        crate::cursor::COLORS
    } else {
        look.palette()
    };
    let swatch = |(i, &c): (usize, &[u8; 4])| {
        let number = (i + 1).to_string();
        let mut name = NAMES[usize::from(marker)][i];
        if look.dark && name == "Black" {
            name = "White";
        }
        let on = !look.chosen && c == look.color;
        let shown = if marker {
            solid(look, c)
        } else {
            color(look.shown(c))
        };
        skin.button(
            format!("color-{i}"),
            [name, number.as_str()],
            on,
            dot(20.0, shown),
        )
        .on_press(move |s: &mut State| push(s, Input::Color(i as u8)))
    };
    cells().children(palette.iter().enumerate().map(swatch))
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
            1 => {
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
    cells().children(all.iter().enumerate().map(width))
}

fn any_color(skin: Skin) -> El {
    skin.button(
        "colors",
        ["Any color", ""],
        false,
        icon(&icons::COLORS, 20.0),
    )
    .on_press(|s: &mut State| s.0.borrow_mut().controls.open = Some(Open::Colors))
}

fn brush(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, help, i, marker: bool| {
        skin.button(key, help, look.marker == marker, skin.sign(i))
            .on_press(move |s: &mut State| push(s, Input::Marker(marker)))
    };
    let mut head = cells().w_full();
    if look.tool == Tool::Brush {
        head = head
            .child(kind("pen", ["Pen", "B"], &icons::PEN, false))
            .child(kind("marker", ["Marker", "M"], &icons::MARKER, true));
    }
    if look.tool == Tool::Brush && !look.marker {
        let help = [
            "Lines get thicker when you press, thinner when you hurry",
            "",
        ];
        let on = look.pressure;
        head = head.child(
            skin.button("pressure", help, on, skin.sign(&icons::PRESSURE))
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
    let head = head
        .child(el().grow(1.0))
        .child(pick)
        .child(any_color(skin));
    col()
        .gap(GAP)
        .child(head)
        .child(colors(look, skin))
        .child(widths(look, skin))
}

fn eraser(look: Look, skin: Skin) -> El {
    let kind = |key: &'static str, help, i, parts: bool| {
        skin.button(key, help, look.parts == parts, skin.sign(i))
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

fn chosen(look: Look, skin: Skin) -> El {
    let group = if look.grouped {
        skin.does(
            "group",
            ["Ungroup", "⇧⌘G"],
            &icons::UNGROUP,
            Input::Group(false),
        )
    } else {
        skin.does("group", ["Group", "⌘G"], &icons::GROUP, Input::Group(true))
    };
    let first = cells()
        .w_full()
        .child(skin.does(
            "thinner",
            ["Thinner", "-"],
            &icons::THINNER,
            Input::Width(false),
        ))
        .child(skin.does(
            "thicker",
            ["Thicker", "+"],
            &icons::THICKER,
            Input::Width(true),
        ))
        .child(any_color(skin))
        .child(el().grow(1.0))
        .child(skin.does("copy", ["Copy", "⌘C"], &icons::COPY, Input::Copy))
        .child(skin.does("delete", ["Delete", "⌫"], &icons::DELETE, Input::Delete));
    let second = cells()
        .w_full()
        .child(group)
        .child(skin.does("lock", ["Lock", "⇧⌘L"], &icons::UNLOCK, Input::Lock(true)))
        .child(el().grow(1.0))
        .child(skin.does(
            "front",
            ["To the front", "⌘]"],
            &icons::FRONT,
            Input::Front(true),
        ))
        .child(skin.does(
            "back",
            ["To the back", "⌘["],
            &icons::BACK,
            Input::Front(false),
        ));
    col()
        .gap(GAP)
        .child(colors(look, skin))
        .child(first)
        .child(second)
}

/// The color at a place of the field: every hue from left to right, light above, dark below, and
/// grays at the right edge.
fn color_at(x: f64, y: f64) -> [u8; 4] {
    let y = y.clamp(0.0, 1.0);
    if x > 0.93 {
        let v = ((1.0 - y) * 255.0).round() as u8;
        return [v, v, v, 255];
    }
    let hue = (x.max(0.0) / 0.93) * 6.0;
    let light = 0.93 - y * 0.8;
    let strong = (1.0 - (2.0 * light - 1.0).abs()) * 0.88;
    let rgb = [0.0, 4.0, 2.0].map(|k| {
        let part = ((hue + k) % 6.0 - 3.0).abs() - 1.0;
        let v = light + strong * (part.clamp(0.0, 1.0) - 0.5);
        (v * 255.0).round() as u8
    });
    [rgb[0], rgb[1], rgb[2], 255]
}

fn field() -> El {
    static FIELD_PX: OnceLock<Pixels> = OnceLock::new();
    let px = FIELD_PX.get_or_init(|| {
        let [w, h] = FIELD.map(|v| v as u32 * 2);
        let all = (0..h).flat_map(|y| {
            (0..w).flat_map(move |x| {
                color_at(f64::from(x) / f64::from(w), f64::from(y) / f64::from(h))
            })
        });
        Pixels::from_rgba(w, h, all.collect())
    });
    el().key("field")
        .role("button")
        .label("Any color")
        .size(FIELD[0], FIELD[1])
        .radius(9.0)
        .pixels(px)
        .cursor(Cursor::Crosshair)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _| {
            let c = color_at(f64::from(d.x / d.w), f64::from(d.y / d.h));
            push(s, Input::Ink(u32::from_be_bytes(c)));
        })
}

type Action = fn(&mut State, &mut Tx);

fn open(s: &mut State, what: Open) {
    s.0.borrow_mut().controls.open = Some(what);
}

/// Name, keys, whether it needs a file, and what it does. None: a line between groups.
pub const ITEMS: [Option<(&str, &str, bool, Action)>; 18] = [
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
    Some(("Paste", "⌘V", false, |s, _| crate::paste(s, false))),
    Some(("Draw with the trackpad", "T", false, |s, tx| {
        crate::use_pad(s, true, tx)
    })),
    Some(("Hide controls", "H", false, |s, _| {
        s.0.borrow_mut().controls.hidden = true
    })),
];
const EXPORT: &str = "Export…";

fn menu(s: &Seen, skin: Skin) -> El {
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
            .child(text(shown).font(type_::BODY).color(skin.ink()).grow(1.0))
            .child(text(keys).font(type_::LABEL).color(skin.pale()));
        if more {
            e = e.child(icon(&icons::NEXT, 14.0).color(skin.pale()));
        }
        if file && !files || name == "Redo" && !look.can_redo {
            return e.opacity(0.35);
        }
        e.hover(skin.quiet())
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.0.borrow_mut().controls.close();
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
        oklch(0.25, 0.01, 280.0)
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
fn head(skin: Skin, name: &'static str, key: &'static str, help: [&str; 2], add: Act) -> El {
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
                .on_press(move |s: &mut State| act(s, add.clone())),
        )
}

/// A name, or the field for another one.
fn name_or_field(shown: &str, naming: bool, edit: &TextEdit, on: bool, skin: Skin) -> El {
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
fn foot(keys: &'static str, skin: Skin) -> El {
    row().w_full().h(FOOT).items_center().center().child(
        text(keys)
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
    if on { e.fill(skin.quiet()) } else { e }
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
            Act::AddLayer,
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
            Act::AddMark,
        ))
        .child(list(rows))
        .child(foot("↑↓ fly   ⌥↑↓ sort   ↩ name   ⌫ forget", skin))
}

/// The field, and below it what fits best.
fn search(s: &Seen, skin: Skin) -> El {
    let found = s.search;
    let blue = if skin.dark {
        oklch(0.72, 0.15, 259.0)
    } else {
        oklch(0.55, 0.20, 259.0)
    };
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
                .placeholder("Search texts, places and layers", skin.pale())
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .on_edit(|s: &mut State| &mut s.1.find),
        )
        .child(text(count).font(type_::LABEL).color(skin.pale()));
    let hit = |(i, h): (usize, &crate::search::Hit)| {
        use crate::search::Kind;
        let e = &found.entries[h.entry];
        let (sign, mut about) = match &e.kind {
            Kind::Text(_, layer) => (&icons::TEXT, layer.clone().unwrap_or_default()),
            Kind::Place(_) => (&icons::PLACE, "Place".into()),
            Kind::Layer(_) => (&icons::LAYERS, "Layer".into()),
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
        if on { e.fill(skin.quiet()) } else { e }
    };
    let rows = if found.hits.is_empty() {
        let nothing = if !found.ready {
            ""
        } else if asked {
            "Nothing like this in the drawing"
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
