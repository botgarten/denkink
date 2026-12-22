//! The few controls over the canvas: a small bar, and what it opens. Where they lie is calculated
//! here, so that it is clear at once whether the pointer draws or presses a button.

use crate::board::Look;
use crate::cursor::{COLORS, WIDTHS_PT};
use crate::input::{Input, Tool};
use crate::{Command, State, ask, choose_file, push, save_as, save_picture, use_pad};
use rune::tok::type_;
use rune::{Color, Cursor, El, Icon, Tx, col, el, icon, oklch, oklcha, row, text};

const CELL: f32 = 36.0;
const GAP: f32 = 2.0;
const PADDING: f32 = 6.0;
/// To the window's edge, and between the bar and what it opens.
const MARGIN: f32 = 16.0;
const APART: f32 = 8.0;
/// A stroke that comes this close makes the bar step aside.
const NEAR: f32 = 24.0;
const ITEM: [f32; 2] = [236.0, 30.0];
/// The brush's widths as they are shown in the bar, where the thickest does not fit.
const LARGEST: f64 = 22.0;

static SELECT: Icon = Icon::svg(
    "strokes-select",
    r#"<svg viewBox="0 0 20 20"><path d="M10 3.5c4 0 7 2.2 7 5.2s-3 5.3-7 5.3-7-2.3-7-5.3 3-5.2 7-5.2z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-dasharray="2.6 2.6"/><path d="M6.6 13.6c-1.4.6-1.9 1.6-1.2 2.4.6.7 1.900.7 2.6.4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
static ERASER: Icon = Icon::svg(
    "strokes-eraser",
    r#"<svg viewBox="0 0 20 20"><path d="M8 16L3.800 11.800A1.400 1.400 0 0 1 3.800 9.800L9.800 3.800A1.400 1.400 0 0 1 11.800 3.800L16.200 8.200A1.400 1.400 0 0 1 16.200 10.200L10.400 16H8M7 6.600L13.400 13M10.400 16H16.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
static UNDO: Icon = Icon::svg(
    "strokes-undo",
    r#"<svg viewBox="0 0 20 20"><path d="M7 4.500L3.500 8L7 11.500M3.500 8H11.500A4 4 0 0 1 11.500 16H8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
static MORE: Icon = Icon::svg(
    "strokes-more",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 10h.01M10 10h.01M15.500 10h.01" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/></svg>"#,
);
static THINNER: Icon = Icon::svg(
    "strokes-thinner",
    r#"<svg viewBox="0 0 20 20"><path d="M5 10H15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
static THICKER: Icon = Icon::svg(
    "strokes-thicker",
    r#"<svg viewBox="0 0 20 20"><path d="M5 10H15M10 5V15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
static COPY: Icon = Icon::svg(
    "strokes-copy",
    r#"<svg viewBox="0 0 20 20"><path d="M8.500 7H15A1.500 1.500 0 0 1 16.500 8.500V15A1.500 1.500 0 0 1 15 16.500H8.500A1.500 1.500 0 0 1 7 15V8.500A1.500 1.500 0 0 1 8.500 7M4.500 13A1 1 0 0 1 3.500 12V5A1.500 1.500 0 0 1 5 3.500H12A1 1 0 0 1 13 4.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
static DELETE: Icon = Icon::svg(
    "strokes-delete",
    r#"<svg viewBox="0 0 20 20"><path d="M4 6H16M8 6V4H12V6M5.500 6L6.200 16H13.800L14.500 6M8.500 9V13M11.500 9V13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);

/// What the bar can open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    Brush,
    Menu,
}

/// Who gets an event of the pointer.
#[derive(Debug, PartialEq)]
pub enum Goes {
    Canvas,
    Controls,
    /// Only closed something.
    Nowhere,
}

#[derive(Clone, Copy, PartialEq)]
enum Press {
    None,
    Canvas,
    Controls,
    Nowhere,
}

#[derive(Clone)]
pub struct Controls {
    pub open: Option<Open>,
    /// Hidden with the keyboard.
    pub hidden: bool,
    /// Out of the way of the stroke that is being drawn there.
    aside: bool,
    press: Press,
    pub over: bool,
    /// Points.
    at: [f32; 2],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            open: None,
            hidden: false,
            aside: false,
            press: Press::None,
            over: false,
            at: [-1e6; 2],
        }
    }
}

type Rect = [f32; 4];

fn holds(r: Rect, p: [f32; 2], more: f32) -> bool {
    (0..2).all(|i| p[i] >= r[i] - more && p[i] <= r[i] + r[i + 2] + more)
}

/// Of this many cells beside each other.
fn length(cells: usize) -> f32 {
    2.0 * PADDING + cells as f32 * CELL + (cells - 1) as f32 * GAP
}

fn bar(window: [f32; 2]) -> Rect {
    let (w, h) = (length(5), length(1));
    // Whole points stay sharp.
    let x = ((window[0] - w) / 2.0).round();
    [x, window[1] - MARGIN - h, w, h]
}

/// Above the bar.
fn above(window: [f32; 2], size: [f32; 2]) -> Rect {
    let x = ((window[0] - size[0]) / 2.0).round();
    [x, bar(window)[1] - APART - size[1], size[0], size[1]]
}

impl Controls {
    /// What is shown above the bar.
    fn panel(&self, look: Look, pad: bool) -> Option<Panel> {
        match self.open {
            _ if pad => None,
            Some(Open::Menu) => Some(Panel::Menu),
            _ if look.chosen => Some(Panel::Chosen),
            Some(Open::Brush) => Some(Panel::Brush),
            None => None,
        }
    }

    fn areas(&self, window: [f32; 2], look: Look) -> Vec<Rect> {
        if self.hidden || self.aside {
            return Vec::new();
        }
        let panel = self.panel(look, false).map(|p| p.area(window));
        [Some(bar(window)), panel].into_iter().flatten().collect()
    }

    /// `e` in points. The second is true if the controls look different now.
    pub fn route(&mut self, e: Input, window: [f32; 2], look: Look) -> (Goes, bool) {
        let before = (self.open, self.aside);
        if let Input::Move(p) = e {
            self.at = p.map(|v| v as f32);
            let near = holds(bar(window), self.at, NEAR);
            self.aside = near && (self.aside || self.press == Press::Canvas);
        }
        let inside = |c: &Self| c.areas(window, look).iter().any(|&r| holds(r, c.at, 0.0));
        let was_over = self.over;
        self.over = match self.press {
            Press::None => inside(self),
            Press::Controls => true,
            Press::Canvas | Press::Nowhere => false,
        };
        let goes = match (e, self.press) {
            (Input::Move(_), _) if self.over || was_over => Goes::Controls,
            (Input::Primary(true) | Input::Pan(true), _) if self.over => {
                if e == Input::Primary(true) {
                    self.press = Press::Controls;
                }
                Goes::Controls
            }
            (Input::Primary(true), _) => {
                let menu = self.open == Some(Open::Menu);
                self.open = None;
                self.press = if menu { Press::Nowhere } else { Press::Canvas };
                if menu { Goes::Nowhere } else { Goes::Canvas }
            }
            (Input::Primary(false), press) => {
                self.press = Press::None;
                match press {
                    Press::Controls => Goes::Controls,
                    Press::Nowhere => Goes::Nowhere,
                    Press::None | Press::Canvas => Goes::Canvas,
                }
            }
            _ => Goes::Canvas,
        };
        (goes, before != (self.open, self.aside))
    }

    /// Forgets the pointer, and closes what is open.
    pub fn start_over(&mut self) {
        *self = Self {
            hidden: self.hidden,
            ..Self::default()
        };
    }

    fn toggle(&mut self, what: Open) {
        self.open = (self.open != Some(what)).then_some(what);
    }

    /// `pad`: the trackpad is drawn on, so there is no pointer to press anything with, and the bar
    /// only shows what the brush is. `files`: this window keeps drawings.
    pub fn view(&self, window: [f32; 2], look: Look, pad: bool, files: bool) -> Vec<El> {
        if self.hidden {
            return Vec::new();
        }
        let seen = if self.aside { 0.0 } else { 1.0 };
        let mut all = vec![surface("bar", bar(window)).opacity(seen).child(tools(look))];
        if let Some(p) = self.panel(look, pad) {
            let inside = match p {
                Panel::Menu => menu(files, look),
                Panel::Brush => brush(look),
                Panel::Chosen => chosen(look),
            };
            all.push(surface(p.key(), p.area(window)).opacity(seen).child(inside));
        }
        all
    }
}

#[derive(Clone, Copy)]
enum Panel {
    Brush,
    Chosen,
    Menu,
}

impl Panel {
    fn key(self) -> &'static str {
        match self {
            Self::Brush => "brush-panel",
            Self::Chosen => "chosen-panel",
            Self::Menu => "menu",
        }
    }

    fn area(self, window: [f32; 2]) -> Rect {
        let size = match self {
            Self::Brush | Self::Chosen => [length(COLORS.len()), length(2)],
            // As high without files, so that nothing depends on it.
            Self::Menu => {
                let height = ITEMS.len() as f32 * ITEM[1] + 2.0 * PADDING;
                [ITEM[0] + 2.0 * PADDING, height]
            }
        };
        above(window, size)
    }
}

fn ink() -> Color {
    oklch(0.32, 0.01, 280.0)
}

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color::srgba_u8(r, g, b, a)
}

fn surface(key: &'static str, [x, y, w, h]: Rect) -> El {
    el().key(key)
        .size(w, h)
        .absolute(x, y)
        .padding(PADDING)
        .radius(14.0)
        .fill(Color::WHITE)
        .border(1.0, oklcha(0.2, 0.01, 280.0, 0.08))
        .shadow(4.0, 16.0, oklcha(0.2, 0.01, 280.0, 0.10))
}

/// `help`: what it does, and the key that does the same.
fn button(key: impl Into<String>, help: [&str; 2], on: bool, inside: El) -> El {
    let quiet = oklcha(0.2, 0.01, 280.0, 0.06);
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
        .hover(quiet)
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .child(inside);
    if on { e.fill(quiet) } else { e }
}

fn dot(size: f64, c: Color) -> El {
    let size = size as f32;
    el().size(size, size).radius(size / 2.0).fill(c)
}

fn sign(i: &'static Icon) -> El {
    icon(i, 20.0).color(ink())
}

fn cells() -> El {
    row().gap(GAP).items_center()
}

fn tools(look: Look) -> El {
    let width = WIDTHS_PT[look.width].min(LARGEST);
    let brush = dot(width, color(COLORS[look.color]));
    let tool = |key: &'static str, help, tool, i| {
        button(key, help, look.tool == tool, sign(i)).on_press(move |s: &mut State| {
            s.0.borrow_mut().controls.open = None;
            push(s, Input::Use(tool));
        })
    };
    let undo = button("undo", ["Undo", "U"], false, sign(&UNDO));
    cells()
        .child(
            button("brush", ["Brush", "B"], look.tool == Tool::Brush, brush).on_press(
                move |s: &mut State| {
                    if look.tool != Tool::Brush {
                        push(s, Input::Use(Tool::Brush));
                    } else {
                        s.0.borrow_mut().controls.toggle(Open::Brush);
                    }
                },
            ),
        )
        .child(tool("eraser", ["Eraser", "E"], Tool::Eraser, &ERASER))
        .child(tool("select", ["Select", "V"], Tool::Select, &SELECT))
        .child(
            undo.opacity(if look.can_undo { 1.0 } else { 0.3 })
                .on_press(|s: &mut State| push(s, Input::Undo)),
        )
        .child(
            button("more", ["More", ""], false, sign(&MORE))
                .on_press(|s: &mut State| s.0.borrow_mut().controls.toggle(Open::Menu)),
        )
}

fn colors(look: Look) -> El {
    const NAMES: [&str; 6] = ["Black", "Red", "Orange", "Green", "Blue", "Violet"];
    let swatch = |(i, &c): (usize, &[u8; 4])| {
        let number = (i + 1).to_string();
        let help = [NAMES[i], number.as_str()];
        button(
            format!("color-{i}"),
            help,
            i == look.color,
            dot(20.0, color(c)),
        )
        .on_press(move |s: &mut State| push(s, Input::Color(i as u8)))
    };
    cells().children(COLORS.iter().enumerate().map(swatch))
}

fn brush(look: Look) -> El {
    let width = |(i, &w): (usize, &f64)| {
        let name = format!("{w} points");
        let inside = dot(w.min(LARGEST + 6.0), ink());
        button(
            format!("width-{i}"),
            [&name, "+ -"],
            i == look.width,
            inside,
        )
        .on_press(move |s: &mut State| push(s, Input::Size(i as u8)))
    };
    col()
        .gap(GAP)
        .child(colors(look))
        .child(cells().children(WIDTHS_PT.iter().enumerate().map(width)))
}

fn chosen(look: Look) -> El {
    let action = |key: &'static str, help, i, e: Input| {
        button(key, help, false, sign(i)).on_press(move |s: &mut State| push(s, e))
    };
    col().gap(GAP).child(colors(look)).child(
        cells()
            .w_full()
            .child(action(
                "thinner",
                ["Thinner", "-"],
                &THINNER,
                Input::Width(false),
            ))
            .child(action(
                "thicker",
                ["Thicker", "+"],
                &THICKER,
                Input::Width(true),
            ))
            .child(el().grow(1.0))
            .child(action("copy", ["Copy", "⌘C"], &COPY, Input::Copy))
            .child(action("delete", ["Delete", "⌫"], &DELETE, Input::Delete)),
    )
}

