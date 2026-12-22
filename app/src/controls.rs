//! The few controls over the canvas: a small bar, and what it opens. Where they lie is calculated
//! here, so that it is clear at once whether the pointer draws or presses a button. What is in them
//! is in `panels`.

use crate::board::{Act, Look};
use crate::doc::Doc;
use crate::input::{Input, Tool};
use crate::panels::{self, ITEMS, Skin};
use rune::{El, TextEdit};
use std::time::{Duration, Instant};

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
/// The keys below a list.
pub const FOOT: f32 = 24.0;
/// Where any color can be chosen.
pub const FIELD: [f32; 2] = [226.0, 132.0];
/// The tools, undoing, and the menu.
const CELLS: usize = 8;

/// Of the search: how wide it is, the field, a hit, and the most hits without scrolling. It lies in the
/// upper left corner, below the buttons of the window.
pub const FIND: [f32; 2] = [420.0, 44.0];
pub const HIT: f32 = 36.0;
const HITS: usize = 7;
const TOP: f32 = 40.0;

/// How much of a window this wide the search takes on its left side, if enough is left beside it.
pub fn beside_search(window: f64) -> Option<f64> {
    let taken = f64::from(MARGIN + FIND[0]);
    (window - taken > 380.0).then_some(taken)
}

/// So long after the pointer has gone back to the canvas, the settings of a tool close.
pub const LINGER: Duration = Duration::from_millis(1500);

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
    Search,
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
    /// The place that was visited last.
    pub mark: Option<usize>,
    /// Hits of the search.
    pub found: usize,
    /// Hidden with the keyboard.
    pub hidden: bool,
    /// Out of the way of the stroke that is being drawn there.
    aside: bool,
    press: Press,
    pub over: bool,
    /// Since when the pointer is over the canvas while something is open.
    outside: Option<Instant>,
    /// Points.
    at: [f32; 2],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            open: None,
            naming: None,
            mark: None,
            found: 0,
            hidden: false,
            aside: false,
            press: Press::None,
            over: false,
            outside: None,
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
    /// With so many hits.
    Search(usize),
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
            Self::Search(_) => "search-panel",
            Self::Gallery => "gallery",
        }
    }

    fn area(self, window: [f32; 2], doc: &Doc) -> Rect {
        let list = |rows: usize| {
            let rows = rows.clamp(1, ROWS) as f32;
            [LIST, HEAD + rows * ROW + FOOT + 2.0 * PADDING]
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
            Self::Search(hits) => {
                // One row says that there is nothing.
                let rows = hits.clamp(1, HITS) as f32;
                let w = FIND[0].min(window[0] - 2.0 * MARGIN);
                let h = FIND[1] + GAP + rows * HIT + FOOT + 2.0 * PADDING;
                return [MARGIN, TOP, w, h];
            }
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
            // These need no pointer.
            Some(Open::Layers) => Some(Panel::Layers),
            Some(Open::Marks) => Some(Panel::Marks),
            Some(Open::Search) => Some(Panel::Search(self.found)),
            _ if pad => None,
            Some(Open::Menu) => Some(Panel::Menu),
            Some(Open::Paper) => Some(Panel::Paper),
            Some(Open::Gallery) => Some(Panel::Gallery),
            Some(Open::Colors) => Some(Panel::Colors),
            _ if of_choice.is_some() => of_choice,
            _ if look.typing => Some(Panel::Letters),
            Some(Open::Tool) => match look.tool {
                Tool::Brush | Tool::Arrow => Some(Panel::Brush),
                Tool::Eraser => Some(Panel::Eraser),
                Tool::Text => Some(Panel::Letters),
                Tool::Select | Tool::Pipette | Tool::Hand => None,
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

    /// Lists stay: they are used with keys, and to go back and forth.
    fn is_short(&self) -> bool {
        use Open::{Colors, Menu, Paper, Tool};
        matches!(self.open, Some(Tool | Colors | Menu | Paper))
    }

    /// Notes where the pointer is. True if somebody has to call `tidy` after `LINGER`.
    pub fn watch(&mut self, now: Instant) -> bool {
        if self.over || !self.is_short() {
            self.outside = None;
            return false;
        }
        let new = self.outside.is_none();
        self.outside.get_or_insert(now);
        new
    }

    /// Closes what the pointer has left for long enough. True if that changed something.
    pub fn tidy(&mut self, now: Instant) -> bool {
        let long = |t: Instant| now.saturating_duration_since(t) >= LINGER;
        let done = self.is_short() && self.outside.is_some_and(long);
        if done {
            self.close();
            self.outside = None;
        }
        done
    }

    /// Forgets the pointer, and closes what is open.
    pub fn start_over(&mut self) {
        *self = Self {
            hidden: self.hidden,
            mark: self.mark,
            ..Self::default()
        };
    }

    pub fn toggle(&mut self, what: Open) {
        self.outside = None;
        self.open = (self.open != Some(what)).then_some(what);
        self.naming = None;
        // Asked for with the keyboard, too.
        self.hidden = false;
    }

    /// Keeps the last visited place in mind when the places change.
    pub fn follow(&mut self, a: &Act, marks: usize) {
        match *a {
            Act::AddMark => self.mark = Some(marks),
            Act::GoToMark(i) => self.mark = Some(i),
            Act::MoveMark(i, up) if self.mark == Some(i) => {
                let to = if up { i.wrapping_sub(1) } else { i + 1 };
                self.mark = Some(if to < marks { to } else { i });
            }
            Act::RemoveMark(i) => {
                self.mark = self.mark.map(|m| if m > i { m - 1 } else { m });
                self.mark = self.mark.map(|m| m.min(marks.saturating_sub(2)));
                self.naming = None;
            }
            Act::MoveMark(..) | Act::RemoveLayer(_) => self.naming = None,
            _ => {}
        }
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
    pub search: &'a crate::search::Search,
    pub find: &'a TextEdit,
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
            let inside = panels::panel(p, s, self, skin);
            let panel = surface(p.key(), p.area(s.window, s.doc)).child(inside);
            all.push(panel.transition(rune::Transition::opacity()));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn settings_close_when_the_pointer_stays_away() {
        let (mut c, look) = (Controls::default(), Look::default());
        let start = Instant::now();
        let ms = |v: u64| start + Duration::from_millis(v);
        let away = [5.0, 5.0];
        let on = middle(bar(WINDOW));
        let to = |c: &mut Controls, p: [f64; 2], t: u64| {
            go(c, look, Input::Move(p));
            c.watch(ms(t))
        };
        for what in [Open::Tool, Open::Menu] {
            c.toggle(what);
            assert!(!to(&mut c, on, 0));
            // One call is enough for one stay.
            assert!(to(&mut c, away, 100) && !to(&mut c, away, 900));
            assert!(!c.tidy(ms(1500)));
            // Back in time, so it begins anew.
            assert!(!to(&mut c, on, 1550) && !c.tidy(ms(1700)));
            assert!(to(&mut c, away, 1800) && !c.tidy(ms(3200)) && c.tidy(ms(3300)));
            assert_eq!(c.open, None);
        }
        c.toggle(Open::Layers);
        assert!(!to(&mut c, away, 5000) && !c.tidy(ms(9000)));
        assert_eq!(c.open, Some(Open::Layers));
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
            ("hand", Tool::Hand),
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

    fn place(name: &str) -> crate::doc::Mark {
        crate::doc::Mark {
            name: name.into(),
            at: bench_core::deep::Place::root(),
            cam: bench_core::camera::Camera {
                center: [0.0; 2],
                zoom: 1.0,
            },
        }
    }

    /// What these keys ask for, one after the other. The canvas does nothing in between.
    fn keys(state: &mut State, all: &[(&str, bool, bool)]) -> Vec<Act> {
        for &(key, shift, alt) in all {
            let key = if key.chars().count() == 1 {
                rune::LogicalKey::Character(key.into())
            } else {
                rune::LogicalKey::Named(key.into())
            };
            let tx = &mut rune::Tx::default();
            let done = crate::on_list(state, &key, shift, alt, tx)
                || crate::on_key(state, &key, shift, tx);
            assert!(done, "{key:?} does nothing");
        }
        std::mem::take(&mut state.0.borrow_mut().acts)
    }

    #[test]
    fn places_are_used_with_keys_alone() {
        let shared = crate::Link::default();
        for pad in [false, true] {
            shared.borrow_mut().pad.on = pad;
            shared.borrow_mut().doc.marks = ["A", "B", "C"].map(place).to_vec();
            shared.borrow_mut().controls = Controls::default();
            let mut state = State(shared.clone(), Fields::default());
            let s = &mut state;
            let to = |acts: Vec<Act>| -> Vec<usize> {
                let one = |a: &Act| match a {
                    Act::GoToMark(i) => *i,
                    other => panic!("{other:?}"),
                };
                acts.iter().map(one).collect()
            };
            // Round and round, with nothing open.
            let (left, right) = (("ArrowLeft", false, false), ("ArrowRight", false, false));
            assert_eq!(
                to(keys(s, &[right, right, right, right, left])),
                [0, 1, 2, 0, 2]
            );
            assert_eq!(shared.borrow().controls.open, None);
            let (up, down) = (("ArrowUp", false, false), ("ArrowDown", false, false));
            assert_eq!(
                to(keys(
                    s,
                    &[("k", false, false), up, down, ("2", false, false)]
                )),
                [1, 2, 1]
            );
            let look = shared.borrow().look;
            assert_eq!(
                shared.borrow().controls.panel(look, pad),
                Some(Panel::Marks)
            );
            // What is chosen stays chosen when it moves.
            let acts = keys(s, &[("ArrowUp", false, true), ("Backspace", false, false)]);
            assert!(
                matches!(acts[..], [Act::MoveMark(1, true), Act::RemoveMark(0)]),
                "{acts:?}"
            );
            let acts = keys(
                s,
                &[
                    ("+", false, false),
                    ("Escape", false, false),
                    ("K", true, false),
                ],
            );
            assert!(matches!(acts[..], [Act::AddMark, Act::AddMark]), "{acts:?}");
            assert_eq!(shared.borrow().controls.open, Some(Open::Marks));
        }
    }

    #[test]
    fn layers_are_used_with_keys_alone() {
        let shared = crate::Link::default();
        for _ in 0..2 {
            shared.borrow_mut().doc.add_layer();
        }
        let mut state = State(shared.clone(), Fields::default());
        let s = &mut state;
        // The uppermost is active, so there is nothing above it.
        let (up, down) = (("ArrowUp", false, false), ("ArrowDown", false, false));
        let acts = keys(s, &[("l", false, false), up, down, down, down, up]);
        assert!(
            matches!(
                acts[..],
                [Act::UseLayer(1), Act::UseLayer(0), Act::UseLayer(1)]
            ),
            "{acts:?}"
        );
        let acts = keys(
            s,
            &[
                ("ArrowUp", false, true),
                ("Space", false, false),
                ("Enter", true, false),
                ("Backspace", false, false),
                ("L", true, false),
                ("Enter", false, false),
            ],
        );
        assert!(
            matches!(
                acts[..],
                [
                    Act::MoveLayer(1, true),
                    Act::ShowLayer(1, false),
                    Act::IntoLayer(1),
                    Act::RemoveLayer(1),
                    Act::AddLayer
                ]
            ),
            "{acts:?}"
        );
        assert_eq!(shared.borrow().controls.naming, Some(Naming::Layer(1)));
        // Tools still have their keys.
        keys(s, &[("Escape", false, false), ("e", false, false)]);
        assert!(!shared.borrow().queue.is_empty());
    }

    #[test]
    fn the_search_is_used_with_keys_alone() {
        use crate::search::{Entry, Kind};
        use rune::{Env, Key, KeyEvent, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        rt.update(crate::open_search);
        let names = ["Garten", "Einkauf", "Gartenplan"];
        let one = |(i, n): (usize, &&str)| Entry::new(Kind::Place(i), n.to_string(), false);
        shared
            .borrow_mut()
            .search
            .begin(names.iter().enumerate().map(one).collect());
        let mut now = 0.0;
        let mut frame = |rt: &mut Runtime<State>| {
            for _ in 0..2 {
                now += 1.0;
                rt.update(|_, _| {});
                rt.frame(now);
            }
        };
        frame(&mut rt);
        assert_eq!(shared.borrow().controls.found, 3);
        for c in ["p", "l", "a", "n"] {
            rt.key(KeyEvent {
                key: Key::Text(c.into()),
                mods: Default::default(),
            });
            frame(&mut rt);
        }
        assert_eq!(shared.borrow().search.hits.len(), 1);
        assert!(rt.find("hit-0").is_some() && rt.find("hit-1").is_none());
        let (x, y) = rt.find("hit-0").expect("the hit");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frame(&mut rt);
        let s = &mut shared.borrow_mut();
        let acts = std::mem::take(&mut s.acts);
        assert!(
            matches!(
                &acts[..],
                [
                    Act::Search,
                    Act::LookAt(Kind::Place(2), true),
                    Act::EndSearch(true)
                ]
            ),
            "{acts:?}"
        );
        assert_eq!(s.controls.open, None);
    }

    /// However the field is left: what was typed is the name.
    #[test]
    fn a_name_needs_no_enter() {
        use rune::{Env, Key, KeyEvent, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        shared.borrow_mut().doc.marks = vec![place("Old")];
        shared.borrow_mut().controls.open = Some(Open::Marks);
        let size = (WINDOW[0], WINDOW[1]);
        let state = State(shared.clone(), Fields::default());
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        let mut now = 0.0;
        let mut frame = |rt: &mut Runtime<State>| {
            now += 1.0;
            rt.update(|_, _| {});
            rt.frame(now);
        };
        let names = || -> Vec<String> {
            let one = |a: Act| match a {
                Act::NameMark(0, n) => n,
                other => panic!("{other:?}"),
            };
            let acts = std::mem::take(&mut shared.borrow_mut().acts);
            acts.into_iter().map(one).collect()
        };
        let begin = |rt: &mut Runtime<State>, frame: &mut dyn FnMut(&mut Runtime<State>)| {
            shared.borrow_mut().controls.open = Some(Open::Marks);
            frame(rt);
            let (x, y) = rt.find("mark-name-0").expect("the pen");
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            frame(rt);
            frame(rt);
        };
        let press = |rt: &mut Runtime<State>, key: Key| {
            rt.key(KeyEvent {
                key,
                mods: Default::default(),
            });
        };
        begin(&mut rt, &mut frame);
        for c in ["H", "o", "f"] {
            press(&mut rt, Key::Text(c.into()));
            frame(&mut rt);
        }
        assert_eq!(names(), ["H", "Ho", "Hof"]);
        // A press on the canvas closes everything, and the name is there already.
        let outside = |shared: &crate::Link| {
            let look = shared.borrow().look;
            let c = &mut shared.borrow_mut().controls;
            for e in [
                Input::Move([5.0, 5.0]),
                Input::Primary(true),
                Input::Primary(false),
            ] {
                c.route(e, WINDOW, look, &Doc::default());
            }
            assert_eq!((c.open, &c.naming), (None, &None));
        };
        outside(&shared);
        frame(&mut rt);
        assert!(names().is_empty());
        // Left empty, it keeps the old one.
        begin(&mut rt, &mut frame);
        press(&mut rt, Key::Text("X".into()));
        frame(&mut rt);
        press(&mut rt, Key::Backspace);
        frame(&mut rt);
        outside(&shared);
        frame(&mut rt);
        assert_eq!(names().last().map(String::as_str), Some("Old"));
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
