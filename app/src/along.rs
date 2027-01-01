//! Somebody who thinks along from the first lines on: the question on empty paper, one thought beside the drawing once the
//! hand rests, and small drawings at the edge to copy.
//!
//! All of it is only shown over the canvas. Nothing becomes a part of the drawing before the person takes it, and then it
//! is like everything else there. It is only for a drawing that was begun here, while nobody else is in it, and only if
//! the person has not switched it off. Otherwise nothing in here does anything.

use crate::controls::{Naming, Open, Rect, STRIP};
use crate::seats::pen;
use crate::skin::Skin;
use crate::{Shared, State, brand, icons, say, show_again};
use backend_capsule::TileRenderer;
use bench_core::camera::Camera;
use denkink_core::board::{
    Beside, Board, Order, SMALL_LETTERS, SMALL_SIDE, Scene, Small, Tag, Thing, Window,
};
use denkink_core::busy;
use denkink_core::crew::along::{Along, News, Task};
use denkink_core::file;
use denkink_core::font::Layout;
use denkink_core::input::{Input, Tool, View};
use denkink_core::session::Session;
use denkink_core::settings::By;
use denkink_core::soft::ease;
use denkink_core::thinking::{
    Answer, BLOCKS, Block, DOES, Drawing, FIELD, How, State as Common, Thought, Wish, ink, part,
    sketch, waiting,
};
use rune::tok::type_;
use rune::{
    Color, Cursor, El, ScrollSpec, TextEdit, Transition, Tx, col, el, icon, row, text, text_input,
};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So long the hand has to rest before somebody says something: the first time, and later.
const RESTS: Duration = Duration::from_millis(1800);
const RESTS_LATER: Duration = Duration::from_secs(4);
/// From one thought to the next, and how much has to be new.
const APART: Duration = Duration::from_secs(45);
const NEW: u64 = 6;
/// So many lines say enough to think about, or anything written.
const LINES: usize = 3;
/// So often without that the person has taken anything.
const MOST: u32 = 6;
/// Whoever is not listened to so often says nothing any more, until they are asked.
const UNHEARD: u32 = 2;
/// What moves is shown so often. Nothing moves while the hand draws.
const BEAT: Duration = Duration::from_millis(33);
/// Something new draws itself in this time, and each block begins a little after the one before.
const DRAWS: f64 = 0.7;
const AFTER: f64 = 0.09;
/// Whoever does not want one block often does not want the next one either. So long it is waited for that, and then somebody
/// is asked for all of them at once.
const MORE_OF_THEM: Duration = Duration::from_millis(700);
/// So many names of those are told.
const REFUSED: usize = 24;
/// A thought that nobody takes goes after that.
const STAYS: Duration = Duration::from_secs(40);
/// The longer side of the picture that is looked at, px.
const PICTURE: f64 = 1000.0;

const NO_OTHER: &str = "No other drawing comes to mind that fits.";

/// What is written on empty paper, how high its letters are, and how long that takes in seconds.
const QUESTION: &str = "What are you planning?";
const QUESTION_PT: f64 = 40.0;
const WRITES: f64 = 1.7;
/// So long whoever has written it stays there, and so long they take to go.
const LINGERS: f64 = 1.6;
const LEAVES: f64 = 0.4;
/// Of the plan that the person has written, on the canvas: its letters, and the longest line.
const PLAN_PT: f64 = 30.0;
const PLAN_WIDE: f64 = 640.0;
/// The card where one tells somebody something, and what the pointer that belongs to it is held by.
const TELL: [f32; 2] = [340.0, 100.0];
const GRIP: f32 = 28.0;
/// Farther than that something was dragged, and not only pressed.
const DRAGGED: f32 = 6.0;
static TELLS: rune::Icon = rune::Icon::svg(
    "denkink-tells",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 4H14.500A2 2 0 0 1 16.500 6V12A2 2 0 0 1 14.500 14H9.500L6 17V14H5.500A2 2 0 0 1 3.500 12V6A2 2 0 0 1 5.500 4ZM7 7.500H13M7 10.500H11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
static AIMS: rune::Icon = rune::Icon::svg(
    "denkink-aims",
    r#"<svg viewBox="0 0 20 20"><path d="M10 4.500A5.500 5.500 0 1 0 10 15.500A5.500 5.500 0 1 0 10 4.500M10 2V6.500M10 13.500V18M2 10H6.500M13.500 10H18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// Onto the paper.
static WRITE: rune::Icon = rune::Icon::svg(
    "denkink-write",
    r#"<svg viewBox="0 0 20 20"><path d="M4 10H16M11 5L16 10L11 15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// The card where it is written.
const CARD: [f32; 2] = [560.0, 60.0];

/// Points. Of a thought, and of the drawing in it.
const THOUGHT: [f32; 2] = [306.0, 84.0];
const SKETCH: f32 = 72.0;
/// What could be done about it: beside each other with the words below, or below each other with the words to the right.
const ROW: [f32; 2] = [112.0, 116.0];
const LIST: [f32; 2] = [204.0, 66.0];
/// Every drawing on the canvas is as large as the others.
const WAY: f32 = SMALL_SIDE as f32;
/// On the canvas a thought is so much smaller than over it, where it has to be read at once.
const SMALLER: f32 = 1.5;
/// Between the drawing in a thought and its edge, and what is left for its words.
const INSIDE: f32 = 6.0;
const WORDS: f32 = 180.0;
/// Of the shelf at the left edge, and of one block on it.
const SHELF: f32 = 106.0;
const CELL: f32 = 60.0;
const HEAD: f32 = 26.0;
const FOOT: f32 = 34.0;
/// Below its buttons: which model it is, and how hard it thinks.
const HOW: f32 = 17.0;
const TAKE: f32 = 28.0;
const EDGE: f32 = 14.0;
/// What is below that belongs to the bar.
const BELOW: f32 = 76.0;
/// The pink of what others say.
const PINK: usize = 1;

/// Who thinks along. Kept in a file of its own, so that nothing else has to know about it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Who {
    /// The person has not said anything yet.
    #[default]
    Unsaid,
    Nobody,
    This(By),
}

impl Who {
    fn word(self) -> &'static str {
        match self {
            Self::Unsaid => "",
            Self::Nobody => "nobody",
            Self::This(by) => by.program(),
        }
    }

    fn read(folder: &Path) -> Self {
        let word = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        let all = [Self::Nobody].into_iter().chain(By::ALL.map(Self::This));
        let mut all = all.filter(|w| w.word() == word.trim());
        all.next().unwrap_or_default()
    }

    /// If there is only one, it is that, which is said. If there are two, somebody has to choose.
    fn by(self, found: &[By]) -> Option<By> {
        match (self, found) {
            (Self::This(by), _) => Some(by).filter(|b| found.contains(b)),
            (Self::Unsaid, [only]) => Some(*only),
            _ => None,
        }
    }
}

const FILE: &str = "thinks-along";

/// What a press does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Choose(Who),
    /// Asks the person what they plan.
    Begin,
    /// The field for that, and the button that ends it.
    Card,
    Write,
    Keep,
    Close,
    /// Takes this block into the hand.
    Block(usize),
    /// Another one shall come instead of it.
    Other(usize),
    /// Closes the shelf, and nobody thinks along in this drawing any more.
    End,
    /// Asks for another thought.
    More,
    /// Opens the field for a block that one wants.
    Wish,
    /// In the field itself.
    Field,
    /// Opens the card where one tells somebody something, or is dragged to what that is about.
    Tell,
    /// The card, the button that ends it, and the pointer.
    Told,
    Send,
    Aim,
    /// Asks whoever has it to give it away, and the answer to somebody who asks that.
    Take,
    Give(bool),
}

struct Shown {
    thought: Thought,
    spot: Beside,
    since: Instant,
    /// Where it is now, points. None: it cannot be seen.
    area: Option<Rect>,
    /// It lies on something, because there was no room.
    over: bool,
    /// The person has asked for it, so it does not go before they have seen it.
    stays: bool,
}

/// The person agrees with a thought, or has asked something, and somebody draws what could be done about it.
struct Solves {
    /// Where the thought or the question is on the canvas, and on the screen with the points beside it.
    spot: Beside,
    /// How large it is, in points.
    size: [f32; 2],
    /// After so many changes. Whoever goes on drawing meanwhile keeps their tool.
    changes: u64,
    area: Option<Rect>,
    ways: Option<Ways>,
    /// The person here wants it, and not somebody else.
    mine: bool,
}

/// The card is open.
struct Tell {
    /// Its corner in the window.
    card: [f32; 2],
    /// What the person points at: on the canvas, and in the window now.
    aim: Option<Beside>,
    at: Option<[f32; 2]>,
}

/// The pointer is dragged: from where, and where it is now.
#[derive(Clone, Copy)]
struct Pull {
    from: [f32; 2],
    at: [f32; 2],
    /// Out of the shelf, or from its place.
    shelf: bool,
}

impl Pull {
    fn is_far(&self) -> bool {
        (self.at[0] - self.from[0]).hypot(self.at[1] - self.from[1]) > DRAGGED
    }
}

/// Somebody else in the session lets a program think along for all.
struct Visit {
    number: u64,
    name: String,
    by: By,
    /// As it was told.
    told: Vec<u8>,
    /// The one here wants to have it, and has got it as soon as it ends there: with these blocks.
    wants: bool,
    given: bool,
    /// A thought that one does not want to see here any more.
    hidden: String,
}

/// Who has told something, if it was somebody else, and what they see.
struct From {
    number: u64,
    window: Window,
}

/// What was written on a card.
struct Said {
    words: String,
    aim: Option<Beside>,
    /// Where the card was, in points.
    card: [f32; 2],
    from: Option<From>,
}

/// So many wait, with those of others.
const QUEUE: usize = 8;

/// What the person has told somebody, and what was there then, in the order in which it was listed.
struct Told {
    words: String,
    things: Vec<Thing>,
    /// Where the corner of the picture is on the canvas.
    corner: Beside,
    from: Option<From>,
}

/// It draws itself over the canvas first, and is put there after that.
struct Ways {
    all: Vec<Block>,
    spot: Beside,
    at: [f32; 2],
    /// Below each other.
    list: bool,
    since: Instant,
}

impl Ways {
    /// The corner of one of them, points, and how large its drawing is.
    fn place(&self, i: usize) -> ([f32; 2], f32) {
        let [x, y] = self.at;
        let i = i as f32;
        if self.list {
            ([x, y + i * LIST[1]], WAY)
        } else {
            // In the middle of its column, because its words are below its middle.
            ([x + i * ROW[0] + (self.wrap() - WAY) / 2.0, y], WAY)
        }
    }

    fn wrap(&self) -> f32 {
        if self.list {
            LIST[0] - WAY - 14.0
        } else {
            ROW[0] - 14.0
        }
    }

    /// They follow each other more slowly than the blocks on the shelf: this is what one waits for.
    fn share(&self, i: usize) -> f64 {
        let since = self.since.elapsed().as_secs_f64();
        ((since - i as f64 * DRAWS * 0.6) / DRAWS).clamp(0.0, 1.0)
    }

    fn is_drawn(&self) -> bool {
        self.share(self.all.len().saturating_sub(1)) >= 1.0
    }
}

/// A block that is not wanted, and whether somebody has been asked for another one.
struct Leaves {
    name: String,
    asked: bool,
}

/// What the person has taken. `at`: where it was let go, points.
struct Taken {
    drawing: Drawing,
    words: String,
    at: Option<[f32; 2]>,
}

pub struct Mind {
    all: Option<Along>,
    found: Vec<By>,
    who: Who,
    /// There is nothing on the paper yet.
    blank: bool,
    /// The drawing was begun here, and nobody has ended this.
    on: bool,
    /// `Board::changes` when it was looked at last, and since when that has not changed.
    changes: u64,
    since: Instant,
    /// The same when somebody was asked last, how often that was, and when.
    asked_at: u64,
    asked: u32,
    last: Option<Instant>,
    /// It was found out for these changes that there is not enough to think about.
    little: Option<u64>,
    /// How large the picture was.
    picture: [f64; 2],
    said: Vec<String>,
    shown: Option<Shown>,
    blocks: Vec<Block>,
    /// Those that the person does not want, by their names. They keep their places until others come for them.
    leaving: Vec<Leaves>,
    /// When the last of them was pressed.
    pressed: Instant,
    /// The names of all that were not wanted.
    refused: Vec<String>,
    /// The shelf has something, or will have.
    shelf: bool,
    /// A block in the hand, and where that is.
    hand: Option<(usize, [f32; 2])>,
    taken: Vec<Taken>,
    /// Since when the question on empty paper is written.
    writes: Option<Instant>,
    /// What the person has just written about their plan, and what they had written in the beginning.
    planned: Option<String>,
    plan: Option<String>,
    /// Somebody can think about that at once.
    at_once: bool,
    /// A thought that the person agrees with, and what comes after that.
    agreed: Option<Shown>,
    solves: Option<Solves>,
    /// The card where one tells somebody something, the pointer while it is dragged, where it was let go, and that the card
    /// shall open now.
    tell: Option<Tell>,
    pull: Option<Pull>,
    aims: Option<[f32; 2]>,
    opens: bool,
    /// What was in it when it was left, for the next time.
    draft: String,
    /// Everything on the canvas after so many changes and in that view, and the one that is pointed at, in the window.
    seen: Option<(u64, Camera, Vec<Thing>)>,
    target: Option<Rect>,
    /// What was said on the card, what somebody has been asked, and what shall be done for that.
    said_there: VecDeque<Said>,
    /// Somebody else has it, or wants to have what is here: their numbers and names.
    visit: Option<Visit>,
    takers: Vec<(u64, String)>,
    /// Somebody else has agreed with the thought.
    kept_there: bool,
    /// One has come to the drawing of somebody else, and nobody of one's own came along.
    came: bool,
    order: Option<Told>,
    orders: Option<(Vec<Order>, Vec<Block>, Option<String>)>,
    /// Asked for in the menu: somebody shall think along in this drawing, and first it has to be said who.
    turns: bool,
    choosing: bool,
    /// Nobody can think along here now.
    barred: bool,
    wish: Option<String>,
    /// What is being drawn because the person wants it.
    drawn: Option<String>,
    /// What it looks for because the person wants something.
    does: Option<String>,
    /// Another thought is wanted, now, and whether somebody thinks about that already.
    more: bool,
    wanted: bool,
    /// So many thoughts in a row were not wanted.
    unheard: u32,
    /// The names of the blocks that are new, since then.
    new: (Vec<String>, Instant),
    /// Somebody thinks, draws blocks, or draws what could be done.
    busy: [bool; 3],
    /// Which model does that, once it is known.
    how: Option<How>,
    /// The person has called somebody to what is there already, and waits for what comes.
    called: bool,
    /// The system wants as little as possible to move.
    calm: bool,
    /// The canvas is drawn on right where the shelf is.
    aside: bool,
    /// Where the pointer is, points.
    at: [f32; 2],
    /// When the window is woken next.
    waking: Arc<Mutex<Option<Instant>>>,
}

impl Default for Mind {
    fn default() -> Self {
        Self {
            all: None,
            found: Vec::new(),
            who: Who::Unsaid,
            blank: false,
            on: false,
            changes: 0,
            since: Instant::now(),
            asked_at: 0,
            asked: 0,
            last: None,
            little: None,
            picture: [1.0; 2],
            said: Vec::new(),
            shown: None,
            blocks: Vec::new(),
            leaving: Vec::new(),
            pressed: Instant::now(),
            refused: Vec::new(),
            shelf: false,
            hand: None,
            taken: Vec::new(),
            writes: None,
            planned: None,
            plan: None,
            at_once: false,
            agreed: None,
            solves: None,
            tell: None,
            pull: None,
            aims: None,
            opens: false,
            draft: String::new(),
            seen: None,
            target: None,
            said_there: VecDeque::new(),
            visit: None,
            takers: Vec::new(),
            kept_there: false,
            came: false,
            order: None,
            orders: None,
            turns: false,
            choosing: false,
            barred: false,
            wish: None,
            drawn: None,
            does: None,
            more: false,
            wanted: false,
            unheard: 0,
            new: (Vec::new(), Instant::now()),
            busy: [false; 3],
            how: None,
            called: false,
            calm: false,
            aside: false,
            at: [0.0; 2],
            waking: Arc::default(),
        }
    }
}

impl Mind {
    fn by(&self) -> Option<By> {
        self.who.by(&self.found)
    }

    /// Forgets the drawing. `on`: a new one begins.
    fn begin(&mut self, on: bool) {
        if let Some(a) = &mut self.all {
            a.stop();
        }
        *self = Self {
            all: self.all.take(),
            found: std::mem::take(&mut self.found),
            who: self.who,
            blank: self.blank,
            on,
            changes: self.changes,
            asked_at: self.changes,
            at: self.at,
            waking: self.waking.clone(),
            barred: self.barred,
            came: self.came,
            // Of somebody else it says nothing about the one here.
            how: self.how.take().filter(|_| self.visit.is_none()),
            ..Self::default()
        };
    }

    /// How long until somebody may be asked. None: not before something else has changed.
    fn waits(&self, now: Instant) -> Option<Duration> {
        let enough = self.asked >= MOST || self.unheard >= UNHEARD;
        let talks = self.shown.is_some() || self.solves.is_some();
        if talks || enough || self.little == Some(self.changes) {
            return None;
        }
        let rested = now.saturating_duration_since(self.since);
        let Some(last) = self.last else {
            return (self.changes != self.asked_at).then(|| RESTS.saturating_sub(rested));
        };
        let new = self.changes.saturating_sub(self.asked_at) >= NEW;
        let apart = APART.saturating_sub(now.saturating_duration_since(last));
        new.then(|| RESTS_LATER.saturating_sub(rested).max(apart))
    }

    /// Whether this one goes.
    fn leaves(&self, i: usize) -> bool {
        let name = self.blocks.get(i).map(|b| &b.name);
        self.leaving.iter().any(|l| Some(&l.name) == name)
    }

    fn wanted_blocks(&self) -> impl Iterator<Item = &Block> {
        let all = self.blocks.iter().enumerate();
        all.filter(|(i, _)| !self.leaves(*i)).map(|b| b.1)
    }

    /// The person does not want this one.
    fn refuse(&mut self, i: usize) {
        if self.leaves(i) {
            return;
        }
        let Some(b) = self.blocks.get(i) else { return };
        self.leaving.push(Leaves {
            name: b.name.clone(),
            asked: false,
        });
        self.refused.push(b.name.clone());
        if self.refused.len() > REFUSED {
            self.refused.remove(0);
        }
        (self.pressed, self.hand) = (Instant::now(), None);
    }

    /// What is there and what was not wanted, for whoever is asked for more.
    fn known_words(&self) -> String {
        let mut words = String::new();
        let names: Vec<&str> = self.wanted_blocks().map(|b| &*b.name).collect();
        if !names.is_empty() {
            let _ = write!(
                words,
                " These are ready already, so give others: {}.",
                names.join(", ")
            );
        }
        if !self.refused.is_empty() {
            let _ = write!(
                words,
                " The person did not want these, so give neither them nor the same thing by another name: {}.",
                self.refused.join(", ")
            );
        }
        words
    }

    /// Puts what has come in the places of those that were not wanted. A place for which there is nothing goes. True if so.
    fn fill(&mut self, new: Vec<Block>) -> bool {
        let known = |b: &Block| {
            let mut all = self.blocks.iter().map(|k| &k.name).chain(&self.refused);
            all.any(|n| n.to_lowercase() == b.name.to_lowercase())
        };
        let mut new: VecDeque<Block> = new.into_iter().filter(|b| !known(b)).collect();
        let (gone, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.leaving)
            .into_iter()
            .partition(|l| l.asked);
        self.leaving = later;
        let (mut names, mut lacks) = (Vec::new(), false);
        for l in gone {
            let Some(i) = self.blocks.iter().position(|b| b.name == l.name) else {
                continue;
            };
            if let Some(b) = new.pop_front() {
                names.push(b.name.clone());
                self.blocks[i] = b;
            } else {
                self.blocks.remove(i);
                lacks = true;
            }
        }
        // It may be another one there now.
        (self.new, self.hand) = ((names, Instant::now()), None);
        lacks
    }