const PICTURE: &str = "Save as image…";

type Action = fn(&mut State, &mut Tx);
/// Name, keys, whether it needs a file, and what it does.
const ITEMS: [(&str, &str, bool, Action); 8] = [
    ("Redo", "⇧U", false, |s, _| push(s, Input::Redo)),
    ("Paste", "⌘V", false, |s, _| push(s, Input::Paste(false))),
    ("Draw with the trackpad", "T", false, |s, tx| {
        use_pad(s, true, tx)
    }),
    ("Hide controls", "H", false, |s, _| {
        s.0.borrow_mut().controls.hidden = true;
    }),
    ("New drawing", "⌘N", true, |s, _| ask(&s.0, Command::New)),
    ("Open…", "⌘O", true, choose_file),
    ("Save as…", "⇧⌘S", true, save_as),
    (PICTURE, "⇧⌘E", true, save_picture),
];

fn menu(files: bool, look: Look) -> El {
    let item = |&(name, keys, file, action): &(&'static str, &'static str, bool, Action)| {
        let shown = match name {
            PICTURE if look.chosen => "Save chosen as image…",
            _ => name,
        };
        let e = row()
            .key(name)
            .role("menuitem")
            .label(shown)
            .size(ITEM[0], ITEM[1])
            .items_center()
            .px(10.0)
            .radius(8.0)
            .cursor(Cursor::Default)
            .child(text(shown).font(type_::BODY).color(ink()).grow(1.0))
            .child(
                text(keys)
                    .font(type_::LABEL)
                    .color(oklch(0.55, 0.01, 280.0)),
            );
        if file && !files || name == "Paste" && !look.can_paste {
            return e.opacity(0.35);
        }
        e.hover(oklcha(0.2, 0.01, 280.0, 0.06))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.0.borrow_mut().controls.open = None;
                action(s, tx);
            })
    };
    col().role("menu").children(ITEMS.iter().map(item))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: [f32; 2] = [800.0, 600.0];

    fn middle(r: Rect) -> [f64; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0].map(f64::from)
    }

    fn go(c: &mut Controls, look: Look, e: Input) -> Goes {
        c.route(e, WINDOW, look).0
    }

    #[test]
    fn a_press_belongs_to_the_controls_or_the_canvas_until_it_ends() {
        let (mut c, look) = (Controls::default(), Look::default());
        let on_bar = Input::Move(middle(bar(WINDOW)));
        let on_canvas = Input::Move([200.0, 200.0]);
        let (down, up) = (Input::Primary(true), Input::Primary(false));
        for (e, goes) in [
            (on_canvas, Goes::Canvas),
            (on_bar, Goes::Controls),
            (down, Goes::Controls),
            (on_canvas, Goes::Controls),
            (up, Goes::Controls),
            // Rune hears once that the pointer is gone.
            (on_canvas, Goes::Controls),
            (on_canvas, Goes::Canvas),
            (down, Goes::Canvas),
            (on_bar, Goes::Canvas),
            (up, Goes::Canvas),
        ] {
            assert_eq!(go(&mut c, look, e), goes, "{e:?}");
        }
    }

    #[test]
    fn the_bar_steps_aside_for_a_stroke_and_comes_back_after_it() {
        let (mut c, look) = (Controls::default(), Look::default());
        let on_bar = Input::Move(middle(bar(WINDOW)));
        go(&mut c, look, Input::Move([200.0, 200.0]));
        go(&mut c, look, Input::Primary(true));
        assert!(c.route(on_bar, WINDOW, look).1 && c.aside);
        go(&mut c, look, Input::Primary(false));
        // The next letter can be written there, too.
        assert_eq!(go(&mut c, look, Input::Primary(true)), Goes::Canvas);
        go(&mut c, look, Input::Primary(false));
        assert!(c.aside);
        assert!(c.route(Input::Move([200.0, 200.0]), WINDOW, look).1 && !c.aside);
        assert_eq!(go(&mut c, look, on_bar), Goes::Controls);
    }

    #[test]
    fn a_press_beside_the_menu_only_closes_it_but_the_brush_draws_at_once() {
        let look = Look::default();
        for (open, goes) in [(Open::Menu, Goes::Nowhere), (Open::Brush, Goes::Canvas)] {
            let mut c = Controls {
                open: Some(open),
                ..Default::default()
            };
            go(&mut c, look, Input::Move([100.0, 100.0]));
            assert_eq!(go(&mut c, look, Input::Primary(true)), goes);
            assert_eq!(go(&mut c, look, Input::Primary(false)), goes);
            assert_eq!(c.open, None);
        }
    }

    #[test]
    fn hidden_controls_take_nothing() {
        let mut c = Controls {
            hidden: true,
            ..Default::default()
        };
        let look = Look::default();
        go(&mut c, look, Input::Move(middle(bar(WINDOW))));
        assert_eq!(go(&mut c, look, Input::Primary(true)), Goes::Canvas);
        assert!(c.view(WINDOW, look, false, true).is_empty());
    }

    /// The whole window, as it is pressed with the pointer.
    #[test]
    fn the_buttons_do_what_they_say() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let state = State(shared.clone());
        let mut rt = Runtime::new(state, crate::view, (800.0, 600.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let mut time = 0.0;
        let mut press = |rt: &mut Runtime<State>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
            let areas = shared.borrow().controls.areas(WINDOW, shared.borrow().look);
            assert!(areas.iter().any(|&r| holds(r, [x, y], 0.0)), "{key}");
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            time += 1.0;
            rt.frame(time);
            let queue = std::mem::take(&mut shared.borrow_mut().queue);
            queue.into_iter().map(|e| e.1).collect::<Vec<_>>()
        };
        assert_eq!(press(&mut rt, "eraser"), [Input::Use(Tool::Eraser)]);
        assert_eq!(press(&mut rt, "select"), [Input::Use(Tool::Select)]);
        assert_eq!(press(&mut rt, "undo"), [Input::Undo]);
        assert_eq!(press(&mut rt, "brush"), []);
        assert_eq!(press(&mut rt, "color-3"), [Input::Color(3)]);
        assert_eq!(press(&mut rt, "width-5"), [Input::Size(5)]);
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "Redo"), [Input::Redo]);
        assert!(shared.borrow().controls.open.is_none());
        shared.borrow_mut().look.chosen = true;
        assert_eq!(press(&mut rt, "select"), [Input::Use(Tool::Select)]);
        assert_eq!(press(&mut rt, "copy"), [Input::Copy]);
        assert_eq!(press(&mut rt, "delete"), [Input::Delete]);
        assert_eq!(press(&mut rt, "thicker"), [Input::Width(true)]);
        assert_eq!(press(&mut rt, "more"), []);
        // Nothing has been copied yet.
        assert_eq!(press(&mut rt, "Paste"), []);
        shared.borrow_mut().look.can_paste = true;
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "Paste"), [Input::Paste(false)]);
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "Save as image…"), []);
        assert!(shared.borrow().controls.open.is_some());
        assert_eq!(press(&mut rt, "Hide controls"), []);
        assert!(rt.find("bar").is_none());
    }
}
