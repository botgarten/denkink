//! The few controls over the canvas: a small bar, and what it opens. Where they lie is calculated
//! here, so that it is clear at once whether the pointer draws or presses a button. What is in them
//! is in `panels`.

use crate::board::Look;
use crate::doc::Doc;
use crate::input::{Input, Tool};
use crate::panels::{self, ITEMS, Skin};
use rune::{El, TextEdit};

pub const CELL: f32 = 36.0;
pub const GAP: f32 = 2.0;
pub const PADDING: f32 = 6.0;
/// To the window's edge, and between the bar and what it opens.
const MARGIN: f32 = 16.0;
const APART: f32 = 8.0;
/// A stroke that comes this close makes the bar step aside.
const NEAR: f32 = 24.0;
pub const ITEM: [f32; 2] = [248.0, 28.0];
/// Between groups of items in the menu.
pub const RULE: f32 = 9.0;
/// Of a list: how wide it is, a row, and the most rows without scrolling.
pub const LIST: f32 = 292.0;
pub const ROW: f32 = 34.0;
const ROWS: usize = 9;
pub const HEAD: f32 = 36.0;
/// Where any color can be chosen.
pub const FIELD: [f32; 2] = [226.0, 132.0];
/// The tools, undoing, and the menu.
const CELLS: usize = 7;

/// What the bar can open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    /// What the tool in use can be set to.
    Tool,
    Colors,
    Menu,
    Paper,
    Layers,
    Marks,
    /// All drawings, over the whole window.
    Gallery,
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

/// What gets another name in a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Naming {
    Layer(u16),
    Mark(usize),
    Drawing(std::path::PathBuf),
}

#[derive(Clone)]
pub struct Controls {
    pub open: Option<Open>,
    pub naming: Option<Naming>,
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
            naming: None,
            hidden: false,
            aside: false,
            press: Press::None,
            over: false,
            at: [-1e6; 2],
        }
    }
}

pub type Rect = [f32; 4];

fn holds(r: Rect, p: [f32; 2], more: f32) -> bool {
    (0..2).all(|i| p[i] >= r[i] - more && p[i] <= r[i] + r[i + 2] + more)
}

/// Of this many cells beside each other.
pub fn length(cells: usize) -> f32 {
    2.0 * PADDING + cells as f32 * CELL + (cells - 1) as f32 * GAP
}

fn bar(window: [f32; 2]) -> Rect {
    let (w, h) = (length(CELLS), length(1));
    // Whole points stay sharp.
    let x = ((window[0] - w) / 2.0).round();
    [x, window[1] - MARGIN - h, w, h]
}

/// Above the bar, and never higher than the window.
fn above(window: [f32; 2], size: [f32; 2]) -> Rect {
    let x = ((window[0] - size[0]) / 2.0).round();
    let bottom = bar(window)[1] - APART;
    let h = size[1].min(bottom - APART);
    [x, bottom - h, size[0], h]
}

/// What a panel shows, for its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Brush,
    Eraser,
    Letters,
    Chosen,
    /// Only to unlock it.
    Locked,
    Colors,
    Menu,
    Paper,
    Layers,
    Marks,
    Gallery,
}

impl Panel {
    fn key(self) -> &'static str {
        match self {
            Self::Brush => "brush-panel",
            Self::Eraser => "eraser-panel",
            Self::Letters => "letters-panel",
            Self::Chosen => "chosen-panel",
            Self::Locked => "locked-panel",
            Self::Colors => "colors-panel",
            Self::Menu => "menu",
            Self::Paper => "paper-panel",
            Self::Layers => "layers-panel",
            Self::Marks => "marks-panel",
            Self::Gallery => "gallery",
        }
    }

    fn area(self, window: [f32; 2], doc: &Doc) -> Rect {
        let list = |rows: usize| {
            let rows = rows.clamp(1, ROWS) as f32;
            [LIST, HEAD + rows * ROW + 2.0 * PADDING]
        };
        let size = match self {
            Self::Brush | Self::Chosen => [length(6), length(3)],
            Self::Letters => [length(6), length(2)],
            Self::Eraser => [length(5), length(1)],
            Self::Locked => [length(1), length(1)],
            Self::Colors => {
                let [w, h] = FIELD;
                [w + 2.0 * PADDING, h + 2.0 * PADDING]
            }
            Self::Menu => {
                let rules = ITEMS.iter().filter(|i| i.is_none()).count() as f32;
                let items = ITEMS.len() as f32 - rules;
                let height = items * ITEM[1] + rules * RULE + 2.0 * PADDING;
                [ITEM[0] + 2.0 * PADDING, height]
            }
            Self::Paper => [length(5), length(1)],
            Self::Layers => list(doc.layers.len()),
            Self::Marks => list(doc.marks.len()),
            Self::Gallery => return [0.0, 0.0, window[0], window[1]],
        };
        above(window, size)
    }
}