    /// Takes what has come onto the shelf. True if there was nothing for one that was not wanted.
    fn take_in(&mut self, new: Vec<Block>) -> bool {
        let mut room = BLOCKS.saturating_sub(self.blocks.len());
        if self.drawn.take().is_some() {
            // It was asked for, so it is a new one also if there is one with this name, and it finds room in any case.
            self.blocks.retain(|k| new.iter().all(|b| b.name != k.name));
            room = BLOCKS;
        } else if self.leaving.iter().any(|l| l.asked) {
            return self.fill(new);
        }
        let known = |b: &Block| self.blocks.iter().any(|k| k.name == b.name);
        let mut all: Vec<Block> = new.into_iter().filter(|b| !known(b)).take(room).collect();
        self.new = (all.iter().map(|b| b.name.clone()).collect(), Instant::now());
        all.append(&mut self.blocks);
        all.truncate(BLOCKS);
        self.blocks = all;
        // It may be another one there now.
        self.hand = None;
        false
    }

    /// The shelf, if there is one.
    /// How much higher the shelf is for the button with which one takes it over.
    fn take_row(&self) -> f32 {
        if self.visit.is_some() && !self.found.is_empty() {
            TAKE
        } else {
            0.0
        }
    }

    /// Somebody thinks along that can be used here, wherever that is.
    fn is_there(&self) -> bool {
        self.on || self.visit.is_some()
    }

    fn shelf_area(&self, window: [f32; 2]) -> Option<Rect> {
        if !self.shelf || self.blank {
            return None;
        }
        let most = window[1] - STRIP - BELOW - 2.0 * EDGE - HEAD - FOOT - HOW - self.take_row();
        let count = self.shown_blocks(most).max(1) as f32;
        let h = HEAD + count * CELL + FOOT + HOW + self.take_row();
        let y = STRIP + (window[1] - STRIP - BELOW - h) / 2.0;
        (most >= CELL).then_some([EDGE, y.round(), SHELF, h])
    }

    fn shown_blocks(&self, high: f32) -> usize {
        self.blocks.len().min((high / CELL).max(0.0) as usize)
    }

    /// Everything that can be pressed, and what that does.
    fn areas(&self, window: [f32; 2], wishes: bool) -> Vec<(Rect, Does)> {
        let mut all = Vec::new();
        if !self.takers.is_empty() {
            let [x, y, w, h] = choice_card(window, 2);
            let half = w / 2.0;
            for (i, yes) in [false, true].into_iter().enumerate() {
                let x = x + 12.0 + i as f32 * (half - 12.0);
                all.push(([x, y + 38.0, half - 12.0, 34.0], Does::Give(yes)));
            }
            all.push(([x, y, w, h], Does::Card));
        }
        if self.choosing {
            let choices = self.choices();
            let card = choice_card(window, choices.len());
            let all = in_card(card, choices.len()).into_iter();
            let all = all.zip(choices.into_iter().map(Does::Choose));
            return all.chain([(card, Does::Card)]).collect();
        }
        if self.blank && self.writes.is_some() {
            let [x, y, w, h] = card(window);
            // The button is found first, because it lies in the card.
            let button = [x + w - h + 8.0, y + 8.0, h - 16.0, h - 16.0];
            return vec![(button, Does::Write), ([x, y, w, h], Does::Card)];
        }
        if self.blank {
            let choices: Vec<_> = self.choices().into_iter().map(Does::Choose).collect();
            let begin = begin_at(window).filter(|_| self.has_chosen());
            let begin = begin.map(|r| (r, Does::Begin));
            let all = places(window, choices.len()).into_iter().zip(choices);
            return all.chain(begin).collect();
        }
        if let Some(t) = &self.tell {
            let [x, y] = t.card;
            let [w, h] = TELL;
            // The pointer is over everything, and what lies in the card is found before it.
            all.extend(t.at.map(|p| (grip(p), Does::Aim)));
            all.push(([x + 8.0, y + h - 36.0, GRIP, GRIP], Does::Aim));
            all.push(([x + w - 36.0, y + h - 36.0, GRIP, GRIP], Does::Send));
            all.push(([x, y, w, h], Does::Told));
        }
        if let Some([x, y, w, _]) = self.shown.as_ref().and_then(|s| s.area) {
            all.push(([x + w - 30.0, y + 6.0, 24.0, 24.0], Does::Close));
            all.push(([x + w - 30.0, y + 36.0, 24.0, 24.0], Does::Keep));
        }
        if let Some([x, y, w, h]) = self.shelf_area(window) {
            // Only whoever has brought it can end it for all.
            let own = self.visit.is_none();
            if own {
                all.push(([x + w - 26.0, y + 2.0, 22.0, 22.0], Does::End));
            }
            let h = h - self.take_row();
            if !own && !self.found.is_empty() {
                all.push(([x + 4.0, y + h - 4.0, w - 8.0, TAKE - 4.0], Does::Take));
            }
            let h = h - HOW;
            let count = self.shown_blocks(h - HEAD - FOOT);
            for i in 0..count {
                let y = y + HEAD + i as f32 * CELL;
                if self.leaves(i) {
                    continue;
                }
                // It is found first, because it lies on the block.
                all.push(([x + w - 26.0, y, 22.0, 22.0], Does::Other(i)));
                all.push(([x + 4.0, y, w - 8.0, CELL], Does::Block(i)));
            }
            let foot = y + h - FOOT;
            let third = (w - 8.0) / 3.0;
            for (i, does) in [Does::Tell, Does::More, Does::Wish].into_iter().enumerate() {
                let x = x + 4.0 + i as f32 * third;
                all.push(([x, foot + 2.0, third, FOOT - 6.0], does));
            }
            if wishes {
                all.push(([x + w + 8.0, foot - 6.0, 236.0, 44.0], Does::Field));
            }
        }
        all
    }

    /// How much of the block at this place is drawn.
    fn share(&self, i: usize) -> f64 {
        let name = self.blocks.get(i).map(|b| &b.name);
        let place = self.new.0.iter().position(|n| Some(n) == name);
        let Some(i) = place.filter(|_| !self.calm) else {
            return 1.0;
        };
        let since = self.new.1.elapsed().as_secs_f64();
        ((since - i as f64 * AFTER) / DRAWS).clamp(0.0, 1.0)
    }

    /// Something looks different in a moment, although nobody does anything.
    fn moves(&self) -> bool {
        if self.calm {
            return false;
        }
        let long = DRAWS + self.new.0.len() as f64 * AFTER;
        !self.new.0.is_empty() && self.new.1.elapsed().as_secs_f64() < long + 0.1
            || self
                .shown
                .as_ref()
                .is_some_and(|t| t.since.elapsed().as_secs_f64() < DRAWS + 0.1)
            || self.solves.as_ref().is_some_and(|s| s.ways.is_some())
    }

    /// The person did not want the thought.
    fn unwanted(&mut self, by: u32) {
        let gone = self.shown.take();
        if let (Some(v), Some(t)) = (&mut self.visit, gone) {
            // Everybody else may still want it.
            v.hidden = t.thought.question;
        }
        self.unheard += by;
    }

    /// With two programs it has to be said which one may think along, before anything begins. With none nothing does.
    fn has_chosen(&self) -> bool {
        match self.found.len() {
            0 => false,
            1 => true,
            _ => self.who != Who::Unsaid,
        }
    }

    /// What there is to choose from on empty paper. Empty: there is nobody who could think along.
    fn choices(&self) -> Vec<Who> {
        if self.found.is_empty() {
            return Vec::new();
        }
        let all = self.found.iter().map(|b| Who::This(*b));
        all.chain([Who::Nobody]).collect()
    }
}

fn holds([x, y, w, h]: Rect, p: [f32; 2]) -> bool {
    (x..=x + w).contains(&p[0]) && (y..=y + h).contains(&p[1])
}

/// Where it is said on empty paper who thinks along: below the name, and above the bar. None: there is no room.
fn asks_at(window: [f32; 2]) -> Option<f32> {
    let y = (window[1] / 2.0 + 112.0).min(window[1] - BELOW - 122.0);
    (y > window[1] / 2.0 + 90.0).then_some(y.round())
}

/// Of the buttons below it, beside each other.
fn places(window: [f32; 2], count: usize) -> Vec<Rect> {
    const SIZE: [f32; 2] = [118.0, 34.0];
    let Some(y) = asks_at(window) else {
        return Vec::new();
    };
    let wide = count as f32 * SIZE[0];
    let left = ((window[0] - wide) / 2.0).round();
    let one = |i: usize| [left + i as f32 * SIZE[0], y + 26.0, SIZE[0], SIZE[1]];
    (0..count).map(one).collect()
}

/// Where one chooses in a drawing that is not empty any more: above the bar.
fn choice_card(window: [f32; 2], count: usize) -> Rect {
    let [w, h] = [(count as f32 * 118.0 + 24.0).max(330.0), 84.0];
    let x = ((window[0] - w) / 2.0).round();
    [x, window[1] - BELOW - h - 8.0, w, h]
}

/// Around the end of the pointer.
fn grip([x, y]: [f32; 2]) -> Rect {
    [x - GRIP / 2.0, y - GRIP / 2.0, GRIP, GRIP]
}

/// So close to a thing it is meant, in points.
const NEAR: f64 = 24.0;

/// Where the card opens: below what is meant or beside it, and not over it, or else beside the shelf.
fn tell_at(meant: Option<Rect>, shelf: Option<Rect>, window: [f32; 2]) -> [f32; 2] {
    const AWAY: f32 = 10.0;
    let [w, h] = TELL;
    let most = [window[0] - w - 12.0, window[1] - BELOW - h - 8.0];
    let beside = shelf.map_or(12.0, |[x, _, w, _]| x + w + 8.0);
    let least = [beside, STRIP + 10.0];
    let inside = |p: [f32; 2]| [0, 1].map(|i| p[i].max(least[i]).min(most[i]).round());
    let Some([x, y, wide, high]) = meant else {
        let [x, y, w, tall] = shelf.unwrap_or([0.0, STRIP, 0.0, 200.0]);
        return inside([x + w + 8.0, y + tall - h]);
    };
    let places = [
        [x, y + high + AWAY],
        [x, y - h - AWAY],
        [x + wide + AWAY, y],
        [x - w - AWAY, y],
    ];
    let free = |[a, b]: &[f32; 2]| a + w <= x || x + wide <= *a || b + h <= y || y + high <= *b;
    let all = places.map(inside);
    all.into_iter().find(free).unwrap_or(all[0])
}

/// The thing that is meant by this point: the smallest one there, or one close by.
fn meant(things: &[Thing], at: [f64; 2], near: f64) -> Option<usize> {
    let far = |t: &Thing| {
        if let Some(l) = &t.link {
            // On the line of an arrow, or as good as on it.
            let to = |p: &[f64; 2]| (p[0] - at[0]).hypot(p[1] - at[1]);
            let far = l.way.iter().map(to).fold(f64::MAX, f64::min);
            return (far - near / 3.0).max(0.0);
        }
        let [a, b, c, d] = t.area;
        let x = (a - at[0]).max(at[0] - c).max(0.0);
        let y = (b - at[1]).max(at[1] - d).max(0.0);
        x.hypot(y)
    };
    let size = |t: &Thing| (t.area[2] - t.area[0]) * (t.area[3] - t.area[1]);
    let all = things.iter().enumerate().filter(|(_, t)| far(t) <= near);
    let best =
        all.min_by(|(_, a), (_, b)| (far(a).total_cmp(&far(b))).then(size(a).total_cmp(&size(b))));
    best.map(|b| b.0)
}

/// The buttons in it.
fn in_card([x, y, w, _]: Rect, count: usize) -> Vec<Rect> {
    let left = x + (w - count as f32 * 118.0) / 2.0;
    let one = |i: usize| [left + i as f32 * 118.0, y + 38.0, 118.0, 34.0];
    (0..count).map(one).collect()
}

/// Of the button that begins.
fn begin_at(window: [f32; 2]) -> Option<Rect> {
    const SIZE: [f32; 2] = [148.0, 44.0];
    let x = ((window[0] - SIZE[0]) / 2.0).round();
    asks_at(window).map(|y| [x, y + 74.0, SIZE[0], SIZE[1]])
}

/// Where the plan is written: in the upper half, below the question.
fn card(window: [f32; 2]) -> Rect {
    let w = CARD[0].min(window[0] - 40.0);
    let x = ((window[0] - w) / 2.0).round();
    [x, question_at(window) + 86.0, w, CARD[1]]
}

fn question_at(window: [f32; 2]) -> f32 {
    (window[1] * 0.24).max(STRIP + 24.0).round()
}

fn waker(s: &Shared) -> impl Fn() + Send + Sync + use<> {
    let (due, waker) = (s.due.clone(), s.waker.clone());
    move || {
        due.store(true, Ordering::Relaxed);
        waker.iter().for_each(|w| w());
    }
}

/// Looks again after that, also if nothing happens until then. What has to come sooner does not wait for what comes later.
fn wake_in(s: &Shared, left: Duration) {
    let at = Instant::now() + left;
    let mut next = s.mind.waking.lock().expect("a time");
    if next.is_some_and(|n| n <= at + Duration::from_millis(5)) {
        return;
    }
    *next = Some(at);
    let (wake, next) = (waker(s), s.mind.waking.clone());
    std::thread::spawn(move || {
        std::thread::sleep(left + Duration::from_millis(2));
        let mut next = next.lock().expect("a time");
        // Another one has taken its place.
        if *next == Some(at) {
            *next = None;
            drop(next);
            wake();
        }
    });
}

/// Whether the question on empty paper is there, in the place of the name.
pub fn asks(s: &Shared) -> bool {
    s.mind.blank && s.mind.writes.is_some()
}

/// What the menu says about it, and whether that can be done now.
pub fn in_menu(s: &Shared) -> (String, bool) {
    let m = &s.mind;
    if let Some(v) = &m.visit {
        // Only whoever has brought it can end it. Others can only ask to have it.
        return match m.found.is_empty() {
            true => (format!("{} thinks along for all", v.by.name()), false),
            false if v.wants => (format!("Asked {} for it", v.name), false),
            false => (format!("Take over from {}", v.name), true),
        };
    }
    let can = s.by_hand && !m.found.is_empty() && !m.blank && !m.barred && !s.pad.on;
    let words = match m.by() {
        Some(_) if m.on && can => "Stop thinking along".into(),
        Some(by) => format!("Think along with {}", by.name()),
        None => "Think along…".into(),
    };
    (words, can)
}

/// The answer to the first one who wants to have what is here.
fn give(s: &mut Shared, yes: bool) {
    if s.mind.takers.is_empty() {
        return;
    }
    let (number, _) = s.mind.takers.remove(0);
    if yes {
        answer(s, number, Answer::Yes);
        // Only one gets it.
        for (other, _) in std::mem::take(&mut s.mind.takers) {
            answer(s, other, Answer::No);
        }
        s.mind.begin(false);
    } else {
        answer(s, number, Answer::No);
    }
}

/// Wants to have what somebody else has. If it is not clear yet who would think along here, that comes first.
fn ask_to_have_it(s: &mut Shared) {
    let by = s.mind.by();
    let Some(v) = s.mind.visit.as_mut().filter(|v| !v.wants) else {
        return;
    };
    if by.is_none() {
        s.mind.choosing = true;
        return;
    }
    v.wants = true;
    if let Some(n) = &s.session {
        n.wish(&Wish::Take.encode());
    }
}

/// Turns it on or off in this drawing, however old it is.
pub fn turn(s: &mut Shared) {
    if !in_menu(s).1 {
        return;
    }
    if s.mind.visit.is_some() {
        ask_to_have_it(s);
        return show_again(s);
    }
    match s.mind.by() {
        Some(_) if s.mind.on => s.mind.begin(false),
        Some(_) => s.mind.turns = true,
        // Also after one has chosen nobody.
        None => s.mind.choosing = !s.mind.choosing,
    }
    show_again(s);
}

/// Somebody begins to think along in a drawing in which there is something already.
fn join(s: &mut Shared, b: &Board, by: By) {
    s.mind.changes = b.changes;
    s.mind.begin(true);
    let m = &mut s.mind;
    // The person waits for something, so they are told as well if there is nothing.
    (m.shelf, m.wanted, m.at_once, m.called) = (true, true, true, true);
    let words = format!(
        "{} thinks along. It gets a picture of what you see.",
        by.name()
    );
    say(s, words);
}

/// Escape: what is in the field is not wanted, and one can choose again.
pub fn gives_up(s: &mut Shared) {
    s.mind.writes = None;
    if s.mind.tell.take().is_some() {
        s.mind.draft.clear();
    }
}

/// The card was left in some other way. What is in it waits for the next time.
pub fn left(s: &mut Shared, words: &str) {
    if s.mind.tell.take().is_some() {
        s.mind.draft = words.to_string();
        s.new_view = true;
    }
}

/// What the card has in it if it shall open now, because the pointer was dragged out of the shelf.
pub fn opens(s: &mut Shared) -> Option<String> {
    std::mem::take(&mut s.mind.opens).then(|| {
        (s.controls.naming, s.controls.leaving) = (Some(Naming::Tell), None);
        s.mind.draft.clone()
    })
}

/// What the person has written about their plan. It counts as well if they have just begun to draw instead of ending the
/// field, but not in a drawing that has been opened meanwhile.
pub fn plan(s: &mut Shared, words: &str) {
    let asked = s.mind.writes.take().is_some();
    let words: String = words.trim().chars().take(200).collect();
    if asked && s.mind.on && !words.is_empty() {
        s.mind.planned = Some(words);
    }
    s.new_view = true;
}

/// Writes the plan on the paper, where the question was, and lets somebody think about it.
fn write_plan(
    s: &mut Shared,
    words: String,
    b: &mut Board,
    r: &mut TileRenderer,
    window: [f32; 2],
) {
    let size = Layout::new(&words, PLAN_WIDE / PLAN_PT).size;
    let size = [size[0] * PLAN_PT, (size[1] + 1.15) * PLAN_PT];
    let top = [
        (f64::from(window[0]) - size[0]) / 2.0,
        f64::from(STRIP) + 26.0,
    ];
    let [top, size] = [top, size].map(|v| v.map(|v| v * b.scale));
    // Whoever has begun to draw meanwhile may have drawn there.
    let room = b.room_beside(top, size, &kept_free(window, b.scale), r);
    let corner = if s.mind.blank {
        top
    } else {
        room.unwrap_or(top)
    };
    let small = Small {
        lines: &[],
        words: &words,
        corner,
        side: 0.0,
        wrap: PLAN_WIDE,
        right: false,
        letters: PLAN_PT,
    };
    // These are the words of the person, so they are in their color.
    let color = b.settings.pens[0].color;
    if let Err(e) = b.put_pieces(&[small], FIELD, color, r) {
        eprintln!("the plan could not be written: {e:#}");
        return;
    }
    s.mind.changes = b.changes;
    // Whoever draws already is left alone until their hand rests.
    (s.mind.plan, s.mind.at_once) = (Some(words), s.mind.blank);
    s.new_view = true;
}

