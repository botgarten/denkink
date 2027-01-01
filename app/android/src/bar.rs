//! The controls: tools within reach of the thumb, what belongs to a tool above them, and the rest in the upper corner.
//! Nothing is smaller than a fingertip.

use crate::desk::Command;
use crate::thought;
use crate::{Naming, Open, Shared, State, act, ask, asking, people, push, talking};
use backend_capsule::Pattern;
use denkink_core::around::is_said;
use denkink_core::board::{Act, FORMS, Look, TextShape, is_told};
use denkink_core::cursor::ERASERS_PT;
use denkink_core::doc::Layer;
use denkink_core::icons;
use denkink_core::input::{Input, Inside, Tool, View};
use denkink_core::settings::{MARKER, Nib};
use denkink_core::skin::{PADDING, Skin};
use denkink_core::wheel;
use rune::tok::type_;
use rune::{
    Color, Drag, El, Icon, PhotoPickerOptions, ScrollSpec, TextEdit, Tx, col, el, icon, row, text,
};

/// A button, as Android asks for it, and the space around what floats over the canvas.
pub const CELL: f32 = 48.0;
const EDGE: f32 = 12.0;
const APART: f32 = 8.0;
/// How wide the arrows for places are, and at least.
const TURNS: f32 = 92.0;
const TURNS_LEAST: f32 = 74.0;
/// So many are in the bar. If they are one below the other, they can be a little lower, but not less than this.
/// With the button for pictures, which is only in the menu where there is no room for it.
const TOOLS: f32 = 7.0;
const LEAST: f32 = 42.0;
const COLORS: usize = 6;
/// How large the wheel for any color is, if there is room.
const WHEEL: f32 = 252.0;
/// The widest line or dot that is shown on a button.
const LARGEST: f64 = 26.0;

/// Where the controls are. Upright, the tools are below, where the thumb is. If the phone lies, that would be the
/// little height there is, so they are at the left, everything else is at the right, and the middle is free.
#[derive(Clone, Copy)]
struct Room {
    top: f32,
    bottom: f32,
    left: f32,
    right: f32,
    lies: bool,
    /// How many of them there are.
    tools: f32,
    /// How high a button beside the canvas is. None: not all of them fit there, as above a keyboard.
    beside: Option<f32>,
}

impl Room {
    fn new(l: &Shared, window: [f32; 2]) -> Self {
        let top = l.safe[0] + APART;
        let bottom = |keyboard: f32| window[1] - (l.safe[2] + EDGE).max(keyboard + APART);
        let high = |keyboard: f32| bottom(keyboard) - top - 2.0 * PADDING;
        let fits = |c: &f32| *c >= LEAST;
        let lies = window[0] > window[1] && fits(&(high(0.0) / (TOOLS - 1.0)));
        let all = match lies {
            true => fits(&(high(l.keyboard) / TOOLS)),
            false => window[0] >= TOOLS * CELL + 2.0 * PADDING + APART,
        };
        let tools = if all { TOOLS } else { TOOLS - 1.0 };
        let cell = |keyboard: f32| (high(keyboard) / tools).min(CELL);
        Self {
            top,
            bottom: bottom(l.keyboard),
            left: l.safe[3] + EDGE,
            right: window[0] - l.safe[1] - EDGE,
            lies,
            tools,
            beside: Some(cell(l.keyboard)).filter(|c| lies && fits(c)),
        }
    }

    /// From left to right between what is beside the canvas, or all of it.
    fn between(&self) -> [f32; 2] {
        let by = match self.beside {
            Some(_) => surface_height(1) + APART,
            None => 0.0,
        };
        [self.left + by, self.right - by]
    }

    /// Whoever types with the keyboard on a phone that lies sees little. The colors go to the left then, in so many
    /// rows, and the end to the right. With one row there would only be a glimpse of them.
    fn typing_rows(&self) -> Option<usize> {
        let high = self.bottom - self.top - 2.0 * PADDING;
        self.lies.then(|| ((high / CELL) as usize).min(3))
    }
}

