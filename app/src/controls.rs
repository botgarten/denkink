//! The few controls over the canvas: a small bar, and what it opens. Where they lie is calculated
//! here, so that it is clear at once whether the pointer draws or presses a button. What is in them
//! is in `panels`.

use crate::board::{Act, Look, Scene};
use crate::doc::Doc;
use crate::input::{Input, Tool};
use crate::keys;
use crate::panels::{self, ITEMS, Skin};
use crate::{crew, people, search, seats, settings, wheel};
use bench_core::Id;
use rune::{El, TextEdit};
use std::time::{Duration, Instant};

pub use crate::skin::{CELL, PADDING};
pub const GAP: f32 = 2.0;
/// To the window's edge, and between the bar and what it opens.
const MARGIN: f32 = 16.0;
const APART: f32 = 8.0;
/// A stroke that comes this close makes the bar step aside.
const NEAR: f32 = 24.0;
pub const ITEM: [f32; 2] = [248.0, 28.0];
/// Between groups of items in the menu.
pub const RULE: f32 = 9.0;
/// How high the title bar is. The window is moved with it, and nothing is drawn there.
pub const STRIP: f32 = 28.0;
/// Of a list: how wide it is, a row, and the most rows without scrolling.
/// The keys below it are words where they have no signs.
pub const LIST: f32 = if cfg!(target_os = "macos") {
    292.0
} else {
    348.0
};
pub const ROW: f32 = 34.0;
const ROWS: usize = 9;
pub const HEAD: f32 = 36.0;
/// The keys below a list.
pub const FOOT: f32 = 24.0;
/// How large the wheel for any color is, if there is room, and what is between it and the row below.
const WHEEL: f32 = 224.0;
pub const BELOW: f32 = 8.0;
/// Six colors or widths, and the wheel.
const COLORS: usize = 7;
/// The tools, undoing, and the menu.
const CELLS: usize = 9;
/// In a window that is narrower, the button for images is only in the menu.
const NARROW: f32 = 640.0;

/// Of the search: how wide it is, the field, a hit, and the most hits without scrolling. It lies in the
/// upper left corner, below the buttons of the window.
pub const FIND: [f32; 2] = [search::WIDE, 44.0];
pub const HIT: f32 = 36.0;
const HITS: usize = 7;
const TOP: f32 = 40.0;
/// How wide a find in another drawing is shown at most.
const PEEK: f32 = 760.0;

/// Where a find in another drawing is shown: beside the search, or below it if the window is narrow.
/// None: there is no room.
pub fn peek(window: [f32; 2], hits: usize) -> Option<Rect> {
    let bottom = bar(window)[1] - APART;
    let [x, y, w] = match search::beside(window[0].into()) {
        Some(taken) => {
            let x = taken as f32 + APART;
            [x, TOP, (window[0] - x - MARGIN).min(PEEK)]
        }
        None => {
            let [x, y, w, h] = Panel::Search(hits).area(window, &Doc::default());
            [x, y + h + APART, w]
        }
    };
    let h = (w * 0.64).round().min(bottom - y);
    (h > 140.0).then_some([x, y, w, h])
}

/// Of this, the part for the picture.
pub fn peek_picture([_, _, w, h]: Rect) -> [f32; 2] {
    [w - 2.0 * PADDING, h - 2.0 * PADDING - HEAD]
}

/// The right button moves the canvas from this distance on, points. A hand is never quite still.
const STILL: f32 = 4.0;

/// So long after the pointer has gone back to the canvas, the settings of a tool close.
pub const LINGER: Duration = Duration::from_millis(1500);

/// What the bar can open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    /// What the tool in use can be set to.
    Tool,
    Colors,
    /// What is inside of a chosen shape.
    Fill,
    Menu,
    Paper,
    Layers,
    Marks,
    Search,
    /// Who may be called to the table.
    Crew,
    /// One of them, by its place among the helpers.
    Helper(usize),
    /// Drawing together with others.
    People,
    /// All drawings, over the whole window.
    Gallery,
    /// All keys, over everything.
    Keys,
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

/// How the pointer is on the word that leads to the keys.
#[derive(Clone, Copy, PartialEq)]
enum Stay {
    Away,
    Since(Instant),
    /// The keys were shown since it came.
    Over,
}

/// What gets another name in a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Naming {
    Layer(Id),
    Mark(usize),
    Drawing(std::path::PathBuf),
    /// A role for an agent: a new one, or the one with this name.
    Role(Option<String>),
    /// The person here, as others see them.
    Me,
    /// None at all: the field looks for a model.
    Model,
    /// Nor here: it says what shall be drawn for the shelf, see `along`.
    Block,
    /// What the person plans, in a drawing that is still empty.
    Plan,
    /// What the person tells somebody who thinks along.
    Tell,
}

#[derive(Clone)]
pub struct Controls {
    pub open: Option<Open>,
    pub naming: Option<Naming>,
    /// Where the menu is, if it was opened with the right button. Points.
    pub menu_at: Option<[f32; 2]>,
    /// Where the right button went down, as long as the pointer has not moved the canvas.
    right: Option<[f32; 2]>,
    /// The drawing that goes to the trash if the answer is yes.
    pub leaving: Option<std::path::PathBuf>,
    /// The place that was visited last.
    pub mark: Option<usize>,
    /// Hits of the search.
    pub found: usize,
    /// Where any color can be chosen.
    pub wheel: wheel::Wheel,
    /// One in another drawing is looked at.
    pub peek: bool,
    /// The title bar is there: always but in full screen.
    pub strip: bool,
    /// Hidden with the keyboard.
    pub hidden: bool,
    /// How many others are at the board, whether they are hidden, and where they take a press.
    pub others: usize,
    pub others_hidden: bool,
    seats: Vec<Rect>,
    /// Drawings can be shared from here, and how high the panel for that is.
    pub shares: bool,
    /// Whose face was made large.
    pub face: Option<u16>,
    people: f32,
    /// How many roles there are for agents.
    pub roles: usize,
    /// What there is to start them with.
    programs: Vec<settings::By>,
    /// How many things each agent goes on doing.
    keeps: Vec<usize>,
    /// What is wrong with the role that is being typed, and which one may be forgotten once that is confirmed.
    pub wrong: Option<&'static str>,
    pub forget: Option<String>,
    /// Names to choose from while a text is typed.
    pub names: Vec<Rect>,
    /// What takes a press of what is shown by somebody who thinks along.
    pub along: Vec<Rect>,
    /// Out of the way of the stroke that is being drawn there.
    aside: bool,
    press: Press,
    pub over: bool,
    /// The same for the word in the corner that leads to the keys.
    hint_aside: bool,
    /// The pointer is on it.
    lit: bool,
    stay: Stay,
    /// Where the pointer was a moment ago while the keys are shown.
    trail: Option<(Instant, [f32; 2])>,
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
            menu_at: None,
            right: None,
            leaving: None,
            mark: None,
            found: 0,
            wheel: wheel::Wheel::default(),
            peek: false,
            strip: false,
            hidden: false,
            others: 0,
            others_hidden: false,
            seats: Vec::new(),
            shares: false,
            face: None,
            people: 0.0,
            roles: 0,
            programs: Vec::new(),
            keeps: Vec::new(),
            wrong: None,
            forget: None,
            names: Vec::new(),
            along: Vec::new(),
            aside: false,
            press: Press::None,
            over: false,
            hint_aside: false,
            lit: false,
            stay: Stay::Away,
            trail: None,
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
    let cells = CELLS - usize::from(window[0] < NARROW);
    let (w, h) = (length(cells), length(1));
    // Whole points stay sharp.
    let x = ((window[0] - w) / 2.0).round();
    [x, window[1] - MARGIN - h, w, h]
}

/// Where the bar ends on its right side.
pub fn bar_end(window: [f32; 2]) -> f32 {
    let [x, _, w, _] = bar(window);
    x + w
}

/// Above the bar, and never higher than the window.
fn above(window: [f32; 2], size: [f32; 2]) -> Rect {
    let x = ((window[0] - size[0]) / 2.0).round();
    let bottom = bar(window)[1] - APART;
    let h = size[1].min(bottom - APART);
    [x, bottom - h, size[0], h]
}

/// A menu at the pointer: below it and to its right, or on the other sides where there is no room. The pointer is on its
/// edge, so that it does not count as one that has left the menu, and nothing is lit yet.
fn beside(at: [f32; 2], window: [f32; 2], size: [f32; 2]) -> Rect {
    const ON: f32 = 3.0;
    let low = [APART, STRIP + APART];
    let h = size[1].min(window[1] - low[1] - APART);
    let size = [size[0], h];
    let [x, y] = [0, 1].map(|i| {
        let after = at[i] - ON;
        let before = at[i] + ON - size[i];
        let fits = after + size[i] <= window[i] - APART;
        let to = if fits || before < low[i] {
            after
        } else {
            before
        };
        to.min(window[i] - APART - size[i]).max(low[i]).round()
    });
    [x, y, size[0], size[1]]
}

/// How large the wheel is in this window.
pub fn wheel(window: [f32; 2]) -> f32 {
    let room = bar(window)[1] - 2.0 * APART - BELOW - length(1);
    WHEEL.min(room).max(0.0).floor()
}

/// What a panel shows, for its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Brush,
    Eraser,
    /// With the choice between a text and a card, and with sizes.
    Letters(bool, bool),
    /// Only the choice between a text, a card and a question.
    Question,
    Chosen,
    /// What is inside of it, and in which color if there is something.
    Fill(bool),
    /// Only to unlock it.
    Locked,
    Colors,
    /// Above the bar, or where one has pressed the right button.
    Menu(Option<[f32; 2]>),
    Paper,
    Layers,
    /// With the switch that lets the view fly there.
    Marks(bool),
    /// With so many hits.
    Search(usize),
    Crew(Calls),
    /// How many things it goes on doing.
    Helper(usize),
    /// So high.
    People(f32),
    Gallery,
    Keys,
}

/// What is in the panel where agents are called.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Calls {
    /// So many roles, and so many lines to choose with what they are started.
    List(usize, usize),
    /// The fields for one role.
    Role,
    /// The models of opencode.
    Models,
}