/// Once in each frame. `alone`: there is a drawing, and nothing else goes on with the window.
pub fn step(s: &mut Shared, b: &mut Board, r: &mut TileRenderer, alone: bool) {
    if !s.by_hand {
        return;
    }
    s.mind.calm = s.calm;
    if s.mind.all.is_none() {
        let all = Along::new(Arc::new(waker(s)));
        s.mind.found = all.found();
        s.mind.all = Some(all);
        let folder = s.store.as_ref().map(|k| k.folder());
        s.mind.who = folder.map_or(Who::Unsaid, Who::read);
    }
    let window = s.pad.window.map(|v| v as f32);
    for t in std::mem::take(&mut s.mind.taken) {
        let middle = t.at.unwrap_or([window[0] / 2.0, window[1] * 0.44]);
        let middle = middle.map(|v| f64::from(v) * b.scale);
        if let Err(e) = b.put_beside(&t.drawing, FIELD, &t.words, middle, r) {
            eprintln!("it could not be put there: {e:#}");
        }
    }
    let blank = s.hello.is_some();
    if blank != s.mind.blank {
        s.mind.blank = blank;
        // In a session somebody has to want it. Else it would begin at everybody at once.
        let own = s.session.as_ref().is_none_or(|n| n.is_host());
        if blank && own && s.mind.visit.is_none() {
            s.mind.changes = b.changes;
            s.mind.begin(true);
        }
        s.new_view = true;
    }
    let free = !b.pressed() && !b.look.typing && !b.moving();
    if free && let Some(words) = s.mind.planned.take_if(|_| s.mind.on && alone) {
        write_plan(s, words, b, r, window);
    }
    let writes = |t: Instant| t.elapsed().as_secs_f64() < WRITES + LINGERS + LEAVES + 0.1;
    if blank && s.mind.writes.is_some_and(writes) {
        s.new_view = true;
        wake_in(s, BEAT / 2);
    }
    if s.session.is_none() {
        s.mind.came = false;
    } else if is_guest(s) && !s.mind.came {
        // Whoever thinks along in a drawing of one's own has no business in that of somebody else.
        if s.mind.on {
            s.mind.begin(false);
            s.new_view = true;
        }
        s.mind.came = true;
    }
    // With a table there are agents. And if the one who shares has an older version, nobody else could see it.
    let old = s.session.as_ref().is_some_and(|n| !n.can_think_together());
    let others = b.table.is_some() || old;
    if s.mind.on && (!alone || others) {
        s.mind.begin(false);
        s.new_view = true;
    }
    s.mind.barred = !alone || others;
    s.mind.choosing &= !blank && !s.mind.barred;
    hear_answers(s);
    look_around(s, b);
    if s.mind.visit.is_some() && std::mem::take(&mut s.mind.turns) {
        ask_to_have_it(s);
    }
    if std::mem::take(&mut s.mind.turns)
        && !blank
        && !s.mind.barred
        && let Some(by) = s.mind.by()
    {
        join(s, b, by);
    }
    if s.mind.visit.is_some() {
        aim(s, b, r);
        visit(s, b, r);
    } else if s.mind.on && !blank {
        aim(s, b, r);
        hear_others(s);
        go_on(s, b, r, window);
    }
    tell_all(s, b);
    let open = matches!(
        s.controls.open,
        Some(Open::Gallery | Open::Keys | Open::Search)
    );
    let wishes = s.controls.naming == Some(Naming::Block);
    let shows = !open && !s.pad.on;
    let areas = if shows {
        s.mind.areas(window, wishes)
    } else {
        Vec::new()
    };
    s.controls.along = areas.into_iter().map(|a| a.0).collect();
}

fn go_on(s: &mut Shared, b: &mut Board, r: &mut TileRenderer, window: [f32; 2]) {
    let now = Instant::now();
    let Some(by) = s.mind.by() else { return };
    if b.changes != s.mind.changes {
        (s.mind.changes, s.mind.since) = (b.changes, now);
        let m = &mut s.mind;
        if m.asked < MOST
            && m.unheard < UNHEARD
            && m.last.is_none_or(|l| l.elapsed() > APART / 2)
            && let Some(a) = &mut m.all
        {
            // While the hand draws there is time to start.
            a.prepare(by, Task::Thought);
            a.prepare(by, Task::Blocks);
        }
    }
    let news = s.mind.all.as_mut().map(Along::hear).unwrap_or_default();
    for n in news {
        s.new_view = true;
        match n {
            News::Thought(t) => {
                let wanted = std::mem::take(&mut s.mind.wanted);
                // Not while there is something else to look at.
                if s.mind.solves.is_none() {
                    show(s, t, wanted, b, r, window);
                }
            }
            News::Blocks(all) => {
                if s.mind.take_in(all) {
                    say(s, NO_OTHER.into());
                }
            }
            News::Silent(Task::Blocks) => {
                // The shelf stays: something else can be asked for there.
                if let Some(what) = s.mind.drawn.take() {
                    say(s, format!("There is no drawing of “{what}”."));
                } else if s.mind.fill(Vec::new()) {
                    say(s, NO_OTHER.into());
                }
            }
            News::Answer(all) => propose(s, all, b, r, window),
            News::Does(_, what) => s.mind.does = Some(what),
            News::Runs(how) => s.mind.how = Some(how),
            News::Orders(all, answers, said) => {
                s.mind.orders = Some((all, answers, said));
                if s.mind.order.is_none() {
                    // Found after a thought, and nobody has written anything.
                    s.mind.order = Some(Told {
                        words: String::new(),
                        things: b.things_in_view(r).unwrap_or_default(),
                        corner: b.beside([0.0; 2], r),
                        from: None,
                    });
                }
            }
            News::Silent(Task::Order) => {
                s.mind.solves = None;
                not_done(s, "That was not understood. It is still on the card.");
            }
            News::Silent(Task::Answer) => {
                s.mind.solves = None;
                say(s, "Nothing comes to mind that helps.".into());
            }
            News::Silent(Task::Thought) => {
                if std::mem::take(&mut s.mind.wanted) {
                    let words = match s.mind.said.is_empty() {
                        true => "Nothing comes to mind about this.",
                        false => "Nothing else comes to mind.",
                    };
                    say(s, words.into());
                }
            }
            News::Failed(_, why) => {
                eprintln!("{} does not think along: {why}", by.name());
                s.mind.begin(false);
                say(s, format!("{} does not think along: {why}", by.name()));
                return;
            }
        }
    }
    follow(s, b, r, now);
    if let Some(t) = s.mind.agreed.take() {
        agree(s, t, b, r, by);
    }
    solve(s, b, r);
    carry_out(s, b, r);
    listen(s, b, r, by, now);
    if let Some(wish) = s.mind.wish.take() {
        let words = format!("{} Only this one, and only one line: {wish}", begin_words());
        s.mind.drawn = Some(wish);
        // Whoever was looking for others does this instead, and is asked for those again after it.
        s.mind.leaving.iter_mut().for_each(|l| l.asked = false);
        ask(s, b, r, by, Task::Blocks, words);
    }
    ask_for_others(s, b, r, by, now);
    if std::mem::take(&mut s.mind.more) && !s.mind.wanted {
        (s.mind.wanted, s.mind.unheard, s.mind.shown) = (true, 0, None);
        let words = thought_words(&s.mind.said) + &called_words(b, r);
        ask(s, b, r, by, Task::Thought, words);
    }
    let is_busy = |t| s.mind.all.as_ref().is_some_and(|a| a.is_busy(t));
    let answers = is_busy(Task::Answer) || is_busy(Task::Order);
    let busy = [is_busy(Task::Thought), is_busy(Task::Blocks), answers];
    if !answers {
        s.mind.does = None;
    }
    if busy != s.mind.busy {
        s.mind.busy = busy;
        s.new_view = true;
    }
    if s.mind.moves() && !b.pressed() {
        s.new_view = true;
        wake_in(s, BEAT);
    }
    if std::mem::take(&mut s.mind.at_once) {
        begin_to_think(s, b, r, by, now);
        if s.mind.plan.is_some() {
            // The first lines come after that, and they are thought about like the first ones.
            (s.mind.asked, s.mind.last) = (0, None);
        }
        return;
    }
    let free = !b.pressed() && !b.look.typing && !b.moving();
    if let Some(left) = s.mind.waits(now).filter(|_| free) {
        if !left.is_zero() {
            wake_in(s, left);
        } else {
            let (lines, written) = b.begun(r);
            // The plan alone was thought about already.
            let enough = lines >= LINES || written && s.mind.plan.is_none();
            if !enough {
                s.mind.little = Some(b.changes);
            } else {
                begin_to_think(s, b, r, by, now);
            }
        }
    }
}

/// One is in the drawing of somebody else.
fn is_guest(s: &Shared) -> bool {
    let there = |n: &Session| !n.is_host() && n.is_ready();
    s.session.as_ref().is_some_and(there)
}

/// Somebody else may have it, and there is only one. If it was given to the one here, it begins here once it has ended there.
fn look_around(s: &mut Shared, b: &Board) {
    let there = s.session.as_ref().and_then(|n| n.thinker());
    let Some(t) = there else {
        let Some(v) = s.mind.visit.take() else { return };
        let (blocks, by) = (std::mem::take(&mut s.mind.blocks), s.mind.by());
        s.mind.changes = b.changes;
        let begins = v.given && by.is_some() && !s.mind.barred;
        s.mind.begin(begins);
        s.new_view = true;
        if let (true, Some(by)) = (begins, by) {
            (s.mind.blocks, s.mind.shelf) = (blocks, true);
            say(
                s,
                format!("{} thinks along for all now, and runs here.", by.name()),
            );
        } else if s.session.as_ref().is_some_and(|n| n.is_ready()) {
            let words = match in_menu(s).1 {
                true => " You can start it here, in the menu.",
                false => "",
            };
            say(
                s,
                format!("Nobody thinks along at {} any more.{words}", v.name),
            );
        }
        return;
    };
    let known = s.mind.visit.as_ref();
    if known.is_some_and(|v| v.number == t.number && v.told == t.state) {
        return;
    }
    let (number, name, told) = (t.number, t.name.to_string(), t.state.to_vec());
    let state = match Common::decode(&told) {
        Ok(state) => state,
        Err(e) => return eprintln!("what somebody else tells about thinking along: {e:#}"),
    };
    let is_new = known.is_none_or(|v| v.number != number);
    if is_new {
        let words = match s.mind.on && s.mind.shelf {
            true => format!(
                "{name} was faster, so {} thinks along there.",
                state.by.name()
            ),
            false => format!(
                "{} of {name} thinks along for all. It gets pictures of this drawing, and searches the web if somebody asks.",
                state.by.name()
            ),
        };
        s.mind.begin(false);
        s.mind.visit = Some(Visit {
            number,
            name,
            by: state.by,
            told: Vec::new(),
            wants: false,
            given: false,
            hidden: String::new(),
        });
        say(s, words);
    }
    let m = &mut s.mind;
    let Some(v) = &mut m.visit else { return };
    (v.told, v.by) = (told, state.by);
    let known = |b: &&Block| m.blocks.contains(b);
    let new = state.blocks.iter().filter(|b| !known(b));
    let new: Vec<String> = new.map(|b| b.name.clone()).collect();
    if !new.is_empty() {
        m.new = (new, Instant::now());
    }
    // What is left out there by now is gone here as well.
    m.leaving
        .retain(|l| state.blocks.iter().any(|b| b.name == l.name));
    (m.blocks, m.shelf, m.drawn) = (state.blocks, true, state.drawn);
    (m.does, m.how, m.busy) = (state.does, state.how, state.busy);
    let was = m.shown.take();
    m.shown = state
        .thought
        .filter(|t| t.0.question != v.hidden)
        .map(|(thought, spot)| {
            let same = was.filter(|w| w.thought.question == thought.question);
            Shown {
                since: same.map_or_else(Instant::now, |w| w.since),
                thought,
                spot,
                area: None,
                over: false,
                stays: true,
            }
        });
    m.solves = state.spot.map(|(spot, size)| Solves {
        spot,
        size,
        changes: 0,
        area: None,
        ways: None,
        mine: false,
    });
    s.new_view = true;
}

/// Uses what somebody else has brought: what is wanted here goes there, and what comes back is said.
fn visit(s: &mut Shared, b: &mut Board, r: &mut TileRenderer) {
    place_thought(s, b, r, 0.02..=50.0);
    place_solves(s, b, r);
    if s.mind.moves() && !b.pressed() {
        s.new_view = true;
        wake_in(s, BEAT);
    }
    let Some(session) = &mut s.session else {
        return;
    };
    let m = &mut s.mind;
    let mut wishes = Vec::new();
    if std::mem::take(&mut m.more) {
        wishes.push(Wish::More);
    }
    wishes.extend(m.wish.take().map(Wish::Block));
    let others = m.leaving.iter_mut().filter(|l| !l.asked);
    wishes.extend(others.map(|l| {
        l.asked = true;
        Wish::Other(l.name.clone())
    }));
    if let Some(t) = m.agreed.take() {
        // It is gone there in a moment, too.
        if let Some(v) = &mut m.visit {
            v.hidden.clone_from(&t.thought.question);
        }
        wishes.push(Wish::Keep(t.thought.question));
    }
    let window = b.window(r);
    let said = m.said_there.drain(..);
    wishes.extend(said.map(|t| Wish::Tell(t.words, window.clone(), t.aim)));
    wishes.iter().for_each(|w| session.wish(&w.encode()));
}

/// They are heard before anything else: a yes and the end over there can come at the same time.
fn hear_answers(s: &mut Shared) {
    let all = s.session.as_mut().map(|n| n.answers()).unwrap_or_default();
    let mut hears = Vec::new();
    for a in all.iter().filter_map(|a| Answer::decode(a).ok()) {
        let m = &mut s.mind;
        let Some(v) = &mut m.visit else { return };
        match a {
            Answer::Yes => v.given = v.wants,
            Answer::No if v.wants => {
                v.wants = false;
                hears.push(format!("{} keeps it.", v.name));
            }
            Answer::No => {}
            Answer::Say(words) => hears.push(words),
            Answer::Back(words, why) => {
                m.draft = words;
                hears.push(why);
            }
        }
    }
    hears.into_iter().for_each(|w| say(s, w));
}

/// What others in the session want from the one here.
fn hear_others(s: &mut Shared) {
    let all = s.session.as_mut().map(|n| n.wishes()).unwrap_or_default();
    for w in all {
        let m = &mut s.mind;
        match Wish::decode(&w.what) {
            Ok(Wish::More) => m.more = true,
            Ok(Wish::Block(name)) if name.trim().is_empty() => {}
            Ok(Wish::Block(name)) if m.wish.is_none() => m.wish = Some(name),
            Ok(Wish::Block(name)) => {
                let why =
                    format!("Something else is drawn first. Wish for “{name}” again after that.");
                answer(s, w.number, Answer::Say(why));
            }
            Ok(Wish::Other(name)) => {
                let i = m.blocks.iter().position(|b| b.name == name);
                i.into_iter().for_each(|i| m.refuse(i));
            }
            Ok(Wish::Keep(question)) => {
                // Two can agree at the same time, and another one can be there by now.
                if let Some(t) = m.shown.take_if(|t| t.thought.question == question) {
                    (m.asked, m.unheard, m.kept_there) = (0, 0, true);
                    m.agreed = Some(t);
                }
            }
            Ok(Wish::Tell(words, window, aim)) => {
                let from = From {
                    number: w.number,
                    window,
                };
                if m.said_there.len() < QUEUE && !words.trim().is_empty() {
                    let size = from.window.points();
                    m.said_there.push_back(Said {
                        words,
                        aim,
                        card: [size[0] as f32 * 0.4, size[1] as f32 * 0.4],
                        from: Some(from),
                    });
                } else {
                    let why = "There is too much to do already. It is still on the card.".into();
                    answer(s, w.number, Answer::Back(words, why));
                }
            }
            Ok(Wish::Take) => {
                if !m.takers.iter().any(|t| t.0 == w.number) {
                    m.takers.push((w.number, w.name));
                }
                s.new_view = true;
            }
            Err(e) => eprintln!("what somebody wants: {e:#}"),
        }
    }
}

fn answer(s: &Shared, number: u64, a: Answer) {
    if let Some(n) = &s.session {
        n.answer_wish(number, &a.encode());
    }
}

/// Everybody in the session sees who thinks along here, and can use it.
fn tell_all(s: &mut Shared, b: &Board) {
    let m = &mut s.mind;
    let known = m.takers.len();
    m.takers.retain(|t| b.seated().any(|p| p.1 == t.0));
    s.new_view |= m.takers.len() != known;
    let Some(n) = &mut s.session else { return };
    // Until one is there, what goes on here belongs to one's own drawing.
    let there = n.is_host() || m.came;
    let on = there && m.on && !m.blank && !m.barred && m.visit.is_none();
    let state = m.by().filter(|_| on).map(|by| {
        let state = Common {
            by,
            blocks: m.wanted_blocks().cloned().collect(),
            thought: (m.shown.as_ref()).map(|t| (t.thought.clone(), t.spot.clone())),
            busy: m.busy,
            drawn: m.drawn.clone(),
            spot: m.solves.as_ref().map(|t| (t.spot.clone(), t.size)),
            does: m.does.clone(),
            how: m.how.clone(),
        };
        state.encode()
    });
    n.think_for_all(state);
}

fn begin_words() -> String {
    // Nothing else can be in there, because it goes to a model.
    let fits =
        |l: &String| l.len() <= 20 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let language = denkink_core::system::language()
        .filter(fits)
        .unwrap_or_else(|| "en".into());
    format!(
        "This is the sketch. If there are no words in it, answer in the language \"{language}\"."
    )
}

fn thought_words(said: &[String]) -> String {
    let mut words = begin_words();
    if !said.is_empty() {
        let _ = write!(
            words,
            " You have said this already, so say something else or nothing: {}",
            said.join(" ")
        );
    }
    words
}

/// For whoever was called by the person: they want to hear something about what is there now, and what is written there can be
/// read better in a list than in a picture.
fn called_words(b: &Board, r: &mut TileRenderer) -> String {
    let small = (PICTURE / b.size[0].max(b.size[1])).min(1.0);
    let things = b.things_in_view(r).filter(|t| !t.is_empty());
    let locked = b.locked_in_view(r);
    let things = things.map_or(String::new(), |t| {
        format!("\n{}", listed(&t, &locked, small))
    });
    format!(
        " The person has called you to this, and waits for what you say about what is there now.{things}"
    )
}

fn begin_to_think(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By, now: Instant) {
    let m = &mut s.mind;
    (m.asked_at, m.last) = (b.changes, Some(now));
    m.asked += 1;
    let mut words = thought_words(&m.said);
    if std::mem::take(&mut m.called) {
        words += &called_words(b, r);
    }
    // Whoever is still being listened to does not say something else at the same time.
    if m.shown.is_none() && m.solves.is_none() {
        ask(s, b, r, by, Task::Thought, words);
    }
    ask_for_blocks(s, b, r, by);
}

/// Only as many as there is room for: what is there stays until the person does not want it any more.
fn ask_for_blocks(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By) {
    let m = &s.mind;
    let room = BLOCKS.saturating_sub(m.blocks.len());
    // Those that are asked for would be forgotten.
    if room == 0 || m.drawn.is_some() || m.leaving.iter().any(|l| l.asked) {
        return;
    }
    let mut words = begin_words() + &m.known_words();
    if room < BLOCKS {
        let _ = write!(words, " There is room for {room} more.");
    }
    ask(s, b, r, by, Task::Blocks, words);
}

/// For each block that is not wanted, another one.
fn ask_for_others(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By, now: Instant) {
    let m = &mut s.mind;
    // For something that was wished for, one of them may have left already.
    m.leaving
        .retain(|l| m.blocks.iter().any(|b| b.name == l.name));
    if m.leaving.iter().all(|l| l.asked) {
        return;
    }
    let left = MORE_OF_THEM.saturating_sub(now.saturating_duration_since(m.pressed));
    if !left.is_zero() {
        return wake_in(s, left);
    }
    // Whoever is at it already is not interrupted. The window looks again once they are done.
    if m.all.as_ref().is_some_and(|a| a.is_busy(Task::Blocks)) {
        return;
    }
    m.leaving.iter_mut().for_each(|l| l.asked = true);
    let count = m.leaving.len();
    let words = format!(
        "{}{} Give exactly {count} now, and only so many lines.",
        begin_words(),
        m.known_words()
    );
    ask(s, b, r, by, Task::Blocks, words);
    let m = &mut s.mind;
    if !m.all.as_ref().is_some_and(|a| a.is_busy(Task::Blocks)) {
        // Nobody could be asked, so nothing comes.
        m.fill(Vec::new());
    }
}