impl Controls {
    /// What is shown above the bar.
    fn panel(&self, look: Look, pad: bool) -> Option<Panel> {
        let of_choice = look.chosen.then_some(if look.locked {
            Panel::Locked
        } else {
            Panel::Chosen
        });
        match self.open {
            _ if pad => None,
            Some(Open::Menu) => Some(Panel::Menu),
            Some(Open::Paper) => Some(Panel::Paper),
            Some(Open::Layers) => Some(Panel::Layers),
            Some(Open::Marks) => Some(Panel::Marks),
            Some(Open::Gallery) => Some(Panel::Gallery),
            Some(Open::Colors) => Some(Panel::Colors),
            _ if of_choice.is_some() => of_choice,
            _ if look.typing => Some(Panel::Letters),
            Some(Open::Tool) => match look.tool {
                Tool::Brush | Tool::Arrow => Some(Panel::Brush),
                Tool::Eraser => Some(Panel::Eraser),
                Tool::Text => Some(Panel::Letters),
                Tool::Select | Tool::Pipette => None,
            },
            None => None,
        }
    }

    fn areas(&self, window: [f32; 2], look: Look, doc: &Doc) -> Vec<Rect> {
        if self.open == Some(Open::Gallery) {
            return vec![[0.0, 0.0, window[0], window[1]]];
        }
        if self.hidden || self.aside {
            return Vec::new();
        }
        let panel = self.panel(look, false).map(|p| p.area(window, doc));
        [Some(bar(window)), panel].into_iter().flatten().collect()
    }