impl Panel {
    fn key(self) -> &'static str {
        match self {
            Self::Brush => "brush-panel",
            Self::Eraser => "eraser-panel",
            Self::Letters(..) | Self::Question => "letters-panel",
            Self::Chosen => "chosen-panel",
            Self::Fill(_) => "fill-panel",
            Self::Locked => "locked-panel",
            Self::Colors => "colors-panel",
            Self::Menu(_) => "menu",
            Self::Paper => "paper-panel",
            Self::Layers => "layers-panel",
            Self::Marks(_) => "marks-panel",
            Self::Search(_) => "search-panel",
            Self::Crew(_) => "crew-panel",
            Self::Helper(_) => "helper-panel",
            Self::People(_) => "people-panel",
            Self::Gallery => "gallery",
            Self::Keys => "keys",
        }
    }

    fn area(self, window: [f32; 2], doc: &Doc) -> Rect {
        let list = |rows: usize| {
            let rows = rows.clamp(1, ROWS) as f32;
            [LIST, HEAD + rows * ROW + FOOT + 2.0 * PADDING]
        };
        let size = match self {
            Self::Brush | Self::Chosen => [length(COLORS), length(3)],
            Self::Letters(choice, sizes) => [
                length(COLORS),
                // Whoever writes a text can give it a form.
                length(
                    1 + usize::from(choice) + usize::from(sizes) + usize::from(sizes && !choice),
                ),
            ],
            Self::Question => [length(3), length(1)],
            Self::Eraser => [length(5), length(1)],
            Self::Fill(false) => [length(3), length(1)],
            Self::Fill(true) => [length(6), length(2)],
            Self::Locked => [length(1), length(1)],
            Self::Colors => [length(COLORS), wheel(window) + BELOW + length(1)],
            Self::Menu(at) => {
                let rules = ITEMS.iter().filter(|i| i.is_none()).count() as f32;
                let items = ITEMS.len() as f32 - rules;
                let height = items * ITEM[1] + rules * RULE + 2.0 * PADDING;
                let size = [ITEM[0] + 2.0 * PADDING, height];
                if let Some(at) = at {
                    return beside(at, window, size);
                }
                size
            }
            Self::Paper => [length(5), length(1)],
            Self::Layers => list(doc.layers.len()),
            Self::Marks(turn) => {
                let [w, h] = list(doc.marks.len());
                [w, h + if turn { ROW } else { 0.0 }]
            }
            Self::Search(hits) => {
                // One row says that there is nothing.
                let rows = hits.clamp(1, HITS) as f32;
                let w = FIND[0].min(window[0] - 2.0 * MARGIN);
                let h = FIND[1] + GAP + rows * HIT + FOOT + 2.0 * PADDING;
                return [MARGIN, TOP, w, h];
            }
            Self::Crew(calls) => return seats::crew_area(window, calls),
            Self::Helper(keeps) => return seats::helper_area(window, keeps),
            Self::People(h) => return people::area(window, h),
            Self::Gallery | Self::Keys => return [0.0, 0.0, window[0], window[1]],
        };
        above(window, size)
    }
}

impl Controls {
    /// What is shown above the bar.
    fn panel(&self, look: Look, pad: bool) -> Option<Panel> {
        let of_choice = (look.chosen && !look.folded).then_some(if look.locked {
            Panel::Locked
        } else {
            Panel::Chosen
        });
        match self.open {
            // These need no pointer.
            Some(Open::Layers) => Some(Panel::Layers),
            Some(Open::Marks) => Some(Panel::Marks(look.flies.is_some())),
            Some(Open::Search) => Some(Panel::Search(self.found)),
            Some(Open::Keys) => Some(Panel::Keys),
            _ if pad => None,
            Some(Open::Crew) => Some(Panel::Crew(match self.naming {
                Some(Naming::Role(_)) => Calls::Role,
                Some(Naming::Model) => Calls::Models,
                _ => Calls::List(self.roles, crew::choices(&self.programs, look.by)),
            })),
            Some(Open::Helper(i)) => Some(Panel::Helper(self.keeps.get(i).copied().unwrap_or(0))),
            Some(Open::People) => Some(Panel::People(self.people)),
            Some(Open::Menu) => Some(Panel::Menu(self.menu_at)),
            Some(Open::Paper) => Some(Panel::Paper),
            Some(Open::Gallery) => Some(Panel::Gallery),
            Some(Open::Colors) if wheel::is_for(&look) => Some(Panel::Colors),
            Some(Open::Fill) if look.chosen && look.fill.is_some() => {
                look.fill.map(|f| Panel::Fill(f.is_some()))
            }
            _ if of_choice.is_some() => of_choice,
            _ if look.asks => None,
            _ if look.typing => Some(Panel::Letters(false, !look.card)),
            Some(Open::Tool) => match look.tool {
                Tool::Brush | Tool::Arrow => Some(Panel::Brush),
                Tool::Eraser => Some(Panel::Eraser),
                Tool::Ask => Some(Panel::Question),
                Tool::Text | Tool::Card => Some(Panel::Letters(true, look.tool == Tool::Text)),
                Tool::Select | Tool::Pipette | Tool::Hand => None,
            },
            // What was chosen is gone, or the tool has no color.
            Some(Open::Fill | Open::Colors) | None => None,
        }
    }

    fn peek_area(&self, window: [f32; 2]) -> Option<Rect> {
        let on = self.peek && self.open == Some(Open::Search);
        on.then(|| peek(window, self.found)).flatten()
    }

    fn strip_area(&self, window: [f32; 2]) -> Option<Rect> {
        self.strip.then_some([0.0, 0.0, window[0], STRIP])
    }

    fn areas(&self, window: [f32; 2], look: Look, doc: &Doc) -> Vec<Rect> {
        let mut all: Vec<_> = self.strip_area(window).into_iter().collect();
        all.extend(self.areas_below(window, look, doc));
        all
    }

    fn areas_below(&self, window: [f32; 2], look: Look, doc: &Doc) -> Vec<Rect> {
        if matches!(self.open, Some(Open::Gallery | Open::Keys)) {
            return vec![[0.0, 0.0, window[0], window[1]]];
        }
        if self.hidden {
            return self.names.clone();
        }
        if self.aside {
            return [&self.seats[..], &self.names[..]].concat();
        }
        let panel = self.panel(look, false).map(|p| p.area(window, doc));
        let peek = self.peek_area(window);
        let hint = keys::hint_area(window).filter(|_| !self.hint_aside);
        let all = [hint, Some(bar(window)), panel, peek];
        let seats = self.seats.iter().chain(&self.names).chain(&self.along);
        let seats = seats.copied();
        all.into_iter().flatten().chain(seats).collect()
    }

    /// `e` in points. The second is true if the controls look different now.
    pub fn route(&mut self, e: Input, window: [f32; 2], look: Look, doc: &Doc) -> (Goes, bool) {
        let looks = |c: &Self| (c.open, c.aside, c.hint_aside, c.lit, c.naming.is_some());
        let before = looks(self);
        let hint = keys::hint_area(window);
        let on_hint = |c: &Self, more| hint.is_some_and(|r| holds(r, c.at, more));
        if let Input::Move(p) = e {
            self.at = p.map(|v| v as f32);
            let far = |p: [f32; 2]| (p[0] - self.at[0]).hypot(p[1] - self.at[1]) > STILL;
            if self.right.is_some_and(far) {
                self.right = None;
            }
            let near = holds(bar(window), self.at, NEAR);
            self.aside = near && (self.aside || self.press == Press::Canvas);
            let near = on_hint(self, NEAR);
            self.hint_aside = near && (self.hint_aside || self.press == Press::Canvas);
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
                // The system moves the window from here on, and may keep the end of the press to itself.
                let strip = self.strip_area(window);
                let on_strip = strip.is_some_and(|r| holds(r, self.at, 0.0));
                if e == Input::Primary(true) && !on_strip {
                    self.press = Press::Controls;
                    // Whoever takes a tool is done with the name, and its keys work again.
                    if self.open != Some(Open::Gallery) && holds(bar(window), self.at, 0.0) {
                        self.naming = None;
                    }
                }
                Goes::Controls
            }
            (Input::Primary(true), _) => {
                // With the settings of a tool open, one goes on drawing. Other panels only close.
                let closes = !matches!(
                    self.open,
                    None | Some(Open::Tool | Open::Colors | Open::Fill)
                );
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
                    Press::None if self.over => Goes::Controls,
                    Press::None | Press::Canvas => Goes::Canvas,
                }
            }
            _ => Goes::Canvas,
        };
        let free = !self.hidden && !self.hint_aside && self.press != Press::Canvas;
        self.lit =
            free && !matches!(self.open, Some(Open::Gallery | Open::Keys)) && on_hint(self, 0.0);
        (goes, before != looks(self))
    }

    /// The right button, or a tap with two fingers on a trackpad, after `route` has seen it. Held and moved it moves the
    /// canvas. Let go where it was pressed, it opens the menu there. True if it did.
    pub fn right(&mut self, pressed: bool) -> bool {
        let free = !self.over && self.press == Press::None;
        if pressed {
            self.right = free.then_some(self.at);
            return false;
        }
        let Some(at) = self.right.take().filter(|_| free) else {
            return false;
        };
        self.show(Open::Menu);
        // Asked for, as with the keyboard.
        (self.menu_at, self.hidden) = (Some(at), false);
        // It lies below the pointer, which may stay where it is.
        self.over = true;
        true
    }

    /// What is there of others now.
    pub fn see_others(
        &mut self,
        scene: &Scene,
        crew: &crew::Seen,
        people: &people::Seen,
        window: [f64; 2],
    ) {
        (self.others, self.roles) = (scene.count, crew.roles.len());
        self.programs.clone_from(&crew.found);
        self.keeps = crew.helpers.iter().map(crew::Helper::lines).collect();
        self.people = people::height(people);
        let with = seats::With::new(scene, crew, people, self.shares, self.face);
        let asked = people.asks().is_some()
            || people.table_asked().is_some()
            || people::call_of(people).is_some();
        // It comes after the others, and is longer.
        let long = !asked && scene.knocking.is_empty() && people::mine_of(people).is_some();
        let asked = asked || long;
        self.seats = seats::areas(scene, with, asked, long, window.map(|v| v as f32));
        let there = match self.open {
            Some(Open::Crew) => scene.has_table(),
            Some(Open::Helper(i)) => i < crew.helpers.len(),
            _ => true,
        };
        if !there {
            self.close();
        }
    }

    /// Lists stay: they are used with keys, and to go back and forth.
    fn is_short(&self) -> bool {
        use Open::{Colors, Fill, Menu, Paper, Tool};
        matches!(self.open, Some(Tool | Colors | Fill | Menu | Paper))
    }

    /// The pointer is nowhere anymore.
    pub fn leave(&mut self) {
        (self.lit, self.stay) = (false, Stay::Away);
    }

    /// Notes where the pointer is. Says after how long somebody has to call `tidy`, if at all.
    pub fn watch(&mut self, now: Instant) -> Option<Duration> {
        if self.open == Some(Open::Keys) {
            // Not again before the pointer comes back to the word.
            self.stay = Stay::Over;
            let (since, from) = *self.trail.get_or_insert((now, self.at));
            let far = (self.at[0] - from[0]).hypot(self.at[1] - from[1]);
            if now.saturating_duration_since(since) > keys::FLICK_TIME {
                self.trail = Some((now, self.at));
            } else if far > keys::FLICK {
                self.close();
            }
            return None;
        }
        self.trail = None;
        match self.stay {
            _ if !self.lit => self.stay = Stay::Away,
            Stay::Away => {
                self.stay = Stay::Since(now);
                return Some(keys::HOLD);
            }
            _ => {}
        }
        self.outside_since(now).then_some(LINGER)
    }

    fn outside_since(&mut self, now: Instant) -> bool {
        // Whoever turns the wheel may leave it with the pointer.
        if self.over || self.wheel.is_held() || !self.is_short() {
            self.outside = None;
            return false;
        }
        let new = self.outside.is_none();
        self.outside.get_or_insert(now);
        new
    }

    /// Closes what the pointer has left for long enough. True if that changed something.
    pub fn tidy(&mut self, now: Instant) -> bool {
        let rested = |t: Instant| now.saturating_duration_since(t) >= keys::HOLD;
        if matches!(self.stay, Stay::Since(t) if rested(t)) && self.press == Press::None {
            self.stay = Stay::Over;
            if self.open != Some(Open::Keys) {
                self.toggle(Open::Keys);
                self.lit = false;
                // Whatever the pointer does until then belongs to the page.
                self.over = true;
                return true;
            }
        }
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
            others: self.others,
            others_hidden: self.others_hidden,
            seats: std::mem::take(&mut self.seats),
            shares: self.shares,
            face: self.face,
            people: self.people,
            mark: self.mark,
            ..Self::default()
        };
    }

    /// Goes there from wherever one was, done with what was open.
    pub fn show(&mut self, what: Open) {
        (self.open, self.naming, self.leaving) = (Some(what), None, None);
        (self.forget, self.menu_at, self.outside) = (None, None, None);
    }

    pub fn toggle(&mut self, what: Open) {
        (self.outside, self.menu_at) = (None, None);
        self.open = (self.open != Some(what)).then_some(what);
        (self.naming, self.leaving) = (None, None);
        // Asked for with the keyboard, too.
        self.hidden = false;
    }

    /// Keeps the last visited place in mind when the places change.
    pub fn follow(&mut self, a: &Act, marks: usize) {
        match *a {
            Act::AddMark => self.mark = Some(marks),
            Act::GoToMark(i) => (self.mark, self.naming) = (Some(i), None),
            Act::MoveMark(i, up) if self.mark == Some(i) => {
                let to = if up { i.wrapping_sub(1) } else { i + 1 };
                self.mark = Some(if to < marks { to } else { i });
            }
            Act::RemoveMark(i) => {
                self.mark = self.mark.map(|m| if m > i { m - 1 } else { m });
                self.mark = self.mark.map(|m| m.min(marks.saturating_sub(2)));
                self.naming = None;
            }
            Act::MoveMark(..) | Act::RemoveLayer(_) | Act::UseLayer(_) => self.naming = None,
            _ => {}
        }
    }

    /// Ends naming what is not there any more: no field could be left then.
    pub fn check(&mut self, doc: &Doc) {
        let there = match self.naming {
            Some(Naming::Layer(id)) => doc.layers.iter().any(|l| l.id == id),
            Some(Naming::Mark(i)) => i < doc.marks.len(),
            Some(
                Naming::Drawing(_)
                | Naming::Role(_)
                | Naming::Me
                | Naming::Model
                | Naming::Block
                | Naming::Plan
                | Naming::Tell,
            )
            | None => true,
        };
        if !there {
            self.naming = None;
        }
    }

    pub fn close(&mut self) {
        (self.open, self.naming, self.leaving) = (None, None, None);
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
    /// What a new agent does.
    pub does: &'a TextEdit,
    pub others: &'a Scene,
    pub crew: &'a crew::Seen,
    pub people: &'a people::Seen,
    pub search: &'a crate::search::Search,
    pub peek: Option<&'a crate::Peek>,
    pub find: &'a TextEdit,
    /// What the menu says about thinking along, and whether that is possible.
    pub along: (String, bool),
}