pub fn view(s: &State, l: &Shared, window: [f32; 2], skin: Skin) -> Vec<El> {
    let (edit, name, find) = (&s.text, &s.name, &s.find);
    let look = l.look;
    let mut all = Vec::new();
    if l.open == Some(Open::Drawings) {
        return vec![crate::drawings::view(l, name, window, skin)]
            .into_iter()
            .chain(
                l.note
                    .as_ref()
                    .map(|n| told(n, window, window[1] - 160.0, skin)),
            )
            .collect();
    }
    let room = Room::new(l, window);
    let Room { top, bottom, .. } = room;
    let [from, to] = room.between();
    let asks = asking::shows(l);
    // Whoever writes needs the letters, and the way out.
    let writes = look.typing || asks && l.keyboard > 0.0;
    let stands = room.beside.is_none();
    let count = room.tools as usize;
    // The tools are below then, and what belongs to them above.
    let above = if stands && !(asks && writes) {
        bottom - surface_height(1) - APART
    } else {
        bottom
    };
    if !writes {
        let edge = if stands { PADDING } else { from };
        let first = if stands { top + surface_height(1) } else { top };
        let bounds = [[edge, first], [window[0].min(to + EDGE - PADDING), above]];
        let signs = l.others.signs.iter();
        all.extend(signs.map(|s| people::sign(s, bounds, skin)));
    }
    // What is chosen has its buttons there.
    let free = l.open.is_none() && l.naming.is_none() && !look.chosen;
    if !writes && !asks && free {
        let first = if stands {
            top + surface_height(1) + APART
        } else {
            top
        };
        let low = |y: f32| [to, y - APART];
        all.extend(thought::view(l, [[from, first], low(above)], skin));
    }
    if look.typing {
        all.extend(typing(l, edit, room, window, skin));
    } else if let Some(cell) = room.beside {
        let high = room.tools * cell + 2.0 * PADDING;
        let y = top + (bottom - top - high) / 2.0;
        let bar = float(
            skin,
            "bar",
            col().children(tools(look, l.open, skin, cell).into_iter().take(count)),
        );
        all.push(bar.absolute(room.left, y));
        let home = float(skin, "home", col().children(home(l, skin)));
        let corner = float(skin, "corner", col().children(corner(l, skin)));
        let x = room.right - surface_height(1);
        all.push(home.absolute(x, y));
        all.push(corner.absolute(x, y + high - surface_height(3)));
    } else {
        if !writes {
            let bar = float(
                skin,
                "bar",
                row().children(tools(look, l.open, skin, CELL).into_iter().take(count)),
            );
            all.push(at_bottom(bar, window, bottom - surface_height(1)));
        }
        // Above a keyboard on a phone that lies, there is only room for what one writes.
        if !(room.lies && l.keyboard > 0.0) {
            let corner = float(skin, "corner", row().children(corner(l, skin)));
            all.push(corner.absolute(room.right - 3.0 * CELL - 2.0 * PADDING, top));
            let home = float(skin, "home", row().children(home(l, skin)));
            all.push(home.absolute(room.left, top));
        }
    }
    if !writes {
        let corner = if stands && !room.lies {
            [room.right, top + surface_height(1) + APART]
        } else if stands {
            [room.right - surface_height(3) - APART, top]
        } else {
            [to, top]
        };
        all.extend(talking::view(l, corner, room.lies, skin));
        // Upright it is between the two bars above, where nothing else is.
        let begins = room.left + surface_height(2) + APART;
        let gap = room.right - surface_height(3) - APART - begins;
        let ([x, y], wide) = if !stands {
            ([from, top], TURNS)
        } else if room.lies || gap >= TURNS_LEAST {
            ([begins + (gap - gap.min(TURNS)) / 2.0, top], gap.min(TURNS))
        } else {
            ([from, top + surface_height(1) + APART], TURNS)
        };
        let turns = l.open.is_none().then(|| crate::find::turns(l, wide, skin));
        all.extend(turns.flatten().map(|e| e.absolute(x, y)));
    }
    // Six colors and the wheel, also on a narrow phone.
    let cell = CELL.min((to - from + 2.0 * (EDGE - APART) - 2.0 * PADDING) / (COLORS + 1) as f32);
    let panel = match l.open {
        Some(Open::Tool) => panel(look, cell, skin),
        Some(Open::Colors) if wheel::is_for(&look) && !look.typing => {
            let size = WHEEL.min(above - top - surface_height(1) - APART).floor();
            let turning = wheel::view(&l.wheel, &look, size, skin)
                .on_drag(move |s: &mut State, d: &mut Drag, _| crate::on_wheel(s, &look, d));
            let inside = col()
                .items_center()
                .gap(APART)
                .child(turning)
                .child(colors(look, true, cell, skin));
            Some((surface_height(1) + APART + size, inside))
        }
        Some(Open::Picture) => Some((surface_height(1), pictures(skin))),
        Some(_) => None,
        None => {
            let shows = look.tool == Tool::Select && look.chosen && !look.folded;
            (shows && !look.typing).then(|| chosen(look, cell, skin))
        }
    };
    let panel = panel.map(|(high, inside)| (high, float(skin, "panel", inside)));
    if asks {
        let wide = (to - from - 2.0 * PADDING).min(720.0);
        let field = asking::view(l, (&s.question, &s.to), wide, room.lies, skin);
        // It grows upwards with its lines.
        let both = col()
            .absolute(from, 0.0)
            .size(to - from, above)
            .justify_end()
            .items_center()
            .gap(APART)
            .children(panel.map(|p| p.1))
            .child(field);
        all.push(both);
    } else if let Some((high, e)) = panel {
        all.push(match room.beside {
            Some(cell) => {
                // Beside its tool.
                let at = [Tool::Brush, Tool::Eraser, Tool::Text, Tool::Arrow];
                let picture = l.open == Some(Open::Picture);
                let own = |t: &Tool| match look.tool {
                    Tool::Card | Tool::Ask => *t == Tool::Text,
                    tool => *t == tool,
                };
                let i = if picture {
                    Some(4)
                } else {
                    at.iter().position(own)
                };
                let i = i.unwrap_or(5) as f32;
                let first = top + (bottom - top - room.tools * cell) / 2.0;
                let y = first + (i + 0.5) * cell - high / 2.0;
                e.absolute(from, y.min(bottom - high).max(top))
            }
            None => at_bottom(e, window, above - high),
        });
    }
    // Upright it is below the button that opens it, else beside.
    let below = if stands && !room.lies {
        top + surface_height(1) + APART
    } else {
        top
    };
    let end = if stands && room.lies { bottom } else { above };
    let sheet = |key: &'static str, x: f32, inside: El| {
        float(skin, key, inside)
            .absolute(x, below)
            .max_h(end - below)
    };
    let wide = (to - from - 2.0 * PADDING).min(420.0);
    let at_right = |wide: f32| to - wide - 2.0 * PADDING;
    match l.open {
        Some(Open::Menu) => all.push(sheet("menu", at_right(MENU), menu(look, skin))),
        Some(Open::Layers) => {
            let inside = layers(l, name, wide, skin);
            all.push(sheet("layers", at_right(wide), inside));
        }
        Some(Open::Places) => {
            let inside = crate::find::places(l, name, wide, skin);
            all.push(sheet("places", at_right(wide), inside));
        }
        Some(Open::Search) => {
            let inside = crate::find::panel(l, find, wide, skin);
            all.push(sheet("search", at_right(wide), inside));
        }
        Some(Open::People) => {
            let x = if room.lies { at_right(wide) } else { from };
            let inside = people::panel(l, name, wide, skin);
            all.push(sheet("people-panel", x, inside));
        }
        _ => {}
    }
    if let Some(e) = people::knock(l, wide, skin) {
        all.push(at_bottom(e, window, below));
    } else if let Some((_, words)) = &l.people.said {
        all.push(at_bottom(people::said(words, skin), window, below));
    }
    if let Some(note) = &l.note {
        all.push(told(note, window, below, skin));
    }
    all
}