    /// `e` in points. The second is true if the controls look different now.
    pub fn route(&mut self, e: Input, window: [f32; 2], look: Look, doc: &Doc) -> (Goes, bool) {
        let before = (self.open, self.aside, self.naming.is_some());
        if let Input::Move(p) = e {
            self.at = p.map(|v| v as f32);
            let near = holds(bar(window), self.at, NEAR);
            self.aside = near && (self.aside || self.press == Press::Canvas);
        }
        let inside = |c: &Self| {
            let areas = c.areas(window, look, doc);
            areas.iter().any(|&r| holds(r, c.at, 0.0))
        };
        let was_over = self.over;
        self.over = match self.press {
            Press::None => inside(self),
            Press::Controls => true,
            Press::Canvas | Press::Nowhere => false,
        };
        let goes = match (e, self.press) {
            (Input::Move(_), _) if self.over || was_over => Goes::Controls,
            // Lists can be longer than their panel.
            (Input::Scroll(_) | Input::Wheel(_) | Input::Pinch(_), _) if self.over => {
                Goes::Controls
            }
            (Input::Primary(true) | Input::Pan(true), _) if self.over => {
                if e == Input::Primary(true) {
                    self.press = Press::Controls;
                }
                Goes::Controls
            }
            (Input::Primary(true), _) => {
                // With the settings of a tool open, one goes on drawing. Other panels only close.
                let closes = !matches!(self.open, None | Some(Open::Tool | Open::Colors));
                (self.open, self.naming) = (None, None);
                self.press = if closes {
                    Press::Nowhere
                } else {
                    Press::Canvas
                };
                if closes { Goes::Nowhere } else { Goes::Canvas }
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
        let after = (self.open, self.aside, self.naming.is_some());
        (goes, before != after)
    }

    /// Forgets the pointer, and closes what is open.
    pub fn start_over(&mut self) {
        *self = Self {
            hidden: self.hidden,
            ..Self::default()
        };
    }

    pub fn toggle(&mut self, what: Open) {
        self.open = (self.open != Some(what)).then_some(what);
        self.naming = None;
        // Asked for with the keyboard, too.
        self.hidden = false;
    }

    pub fn close(&mut self) {
        (self.open, self.naming) = (None, None);
    }
}

/// What the window knows when the controls are drawn.
pub struct Seen<'a> {
    pub window: [f32; 2],
    pub look: Look,
    /// The trackpad is drawn on, so there is no pointer to press anything with, and the bar only
    /// shows what the brush is.
    pub pad: bool,
    /// This window keeps drawings.
    pub files: bool,
    pub doc: &'a Doc,
    pub gallery: &'a crate::gallery::Gallery,
    pub name: &'a TextEdit,
}

impl Controls {
    pub fn view(&self, s: &Seen) -> Vec<El> {
        let skin = Skin { dark: s.look.dark };
        if self.open == Some(Open::Gallery) {
            return vec![crate::gallery::view(s, self.naming.as_ref(), skin)];
        }
        if self.hidden {
            return Vec::new();
        }
        let seen = if self.aside { 0.0 } else { 1.0 };
        let surface = |key: &'static str, area: Rect| skin.surface(key, area).opacity(seen);
        let mut all = vec![surface("bar", bar(s.window)).child(panels::tools(s.look, skin))];
        if let Some(p) = self.panel(s.look, s.pad) {
            let inside = panels::panel(p, s, self.naming.as_ref(), skin);
            all.push(surface(p.key(), p.area(s.window, s.doc)).child(inside));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Act;
    use crate::input::View;
    use crate::{Fields, State};
    use backend_capsule::Pattern;

    const WINDOW: [f32; 2] = [800.0, 700.0];

    fn middle(r: Rect) -> [f64; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0].map(f64::from)
    }

    fn go(c: &mut Controls, look: Look, e: Input) -> Goes {
        c.route(e, WINDOW, look, &Doc::default()).0
    }

    #[test]
    fn a_press_belongs_to_the_controls_or_the_canvas_until_it_ends() {
        let (mut c, look) = (Controls::default(), Look::default());
        let on_bar = Input::Move(middle(bar(WINDOW)));
        let on_canvas = Input::Move([200.0, 200.0]);
        let (down, up) = (Input::Primary(true), Input::Primary(false));
        for (e, goes) in [
            (on_canvas, Goes::Canvas),
            (Input::Wheel(1.0), Goes::Canvas),
            (on_bar, Goes::Controls),
            (Input::Wheel(1.0), Goes::Controls),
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
        let (mut c, look, doc) = (Controls::default(), Look::default(), Doc::default());
        let on_bar = Input::Move(middle(bar(WINDOW)));
        go(&mut c, look, Input::Move([200.0, 200.0]));
        go(&mut c, look, Input::Primary(true));
        assert!(c.route(on_bar, WINDOW, look, &doc).1 && c.aside);
        go(&mut c, look, Input::Primary(false));
        // The next letter can be written there, too.
        assert_eq!(go(&mut c, look, Input::Primary(true)), Goes::Canvas);
        go(&mut c, look, Input::Primary(false));
        assert!(c.aside);
        let away = Input::Move([200.0, 200.0]);
        assert!(c.route(away, WINDOW, look, &doc).1 && !c.aside);
        assert_eq!(go(&mut c, look, on_bar), Goes::Controls);
    }

    #[test]
    fn a_press_beside_the_menu_only_closes_it_but_the_brush_draws_at_once() {
        let look = Look::default();
        for (open, goes) in [
            (Open::Menu, Goes::Nowhere),
            (Open::Layers, Goes::Nowhere),
            (Open::Tool, Goes::Canvas),
        ] {
            let mut c = Controls {
                open: Some(open),
                ..Default::default()
            };
            go(&mut c, look, Input::Move([10.0, 100.0]));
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
        go(&mut c, Look::default(), Input::Move(middle(bar(WINDOW))));
        assert_eq!(
            go(&mut c, Look::default(), Input::Primary(true)),
            Goes::Canvas
        );
        // Whoever opens something with a key wants to see it.
        c.toggle(Open::Layers);
        assert!(!c.hidden);
    }

    /// The whole window, as it is pressed with the pointer.
    #[test]
    fn the_buttons_do_what_they_say() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        let mut time = 0.0;
        let mut press = |rt: &mut Runtime<State>, key: &str| {
            time += 1.0;
            rt.update(|_, _| {});
            rt.frame(time);
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
            {
                let s = shared.borrow();
                let areas = s.controls.areas(WINDOW, s.look, &s.doc);
                assert!(areas.iter().any(|&r| holds(r, [x, y], 0.0)), "{key}");
            }
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            time += 1.0;
            rt.frame(time);
            let queue = std::mem::take(&mut shared.borrow_mut().queue);
            queue.into_iter().map(|e| e.1).collect::<Vec<_>>()
        };
        let acts = || std::mem::take(&mut shared.borrow_mut().acts);
        for (key, tool) in [
            ("eraser", Tool::Eraser),
            ("text", Tool::Text),
            ("arrow", Tool::Arrow),
            ("select", Tool::Select),
        ] {
            assert_eq!(press(&mut rt, key), [Input::Use(tool)]);
        }
        assert_eq!(press(&mut rt, "undo"), [Input::Undo]);
        // The brush in use opens its settings.
        assert_eq!(press(&mut rt, "brush"), []);
        assert_eq!(press(&mut rt, "color-3"), [Input::Color(3)]);
        assert_eq!(press(&mut rt, "width-5"), [Input::Size(5)]);
        assert_eq!(press(&mut rt, "marker"), [Input::Marker(true)]);
        assert_eq!(press(&mut rt, "pressure"), [Input::UsePressure(true)]);
        assert_eq!(press(&mut rt, "pipette"), [Input::Use(Tool::Pipette)]);
        assert_eq!(press(&mut rt, "brush"), []);
        assert_eq!(press(&mut rt, "colors"), []);
        let ink = press(&mut rt, "field");
        assert!(matches!(ink[..], [Input::Ink(_), ..]), "{ink:?}");
        shared.borrow_mut().look.tool = Tool::Eraser;
        assert_eq!(press(&mut rt, "eraser"), []);
        assert_eq!(press(&mut rt, "parts"), [Input::Parts(true)]);
        assert_eq!(press(&mut rt, "eraser-2"), [Input::Size(2)]);
        // The menu.
        for (item, does) in [
            ("Show everything", Input::Go(View::All)),
            ("Actual size", Input::Go(View::Full)),
        ] {
            press(&mut rt, "more");
            assert_eq!(press(&mut rt, item), [does]);
            assert!(shared.borrow().controls.open.is_none());
        }
        // Nothing has been copied yet.
        press(&mut rt, "more");
        assert_eq!(press(&mut rt, "Redo"), []);
        shared.borrow_mut().look.can_redo = true;
        press(&mut rt, "more");
        press(&mut rt, "more");
        assert_eq!(press(&mut rt, "Redo"), [Input::Redo]);
        press(&mut rt, "more");
        press(&mut rt, "Paper");
        press(&mut rt, "pattern-1");
        press(&mut rt, "dark");
        assert!(matches!(
            acts()[..],
            [Act::Pattern(Pattern::Dots), Act::Dark(true)]
        ));
        press(&mut rt, "more");
        press(&mut rt, "Layers");
        shared.borrow_mut().doc.add_layer();
        press(&mut rt, "add-layer");
        press(&mut rt, "eye-0");
        press(&mut rt, "layer-0");
        let all = acts();
        assert!(
            matches!(
                all[..],
                [Act::AddLayer, Act::ShowLayer(0, false), Act::UseLayer(0)]
            ),
            "{all:?}"
        );
        press(&mut rt, "layer-down-1");
        press(&mut rt, "layer-remove-1");
        assert!(matches!(
            acts()[..],
            [Act::MoveLayer(1, false), Act::RemoveLayer(1)]
        ));
        press(&mut rt, "more");
        press(&mut rt, "Places");
        press(&mut rt, "add-mark");
        assert!(matches!(acts()[..], [Act::AddMark]));
        // What is chosen.
        press(&mut rt, "more");
        press(&mut rt, "more");
        shared.borrow_mut().look.chosen = true;
        for (key, does) in [
            ("copy", Input::Copy),
            ("delete", Input::Delete),
            ("thicker", Input::Width(true)),
            ("group", Input::Group(true)),
            ("front", Input::Front(true)),
            ("back", Input::Front(false)),
            ("lock", Input::Lock(true)),
        ] {
            assert_eq!(press(&mut rt, key), [does]);
        }
        shared.borrow_mut().look.locked = true;
        assert_eq!(press(&mut rt, "unlock"), [Input::Lock(false)]);
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "Save as…"), []);
        assert!(shared.borrow().controls.open.is_some());
        assert_eq!(press(&mut rt, "Hide controls"), []);
        rt.frame(1000.0);
        assert!(rt.find("bar").is_none());
    }