impl Controls {
    pub fn view(&self, s: &Seen) -> Vec<El> {
        let skin = Skin { dark: s.look.dusk };
        if self.open == Some(Open::Gallery) {
            return vec![crate::gallery::view(s, self, skin)];
        }
        if self.hidden {
            return Vec::new();
        }
        let seen = if self.aside { 0.0 } else { 1.0 };
        let surface = |key: &'static str, area: Rect| skin.surface(key, area).opacity(seen);
        let mut all = seats::at_the_edge(s, self.shares, self.face, skin);
        if self.open.is_none() {
            all.extend(seats::said(s, self.face, skin));
        }
        all.push(surface("bar", bar(s.window)).child(panels::tools(
            s.look,
            s.window[0] >= NARROW,
            skin,
        )));
        if let Some(area) = keys::hint_area(s.window).filter(|_| !s.pad) {
            all.push(keys::hint(area, self.lit, self.hint_aside, skin));
        }
        if let Some((_, words)) = s.people.said.as_ref().filter(|_| self.open.is_none()) {
            all.push(crate::people::said(words, s.window, skin));
        }
        if self.open == Some(Open::Keys) {
            all.push(keys::page(s.window, skin));
        } else if let Some(p) = self.panel(s.look, s.pad) {
            let inside = panels::panel(p, s, self, skin);
            let panel = surface(p.key(), p.area(s.window, s.doc)).child(inside);
            all.push(panel.transition(rune::Transition::opacity()));
        }
        if let Some(area) = self.peek_area(s.window) {
            all.extend(panels::peek(s, area, skin).map(|e| e.opacity(seen)));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session;

    /// The layer that a drawing begins with, and the one that comes next.
    const FIRST: Id = Id::NONE;
    const SECOND: Id = Id { who: 0, n: 1 };
    use crate::input::{Inside, View};
    use crate::settings::Nib;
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
    fn the_right_button_opens_the_menu_where_it_is_pressed_or_moves_the_canvas() {
        let (look, doc) = (Look::default(), Doc::default());
        let press = |c: &mut Controls, on: bool| {
            let goes = go(c, look, Input::Pan(on));
            (goes, c.right(on))
        };
        let menu = |c: &Controls| c.panel(look, false).unwrap().area(WINDOW, &doc);
        // In every part of the window all of it can be seen, and the pointer is on its edge.
        for x in [20.0, 400.0, 790.0] {
            for y in [40.0, 300.0, 600.0] {
                let mut c = Controls::default();
                go(&mut c, look, Input::Move([x, y]));
                assert_eq!(press(&mut c, true), (Goes::Canvas, false));
                // Not quite still.
                go(&mut c, look, Input::Move([x + 2.0, y + 1.0]));
                assert_eq!(press(&mut c, false), (Goes::Canvas, true));
                assert_eq!(c.open, Some(Open::Menu));
                let [a, b, w, h] = menu(&c);
                assert!(a >= 0.0 && b >= STRIP && a + w <= WINDOW[0] && b + h <= WINDOW[1]);
                assert!(holds([a, b, w, h], [x as f32, y as f32], 1.0), "{x} {y}");
                // It does not go away while the pointer rests there.
                let now = Instant::now();
                c.watch(now);
                assert!(!c.tidy(now + LINGER * 2));
                // From the bar it opens where it always was.
                c.toggle(Open::Menu);
                c.toggle(Open::Menu);
                assert_eq!(c.menu_at, None);
            }
        }
        // Moved, it takes the canvas along.
        let mut c = Controls::default();
        go(&mut c, look, Input::Move([300.0, 300.0]));
        press(&mut c, true);
        go(&mut c, look, Input::Move([330.0, 300.0]));
        go(&mut c, look, Input::Move([300.0, 300.0]));
        assert_eq!(press(&mut c, false), (Goes::Canvas, false));
        assert_eq!(c.open, None);
        // On the bar, and while a line is drawn, it does nothing.
        go(&mut c, look, Input::Move(middle(bar(WINDOW))));
        press(&mut c, true);
        assert!(!press(&mut c, false).1);
        go(&mut c, look, Input::Move([300.0, 300.0]));
        go(&mut c, look, Input::Primary(true));
        press(&mut c, true);
        assert!(!press(&mut c, false).1 && c.open.is_none());
        go(&mut c, look, Input::Primary(false));
        // A press beside it only closes it, and another right one brings it there.
        for right in [false, true] {
            press(&mut c, true);
            assert!(press(&mut c, false).1);
            go(&mut c, look, Input::Move([700.0, 100.0]));
            if right {
                press(&mut c, true);
                assert!(press(&mut c, false).1);
                assert_eq!(c.menu_at, Some([700.0, 100.0]));
            } else {
                assert_eq!(go(&mut c, look, Input::Primary(true)), Goes::Nowhere);
                go(&mut c, look, Input::Primary(false));
                go(&mut c, look, Input::Move([300.0, 300.0]));
            }
        }
    }

    #[test]
    fn what_is_pasted_from_the_menu_at_the_pointer_goes_there() {
        use rune::{PointerButton, WindowEvent};
        let shared = crate::Link::default();
        {
            let s = &mut *shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            s.pad.scale = 2.0;
        }
        let mut state = State(shared.clone(), Fields::default());
        let mut send = |e: WindowEvent| crate::on_event(&mut state, &e, &mut rune::Tx::default());
        let moved = |x: f64, y: f64| WindowEvent::PointerMoved {
            x: (x / 2.0) as f32,
            y: (y / 2.0) as f32,
            physical_x: x,
            physical_y: y,
            mods: rune::Mods::default(),
        };
        let press = |button, pressed| WindowEvent::PointerButton {
            button,
            pressed,
            position: None,
            mods: rune::Mods::default(),
        };
        for button in [PointerButton::Middle, PointerButton::Secondary] {
            send(moved(400.0, 300.0));
            send(press(button, true));
            send(press(button, false));
        }
        // Only the right one opens it, and the canvas is not held any more.
        assert_eq!(shared.borrow().controls.menu_at, Some([200.0, 150.0]));
        assert_eq!(shared.borrow().controls.open, Some(Open::Menu));
        let last = |n: usize| {
            let s = shared.borrow();
            let all: Vec<Input> = s.queue.iter().map(|e| e.1).collect();
            all[all.len() - n..].to_vec()
        };
        assert_eq!(last(1), [Input::Pan(false)]);
        send(moved(500.0, 700.0));
        crate::paste_at_menu(&mut state);
        assert_eq!(last(2), [Input::Move([400.0, 300.0]), Input::Paste(true)]);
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
            c.watch(ms(t)).is_some()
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

    /// The pointer may leave the wheel while it turns, for as long as it wants. After that, the wheel closes as others.
    #[test]
    fn the_wheel_stays_while_it_is_turned() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        shared.borrow_mut().controls.open = Some(Open::Colors);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        rt.update(|_, _| {});
        rt.frame(1.0);
        let (x, y) = rt.find("wheel").unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 400.0, y - 200.0);
        rt.frame(2.0);
        let look = Look::default();
        let away = Input::Move([60.0, 60.0]);
        let now = Instant::now();
        let later = |s: f64| now + Duration::from_secs_f64(s);
        {
            let c = &mut shared.borrow_mut().controls;
            assert!(c.wheel.is_held());
            go(c, look, away);
            assert!(c.watch(later(0.0)).is_none() && !c.tidy(later(9.0)));
        }
        rt.pointer_up(x + 400.0, y - 200.0);
        rt.frame(3.0);
        let s = &mut *shared.borrow_mut();
        // Only the last color of a picture goes to the canvas: up there, the hue at its strongest.
        let inks = s.queue.iter().filter(|e| matches!(e.1, Input::Ink(_)));
        assert_eq!(inks.count(), 1);
        let c = &mut s.controls;
        assert!(!c.wheel.is_held());
        go(c, look, away);
        assert!(c.watch(later(10.0)).is_some() && c.tidy(later(12.0)));
        assert!(c.open.is_none());
    }

    /// Only what has a color has the wheel.
    #[test]
    fn the_wheel_is_there_for_everything_that_draws() {
        let c = Controls {
            open: Some(Open::Colors),
            ..Default::default()
        };
        for tool in [Tool::Brush, Tool::Arrow, Tool::Text, Tool::Card] {
            let look = Look {
                tool,
                ..Look::default()
            };
            assert_eq!(c.panel(look, false), Some(Panel::Colors));
        }
        for tool in [Tool::Eraser, Tool::Select, Tool::Hand, Tool::Ask] {
            let look = Look {
                tool,
                ..Look::default()
            };
            assert_eq!(c.panel(look, false), None);
        }
        // Also in a window that is hardly high enough.
        for h in [260.0, 400.0, 900.0] {
            let [_, y, _, high] = Panel::Colors.area([700.0, h], &Doc::default());
            assert!(y >= 0.0 && high <= h, "{h}");
        }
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
        assert_eq!(press(&mut rt, "marker"), [Input::Nib(Nib::Marker)]);
        assert_eq!(press(&mut rt, "glow"), [Input::Nib(Nib::Glow)]);
        assert_eq!(press(&mut rt, "pressure"), [Input::UsePressure(true)]);
        assert_eq!(press(&mut rt, "pipette"), [Input::Use(Tool::Pipette)]);
        assert_eq!(press(&mut rt, "brush"), []);
        assert_eq!(press(&mut rt, "colors"), []);
        let ink = press(&mut rt, "wheel");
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
        press(&mut rt, "eye-0.0");
        press(&mut rt, "layer-0.0");
        let all = acts();
        assert!(
            matches!(
                all[..],
                [
                    Act::AddLayer,
                    Act::ShowLayer(FIRST, false),
                    Act::UseLayer(FIRST)
                ]
            ),
            "{all:?}"
        );
        // Another one was pressed, so the new one keeps its name.
        assert_eq!(shared.borrow().controls.naming, None);
        shared.borrow_mut().doc.active = SECOND;
        press(&mut rt, "layer-down-0.1");
        press(&mut rt, "layer-remove-0.1");
        assert!(matches!(
            acts()[..],
            [Act::MoveLayer(SECOND, false), Act::RemoveLayer(SECOND)]
        ));
        press(&mut rt, "more");
        press(&mut rt, "Places");
        press(&mut rt, "add-mark");
        assert!(matches!(acts()[..], [Act::AddMark]));
        assert_eq!(shared.borrow().controls.naming, Some(Naming::Mark(0)));
        assert_eq!(press(&mut rt, "arrow"), [Input::Use(Tool::Arrow)]);
        assert_eq!(shared.borrow().controls.naming, None);
        press(&mut rt, "more");
        press(&mut rt, "Places");
        press(&mut rt, "add-mark");
        assert!(shared.borrow().controls.naming.is_some());
        press(&mut rt, "add-mark-back");
        assert_eq!(shared.borrow().controls.naming, None);
        press(&mut rt, "more");
        acts();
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
        // Not in the way of a move, until the tool is pressed again.
        {
            let look = &mut shared.borrow_mut().look;
            (look.tool, look.folded) = (Tool::Select, true);
        }
        assert_eq!(press(&mut rt, "select"), [Input::Use(Tool::Select)]);
        assert!(rt.find("delete").is_none());
        shared.borrow_mut().look.folded = false;
        assert_eq!(press(&mut rt, "select"), []);
        assert!(rt.find("delete").is_some());
        // What is inside is only asked where there is an inside, and its color only if it has one.
        assert!(rt.find("fill").is_none());
        shared.borrow_mut().look.fill = Some(None);
        assert_eq!(press(&mut rt, "fill"), []);
        assert!(rt.find("inside-1").is_none());
        assert_eq!(press(&mut rt, "hatch"), [Input::Fill(Inside::Hatching)]);
        shared.borrow_mut().look.fill = Some(Some(bench_core::Fill {
            hatch: true,
            color: None,
        }));
        assert_eq!(press(&mut rt, "inside-1"), [Input::FillColor(1)]);
        assert_eq!(press(&mut rt, "empty"), [Input::Fill(Inside::Nothing)]);
        shared.borrow_mut().controls.close();
        shared.borrow_mut().look.locked = true;
        assert_eq!(press(&mut rt, "unlock"), [Input::Lock(false)]);
        assert_eq!(press(&mut rt, "more"), []);
        assert_eq!(press(&mut rt, "Save as…"), []);
        assert!(shared.borrow().controls.open.is_some());
        assert_eq!(press(&mut rt, "Hide controls"), []);
        rt.frame(1000.0);
        assert!(rt.find("bar").is_none());
    }

    /// What stands at the right edge goes with it, and so does the place where it takes a press.
    #[test]
    fn the_buttons_at_the_edge_take_a_press_after_the_window_was_resized() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        {
            let s = &mut *shared.borrow_mut();
            s.controls.shares = true;
            crate::fit(s, WINDOW.map(f64::from));
            crate::see_people(s);
        }
        for more in [0.0, 277.0, -118.0] {
            let window = [WINDOW[0] + more, WINDOW[1] - 83.0];
            crate::fit(&mut shared.borrow_mut(), window.map(f64::from));
            let state = State(shared.clone(), Fields::default());
            let env = Env::new(true, 2.0);
            let mut rt = Runtime::new(state, crate::view, (window[0], window[1]), env);
            rt.frame(0.0);
            let (x, y) = rt.find("people").unwrap();
            assert!((window[0] - 40.0..window[0]).contains(&x), "{x}");
            let s = &mut *shared.borrow_mut();
            for (e, goes) in [
                (Input::Move([x, y].map(f64::from)), Goes::Controls),
                (Input::Primary(true), Goes::Controls),
                (Input::Primary(false), Goes::Controls),
                (Input::Move([200.0, 200.0]), Goes::Controls),
                (Input::Move([210.0, 200.0]), Goes::Canvas),
            ] {
                assert_eq!(s.controls.route(e, window, s.look, &s.doc).0, goes, "{e:?}");
            }
        }
    }