/// What is left for the canvas while one types, between the top, the keyboard and what is above that: its upper left
/// and lower right corner.
pub fn free(l: &Shared, window: [f32; 2], edit: &TextEdit) -> [[f64; 2]; 2] {
    let room = Room::new(l, window);
    let names = if shows_names(l, edit) { 1.0 } else { 0.0 };
    let (mut from, mut to) = ([room.left, room.top], [room.right, room.bottom]);
    to[1] -= names * (surface_height(1) + APART);
    if let Some(rows) = room.typing_rows() {
        // The system shows the time at the edges there, and nothing in the middle.
        from[1] = APART;
        to[0] -= surface_height(1) + APART;
        if rows > 1 && !l.look.asks {
            from[0] += surface_height(COLORS / rows) + APART;
        }
    } else {
        to[1] -= surface_height(1) + APART;
    }
    [from, to].map(|p| p.map(f64::from))
}

/// Of so many rows of buttons.
pub fn surface_height(rows: usize) -> f32 {
    rows as f32 * CELL + 2.0 * PADDING
}

pub fn float(skin: Skin, key: &'static str, inside: El) -> El {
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

pub fn button(skin: Skin, key: impl Into<String>, name: &'static str, on: bool, inside: El) -> El {
    let e = skin.button(key, [name, ""], on, inside);
    e.size(CELL, CELL).radius(13.0)
}

pub fn sign(skin: Skin, on: bool, i: &'static Icon) -> El {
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
    if !again || look.folded {
        push(s, Input::Use(tool));
    }
}

/// `cell`: how high each of them is.
fn tools(look: Look, open: Option<Open>, skin: Skin, cell: f32) -> [El; 7] {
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
            .h(cell)
            .on_press(move |s: &mut State| choose(s, tool, look))
    };
    let with = |key, name, t: Tool, i| tool(key, name, t, sign(skin, look.tool == t, i));
    let dashed = look.tool == Tool::Arrow && look.dashed == Some(true);
    let arrow = if dashed {
        &icons::DASHED
    } else {
        &icons::ARROW
    };
    // It leaves the tool in use, because nothing is drawn with it.
    let on = open == Some(Open::Picture);
    let inside = sign(skin, on, &icons::PICTURE);
    let picture = button(skin, "picture", "Photo or picture", on, inside)
        .h(cell)
        .on_press(move |s: &mut State| {
            let mut l = s.link.borrow_mut();
            l.open = (!on).then_some(Open::Picture);
            l.wake();
        });
    let writes = match look.tool {
        Tool::Card => with("text", "Card", Tool::Card, &icons::CARD),
        Tool::Ask => with("text", "Question to agents", Tool::Ask, &icons::ASK),
        _ => with("text", "Text", Tool::Text, &icons::TEXT),
    };
    [
        tool("brush", "Brush", Tool::Brush, brush),
        with("eraser", "Eraser", Tool::Eraser, &icons::ERASER),
        writes,
        with("arrow", "Arrow", Tool::Arrow, arrow),
        with("select", "Select", Tool::Select, &icons::SELECT),
        with("hand", "Move and bend", Tool::Hand, &icons::HAND),
        picture,
    ]
}