fn ask(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By, task: Task, mut words: String) {
    if let Some(plan) = &s.mind.plan {
        let _ = write!(
            words,
            " The person has written what they plan: “{plan}”. That says what it is about, also if little is drawn yet."
        );
    }
    let Some(paint) = b.paint_view(PICTURE, r) else {
        return;
    };
    let by_px = (PICTURE / b.size[0].max(b.size[1])).min(1.0);
    s.mind.picture = b.size.map(|v| (v * by_px).max(1.0));
    let Some(a) = &mut s.mind.all else { return };
    if let Err(e) = a.ask(by, task, paint, words) {
        eprintln!("nobody thinks along: {e:#}");
        return;
    }
    s.mind.shelf |= task == Task::Blocks;
    s.new_view = true;
}

/// Where nothing is put, because the window has something there: px.
fn kept_free([w, h]: [f32; 2], scale: f64) -> Vec<[f64; 4]> {
    let all = [
        [0.0, 0.0, w, STRIP + 4.0],
        [0.0, h - BELOW, w, h],
        // The buttons for others, and the shelf.
        [w - 170.0, 0.0, w, 84.0],
        [0.0, 0.0, EDGE + SHELF + 6.0, h],
    ];
    all.map(|t| t.map(|v| f64::from(v) * scale)).to_vec()
}

/// What this does does not count as something that the person has done.
fn quietly(
    s: &mut Shared,
    b: &mut Board,
    r: &mut TileRenderer,
    does: impl FnOnce(&mut Board, &mut TileRenderer),
) {
    let before = b.changes;
    does(b, r);
    let by = b.changes - before;
    (s.mind.changes, s.mind.asked_at) = (s.mind.changes + by, s.mind.asked_at + by);
    s.new_view = true;
}

fn pink() -> [u8; 4] {
    let [red, green, blue] = brand::PENS[PINK];
    [red, green, blue, 255]
}

/// Puts something of somebody else on the canvas.
fn put(s: &mut Shared, all: &[Small], b: &mut Board, r: &mut TileRenderer) {
    quietly(s, b, r, |b, r| {
        if let Err(e) = b.put_pieces(all, FIELD, pink(), r) {
            eprintln!("it could not be put there: {e:#}");
        }
    });
}

/// The thought becomes a part of the drawing where it is, and somebody thinks about what could be done.
fn agree(s: &mut Shared, t: Shown, b: &mut Board, r: &mut TileRenderer, by: By) {
    let (px, _) = b.look_beside(&t.spot, r);
    let scale = b.scale;
    let inside = [INSIDE, (THOUGHT[1] - SKETCH) / 2.0];
    let small = Small {
        lines: &t.thought.drawing,
        words: &t.thought.question,
        corner: [0, 1].map(|i| px[i] + f64::from(inside[i]) * scale),
        side: WAY.into(),
        wrap: f64::from(WORDS / SMALLER) + 10.0,
        right: true,
        letters: SMALL_LETTERS,
    };
    put(s, &[small], b, r);
    s.mind.solves = Some(Solves {
        spot: t.spot,
        size: [THOUGHT[0] / SMALLER - 24.0, WAY + 6.0],
        changes: b.changes,
        area: None,
        ways: None,
        mine: !std::mem::take(&mut s.mind.kept_there),
    });
    let words = format!(
        "{} The thought was: “{}”",
        begin_words(),
        t.thought.question
    );
    ask(s, b, r, by, Task::Answer, words);
}

/// Keeps the pointer where it was put on the canvas, and finds out what it means.
fn aim(s: &mut Shared, b: &Board, r: &mut TileRenderer) {
    let scale = b.scale;
    let m = &mut s.mind;
    let was = (m.target, m.tell.as_ref().and_then(|t| t.at));
    if let (Some(p), Some(t)) = (m.aims.take(), &mut m.tell) {
        let [x, y] = t.card;
        // Whoever puts it back on the card means nothing in particular.
        let back = holds([x, y, TELL[0], TELL[1]], p);
        t.aim = (!back).then(|| b.beside(p.map(|v| f64::from(v) * scale), r));
    }
    if let Some(t) = &mut m.tell {
        let at = t.aim.as_ref().map(|a| b.look_beside(a, r).0);
        t.at = at.map(|p| p.map(|v| (v / scale) as f32));
    }
    let pulled = m.pull.filter(Pull::is_far).map(|p| p.at);
    let at = pulled.or(m.tell.as_ref().and_then(|t| t.at));
    if let Some(at) = at {
        let same = |(changes, cam, _): &(u64, Camera, _)| {
            *changes == b.changes && (cam.center, cam.zoom) == (b.cam.center, b.cam.zoom)
        };
        if !m.seen.as_ref().is_some_and(same) {
            m.seen = Some((b.changes, b.cam, b.things_in_view(r).unwrap_or_default()));
        }
        let things = m.seen.as_ref().map_or(&[][..], |s| &s.2);
        let i = meant(things, at.map(|v| f64::from(v) * scale), NEAR * scale);
        m.target = i.map(|i| {
            let [a, b, c, d] = things[i].area.map(|v| (v / scale) as f32);
            [a - 7.0, b - 7.0, c - a + 14.0, d - b + 14.0]
        });
    } else {
        (m.target, m.seen) = (None, None);
    }
    if was != (m.target, m.tell.as_ref().and_then(|t| t.at)) {
        s.new_view = true;
    }
}

/// Tells somebody what was written on a card, also if nobody was listened to before: this time they are asked. If it was the
/// card of somebody else, everything is as they see it.
fn listen(s: &mut Shared, b: &mut Board, r: &mut TileRenderer, by: By, now: Instant) {
    if let (Some(_), Some(a)) = (&s.mind.tell, &mut s.mind.all) {
        // While one writes there is time to start.
        a.prepare(by, Task::Order);
    }
    let free = !b.pressed() && !b.look.typing && !b.moving();
    if !free || s.mind.agreed.is_some() || s.mind.solves.is_some() {
        return;
    }
    if let Some(said) = s.mind.said_there.pop_front() {
        let window = said.from.as_ref().map(|f| f.window.clone());
        b.seen_from(window.as_ref(), r, |b, r| tell_them(s, said, b, r, by, now));
    }
}

fn tell_them(s: &mut Shared, said: Said, b: &Board, r: &mut TileRenderer, by: By, now: Instant) {
    let Said {
        words,
        aim,
        card,
        from,
    } = said;
    let Some(things) = b.things_in_view(r) else {
        let why = "There is too much to see here at once. Go closer to what you mean.";
        return give_back(s, words, from.as_ref(), why);
    };
    let m = &mut s.mind;
    // Nothing else is said meanwhile, and not at once after that.
    (m.shown, m.asked, m.unheard) = (None, 0, 0);
    (m.asked_at, m.last) = (b.changes, Some(now));
    let small = (PICTURE / b.size[0].max(b.size[1])).min(1.0);
    let at = aim.as_ref().map(|a| b.look_beside(a, r).0);
    let which = at.and_then(|p| meant(&things, p, NEAR * b.scale));
    let today = denkink_core::store::date(std::time::SystemTime::now());
    let mut told = format!(
        "{} Today is {today}. The person tells you: “{words}”\n{}\n",
        begin_words(),
        listed(&things, &b.locked_in_view(r), small)
    );
    if let Some([x, y]) = at {
        let _ = write!(told, "They point at {:.0},{:.0}", x * small, y * small);
        let _ = match which {
            Some(i) => writeln!(told, ", which is at {}.", i + 1),
            None => writeln!(told, ", where nothing is."),
        };
    }
    if !m.blocks.is_empty() {
        // Whoever has prepared those has seen what it is about. Two of them could take it for different things.
        let names: Vec<&str> = m.blocks.iter().map(|b| &*b.name).collect();
        let _ = writeln!(
            told,
            "So that you know what kind of plan it is: they have these at hand already, so an answer says something else: {}",
            names.join(", ")
        );
    }
    // What comes goes beside what is meant, or to where the card was.
    let card = card.map(|v| f64::from(v) * b.scale);
    let [x, y, right, foot] = match (which, at) {
        (Some(i), _) => things[i].area,
        (None, Some([x, y])) => [x, y - 12.0 * b.scale, x, y + 12.0 * b.scale],
        _ => [card[0], card[1], card[0], card[1] + 24.0 * b.scale],
    };
    m.solves = Some(Solves {
        spot: b.beside([x, y], r),
        size: [right - x, foot - y].map(|v| (v / b.scale) as f32),
        changes: b.changes,
        area: None,
        ways: None,
        mine: from.is_none(),
    });
    m.order = Some(Told {
        words,
        things,
        corner: b.beside([0.0; 2], r),
        from,
    });
    ask(s, b, r, by, Task::Order, told);
}

/// It is on the card again, so that nobody has to write it once more: here, or where it was written.
fn give_back(s: &mut Shared, words: String, from: Option<&From>, why: &str) {
    if let Some(f) = from {
        answer(s, f.number, Answer::Back(words, why.into()));
    } else {
        s.mind.draft = words;
        say(s, why.into());
    }
}

fn not_done(s: &mut Shared, why: &str) {
    if let Some(told) = s.mind.order.take() {
        give_back(s, told.words, told.from.as_ref(), why);
    }
}

/// What is on the canvas, as it is told to somebody who sees a picture of it that is so much smaller.
fn listed(things: &[Thing], locked: &[[f64; 4]], by: f64) -> String {
    let place = |area: [f64; 4]| {
        let [x, y, right, foot] = area.map(|v| v * by);
        format!("{x:.0},{y:.0},{:.0},{:.0}", right - x, foot - y)
    };
    // What one sees of the words, and they do not say.
    let looks = |t: &Thing| {
        let mut out = match t.looks.form {
            Some("line") => match t.along {
                Some(l) => {
                    let part = l.part.map_or(String::new(), |k| format!(".{}", k + 1));
                    let since = match l.changed {
                        true => " as that was before it was changed, so no longer quite",
                        false => "",
                    };
                    format!(" along {}{part}{since}", l.thing + 1)
                }
                None => String::from(" along a line that is not drawn"),
            },
            Some("spiral") => String::from(" in a spiral"),
            Some(_) => String::from(", bent"),
            None => String::new(),
        };
        for (words, [r, g, b]) in &t.looks.colored {
            let _ = write!(out, ", “{words}” in #{r:02x}{g:02x}{b:02x}");
        }
        out
    };
    let one = |t: &Thing| {
        let short: String = t.words.chars().take(120).collect();
        let mut what = match &t.link {
            _ if t.written => return format!("words “{short}”{} at {}", looks(t), place(t.area)),
            None if t.newest => format!("{}, drawn last", t.what),
            None => t.what.to_string(),
            Some(l) if l.ends == [None; 2] => "line or arrow".into(),
            Some(l) => {
                let end = |i: usize| {
                    l.ends[i].map_or("something without a number".into(), |n| (n + 1).to_string())
                };
                format!("arrow from {} to {}", end(0), end(1))
            }
        };
        if !short.is_empty() {
            let _ = write!(what, " with “{short}”{}", looks(t));
        }
        format!("{what} at {}", place(t.area))
    };
    let mut out = if things.is_empty() {
        String::from("There is nothing on the canvas.")
    } else {
        String::from("On the canvas there is:")
    };
    for (i, t) in things.iter().enumerate() {
        let _ = write!(out, "\n{}: {}", i + 1, one(t));
        for (k, p) in t.parts.iter().enumerate() {
            let begin = if k == 0 { ". Its parts: " } else { "; " };
            let _ = write!(out, "{begin}{}.{} {}", i + 1, k + 1, one(p));
            if let Some(w) = p.within {
                let _ = write!(out, " in {}.{}", i + 1, w + 1);
            }
        }
    }
    if !locked.is_empty() {
        let all: Vec<String> = locked.iter().map(|a| place(*a)).collect();
        let _ = write!(
            out,
            "\nLocked by the person, so it stays as it is and has no number: what is at {}",
            all.join("; ")
        );
    }
    out
}

/// Does what somebody was told to do, once the hand here is free, and as it looks for whoever has said it.
fn carry_out(s: &mut Shared, b: &mut Board, r: &mut TileRenderer) {
    let free = !b.pressed() && !b.look.typing && !b.moving();
    let Some((orders, answers, said)) = s.mind.orders.take_if(|_| free) else {
        return;
    };
    let Some(told) = &s.mind.order else { return };
    let there = told.from.as_ref().map(|f| (f.number, f.window.clone()));
    let goes_on = (s.mind.solves.as_ref()).is_none_or(|t| t.changes != b.changes);
    let window = there.as_ref().map(|t| &t.1);
    let new = |o: &Order| {
        matches!(
            o,
            Order::New(..) | Order::Draw(..) | Order::Write(..) | Order::Card(_)
        )
    };
    let mine = s.mind.solves.as_ref().is_none_or(|t| t.mine);
    let takes = there.is_none() && mine && !goes_on && orders.iter().any(new);
    let (done, outside) = b.seen_from(window, r, |b, r| {
        let out = do_it(s, b, r, orders);
        if !answers.is_empty() {
            // They draw themselves beside what was meant, as after a thought.
            if let Some(t) = s.mind.solves.as_mut().filter(|_| !goes_on) {
                t.changes = b.changes;
            }
            let points = b.size.map(|v| (v / b.scale) as f32);
            propose(s, answers.clone(), b, r, points);
            if there.is_some() {
                // Whoever has asked sees them once they are on the canvas.
                settle(s, b, r);
            }
        }
        out
    });
    if answers.is_empty() {
        s.mind.solves = None;
    }
    if there.is_none()
        && outside
        && let Err(e) = b.handle(Instant::now(), Input::Go(View::All), r)
    {
        eprintln!("could not show everything: {e:#}");
    }
    if takes && done {
        take_in_hand(b, r);
    }
    match (said, there) {
        (Some(words), None) => {
            s.mind.order = None;
            say(s, words);
        }
        (Some(words), Some((number, _))) => {
            s.mind.order = None;
            answer(s, number, Answer::Say(words));
        }
        (None, _) if !done && answers.is_empty() => {
            not_done(s, "That could not be done here. It is still on the card.");
        }
        (None, _) => s.mind.order = None,
    }
}

/// Whether anything was done, and whether some of that cannot be seen.
fn do_it(
    s: &mut Shared,
    b: &mut Board,
    r: &mut TileRenderer,
    mut orders: Vec<Order>,
) -> (bool, bool) {
    let Some(told) = &s.mind.order else {
        return (false, false);
    };
    // The view may have moved since the picture was made.
    let (corner, large) = b.look_beside(&told.corner, r);
    let by = large * b.size[0] / s.mind.picture[0].max(1.0);
    for o in &mut orders {
        if let Order::Move(_, p) | Order::Draw(_, _, p) | Order::Write(_, p) = o {
            *p = [0, 1].map(|i| corner[i] + p[i] * by);
        }
    }
    // What was found lies beside what it is about.
    let near = s.mind.solves.as_ref().map(|t| {
        let ([x, y], large) = b.look_beside(&t.spot, r);
        let [w, h] = t.size.map(|v| f64::from(v) * large * b.scale);
        [x, y, x + w, y + h]
    });
    for o in &mut orders {
        if let Order::Card(f) = o {
            f.near = near;
        }
    }
    let [w, h] = b.size.map(|v| (v / b.scale) as f32);
    let room = [
        EDGE + SHELF + 24.0,
        STRIP + 24.0,
        w - 24.0,
        h - BELOW - 12.0,
    ];
    let room = room.map(|v| f64::from(v) * b.scale);
    let things = told.things.clone();
    let mut out = (false, false);
    quietly(s, b, r, |b, r| {
        match b.obey(&things, &orders, room, pink(), r) {
            Ok(Some([left, top, right, foot])) => {
                let [w, h] = b.size;
                out = (true, left < 0.0 || top < 0.0 || right > w || foot > h);
            }
            Ok(None) => {}
            Err(e) => eprintln!("it could not be done: {e:#}"),
        }
    });
    out
}

/// Finds a place for what could be done, close to the thought that it is about.
fn propose(s: &mut Shared, all: Vec<Block>, b: &Board, r: &mut TileRenderer, window: [f32; 2]) {
    let Some(solves) = &s.mind.solves else { return };
    let scale = b.scale;
    let (from, large) = b.look_beside(&solves.spot, r);
    let about = solves.size.map(|v| f64::from(v) * large * scale);
    let taken = kept_free(window, scale);
    let count = all.len() as f32;
    let row = [ROW[0] * count, ROW[1]];
    let list = [LIST[0], LIST[1] * count];
    let mut best: Option<(f64, [f64; 2], bool)> = None;
    for (size, is_list) in [(row, false), (list, true)] {
        let size = size.map(|v| f64::from(v) * scale);
        let below = from[1] + about[1] + 6.0 * scale;
        let Some(at) = b.room_beside([from[0], below], size, &taken, r) else {
            continue;
        };
        let middle = |i: usize| at[i] + size[i] / 2.0 - from[i];
        let far = (middle(0) - about[0] / 2.0).hypot(middle(1) - about[1] / 2.0);
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, at, is_list));
        }
    }
    let (at, list) = match best {
        Some((_, at, list)) => (at, list),
        None => {
            // Nothing is covered. The canvas goes on below the window.
            say(
                s,
                "There is no room here, so it is below what you see.".into(),
            );
            ([from[0], b.size[1] + 24.0 * scale], false)
        }
    };
    if let Some(solves) = &mut s.mind.solves {
        solves.ways = Some(Ways {
            all,
            spot: b.beside(at, r),
            at: at.map(|v| (v / scale) as f32),
            list,
            since: Instant::now(),
        });
    }
}

/// What could be done goes along with the canvas while it draws itself, and is put there once it is drawn and the hand
/// is free.
fn solve(s: &mut Shared, b: &mut Board, r: &mut TileRenderer) {
    place_solves(s, b, r);
    let Some(solves) = &mut s.mind.solves else {
        return;
    };
    let Some(ways) = &mut solves.ways else { return };
    ways.at = b.look_beside(&ways.spot, r).0.map(|v| (v / b.scale) as f32);
    let free = !b.pressed() && !b.look.typing && !b.moving();
    if free && (s.mind.calm || ways.is_drawn()) {
        settle(s, b, r);
    }
}

/// Where the points are that show that somebody is at it: beside what it is about.
fn place_solves(s: &mut Shared, b: &Board, r: &TileRenderer) {
    let Some(solves) = &mut s.mind.solves else {
        return;
    };
    // It grows and shrinks with the canvas, and the points beside it do not.
    let (px, large) = b.look_beside(&solves.spot, r);
    let [x, y] = px.map(|v| (v / b.scale) as f32);
    let [w, h] = solves.size.map(|v| v * large as f32);
    let area = Some([x, y, w + 44.0, h]);
    if solves.area != area {
        solves.area = area;
        s.new_view = true;
    }
}

/// Puts what has come on the canvas.
fn settle(s: &mut Shared, b: &mut Board, r: &mut TileRenderer) {
    let scale = b.scale;
    let Some(solves) = s.mind.solves.take() else {
        return;
    };
    let goes_on = b.changes != solves.changes;
    let Some(ways) = solves.ways else { return };
    let small = |(i, w): (usize, &Block)| {
        let (at, side) = ways.place(i);
        (at.map(|v| f64::from(v) * scale), side, w.clone())
    };
    let all: Vec<_> = ways.all.iter().enumerate().map(small).collect();
    let all: Vec<Small> = all
        .iter()
        .map(|(corner, side, w)| Small {
            lines: &w.drawing,
            words: &w.name,
            corner: *corner,
            side: f64::from(*side),
            wrap: ways.wrap().into(),
            right: ways.list,
            letters: SMALL_LETTERS,
        })
        .collect();
    put(s, &all, b, r);
    if solves.mine && !goes_on {
        take_in_hand(b, r);
    }
}