    #[test]
    fn the_seats_of_others_take_a_press_and_one_key_hides_them() {
        use crate::board::{Seat, Sign, Way};
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        let scene = Scene {
            count: 1,
            seats: vec![Seat {
                who: 7,
                name: "scout".into(),
                color: 3,
                agent: true,
                here: true,
                way: Some(Way::Left),
            }],
            signs: vec![Sign {
                way: Way::Down,
                count: 4,
                color: 3,
                at: [300.0, 2000.0],
            }],
            ..Scene::default()
        };
        {
            let mut s = shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            let crew = crew::Seen::default();
            let people = people::Seen::default();
            s.controls
                .see_others(&scene, &crew, &people, WINDOW.map(f64::from));
            s.others = scene;
        }
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        for (key, time) in [("seat-7", 1.0), ("new-Down", 2.0)] {
            let (x, y) = rt.find(key).unwrap();
            let s = shared.borrow();
            let areas = s.controls.areas(WINDOW, s.look, &s.doc);
            assert!(areas.iter().any(|&r| holds(r, [x, y], 0.0)), "{key}");
            drop(s);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(time);
        }
        let acts = std::mem::take(&mut shared.borrow_mut().acts);
        assert!(
            matches!(acts[..], [Act::GoTo(7), Act::GoToNew(Way::Down)]),
            "{acts:?}"
        );
        let mut state = State(shared.clone(), Fields::default());
        let acts = keys(&mut state, &[("o", false, false), ("o", false, false)]);
        assert!(matches!(
            acts[..],
            [Act::HideOthers(true), Act::HideOthers(false)]
        ));
        // Alone, the key does nothing.
        shared.borrow_mut().controls.others = 0;
        let tx = &mut rune::Tx::default();
        let key = rune::LogicalKey::Character("o".into());
        assert!(!crate::on_key(&mut state, &key, false, tx));
    }