/// Colors for the letters, and the end of the text. If it says something to an agent, that sends it, and whom it can be
/// for is above. All questions look the same, so they have no color.
fn typing(l: &Shared, edit: &TextEdit, room: Room, window: [f32; 2], skin: Skin) -> Vec<El> {
    let said = is_said(&edit.text, &l.others);
    let shown = if said { "Send" } else { "Done" };
    let end = text(shown).font(type_::LABEL).color(skin.accent());
    let end = button(skin, "done", shown, false, end).on_press(crate::end_typing);
    let mut colors = if l.look.asks {
        Vec::new()
    } else {
        swatches(l.look, skin)
    };
    let mut all = Vec::new();
    let mut y = room.bottom - surface_height(1);
    if let Some(rows) = room.typing_rows() {
        let x = room.right - surface_height(1);
        all.push(float(skin, "bar", end).absolute(x, y));
        if rows > 1 && !colors.is_empty() {
            let mut lines = col();
            while !colors.is_empty() {
                let rest = colors.split_off((COLORS / rows).min(colors.len()));
                lines = lines.child(row().children(std::mem::replace(&mut colors, rest)));
            }
            let y = room.bottom - surface_height(rows);
            all.push(float(skin, "letters", lines).absolute(room.left, y));
        }
    } else {
        let bar = float(skin, "bar", row().children(colors).child(end));
        all.push(at_bottom(bar, window, y));
        y -= surface_height(1) + APART;
    }
    let wide = match room.lies {
        true => room.right - room.left - 2.0 * (surface_height(3) + APART),
        false => room.right - room.left - 2.0 * PADDING,
    };
    all.extend(names(l, edit, wide, skin).map(|e| at_bottom(e, window, y)));
    all
}