/// What has come from somebody can be moved at once.
fn take_in_hand(b: &mut Board, r: &mut TileRenderer) {
    if let Err(e) = b.handle(Instant::now(), Input::Use(Tool::Hand), r) {
        eprintln!("the hand could not be taken: {e:#}");
    }
}

/// Finds a place for what somebody has said. `stays`: the person has asked for it.
fn show(
    s: &mut Shared,
    t: Thought,
    stays: bool,
    b: &Board,
    r: &mut TileRenderer,
    window: [f32; 2],
) {
    let size = THOUGHT.map(|v| f64::from(v) * b.scale);
    // What it is about is beside the place that it names, not below it.
    let wanted = [0, 1].map(|i| (t.at[i] / s.mind.picture[i]).clamp(0.0, 1.0) * b.size[i]);
    let wanted = [wanted[0] - size[0] * 0.15, wanted[1] - size[1] / 2.0];
    let taken = kept_free(window, b.scale);
    let room = b.room_beside(wanted, size, &taken, r);
    let below = [
        (b.size[0] - size[0]) / 2.0,
        b.size[1] - f64::from(BELOW) * b.scale - size[1],
    ];
    s.mind.said.push(t.question.clone());
    if let (Some(by), Some(a)) = (s.mind.by(), &mut s.mind.all) {
        // In case that the person agrees.
        a.prepare(by, Task::Answer);
    }
    s.mind.shown = Some(Shown {
        spot: b.beside(room.unwrap_or(below), r),
        thought: t,
        since: Instant::now(),
        area: None,
        over: room.is_none(),
        stays,
    });
}

/// The thought goes along with the canvas, and away after a while.
fn follow(s: &mut Shared, b: &Board, r: &TileRenderer, now: Instant) {
    place_thought(s, b, r, 0.35..=3.0);
    let Some(t) = s.mind.shown.as_ref().filter(|t| !t.stays) else {
        return;
    };
    let left = STAYS.saturating_sub(now.saturating_duration_since(t.since));
    if left.is_zero() {
        s.mind.unwanted(1);
        s.new_view = true;
    } else {
        wake_in(s, left);
    }
}

/// `large`: so much larger or smaller than where it was said it can still be seen.
fn place_thought(
    s: &mut Shared,
    b: &Board,
    r: &TileRenderer,
    large: std::ops::RangeInclusive<f64>,
) {
    let Some(t) = &mut s.mind.shown else { return };
    let (px, by) = b.look_beside(&t.spot, r);
    let [x, y] = px.map(|v| (v / b.scale) as f32);
    let window = b.size.map(|v| (v / b.scale) as f32);
    let seen =
        large.contains(&by) && x > -THOUGHT[0] && y > -THOUGHT[1] && x < window[0] && y < window[1];
    let area = seen.then_some([x, y, THOUGHT[0], THOUGHT[1]]);
    if area != t.area {
        t.area = area;
        s.new_view = true;
    }
}

/// Sees the pointer before the controls do, and leaves it to them. In points. True if something looks different after
/// that.
pub fn point(s: &mut Shared, e: Input) -> bool {
    if let Input::Move(p) = e {
        s.mind.at = p.map(|v| v as f32);
    }
    let at = s.mind.at;
    if !s.mind.is_there() || s.mind.blank {
        return false;
    }
    let window = s.pad.window.map(|v| v as f32);
    let shelf = s.mind.shelf_area(window);
    let on_shelf = shelf.is_some_and(|r| holds(r, at));
    let was = s.mind.aside;
    // Whoever draws there wants to see what they draw.
    let holds_something = s.mind.hand.is_some() || s.mind.pull.is_some();
    s.mind.aside = s.pressed && !holds_something && (was || on_shelf);
    match e {
        Input::Primary(true) if !s.controls.hidden => {
            let on = s.controls.along.iter().any(|r| holds(*r, at));
            let areas = s.mind.areas(window, false);
            let does = areas.iter().find(|a| on && holds(a.0, at)).map(|a| a.1);
            if let Some(d @ (Does::Tell | Does::Aim)) = does {
                s.mind.pull = Some(Pull {
                    from: at,
                    at,
                    shelf: d == Does::Tell,
                });
                return true;
            }
            if let Some(Does::Block(i)) = does {
                s.mind.hand = Some((i, at));
                return true;
            }
            let over = s.mind.shown.as_ref().and_then(|t| t.area);
            if does.is_none() && over.is_some_and(|r| holds(r, at)) {
                // Drawn over, it is not wanted.
                s.mind.unwanted(1);
                return true;
            }
        }
        Input::Move(_) => {
            if let Some((_, hand)) = &mut s.mind.hand {
                *hand = at;
                return true;
            }
            if let Some(p) = &mut s.mind.pull {
                p.at = at;
                return true;
            }
        }
        Input::Primary(false) if s.mind.pull.is_some() => {
            // Only pressed, the button does what it does.
            let dragged = s.mind.pull.take().filter(Pull::is_far);
            if let Some(p) = dragged.filter(|p| !p.shelf || !on_shelf) {
                s.mind.aims = Some(at);
                if p.shelf && s.mind.tell.is_none() {
                    s.mind.tell = Some(Tell {
                        card: tell_at(Some(s.mind.target.unwrap_or(grip(at))), shelf, window),
                        aim: None,
                        at: Some(at),
                    });
                    s.mind.opens = true;
                }
            }
            return true;
        }
        Input::Primary(false) => {
            if let Some((i, _)) = s.mind.hand.take()
                && let Some(b) = s.mind.blocks.get(i)
            {
                s.mind.taken.push(Taken {
                    drawing: b.drawing.clone(),
                    words: b.name.clone(),
                    // Only pressed, it goes to the middle.
                    at: (!on_shelf).then_some(at),
                });
                return true;
            }
        }
        _ => {}
    }
    was != s.mind.aside
}

fn press(state: &mut State, does: Does, tx: &mut Tx) {
    if does == Does::Begin {
        {
            let s = &mut *state.0.borrow_mut();
            s.mind.writes = Some(Instant::now());
            if let (Some(by), Some(a)) = (s.mind.by(), &mut s.mind.all) {
                // While one writes there is time to start.
                a.prepare(by, Task::Thought);
                a.prepare(by, Task::Blocks);
            }
        }
        crate::begin_naming(state, Naming::Plan, "", tx);
        return show_again(&mut state.0.borrow_mut());
    }
    if does == Does::Write {
        return end_plan(state);
    }
    if does == Does::Tell {
        let words = {
            let s = &mut *state.0.borrow_mut();
            if s.mind.tell.is_some() {
                return;
            }
            let window = s.pad.window.map(|v| v as f32);
            s.mind.tell = Some(Tell {
                card: tell_at(None, s.mind.shelf_area(window), window),
                aim: None,
                at: None,
            });
            s.mind.draft.clone()
        };
        crate::begin_naming(state, Naming::Tell, &words, tx);
        return show_again(&mut state.0.borrow_mut());
    }
    if does == Does::Send {
        return tell(state);
    }
    if does == Does::Wish {
        crate::begin_naming(state, Naming::Block, "", tx);
        return show_again(&mut state.0.borrow_mut());
    }
    let s = &mut *state.0.borrow_mut();
    match does {
        Does::Choose(who) => {
            if s.mind.who != who {
                s.mind.how = None;
            }
            s.mind.who = who;
            if let Some(store) = &s.store
                && let Err(e) = file::write(&store.folder().join(FILE), who.word().as_bytes())
            {
                eprintln!("could not save who thinks along: {e:#}");
            }
            s.mind.turns = std::mem::take(&mut s.mind.choosing) && who != Who::Nobody;
        }
        Does::Keep => {
            if let Some(t) = s.mind.shown.take() {
                // It was of use, so there may be more of that.
                (s.mind.asked, s.mind.unheard) = (0, 0);
                s.mind.agreed = Some(t);
            }
        }
        Does::Close => s.mind.unwanted(UNHEARD),
        Does::More => s.mind.more = true,
        Does::End => {
            s.mind.begin(false);
            say(
                s,
                "Nobody thinks along here any more. It is in the … menu.".into(),
            );
        }
        Does::Other(i) => {
            s.mind.refuse(i);
            if let (Some(by), Some(a), None) = (s.mind.by(), &mut s.mind.all, &s.mind.visit) {
                // Until it is asked there is time to start.
                a.prepare(by, Task::Blocks);
            }
        }
        Does::Block(_) | Does::Wish | Does::Field | Does::Begin | Does::Card | Does::Write => {}
        Does::Take => ask_to_have_it(s),
        Does::Give(yes) => {
            give(s, yes);
        }
        Does::Tell | Does::Told | Does::Send | Does::Aim => {}
    }
    show_again(s);
}

/// At the end of the app.
pub fn end(s: &mut Shared) {
    if let Some(a) = &mut s.mind.all {
        a.end();
    }
}

// --- How it looks ---

fn small(
    key: &'static str,
    help: &'static str,
    i: &'static rune::Icon,
    does: Does,
    r: Rect,
    skin: Skin,
) -> El {
    let [x, y, w, h] = r;
    el().key(key)
        .role("button")
        .label(help)
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(7.0)
        .hover(skin.quiet())
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State, tx: &mut Tx| press(s, does, tx))
        .child(icon(i, 15.0).color(skin.pale()))
}

/// Everything of this over the canvas.
pub fn view(s: &Shared, name: &TextEdit, window: [f32; 2], skin: Skin) -> Vec<El> {
    let m = &s.mind;
    if m.choosing && !s.pad.on && !s.controls.hidden && s.controls.open.is_none() {
        return choice(m, window, skin);
    }
    if !m.is_there() || s.pad.on || s.controls.hidden || s.controls.open == Some(Open::Gallery) {
        return Vec::new();
    }
    if asks(s) {
        return question(m, name, window, skin);
    }
    if m.blank && m.visit.is_some() {
        return Vec::new();
    }
    if m.blank {
        return chooses(m, window, skin);
    }
    if matches!(s.controls.open, Some(Open::Keys | Open::Search)) {
        return Vec::new();
    }
    let wishes = s.controls.naming == Some(Naming::Block);
    let mut all: Vec<El> = m
        .shown
        .iter()
        .filter_map(|t| thought(t, m.calm, skin))
        .collect();
    if let Some(t) = &m.solves {
        all.extend(solved(t, m, window, skin));
    }
    if let Some(area) = m.shelf_area(window) {
        let there = if m.aside { 0.0 } else { 1.0 };
        let areas = m.areas(window, wishes);
        all.extend(
            shelf(m, area, &areas, name, skin)
                .into_iter()
                .map(|e| e.opacity(there)),
        );
    }
    all.extend(telling(m, name, skin));
    all.extend(taker(m, window, skin));
    if let Some((i, [x, y])) = m.hand
        && let Some(b) = m.blocks.get(i)
    {
        // As large as it is going to be, and with its name.
        const SIDE: f32 = SMALL_SIDE as f32;
        let name = text(b.name.clone())
            .font(type_::BODY)
            .color(skin.ink())
            .max_lines(1);
        all.push(
            col()
                .absolute(x - SIDE, y - SIDE / 2.0)
                .w(2.0 * SIDE)
                .items_center()
                .opacity(0.7)
                .inert()
                .child(sketch(&b.drawing, [SIDE, SIDE], skin.ink(), 2.0))
                .child(name),
        );
    }
    all
}

/// The lines of some words, whose letters are 1 high, and how large all of it is.
fn letters(words: &str) -> (Drawing, [f64; 2]) {
    let l = Layout::new(words, 0.0);
    let line = |l: &denkink_core::font::Line| {
        let ends = l.points.windows(2).zip(l.handles.windows(2));
        let first = l.points.first().copied().into_iter();
        let rest = ends.flat_map(|(p, h)| {
            let a = [p[0][0] + h[0][2], p[0][1] + h[0][3]];
            let b = [p[1][0] + h[1][0], p[1][1] + h[1][1]];
            let (p, q) = (p[0], p[1]);
            (1..=6).map(move |k| {
                let t = f64::from(k) / 6.0;
                let u = 1.0 - t;
                let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                [0, 1].map(|i| k[0] * p[i] + k[1] * a[i] + k[2] * b[i] + k[3] * q[i])
            })
        });
        // The first row stands on 0.
        first.chain(rest).map(|[x, y]| [x, y + 0.85]).collect()
    };
    let all = l.lines.iter().filter(|l| l.emoji.is_none()).map(line);
    (all.collect(), [l.size[0], l.size[1] + 1.15])
}

/// The buttons for who thinks along, in these places.
fn pills(m: &Mind, at: Vec<Rect>, skin: Skin) -> Vec<El> {
    let by = m.by();
    let mut all = Vec::new();
    for ([x, y, w, h], who) in at.into_iter().zip(m.choices()) {
        let on = match who {
            Who::This(b) => by == Some(b),
            _ => m.who == who,
        };
        let name = match who {
            Who::This(b) => b.name(),
            _ => "Nobody",
        };
        all.push(
            el().key(format!("along-{name}"))
                .role("radio")
                .label(name)
                .absolute(x + 3.0, y)
                .size(w - 6.0, h)
                .center()
                .radius(h / 2.0)
                .border(1.0, if on { skin.accent() } else { skin.edge() })
                .fill(if on { skin.chosen() } else { skin.fill() })
                .hover(if on { skin.chosen() } else { skin.quiet() })
                .cursor(Cursor::Default)
                .keyboard_focus_only()
                .on_press(move |s: &mut State, tx: &mut Tx| press(s, Does::Choose(who), tx))
                .child(
                    text(name)
                        .font(type_::BODY)
                        .color(if on { skin.accent() } else { skin.ink() })
                        .max_lines(1),
                ),
        );
    }
    all
}