    /// However many buttons there are, each is on its panel, and no two are at the same place.
    #[test]
    fn every_button_is_on_its_panel() {
        use rune::{Env, Runtime};
        let bare = Look {
            tool: Tool::Select,
            chosen: true,
            ..Look::default()
        };
        let full = Look {
            words: true,
            along: true,
            dashed: Some(false),
            fill: Some(None),
            ..bare
        };
        let writes = Look {
            tool: Tool::Text,
            typing: true,
            ..Look::default()
        };
        let second = ["group", "lock", "front", "back"];
        let forms: Vec<&str> = crate::board::FORMS.iter().map(|f| f.0).collect();
        let (along, others) = forms.split_last().unwrap();
        let more = [
            "card", *along, "dashed", "fill", "copy", "delete", "thinner",
        ];
        let card = Look {
            card: true,
            ..writes
        };
        for (look, there, missing) in [
            (bare, second.to_vec(), forms.clone()),
            (full, [&second[..], &more].concat(), others.to_vec()),
            (writes, others.to_vec(), vec![*along, "group"]),
            (card, vec![], forms.clone()),
        ] {
            let shared = crate::Link::default();
            {
                let s = &mut *shared.borrow_mut();
                crate::fit(s, WINDOW.map(f64::from));
                s.look = look;
            }
            let state = State(shared.clone(), Fields::default());
            let size = (WINDOW[0], WINDOW[1]);
            let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
            rt.frame(0.0);
            rt.frame(1.0);
            let s = shared.borrow();
            let panel = s.controls.panel(look, false).expect("a panel");
            let area = panel.area(WINDOW, &s.doc);
            let places: Vec<_> = there
                .iter()
                .map(|key| {
                    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
                    // All of it, and not only its middle.
                    assert!(
                        holds(area, [x, y], -CELL / 2.0),
                        "{key} at {x}, {y} and not in {area:?}"
                    );
                    [x, y]
                })
                .collect();
            for (i, a) in places.iter().enumerate() {
                let near = |b: &[f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < CELL;
                assert!(
                    !places[..i].iter().any(near),
                    "{} is over another",
                    there[i]
                );
            }
            missing
                .iter()
                .for_each(|key| assert!(rt.find(key).is_none(), "{key}"));
        }
    }

    /// The field that nobody sees has all of the text. That must not make a long one slow.
    #[test]
    #[ignore = "prints times"]
    fn how_long_the_window_takes_for_a_long_text() {
        use rune::{Env, Runtime};
        for letters in [200, 1000, 4000, 12_000] {
            let shared = crate::Link::default();
            {
                let s = &mut *shared.borrow_mut();
                crate::fit(s, WINDOW.map(f64::from));
                s.look.typing = true;
                s.caret = Some([200.0, 200.0]);
                let text = "Immer weiter hinein ".repeat(letters / 20);
                let end = text.len();
                s.opened = Some((text, [end; 2]));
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
            let mut times = Vec::new();
            for i in 0..60 {
                let start = Instant::now();
                rt.key(rune::KeyEvent {
                    key: rune::Key::Text("x".into()),
                    mods: Default::default(),
                });
                rt.frame(3.0 + f64::from(i) / 60.0);
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            assert!(!shared.borrow().acts.is_empty());
            times.sort_by(f64::total_cmp);
            println!(
                "{letters} letters: p50 {:.2} ms, most {:.2}",
                times[30], times[59]
            );
        }
    }

    /// From the first look at the panel to the end of a shared drawing.
    #[test]
    fn a_drawing_is_shared_from_the_panel() {
        use crate::session::State as Is;
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        let show = |change: &dyn Fn(&mut people::Seen)| {
            let s = &mut *shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            s.controls.shares = true;
            change(&mut s.people);
            crate::see_people(s);
        };
        show(&|p| p.name = "Mia".into());
        let state = State(shared.clone(), Fields::default());
        let mut rt = Runtime::new(
            state,
            crate::view,
            (WINDOW[0], WINDOW[1]),
            Env::new(true, 2.0),
        );
        let mut time = 0.0;
        rt.frame(time);
        let mut press = |rt: &mut Runtime<State>, key: &str| {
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
            format!(
                "{:?}",
                std::mem::take(&mut shared.borrow_mut().people_orders)
            )
        };
        assert_eq!(press(&mut rt, "people"), "[]");
        assert_eq!(shared.borrow().controls.open, Some(Open::People));
        assert_eq!(press(&mut rt, "people-name"), "[]");
        assert_eq!(shared.borrow().controls.naming, Some(Naming::Me));
        assert_eq!(press(&mut rt, "people-Share this drawing"), "[Share]");
        let session = session::Seen {
            host: true,
            state: Is::Open,
            invitation: Some("denkink://join/x".into()),
            asking: vec![(4, "Ben".into())],
            inside: vec![(3, "Kim".into())],
            with: Vec::new(),
            table_asked: Vec::new(),
            wants_table: false,
            talk: None,
        };
        show(&|p| p.session = Some(session.clone()));
        rt.update(|_, _| {});
        rt.frame(100.0);
        assert!(rt.find("people-Copy invitation").is_some());
        // Copied: the panel goes, and for a moment something says why.
        let there = |rt: &Runtime<State>| {
            let on = |key: &str| rt.find(key).is_some();
            [on("people-Copy invitation"), on("said")]
        };
        crate::has_copied(&mut shared.borrow_mut());
        let orders = std::mem::take(&mut shared.borrow_mut().people_orders);
        assert_eq!(format!("{orders:?}"), "[Expect]");
        let look = |rt: &mut Runtime<State>, at: f64| {
            rt.update(|s, tx| {
                crate::poll(s, at, tx);
            });
            rt.frame(at);
            rt.frame(at + 1.0);
        };
        look(&mut rt, 101.0);
        assert_eq!(there(&rt), [false, true]);
        let past = std::time::Instant::now().checked_sub(crate::people::SAID);
        shared.borrow_mut().people.said = past.map(|t| (t, "Invitation copied".into()));
        look(&mut rt, 103.0);
        assert_eq!(there(&rt), [false, false]);
        assert_eq!(shared.borrow().people.said, None);
        shared.borrow_mut().controls.toggle(Open::People);
        look(&mut rt, 105.0);
        assert_eq!(there(&rt), [true, false]);
        assert_eq!(press(&mut rt, "knock-yes"), "[LetIn(4, true)]");
        assert_eq!(press(&mut rt, "knock-no"), "[LetIn(4, false)]");
        assert_eq!(press(&mut rt, "send-away-3"), "[LetIn(3, false)]");
        assert_eq!(press(&mut rt, "people-Stop sharing"), "[End]");
        // A contact is called by a press on their name, and only goes after a question.
        let kim = denkink_core::contacts::One {
            key: [7; 32],
            name: "Kim".into(),
            device: denkink_core::contacts::Device::Phone,
            here: true,
            invited: false,
            inside: false,
            blocked: false,
        };
        let id = kim.id();
        show(&|p| p.contacts.all = vec![kim.clone()]);
        rt.update(|_, _| {});
        rt.frame(106.0);
        let called = press(&mut rt, &format!("contact-{id}"));
        assert!(called.starts_with("[Contact(Invite("), "{called}");
        let asked = press(&mut rt, &format!("remove-{id}"));
        assert!(asked.starts_with("[Contact(Ask(Some("), "{asked}");
        show(&|p| p.contacts.asked = Some([7; 32]));
        rt.update(|_, _| {});
        rt.frame(107.0);
        assert!(rt.find("people-Block").is_some() && rt.find("people-Copy invitation").is_none());
        let gone = press(&mut rt, "people-Remove");
        assert!(gone.starts_with("[Contact(Remove("), "{gone}");
        show(&|p| {
            (p.contacts.all, p.contacts.asked) = (Vec::new(), None);
            p.session.as_mut().unwrap().asking.clear();
            p.contacts.call = Some(denkink_core::contacts::Call {
                key: [7; 32],
                name: "Kim".into(),
                title: "Boats".into(),
            });
        });
        rt.update(|_, _| {});
        rt.frame(108.0);
        assert_eq!(press(&mut rt, "knock-yes"), "[Contact(Answer(true))]");
        show(&|p| {
            p.contacts.call = None;
            p.mine = Some(crate::people::Mine {
                path: "/a/Boats, my version.strokes".into(),
                with: "Ben".into(),
            });
        });
        rt.update(|_, _| {});
        rt.frame(109.0);
        assert_eq!(press(&mut rt, "knock-yes"), "[KeepMine(true)]");
        assert_eq!(press(&mut rt, "knock-no"), "[KeepMine(false)]");
        show(&|p| p.mine = None);
        // Somebody wants the table that is here, and then the one here wants that of somebody else.
        let wish = session::Seen {
            asking: Vec::new(),
            table_asked: vec![(9, "Ben".into())],
            ..session.clone()
        };
        show(&|p| p.session = Some(wish.clone()));
        rt.update(|_, _| {});
        rt.frame(110.0);
        assert_eq!(press(&mut rt, "knock-yes"), "[HandOver(9, true)]");
        assert_eq!(press(&mut rt, "knock-no"), "[HandOver(9, false)]");
        for (able, wants) in [(false, false), (true, false), (true, true)] {
            {
                let mut s = shared.borrow_mut();
                s.helpers.found = if able {
                    vec![crate::settings::By::OpenCode]
                } else {
                    Vec::new()
                };
                s.others = Scene {
                    table: Some([100.0, 100.0, 400.0, 300.0]),
                    tab: Some(crate::board::Tab {
                        area: [110.0, 72.0, 150.0, 24.0],
                        name: "Table with scout · from Mia".into(),
                    }),
                    from: Some("Mia".into()),
                    ..Scene::default()
                };
            }
            show(&|p| {
                p.session = Some(session::Seen {
                    asking: Vec::new(),
                    wants_table: wants,
                    ..session.clone()
                });
            });
            rt.update(|_, _| {});
            rt.frame(120.0);
            assert_eq!(rt.find("take-over").is_some(), able);
            if able {
                let asked = press(&mut rt, "take-over");
                assert_eq!(asked, if wants { "[]" } else { "[AskTable]" });
            }
        }
        // The microphone is only there with somebody to talk with, beside the seats and not over them.
        assert!(rt.find("mic").is_none());
        let seat = |who: u16| crate::board::Seat {
            who,
            name: format!("Guest {who}"),
            color: usize::from(who),
            agent: false,
            here: false,
            way: None,
        };
        let voice = |who: u16, on: bool, level: u8| session::Voice {
            who,
            on,
            level,
            face: None,
        };
        for (on, others) in [
            (false, vec![voice(1, false, 0), voice(2, false, 0)]),
            (true, vec![voice(1, true, 4), voice(2, false, 0)]),
        ] {
            shared.borrow_mut().others = Scene {
                count: 2,
                seats: vec![seat(1), seat(2)],
                ..Scene::default()
            };
            let voices = session::Voices {
                on,
                others,
                ..session::Voices::default()
            };
            show(&|p| {
                p.session = Some(session::Seen {
                    asking: Vec::new(),
                    talk: Some(voices.clone()),
                    ..session.clone()
                });
            });
            rt.update(|_, _| {});
            rt.frame(130.0);
            // The system has to agree first.
            let said = press(&mut rt, "mic");
            assert_eq!(said, if on { "[Speak(false)]" } else { "[]" });
            let answer = shared.borrow().answers.lock().unwrap().pop();
            assert_eq!(answer, (!on).then_some((people::Device::Mic, true)));
            let places = ["seat-1", "seat-2", "camera", "mic", "people"];
            let at = places.map(|k| rt.find(k).expect(k).0);
            assert!(at.is_sorted_by(|a, b| b - a >= 28.0), "{at:?}");
            assert_eq!(press(&mut rt, "seat-2"), "[]");
        }
        // Somebody can be seen: a press makes them large, and another one small again.
        let look = |faces: [bool; 2], shows: bool| {
            let view = crate::face::View::new;
            let all = [(1, faces[0]), (2, faces[1])];
            let voices = session::Voices {
                shows,
                face: shows.then(view),
                others: all
                    .map(|(who, seen)| session::Voice {
                        face: seen.then(view),
                        ..voice(who, false, 0)
                    })
                    .into(),
                ..session::Voices::default()
            };
            show(&|p| {
                p.session = Some(session::Seen {
                    asking: Vec::new(),
                    talk: Some(voices.clone()),
                    ..session.clone()
                });
            });
        };
        let acts = || format!("{:?}", std::mem::take(&mut shared.borrow_mut().acts));
        let large = || shared.borrow().controls.face;
        acts();
        look([true, false], true);
        rt.update(|_, _| {});
        rt.frame(140.0);
        assert!(rt.find("face").is_none());
        press(&mut rt, "seat-1");
        assert_eq!((large(), acts()), (Some(1), "[]".into()));
        assert_eq!(shared.borrow().controls.open, None);
        press(&mut rt, "face-show");
        assert_eq!((large(), acts()), (Some(1), "[GoTo(1)]".into()));
        press(&mut rt, "face");
        assert_eq!((large(), acts()), (None, "[]".into()));
        // Without a face it leads there at once, as before.
        press(&mut rt, "seat-2");
        assert_eq!((large(), acts()), (None, "[GoTo(2)]".into()));
        // One at a time.
        look([true, true], true);
        rt.update(|_, _| {});
        rt.frame(150.0);
        press(&mut rt, "seat-1");
        press(&mut rt, "seat-2");
        assert_eq!(large(), Some(2));
        let places = ["seat-1", "seat-2", "camera", "mic", "people"];
        let at = places.map(|k| rt.find(k).expect(k));
        let apart = at.windows(2).map(|w| w[1].0 - w[0].0);
        assert_eq!(apart.collect::<Vec<_>>(), [50.0, 50.0, 42.0, 34.0]);
        assert!(at.iter().all(|a| a.1 == at[0].1), "{at:?}");
        assert_eq!(press(&mut rt, "camera"), "[Show(false)]");
        // The camera there goes off, and it does not become large by itself when it is on again.
        look([true, false], false);
        look([true, true], false);
        assert_eq!(large(), None);
        rt.update(|_, _| {});
        rt.frame(160.0);
        assert!(rt.find("face").is_none() && rt.find("face-show").is_none());
        assert_eq!(press(&mut rt, "camera"), "[]");
        let answer = shared.borrow().answers.lock().unwrap().pop();
        assert_eq!(answer, Some((people::Device::Camera, true)));
        shared.borrow_mut().controls.open = Some(Open::People);
        shared.borrow_mut().others = Scene::default();
        for state in [Is::Calls, Is::Asks, Is::Comes, Is::Joined, Is::Away] {
            show(&|p| {
                let host = false;
                let (asking, state) = (Vec::new(), state.clone());
                p.session = Some(session::Seen {
                    host,
                    asking,
                    state,
                    ..session.clone()
                });
            });
            rt.update(|_, _| {});
            rt.frame(200.0);
            assert_eq!(press(&mut rt, "people-Leave"), "[End]");
        }
        let link = format!("{}zzz", crate::link::SCHEME);
        rt.update(|s, _| assert!(!crate::invited(s, "just a text")));
        // There is no store in this test, and without one there is nothing to join from.
        rt.update(|s, _| assert!(!crate::invited(s, &link)));
    }

    /// How often an agent looks stands beside Pause and Stop, and nothing of it lies outside of the panel.
    #[test]
    fn how_often_an_agent_looks_is_set_in_its_panel() {
        use crate::board::Keep;
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        let helper = |keeps: Vec<Keep>| crew::Helper {
            name: "scout".into(),
            state: crew::State::Waits,
            doing: String::new(),
            again: false,
            since: 0,
            thorough: false,
            model: "Sonnet".into(),
            keeps,
            said: String::new(),
            fresh: false,
        };
        let show = |keeps: Vec<Keep>| {
            let s = &mut *shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            s.helpers.helpers = vec![helper(keeps)];
            crate::see_people(s);
            s.controls.open = Some(Open::Helper(0));
        };
        let keep = |number: u32, words: &str, every: Option<f64>| Keep {
            number,
            words: words.into(),
            every,
        };
        show(Vec::new());
        let state = State(shared.clone(), Fields::default());
        let env = Env::new(true, 2.0);
        let mut rt = Runtime::new(state, crate::view, (WINDOW[0], WINDOW[1]), env);
        let time = std::cell::Cell::new(0.0);
        let again = |rt: &mut Runtime<State>| {
            time.set(time.get() + 1.0);
            rt.update(|_, _| {});
            rt.frame(time.get());
        };
        let press = |rt: &mut Runtime<State>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
            {
                let s = shared.borrow();
                let areas = s.controls.areas(WINDOW, s.look, &s.doc);
                assert!(areas.iter().any(|&r| holds(r, [x, y], 0.0)), "{key}");
            }
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            again(rt);
            format!("{:?}", std::mem::take(&mut shared.borrow_mut().orders))
        };
        again(&mut rt);
        // Off: there is only one way to go.
        assert_eq!(press(&mut rt, "helper-less-0"), "[]");
        assert_eq!(
            press(&mut rt, "helper-more-0"),
            r#"[Every("scout", 0, 30.0)]"#
        );
        assert!(rt.find("helper-end-0").is_none());
        // Three of them at once and something that is done once. Ten seconds are the least.
        show(vec![
            keep(0, "Looks at what is new", Some(10.0)),
            keep(1, &"sieht nach den Preisen ".repeat(20), Some(60.0)),
            keep(2, "At 20:00: sagt Bescheid", None),
            keep(3, "zählt", Some(86_400.0)),
        ]);
        again(&mut rt);
        assert_eq!(press(&mut rt, "helper-less-0"), "[]");
        assert_eq!(
            press(&mut rt, "helper-more-0"),
            r#"[Every("scout", 0, 15.0)]"#
        );
        assert_eq!(
            press(&mut rt, "helper-less-1"),
            r#"[Every("scout", 1, 45.0)]"#
        );
        assert_eq!(
            press(&mut rt, "helper-more-1"),
            r#"[Every("scout", 1, 120.0)]"#
        );
        assert!(rt.find("helper-more-2").is_none());
        assert_eq!(press(&mut rt, "helper-more-3"), "[]");
        assert_eq!(
            press(&mut rt, "helper-less-3"),
            r#"[Every("scout", 3, 7200.0)]"#
        );
        assert_eq!(press(&mut rt, "helper-end-0"), r#"[EndKeep("scout", 0)]"#);
        assert_eq!(press(&mut rt, "helper-pause"), r#"[Pause("scout")]"#);
        assert_eq!(press(&mut rt, "helper-stop"), r#"[Stop("scout")]"#);
        // Only something that is done once: it can still begin to look.
        show(vec![keep(2, "At 20:00: sagt Bescheid", None)]);
        again(&mut rt);
        assert_eq!(
            press(&mut rt, "helper-more-0"),
            r#"[Every("scout", 0, 30.0)]"#
        );
        assert_eq!(press(&mut rt, "helper-end-2"), r#"[EndKeep("scout", 2)]"#);
        assert_eq!(press(&mut rt, "helper-stop"), r#"[Stop("scout")]"#);
    }

    /// The window is moved with the title bar, and nothing is drawn below it.
    #[test]
    fn the_title_bar_moves_the_window_and_draws_nothing() {
        use rune::{Env, Runtime, TitlebarAction};
        let shared = crate::Link::default();
        {
            let s = &mut *shared.borrow_mut();
            s.pad.window = WINDOW.map(f64::from);
            s.title = "Ideas".into();
        }
        let state = State(shared.clone(), Fields::default());
        let env = Env::new(true, 2.0);
        let mut rt = Runtime::new(state, crate::view, (WINDOW[0], WINDOW[1]), env);
        rt.frame(0.0);
        assert!(rt.find("strip").is_some());
        let look = shared.borrow().look;
        let route = |e: Input| go(&mut shared.borrow_mut().controls, look, e);
        let (down, up) = (Input::Primary(true), Input::Primary(false));
        let on_strip = [300.0, f64::from(STRIP) / 2.0];
        let below = [300.0, f64::from(STRIP) + 20.0];
        for open in [
            None,
            Some(Open::Tool),
            Some(Open::Gallery),
            Some(Open::Keys),
        ] {
            shared.borrow_mut().controls.open = open;
            assert_eq!(route(Input::Move(on_strip)), Goes::Controls);
            assert_eq!(route(down), Goes::Controls);
            // It is no press to the outside.
            assert_eq!(shared.borrow().controls.open, open);
            assert_eq!(route(up), Goes::Controls);
        }
        shared.borrow_mut().controls.open = None;
        // The system can keep the end of the press to itself. The next stroke is drawn all the same.
        assert_eq!(route(down), Goes::Controls);
        route(Input::Move(below));
        assert_eq!(route(down), Goes::Canvas);
        // A stroke that comes from below goes on until it ends.
        assert_eq!(route(Input::Move(on_strip)), Goes::Canvas);
        assert_eq!(route(up), Goes::Canvas);
        // Also with everything else hidden.
        shared.borrow_mut().controls.hidden = true;
        assert_eq!(route(Input::Move(on_strip)), Goes::Controls);
        assert_eq!(route(down), Goes::Controls);
        shared.borrow_mut().controls.hidden = false;

        // To Rune it is something to move the window with, even over the page with all drawings.
        for (t, open) in [None, Some(Open::Gallery)].into_iter().enumerate() {
            shared.borrow_mut().controls.open = open;
            rt.update(|_, _| {});
            rt.frame(1.0 + t as f64 * 9.0);
            rt.pointer_move(300.0, STRIP / 2.0);
            rt.pointer_down(300.0, STRIP / 2.0);
            // On Linux only a move makes it one, because otherwise a double click could be lost.
            rt.pointer_move(330.0, STRIP / 2.0);
            assert_eq!(rt.take_titlebar_action(), Some(TitlebarAction::Drag));
            rt.pointer_up(300.0, STRIP / 2.0);
        }
        shared.borrow_mut().controls.open = None;

        // The whole screen is for drawing.
        rt.set_full_screen(true);
        rt.update(|_, _| {});
        rt.frame(30.0);
        assert!(rt.find("strip").is_none());
        route(Input::Move(on_strip));
        assert_eq!(route(down), Goes::Canvas);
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
            s.opened = Some(("ab".into(), [1; 2]));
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
        // Said to nobody, Return makes a new line. Said to an agent, it sends all that was typed.
        rt.update(|s, _| assert!(!crate::send(s)));
        assert!(shared.borrow().acts.is_empty());
        shared.borrow_mut().others = Scene {
            table: Some([0.0; 4]),
            seats: vec![crate::board::Seat {
                who: 1,
                name: "scout".into(),
                color: 1,
                agent: true,
                here: true,
                way: None,
            }],
            names: vec!["scout".into()],
            ..Scene::default()
        };
        rt.update(|s, _| {
            s.1.text = rune::TextEdit::new("@scout such");
            assert!(crate::send(s));
        });
        let s = shared.borrow();
        assert!(
            matches!(&s.acts[..], [Act::Type(t, ..), Act::EndTyping] if t == "@scout such"),
            "{:?}",
            s.acts
        );
    }

    /// With the window's own keys and field, and the canvas behind them: Tab and the arrows choose who is asked, and Return
    /// asks. Until then nobody hears it.
    #[test]
    fn agents_are_chosen_with_keys_and_asked() {
        use crate::trial::Trial;
        use rune::{Env, Key, KeyEvent, LogicalKey, Mods, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let state = State(shared.clone(), Fields::default());
        let mut rt = Runtime::new(
            state,
            crate::view,
            (WINDOW[0], WINDOW[1]),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        let mut t = Trial::new();
        // Without a table there is nobody to ask.
        t.input(Input::Use(Tool::Ask));
        assert_eq!(t.b.look.tool, Tool::Text);
        t.act(Act::OpenTable);
        for name in ["scout", "skeptic", "orderer"] {
            t.b.hire(name);
        }
        t.input(Input::Use(Tool::Ask));
        t.tap([300.0, 300.0]);
        assert!(t.b.look.asks);
        let mut now = 0.0;
        let mut frame = |rt: &mut Runtime<State>, t: &mut Trial| {
            for _ in 0..3 {
                now += 0.1;
                let acts = std::mem::take(&mut shared.borrow_mut().acts);
                acts.into_iter().for_each(|a| t.act(a));
                {
                    let s = &mut *shared.borrow_mut();
                    s.look = t.b.look;
                    s.caret = t.b.caret_pt();
                    s.others = t.b.scene(&t.r);
                    s.opened = t.b.opened.take().or(s.opened.take());
                }
                rt.update(|s, tx| {
                    crate::poll(s, 0.0, tx);
                });
                rt.frame(now);
            }
        };
        let press = |rt: &mut Runtime<State>, keys: &[&str]| {
            for k in keys {
                let one = k.chars().count() == 1;
                let key = if one {
                    LogicalKey::Character((*k).into())
                } else {
                    LogicalKey::Named((*k).into())
                };
                let e = rune::RawKeyEvent::from_parts(
                    rune::PhysicalKey::Unidentified(rune::NativeKeyCode::Unidentified),
                    key,
                    None,
                    rune::KeyLocation::Standard,
                    true,
                    false,
                    None,
                    Mods::default(),
                    Mods::default(),
                );
                let mut done = false;
                rt.update(|s, tx| done = crate::on_event(s, &rune::WindowEvent::Key(e), tx));
                assert!(done || one, "{k}");
                if !done {
                    let key = Key::Text((*k).into());
                    let mods = Mods::default();
                    rt.key(KeyEvent { key, mods });
                }
            }
        };
        let typed = |rt: &mut Runtime<State>| {
            let mut text = String::new();
            rt.update(|s, _| text.clone_from(&s.1.text.text));
            text
        };
        frame(&mut rt, &mut t);
        press(&mut rt, &["Tab"]);
        frame(&mut rt, &mut t);
        assert_eq!(
            shared.borrow().names,
            ["scout", "skeptic", "orderer", "all"]
        );
        press(&mut rt, &["ArrowDown", "Tab"]);
        frame(&mut rt, &mut t);
        assert_eq!(typed(&mut rt), "@skeptic ");
        // The next one, whoever is left, and round the end of the list. Quicker than the pictures.
        press(&mut rt, &["Tab", "ArrowUp", "ArrowUp", "Enter"]);
        assert_eq!(typed(&mut rt), "@skeptic @orderer ");
        frame(&mut rt, &mut t);
        // Escape only closes the list.
        press(&mut rt, &["Tab", "Escape"]);
        frame(&mut rt, &mut t);
        assert_eq!(typed(&mut rt), "@skeptic @orderer ");
        assert!(t.b.look.asks);
        // Names alone ask nothing.
        press(&mut rt, &["Enter", "Escape"]);
        frame(&mut rt, &mut t);
        assert!(t.b.look.asks);
        press(&mut rt, &["w", "a", "s", "?"]);
        frame(&mut rt, &mut t);
        let to = |t: &mut Trial| -> Vec<String> {
            let q = t.b.scene(&t.r).questions;
            assert_eq!(q.len(), 1);
            q[0].to.iter().map(|a| a.0.clone()).collect()
        };
        assert_eq!(to(&mut t), ["skeptic", "orderer"]);
        assert_eq!(t.b.calls_for("skeptic", &mut t.r), None);
        press(&mut rt, &["Enter"]);
        frame(&mut rt, &mut t);
        assert!(!t.b.look.asks && t.b.scene(&t.r).questions[0].sent);
        assert_eq!(t.b.calls_for("scout", &mut t.r), None);
        for name in ["skeptic", "orderer"] {
            let said = t.b.calls_for(name, &mut t.r).expect(name);
            assert!(said.contains("@skeptic @orderer was?"), "{said}");
        }
        assert!(t.b.scene(&t.r).questions[0].heard);
        // Whom, if nobody is named: the list comes by itself.
        t.tap([300.0, 600.0]);
        frame(&mut rt, &mut t);
        press(&mut rt, &["u", "n", "d", "?"]);
        frame(&mut rt, &mut t);
        press(&mut rt, &["Enter"]);
        frame(&mut rt, &mut t);
        assert_eq!(shared.borrow().names.len(), 4);
        press(&mut rt, &["Enter"]);
        frame(&mut rt, &mut t);
        assert_eq!(typed(&mut rt), "und? @scout ");
        press(&mut rt, &["Enter"]);
        frame(&mut rt, &mut t);
        assert!(t.b.calls_for("scout", &mut t.r).is_some());
    }

    fn place(name: &str) -> crate::doc::Mark {
        crate::doc::Mark {
            id: Id::NONE,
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
                Some(Panel::Marks(false))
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
                [
                    Act::UseLayer(SECOND),
                    Act::UseLayer(FIRST),
                    Act::UseLayer(SECOND)
                ]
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
                    Act::MoveLayer(SECOND, true),
                    Act::ShowLayer(SECOND, false),
                    Act::IntoLayer(SECOND),
                    Act::RemoveLayer(SECOND),
                    Act::AddLayer
                ]
            ),
            "{acts:?}"
        );
        // The new one.
        assert_eq!(
            shared.borrow().controls.naming,
            Some(Naming::Layer(Id { who: 0, n: 3 }))
        );
        // Tools still have their keys.
        keys(s, &[("Escape", false, false), ("e", false, false)]);
        assert!(!shared.borrow().queue.is_empty());
    }

    /// With the window's own keys and field, and the canvas behind them.
    #[test]
    fn cards_are_written_one_after_the_other() {
        use crate::trial::Trial;
        use rune::{Env, Key, KeyEvent, LogicalKey, Mods, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.frame(0.0);
        let mut t = Trial::new();
        t.input(Input::Use(Tool::Card));
        t.tap([300.0, 200.0]);
        let mut now = 0.0;
        // As the window and the canvas do it in every frame.
        let mut frame = |rt: &mut Runtime<State>, t: &mut Trial| {
            for _ in 0..3 {
                now += 0.1;
                let acts = std::mem::take(&mut shared.borrow_mut().acts);
                acts.into_iter().for_each(|a| t.act(a));
                {
                    let s = &mut *shared.borrow_mut();
                    s.look = t.b.look;
                    s.caret = t.b.caret_pt();
                    s.opened = t.b.opened.take().or(s.opened.take());
                }
                rt.update(|s, tx| {
                    crate::poll(s, 0.0, tx);
                });
                rt.frame(now);
            }
        };
        frame(&mut rt, &mut t);
        let press = |rt: &mut Runtime<State>, named: Option<&str>, text: &str, cmd: bool| {
            let key = match named {
                Some(n) => LogicalKey::Named(n.into()),
                None => LogicalKey::Character(text.into()),
            };
            let mods = Mods {
                cmd,
                ..Mods::default()
            };
            let mut done = false;
            let e = rune::RawKeyEvent::from_parts(
                rune::PhysicalKey::Unidentified(rune::NativeKeyCode::Unidentified),
                key,
                None,
                rune::KeyLocation::Standard,
                true,
                false,
                None,
                mods,
                Mods::default(),
            );
            rt.update(|s, tx| done = crate::on_event(s, &rune::WindowEvent::Key(e), tx));
            if !done {
                let key = named.map_or(Key::Text(text.into()), |_| Key::Enter);
                rt.key(KeyEvent { key, mods });
            }
        };
        for word in ["Zoo", "Kino", "Museum"] {
            for c in word.chars() {
                press(&mut rt, None, &c.to_string(), false);
                frame(&mut rt, &mut t);
            }
            press(&mut rt, Some("Enter"), "", true);
            // Whoever is quick does not wait for the next picture.
        }
        frame(&mut rt, &mut t);
        t.act(Act::EndTyping);
        let all = t.r.document();
        let text = |d: &backend_capsule::Drawn| {
            d.stroke()
                .extra()
                .text
                .as_ref()
                .map(|t| t.content.to_string())
        };
        let mut said: Vec<String> = all.iter().filter_map(text).collect();
        said.dedup();
        assert_eq!(said, ["Zoo", "Kino", "Museum"]);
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

    #[test]
    fn a_find_in_another_drawing_is_looked_at_and_opened() {
        use crate::library::{Source, Spot};
        use crate::search::{Entry, Kind};
        use rune::{Env, Runtime};
        use std::sync::Arc;
        for window in [WINDOW, [1200.0, 800.0]] {
            let shared = crate::Link::default();
            shared.borrow_mut().pad.window = window.map(f64::from);
            let state = State(shared.clone(), Fields::default());
            let size = (window[0], window[1]);
            let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
            rt.frame(0.0);
            rt.update(crate::open_search);
            let source = Arc::new(Source {
                path: "/Garten.strokes".into(),
                name: "Garten".into(),
                plain: "garten".into(),
            });
            let kind = Kind::Far(source, Spot::Place(0));
            let far = Entry::new(kind.clone(), "Hof".into(), false);
            let own = Entry::new(Kind::Place(0), "Hof".into(), false);
            {
                let s = &mut shared.borrow_mut().search;
                s.begin(vec![own]);
                s.set_far(vec![Arc::new(far)], false);
                s.look_for("hof");
            }
            let mut now = 0.0;
            let mut frame = |rt: &mut Runtime<State>| {
                for _ in 0..2 {
                    now += 1.0;
                    rt.update(|_, _| {});
                    rt.frame(now);
                }
            };
            frame(&mut rt);
            // What is in the field is looked for.
            for c in ["h", "o", "f"] {
                rt.key(rune::KeyEvent {
                    key: rune::Key::Text(c.into()),
                    mods: Default::default(),
                });
            }
            frame(&mut rt);
            let step = |rt: &mut Runtime<State>| {
                rt.update(|s, tx| crate::step_hits(s, true, tx));
            };
            step(&mut rt);
            frame(&mut rt);
            assert!(!shared.borrow().controls.peek && rt.find("peek-open").is_none());
            step(&mut rt);
            frame(&mut rt);
            assert!(shared.borrow().controls.peek);
            let area = peek(window, 2).expect("room");
            let look = Look::default();
            // It lies beside the other panels, and a press on it is not one on the canvas.
            let areas = shared
                .borrow()
                .controls
                .areas(window, look, &Doc::default());
            assert_eq!(areas.len(), 5);
            for a in &areas {
                assert!(a[0] >= 0.0 && a[0] + a[2] <= window[0] && a[1] + a[3] <= window[1]);
                let apart = |i: usize| a[i] + a[i + 2] <= area[i] || area[i] + area[i + 2] <= a[i];
                assert!(*a == area || apart(0) || apart(1), "{a:?} and {area:?}");
            }
            let (x, y) = rt.find("peek-open").expect("the look");
            assert!(holds(area, [x, y], 0.0));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            frame(&mut rt);
            let s = shared.borrow();
            // The drawing that is left goes back to where the search began.
            assert!(matches!(s.acts.last(), Some(Act::EndSearch(false))));
            let [crate::Command::Visit(path, name, spot)] = &s.commands[..] else {
                panic!("not one command")
            };
            assert_eq!(path.to_str(), Some("/Garten.strokes"));
            assert_eq!((name.as_str(), spot), ("Hof", &Spot::Place(0)));
            assert!(s.controls.open.is_none() && s.peek.is_none() && !s.controls.peek);
        }
    }

    /// Only whoever has told the system to reduce motion is asked whether the view should fly.
    #[test]
    fn flying_can_be_turned_off() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        shared.borrow_mut().doc.marks = vec![place("A"), place("B")];
        shared.borrow_mut().controls.open = Some(Open::Marks);
        let size = (WINDOW[0], WINDOW[1]);
        let state = State(shared.clone(), Fields::default());
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        rt.set_system_reduced_motion(true);
        rt.update(|_, _| {});
        rt.frame(1.0);
        assert!(shared.borrow().calm && rt.find("fly").is_none());
        shared.borrow_mut().look.flies = Some(true);
        rt.update(|_, _| {});
        rt.frame(2.0);
        rt.update(|_, _| {});
        rt.frame(3.0);
        let (x, y) = rt.find("fly").expect("the switch");
        let window = WINDOW.map(f64::from).map(|v| v as f32);
        let look = shared.borrow().look;
        let panel = shared.borrow().controls.panel(look, false).unwrap();
        let [left, top, w, h] = panel.area(window, &shared.borrow().doc);
        assert!((left..left + w).contains(&x) && (top..top + h - FOOT).contains(&y));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.update(|_, _| {});
        rt.frame(4.0);
        let acts = std::mem::take(&mut shared.borrow_mut().acts);
        assert!(matches!(acts[..], [Act::Fly(false)]), "{acts:?}");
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
                Input::Move([5.0, 100.0]),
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

    /// The name can be typed at once. Without that, the given one stays.
    #[test]
    fn what_is_new_can_be_named_at_once() {
        use rune::{Env, Key, KeyEvent, Runtime};
        for (list, plus) in [(Open::Layers, "add-layer"), (Open::Marks, "add-mark")] {
            for typed in [Some("Idee"), None] {
                let shared = crate::Link::default();
                shared.borrow_mut().pad.window = WINDOW.map(f64::from);
                // More than the list can show.
                for i in 0..40 {
                    shared.borrow_mut().doc.add_layer();
                    shared.borrow_mut().doc.marks.push(place(&i.to_string()));
                }
                shared.borrow_mut().controls.open = Some(list);
                let state = State(shared.clone(), Fields::default());
                let size = (WINDOW[0], WINDOW[1]);
                let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
                rt.frame(0.0);
                let (x, y) = rt.find(plus).expect("the button");
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                for t in 1..40 {
                    rt.frame(f64::from(t) * 0.1);
                }
                let (_, y) = rt.find("name").expect("the field");
                let [_, top, _, h] = {
                    let s = shared.borrow();
                    *s.controls.areas(WINDOW, s.look, &s.doc).last().unwrap()
                };
                assert!(
                    y > top && y < top + h,
                    "{list:?}: {y} in {top} and {h} more"
                );
                let text = typed.map(|t| Key::Text(t.into()));
                for key in text.into_iter().chain([Key::Enter]) {
                    rt.key(KeyEvent {
                        key,
                        mods: Default::default(),
                    });
                    rt.frame(5.0);
                }
                let s = shared.borrow();
                let right = match (&s.acts[..], typed) {
                    ([Act::AddLayer], None) => list == Open::Layers,
                    ([Act::AddMark], None) => list == Open::Marks,
                    ([Act::AddLayer, Act::NameLayer(Id { who: 0, n: 41 }, n)], Some(t)) => n == t,
                    ([Act::AddMark, Act::NameMark(40, n)], Some(t)) => n == t,
                    _ => false,
                };
                assert!(right, "{:?}", s.acts);
                assert_eq!(s.controls.naming, None);
            }
        }
    }

    #[test]
    fn no_name_is_asked_for_what_is_not_there() {
        let mut doc = Doc::default();
        doc.marks.push(place("A"));
        let mut c = Controls::default();
        for (what, stays) in [
            (Naming::Layer(FIRST), true),
            (Naming::Layer(Id { who: 0, n: 7 }), false),
            (Naming::Mark(0), true),
            (Naming::Mark(1), false),
        ] {
            c.naming = Some(what);
            c.check(&doc);
            assert_eq!(c.naming.is_some(), stays);
        }
    }

    /// Day and night change over all drawings, too, and the pictures with them.
    #[test]
    fn night_comes_over_all_drawings() {
        let shared = crate::Link::default();
        shared.borrow_mut().controls.open = Some(Open::Gallery);
        let mut state = State(shared.clone(), Fields::default());
        for dark in [false, true] {
            shared.borrow_mut().look.dark = dark;
            let acts = keys(&mut state, &[("n", false, false)]);
            assert!(matches!(acts[..], [Act::Dark(on)] if on != dark));
            let commands = std::mem::take(&mut shared.borrow_mut().commands);
            assert!(matches!(commands[..], [crate::Command::List]));
            assert_eq!(shared.borrow().controls.open, Some(Open::Gallery));
        }
    }

    /// Every drawing can go, the open one too, but never without a yes.
    #[test]
    fn a_drawing_is_deleted_after_a_question() {
        use rune::{Env, Runtime};
        let shared = crate::Link::default();
        shared.borrow_mut().pad.window = WINDOW.map(f64::from);
        let path = |n: &str| std::path::PathBuf::from(format!("/Denkink/{n}.strokes"));
        let item = |n| crate::store::Item {
            path: path(n),
            changed: std::time::SystemTime::now(),
        };
        let items = vec![item("Open"), item("Other")];
        shared.borrow_mut().gallery.set(items, path("Open"), false);
        shared.borrow_mut().controls.open = Some(Open::Gallery);
        let state = State(shared.clone(), Fields::default());
        let size = (WINDOW[0], WINDOW[1]);
        let mut rt = Runtime::new(state, crate::view, size, Env::new(true, 2.0));
        let mut now = 0.0;
        rt.frame(now);
        let mut press = |rt: &mut Runtime<State>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            now += 1.0;
            rt.update(|_, _| {});
            rt.frame(now);
        };
        let gone = || -> Vec<_> {
            let one = |c| match c {
                crate::Command::Trash(p) => p,
                _ => panic!("another command"),
            };
            let all = std::mem::take(&mut shared.borrow_mut().commands);
            all.into_iter().map(one).collect()
        };
        for (i, name) in ["Open", "Other"].into_iter().enumerate() {
            let button = format!("trash-{i}");
            press(&mut rt, &button);
            assert!(gone().is_empty());
            // Neither beside the buttons nor with "Cancel" does anything happen.
            press(&mut rt, "question");
            press(&mut rt, "keep");
            assert!(gone().is_empty() && rt.find("question").is_none());
            press(&mut rt, &button);
            press(&mut rt, "leave");
            assert_eq!(gone(), [path(name)]);
            assert!(rt.find("question").is_none());
            for (key, all) in [("Escape", vec![]), ("Enter", vec![path(name)])] {
                press(&mut rt, &button);
                let mut state = State(shared.clone(), Fields::default());
                keys(&mut state, &[(key, false, false)]);
                assert_eq!(gone(), all);
                assert_eq!(shared.borrow().controls.open, Some(Open::Gallery));
                rt.update(|_, _| {});
                rt.frame(1e3);
            }
        }
    }

    /// A second on the word, a click on it, or the key. A quick move, a press or a key ends it.
    #[test]
    fn the_keys_come_and_go() {
        let (look, start) = (Look::default(), Instant::now());
        let ms = |v: u64| start + Duration::from_millis(v);
        let word = middle(keys::hint_area(WINDOW).unwrap());
        let to = |c: &mut Controls, p: [f64; 2], t: u64| {
            go(c, look, Input::Move(p));
            c.watch(ms(t))
        };
        let mut c = Controls::default();
        // Passing by is not enough.
        assert_eq!(to(&mut c, word, 0), Some(keys::HOLD));
        assert!(c.lit && c.over);
        assert_eq!(to(&mut c, [word[0], 300.0], 500), None);
        assert!(!c.lit && !c.tidy(ms(1020)));
        assert_eq!(to(&mut c, word, 2000), Some(keys::HOLD));
        assert_eq!(to(&mut c, [word[0] + 2.0, word[1]], 2500), None);
        assert!(!c.tidy(ms(2900)) && c.tidy(ms(3020)));
        assert_eq!(c.open, Some(Open::Keys));
        // Nothing is drawn or moved below.
        assert_eq!(go(&mut c, look, Input::Wheel(1.0)), Goes::Controls);
        // One can go through it slowly.
        for k in 0..40 {
            to(
                &mut c,
                [word[0] - 15.0 * f64::from(k), 400.0],
                4000 + 40 * k as u64,
            );
        }
        assert_eq!(c.open, Some(Open::Keys));
        for k in 0..6 {
            to(
                &mut c,
                [100.0 + 60.0 * f64::from(k), 300.0],
                8000 + 16 * k as u64,
            );
        }
        assert_eq!(c.open, None);
        // Closed with a press on the word: it does not come back before the pointer does.
        c.toggle(Open::Keys);
        to(&mut c, word, 9000);
        c.close();
        assert_eq!(to(&mut c, word, 9100), None);
        assert!(c.lit && !c.tidy(ms(11000)));
        to(&mut c, [300.0, 300.0], 11100);
        assert_eq!(to(&mut c, word, 11200), Some(keys::HOLD));
        // The pointer has left the window.
        c.leave();
        assert!(!c.tidy(ms(13000)) && c.open.is_none());
        // A stroke goes through, and the next one can begin there.
        go(&mut c, look, Input::Move([300.0, 300.0]));
        go(&mut c, look, Input::Primary(true));
        assert_eq!(to(&mut c, word, 14000), None);
        assert!(c.hint_aside && !c.lit);
        go(&mut c, look, Input::Primary(false));
        assert_eq!(go(&mut c, look, Input::Primary(true)), Goes::Canvas);
    }

    /// In a window, with the pointer.
    #[test]
    fn a_click_shows_the_keys_and_another_one_hides_them() {
        use rune::{Env, Runtime};
        for size in [WINDOW, [1280.0, 800.0], [560.0, 420.0]] {
            let shared = crate::Link::default();
            shared.borrow_mut().pad.window = size.map(f64::from);
            let state = State(shared.clone(), Fields::default());
            let mut rt = Runtime::new(state, crate::view, (size[0], size[1]), Env::new(true, 2.0));
            rt.frame(0.0);
            let mut now = 0.0;
            let mut press = |rt: &mut Runtime<State>, x: f32, y: f32| {
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                now += 1.0;
                rt.update(|_, _| {});
                rt.frame(now);
            };
            let open = || shared.borrow().controls.open;
            let (x, y) = rt.find("hotkeys").expect("the word");
            press(&mut rt, x, y);
            assert_eq!(open(), Some(Open::Keys));
            assert!(rt.find("keys-card").is_some());
            // In the middle of the page as well.
            press(&mut rt, size[0] / 2.0, size[1] / 2.0);
            assert_eq!(open(), None, "{size:?}");
            let mut state = State(shared.clone(), Fields::default());
            keys(&mut state, &[("?", false, false)]);
            assert_eq!(open(), Some(Open::Keys));
            keys(&mut state, &[("?", false, false)]);
            assert_eq!(open(), None);
        }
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
        let (x, y) = rt.find("layer-name-0.0").expect("the pen");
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
            matches!(&s.acts[..], [Act::NameLayer(FIRST, n)] if n == "Idee"),
            "{:?}",
            s.acts
        );
        assert_eq!(s.controls.naming, None);
    }
}