fn shows_names(l: &Shared, edit: &TextEdit) -> bool {
    let asks = l.look.asks || is_said(&edit.text, &l.others) || edit.text.contains('@');
    asks && !l.others.names.is_empty()
}

/// Who can be asked, above the letters. Only where somebody else has a table with agents.
fn names(l: &Shared, edit: &TextEdit, width: f32, skin: Skin) -> Option<El> {
    let all = &l.others.names;
    if !shows_names(l, edit) {
        return None;
    }
    let several = (all.len() > 1).then(|| "all".to_string());
    let one = |name: String| {
        let on = is_told(&edit.text, std::slice::from_ref(&name));
        let ink = if on { skin.accent() } else { skin.ink() };
        el().key(format!("ask-{name}"))
            .role("button")
            .label(name.clone())
            .h(CELL)
            .px(14.0)
            .center()
            .radius(13.0)
            .fill(if on { skin.chosen() } else { skin.quiet() })
            .child(
                text(format!("@{name}"))
                    .font(type_::BODY)
                    .color(ink)
                    .max_lines(1),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| crate::ask_whom(s, &name, tx))
    };
    let row = row().max_w(width).gap(6.0).scroll_x();
    Some(float(
        skin,
        "names",
        row.children(all.iter().cloned().chain(several).map(one)),
    ))
}

fn home(l: &Shared, skin: Skin) -> [El; 2] {
    let all = sign(skin, false, &icons::GRID);
    let drawings = button(skin, "drawings", "All drawings", false, all);
    [
        drawings.on_press(crate::drawings::open),
        people::button(l, skin),
    ]
}

fn corner(l: &Shared, skin: Skin) -> [El; 3] {
    let look = l.look;
    let open = matches!(
        l.open,
        Some(Open::Menu | Open::Layers | Open::Places | Open::Search)
    );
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
    [faint(undo, look.can_undo), faint(redo, look.can_redo), more]
}