    /// What is typed goes into a field that nobody sees, and from there to the canvas.
    #[test]
    fn typing_reaches_the_canvas() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        {
            let mut s = shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            s.look.typing = true;
            s.caret = Some([200.0, 200.0]);
            s.opened = Some(("ab".into(), 1));
        }
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        rt.update(|s, tx| {
            crate::poll(s, 0.0, tx);
        });
        rt.frame(1.0);
        rt.frame(2.0);
        rt.key(rune::KeyEvent {
            key: rune::Key::Text("x".into()),
            mods: Default::default(),
        });
        rt.frame(3.0);
        let acts = std::mem::take(&mut shared.borrow_mut().acts);
        assert!(
            matches!(&acts[..], [Act::Type(t, 2, 2)] if t == "axb"),
            "{acts:?}"
        );
    }

    #[test]
    fn a_layer_gets_a_name() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        shared.borrow_mut().controls.open = Some(Open::Layers);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("layer-name-0").expect("the pen");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0);
        rt.frame(2.0);
        // The old name is marked, so typing replaces it.
        for key in [rune::Key::Text("Idee".into()), rune::Key::Enter] {
            rt.key(rune::KeyEvent {
                key,
                mods: Default::default(),
            });
            rt.frame(3.0);
        }
        let s = shared.borrow();
        assert!(
            matches!(&s.acts[..], [Act::NameLayer(0, n)] if n == "Idee"),
            "{:?}",
            s.acts
        );
        assert_eq!(s.controls.naming, None);
    }
}
