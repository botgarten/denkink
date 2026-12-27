//! Somebody who thinks along from the first lines on: the question on empty paper, one thought beside the drawing once the
//! hand rests, and small drawings at the edge to copy.
//!
//! All of it is only shown over the canvas. Nothing becomes a part of the drawing before the person takes it, and then it
//! is like everything else there. It is only for a drawing that was begun here, while nobody else is in it, and only if
//! the person has not switched it off. Otherwise nothing in here does anything.

use crate::controls::{Naming, Open, Rect, STRIP};
use crate::seats::pen;
use crate::skin::Skin;
use crate::{Shared, State, icons, say, show_again};
use backend_capsule::TileRenderer;
use denkink_core::board::{Beside, Board};
use denkink_core::crew::along::{Along, BLOCKS, Block, Drawing, FIELD, News, Task, Thought};
use denkink_core::file;
use denkink_core::input::Input;
use denkink_core::settings::By;
use denkink_core::soft::ease;
use rune::tok::type_;
use rune::{
    Color, Cursor, El, TextEdit, Transition, Tx, VectorScene, VectorShape, VectorStroke,
    canvas_vector, col, el, icon, row, text, text_input,
};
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
/// A thought that nobody takes goes after that.
const STAYS: Duration = Duration::from_secs(40);
/// The longer side of the picture that is looked at, px.
const PICTURE: f64 = 1000.0;

/// Points. Of a thought, and of the drawing in it.
const THOUGHT: [f32; 2] = [306.0, 84.0];
const SKETCH: f32 = 72.0;
/// Of the shelf at the left edge, and of one block on it.
const SHELF: f32 = 88.0;
const CELL: f32 = 60.0;
const HEAD: f32 = 26.0;
const FOOT: f32 = 34.0;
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
    Keep,
    Close,
    /// Takes this block into the hand.
    Block(usize),
    /// Closes the shelf, and nobody thinks along in this drawing any more.
    End,
    /// Asks for another thought.
    More,
    /// Opens the field for a block that one wants.
    Wish,
    /// In the field itself.
    Field,
}