/// What belongs to the tool in use, and how high that is.
fn panel(look: Look, cell: f32, skin: Skin) -> Option<(f32, El)> {
    let below = |first: El| col().items_center().child(first);
    let (rows, inside) = match look.tool {
        Tool::Brush => (
            3,
            below(nibs(look, skin))
                .child(colors(look, false, cell, skin))
                .child(widths(look, skin)),
        ),
        Tool::Arrow => (
            3,
            below(lines(look, skin))
                .child(colors(look, false, cell, skin))
                .child(widths(look, skin)),
        ),
        Tool::Text => (
            3,
            below(kinds(look, skin))
                .child(colors(look, false, cell, skin))
                .child(widths(look, skin)),
        ),
        // All cards have the same letters, and all questions look the same.
        Tool::Card => (
            2,
            below(kinds(look, skin)).child(colors(look, false, cell, skin)),
        ),
        Tool::Ask => (1, kinds(look, skin)),
        Tool::Eraser => (1, eraser(look, skin)),
        Tool::Select | Tool::Hand | Tool::Pipette => return None,
    };
    Some((surface_height(rows), inside))
}

/// Where a picture comes from.
fn pictures(skin: Skin) -> El {
    let one = |key: &'static str, name: &'static str, i: &'static Icon| {
        row()
            .key(key)
            .role("button")
            .label(name)
            .h(CELL)
            .px(14.0)
            .gap(8.0)
            .items_center()
            .radius(13.0)
            .child(icon(i, 22.0).color(skin.ink()))
            .child(text(name).font(type_::BODY).color(skin.ink()))
    };
    row()
        .child(
            one("take-photo", "Take a photo", &icons::PHOTO)
                .on_press(|s: &mut State| crate::take_photo(s)),
        )
        .child(
            one("insert-picture", "From photos", &icons::PICTURE).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.link.borrow_mut().close();
                    insert(s, tx);
                },
            ),
        )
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