/// Somebody else wants to have it.
fn taker(m: &Mind, window: [f32; 2], skin: Skin) -> Vec<El> {
    let Some((_, name)) = m.takers.first() else {
        return Vec::new();
    };
    let [x, y, w, h] = choice_card(window, 2);
    let words = text(format!("{name} wants to let their program think along"))
        .font(type_::LABEL)
        .color(skin.ink())
        .max_lines(1);
    let card = el()
        .key("along-taker")
        .absolute(x, y)
        .size(w, h)
        .radius(16.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow(4.0, 18.0, skin.shade())
        .child(
            row()
                .absolute(8.0, 10.0)
                .size(w - 16.0, 20.0)
                .center()
                .child(words),
        )
        .transition(Transition::opacity());
    let areas = m.areas(window, false).into_iter();
    let buttons = areas.filter_map(|(a, does)| match does {
        Does::Give(yes) => Some((a, does, yes)),
        _ => None,
    });
    let button = |([x, y, w, h], does, yes): (Rect, Does, bool)| {
        let words = if yes { "Hand it over" } else { "Keep it" };
        el().key(format!("along-give-{yes}"))
            .role("button")
            .label(words)
            .absolute(x + 4.0, y)
            .size(w - 8.0, h)
            .center()
            .radius(h / 2.0)
            .border(1.0, if yes { skin.accent() } else { skin.edge() })
            .fill(if yes { skin.chosen() } else { skin.fill() })
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .on_press(move |s: &mut State, tx: &mut Tx| press(s, does, tx))
            .child(
                text(words)
                    .font(type_::BODY)
                    .color(if yes { skin.accent() } else { skin.ink() })
                    .max_lines(1),
            )
    };
    std::iter::once(card).chain(buttons.map(button)).collect()
}

/// Who thinks along in a drawing that is not empty any more.
fn choice(m: &Mind, window: [f32; 2], skin: Skin) -> Vec<El> {
    let count = m.choices().len();
    let [x, y, w, h] = choice_card(window, count);
    let words = text(
        "Who may think along? They get a picture of what you see, and search the web if you ask.",
    )
    .font(type_::LABEL)
    .color(skin.pale())
    .max_lines(1);
    let card = el()
        .key("along-choice")
        .absolute(x, y)
        .size(w, h)
        .radius(16.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow(4.0, 18.0, skin.shade())
        .child(
            row()
                .absolute(0.0, 10.0)
                .size(w, 20.0)
                .center()
                .child(words),
        )
        .transition(Transition::opacity());
    let mut all = vec![card];
    all.extend(pills(m, in_card([x, y, w, h], count), skin));
    all
}

/// On empty paper: who thinks along, and the button that begins.
fn chooses(m: &Mind, window: [f32; 2], skin: Skin) -> Vec<El> {
    let (Some(y), Some([x, top, w, h])) = (asks_at(window), begin_at(window)) else {
        return Vec::new();
    };
    if m.found.is_empty() {
        return Vec::new();
    }
    let by = m.by();
    let words = match (by, m.who) {
        (Some(b), _) => format!(
            "{} thinks along. It gets a picture of this drawing, and searches the web if you ask.",
            b.name()
        ),
        (None, Who::Nobody) => "Nobody thinks along, and nothing leaves this computer.".into(),
        _ => "Who may think along? They get a picture of this drawing, and search the web if you ask.".into(),
    };
    let words = text(words)
        .font(type_::LABEL)
        .color(skin.pale())
        .max_lines(1);
    let line = row()
        .absolute(0.0, y)
        .size(window[0], 20.0)
        .center()
        .inert();
    let mut all = vec![line.child(words)];
    all.extend(pills(m, places(window, m.choices().len()), skin));
    let ready = m.has_chosen();
    let (fill, over, ink) = if ready {
        (
            brand::color(brand::BLUE),
            brand::clear(brand::BLUE, 0.86),
            Color::WHITE,
        )
    } else {
        (skin.quiet(), skin.quiet(), skin.pale())
    };
    let words = text("Denk it!").font(type_::TITLE).color(ink).max_lines(1);
    let begin = el()
        .key("along-begin")
        .role("button")
        .label("Denk it! Asks what you are planning")
        .absolute(x, top)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .fill(fill)
        .hover(over)
        .child(words);
    all.push(if ready {
        begin
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .on_press(|s: &mut State, tx: &mut Tx| press(s, Does::Begin, tx))
    } else {
        begin.inert()
    });
    all
}

/// Somebody writes on empty paper and asks what one plans, and the card for the answer lies below.
fn question(m: &Mind, name: &TextEdit, window: [f32; 2], skin: Skin) -> Vec<El> {
    let since = m.writes.map_or(1e3, |t| t.elapsed().as_secs_f64());
    let by = m.by();
    let color = if by.is_some() {
        pen(PINK, skin)
    } else {
        skin.ink()
    };
    let (all, [wide, high]) = letters(QUESTION);
    // On a narrow window it is smaller.
    let pt = QUESTION_PT.min((f64::from(window[0]) - 60.0) / wide);
    let size = [wide * pt, high * pt].map(|v| v as f32);
    let (left, top) = (((window[0] - size[0]) / 2.0).round(), question_at(window));
    // Not eased: a hand writes at the same speed all the time.
    let share = if m.calm {
        1.0
    } else {
        (since / WRITES).clamp(0.0, 1.0)
    };
    let written = part(&all, [0.0, share]);
    let last = written.last().and_then(|l| l.last()).copied();
    let mut out = vec![
        el().key("question")
            .absolute(left, top)
            .size(size[0], size[1])
            .label(QUESTION)
            .inert()
            .child(ink(&written, pt, size, color, (0.095 * pt) as f32)),
    ];
    let there = 1.0 - ((since - WRITES - LINGERS) / LEAVES).clamp(0.0, 1.0);
    if let (Some(by), Some([x, y]), true) = (by, last, there > 0.0 && !m.calm) {
        let scene = Scene {
            tags: vec![Tag {
                // It is one word, or the sign would only be as wide as the first one.
                name: by.name().replace(' ', "\u{a0}"),
                color: PINK,
                agent: true,
                at: [left + (x * pt) as f32, top + (y * pt) as f32],
                there: there as f32,
            }],
            ..Scene::default()
        };
        let nothing = |_: &State, _| {};
        out.extend(crate::seats::on_paper(&scene, None, true, nothing, skin));
    }
    let [x, y, w, h] = card(window);
    let field = text_input(name, type_::TITLE)
        .key("name")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder("A party, a move, an app, a week in Lisbon …", skin.pale())
        .w_full()
        .single_line()
        .on_edit(|s: &mut State| &mut s.1.name)
        .on_submit(|s: &mut State, _| end_plan(s));
    let full = !name.text.trim().is_empty();
    let button = el()
        .key("plan-write")
        .role("button")
        .label("Write it on the paper")
        .size(h - 16.0, h - 16.0)
        .center()
        .radius((h - 16.0) / 2.0)
        .fill(if full {
            brand::color(brand::BLUE)
        } else {
            skin.quiet()
        })
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(|s: &mut State, tx: &mut Tx| press(s, Does::Write, tx))
        .child(icon(&WRITE, 19.0).color(if full { Color::WHITE } else { skin.pale() }));
    out.push(
        row()
            .key("plan-card")
            .absolute(x, y)
            .size(w, h)
            .pl(20.0)
            .pr(8.0)
            .gap(10.0)
            .items_center()
            .radius(16.0)
            .fill(skin.fill())
            .border(1.5, skin.accent())
            .shadow(6.0, 24.0, skin.shade())
            .child(el().grow(1.0).min_w(0.0).child(field))
            .child(button)
            .transition(Transition::opacity()),
    );
    let hint = text("Return writes it on the paper. Or just start to draw.")
        .font(type_::LABEL)
        .color(skin.pale())
        .max_lines(1);
    out.push(
        row()
            .absolute(0.0, y + h + 12.0)
            .size(window[0], 20.0)
            .center()
            .inert()
            .child(hint),
    );
    out
}

fn thought(t: &Shown, calm: bool, skin: Skin) -> Option<El> {
    let [x, y, w, h] = t.area?;
    let pink = pen(PINK, skin);
    let words = text(t.thought.question.clone())
        .font(type_::BODY)
        .color(pink)
        .max_lines(4);
    let mut inside = row()
        .size(w - 34.0, h)
        .items_center()
        .gap(8.0)
        .px(INSIDE)
        .inert();
    if !t.thought.drawing.is_empty() {
        let there = t.since.elapsed().as_secs_f64() / DRAWS;
        let there = if calm { 1.0 } else { ease(there) };
        let shown = part(&t.thought.drawing, [0.0, there]);
        inside = inside.child(sketch(&shown, [SKETCH, SKETCH], pink, 2.0));
    }
    let own = |at: f32| [w - 30.0, at, 24.0, 24.0];
    let mut all = el()
        .key("thought")
        .absolute(x, y)
        .size(w, h)
        .label(t.thought.question.clone())
        .child(
            inside
                .child(col().grow(1.0).min_w(0.0).child(words))
                .absolute(0.0, 0.0),
        )
        .child(small(
            "thought-close",
            "No",
            &icons::CLOSE,
            Does::Close,
            own(6.0),
            skin,
        ))
        .child(small(
            "thought-keep",
            "Good point. What could be done?",
            &icons::DONE,
            Does::Keep,
            own(36.0),
            skin,
        ));
    if t.over {
        all = all.radius(14.0).fill(skin.fill()).border(1.0, skin.edge());
    }
    Some(all.transition(Transition::opacity()))
}

/// The card where one tells somebody something, the pointer, and what that means.
fn telling(m: &Mind, name: &TextEdit, skin: Skin) -> Vec<El> {
    let pink = pen(PINK, skin);
    let pulled = m.pull.filter(Pull::is_far);
    let mut out = Vec::new();
    if let Some([x, y, w, h]) = m.target {
        out.push(
            el().key("tell-target")
                .absolute(x, y)
                .size(w, h)
                .radius(12.0)
                .border(2.0, pink)
                .opacity(0.75)
                .inert(),
        );
    }
    let at = pulled.map(|p| p.at).or(m.tell.as_ref().and_then(|t| t.at));
    let from = match (&m.tell, pulled) {
        (Some(t), _) => Some([t.card[0] + 22.0, t.card[1] + TELL[1] - 22.0]),
        (None, Some(p)) => Some(p.from),
        _ => None,
    };
    if let (Some(at), Some(from)) = (at, from) {
        out.push(line(from, at, pink));
    }
    if let Some(t) = &m.tell {
        out.push(tell_card(t, name, at.is_some(), skin));
    }
    if let Some(p) = at {
        let [x, y, w, h] = grip(p);
        out.push(
            el().key("tell-aim")
                .label("What you mean")
                .absolute(x, y)
                .size(w, h)
                .center()
                .radius(w / 2.0)
                .fill(pink)
                .cursor(Cursor::Default)
                .child(icon(&AIMS, 18.0).color(Color::WHITE)),
        );
    }
    out
}

/// From the card to what is meant.
fn line(from: [f32; 2], to: [f32; 2], color: Color) -> El {
    const EDGE: f32 = 2.0;
    let left = [0, 1].map(|i| from[i].min(to[i]) - EDGE);
    let size = [0, 1].map(|i| (from[i] - to[i]).abs() + 2.0 * EDGE);
    let [a, b] = [from, to].map(|p| [0, 1].map(|i| f64::from(p[i] - left[i])));
    ink(&vec![vec![a, b]], 1.0, size, color, 1.6)
        .absolute(left[0], left[1])
        .opacity(0.6)
        .inert()
}

fn tell_card(t: &Tell, name: &TextEdit, aimed: bool, skin: Skin) -> El {
    let [w, h] = TELL;
    let field = text_input(name, type_::BODY)
        .key("name")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder(
            "Sort, add, compare, ask, or search for something",
            skin.pale(),
        )
        .w_full()
        .on_edit(|s: &mut State| &mut s.1.name)
        .on_submit(|s: &mut State, _| tell(s));
    let full = !name.text.trim().is_empty();
    let pink = pen(PINK, skin);
    let hold = el()
        .key("tell-grip")
        .label("Drag it to what you mean")
        .absolute(8.0, h - 36.0)
        .size(GRIP, GRIP)
        .center()
        .radius(GRIP / 2.0)
        .cursor(Cursor::Default);
    let hold = if aimed {
        hold.border(1.5, pink)
    } else {
        hold.fill(pink).child(icon(&AIMS, 18.0).color(Color::WHITE))
    };
    let hint = if aimed {
        "This is what you mean"
    } else {
        "Drag the pointer to what you mean"
    };
    let (fill, ink) = if full {
        (brand::color(brand::BLUE), Color::WHITE)
    } else {
        (skin.quiet(), skin.pale())
    };
    let send = el()
        .key("tell-send")
        .role("button")
        .label("Tell")
        .absolute(w - 36.0, h - 36.0)
        .size(GRIP, GRIP)
        .center()
        .radius(GRIP / 2.0)
        .fill(fill)
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(|s: &mut State, tx: &mut Tx| press(s, Does::Send, tx))
        .child(icon(&WRITE, 16.0).color(ink));
    let words = col()
        .w_full()
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(field);
    el().key("tell")
        .absolute(t.card[0], t.card[1])
        .size(w, h)
        .radius(14.0)
        .fill(skin.fill())
        .border(1.5, skin.accent())
        .shadow(6.0, 24.0, skin.shade())
        .child(
            el().absolute(14.0, 11.0)
                .size(w - 28.0, h - 52.0)
                .child(words),
        )
        .child(hold)
        .child(
            row()
                .absolute(44.0, h - 36.0)
                .size(w - 90.0, GRIP)
                .items_center()
                .inert()
                .child(
                    text(hint)
                        .font(type_::LABEL)
                        .color(skin.pale())
                        .max_lines(1),
                ),
        )
        .child(send)
        .transition(Transition::opacity())
}

/// Beside a thought that the person agrees with: somebody thinks about it, and then what they draw.
fn solved(t: &Solves, m: &Mind, window: [f32; 2], skin: Skin) -> Vec<El> {
    let Some(ways) = &t.ways else {
        let does = m.does.as_deref();
        let place = t.area.map(|[x, y, w, h]| {
            let e = row()
                .key("thought-goes-on")
                .label(does.unwrap_or("Somebody thinks about it").to_string())
                .inert()
                .child(waiting(does, skin));
            if does.is_none() {
                return e.absolute(x + w - 34.0, y).size(34.0, h).center();
            }
            // All of it can be read.
            let far = (window[0] - DOES - 12.0).max(12.0);
            e.absolute((x + w - 26.0).clamp(12.0, far), y + h / 2.0 - 13.0)
        });
        return place.into_iter().collect();
    };
    let pink = pen(PINK, skin);
    let one = |(i, w): (usize, &Block)| {
        let share = if m.calm { 1.0 } else { ease(ways.share(i)) };
        let ([x, y], side) = ways.place(i);
        let words = text(w.name.clone())
            .font(type_::LABEL)
            .color(pink)
            .max_lines(3)
            .opacity(share as f32);
        let at = if ways.list {
            [side + 8.0, side / 2.0 - 8.0]
        } else {
            [(side - ways.wrap()) / 2.0, side + 7.0]
        };
        el().key(format!("way-{i}"))
            .absolute(x, y)
            .size(side + ways.wrap(), side + 60.0)
            .inert()
            .child(sketch(
                &part(&w.drawing, [0.0, share]),
                [side, side],
                pink,
                2.2,
            ))
            .child({
                let place = col().absolute(at[0], at[1]).w(ways.wrap());
                let place = if ways.list {
                    place
                } else {
                    place.items_center()
                };
                place.child(words)
            })
    };
    ways.all.iter().enumerate().map(one).collect()
}

/// Small, in the last line of the shelf: which model it is, and how hard it thinks. Until that is known, the program.
fn runs(m: &Mind, [w, foot]: [f32; 2], skin: Skin) -> El {
    let by = m.visit.as_ref().map(|v| v.by).or_else(|| m.by());
    let program = by.map_or("", By::name);
    let (model, effort) = match &m.how {
        Some(how) => (&how.model[..], &how.effort[..]),
        None => (program, ""),
    };
    let all = match (&m.how, effort) {
        (None, _) => program.to_string(),
        (_, "") => format!("{model}, with {program}"),
        _ => format!("{model}, {effort} effort, with {program}"),
    };
    let small = |words: String| {
        let font = rune::TextStyle::new(10.0, 450.0);
        text(words).font(font).color(skin.pale()).max_lines(1)
    };
    // If there is not enough room for the name, its end is left out, and never the effort.
    row()
        .key("shelf-how")
        .label(all.clone())
        .help(all)
        .absolute(8.0, foot - HOW - 2.0)
        .size(w - 16.0, HOW)
        .center()
        .child(small(model.to_string()).min_w(0.0))
        .children((!effort.is_empty()).then(|| small(format!("\u{a0}· {effort}")).shrink_by(0.0)))
}

/// The small cross on a block, which is there while the pointer is on it.
fn other(i: usize, name: &str, w: f32, skin: Skin) -> El {
    let help = format!("Another one instead of {name}");
    el().key(format!("other-{name}"))
        .role("button")
        .label(help)
        .absolute(w - 22.0, 0.0)
        .size(22.0, 22.0)
        .center()
        .radius(7.0)
        .hover(skin.edge())
        .group_opacity(0.0, 1.0)
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(move |s: &mut State, tx: &mut Tx| press(s, Does::Other(i), tx))
        .child(icon(&icons::CLOSE, 12.0).color(skin.pale()))
}

fn shelf(m: &Mind, area: Rect, areas: &[(Rect, Does)], name: &TextEdit, skin: Skin) -> Vec<El> {
    let [left, top, w, h] = area;
    let mut page = el()
        .key("shelf")
        .absolute(left, top)
        .size(w, h)
        .radius(14.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow(4.0, 18.0, skin.shade())
        .label("Drawings to copy");
    let [thinks, draws, _] = m.busy;
    let dots = || busy::dots(skin.accent());
    let label = |words: &str| {
        text(words.to_string())
            .font(type_::LABEL)
            .color(skin.pale())
    };
    // For another one instead of one that was not wanted, they are in its place.
    let others = m.leaving.iter().any(|l| l.asked);
    page = page.child(if draws && !m.blocks.is_empty() && !others {
        row()
            .absolute(11.0, 0.0)
            .h(HEAD)
            .items_center()
            .label("Somebody draws")
            .inert()
            .child(dots())
    } else {
        // Of somebody else, one sees whose it is.
        let whose = m.visit.as_ref().map(|v| format!("from {}", v.name));
        let whose = label(whose.as_deref().unwrap_or("Copy")).max_lines(1);
        row().absolute(11.0, 6.0).w(w - 20.0).inert().child(whose)
    });
    if m.blocks.is_empty() {
        let inside = if draws { dots() } else { label("Nothing yet") };
        let place = row().absolute(0.0, HEAD).size(w, CELL).center();
        page = page.child(place.child(inside).inert());
    }
    for (i, b) in m.blocks.iter().enumerate() {
        if m.leaves(i) && i < m.shown_blocks(h - HEAD - FOOT - HOW - m.take_row()) {
            let place = row()
                .key(format!("leaves-{}", b.name))
                .label(format!("Another one comes instead of {}", b.name))
                .absolute(4.0, HEAD + i as f32 * CELL)
                .size(w - 8.0, CELL)
                .center()
                .inert();
            page = page.child(place.child(dots()));
        }
    }
    page = page.child(runs(m, [w, h - m.take_row()], skin));
    let mut all = Vec::new();
    // What was wished for, where the field for it was.
    if let Some(what) = &m.drawn {
        let words = text(format!("Drawing “{what}”"))
            .font(type_::BODY)
            .color(skin.ink())
            .max_lines(1);
        all.push(
            row()
                .key("shelf-drawn")
                .absolute(left + w + 8.0, top + h - FOOT - 6.0)
                .size(236.0, 44.0)
                .px(12.0)
                .gap(10.0)
                .items_center()
                .radius(12.0)
                .fill(skin.fill())
                .border(1.0, skin.edge())
                .shadow(4.0, 18.0, skin.shade())
                .inert()
                .child(dots())
                .child(el().grow(1.0).min_w(0.0).child(words))
                .transition(Transition::opacity()),
        );
    }
    for ([x, y, w, h], does) in areas {
        let own = [x - left, y - top, *w, *h];
        match *does {
            Does::Block(i) => {
                let b = &m.blocks[i];
                let in_hand = m.hand.is_some_and(|d| d.0 == i);
                page = page.child(
                    col()
                        .key(format!("block-{}", b.name))
                        .role("button")
                        .label(b.name.clone())
                        .absolute(own[0], own[1])
                        .size(*w, *h)
                        .items_center()
                        .radius(9.0)
                        .hover(skin.quiet())
                        .cursor(Cursor::Default)
                        .opacity(if in_hand { 0.35 } else { 1.0 })
                        .child(sketch(
                            &part(&b.drawing, [0.0, ease(m.share(i))]),
                            [*w, h - 19.0],
                            skin.ink(),
                            1.6,
                        ))
                        .child(
                            text(b.name.clone())
                                .font(type_::LABEL)
                                .color(skin.pale())
                                .max_lines(1),
                        )
                        .hover_group()
                        .child(other(i, &b.name, *w, skin)),
                );
            }
            Does::End => {
                let help = "Nobody thinks along here any more";
                page = page.child(small("shelf-end", help, &icons::CLOSE, *does, own, skin));
            }
            Does::More => {
                let help = "Another thought";
                let button = small("shelf-more", help, &icons::ASK, *does, own, skin);
                page = page.child(if thinks {
                    // In its place, so that one sees where it comes from.
                    let [x, y, w, h] = own;
                    let place = row().key("shelf-thinks").absolute(x, y).size(w, h).center();
                    place.label("Somebody thinks").inert().child(dots())
                } else {
                    button
                });
            }
            Does::Take => {
                let wants = m.visit.as_ref().is_some_and(|v| v.wants);
                let words = if wants { "Asked …" } else { "Take over" };
                page = page.child(
                    el().key("shelf-take")
                        .role("button")
                        .label("Let it run on this computer instead")
                        .help("Let it run on this computer instead")
                        .absolute(own[0], own[1])
                        .size(*w, *h)
                        .center()
                        .radius(8.0)
                        .hover(skin.quiet())
                        .cursor(Cursor::Default)
                        .keyboard_focus_only()
                        .on_press(|s: &mut State, tx: &mut Tx| press(s, Does::Take, tx))
                        .child(label(words)),
                );
            }
            Does::Tell => {
                let help = "Tell or ask something, or drag it to what you mean";
                page = page.child(small("shelf-tell", help, &TELLS, *does, own, skin));
            }
            Does::Wish => {
                let help = "Draw something else";
                page = page.child(small("shelf-wish", help, &icons::PLUS, *does, own, skin));
            }
            Does::Field => {
                let field = text_input(name, type_::BODY)
                    .key("name")
                    .color(skin.ink())
                    .caret(skin.accent(), skin.chosen())
                    .placeholder("What shall be drawn?", skin.pale())
                    .w_full()
                    .single_line()
                    .on_edit(|s: &mut State| &mut s.1.name)
                    .on_submit(|s: &mut State, _| wish(s));
                all.push(
                    row()
                        .key("shelf-field")
                        .absolute(*x, *y)
                        .size(*w, *h)
                        .px(12.0)
                        .items_center()
                        .radius(12.0)
                        .fill(skin.fill())
                        .border(1.0, skin.edge())
                        .shadow(4.0, 18.0, skin.shade())
                        .child(field),
                );
            }
            _ => {}
        }
    }
    all.insert(0, page.transition(Transition::opacity()));
    all
}

/// The plan is written. Without a word the field stays.
fn end_plan(state: &mut State) {
    if !state.1.name.text.trim().is_empty() {
        crate::end_naming(state);
    }
    show_again(&mut state.0.borrow_mut());
}

/// What is on the card is said. Without a word it stays open.
fn tell(state: &mut State) {
    let words: String = state.1.name.text.trim().chars().take(600).collect();
    if words.is_empty() {
        return;
    }
    {
        let s = &mut *state.0.borrow_mut();
        if let Some(t) = s.mind.tell.take() {
            s.mind.said_there.push_back(Said {
                words,
                aim: t.aim,
                card: t.card,
                from: None,
            });
            s.mind.draft.clear();
        }
    }
    crate::end_naming(state);
    show_again(&mut state.0.borrow_mut());
}

/// Somebody shall draw what is in the field.
fn wish(state: &mut State) {
    let words: String = state.1.name.text.trim().chars().take(60).collect();
    crate::end_naming(state);
    let s = &mut *state.0.borrow_mut();
    if !words.is_empty() {
        s.mind.wish = Some(words);
    }
    show_again(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use denkink_core::board::Led;

    const WINDOW: [f32; 2] = [1280.0, 800.0];

    /// Something happens there.
    fn go(s: &mut Shared, e: Input, at: [f32; 2]) -> bool {
        point(s, Input::Move(at.map(f64::from)));
        point(s, e)
    }

    /// Tells it to the Claude Code that is installed here, which its owner pays for. There is a text along a line, and then that is
    /// bent by hand, or another one is drawn so far below it. What the text goes along then, whether that was drawn last, and how thick
    /// the thickest line is.
    fn really_told(said: &str, bent: bool, below: Option<f64>) -> (Option<Led>, bool, f32) {
        use crate::trial::Trial;
        use denkink_core::board::{Act, Order, TextWay};
        let mut t = Trial::with_time([Duration::from_millis(4); 2], [1600, 1000]);
        let words = "Wir feiern, bis die Sonne aufgeht";
        t.input(Input::Use(Tool::Text));
        t.tap([300.0, 150.0]);
        t.act(Act::Type(words.into(), words.len(), words.len()));
        t.act(Act::EndTyping);
        let curve = |t: &mut Trial, y: f64, high: f64| {
            t.input(Input::Use(Tool::Brush));
            let on = |i: i32| {
                let x = f64::from(i) / 59.0;
                [300.0 + 800.0 * x, y + high * (x * 7.0).sin()]
            };
            t.input(Input::Move(on(0)));
            t.input(Input::Primary(true));
            (1..60).for_each(|i| t.input(Input::Move(on(i))));
            t.input(Input::Primary(false));
        };
        curve(&mut t, 420.0, 120.0);
        let (room, ink) = ([0.0, 0.0, 1600.0, 1000.0], [20, 20, 40, 255]);
        let things = t.b.things_in_view(&mut t.r).unwrap();
        let text = things.iter().position(|x| x.written).unwrap();
        let first = Order::Bend(vec![text], TextWay::Along(1 - text));
        t.b.obey(&things, &[first], room, ink, &mut t.r).unwrap();
        if let Some(by) = below {
            curve(&mut t, 420.0 + by, -120.0);
        }
        if bent {
            t.input(Input::Use(Tool::Hand));
            let on = [900.0, 420.0 + 120.0 * (0.75_f64 * 7.0).sin()];
            t.input(Input::Move(on));
            t.frame();
            t.drag(&[on, [on[0], on[1] + 130.0]]);
            t.input(Input::Use(Tool::Brush));
        }
        while !t.frame() {}
        let px = t.r.read_pixels().unwrap();
        let things = t.b.things_in_view(&mut t.r).unwrap();
        let told = format!(
            "{} The person tells you: “{said}”\n{}\n",
            begin_words(),
            listed(&things, &[], 1.0)
        );
        let mut a = Along::new(Arc::new(|| {}));
        let paint = Box::new(move || Ok(([1600, 1000], px)));
        a.ask(By::Claude, Task::Order, paint, told.clone()).unwrap();
        let begun = Instant::now();
        loop {
            assert!(begun.elapsed().as_secs() < 90, "no answer");
            std::thread::sleep(Duration::from_millis(50));
            for n in a.hear() {
                let News::Orders(orders, _, say) = n else {
                    println!("{n:?}");
                    continue;
                };
                t.b.obey(&things, &orders, room, ink, &mut t.r).unwrap();
                let short: String = format!("{orders:?}").chars().take(200).collect();
                println!(
                    "{told}\n-> {short} {say:?}\n{} s\n",
                    begun.elapsed().as_secs()
                );
                let now = t.b.things_in_view(&mut t.r).unwrap();
                let text = now.iter().find(|x| x.looks.form.is_some()).unwrap();
                let line = text.along.map(|l| (&now[l.thing], l.part));
                let line = line.map(|(t, k)| k.map_or(t, |k| &t.parts[k]));
                let all = t.r.document();
                let own = all.iter().filter(|d| d.stroke().extra().text.is_none());
                let wide = own.map(|d| d.stroke().width).fold(0.0, f32::max);
                return (text.along, line.is_some_and(|l| l.newest), wide);
            }
        }
    }

    /// `cargo test --release real_words -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks Claude Code"]
    fn real_words_go_along_the_new_line() {
        for (said, below) in [
            ("Pass den Text nochmal an die Linie an", 50.0),
            ("Jetzt an die neue Linie anpassen", 300.0),
        ] {
            assert!(really_told(said, false, Some(below)).1, "{said}");
        }
    }

    #[test]
    #[ignore = "asks Claude Code"]
    fn real_words_follow_a_changed_line() {
        for (said, bent) in [
            ("Pass den Text an den neuen Linienverlauf an", true),
            (
                "Zeichne die Linie neu, mit mehr Wellen, und lass den Text daran entlanglaufen",
                false,
            ),
            ("Halbiere die Linie und pass den Text an", false),
        ] {
            let (led, _, wide) = really_told(said, bent, None);
            println!("{led:?}, {wide} thick");
            assert!(led.is_some_and(|l| !l.changed), "{said}");
            assert!(wide > 5.0, "{said}: it became thin, {wide}");
        }
    }

    fn block(name: &str) -> Block {
        Block {
            name: name.into(),
            drawing: vec![vec![[0.0, 0.0], [9.0, 9.0]]],
        }
    }

    #[test]
    fn one_that_is_there_is_taken_and_of_two_one_is_chosen() {
        use By::{Claude, OpenCode};
        for (who, found, by) in [
            (Who::Unsaid, &[][..], None),
            (Who::Unsaid, &[Claude], Some(Claude)),
            (Who::Unsaid, &[OpenCode], Some(OpenCode)),
            (Who::Unsaid, &[Claude, OpenCode], None),
            (Who::This(OpenCode), &[Claude, OpenCode], Some(OpenCode)),
            // It is not there any more. Nobody else gets the picture instead.
            (Who::This(OpenCode), &[Claude], None),
            (Who::Nobody, &[Claude], None),
        ] {
            assert_eq!(who.by(found), by, "{who:?} {found:?}");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn it_knows_a_language() {
        let l = denkink_core::system::language().unwrap();
        assert!((2..=20).contains(&l.len()), "{l}");
        assert!(begin_words().contains(&l));
    }

    #[test]
    fn the_choice_is_kept() {
        let folder = std::env::temp_dir().join(format!("denkink-who-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(Who::read(&folder), Who::Unsaid);
        for who in [Who::Nobody, Who::This(By::Claude), Who::This(By::OpenCode)] {
            file::write(&folder.join(FILE), who.word().as_bytes()).unwrap();
            assert_eq!(Who::read(&folder), who);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn nobody_speaks_before_the_hand_rests_and_not_too_often() {
        let now = Instant::now();
        let mut m = Mind::default();
        m.begin(true);
        // Nothing is drawn yet.
        assert_eq!(m.waits(now), None);
        (m.changes, m.since) = (3, now);
        assert_eq!(m.waits(now), Some(RESTS));
        assert_eq!(m.waits(now + RESTS), Some(Duration::ZERO));
        m.little = Some(3);
        assert_eq!(m.waits(now + RESTS), None);
        m.changes = 4;
        assert!(m.waits(now + RESTS).is_some());
        // Once it was asked, there has to be more, and some time.
        (m.asked, m.asked_at, m.last) = (1, 4, Some(now));
        assert_eq!(m.waits(now + APART * 2), None);
        m.changes = 4 + NEW;
        assert_eq!(m.waits(now), Some(APART));
        assert_eq!(m.waits(now + APART), Some(Duration::ZERO));
        m.asked = MOST;
        assert_eq!(m.waits(now + APART), None);
    }

    #[test]
    fn whoever_is_heard_goes_on_and_whoever_is_not_falls_silent() {
        let now = Instant::now();
        let new = || {
            let mut m = Mind::default();
            m.begin(true);
            (m.asked, m.asked_at, m.last) = (1, 0, Some(now));
            m.changes = NEW;
            m
        };
        let later = now + APART;
        assert!(new().waits(later).is_some());
        // Not wanted once is nothing. Twice in a row, or closed, is.
        let mut m = new();
        m.unwanted(1);
        assert!(m.waits(later).is_some());
        m.unwanted(1);
        assert_eq!(m.waits(later), None);
        let mut m = new();
        m.unwanted(UNHEARD);
        assert_eq!(m.waits(later), None);
        // What was taken lets it go on, however many there were.
        m.asked = MOST;
        (m.asked, m.unheard) = (0, 0);
        assert!(m.waits(later).is_some());
        // And it is not the first time again, which would come sooner.
        assert!(m.waits(now).unwrap() >= APART - RESTS);
    }

    #[test]
    fn whoever_agrees_gets_ways_to_deal_with_it() {
        let mut m = Mind::default();
        m.begin(true);
        (m.changes, m.since) = (9, Instant::now());
        assert!(m.waits(Instant::now()).is_some());
        let r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 20);
        let b = Board::new(crate::HOME);
        let spot = || b.beside([100.0, 100.0], &r);
        let ways = |list| Ways {
            all: vec![block("a"), block("b"), block("c")],
            spot: spot(),
            at: [200.0, 300.0],
            list,
            since: Instant::now(),
        };
        // Nobody begins with something else meanwhile.
        m.solves = Some(Solves {
            spot: spot(),
            size: [100.0, 40.0],
            changes: 0,
            area: None,
            ways: None,
            mine: true,
        });
        assert!(m.waits(Instant::now()).is_none() && !m.moves());
        // None lies on another one, and one after the other is drawn.
        for list in [false, true] {
            let w = ways(list);
            for i in 1..3 {
                let ((a, side), (b, _)) = (w.place(i - 1), w.place(i));
                let far = if list { b[1] - a[1] } else { b[0] - a[0] };
                assert!(far > side && w.share(i) <= w.share(i - 1), "{list} {i}");
            }
            assert!(!w.is_drawn());
        }
        let mut w = ways(false);
        w.since = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        assert!(w.is_drawn());
        m.solves.as_mut().unwrap().ways = Some(w);
        assert!(m.moves());
    }

    #[test]
    fn the_menu_turns_it_on_and_off() {
        let mut s = Shared {
            by_hand: true,
            ..Shared::default()
        };
        // Without any program there is nothing to turn on.
        turn(&mut s);
        assert!(!in_menu(&s).1 && !s.mind.turns && !s.mind.choosing);
        s.mind.found = vec![By::Claude, By::OpenCode];
        assert_eq!(in_menu(&s), ("Think along…".into(), true));
        // Nobody was chosen yet, so that comes first.
        turn(&mut s);
        assert!(s.mind.choosing && !s.mind.turns);
        let areas = s.mind.areas(WINDOW, false);
        let ([x, y, w, h], last) = *areas.last().unwrap();
        assert_eq!((areas.len(), last), (4, Does::Card));
        for (a, _) in &areas[..3] {
            assert!(
                holds([x, y, w, h], [a[0], a[1]])
                    && holds([x, y, w, h], [a[0] + a[2], a[1] + a[3]])
            );
        }
        s.mind.choosing = false;
        // Nobody has been chosen, so nobody can stop.
        (s.mind.on, s.mind.who) = (true, Who::Nobody);
        assert_eq!(in_menu(&s).0, "Think along…");
        s.mind.on = false;
        s.mind.who = Who::This(By::OpenCode);
        assert_eq!(in_menu(&s).0, "Think along with opencode");
        turn(&mut s);
        assert!(s.mind.turns);
        s.mind.on = true;
        assert_eq!(in_menu(&s), ("Stop thinking along".into(), true));
        turn(&mut s);
        assert!(!s.mind.on);
        // On empty paper one chooses there, and not with others or at a table.
        for bar in [
            |m: &mut Mind| m.blank = true,
            |m: &mut Mind| m.barred = true,
        ] {
            let mut s = Shared {
                by_hand: true,
                ..Shared::default()
            };
            s.mind.found = vec![By::Claude];
            assert!(in_menu(&s).1);
            bar(&mut s.mind);
            assert!(!in_menu(&s).1);
        }
    }

    /// A window with a drawing, without anything on the screen.
    struct Desk {
        s: Shared,
        b: Board,
        r: TileRenderer,
        said: Vec<String>,
    }

    impl Desk {
        fn new(found: &[By]) -> Self {
            let mut s = Shared {
                by_hand: true,
                ..Shared::default()
            };
            s.pad.window = WINDOW.map(f64::from);
            // Nothing real is started here.
            s.mind.all = Some(Along::with(Vec::new(), Arc::new(|| {})));
            s.mind.found = found.to_vec();
            s.mind.who = found.first().map_or(Who::Unsaid, |by| Who::This(*by));
            let mut b = Board::new(crate::HOME);
            (b.size, b.scale) = ([1280.0, 800.0], 1.0);
            rune::gpu::register_wgsl_compiler();
            let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
            r.init(1280, 800).unwrap();
            r.load(&[]);
            Self {
                s,
                b,
                r,
                said: Vec::new(),
            }
        }

        fn frame(&mut self, now: f64) {
            use denkink_core::session::Event;
            let Self { s, b, r, said } = self;
            if let Some(n) = &mut s.session {
                for e in n.step("Plan", now, b, r) {
                    if let Event::Opened(d) = e {
                        let rank = |s: &bench_core::Stroke| d.doc.rank(s.extra().layer);
                        r.open_layers(d.strokes, &d.at, rank).unwrap();
                        b.as_number = Some(d.number);
                        b.reset(d.cam, d.doc.clone(), r);
                        b.joined(d.merge, r);
                        s.session.as_mut().unwrap().opened(b);
                        break;
                    }
                }
            }
            step(s, b, r, true);
            if let Some((_, words)) = s.people.said.clone() {
                if said.last() != Some(&words) {
                    said.push(words);
                }
            }
        }
    }

    /// Both together until something is so.
    fn until(all: &mut [Desk], what: &str, is: impl Fn(&[Desk]) -> bool) {
        let start = Instant::now();
        while !is(all) {
            let now = start.elapsed().as_secs_f64();
            all.iter_mut().for_each(|d| d.frame(now));
            std::thread::sleep(Duration::from_millis(2));
            let said: Vec<_> = all.iter().map(|d| &d.said).collect();
            assert!(now < 8.0, "no {what}, {said:?}");
        }
    }

    #[test]
    fn one_brings_it_and_everybody_uses_it() {
        use denkink_core::link::{Invitation, Reach};
        let [mia, ben] = [By::Claude, By::OpenCode].map(|by| Desk::new(&[by]));
        let mut all = [mia, ben];
        // Both have it on in drawings of their own.
        for d in &mut all {
            d.s.mind.on = true;
            (d.s.mind.shelf, d.s.mind.blocks) = (true, vec![block("Zelt"), block("Grill")]);
        }
        all[1].s.mind.blocks = vec![block("Private")];
        let m = &mut all[0];
        m.b.share(&mut m.r).unwrap();
        let number = m.b.number();
        m.s.session = Some(Session::host(Reach::Here, None, None, "Mia", number, || {}));
        let invitation = |d: &Desk| d.s.session.as_ref().unwrap().seen().invitation;
        until(&mut all, "invitation", |a| invitation(&a[0]).is_some());
        let to = Invitation::find(&invitation(&all[0]).unwrap())
            .unwrap()
            .unwrap();
        all[1].s.session = Some(Session::join(Reach::Here, to, None, "Ben", 7, || {}));
        let asks = |d: &Desk| d.s.session.as_ref().unwrap().seen().asking;
        until(&mut all, "question", |a| !asks(&a[0]).is_empty());
        // Sharing has not stopped it.
        assert!(all[0].s.mind.on);
        let guest = asks(&all[0])[0].0;
        let Desk { s, b, r, .. } = &mut all[0];
        s.session
            .as_mut()
            .unwrap()
            .let_in(guest, true, "Plan", b, r);
        let names =
            |d: &Desk| -> Vec<String> { d.s.mind.blocks.iter().map(|b| b.name.clone()).collect() };
        until(&mut all, "shelf", |a| a[1].s.mind.visit.is_some());
        // Ben sees what Mia has, and nothing of his own came along.
        assert_eq!(names(&all[1]), ["Zelt", "Grill"]);
        assert_eq!(names(&all[0]), ["Zelt", "Grill"]);
        assert!(!all[1].s.mind.on && all[0].s.mind.visit.is_none());
        assert!(all[1].said[0].starts_with("Claude Code of Mia thinks along for all"));
        // Only the one who has it can end it.
        let does = |d: &Desk, what: Does| {
            let areas = d.s.mind.areas(WINDOW, false);
            areas.iter().any(|a| a.1 == what)
        };
        assert!(does(&all[0], Does::End) && !does(&all[0], Does::Take));
        assert!(!does(&all[1], Does::End) && does(&all[1], Does::Take));
        assert_eq!(in_menu(&all[1].s), ("Take over from Mia".into(), true));
        // What Ben writes on the card comes to Mia, with what he sees.
        all[1].b.size = [1000.0, 700.0];
        all[1].s.mind.said_there.push_back(Said {
            words: "Sortier alles".into(),
            aim: None,
            card: [0.0; 2],
            from: None,
        });
        // So that nobody is really asked.
        all[0].b.look.typing = true;
        until(&mut all, "card", |a| !a[0].s.mind.said_there.is_empty());
        let said = all[0].s.mind.said_there.pop_front().unwrap();
        let from = said.from.as_ref().unwrap();
        assert_eq!(from.window.points(), [1000.0, 700.0]);
        // It cannot be done: Ben has it on the card again, and hears why.
        give_back(&mut all[0].s, said.words, said.from.as_ref(), "Too much");
        until(&mut all, "answer", |a| !a[1].s.mind.draft.is_empty());
        assert_eq!(all[1].s.mind.draft, "Sortier alles");
        assert!(all[0].s.mind.draft.is_empty());
        // Ben does not want one of the blocks. Nobody can be asked for another one here, so it goes for both.
        all[1].s.mind.refuse(1);
        assert!(all[1].s.mind.leaves(1));
        until(&mut all, "one less", |a| {
            a.iter().all(|d| d.s.mind.blocks.len() == 1)
        });
        assert_eq!(
            (names(&all[0]), names(&all[1])),
            (vec!["Zelt".into()], vec!["Zelt".into()])
        );
        assert!(all[1].s.mind.leaving.is_empty());
        assert_eq!(all[0].s.mind.refused, ["Grill"]);
        all[0].s.mind.blocks.push(block("Grill"));
        until(&mut all, "one more", |a| a[1].s.mind.blocks.len() == 2);
        // Ben wants to have it. Not at first, and then he gets it with what is on the shelf.
        for yes in [false, true] {
            ask_to_have_it(&mut all[1].s);
            until(&mut all, "wish", |a| !a[0].s.mind.takers.is_empty());
            assert_eq!(all[0].s.mind.takers[0].1, "Ben");
            assert!(does(&all[0], Does::Give(yes)));
            give(&mut all[0].s, yes);
            until(&mut all, "answer", |a| match yes {
                true => a[1].s.mind.on && a[0].s.mind.visit.is_some(),
                false => a[1].s.mind.visit.as_ref().is_some_and(|v| !v.wants),
            });
        }
        assert!(all[1].said.iter().any(|w| w == "Mia keeps it."));
        assert!(!all[0].s.mind.on && all[1].s.mind.visit.is_none());
        assert_eq!(names(&all[1]), ["Zelt", "Grill"]);
        assert_eq!(names(&all[0]), ["Zelt", "Grill"]);
        assert_eq!(all[0].s.mind.visit.as_ref().unwrap().by, By::OpenCode);
        // Ben ends it, and Mia can start it again.
        all[1].s.mind.begin(false);
        until(&mut all, "end", |a| a[0].s.mind.visit.is_none());
        assert_eq!(
            in_menu(&all[0].s),
            ("Think along with Claude Code".into(), true)
        );
    }

    #[test]
    fn whoever_is_called_hears_what_is_there_and_that_somebody_waits() {
        let mut d = Desk::new(&[By::Claude]);
        let small = Small {
            lines: &[],
            words: "Sommerfest",
            corner: [300.0, 300.0],
            side: 0.0,
            wrap: 300.0,
            right: false,
            letters: 18.0,
        };
        d.b.put_pieces(&[small], FIELD, [0, 0, 0, 255], &mut d.r)
            .unwrap();
        d.b.settle(Instant::now(), &mut d.r).unwrap();
        let words = called_words(&d.b, &mut d.r);
        assert!(words.contains("has called you") && words.contains("Sommerfest"));
        // Only once: what comes by itself later may be nothing.
        join(&mut d.s, &d.b, By::Claude);
        assert!(d.s.mind.called && d.s.mind.at_once && d.s.mind.wanted);
        begin_to_think(&mut d.s, &d.b, &mut d.r, By::Claude, Instant::now());
        assert!(!d.s.mind.called);
        // What they have asked for waits for them, and what comes by itself goes by itself.
        let old = Instant::now().checked_sub(STAYS * 2).unwrap();
        for wanted in [true, false] {
            let t = Thought {
                question: "Und bei Regen?".into(),
                at: [100.0, 100.0],
                drawing: Vec::new(),
            };
            show(&mut d.s, t, wanted, &d.b, &mut d.r, WINDOW);
            d.s.mind.shown.as_mut().unwrap().since = old;
            follow(&mut d.s, &d.b, &d.r, Instant::now());
            assert_eq!(d.s.mind.shown.is_some(), wanted);
        }
        // On empty paper there is nothing to list.
        let mut d = Desk::new(&[By::Claude]);
        assert!(!called_words(&d.b, &mut d.r).contains("canvas"));
    }

    #[test]
    fn the_model_is_known_until_another_program_is_chosen() {
        let mut m = Mind {
            who: Who::This(By::OpenCode),
            how: Some(How {
                model: "Opus".into(),
                effort: "low".into(),
            }),
            ..Mind::default()
        };
        m.begin(true);
        assert!(m.how.is_some());
        // What is known of somebody else says nothing about the one here.
        m.visit = Some(Visit {
            number: 1,
            name: "Mia".into(),
            by: By::Claude,
            told: Vec::new(),
            wants: false,
            given: false,
            hidden: String::new(),
        });
        m.begin(false);
        assert!(m.how.is_none());
    }

    #[test]
    fn the_card_opens_beside_what_is_meant() {
        let shelf = Some([14.0, 200.0, SHELF, 300.0]);
        let inside = |[x, y]: [f32; 2]| {
            assert!(x >= 0.0 && x + TELL[0] <= WINDOW[0], "{x}");
            assert!(y >= STRIP && y + TELL[1] <= WINDOW[1] - BELOW, "{y}");
        };
        let [x, _] = tell_at(None, shelf, WINDOW);
        assert_eq!(x, 14.0 + SHELF + 8.0);
        for i in 0..=20 {
            for j in 0..=20 {
                let p = [WINDOW[0] * i as f32 / 20.0, WINDOW[1] * j as f32 / 20.0];
                let card = tell_at(Some(grip(p)), shelf, WINDOW);
                inside(card);
                assert!(
                    !holds([card[0], card[1], TELL[0], TELL[1]], p),
                    "{p:?} {card:?}"
                );
            }
        }
    }

    #[test]
    fn the_pointer_is_dragged_out_of_the_shelf() {
        let mut s = Shared {
            by_hand: true,
            ..Shared::default()
        };
        s.pad.window = WINDOW.map(f64::from);
        (s.mind.on, s.mind.shelf) = (true, true);
        let find = |s: &Shared, what: Does| {
            let all = s.mind.areas(WINDOW, false);
            let ([x, y, w, h], _) = *all.iter().find(|a| a.1 == what).unwrap();
            [x + w / 2.0, y + h / 2.0].map(f64::from)
        };
        let show = |s: &mut Shared| {
            let all = s.mind.areas(WINDOW, false);
            s.controls.along = all.into_iter().map(|a| a.0).collect();
        };
        show(&mut s);
        let button = find(&s, Does::Tell);
        // Only pressed, the button does it.
        point(&mut s, Input::Move(button));
        assert!(point(&mut s, Input::Primary(true)));
        assert!(point(&mut s, Input::Primary(false)));
        assert!(s.mind.tell.is_none() && opens(&mut s).is_none());
        s.mind.draft = "Sortier".into();
        point(&mut s, Input::Primary(true));
        point(&mut s, Input::Move([700.0, 300.0]));
        assert!(s.mind.pull.is_some_and(|p| p.is_far()));
        point(&mut s, Input::Primary(false));
        assert_eq!(s.mind.aims, Some([700.0, 300.0]));
        assert_eq!(opens(&mut s).as_deref(), Some("Sortier"));
        assert!(opens(&mut s).is_none() && s.controls.naming == Some(Naming::Tell));
        // From there it goes on to somewhere else, and the card stays where it is.
        let card = s.mind.tell.as_ref().unwrap().card;
        show(&mut s);
        point(&mut s, Input::Move([700.0, 300.0]));
        point(&mut s, Input::Primary(true));
        point(&mut s, Input::Move([500.0, 200.0]));
        point(&mut s, Input::Primary(false));
        assert_eq!(s.mind.aims, Some([500.0, 200.0]));
        assert!(s.mind.tell.as_ref().unwrap().card == card && opens(&mut s).is_none());
        // Left without sending, what is in it waits. Escape throws it away.
        left(&mut s, "Sortier alles");
        assert!(s.mind.tell.is_none() && s.mind.draft == "Sortier alles");
        s.mind.tell = Some(Tell {
            card,
            aim: None,
            at: None,
        });
        gives_up(&mut s);
        left(&mut s, "Sortier alles");
        assert!(s.mind.tell.is_none() && s.mind.draft.is_empty());
    }

    #[test]
    fn what_is_there_is_told_in_the_pixels_of_the_picture() {
        assert_eq!(listed(&[], &[], 1.0), "There is nothing on the canvas.");
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 20);
        r.init(200, 100).unwrap();
        let mut b = Board::new(crate::HOME);
        (b.size, b.scale) = ([800.0, 600.0], 1.0);
        let small = Small {
            lines: &[],
            words: "Garten",
            corner: [100.0, 200.0],
            side: 0.0,
            wrap: 300.0,
            right: false,
            letters: 20.0,
        };
        b.put_pieces(&[small], FIELD, pink(), &mut r).unwrap();
        let all = listed(&b.things_in_view(&mut r).unwrap(), &[], 0.5);
        assert!(all.contains("\n1: words “Garten” at 5"), "{all}");
        // What one sees of them is told as well.
        let mut bent = b.things_in_view(&mut r).unwrap();
        bent[0].looks = denkink_core::board::Looks {
            form: Some("line"),
            colored: vec![("Gar".into(), [255, 0, 16])],
        };
        let all = listed(&bent, &[], 0.5);
        let says = "\n1: words “Garten” along a line that is not drawn, “Gar” in #ff0010 at 5";
        assert!(all.contains(says), "{all}");
        bent[0].along = Some(denkink_core::board::Led {
            thing: 2,
            part: Some(0),
            changed: false,
        });
        let mut line = bent[0].clone();
        (line.what, line.newest, line.written) = ("line", true, false);
        (line.words, line.looks) = (String::new(), Default::default());
        bent.push(line);
        let all = listed(&bent, &[], 0.5);
        assert!(all.contains("“Garten” along 3.1, “Gar”"), "{all}");
        assert!(all.contains("\n2: line, drawn last at 5"), "{all}");
        // Somewhere on it, or close to it, it is meant.
        let things = b.things_in_view(&mut r).unwrap();
        let [x, y, right, foot] = things[0].area;
        let middle = [(x + right) / 2.0, (y + foot) / 2.0];
        assert_eq!(meant(&things, middle, 24.0), Some(0));
        assert_eq!(meant(&things, [right + 20.0, foot], 24.0), Some(0));
        assert_eq!(meant(&things, [right + 60.0, foot], 24.0), None);
        // Arrows say where they lead, and are meant only close to their line.
        let mut all = things.clone();
        let mut arrow = things[0].clone();
        (arrow.words, arrow.written) = ("dann".into(), false);
        arrow.area = [400.0, 0.0, 600.0, 200.0];
        arrow.link = Some(denkink_core::board::Link {
            ends: [Some(0), None],
            way: (0..=20)
                .map(|i| [400.0 + 10.0 * f64::from(i), 10.0 * f64::from(i)])
                .collect(),
        });
        arrow.parts = vec![things[0].clone()];
        all.push(arrow);
        let told = listed(&all, &[[0.0, 0.0, 10.0, 20.0]], 0.5);
        let arrow = "\n2: arrow from 1 to something without a number with “dann” at 200,0,100,100";
        assert!(told.contains(arrow), "{told}");
        assert!(
            told.contains(". Its parts: 2.1 words “Garten” at "),
            "{told}"
        );
        assert!(told.ends_with("no number: what is at 0,0,5,10"), "{told}");
        assert_eq!(meant(&all, [500.0, 105.0], 24.0), Some(1));
        assert_eq!(meant(&all, [590.0, 10.0], 24.0), None);
    }

    #[test]
    fn a_part_of_a_drawing_has_a_part_of_its_length() {
        let d: Drawing = vec![
            vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
            vec![[50.0, 50.0], [70.0, 50.0]],
        ];
        assert_eq!(part(&d, [0.0, 1.0]), d);
        assert!(part(&d, [0.0, 0.0]).is_empty() && part(&d, [0.4, 0.4]).is_empty());
        assert_eq!(part(&d, [0.0, 0.5]), d[..1].to_vec());
        assert_eq!(
            part(&d, [0.125, 0.75]),
            [
                vec![[5.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
                vec![[50.0, 50.0], [60.0, 50.0]]
            ]
        );
        assert!(part(&Vec::new(), [0.0, 0.5]).is_empty());
    }

    #[test]
    fn it_only_moves_while_something_happens() {
        let mut m = Mind::default();
        m.begin(true);
        assert!(!m.moves());
        // The dots go on without the window being built again.
        m.busy = [true; 3];
        assert!(!m.moves());
        m.busy = [false; 3];
        m.take_in(vec![block("a"), block("b")]);
        assert!(m.moves() && m.share(0) < 0.5 && m.share(1) <= m.share(0));
        assert_eq!(m.share(2), 1.0);
        m.new.1 = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        assert!(!m.moves() && m.share(0) == 1.0);
    }

    #[test]
    fn what_comes_sooner_wakes_the_window_sooner() {
        let s = Shared::default();
        wake_in(&s, Duration::from_secs(30));
        wake_in(&s, Duration::from_millis(20));
        // Another one that comes later changes nothing.
        wake_in(&s, Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(200));
        assert!(s.due.load(Ordering::Relaxed));
        assert!(s.mind.waking.lock().unwrap().is_none());
    }

    #[test]
    fn new_blocks_come_first_and_old_ones_leave() {
        let mut m = Mind::default();
        m.take_in(vec![block("a"), block("b")]);
        m.take_in(vec![block("b"), block("c")]);
        let names = |m: &Mind| m.blocks.iter().map(|b| b.name.clone()).collect::<String>();
        assert_eq!(names(&m), "cab");
        // Asked for by its name, it is drawn anew and comes first.
        m.drawn = Some("b".into());
        m.take_in(vec![block("b")]);
        assert_eq!((names(&m), m.new.0.len()), ("bca".into(), 1));
        // What comes by itself takes only the places that are free.
        m.take_in("defghi".chars().map(|c| block(&c.to_string())).collect());
        assert_eq!((names(&m), m.blocks.len()), ("defghbca".into(), BLOCKS));
        m.take_in(vec![block("x")]);
        assert_eq!(names(&m), "defghbca");
        // What was wished for comes in any case.
        m.drawn = Some("x".into());
        m.take_in(vec![block("x")]);
        assert_eq!(names(&m), "xdefghbc");
    }

    #[test]
    fn another_block_comes_in_the_place_of_one_that_is_not_wanted() {
        let mut m = Mind::default();
        m.begin(true);
        m.take_in("abcd".chars().map(|c| block(&c.to_string())).collect());
        let names = |m: &Mind| m.blocks.iter().map(|b| b.name.clone()).collect::<String>();
        let asked = |m: &mut Mind| m.leaving.iter_mut().for_each(|l| l.asked = true);
        m.refuse(1);
        m.refuse(1);
        m.refuse(3);
        assert_eq!((m.leaving.len(), names(&m)), (2, "abcd".into()));
        assert!(m.leaves(1) && m.leaves(3) && !m.leaves(0));
        assert_eq!(m.wanted_blocks().count(), 2);
        let words = m.known_words();
        assert!(words.contains("others: a, c.") && words.contains("name: b, d."));
        asked(&mut m);
        // One more is pressed before they are there. What was not wanted does not come back.
        m.refuse(0);
        assert!(!m.take_in(["B", "x", "d", "y", "z"].map(block).to_vec()));
        assert_eq!(names(&m), "axcy");
        assert!(m.leaves(0) && m.leaving.len() == 1);
        assert!(m.share(1) < 0.5 && m.share(3) <= m.share(1) && m.share(2) == 1.0);
        // If nothing comes, its place goes.
        asked(&mut m);
        assert!(m.take_in(vec![block("a")]));
        assert_eq!((names(&m), m.leaving.len()), ("xcy".into(), 0));
        // One that goes cannot be taken any more, and the cross of the others lies on them.
        m.shelf = true;
        m.refuse(0);
        let all = m.areas(WINDOW, false);
        let find = |d: Does| all.iter().position(|a| a.1 == d);
        assert!(find(Does::Block(0)).is_none() && find(Does::Other(0)).is_none());
        let (cross, whole) = (find(Does::Other(1)).unwrap(), find(Does::Block(1)).unwrap());
        let ([x, y, w, h], r) = (all[cross].0, all[whole].0);
        assert!(cross < whole && holds(r, [x, y]) && holds(r, [x + w, y + h]));
    }

    #[test]
    fn everything_lies_in_the_window_and_nothing_on_the_bar() {
        let mut m = Mind {
            shelf: true,
            ..Mind::default()
        };
        m.found = By::ALL.to_vec();
        for n in 0..=BLOCKS {
            m.blocks = (0..n).map(|i| block(&i.to_string())).collect();
            for window in [WINDOW, [700.0, 480.0], [1920.0, 1200.0]] {
                for blank in [None, Some(false), Some(true)] {
                    m.blank = blank.is_some();
                    m.writes = (blank == Some(true)).then(Instant::now);
                    let areas = m.areas(window, true);
                    for ([x, y, w, h], does) in &areas {
                        assert!(*x >= 0.0 && x + w <= window[0], "{does:?} {window:?}");
                        assert!(
                            *y >= STRIP && y + h <= window[1] - BELOW + 14.0,
                            "{does:?} {window:?}"
                        );
                    }
                }
            }
        }
        m.blank = false;
        let blocks = |window| {
            let areas = m.areas(window, false);
            areas
                .iter()
                .filter(|a| matches!(a.1, Does::Block(_)))
                .count()
        };
        assert_eq!(blocks(WINDOW), BLOCKS);
        // In a low window there are fewer.
        assert!((1..BLOCKS).contains(&blocks([700.0, 480.0])));
        assert!(m.areas([700.0, 200.0], false).is_empty());
    }

    #[test]
    fn the_plan_is_kept_however_the_field_is_left() {
        let mut s = Shared::default();
        (s.mind.on, s.mind.blank) = (true, true);
        assert!(!asks(&s));
        s.mind.writes = Some(Instant::now());
        assert!(asks(&s));
        // The button lies on the card and is found before it.
        let areas = s.mind.areas(WINDOW, false);
        let ([x, y, w, h], does) = areas[0];
        assert_eq!(does, Does::Write);
        assert!(holds(areas[1].0, [x, y]) && holds(areas[1].0, [x + w, y + h]));
        plan(&mut s, "   ");
        assert!(!asks(&s) && s.mind.planned.is_none());
        s.mind.writes = Some(Instant::now());
        plan(&mut s, " Gartenfest mit 20 Leuten ");
        assert_eq!(
            s.mind.planned.take().as_deref(),
            Some("Gartenfest mit 20 Leuten")
        );
        // Escape gives it up.
        s.mind.writes = Some(Instant::now());
        gives_up(&mut s);
        plan(&mut s, "Gartenfest");
        assert!(s.mind.planned.is_none());
        // One has begun to draw instead of ending it.
        (s.mind.writes, s.mind.blank) = (Some(Instant::now()), false);
        plan(&mut s, "Gartenfest");
        assert!(s.mind.planned.take().is_some());
        // Another drawing is there now.
        (s.mind.writes, s.mind.on) = (Some(Instant::now()), false);
        plan(&mut s, "Gartenfest");
        assert!(s.mind.planned.is_none());
    }

    #[test]
    fn nothing_begins_before_one_has_chosen() {
        let begins = |who, found: &[By]| {
            let mut m = Mind::default();
            (m.on, m.blank, m.who, m.found) = (true, true, who, found.to_vec());
            m.areas(WINDOW, false).iter().any(|a| a.1 == Does::Begin)
        };
        let both = [By::Claude, By::OpenCode];
        assert!(!begins(Who::Unsaid, &both));
        assert!(begins(Who::This(By::OpenCode), &both) && begins(Who::Nobody, &both));
        assert!(begins(Who::Unsaid, &both[..1]));
        // Without any of them the app is as it was before there was all this.
        for who in [Who::Unsaid, Who::Nobody, Who::This(By::Claude)] {
            let mut m = Mind::default();
            (m.on, m.blank, m.who) = (true, true, who);
            assert!(m.areas(WINDOW, false).is_empty());
            assert!(chooses(&m, WINDOW, Skin { dark: 0.0 }).is_empty());
        }
    }

    #[test]
    fn the_question_is_written_letter_by_letter() {
        let (all, [wide, high]) = letters(QUESTION);
        assert!(all.len() >= QUESTION.len() - 3 && wide > 5.0);
        for [x, y] in all.iter().flatten() {
            assert!(
                (-0.1..=wide + 0.1).contains(x) && (-0.1..=high + 0.1).contains(y),
                "{x} {y}"
            );
        }
        let half = part(&all, [0.0, 0.5]);
        assert!(half.len() < all.len() && !half.is_empty());
        let right = |d: &Drawing| d.iter().flatten().map(|p| p[0]).fold(0.0, f64::max);
        assert!(right(&half) < wide * 0.7);
    }

    #[test]
    fn it_does_nothing_if_nobody_wants_it() {
        let mut s = Shared::default();
        assert!(!go(&mut s, Input::Primary(true), [50.0, 400.0]));
        assert!(view(&s, &TextEdit::default(), WINDOW, Skin { dark: 0.0 }).is_empty());
        // Neither for a drawing that was there before.
        s.mind.shelf = true;
        s.mind.blocks = vec![block("a")];
        assert!(!go(&mut s, Input::Primary(true), [50.0, 400.0]));
        assert!(view(&s, &TextEdit::default(), WINDOW, Skin { dark: 0.0 }).is_empty());
        assert!(s.mind.hand.is_none() && s.mind.taken.is_empty());
    }

    #[test]
    fn a_block_is_pressed_or_dragged_to_its_place() {
        let mut s = Shared::default();
        s.pad.window = WINDOW.map(f64::from);
        (s.mind.on, s.mind.shelf) = (true, true);
        s.mind.blocks = vec![block("a"), block("b")];
        let areas = s.mind.areas(WINDOW, false);
        s.controls.along = areas.iter().map(|a| a.0).collect();
        let [x, y, w, h] = areas.iter().find(|a| a.1 == Does::Block(1)).unwrap().0;
        let on = [x + w / 2.0, y + h / 2.0];
        assert!(go(&mut s, Input::Primary(true), on));
        assert!(go(&mut s, Input::Primary(false), on));
        assert!(s.mind.taken[0].at.is_none());
        // Its name comes along.
        assert_eq!(s.mind.taken[0].words, "b");
        assert!(go(&mut s, Input::Primary(true), on));
        assert!(point(&mut s, Input::Move([600.0, 300.0])));
        assert!(s.mind.hand.is_some());
        assert!(go(&mut s, Input::Primary(false), [600.0, 300.0]));
        assert_eq!(s.mind.taken[1].at, Some([600.0, 300.0]));
        assert!(s.mind.hand.is_none());
        // Beside the shelf the pointer only draws.
        assert!(!go(&mut s, Input::Primary(true), [600.0, 300.0]));
        assert_eq!(s.mind.taken.len(), 2);
    }
}