struct Shown {
    thought: Thought,
    spot: Beside,
    since: Instant,
    /// Where it is now, points. None: it cannot be seen.
    area: Option<Rect>,
    /// It lies on something, because there was no room.
    over: bool,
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
    /// The shelf has something, or will have.
    shelf: bool,
    /// A block in the hand, and where that is.
    hand: Option<(usize, [f32; 2])>,
    taken: Vec<Taken>,
    wish: Option<String>,
    /// What is being drawn because the person wants it.
    drawn: Option<String>,
    /// Another thought is wanted, now, and whether somebody thinks about that already.
    more: bool,
    wanted: bool,
    /// So many thoughts in a row were not wanted.
    unheard: u32,
    /// So many blocks are new, since then.
    new: (usize, Instant),
    /// Somebody thinks, or draws blocks, and since when one of them does.
    busy: [bool; 2],
    began: Instant,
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
            shelf: false,
            hand: None,
            taken: Vec::new(),
            wish: None,
            drawn: None,
            more: false,
            wanted: false,
            unheard: 0,
            new: (0, Instant::now()),
            busy: [false; 2],
            began: Instant::now(),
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
            ..Self::default()
        };
    }

    /// How long until somebody may be asked. None: not before something else has changed.
    fn waits(&self, now: Instant) -> Option<Duration> {
        let enough = self.asked >= MOST || self.unheard >= UNHEARD;
        if self.shown.is_some() || enough || self.little == Some(self.changes) {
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

    fn take_in(&mut self, new: Vec<Block>) {
        if self.drawn.take().is_some() {
            // It was asked for, so it is a new one also if there is one with this name.
            self.blocks.retain(|k| new.iter().all(|b| b.name != k.name));
        }
        let known = |b: &Block| self.blocks.iter().any(|k| k.name == b.name);
        let mut all: Vec<Block> = new.into_iter().filter(|b| !known(b)).collect();
        self.new = (all.len(), Instant::now());
        all.append(&mut self.blocks);
        all.truncate(BLOCKS);
        self.blocks = all;
        // It may be another one there now.
        self.hand = None;
    }

    /// The shelf, if there is one.
    fn shelf_area(&self, window: [f32; 2]) -> Option<Rect> {
        if !self.shelf || self.blank {
            return None;
        }
        let most = window[1] - STRIP - BELOW - 2.0 * EDGE - HEAD - FOOT;
        let count = self.shown_blocks(most).max(1) as f32;
        let h = HEAD + count * CELL + FOOT;
        let y = STRIP + (window[1] - STRIP - BELOW - h) / 2.0;
        (most >= CELL).then_some([EDGE, y.round(), SHELF, h])
    }

    fn shown_blocks(&self, high: f32) -> usize {
        self.blocks.len().min((high / CELL).max(0.0) as usize)
    }

    /// Everything that can be pressed, and what that does.
    fn areas(&self, window: [f32; 2], wishes: bool) -> Vec<(Rect, Does)> {
        let mut all = Vec::new();
        if self.blank {
            let choices = self.choices();
            let choices = choices.into_iter().map(Does::Choose);
            return places(window, choices.len())
                .into_iter()
                .zip(choices)
                .collect();
        }
        if let Some([x, y, w, _]) = self.shown.as_ref().and_then(|s| s.area) {
            all.push(([x + w - 30.0, y + 6.0, 24.0, 24.0], Does::Close));
            all.push(([x + w - 30.0, y + 36.0, 24.0, 24.0], Does::Keep));
        }
        if let Some([x, y, w, h]) = self.shelf_area(window) {
            all.push(([x + w - 26.0, y + 2.0, 22.0, 22.0], Does::End));
            let count = self.shown_blocks(h - HEAD - FOOT);
            for i in 0..count {
                let y = y + HEAD + i as f32 * CELL;
                all.push(([x + 4.0, y, w - 8.0, CELL], Does::Block(i)));
            }
            let foot = y + h - FOOT;
            let half = (w - 8.0) / 2.0;
            all.push(([x + 4.0, foot + 2.0, half, FOOT - 6.0], Does::More));
            all.push(([x + 4.0 + half, foot + 2.0, half, FOOT - 6.0], Does::Wish));
            if wishes {
                all.push(([x + w + 8.0, foot - 6.0, 236.0, 44.0], Does::Field));
            }
        }
        all
    }

    /// How much of the block at this place is drawn.
    fn share(&self, i: usize) -> f64 {
        if self.calm || i >= self.new.0 {
            return 1.0;
        }
        let since = self.new.1.elapsed().as_secs_f64();
        ((since - i as f64 * AFTER) / DRAWS).clamp(0.0, 1.0)
    }

    /// Something looks different in a moment, although nobody does anything.
    fn moves(&self) -> bool {
        if self.calm {
            return false;
        }
        let long = DRAWS + self.new.0 as f64 * AFTER;
        self.busy.contains(&true)
            || self.new.0 > 0 && self.new.1.elapsed().as_secs_f64() < long + 0.1
            || self
                .shown
                .as_ref()
                .is_some_and(|t| t.since.elapsed().as_secs_f64() < DRAWS + 0.1)
    }

    /// The person did not want the thought.
    fn unwanted(&mut self, by: u32) {
        self.shown = None;
        self.unheard += by;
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

/// Where the question on empty paper begins: below the name, and above the bar. None: there is no room.
fn asks_at(window: [f32; 2]) -> Option<f32> {
    let y = (window[1] / 2.0 + 112.0).min(window[1] - BELOW - 128.0);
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
    let one = |i: usize| [left + i as f32 * SIZE[0], y + 62.0, SIZE[0], SIZE[1]];
    (0..count).map(one).collect()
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
        if blank {
            s.mind.changes = b.changes;
            s.mind.begin(true);
        }
        s.new_view = true;
    }
    // Others are not asked whether they want that, so it is not done where they are. And with a table there are agents.
    let others = s.session.is_some() || b.shared.is_some() || b.table.is_some();
    if s.mind.on && (!alone || others) {
        s.mind.begin(false);
        s.new_view = true;
    }
    if s.mind.on && !blank {
        go_on(s, b, r, window);
    }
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
                s.mind.wanted = false;
                show(s, t, b, r, window);
            }
            News::Blocks(all) => {
                s.mind.take_in(all);
            }
            News::Silent(Task::Blocks) => {
                // The shelf stays: something else can be asked for there.
                if let Some(what) = s.mind.drawn.take() {
                    say(s, format!("There is no drawing of “{what}”."));
                }
            }
            News::Silent(Task::Thought) => {
                if std::mem::take(&mut s.mind.wanted) {
                    say(s, "Nothing else comes to mind.".into());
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
    if let Some(wish) = s.mind.wish.take() {
        let words = format!("{} Only this one, and only one line: {wish}", begin_words());
        s.mind.drawn = Some(wish);
        ask(s, b, r, by, Task::Blocks, words);
    }
    if std::mem::take(&mut s.mind.more) && !s.mind.wanted {
        (s.mind.wanted, s.mind.unheard, s.mind.shown) = (true, 0, None);
        let words = thought_words(&s.mind.said);
        ask(s, b, r, by, Task::Thought, words);
    }
    let busy = [Task::Thought, Task::Blocks];
    let busy = busy.map(|t| s.mind.all.as_ref().is_some_and(|a| a.is_busy(t)));
    if busy != s.mind.busy {
        if !s.mind.busy.contains(&true) {
            s.mind.began = now;
        }
        s.mind.busy = busy;
        s.new_view = true;
    }
    if s.mind.moves() && !b.pressed() {
        s.new_view = true;
        wake_in(s, BEAT);
    }
    let free = !b.pressed() && !b.look.typing && !b.moving();
    if let Some(left) = s.mind.waits(now).filter(|_| free) {
        if !left.is_zero() {
            wake_in(s, left);
        } else {
            let (lines, written) = b.begun(r);
            if lines < LINES && !written {
                s.mind.little = Some(b.changes);
            } else {
                begin_to_think(s, b, r, by, now);
            }
        }
    }
}

/// What the person reads best, as in `de-DE`.
#[cfg(target_os = "macos")]
fn language() -> Option<String> {
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    // SAFETY: as in NSLocale.h, NSArray.h and NSString.h. The letters are copied while the string is there.
    unsafe {
        let all: Retained<AnyObject> = msg_send![class!(NSLocale), preferredLanguages];
        let first: Option<Retained<AnyObject>> = msg_send![&all, firstObject];
        let first = first?;
        let letters: *const std::ffi::c_char = msg_send![&first, UTF8String];
        let letters = (!letters.is_null()).then(|| std::ffi::CStr::from_ptr(letters));
        Some(letters?.to_string_lossy().into_owned())
    }
}

#[cfg(not(target_os = "macos"))]
fn language() -> Option<String> {
    None
}

fn begin_words() -> String {
    // Nothing else can be in there, because it goes to a model.
    let fits =
        |l: &String| l.len() <= 20 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let language = language().filter(fits).unwrap_or_else(|| "en".into());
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

fn begin_to_think(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By, now: Instant) {
    let m = &mut s.mind;
    (m.asked_at, m.last) = (b.changes, Some(now));
    m.asked += 1;
    let words = thought_words(&m.said);
    ask(s, b, r, by, Task::Thought, words);
    let mut words = begin_words();
    if !s.mind.blocks.is_empty() {
        let names: Vec<&str> = s.mind.blocks.iter().map(|b| &*b.name).collect();
        let _ = write!(
            words,
            " These are ready already, so give others: {}",
            names.join(", ")
        );
    }
    ask(s, b, r, by, Task::Blocks, words);
}

fn ask(s: &mut Shared, b: &Board, r: &mut TileRenderer, by: By, task: Task, words: String) {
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

/// Finds a place for what somebody has said.
fn show(s: &mut Shared, t: Thought, b: &Board, r: &mut TileRenderer, window: [f32; 2]) {
    let size = THOUGHT.map(|v| f64::from(v) * b.scale);
    // What it is about is beside the place that it names, not below it.
    let wanted = [0, 1].map(|i| (t.at[i] / s.mind.picture[i]).clamp(0.0, 1.0) * b.size[i]);
    let wanted = [wanted[0] - size[0] * 0.15, wanted[1] - size[1] / 2.0];
    let [w, h] = window;
    let mut taken = vec![[0.0, 0.0, w, STRIP + 4.0], [0.0, h - BELOW, w, h]];
    // The buttons for others, and the shelf.
    taken.push([w - 170.0, 0.0, w, 84.0]);
    taken.push([0.0, 0.0, EDGE + SHELF + 6.0, h]);
    let taken: Vec<[f64; 4]> = taken
        .into_iter()
        .map(|t| t.map(|v| f64::from(v) * b.scale))
        .collect();
    let room = b.room_beside(wanted, size, &taken, r);
    let below = [
        (b.size[0] - size[0]) / 2.0,
        b.size[1] - f64::from(BELOW) * b.scale - size[1],
    ];
    s.mind.said.push(t.question.clone());
    s.mind.shown = Some(Shown {
        spot: b.beside(room.unwrap_or(below), r),
        thought: t,
        since: Instant::now(),
        area: None,
        over: room.is_none(),
    });
}

/// The thought goes along with the canvas, and away after a while.
fn follow(s: &mut Shared, b: &Board, r: &TileRenderer, now: Instant) {
    let Some(t) = &mut s.mind.shown else { return };
    let left = STAYS.saturating_sub(now.saturating_duration_since(t.since));
    let (px, large) = b.look_beside(&t.spot, r);
    let [x, y] = px.map(|v| (v / b.scale) as f32);
    let window = b.size.map(|v| (v / b.scale) as f32);
    let seen = (0.35..=3.0).contains(&large)
        && x > -THOUGHT[0]
        && y > -THOUGHT[1]
        && x < window[0]
        && y < window[1];
    let area = seen.then_some([x, y, THOUGHT[0], THOUGHT[1]]);
    if area != t.area {
        t.area = area;
        s.new_view = true;
    }
    if left.is_zero() {
        s.mind.unwanted(1);
        s.new_view = true;
    } else {
        wake_in(s, left);
    }
}

/// Sees the pointer before the controls do, and leaves it to them. In points. True if something looks different after
/// that.
pub fn point(s: &mut Shared, e: Input) -> bool {
    if let Input::Move(p) = e {
        s.mind.at = p.map(|v| v as f32);
    }
    let at = s.mind.at;
    if !s.mind.on || s.mind.blank {
        return false;
    }
    let window = s.pad.window.map(|v| v as f32);
    let shelf = s.mind.shelf_area(window);
    let on_shelf = shelf.is_some_and(|r| holds(r, at));
    let was = s.mind.aside;
    // Whoever draws there wants to see what they draw.
    s.mind.aside = s.pressed && s.mind.hand.is_none() && (was || on_shelf);
    match e {
        Input::Primary(true) if !s.controls.hidden => {
            let on = s.controls.along.iter().any(|r| holds(*r, at));
            let areas = s.mind.areas(window, false);
            let does = areas.iter().find(|a| on && holds(a.0, at)).map(|a| a.1);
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
        }
        Input::Primary(false) => {
            if let Some((i, _)) = s.mind.hand.take()
                && let Some(b) = s.mind.blocks.get(i)
            {
                let drawing = b.drawing.clone();
                s.mind.taken.push(Taken {
                    drawing,
                    words: String::new(),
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
    if does == Does::Wish {
        crate::begin_naming(state, Naming::Block, "", tx);
        return show_again(&mut state.0.borrow_mut());
    }
    let s = &mut *state.0.borrow_mut();
    match does {
        Does::Choose(who) => {
            s.mind.who = who;
            if let Some(store) = &s.store
                && let Err(e) = file::write(&store.folder().join(FILE), who.word().as_bytes())
            {
                eprintln!("could not save who thinks along: {e:#}");
            }
        }
        Does::Keep => {
            if let Some(t) = s.mind.shown.take() {
                // It was of use, so there may be more of that.
                (s.mind.asked, s.mind.unheard) = (0, 0);
                let half = [SKETCH / 2.0 + 4.0, THOUGHT[1] / 2.0];
                s.mind.taken.push(Taken {
                    at: t.area.map(|a| [a[0] + half[0], a[1] + half[1]]),
                    drawing: t.thought.drawing,
                    words: t.thought.question,
                });
            }
        }
        Does::Close => s.mind.unwanted(UNHEARD),
        Does::More => s.mind.more = true,
        Does::End => s.mind.begin(false),
        Does::Block(_) | Does::Wish | Does::Field => {}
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

/// What lies between these two parts of the whole length, which go from 0 to 1.
fn part(d: &Drawing, [from, to]: [f64; 2]) -> Drawing {
    if from <= 0.0 && to >= 1.0 {
        return d.clone();
    }
    let far = |w: &[[f64; 2]]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let all: f64 = d.iter().flat_map(|l| l.windows(2)).map(far).sum();
    let (from, to) = (from * all, to * all);
    let mut at = 0.0;
    let mut out = Vec::new();
    for l in d {
        let mut line: Vec<[f64; 2]> = Vec::new();
        for w in l.windows(2) {
            let long = far(w);
            let (a, b) = ((from - at).max(0.0), (to - at).min(long));
            at += long;
            if a < b {
                let on = |v: f64| [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * v / long);
                if line.is_empty() {
                    line.push(on(a));
                }
                line.push(on(b));
            }
        }
        if line.len() > 1 {
            out.push(line);
        }
    }
    out
}

/// A line that goes on scribbling, for as long as somebody draws. `t`: seconds.
fn scribble(t: f64, size: [f32; 2], color: Color, calm: bool) -> El {
    const TURN: f64 = 1.3;
    let turns = 5.0;
    let line = (0..=60).map(|i| {
        let x = f64::from(i) / 60.0;
        let y = (x * turns * std::f64::consts::TAU).sin() * (0.55 + 0.45 * (x * 7.0).sin());
        [6.0 + x * 88.0, 50.0 + y * 13.0]
    });
    let t = (t / TURN).fract() * 2.0;
    let shown = if calm {
        [0.0, 1.0]
    } else {
        [ease(t - 1.0), ease(t)]
    };
    sketch(&part(&vec![line.collect()], shown), size, color, 1.8)
}

/// One after the other is lit while somebody thinks.
fn dots(t: f64, color: Color, calm: bool) -> El {
    let lit = |i: usize| {
        let far = (t * 2.2 - i as f64 * 0.33).rem_euclid(1.0);
        if calm { 1.0 } else { 1.0 - far * 0.75 }
    };
    row().gap(3.0).items_center().children((0..3).map(|i| {
        el().size(5.0, 5.0)
            .radius(2.5)
            .fill(color)
            .opacity(lit(i) as f32)
    }))
}

fn sketch(d: &Drawing, size: [f32; 2], color: Color, width: f32) -> El {
    let side = size[0].min(size[1]);
    let by = f64::from(side) / FIELD;
    let mut path = String::new();
    for l in d {
        for (i, p) in l.iter().enumerate() {
            let what = if i == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{what}{:.1} {:.1} ", p[0] * by, p[1] * by);
        }
    }
    let line = VectorShape::svg(&path).stroke(VectorStroke::new(color, width));
    let scene = VectorScene::new(side, side).shape(line);
    el().size(size[0], size[1])
        .center()
        .child(canvas_vector(&scene, 0.0).size(side, side))
}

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
    if !m.on || s.pad.on || s.controls.hidden || s.controls.open == Some(Open::Gallery) {
        return Vec::new();
    }
    if m.blank {
        return asks(m, window, skin);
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
    if let Some(area) = m.shelf_area(window) {
        let there = if m.aside { 0.0 } else { 1.0 };
        let areas = m.areas(window, wishes);
        all.extend(
            shelf(m, area, &areas, name, skin)
                .into_iter()
                .map(|e| e.opacity(there)),
        );
    }
    if let Some((i, [x, y])) = m.hand
        && let Some(b) = m.blocks.get(i)
    {
        const SIDE: f32 = 84.0;
        all.push(
            sketch(&b.drawing, [SIDE, SIDE], skin.ink(), 2.0)
                .absolute(x - SIDE / 2.0, y - SIDE / 2.0)
                .opacity(0.7)
                .inert(),
        );
    }
    all
}

/// On empty paper: what one plans, and who thinks along.
fn asks(m: &Mind, window: [f32; 2], skin: Skin) -> Vec<El> {
    let Some(y) = asks_at(window) else {
        return Vec::new();
    };
    let line = |y: f32, h: f32, words: String, font, color| {
        row()
            .absolute(0.0, y)
            .size(window[0], h)
            .center()
            .inert()
            .child(text(words).font(font).color(color).max_lines(1))
    };
    let mut all = vec![
        line(
            y,
            28.0,
            "What are you planning?".into(),
            type_::TITLE,
            skin.ink(),
        ),
        line(
            y + 28.0,
            22.0,
            "Just draw, or write it down.".into(),
            type_::BODY,
            skin.pale(),
        ),
    ];
    let by = m.by();
    let choices = m.choices();
    for ([x, y, w, h], who) in places(window, choices.len()).into_iter().zip(choices) {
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
    let words = match (by, m.found.is_empty(), m.who) {
        (Some(b), _, _) => format!(
            "{} thinks along. It gets a picture of this drawing.",
            b.name()
        ),
        (None, true, _) => String::new(),
        (None, _, Who::Nobody) => "Nobody thinks along, and nothing leaves this computer.".into(),
        _ => "Who may think along? They get a picture of this drawing.".into(),
    };
    all.push(line(y + 100.0, 20.0, words, type_::LABEL, skin.pale()));
    all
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
        .px(6.0)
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
            "Put it on the canvas",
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
    let since = m.began.elapsed().as_secs_f64();
    let [thinks, draws] = m.busy;
    let label = |words: &str| {
        text(words.to_string())
            .font(type_::LABEL)
            .color(skin.pale())
    };
    page = page.child(if draws && !m.blocks.is_empty() {
        scribble(since, [46.0, 46.0], skin.accent(), m.calm)
            .absolute(8.0, -9.0)
            .label("Somebody draws")
            .inert()
    } else {
        label("Copy").absolute(11.0, 6.0).inert()
    });
    if m.blocks.is_empty() {
        let inside = if draws {
            scribble(since, [CELL, CELL], skin.accent(), m.calm)
        } else {
            label("Nothing yet")
        };
        let place = row().absolute(0.0, HEAD).size(w, CELL).center();
        page = page.child(place.child(inside).inert());
    }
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
                .child(scribble(since, [36.0, 36.0], skin.accent(), m.calm))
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
                        ),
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
                    let pink = pen(PINK, skin);
                    place
                        .label("Somebody thinks")
                        .inert()
                        .child(dots(since, pink, m.calm))
                } else {
                    button
                });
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

    const WINDOW: [f32; 2] = [1280.0, 800.0];

    /// Something happens there.
    fn go(s: &mut Shared, e: Input, at: [f32; 2]) -> bool {
        point(s, Input::Move(at.map(f64::from)));
        point(s, e)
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
        let l = language().unwrap();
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
        m.busy = [true, false];
        assert!(m.moves());
        // Whoever wants it calm sees that somebody is at it, but nothing moves.
        m.calm = true;
        assert!(!m.moves());
        (m.calm, m.busy) = (false, [false; 2]);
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
        assert_eq!((names(&m), m.new.0), ("bca".into(), 1));
        m.take_in("defghi".chars().map(|c| block(&c.to_string())).collect());
        assert_eq!((names(&m), m.blocks.len()), ("defghibc".into(), BLOCKS));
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
                for blank in [false, true] {
                    m.blank = blank;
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