/// Of an arrow: whole, or with gaps.
fn lines(look: Look, skin: Skin) -> El {
    let kind = |(key, name, i, dashed): (&'static str, &'static str, _, bool)| {
        let on = look.dashed == Some(dashed);
        button(skin, key, name, on, sign(skin, on, i))
            .on_press(move |s: &mut State| push(s, Input::Dashed(dashed)))
    };
    let all = [
        ("whole-arrow", "Arrow", &icons::ARROW, false),
        ("dashed-arrow", "Dashed arrow", &icons::DASHED, true),
    ];
    row().children(all.map(kind))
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

/// The six of the pen, and the wheel for any other. `open`: that is above them.
fn colors(look: Look, open: bool, cell: f32, skin: Skin) -> El {
    let on = open || wheel::own(&look).is_some();
    let name = if open { "Back" } else { "Any color" };
    let any = button(skin, "colors", name, on, wheel::sign(&look, 28.0)).on_press(
        move |s: &mut State| {
            let mut l = s.link.borrow_mut();
            let back = (!look.chosen).then_some(Open::Tool);
            l.open = if open { back } else { Some(Open::Colors) };
            l.wake();
        },
    );
    let all = swatches(look, skin).into_iter().chain([any]);
    row().children(all.map(|e| e.w(cell)))
}

fn swatches(look: Look, skin: Skin) -> Vec<El> {
    let one = |(i, c): (usize, [u8; 4])| {
        let on = look.current() == Some(c);
        let [r, g, b, _] = c;
        // Strong enough to be seen on a button, whatever shines through on paper.
        let shown = match look.paints() {
            MARKER => [r, g, b, 255],
            _ => look.shown(c),
        };
        button(
            skin,
            format!("color-{i}"),
            look.names()[i],
            on,
            dot(24.0, rgba(shown)),
        )
        .on_press(move |s: &mut State| push(s, Input::Color(i as u8)))
    };
    let all = look.palette().into_iter().enumerate();
    all.map(one).collect()
}

fn widths(look: Look, skin: Skin) -> El {
    const SIZES: [&str; 6] = ["Finest", "Fine", "Medium", "Broad", "Broader", "Broadest"];
    let letters = look.tool == Tool::Text;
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

fn chosen(look: Look, cell: f32, skin: Skin) -> (f32, El) {
    if look.locked {
        return (
            surface_height(1),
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
    let dashed = look.dashed.map(|on| {
        let inside = sign(skin, on, &icons::DASHED);
        button(skin, "dashed", "Dashed arrow", on, inside)
            .on_press(move |s: &mut State| push(s, Input::Dashed(!on)))
    });
    let last = row()
        .children(cards)
        .children(dashed)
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
    // Only a shape has an inside.
    let inside = look.fill.map(|now| {
        let one = |key: &'static str, name, i, on: bool, what: Inside| {
            button(skin, key, name, on, sign(skin, on, i))
                .on_press(move |s: &mut State| push(s, Input::Fill(what)))
        };
        let plain = now.is_some_and(|f| !f.hatch);
        let hatch = now.is_some_and(|f| f.hatch);
        row()
            .child(one(
                "empty",
                "Nothing inside",
                &icons::EMPTY,
                now.is_none(),
                Inside::Nothing,
            ))
            .child(one(
                "fill",
                "Color inside",
                &icons::FILL,
                plain,
                Inside::Color,
            ))
            .child(one(
                "hatch",
                "Lines inside",
                &icons::HATCH,
                hatch,
                Inside::Hatching,
            ))
    });
    let forms = look.words.then(|| {
        let form =
            |(key, name, i, shape): (&'static str, &'static str, &'static Icon, TextShape)| {
                button(skin, key, name, false, sign(skin, false, i))
                    .on_press(move |s: &mut State| act(s, Act::Bend(shape)))
            };
        let all = FORMS.into_iter();
        let all: Vec<_> = all
            .filter(|f| look.along || f.3 != TextShape::Along)
            .collect();
        // Not wider than the colors, also if there is one more of them.
        let wide = CELL.min(cell * (COLORS + 1) as f32 / all.len() as f32);
        row().children(all.into_iter().map(|f| form(f).w(wide)))
    });
    let more = usize::from(inside.is_some()) + usize::from(forms.is_some());
    (
        surface_height(3 + more),
        col()
            .items_center()
            .child(first)
            .child(colors(look, false, cell, skin))
            .children(inside)
            .children(forms)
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
    let picture = if look.chosen {
        "Send what is chosen"
    } else {
        "Send as picture"
    };
    let line = || el().w(MENU).h(1.0).fill(skin.edge());
    col()
        .role("menu")
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(item("Show everything", true, |s, _| {
            push(s, Input::Go(View::All))
        }))
        .child(item("Actual size", true, |s, _| {
            push(s, Input::Go(View::Full))
        }))
        .child(item("Search…", true, crate::find::open))
        .child(item("Places", true, |s, _| {
            s.link.borrow_mut().show(Open::Places)
        }))
        .child(item("Choose everything", true, |s, _| push(s, Input::All)))
        // Whether another app has copied something is only known once somebody looks.
        .child(item("Paste", true, |s, _| crate::paste(s)))
        .child(item("Insert photo…", true, insert))
        .child(item("Take a photo", true, |s, _| crate::take_photo(s)))
        .child(item("Layers", true, |s, _| {
            s.link.borrow_mut().show(Open::Layers)
        }))
        .child(line())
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
        .child(line())
        .child(item(picture, true, |s, _| ask(s, Command::Send("png"))))
        .child(item("Send as PDF", true, |s, _| {
            ask(s, Command::Send("pdf"))
        }))
        .child(item("Send the drawing", true, |s, tx| {
            let path = s.link.borrow().store.as_ref().map(|k| k.path.clone());
            if let Some(path) = path {
                crate::drawings::send(s, &path, tx);
            }
        }))
        .child(line())
        .child(item("Licenses", true, |s, _| {
            if !crate::notices() {
                let l = &mut *s.link.borrow_mut();
                crate::desk::say(l, "They come with the app for Android.".into());
            }
        }))
}

fn insert(_: &mut State, tx: &mut Tx) {
    tx.pick_photos(
        PhotoPickerOptions::default(),
        |s: &mut State, photos, _| match photos {
            Ok(Some(photos)) => ask(s, Command::Bring(photos)),
            Ok(None) => {}
            Err(e) => s.link.borrow_mut().note = Some(format!("No photo: {e}")),
        },
    );
}

/// The uppermost first, as they lie. The one that is drawn on shows what can be done with it.
fn layers(l: &Shared, edit: &TextEdit, width: f32, skin: Skin) -> El {
    let (doc, look) = (&l.doc, l.look);
    let small = |key: String, name, i, a: Act| {
        button(skin, key, name, false, sign(skin, false, i))
            .on_press(move |s: &mut State| act(s, a.clone()))
    };
    let one = |a: &Layer| {
        let (id, on, seen) = (a.id, a.id == doc.active, a.visible);
        let named = l.naming == Some(Naming::Layer(id));
        let eye = if seen { &icons::EYE } else { &icons::HIDDEN };
        let help = if seen { "Hide" } else { "Show" };
        let name = if named {
            crate::field(edit, skin)
                .on_submit(crate::end_naming)
                .grow(1.0)
                .min_w(0.0)
        } else {
            let ink = if seen { skin.ink() } else { skin.pale() };
            let name = text(a.name.clone())
                .font(type_::BODY)
                .color(ink)
                .max_lines(1);
            row()
                .key(format!("layer-{id}"))
                .role("button")
                .label(a.name.clone())
                .h(CELL)
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .on_press(move |s: &mut State| act(s, Act::UseLayer(id)))
                .child(name)
        };
        let first = row()
            .w_full()
            .items_center()
            .radius(12.0)
            .child(small(
                format!("eye-{id}"),
                help,
                eye,
                Act::ShowLayer(id, !seen),
            ))
            .child(name)
            .children((look.chosen && !look.locked).then(|| {
                small(
                    format!("into-{id}"),
                    "Put what is chosen here",
                    &icons::INTO,
                    Act::IntoLayer(id),
                )
            }));
        let first = if on { first.fill(skin.chosen()) } else { first };
        let old = a.name.clone();
        let more = (on && !named).then(|| {
            let several = doc.layers.len() > 1;
            let rename = button(
                skin,
                "layer-name",
                "Rename",
                false,
                sign(skin, false, &icons::PEN),
            );
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(rename.on_press(move |s: &mut State, tx: &mut Tx| {
                    crate::begin_naming(s, Naming::Layer(id), &old, tx);
                }))
                .children(several.then(|| {
                    small(
                        "layer-up".into(),
                        "Up",
                        &icons::UP,
                        Act::MoveLayer(id, true),
                    )
                }))
                .children(several.then(|| {
                    small(
                        "layer-down".into(),
                        "Down",
                        &icons::DOWN,
                        Act::MoveLayer(id, false),
                    )
                }))
                .children(several.then(|| {
                    small(
                        "layer-remove".into(),
                        "Delete with its strokes",
                        &icons::DELETE,
                        Act::RemoveLayer(id),
                    )
                }))
        });
        col().w_full().child(first).children(more)
    };
    let title = row()
        .w_full()
        .pl(12.0)
        .items_center()
        .child(
            text("Layers")
                .font(type_::TITLE)
                .color(skin.ink())
                .grow(1.0),
        )
        .child(small(
            "add-layer".into(),
            "New layer",
            &icons::PLUS,
            Act::AddLayer,
        ));
    col()
        .w(width)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(title)
        .children(doc.layers.iter().rev().map(one))
}

/// What went wrong, until it is touched.
fn told(note: &str, window: [f32; 2], y: f32, skin: Skin) -> El {
    let words = text(note.to_string())
        .font(type_::BODY)
        .color(skin.ink())
        .w((window[0] - 4.0 * EDGE).min(420.0));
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
