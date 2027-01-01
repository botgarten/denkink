//! What the pointer does to the canvas. Knows nothing about windows or the GPU's frame.

use crate::body::Body;
use crate::change::{History, ORDER, PLACE_BITS, Piece, Quick, Step};
use crate::cursor::{
    COLORS, ERASER, ERASERS_PT, GLOWS, LETTERS_PT, MARKERS, MARKERS_PT, WIDTHS_PT,
};
use crate::cut::cut;
use crate::doc::{Doc, Mark};
use crate::input::{Also, Input, Inside, Tool, View};
use crate::library::{self, Spot};
use crate::pull::{self, Grab, Hold};
use crate::search::{Entry, Kind};
use crate::select::{self, Done, Select};
use crate::settings::{By, CARDS, LETTERS, MARKER, Nib, Settings};
use crate::shapes::{self, Bend, Shape};
use crate::smooth::{Filter, Line, STEP, Smoother};
use crate::soft::{AIM, FADE, Morph, PATIENCE, SHADE, SNAP, SWING, ease, spring, swing};
use backend_capsule::{Clip, Drawn, Lines, Motion, PaperLook, Pattern, Shot, TileRenderer};
use bench_core::{
    Arrow, Card, Fill, Id, Image, ImageData, Stroke,
    camera::Camera,
    deep::{self, BITS, Place},
    fast,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod asking;
mod bending;
mod beside;
mod cards;
pub mod cowriting;
mod forms;
pub mod growing;
mod hands;
pub mod inks;
mod orders;
mod others;
mod settling;
mod share;
mod styling;
mod table;
mod touched;
mod writing;
pub use asking::{FOOT, HEAD, Question, SIDE};
pub use bending::{FORMS, Shape as TextShape};
pub use beside::{
    Beside, LETTERS as SMALL_LETTERS, SHADOW, SHADOW_COLOR, SIDE as SMALL_SIDE, Small, Window,
};
pub use forms::Form;
pub use orders::{Led, Link, NEW, Order, Thing, part};
pub use others::{Deed, Others, Scene, Seat, Sign, Tag, Way, Word};
pub use styling::{Looks, Way as TextWay, shape_named};
pub use table::{
    Answer, Call, Colleague, Doing, FINDS, Found, Grip, Handed, Is, Keep, Mark as Marked, New,
    Shift, Sketch, Style, TEXT, TITLE, Tab, Table, Times, check_name, color as color_named,
    handles, is_told, says, signed, signed_again, span, step,
};
use writing::Typing;
#[cfg(test)]
pub(crate) use writing::letters_in;
pub use writing::{GRIP_PT, words};

type P = [f64; 2];

/// What one step makes the width of chosen strokes.
const THICKER: f64 = 1.25;
/// The zoom has no limits, except while drawing: a stroke is drawn in one coordinate system.
const ZOOM_DRAWING: [f64; 2] = [1.0 / 64.0, 4096.0];
/// The renderer counts a stroke's points with 16 bits. A longer one goes on as a new stroke.
const MAX_POINTS: usize = 60_000;
/// Between copies that are pasted at the same place.
const PASTE_PT: f64 = 16.0;
/// Zoom per notch of the wheel.
const NOTCH: f64 = 1.1;
/// Resting this long at the end of a stroke makes a neat shape of it. Less than so many points away
/// still is resting.
const HOLD: Duration = Duration::from_millis(550);
const STILL_PT: f64 = 2.5;
/// Two taps within this time belong together.
const DOUBLE: Duration = Duration::from_millis(400);
/// How long the view is on its way to another place.
const FLIGHT: f64 = 0.38;
/// The same where there is no way that could be flown, and where nothing is to move.
const WARP: f64 = 0.62;
const GIVE_WAY: f64 = 0.24;
/// Nobody can follow a flight in which what is seen doubles more often than this, or that passes so many windows at its
/// highest point.
const TOO_DEEP: f64 = 12.0;
const TOO_FAR: f64 = 8.0;
/// So many times what is seen doubles at the most on the way to a place beside this one.
const RISE: f64 = 6.0;
/// Around everything when it is shown.
const ROOM_PT: f64 = 48.0;
/// About so much an arrow keeps away from what it points at.
const GAP_PT: f64 = 6.0;
/// The width of a line at no pressure at all, as a part of the full one.
/// How far beside a line the hand can take it, and how much of a curve gives way at least, to each
/// side.
const HOLD_PT: f64 = 8.0;
const BEND_PT: f64 = 46.0;
/// How long a find is shown after the search, and how long that takes to come and go, in seconds.
const GLOW: f64 = 1.0;
const GLOW_FADE: f64 = 0.25;
const LIGHTEST: f64 = 0.22;
/// How fast a line begins, in points per second.
const CALM: f64 = 250.0;

pub struct Board {
    pub cam: Camera,
    /// px.
    pub size: P,
    /// Pixels per point.
    pub scale: f64,
    /// The window has a field for questions. None is written on the canvas then: a press only tells where the next one
    /// belongs.
    pub asks_below: bool,
    /// Where the next thing goes that is brought from elsewhere. px.
    brought_to: Option<P>,
    ask_at: Option<(Place, P)>,
    pointer: P,
    panning: bool,
    live: Option<Stroke>,
    pub filter: Filter,
    /// Points that a pointer can move by and still rests.
    pub steady: f64,
    /// So many lines became neat shapes.
    pub snaps: u32,
    smoother: Option<Smoother>,
    line: Option<Growing>,
    /// Where the clock of the filters starts.
    start: Instant,
    /// Points of the live stroke that the renderer has already.
    drawn: usize,
    /// What the others know of it.
    making: growing::Making,
    /// The same of what is held.
    hand: hands::Hand,
    /// The live stroke goes on from one that became too long.
    goes_on: bool,
    /// What everybody did, to take it back.
    history: History,
    /// Counts what changed the drawing.
    pub changes: u64,
    /// After so many changes this group was one of several lines, or not, see `is_figure`.
    figure: std::cell::Cell<(u64, Id, bool)>,
    /// The view of paper on which nothing was done yet.
    pub blank: Option<Camera>,
    pub look: Look,
    pub settings: Settings,
    pub select: Select,
    erasing: Option<Erasing>,
    /// What was copied. It outlives the drawing.
    clip: Option<Clip>,
    /// Something was copied just now, and other apps should get a picture of it.
    pub copied: bool,
    /// Where it was pasted last, and how often.
    pasted: (P, u32),
    /// The trackpad is drawn on, so no pointer shows where the finger is.
    pub pad: bool,
    pub doc: Doc,
    /// Strokes of layers that are not shown. The renderer does not have them.
    hidden: Vec<Drawn>,
    /// How hard is pressed, if something can tell, since the last release.
    pressure: Option<f32>,
    /// Points per second, smoothed. And the way and time that are not in there yet.
    speed: f64,
    way: (f64, Option<Instant>),
    /// Since when the pointer rests, and where.
    still: (Instant, P),
    /// The live stroke has become a neat shape. If it is a line, where it begins.
    shaped: Option<Option<P>>,
    /// The live stroke on its way to its shape, and since when.
    morph: Option<(f64, Morph)>,
    /// What was drawn or pulled is done, but still on its way to its place. Anything else that happens
    /// ends that at once, see `land_change`.
    landing: bool,
    /// Many strokes that were let go and are made beside the frames, if there are so many.
    settling: Option<settling::Settling>,
    pub(crate) many: usize,
    /// What it will be, in case that the app ends before that.
    landed: Option<Drawn>,
    /// The picture as it was goes away softly.
    fade: Option<Fade>,
    /// How dark the paper is seen, from 0 to 1.
    dusk: f64,
    /// Arrows that follow what is being moved.
    along: Vec<Along>,
    typing: Option<Typing>,
    held: Option<Held>,
    /// The text that the hand is at, and the one that it bends.
    framed: Option<bending::Framed>,
    bending: Option<bending::Bending>,
    touched: touched::Touched,
    glow: Option<Glow>,
    /// Where the search began, and whether the view has moved since then.
    looked_from: Option<(Place, Camera, bool)>,
    /// What can be found, for the window.
    pub entries: Option<Vec<Entry>>,
    /// The time of the frame, in seconds.
    now: f64,
    /// A text was opened, which the window has to put into its field, and the bytes that both ends of what is marked are before.
    /// The caret is the second one.
    pub opened: Option<(String, [usize; 2])>,
    /// Texts in which several write.
    pub cowriting: cowriting::Cowriting,
    arrow: Option<Pull>,
    flight: Option<Flight>,
    /// The person wants nothing to move that does not have to, says the system.
    calm: bool,
    /// All arrows that there were since the drawing was opened. Some may be gone.
    arrows: HashSet<Id>,
    /// The key that every stroke has, or had before it was gone. See `know`.
    keys: fast::Map<Id, u64>,
    /// Who else is at the board.
    pub others: Others,
    /// The drawing is shared with people elsewhere.
    pub shared: Option<share::Shared>,
    /// As whom somebody is there, if not as `Settings::me`.
    pub as_number: Option<u64>,
    /// Agents can be called here. Otherwise there is only the table of somebody else.
    pub calls: bool,
    /// Where agents may work.
    pub table: Option<Table>,
    /// Where the pointer could take it, or has taken it.
    grip: Option<Grip>,
    /// Texts that were typed here since the drawing was opened, by their group. What was pasted is not one: it can
    /// be from anywhere.
    typed: HashMap<Id, Typed>,
    /// Counts what has changed there.
    pub says: u64,
    /// The table of somebody else who draws along. There is one for all, so none is here then.
    visit: Option<table::Visit>,
    pasting: bool,
    /// What is typed is sent with the end of it.
    sends: bool,
    /// The last press, unless it became more than a tap, and if it is the second one at the same place.
    last_tap: Option<(Instant, P)>,
    again: bool,
    /// So many taps belong together while somebody writes, and what the pointer marks began with these bytes.
    taps: u8,
    marking: Option<[usize; 2]>,
    /// The tool before the pipette.
    before: Tool,
}

/// A sweep with the eraser.
struct Erasing {
    /// The way on the canvas since the last frame. What lies on it goes at once, because deleting
    /// one stroke costs nearly as much as deleting many.
    way: Vec<P>,
    gone: Vec<Drawn>,
    /// Pieces of them that are left.
    left: Vec<Drawn>,
    /// Of which stroke the new ones among them are.
    of: HashMap<Id, Id>,
    /// The first image on the way. It only goes if nothing else did: mostly the drawing on an image
    /// is meant.
    image: Option<u64>,
    /// The same for what is inside of a shape. The shape stays.
    filled: Option<u64>,
}

/// See `soft`.
struct Fade {
    asked: f64,
    /// When the new picture was there.
    since: Option<f64>,
    long: f64,
    /// How dark the paper is before and after.
    dusk: [f64; 2],
}

/// An arrow that holds on to something that is being moved.
struct Along {
    arrow: Drawn,
    /// What it holds on to, before the move, and whether that moves.
    ends: [(Option<Body>, bool); 2],
}

/// The part of the live stroke that `Line` still works on.
struct Growing {
    line: Line,
    /// Where it began on the canvas, and canvas units per point then.
    from: P,
    pt: f64,
    /// Points of the stroke before it.
    before: usize,
    /// How hard was pressed after which way, in points.
    forces: Vec<(f64, f32)>,
    last: P,
}

/// See `Board::typed`.
#[derive(Clone, Debug, PartialEq)]
struct Typed {
    /// First one of the letters that `begins` is written with.
    ids: Vec<Id>,
    begins: String,
    text: String,
    /// It is on a card of somebody else, which is not taken away with it.
    stays: bool,
    question: Option<asking::Asked>,
    /// Whose words they are, by their number, and how often it was changed. Others hear of it, see `table::common`.
    by: u64,
    turn: u32,
}

impl Typed {
    /// It could be meant for an agent. What was taken back is told as well.
    fn is_told(&self) -> bool {
        self.question.is_some() || self.turn > 0 || self.text.contains('@')
    }
}

/// A stroke that the hand has. It is not in the drawing once it has moved.
struct Held {
    old: Drawn,
    /// None: an arrow.
    grab: Option<Grab>,
    /// For an arrow, which end, or the part of the way where it is held to bend it.
    end: usize,
    bend: Option<f64>,
    /// Where the pointer was, on the canvas.
    from: P,
    new: Option<Stroke>,
    /// It was let go: since when, where, and how far it still goes beyond that.
    swing: Option<(f64, P, P)>,
}

/// An arrow that is being drawn.
struct Pull {
    from: P,
    /// What it begins at.
    of: Option<u64>,
    /// What it pointed at in the last frame, if there was one, and its ends then.
    aim: Option<Option<u64>>,
    shown: [P; 2],
    /// Since when it goes to another aim, and how far away from there it began.
    glide: Option<(f64, [P; 2])>,
    /// It was let go.
    done: Option<([P; 2], Option<u64>)>,
}

struct Flight {
    since: Option<Instant>,
    /// The world that both views are given in.
    at: Place,
    from: Camera,
    to: Camera,
    /// Exactly where it ends.
    end: (Place, Camera),
    /// The view is there already, and only what was seen before rushes past: for so long.
    warp: Option<f64>,
    /// A frame was prepared since it began.
    begun: bool,
}

/// What the pointer does, and what it looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub tool: Tool,
    pub nib: Nib,
    /// Of the pen, the marker or the letters, whatever is in use.
    pub width: usize,
    pub color: [u8; 4],
    pub eraser: usize,
    pub parts: bool,
    pub pressure: bool,
    /// A table is open.
    pub table: bool,
    /// Somebody else who draws along has opened it.
    pub visits: bool,
    /// The pointer is where it could take the table, or has done that.
    pub grip: Option<(Grip, bool)>,
    /// See `Settings`.
    pub auto: bool,
    pub talk: bool,
    pub thorough: bool,
    pub by: By,
    /// If the system wants as little as possible to move: whether the view flies all the same.
    pub flies: Option<bool>,
    /// Strokes are chosen, in one group, and locked.
    pub chosen: bool,
    /// And they were moved since: nothing is shown that they can be changed with.
    pub folded: bool,
    pub grouped: bool,
    pub locked: bool,
    /// The pen whose colors belong to what is chosen, and its color, if all of it has the same one.
    pub of_chosen: (usize, Option<[u8; 4]>),
    /// What is inside of a chosen shape, if it is one, with the color that is seen.
    pub fill: Option<Option<Fill>>,
    /// The arrows have gaps in their line: those that are chosen, or else those that come. None: what is chosen has none.
    pub dashed: Option<bool>,
    /// The hand has something, or moves the canvas.
    pub holding: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_paste: bool,
    pub typing: bool,
    /// What is typed is a card, or a question to agents.
    pub card: bool,
    pub asks: bool,
    /// There is a text among what is chosen that is no card.
    pub words: bool,
    /// And one line, that the text can go along.
    pub along: bool,
    pub dark: bool,
    /// The same from 0 to 1, while it changes.
    pub dusk: f32,
    pub pattern: Pattern,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            tool: Tool::Brush,
            nib: Nib::Pen,
            width: 2,
            color: COLORS[0],
            eraser: 1,
            parts: false,
            pressure: false,
            table: false,
            visits: false,
            grip: None,
            auto: true,
            talk: true,
            thorough: false,
            flies: None,
            by: By::Claude,
            chosen: false,
            folded: false,
            grouped: false,
            locked: false,
            of_chosen: (0, None),
            fill: None,
            dashed: Some(false),
            holding: false,
            can_undo: false,
            can_redo: false,
            can_paste: false,
            typing: false,
            card: false,
            asks: false,
            words: false,
            along: false,
            dark: false,
            dusk: 0.0,
            pattern: Pattern::None,
        }
    }
}

/// What the renderer does not know about a drawing.
#[derive(Clone)]
pub struct Rest {
    pub cam: Camera,
    doc: Doc,
    /// Strokes of layers that are not shown.
    hidden: Vec<Drawn>,
    landed: bool,
    /// Of what is shared, see `Merge`.
    time: u32,
    /// The strokes of the text that is being typed do not know yet that they are one.
    typing: Vec<writing::Said>,
    /// What was let go and is not there yet.
    coming: Option<settling::Coming>,
}

impl Rest {
    /// There is a stroke that was let go, but does not count as a change yet.
    pub fn landed(&self) -> bool {
        self.landed || self.coming.is_some()
    }

    pub fn picture(self, r: &mut TileRenderer) -> crate::store::Picture {
        let mut strokes = r.document();
        writing::say(&mut strokes, &self.typing);
        if let Some(c) = &self.coming {
            c.put_into(&mut strokes);
        }
        if !self.hidden.is_empty() {
            strokes.extend(self.hidden);
            strokes.sort_by_key(|d| d.key);
        }
        crate::store::Picture {
            strokes,
            at: r.place().clone(),
            cam: self.cam,
            doc: self.doc,
            shared: None,
            time: self.time,
        }
    }
}

impl Look {
    /// Which of the pens is in use.
    pub fn pen(&self) -> usize {
        match self.tool {
            Tool::Text | Tool::Ask => LETTERS,
            Tool::Card => CARDS,
            Tool::Arrow => 0,
            _ => self.nib.pen(),
        }
    }

    pub fn widths(&self) -> [f64; 6] {
        [WIDTHS_PT, MARKERS_PT, LETTERS_PT, WIDTHS_PT, LETTERS_PT][self.pen()]
    }

    /// The pen whose colors can be chosen: that of what is chosen, or else the one in use.
    pub fn paints(&self) -> usize {
        if self.chosen {
            self.of_chosen.0
        } else {
            self.pen()
        }
    }

    /// The colors to choose from. What is shown and what is done with it both come from here, or a color would become
    /// another one.
    pub fn palette(&self) -> [[u8; 4]; 6] {
        [COLORS, MARKERS, COLORS, GLOWS, COLORS][self.paints()]
    }

    /// What they are called.
    pub fn names(&self) -> [&'static str; 6] {
        match self.paints() {
            MARKER | 3 => ["Yellow", "Green", "Blue", "Pink", "Orange", "Violet"],
            _ => ["Ink", "Pink", "Orange", "Green", "Blue", "Violet"],
        }
    }

    /// The one that it has now. None: what is chosen has several.
    pub fn current(&self) -> Option<[u8; 4]> {
        if self.chosen {
            self.of_chosen.1
        } else {
            Some(self.color)
        }
    }

    pub fn width_pt(&self) -> f64 {
        self.widths()[self.width]
    }

    /// The color that is seen as this one on this paper.
    pub fn meant(&self, [r, g, b, a]: [u8; 4]) -> [u8; 4] {
        if !self.dark {
            return [r, g, b, a];
        }
        // Turned twice, a color is what it was.
        let turn = 255 - i32::from(r.max(g).max(b)) - i32::from(r.min(g).min(b));
        let [r, g, b] = [r, g, b].map(|v| (i32::from(v) + turn) as u8);
        [r, g, b, a]
    }

    /// A color as it is seen on this paper.
    pub fn shown(&self, c: [u8; 4]) -> [u8; 4] {
        if self.dusk <= 0.0 {
            return c;
        }
        // As in theme.wgsl.
        let paper = [0.0667, 0.0745, 0.11];
        let v = [0, 1, 2].map(|i| f64::from(c[i]) / 255.0);
        let (low, high) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
        let [r, g, b] = [0, 1, 2].map(|i| {
            let turned = v[i] + 1.0 - high - low;
            let there = paper[i] + turned * (0.965 - paper[i]);
            (between(v[i], there, self.dusk.into()) * 255.0).round() as u8
        });
        [r, g, b, c[3]]
    }
}

/// What the panels ask for. Unlike `Input` it is not recorded.
#[derive(Clone, Debug)]
pub enum Act {
    AddLayer,
    UseLayer(Id),
    ShowLayer(Id, bool),
    MoveLayer(Id, bool),
    RemoveLayer(Id),
    /// Puts what is chosen into it.
    IntoLayer(Id),
    NameLayer(Id, String),
    AddMark,
    GoToMark(usize),
    RemoveMark(usize),
    MoveMark(usize, bool),
    NameMark(usize, String),
    Pattern(Pattern),
    Dark(bool),
    /// Whether the view flies to places also if the system wants it calm.
    Fly(bool),
    /// The text in the field, the other end of what is marked, and the caret.
    Type(String, usize, usize),
    /// The field has taken what others have written, see `script::Retyped`.
    Took(u32),
    /// The next thing that is brought from elsewhere goes here, px, and not to the pointer.
    BringTo(P),
    /// At the pointer, or in the middle.
    Image(Arc<ImageData>, bool),
    PasteText(String, bool),
    /// Collects what can be found, and remembers the view.
    Search,
    /// Goes to a find. True: it is what was looked for, so its layer is shown and used.
    LookAt(Kind, bool),
    /// False: back to where the search began.
    EndSearch(bool),
    /// Flies to where somebody works, or to what is new in a direction.
    GoTo(u16),
    GoToNew(Way),
    /// Hides the others, or shows them again.
    HideOthers(bool),
    /// Agents may work where one looks now.
    OpenTable,
    CloseTable,
    /// The answer to somebody who wants to sit down at the table.
    LetIn(String, bool),
    /// The answer to an agent that wants to load an image from this address.
    MayLoad(String, bool),
    /// Whether they load images without asking, and whether they go on talking without the person.
    AgentsAuto(bool),
    AgentsTalk(bool),
    /// Whether those that are called next think longer.
    AgentsThorough(bool),
    AgentsBy(By),
    /// The text is finished. In one line with `Type`, so that it does not overtake the last letters.
    EndTyping,
    /// Sends the question that is being typed.
    Ask,
    /// Asks this, see `Board::asks_below`.
    Question(String),
    /// Ends the card that is being typed and begins one below it.
    NextCard,
    /// Makes cards of the texts that are chosen.
    IntoCards,
    /// Gives them a form.
    Bend(TextShape),
    /// Takes away what was said to an agent, by its group, and the arrows to it.
    CloseWord(Id),
    /// Takes back the last change of all others.
    TakeBack,
}

/// Shows where a find is.
struct Glow {
    keys: Vec<u64>,
    /// When it was first shown, and when it begins to go, in seconds.
    since: Option<f64>,
    until: Option<f64>,
}

fn keys_of(all: &[Drawn]) -> Vec<u64> {
    all.iter().map(|d| d.key).collect()
}

/// An image around `middle`, which reaches `half` to each side.
fn picture(data: Arc<ImageData>, middle: P, half: P) -> Stroke {
    let corner =
        |x: f64, y: f64| [middle[0] + x * half[0], middle[1] + y * half[1]].map(|v| v as f32);
    let mut s = Stroke {
        points: vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ],
        width: 0.0,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: false,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
    };
    let uv = [0.0, 0.0, 1.0, 1.0];
    s.set_extra(|e| e.image = Some(Image { data, uv }));
    s
}

/// What of an arrow is held at `p`: which end, or if it is none of them, the part of the way there.
fn held_arrow(s: &Stroke, p: P) -> (usize, Option<f64>) {
    let far = |i: usize| (f64::from(s.points[i][0]) - p[0]).hypot(f64::from(s.points[i][1]) - p[1]);
    let end = usize::from(far(1) < far(0));
    let between = far(end) > (far(0) + far(1)) * 0.3;
    (end, between.then(|| shapes::nearest(s, p)))
}

/// The letters that are in one group with an arrow. None if there is anything else in it.
fn words_beside(arrow: &Drawn, all: &[Drawn]) -> Vec<Drawn> {
    let group = |d: &Drawn| d.stroke().extra().group;
    let g = group(arrow);
    if g.is_none() {
        return Vec::new();
    }
    let own = all.iter().filter(|d| group(d) == g && d.id() != arrow.id());
    let own: Vec<Drawn> = own.cloned().collect();
    let words = own.iter().all(|d| d.stroke().extra().text.is_some());
    if words { own } else { Vec::new() }
}

/// What an arrow holds on to if it is these strokes.
fn body(keys: &[u64], r: &TileRenderer) -> Option<Body> {
    let all: Vec<Drawn> = keys.iter().filter_map(|&k| r.drawn(k)).collect();
    Body::of(all.iter().map(|d| (d.stroke(), d.place.to(r.place()))))
}

fn groups_of<'a>(all: impl Iterator<Item = &'a Drawn>) -> HashSet<Id> {
    let groups = all.map(|d| d.stroke().extra().group);
    groups.filter(|g| g.is_some()).collect()
}

/// Of a stroke with other data.
fn with(d: &Drawn, f: impl FnOnce(&mut bench_core::Extra)) -> Drawn {
    d.changed(|s| s.set_extra(f))
}

/// Gives a stroke another color. `f` gets how opaque it is.
fn recolor(s: &mut Stroke, f: impl Fn(u8) -> [u8; 4]) {
    if select::is_shadow(s) {
        s.color = SHADOW_COLOR;
    } else if select::only_fill(s) {
        let [red, green, blue, _] = f(255);
        s.color = [red, green, blue, 0];
        s.set_extra(|e| {
            if let Some(f) = &mut e.fill {
                f.color = Some([red, green, blue]);
            }
        });
    } else {
        s.color = f(s.color[3]);
    }
}

fn between(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Board {
    pub fn new(cam: Camera) -> Self {
        Self {
            cam,
            size: [1.0, 1.0],
            scale: 1.0,
            asks_below: false,
            brought_to: None,
            ask_at: None,
            pointer: [0.0; 2],
            panning: false,
            live: None,
            filter: Filter::None,
            steady: STILL_PT,
            snaps: 0,
            smoother: None,
            line: None,
            start: Instant::now(),
            drawn: 0,
            making: Default::default(),
            hand: Default::default(),
            calls: cfg!(feature = "agents"),
            goes_on: false,
            history: History::default(),
            changes: 0,
            figure: Default::default(),
            look: Look::default(),
            settings: Settings::default(),
            select: Select::default(),
            erasing: None,
            clip: None,
            copied: false,
            pasted: ([0.0; 2], 0),
            pad: false,
            doc: Doc::default(),
            hidden: Vec::new(),
            pressure: None,
            speed: CALM,
            way: (0.0, None),
            still: (Instant::now(), [0.0; 2]),
            shaped: None,
            morph: None,
            landing: false,
            settling: None,
            many: settling::MANY,
            landed: None,
            fade: None,
            dusk: 0.0,
            along: Vec::new(),
            typing: None,
            held: None,
            framed: None,
            bending: None,
            touched: Default::default(),
            glow: None,
            looked_from: None,
            entries: None,
            now: 0.0,
            opened: None,
            cowriting: Default::default(),
            arrow: None,
            flight: None,
            calm: false,
            arrows: HashSet::new(),
            keys: Default::default(),
            others: Others::default(),
            shared: None,
            as_number: None,
            table: None,
            grip: None,
            typed: HashMap::new(),
            says: 0,
            visit: None,
            pasting: false,
            sends: false,
            last_tap: None,
            again: false,
            taps: 0,
            marking: None,
            before: Tool::Brush,
            blank: None,
        }
    }

    /// Starts over with another drawing. The renderer must have its strokes already.
    pub fn reset(&mut self, cam: Camera, doc: Doc, r: &mut TileRenderer) {
        let new = Self::new(cam);
        *self = Self {
            size: self.size,
            scale: self.scale,
            asks_below: self.asks_below,
            brought_to: None,
            pointer: self.pointer,
            filter: self.filter,
            steady: self.steady,
            snaps: self.snaps,
            changes: self.changes,
            clip: self.clip.take(),
            settings: self.settings,
            dusk: f64::from(u8::from(self.settings.dark)),
            pad: self.pad,
            many: self.many,
            look: Look {
                tool: match self.look.tool {
                    Tool::Pipette => Tool::Brush,
                    tool => tool,
                },
                ..Look::default()
            },
            doc,
            as_number: self.as_number,
            ..new
        };
        self.doc.sit_down(self.number());
        let all = r.document();
        self.blank = all.is_empty().then_some(self.cam);
        self.know(&all);
        self.sync(r);
        self.refresh();
    }

    pub fn use_settings(&mut self, s: Settings, r: &mut TileRenderer) {
        self.settings = s;
        self.doc.sit_down(self.number());
        self.dusk = f64::from(u8::from(s.dark));
        self.refresh();
        self.show_paper(r);
    }

    /// Nothing was ever drawn on this paper, and nobody has begun to do something with it.
    pub fn untouched(&mut self) -> bool {
        let same = self.blank == Some(self.cam) && self.history.is_empty() && self.flight.is_none();
        if !same || self.drawing() || self.look.typing {
            self.blank = None;
        }
        self.blank.is_some()
    }

    /// Tells the renderer what the paper looks like.
    pub fn show_paper(&self, r: &mut TileRenderer) {
        r.set_paper(self.paper());
    }

    pub fn paper(&self) -> PaperLook {
        PaperLook {
            dark: self.settings.dark,
            pattern: self.doc.pattern,
            scale: self.scale,
        }
    }

    /// For the file.
    pub fn picture(&mut self, r: &mut TileRenderer) -> crate::store::Picture {
        let shared = self.keep(r);
        crate::store::Picture {
            shared,
            ..self.rest().picture(r)
        }
    }

    pub fn rest(&self) -> Rest {
        Rest {
            landed: self.landed.is_some(),
            time: self.shared.as_ref().map_or(0, |s| s.merge.time()),
            cam: self.cam,
            doc: self.doc.clone(),
            // Whatever happens, what is held is not lost.
            hidden: {
                let held = self.held.iter().filter(|h| h.new.is_some());
                let held = held.map(|h| h.old.clone());
                let held = self.landed.clone().into_iter().chain(held).next();
                self.hidden.iter().cloned().chain(held).collect()
            },
            coming: self.coming(),
            // The strokes of a text that is being bent are still as they were, and say that.
            typing: match &self.typing {
                Some(t) if !self.bends_apart() => t.texts(),
                _ => Vec::new(),
            },
        }
    }

    /// What the window shows of all this.
    fn refresh(&mut self) {
        let held = self.holds_table();
        let s = &self.settings;
        let any_table = self.any_table();
        let l = &mut self.look;
        (l.nib, l.pressure, l.eraser, l.parts) = (s.nib, s.pressure, s.eraser, s.parts);
        let pen = s.pens[l.pen()];
        (l.width, l.color) = (pen.width, pen.color);
        if let Some(c) = self.typing.as_ref().and_then(Typing::marked_color) {
            l.color = c;
        }
        l.chosen = !self.select.keys.is_empty() && l.tool != Tool::Hand && !held;
        l.folded = l.chosen && self.select.folded;
        l.holding = l.tool == Tool::Hand
            && (self.held.is_some()
                || self.bending.is_some()
                || self.select.dragging()
                || self.panning);
        l.grouped = self.select.grouped;
        l.locked = self.select.locked;
        l.of_chosen = (self.select.pen, self.select.color);
        l.fill = self.select.seen.filter(|_| l.chosen && !l.locked);
        l.dashed = match l.chosen {
            true => self.select.dashed.filter(|_| !l.locked),
            false => Some(s.dashed),
        };
        l.can_undo = !self.history.of(self.doc.me, 0).is_empty();
        l.can_redo = !self.history.of(self.doc.me, 1).is_empty();
        l.can_paste = self.clip.is_some();
        l.typing = self.typing.is_some() && self.bending.is_none();
        l.card = self.typing.as_ref().is_some_and(Typing::is_card);
        l.asks = self.typing.as_ref().is_some_and(|t| t.question);
        if l.tool == Tool::Ask && !any_table && !l.typing {
            // There is nobody to ask.
            l.tool = Tool::Text;
        }
        l.words = l.chosen && !l.locked && self.select.words;
        l.along = l.words && self.select.lines == 1;
        l.table = self.table.is_some();
        l.visits = self.visit.is_some();
        l.grip = self.grip.filter(|_| l.table).map(|g| (g, held));
        (l.auto, l.talk) = (self.settings.auto, self.settings.talk);
        (l.thorough, l.by) = (self.settings.thorough, self.settings.by);
        l.flies = self.calm.then_some(self.settings.fly);
        (l.dark, l.pattern) = (s.dark, self.doc.pattern);
        l.dusk = self.dusk as f32;
    }

    // --- The way of all changes ---
    //
    // A tool shows what it does as it likes. Once it is done, it puts the result into the drawing with `put`, or
    // says with `Step::add` what is there already, and ends with `note`. Layers, places and the paper go through
    // `change_doc`. Nothing else changes the drawing, except for `take_back`.

    /// Replaces strokes as a part of a step.
    fn put(
        &self,
        step: &mut Step,
        before: Vec<Drawn>,
        after: Vec<Drawn>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        r.replace(&keys_of(&before), &after)?;
        step.add(before, after);
        Ok(())
    }

    /// Something new that can be undone. What was undone before cannot come back after it.
    fn note(&mut self, step: Step, r: &mut TileRenderer) {
        self.note_of(self.doc.me, step, r);
        self.select.update(r);
    }

    fn note_of(&mut self, who: u16, step: Step, r: &mut TileRenderer) {
        self.know(step.strokes(1));
        if let Some(s) = &mut self.shared {
            let ids = step.pieces.iter().map(Piece::id);
            s.changed.extend(ids.map(|i| (i, who)));
        }
        self.others.forget(step.strokes(0), step.strokes(1));
        if self.history.note(who, step) {
            r.drop_images();
        }
        self.changes += 1;
        self.others.acted.insert(who, self.changes);
    }

    /// The number of the person here.
    pub fn number(&self) -> u64 {
        self.as_number.unwrap_or(self.settings.me)
    }

    /// Changes layers, places or the paper, after strokes that went with `step`. Names and the paper are no step.
    fn change_doc(&mut self, mut step: Step, r: &mut TileRenderer, f: impl FnOnce(&mut Doc)) {
        let old = self.doc.clone();
        f(&mut self.doc);
        let layers = |d: &Doc| d.layers.iter().map(|l| l.id).collect::<Vec<Id>>();
        let marks = |d: &Doc| d.marks.iter().map(|m| m.id).collect::<Vec<Id>>();
        let layers = layers(&old) != layers(&self.doc);
        let marks = marks(&old) != marks(&self.doc);
        if layers || marks {
            step.docs = Some(Box::new([old, self.doc.clone()]));
            self.note(step, r);
        } else if old != self.doc {
            self.changes += 1;
        }
        if layers {
            self.sync(r);
        }
    }

    /// Undo for `who`: takes back the last thing they did, as far as nobody else has changed it since. False if that
    /// would touch what is in the hand here, so it has to wait.
    pub fn undo(&mut self, who: u16, r: &mut TileRenderer) -> anyhow::Result<bool> {
        self.take_back(who, 0, r)
    }

    pub fn redo(&mut self, who: u16, r: &mut TileRenderer) -> anyhow::Result<bool> {
        self.take_back(who, 1, r)
    }

    /// Leads to what was before the last step of `who` (0), or after the one that they took back last (1).
    fn take_back(&mut self, who: u16, to: usize, r: &mut TileRenderer) -> anyhow::Result<bool> {
        // If others have changed everything about a step, it is the turn of the next one.
        while let Some(step) = self.history.pop(who, to) {
            if who != self.doc.me && self.is_held(&step, 1 - to, r) {
                self.history.push(who, to, step);
                return Ok(false);
            }
            let some = self.turn(who, &step, to, r);
            self.history.push(who, 1 - to, step);
            if some? {
                self.changes += 1;
                self.others.acted.insert(who, self.changes);
                if who == self.doc.me {
                    self.select.update(r);
                }
                break;
            }
        }
        Ok(true)
    }

    /// False if there was nothing left to do.
    fn turn(
        &mut self,
        who: u16,
        step: &Step,
        to: usize,
        r: &mut TileRenderer,
    ) -> anyhow::Result<bool> {
        let own = who == self.doc.me;
        let old = self.doc.clone();
        let docs = step.docs.as_deref().map(|d| (&d[1 - to], &d[to]));
        if let Some((from, then)) = docs {
            self.doc.back_to(from, then);
            if self.doc.layers != old.layers {
                self.sync_for(own, r);
            }
        }
        let now = self.current(step, 1 - to, r);
        let held = self.held_by_others(step, to, r);
        let layers: Vec<Id> = self.doc.layers.iter().map(|l| l.id).collect();
        let may = |p: &Piece| {
            let [is, then] = [1 - to, to].map(|i| p.was[i].as_ref().map(|d| d.stroke().extra()));
            let (Some(is), Some(then)) = (is, then) else {
                return true;
            };
            let there = is.layer == then.layer || layers.contains(&then.layer);
            there && (is.group == then.group || !held.contains(&is.group))
        };
        let turn = self.history.turn(step, to, now, may);
        let some = turn.is_some();
        if let Some(t) = turn {
            // The layer of a stroke may be gone.
            let lowest = self.doc.layers[0].id;
            let mut new = Vec::with_capacity(t.new.len());
            for mut d in t.new {
                if !layers.contains(&d.stroke().extra().layer) {
                    d = with(&d, |e| e.layer = lowest);
                    self.history.touched(who, d.id(), ORDER);
                }
                new.push(self.placed(d));
            }
            if own {
                self.reveal(t.old.iter().chain(&new), r);
            }
            let keys = keys_of(&t.old);
            if !self.hidden.is_empty() {
                let gone: HashSet<u64> = keys.iter().copied().collect();
                self.hidden.retain(|d| !gone.contains(&d.key));
            }
            let seen = |d: &Drawn| self.doc.is_visible(d.stroke().extra().layer);
            let (new, hidden): (Vec<_>, Vec<_>) = new.into_iter().partition(seen);
            self.know(new.iter().chain(&hidden));
            if let Some(s) = &mut self.shared {
                let ids = t.old.iter().chain(&new).chain(&hidden).map(Drawn::id);
                s.changed.extend(ids.map(|i| (i, who)));
            }
            self.others.forget(t.old.iter(), new.iter().chain(&hidden));
            if own {
                r.replace(&keys, &new)?;
                self.turn_frame(&new, step.angles[to]);
            } else {
                self.take_in(&t.old, &new, r)?;
                self.others.tell(who, &new, false);
            }
            self.hidden.extend(hidden);
            if self.history.is_shared() || self.shared.is_some() {
                self.point_again(who, &t.old, &new, r)?;
            }
        }
        if let Some((from, then)) = docs {
            let all = r.document();
            let all = all.iter().chain(&self.hidden);
            let full: HashSet<Id> = all.map(|d| d.stroke().extra().layer).collect();
            self.doc.without(from, then, |id| full.contains(&id));
            if own && step.about_layers() && self.doc.layers.iter().any(|l| l.id == then.active) {
                self.doc.active = then.active;
            }
            if step.about_layers() {
                self.sync_for(own, r);
            }
        }
        let moved = own && step.table.is_some_and(|m| self.put_table(m, to));
        Ok(some || moved || self.doc != old)
    }

    /// The strokes of a step as they are now, one for each piece. `from`: whether it is undone (0) or done (1).
    fn current(&self, step: &Step, from: usize, r: &mut TileRenderer) -> Vec<Option<Drawn>> {
        let mut missing: HashMap<Id, usize> = HashMap::new();
        let mut now: Vec<Option<Drawn>> = Vec::with_capacity(step.pieces.len());
        for (i, p) in step.pieces.iter().enumerate() {
            let was = p.was[from].as_ref();
            let there = was.and_then(|d| r.drawn(self.key(d)).filter(|n| n.id() == d.id()));
            if was.is_some() && there.is_none() {
                missing.insert(p.id(), i);
            }
            now.push(there);
        }
        // Hidden, somewhere else in the order by now, or gone.
        if !missing.is_empty() {
            for d in r.document().iter().chain(&self.hidden) {
                if let Some(&i) = missing.get(&d.id()) {
                    now[i] = Some(d.clone());
                }
            }
        }
        now
    }

    /// Groups that an undo would take from strokes, although arrows that came later hold on to them.
    fn held_by_others(&self, step: &Step, to: usize, r: &mut TileRenderer) -> HashSet<Id> {
        let group = |d: &Option<Drawn>| d.as_ref().map(|d| d.stroke().extra().group);
        let loses = |p: &Piece| {
            let [a, b] = [&p.was[0], &p.was[1]].map(group);
            a.is_some() && b.is_some_and(|b| b.is_some()) && a != b
        };
        if to == 1 || self.arrows.is_empty() || !step.pieces.iter().any(loses) {
            return HashSet::new();
        }
        let own: HashSet<Id> = step.pieces.iter().map(Piece::id).collect();
        let all = r.document();
        let all = all.iter().chain(&self.hidden);
        let arrows = all.filter(|d| !own.contains(&d.id()));
        let arrows = arrows.filter_map(|d| d.stroke().extra().arrow);
        arrows.flat_map(|a| [a.from, a.to]).collect()
    }

    /// The key that belongs to its place and its layer.
    fn key(&self, d: &Drawn) -> u64 {
        let rank = self.doc.rank(d.stroke().extra().layer);
        u64::from(rank) << 56 | d.key & PLACE_BITS
    }

    fn placed(&self, d: Drawn) -> Drawn {
        let key = self.key(&d);
        d.with_key(key)
    }

    /// Shows the layers of these strokes, so that what happens to them can be seen.
    fn reveal<'a>(&mut self, all: impl Iterator<Item = &'a Drawn>, r: &mut TileRenderer) {
        let ids: HashSet<Id> = all.map(|d| d.stroke().extra().layer).collect();
        let mut some = false;
        for l in &mut self.doc.layers {
            some |= !l.visible && ids.contains(&l.id);
            l.visible |= ids.contains(&l.id);
        }
        if some {
            self.sync(r);
        }
    }

    /// Brings the strokes in line with the layers: which are shown, and what is above what.
    fn sync(&mut self, r: &mut TileRenderer) {
        self.sync_for(true, r);
    }

    /// `own`: it was done here, so nothing is chosen afterwards.
    fn sync_for(&mut self, own: bool, r: &mut TileRenderer) {
        let doc = self.doc.clone();
        let mut keys: HashMap<u64, Option<u64>> = HashMap::new();
        let (mut old, mut new, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
        for d in r.document() {
            let seen = doc.is_visible(d.stroke().extra().layer);
            let was = d.key;
            let d = self.placed(d);
            if seen && was == d.key {
                continue;
            }
            old.push(was);
            keys.insert(was, seen.then_some(d.key));
            let to = if seen { &mut new } else { &mut hidden };
            to.push(d);
        }
        for d in self.hidden.iter().cloned() {
            let seen = doc.is_visible(d.stroke().extra().layer);
            let to = if seen { &mut new } else { &mut hidden };
            to.push(self.placed(d));
        }
        self.know(new.iter().chain(&hidden));
        if !old.is_empty() || !new.is_empty() {
            new.sort_by_key(|d| d.key);
            if let Err(e) = r.replace(&old, &new) {
                eprintln!("layers: {e:#}");
            }
        }
        self.hidden = hidden;
        r.use_layer(doc.rank(doc.active));
        if own {
            self.select.set(Vec::new(), r);
        } else {
            self.select.follow(&keys, r);
        }
        self.show_paper(r);
    }

    /// If these are the chosen strokes, their frame turns back with them.
    fn turn_frame(&mut self, strokes: &[Drawn], angle: f64) {
        let (mut a, mut b) = (keys_of(strokes), self.select.keys.clone());
        a.sort_unstable();
        b.sort_unstable();
        if a == b {
            self.select.angle = angle;
        }
    }

    /// Changes the chosen strokes, or deletes them. `turn`: by how much that turns them, None if they
    /// stay where they are.
    fn edit(
        &mut self,
        r: &mut TileRenderer,
        turn: Option<f64>,
        f: impl FnOnce(&mut TileRenderer, &[Drawn]) -> Vec<Drawn>,
    ) -> anyhow::Result<()> {
        self.edit_held(r, turn, true, Vec::new(), f)
    }

    /// `stays`: they are still chosen afterwards. `before`: what is chosen, if somebody has looked that up already.
    fn edit_held(
        &mut self,
        r: &mut TileRenderer,
        turn: Option<f64>,
        stays: bool,
        mut before: Vec<Drawn>,
        f: impl FnOnce(&mut TileRenderer, &[Drawn]) -> Vec<Drawn>,
    ) -> anyhow::Result<()> {
        let old = &self.select.keys;
        if before.is_empty() {
            before.extend(old.iter().filter_map(|&k| r.drawn(k)));
        }
        if before.is_empty() {
            return Ok(());
        }
        let after = f(r, &before);
        // Those that got another place in the order.
        let same = |(a, b): (&Drawn, &Drawn)| a.key == b.key;
        if after.len() == before.len() && !after.iter().zip(&before).all(same) {
            self.select.keys = keys_of(&after);
        }
        let mut step = Step::default();
        self.put(&mut step, before, after, r)?;
        if turn.is_some() {
            self.pull_along(self.doc.me, &mut step, r)?;
        }
        self.drop_along(self.doc.me, &mut step, r)?;
        let (angle, turn) = (self.select.angle, turn.unwrap_or(0.0));
        self.select.angle += turn;
        step.angles = [angle, angle + turn];
        if !stays {
            self.select.keys.clear();
        }
        self.note(step, r);
        Ok(())
    }

    /// Something is being drawn, moved or erased with a press.
    pub fn pressed(&self) -> bool {
        let live = self.live.is_some() || self.arrow.is_some();
        let holds = self.held.is_some() || self.bending.is_some() || self.holds_table();
        live || self.select.dragging() || self.erasing.is_some() || holds
    }

    /// The coordinates have to stay as they are.
    pub fn drawing(&self) -> bool {
        self.pressed() || self.typing.is_some()
    }

    /// The next frame will look different without anybody doing something.
    pub fn moving(&self) -> bool {
        let soft = self.fade.is_some() || self.flight.is_some();
        self.pressed()
            || soft
            || self.select.appears()
            || self.glows()
            || self.others.moving()
            || self.names_carets()
    }

    /// Canvas units per point.
    fn pt(&self) -> f64 {
        self.scale / self.cam.zoom
    }

    /// How strong a line is here, from 0 to 1. Without a sensor a quick line is a thin one, as with a
    /// fountain pen. A finger that draws on the trackpad can also press.
    fn force(&self) -> f32 {
        let calm = (1.0 / (1.0 + self.speed / 700.0)) as f32;
        match self.pressure {
            Some(p) if self.pad => p.max(calm),
            Some(p) => p,
            None => calm,
        }
    }

    fn measure_speed(&mut self, at: Instant, from: P, to: P) {
        let since = *self.way.1.get_or_insert(at);
        self.way.0 += (to[0] - from[0]).hypot(to[1] - from[1]) / self.scale;
        let time = at.saturating_duration_since(since).as_secs_f64();
        // Several moves can come at once.
        if time >= 0.004 {
            let now = self.way.0 / time;
            self.speed += (now - self.speed) * (1.0 - (-time / 0.05).exp());
            self.way = (0.0, Some(at));
        }
    }

    fn eraser_pt(&self) -> f64 {
        ERASERS_PT[self.settings.eraser]
    }

    /// Erases what lies on the way of the sweep.
    fn erase(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let (pt, radius) = (self.pt(), self.eraser_pt() / 2.0);
        let parts = self.settings.parts;
        let Some(e) = self.erasing.as_mut().filter(|e| e.way.len() > 1) else {
            return Ok(());
        };
        let near = radius * pt;
        let keys = select::touched(&e.way, near, pt, r);
        let way = e.way.clone();
        e.way.drain(..e.way.len() - 1);
        // From deep inside a stroke that is wider than the window, nobody sees what would go.
        let most = self.size[0].min(self.size[1]) / self.cam.zoom;
        let depth = r.place().depth;
        let small = |d: &Drawn| {
            let up = f64::from(depth - d.place.depth) * f64::from(BITS);
            f64::from(d.stroke().width) * up.exp2() < most
        };
        let hit = keys.iter().filter_map(|&k| r.drawn(k));
        let hit = hit.filter(|d| !d.stroke().extra().locked);
        // An emoji is a part of its text.
        let (images, hit): (Vec<_>, Vec<_>) =
            hit.partition(|d| d.stroke().image().is_some() && d.stroke().extra().text.is_none());
        if e.image.is_none() {
            e.image = images.last().map(|d| d.key);
        }
        if let (None, Some(&at)) = (e.filled, way.last()) {
            let filled = r.filled_at(at).into_iter().rev();
            let mut free =
                filled.filter(|&k| (r.drawn(k)).is_some_and(|d| !d.stroke().extra().locked));
            e.filled = free.next();
        }
        // A group is one thing, and goes as a whole.
        let whole = beside::whole_groups_of(&hit, r);
        let groups = groups_of(whole.iter());
        let hit = hit.into_iter();
        let hit = hit.filter(|d| !groups.contains(&d.stroke().extra().group));
        // Of a text, all letters go.
        let (texts, hit): (Vec<_>, Vec<_>) = hit.partition(|d| d.stroke().extra().text.is_some());
        let mut hit: Vec<Drawn> = hit.into_iter().filter(small).collect();
        let mut left = Vec::new();
        if parts {
            let here = r.place().clone();
            hit.retain(|d| {
                if d.stroke().extra().arrow.is_some() || select::only_fill(d.stroke()) {
                    return true;
                }
                // In the coordinates of the stroke, which can be from another depth.
                let map = here.to(&d.place);
                let way: Vec<P> = way.iter().map(|p| map.at(*p)).collect();
                let Some(pieces) = cut(d.stroke(), &way, near * map.scale) else {
                    return false;
                };
                let keys = r.keys_of_pieces(d.key, pieces.len());
                // The first piece is still the same stroke, only shorter. The others are new ones.
                let mut id = Some(d.id());
                let first = e.of.get(&d.id()).copied().unwrap_or(d.id());
                left.extend(keys.into_iter().zip(pieces).map(|(key, s)| {
                    let id = id.take().unwrap_or_else(|| {
                        let id = self.doc.new_id();
                        e.of.insert(id, first);
                        id
                    });
                    d.changed(|old| *old = s).with_key(key).named(id)
                }));
                true
            });
        }
        if !texts.is_empty() {
            let same = |a: &Drawn, b: &Drawn| {
                let (a, b) = (a.stroke().extra(), b.stroke().extra());
                a.group == b.group && a.text == b.text
            };
            let all = r.document();
            hit.extend(all.into_iter().filter(|d| texts.iter().any(|t| same(d, t))));
        }
        hit.extend(whole);
        if !hit.is_empty() {
            r.erase(&keys_of(&hit), &left)?;
            for d in hit {
                // A piece from before was never in the drawing.
                match e.left.iter().position(|l| l.key == d.key) {
                    Some(i) => drop(e.left.swap_remove(i)),
                    None => e.gone.push(d),
                }
            }
            e.left.extend(left);
        }
        Ok(())
    }

    /// Ends a sweep. `keep`: what it erased stays away.
    fn end_erasing(&mut self, keep: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        if keep {
            self.erase(r)?;
        }
        let Some(mut e) = self.erasing.take() else {
            return Ok(());
        };
        r.overlay(None);
        if keep && e.gone.is_empty() {
            if let (None, Some(k)) = (e.image, e.filled) {
                return self.fill_with(vec![k], |_| None, r);
            }
            if let Some(d) = e.image.and_then(|k| r.drawn(k)) {
                let whole = beside::whole_groups_of(std::slice::from_ref(&d), r);
                e.gone
                    .extend(if whole.is_empty() { vec![d] } else { whole });
            }
            r.replace(&keys_of(&e.gone), &[])?;
        }
        if !keep {
            r.replace(&keys_of(&e.left), &e.gone)?;
            self.know(&e.gone);
        } else if !e.gone.is_empty() {
            let mut step = Step::default();
            step.add(e.gone, e.left);
            step.cut(&e.of);
            self.drop_along(self.doc.me, &mut step, r)?;
            self.note(step, r);
        }
        Ok(())
    }

    pub fn clip(&self) -> &[Drawn] {
        self.clip.as_ref().map_or(&[], Clip::strokes)
    }

    /// The chosen strokes, or all if there are none. Bottom first.
    pub fn chosen_or_all(&self, r: &mut TileRenderer) -> Vec<Drawn> {
        if self.select.keys.is_empty() {
            return r.document();
        }
        let keys = self.select.keys.iter();
        let mut chosen: Vec<Drawn> = keys.filter_map(|&k| r.drawn(k)).collect();
        chosen.sort_by_key(|d| d.key);
        chosen
    }

    fn copy(&mut self, r: &TileRenderer) {
        if let Some(c) = r.copy(&self.select.keys, self.cam.zoom) {
            self.clip = Some(c);
            self.pasted.1 = 0;
            self.copied = true;
        }
    }

    /// The pointer if it is over the canvas, or the middle. px.
    fn place_for(&mut self, at_pointer: bool) -> P {
        if let Some(p) = self.brought_to.take() {
            return p;
        }
        let inside = (0..2).all(|i| (0.0..self.size[i]).contains(&self.pointer[i]));
        if at_pointer && inside {
            self.pointer
        } else {
            self.size.map(|v| v / 2.0)
        }
    }

    /// Adds what was copied and chooses it, so that it can be moved at once.
    fn paste(&mut self, at_pointer: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.land(r);
        self.travel(r);
        if self.clip.is_none() {
            return Ok(());
        }
        let at = self.place_for(at_pointer);
        // Again at the same place: a little beside the last one, so that both are seen.
        self.pasted = match self.pasted {
            (last, n) if last == at => (at, n + 1),
            _ => (at, 1),
        };
        let beside = f64::from(self.pasted.1 - 1) * PASTE_PT * self.scale;
        let to = self.world(at.map(|v| v + beside));
        self.use_tool(Tool::Select, r)?;
        self.show_active(r);
        let Some(clip) = &self.clip else {
            return Ok(());
        };
        let layer = self.doc.active;
        // Groups of their own, and arrows only hold on to what came with them.
        let mut groups: HashMap<Id, Id> = HashMap::new();
        for d in clip.strokes() {
            let g = d.stroke().extra().group;
            if g.is_some() {
                groups.entry(g).or_insert_with(|| self.doc.new_id());
            }
        }
        let own = |g: Id| groups.get(&g).copied().unwrap_or_default();
        let mut arrows = Vec::new();
        let here = r.place().depth;
        let after = r.paste(clip, to, self.cam.zoom, |all| {
            for d in all.iter_mut() {
                let id = self.doc.new_id();
                *d = d.clone().named(id);
                if d.stroke().extra.is_none() && layer.is_none() {
                    continue;
                }
                *d = with(d, |e| {
                    (e.layer, e.locked, e.group) = (layer, false, own(e.group));
                    if let Some(c) = &e.card {
                        // Whoever makes a copy answers for it.
                        e.card = Some(Arc::new(Card {
                            source: c.source.clone(),
                            ..Card::default()
                        }));
                    }
                    if let Some(a) = &mut e.arrow {
                        (a.from, a.to) = (own(a.from), own(a.to));
                        arrows.push(id);
                    }
                });
            }
            bending::exact(all, here);
        })?;
        self.arrows.extend(arrows);
        let keys = keys_of(&after);
        let mut step = Step::default();
        step.add(Vec::new(), after);
        self.note(step, r);
        self.select.set(keys, r);
        Ok(())
    }

    /// A drawing goes to a layer that can be seen: if the active one is hidden, to the nearest that
    /// is not. Only if there is none, the active one is shown again.
    fn show_active(&mut self, r: &mut TileRenderer) {
        if self.doc.is_visible(self.doc.active) {
            return;
        }
        if let Some(id) = self.doc.nearest_visible() {
            self.doc.active = id;
            r.use_layer(self.doc.rank(id));
            self.changes += 1;
            return;
        }
        let active = self.doc.active;
        if let Some(l) = self.doc.layer(active) {
            l.visible = true;
        }
        self.sync(r);
    }

    fn use_tool(&mut self, tool: Tool, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.land_change(r)?;
        // Taps with two tools do not belong together.
        (self.last_tap, self.again) = (None, false);
        self.let_go_table(true, r)?;
        self.end_typing(r)?;
        self.end_erasing(true, r)?;
        self.let_go(true, r)?;
        self.smoother = None;
        self.line = None;
        self.arrow = None;
        self.finish(r)?;
        self.select.cancel(r);
        self.select.forget();
        r.overlay(None);
        if tool == Tool::Pipette && self.look.tool != Tool::Pipette {
            self.before = self.look.tool;
        }
        self.look.tool = tool;
        self.touched.forget();
        if tool != Tool::Ask {
            self.ask_at = None;
        }
        Ok(())
    }

    #[cfg(any(test, feature = "trial"))]
    pub fn pointer(&self) -> P {
        self.pointer
    }

    pub fn live_points(&self) -> usize {
        self.live.as_ref().map_or(0, |s| s.points.len())
    }

    fn world(&self, px: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|i| self.cam.center[i] + (px[i] - self.size[i] / 2.0) / self.cam.zoom)
    }

    /// The other way round.
    pub fn pixel(&self, p: P) -> P {
        [0, 1].map(|i| (p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0)
    }

    /// Keeps the world point under the pointer where it is.
    /// An open text keeps the coordinates as they are, so one could not zoom any farther. Whoever does that wants to look and
    /// not to write.
    fn leave_for(&mut self, factor: f64, r: &mut TileRenderer) -> anyhow::Result<()> {
        let zoom = self.cam.zoom * factor;
        // Farther in, letters of other depths would be missing.
        let (least, most) = (ZOOM_DRAWING[0], deep::DEEPER);
        if self.typing.is_some() && !self.pressed() && !(least..=most).contains(&zoom) {
            self.end_typing(r)?;
        }
        Ok(())
    }

    fn zoom_by(&mut self, factor: f64) {
        let before = self.world(self.pointer);
        self.cam.zoom *= factor;
        if self.drawing() {
            self.cam.zoom = self.cam.zoom.clamp(ZOOM_DRAWING[0], ZOOM_DRAWING[1]);
        }
        let after = self.world(self.pointer);
        for i in 0..2 {
            self.cam.center[i] += before[i] - after[i];
        }
    }

    /// Lets the renderer change to the coordinates of another depth. Between strokes only.
    pub fn travel(&mut self, r: &mut TileRenderer) {
        if !self.drawing() {
            if matches!(self.look.tool, Tool::Select | Tool::Hand) || self.glow.is_some() {
                r.overlay(None);
            }
            if r.travel(&mut self.cam) {
                self.select.update(r);
            }
        }
    }

    /// `px`: how far the content moves.
    fn pan_by(&mut self, px: P) {
        for (c, d) in self.cam.center.iter_mut().zip(px) {
            *c -= d / self.cam.zoom;
        }
    }

    /// Hears from the system whether as little as possible should move.
    pub fn keep_calm(&mut self, on: bool) {
        if on != self.calm {
            self.calm = on;
            self.refresh();
        }
    }

    /// Starts to another view. Views at very different depths have no coordinates in common that
    /// are exact enough, so between them it warps.
    fn fly(&mut self, place: Place, cam: Camera, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.end_typing(r)?;
        if self.drawing() {
            return Ok(());
        }
        r.overlay(None);
        let here = r.place().clone();
        let far = (here.depth - place.depth).abs() > 2;
        let at = if here.depth <= place.depth {
            here.clone()
        } else {
            place.clone()
        };
        let into = |p: &Place, c: Camera| {
            let map = p.to(&at);
            Camera {
                center: map.at(c.center),
                zoom: c.zoom / map.scale,
            }
        };
        let (from, to) = (into(&here, self.cam), into(&place, cam));
        let way = [0, 1].map(|i| (to.center[i] - from.center[i]) * from.zoom.min(to.zoom));
        let deeper =
            f64::from((place.depth - here.depth) * BITS) + (cam.zoom / self.cam.zoom).log2();
        let far = far
            || deeper.abs() > TOO_DEEP
            || way[0].hypot(way[1]) / self.size[0].max(1.0) > TOO_FAR * RISE.exp2();
        let calm = self.calm && !self.settings.fly;
        let warp = if calm {
            r.warp(0.0).then_some(GIVE_WAY)
        } else if far {
            r.warp(if deeper < 0.0 { -1.0 } else { 1.0 })
                .then_some(WARP)
        } else {
            // Perhaps one was still on its way when this began.
            r.warp_to(1.0);
            None
        };
        self.flight = Some(Flight {
            since: None,
            from,
            to,
            at,
            end: (place, cam),
            warp,
            begun: false,
        });
        if warp.is_some() {
            self.arrive(r);
        } else if far || calm {
            self.land(r);
        }
        Ok(())
    }

    /// Looks at where the flight is going to.
    fn arrive(&mut self, r: &mut TileRenderer) {
        if let Some(f) = &self.flight {
            r.visit(&f.end.0);
            self.cam = f.end.1;
            r.travel(&mut self.cam);
            self.select.update(r);
        }
    }

    /// What is seen is still on its way to where the view is already.
    pub fn warps(&self) -> bool {
        self.flight.as_ref().is_some_and(|f| f.warp.is_some())
    }

    /// Ends a flight where it was going to.
    pub fn land(&mut self, r: &mut TileRenderer) {
        if self.flight.is_none() {
            return;
        }
        r.overlay(None);
        if self.warps() {
            r.warp_to(1.0);
        } else {
            self.arrive(r);
        }
        self.flight = None;
    }

    /// The same in seconds, for others.
    pub fn time(&self) -> f64 {
        self.now
    }

    /// What time it is, for whatever comes before the next `tick`: a resting window has no frames.
    pub fn clock(&mut self, now: Instant) {
        self.now = self.seconds(now);
    }

    /// Lets a flight go on, and turns a stroke at whose end the pointer rests into a shape. Before
    /// every frame.
    pub fn tick(&mut self, now: Instant, r: &mut TileRenderer) {
        self.clock(now);
        self.hold(now);
        self.select.tick(self.now);
        if self.landing && !self.on_its_way() && !self.settles(r) {
            if let Err(e) = self.land_change(r) {
                eprintln!("what was drawn: {e:#}");
            }
            self.refresh();
        }
        self.fade_on(r);
        let Some(f) = &mut self.flight else { return };
        if f.warp.is_some() && !std::mem::replace(&mut f.begun, true) {
            // The first frame at another depth can take longer, and nothing of the way is to be lost for that.
            return;
        }
        let since = *f.since.get_or_insert(now);
        let t = now.saturating_duration_since(since).as_secs_f64() / f.warp.unwrap_or(FLIGHT);
        if t >= 1.0 {
            self.land(r);
            return;
        }
        if f.warp.is_some() {
            r.warp_to(t);
            return;
        }
        let t = t * t * (3.0 - 2.0 * t);
        // Moves by equal parts of what is seen: the place between the views follows from the zoom.
        let (a, b) = (f.from.zoom, f.to.zoom);
        let way = [0, 1].map(|i| (f.to.center[i] - f.from.center[i]) * a.min(b));
        let screens = way[0].hypot(way[1]) / self.size[0].max(1.0);
        // Far away places are seen from higher up on the way.
        let rise = (screens / 1.5).max(1.0).log2().min(RISE) * (t * (1.0 - t) * 4.0);
        let zoom = (between(a.log2(), b.log2(), t) - rise).exp2();
        let share = if (a / b).log2().abs() < 0.05 || rise > 0.0 {
            t
        } else {
            (1.0 / a - 1.0 / between(a.log2(), b.log2(), t).exp2()) / (1.0 / a - 1.0 / b)
        };
        let center = [0, 1].map(|i| between(f.from.center[i], f.to.center[i], share));
        let map = f.at.to(r.place());
        self.cam = Camera {
            center: map.at(center),
            zoom: zoom / map.scale,
        };
        r.overlay(None);
        if r.travel(&mut self.cam) {
            self.select.update(r);
        }
    }

    fn go(&mut self, v: View, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.land(r);
        match v {
            View::All => {
                let all = self.chosen_or_all(r);
                let Some(shot) = Shot::new(&all, None) else {
                    return Ok(());
                };
                let (place, mut cam) = shot.view(self.size, ROOM_PT * self.scale);
                // A single dot does not fill the window.
                let here = r.place().depth;
                let up = f64::from((place.depth - here) * BITS).exp2();
                let most = (self.cam.zoom / up).max(f64::from(-place.depth * BITS).exp2() * 4.0);
                cam.zoom = cam.zoom.min(most.max(cam.zoom / 40.0));
                self.fly(place, cam, r)
            }
            View::Full => {
                let (place, center) = r.place().lead(self.cam.center, 0);
                self.fly(place, Camera { center, zoom: 1.0 }, r)
            }
        }
    }

    fn seconds(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.start).as_secs_f64()
    }

    /// Lets the live stroke go on from its last point with a new `Line`.
    fn begin_line(&mut self) {
        let pt = self.pt();
        self.line = self.live.as_ref().and_then(|s| {
            let from = s.points.last()?.map(f64::from);
            Some(Growing {
                line: Line::new([0.0; 2], f64::from(s.width) / pt),
                from,
                pt,
                before: s.points.len() - 1,
                forces: vec![(0.0, self.force())],
                last: [0.0; 2],
            })
        });
    }

    /// Draws the smoothed line up to the pointer.
    fn draw_line(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        // At another zoom, other distances count.
        let pt = self.pt();
        if (self.line.as_ref()).is_some_and(|g| !(0.7..1.4).contains(&(g.pt / pt))) {
            self.begin_line();
        }
        let (at, pressure) = (self.world(self.pointer), self.force());
        let (Some(g), Some(s)) = (&mut self.line, &mut self.live) else {
            return Ok(());
        };
        let to = [0, 1].map(|i| (at[i] - g.from[i]) / g.pt);
        let same = g.line.push(to);
        let point = |p: &[f64; 2]| [0, 1].map(|i| (g.from[i] + p[i] * g.pt) as f32);
        s.points.truncate(g.before + same);
        s.points.extend(g.line.out[same..].iter().map(point));
        if !s.pressure.is_empty() {
            let way = (to[0] - g.last[0]).hypot(to[1] - g.last[1]);
            let (long, before) = *g.forces.last().unwrap_or(&(0.0, pressure));
            // The sensor trembles more than a hand.
            let soft = before + (pressure - before) * (way / 14.0).min(1.0) as f32;
            if way > 0.0 {
                g.forces.push((long + way, soft));
                g.last = to;
            }
            s.pressure.truncate(g.before + same);
            let last = g.line.out.len() - 1;
            s.pressure.extend((same..=last).map(|i| {
                let at = if i == last {
                    long + way
                } else {
                    i as f64 * STEP
                };
                let k = g
                    .forces
                    .partition_point(|f| f.0 < at)
                    .min(g.forces.len() - 1);
                let (a, b) = (g.forces[k.saturating_sub(1)], g.forces[k]);
                let t = if b.0 > a.0 {
                    ((at - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                thickness(between(a.1.into(), b.1.into(), t))
            }));
        }
        self.drawn = self.drawn.min(g.before + same);
        self.making.same = self.making.same.min(g.before + same);
        if s.points.len() >= MAX_POINTS {
            self.split(r)?;
            self.begin_line();
        }
        Ok(())
    }

    /// Ends a stroke that became too long. Another one goes on from its last point.
    fn split(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let rest = self.live.as_ref().map(|s| Stroke {
            points: s.points.last().copied().into_iter().collect(),
            pressure: s.pressure.last().copied().into_iter().collect(),
            ..s.clone()
        });
        self.finish(r)?;
        (self.live, self.drawn) = (rest, 0);
        self.goes_on = true;
        Ok(())
    }

    /// Adds a point to the live stroke. px.
    fn draw_to(&mut self, px: [f64; 2], r: &mut TileRenderer) -> anyhow::Result<()> {
        let at = self.world(px).map(|v| v as f32);
        let force = self.force();
        let Some(s) = self.live.as_mut().filter(|s| s.points.last() != Some(&at)) else {
            return Ok(());
        };
        s.points.push(at);
        if !s.pressure.is_empty() {
            s.pressure.push(thickness(force.into()));
        }
        if s.points.len() == MAX_POINTS {
            self.split(r)?;
        }
        Ok(())
    }

    /// Lets a filtered stroke catch up with a pointer that rests.
    pub fn settle(&mut self, now: Instant, r: &mut TileRenderer) -> anyhow::Result<()> {
        let (t, to) = (self.seconds(now), self.pointer);
        if self.filter != Filter::None
            && let Some(f) = &mut self.smoother
        {
            let p = f.push(t, to);
            if (p[0] - to[0]).hypot(p[1] - to[1]) > 0.1 {
                self.draw_to(p, r)?;
            }
        }
        Ok(())
    }

    /// A pointer that rests at the end of a stroke asks for a neat shape.
    fn hold(&mut self, now: Instant) {
        let pt = self.pt();
        // Recordings and benchmarks draw what they drew.
        let plain = self.look.nib != Nib::Marker;
        let asked = self.line.is_some() && self.shaped.is_none() && plain;
        if !asked || now.saturating_duration_since(self.still.0) < HOLD {
            return;
        }
        let Some(s) = self.live.as_mut() else { return };
        let points: Vec<P> = s.points.iter().map(|p| p.map(f64::from)).collect();
        let shape = shapes::recognize(&points, pt);
        // Not again until the pointer has moved.
        self.still.0 = now + Duration::from_secs(3600);
        if let Some(shape) = shape {
            let mut morph = Morph::new(s);
            shapes::put(&shape, s);
            morph.turn_to(s);
            self.morph = Some((self.now, morph));
            let line = match &shape {
                Shape::Lines(c) if c.len() == 2 => Some(c[0]),
                _ => None,
            };
            self.shaped = Some(line);
            self.snaps = self.snaps.wrapping_add(1);
            self.line = None;
            self.drawn = 0;
            self.making.becomes_another();
        }
    }

    /// Everything that a new stroke has besides its line.
    /// `known`: what it was called while it was on its way. It may be in the file already, or others have seen it.
    fn finish_extra(&mut self, s: &mut Stroke, known: Option<Id>) {
        s.id = known.unwrap_or_else(|| self.doc.new_id());
        if self.doc.active.is_some() {
            s.set_extra(|e| e.layer = self.doc.active);
        }
    }

    // --- What happens softly ---

    /// Something of what was let go is still moving.
    fn on_its_way(&self) -> bool {
        let runs = |since: f64, long: f64| self.now - since < long;
        let line = self.morph.as_ref().is_some_and(|m| runs(m.0, SNAP));
        let swing = self.held.as_ref().and_then(|h| h.swing);
        let glide = self.arrow.as_ref().and_then(|p| p.glide);
        line || swing.is_some_and(|s| runs(s.0, SWING)) || glide.is_some_and(|g| runs(g.0, AIM))
    }

    /// A stroke as it will be on top of the active layer.
    fn as_newest(&mut self, mut s: Stroke, r: &mut TileRenderer) -> Drawn {
        self.finish_extra(&mut s, self.making.id);
        let key = r.keys_at_end(1, self.doc.rank(self.doc.active), true)[0];
        Drawn::new(r.place().clone(), s).with_key(key)
    }

    /// Puts what was let go, but is still on its way, into its place.
    pub fn land_change(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if !std::mem::take(&mut self.landing) {
            return Ok(());
        }
        if let Some(done) = self.end_settling(r) {
            return done;
        }
        if self.held.is_some() {
            return self.let_go(true, r);
        }
        if self.arrow.is_some() {
            return self.end_arrow(r);
        }
        self.finish(r)
    }

    /// Lets the next change of the picture come softly. `over`: like a hand that shades this box.
    fn soften(&mut self, over: Option<[f64; 4]>, long: f64, r: &mut TileRenderer) {
        r.soften(over);
        let after = f64::from(u8::from(self.settings.dark));
        self.fade = r.fading().map(|_| Fade {
            asked: self.now,
            since: None,
            long,
            dusk: [self.dusk, after],
        });
    }

    fn fade_on(&mut self, r: &mut TileRenderer) {
        let Some(f) = &mut self.fade else { return };
        let ready = r.fading();
        if ready == Some(true) || self.now - f.asked > PATIENCE {
            f.since.get_or_insert(self.now);
        }
        let t = f.since.map_or(0.0, |t| (self.now - t) / f.long);
        let gone = if ready.is_none() { 1.0 } else { ease(t) };
        self.dusk = between(f.dusk[0], f.dusk[1], gone);
        r.fade_to(gone);
        if gone >= 1.0 {
            self.fade = None;
        }
        self.look.dusk = self.dusk as f32;
    }

    /// Lets go of what the hand has pulled. False if there is nothing that could swing.
    fn begin_swing(&mut self) -> bool {
        let (to, pt, now) = (self.world(self.pointer), self.pt(), self.now);
        let Some(h) = &mut self.held else {
            return false;
        };
        let (Some(grab), Some(new)) = (&h.grab, &h.new) else {
            return false;
        };
        let way = [0, 1].map(|i| to[i] - h.from[i]);
        let long = way[0].hypot(way[1]);
        // A curve gives way like a string, something straight like a board.
        let most = if grab.is_curve() { 14.0 } else { 6.0 };
        let far = (long * 0.16).min(most * pt);
        if far < 0.8 * pt {
            return false;
        }
        self.landed = Some(h.old.changed(|s| *s = new.clone()));
        h.swing = Some((now, to, way.map(|v| v / long * far)));
        self.landing = true;
        true
    }

    /// What was pulled, while it swings.
    fn swung(&self, h: &Held, r: &TileRenderer) -> Option<Stroke> {
        let (since, at, by) = h.swing?;
        let part = swing((self.now - since) / SWING);
        let to = [0, 1].map(|i| at[i] + by[i] * part);
        let map = r.place().to(&h.old.place);
        Some(h.grab.as_ref()?.pulled(map.at(to)))
    }

    /// The ends of the arrow that is being drawn. It does not jump to what it points at.
    fn glided(&mut self, ends: [P; 2], aim: Option<u64>) -> [P; 2] {
        let now = self.now;
        let Some(p) = &mut self.arrow else {
            return ends;
        };
        let off = |a: [P; 2], b: [P; 2]| [0, 1].map(|e| [0, 1].map(|i| a[e][i] - b[e][i]));
        if p.aim.is_some_and(|a| a != aim) {
            p.glide = Some((now, off(p.shown, ends)));
        }
        p.aim = Some(aim);
        let left = p.glide.map_or(0.0, |g| 1.0 - ease((now - g.0) / AIM));
        if left <= 0.0 {
            p.glide = None;
        }
        let from = p.glide.map_or([[0.0; 2]; 2], |g| g.1);
        p.shown = [0, 1].map(|e| [0, 1].map(|i| ends[e][i] + from[e][i] * left));
        p.shown
    }

    /// Looks for arrows that hold on to what is chosen, before that is moved.
    fn find_along(&mut self, r: &mut TileRenderer) {
        self.along.clear();
        self.select.along.clear();
        if self.arrows.is_empty() || self.select.keys.is_empty() {
            return;
        }
        let own: HashSet<u64> = self.select.keys.iter().copied().collect();
        let all = r.document();
        let group = |d: &Drawn| d.stroke().extra().group;
        let moving: HashSet<Id> = all
            .iter()
            .filter(|d| own.contains(&d.key))
            .map(group)
            .filter(|g| g.is_some())
            .collect();
        let arrows: Vec<(&Drawn, Arrow)> = all
            .iter()
            .filter(|d| !own.contains(&d.key))
            .filter_map(|d| Some((d, d.stroke().extra().arrow?)))
            .filter(|(_, a)| moving.contains(&a.from) || moving.contains(&a.to))
            .collect();
        let mut members: HashMap<Id, Vec<u64>> = HashMap::new();
        for (_, a) in &arrows {
            members.extend([a.from, a.to].map(|g| (g, Vec::new())));
        }
        members.remove(&Id::NONE);
        for d in &all {
            if let Some(m) = members.get_mut(&group(d)) {
                m.push(d.key);
            }
        }
        let bodies: HashMap<Id, Option<Body>> = members
            .iter()
            .map(|(g, keys)| (*g, body(keys, r)))
            .collect();
        let end = |g: Id| (bodies.get(&g).cloned().flatten(), moving.contains(&g));
        self.along = arrows
            .into_iter()
            .map(|(d, a)| Along {
                arrow: d.clone(),
                ends: [end(a.from), end(a.to)],
            })
            .collect();
        self.select.along = self.along.iter().map(|a| a.arrow.key).collect();
    }

    /// These arrows, where they are at the moment.
    fn arrows_along(&self, r: &TileRenderer) -> Vec<Lines> {
        let Some(m) = self.select.moving() else {
            return Vec::new();
        };
        if !r.selection_shown() {
            return Vec::new();
        }
        let line = |a: &Along| {
            let s = self.arrow_along(a, &m, r.place());
            let p: Vec<P> = s.points.iter().map(|p| p.map(f64::from)).collect();
            let line = if s.is_dashed() {
                let all = s.dashes();
                all[..all.len() - 1].iter().map(shapes::shaft).collect()
            } else {
                vec![shapes::shaft(&s)]
            };
            Lines {
                runs: line.into_iter().chain([vec![p[2], p[1], p[4]]]).collect(),
                width: f64::from(s.width),
                color: s.color,
            }
        };
        self.along.iter().map(line).collect()
    }

    /// One of them if what it holds on to has moved like this, in the coordinates of `here`.
    fn arrow_along(&self, a: &Along, m: &Motion, here: &Place) -> Stroke {
        let s = a.arrow.stroke();
        let map = a.arrow.place.to(here);
        let ends = [0, 1].map(|i| {
            let (b, moves) = &a.ends[i];
            let b = b.as_ref().map(|b| {
                if *moves {
                    b.moved(|p| m.at(p))
                } else {
                    b.clone()
                }
            });
            (map.at(s.points[i].map(f64::from)), b)
        });
        let width = f64::from(s.width) * map.scale;
        let room = shapes::room(width);
        let (points, handles) = self.pointed(ends, Bend::of(s), width, room);
        Stroke {
            points,
            handles,
            width: width as f32,
            ..s.clone()
        }
    }

    // --- What is inside of shapes ---

    /// Of what is chosen, or of what lines go around at the pointer.
    fn fill(&mut self, what: Inside, r: &mut TileRenderer) -> anyhow::Result<()> {
        let spot = if self.select.keys.is_empty() {
            let (at, pt) = (self.world(self.pointer), self.pt());
            let half = self.size.map(|v| v / self.cam.zoom / 2.0);
            let c = self.cam.center;
            let view = [
                c[0] - half[0],
                c[1] - half[1],
                c[0] + half[0],
                c[1] + half[1],
            ];
            select::spot(at, view, pt, r)
        } else {
            None
        };
        let found = match &spot {
            Some(select::Spot::Stroke(k)) => r.drawn(*k).map(|d| d.stroke().extra().fill),
            Some(select::Spot::Between(..)) => Some(None),
            None => self.select.fill,
        };
        // The first one says what comes next for all.
        let Some(first) = found else { return Ok(()) };
        let hatch = match (what, first) {
            (Inside::Nothing, _) => None,
            (Inside::Color, _) | (Inside::Next, None) => Some(false),
            (Inside::Hatching, _) => Some(true),
            (Inside::Next, Some(f)) => (!f.hatch).then_some(true),
        };
        let new = |_: [u8; 4], old: Option<Fill>| {
            let color = old.or(first).and_then(|f| f.color);
            hatch.map(|hatch| Fill { hatch, color })
        };
        match spot {
            Some(select::Spot::Stroke(k)) => self.fill_with(vec![k], |d| new(d.0, d.1), r),
            Some(select::Spot::Between(outline, by)) => match hatch {
                Some(hatch) => self.fill_between(outline, by, hatch, r).map(|_| ()),
                None => Ok(()),
            },
            None => {
                let whole = |d: Drawn| select::can_be_filled(d.stroke());
                let any = self
                    .select
                    .keys
                    .iter()
                    .filter_map(|&k| r.drawn(k))
                    .any(whole);
                if let (false, Some(hatch)) = (any, hatch) {
                    let Some((outline, by)) = select::figure(&self.select.keys, r) else {
                        return Ok(());
                    };
                    let new = self.fill_between(outline, by, hatch, r)?;
                    // It belongs to what is chosen, so the panel shows it and can change it.
                    let mut keys = self.select.keys.clone();
                    keys.extend(new);
                    self.select.set(keys, r);
                    return Ok(());
                }
                self.fill_chosen(r, new)
            }
        }
    }

    /// Color that belongs to no single line: a stroke that shows only what is inside of it, below all lines. `by`: a line
    /// beside it, whose color it has.
    fn fill_between(
        &mut self,
        outline: Vec<P>,
        by: u64,
        hatch: bool,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Option<u64>> {
        let Some(new) = self.filled_between(&outline, by, hatch, None, r) else {
            return Ok(None);
        };
        let key = new.key;
        let b = bench_core::cull::bbox(new.stroke()).map(f64::from);
        self.soften(Some(b), SHADE, r);
        let mut step = Step::default();
        self.put(&mut step, Vec::new(), vec![new], r)?;
        self.note(step, r);
        Ok(Some(key))
    }

    /// That stroke. `color`: None is like the line.
    fn filled_between(
        &mut self,
        outline: &[P],
        by: u64,
        hatch: bool,
        color: Option<[u8; 3]>,
        r: &mut TileRenderer,
    ) -> Option<Drawn> {
        let line = r.drawn(by)?;
        let scale = line.place.to(r.place()).scale;
        let [red, green, blue, _] = line.stroke().color;
        let [red, green, blue] = color.unwrap_or([red, green, blue]);
        let mut points: Vec<[f32; 2]> = outline.iter().map(|p| p.map(|v| v as f32)).collect();
        points.extend(points.first().copied());
        let mut s = Stroke {
            points,
            width: (f64::from(line.stroke().width) * scale) as f32,
            color: [red, green, blue, 0],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: self.doc.new_id(),
            extra: None,
        };
        shapes::straighten(&mut s);
        let layer = line.stroke().extra().layer;
        s.set_extra(|e| {
            e.layer = layer;
            e.fill = Some(Fill {
                hatch,
                color: Some([red, green, blue]),
            });
        });
        let key = self.below_ink(&s, layer, r);
        Some(Drawn::new(r.place().clone(), s).with_key(key))
    }

    fn fill_chosen(
        &mut self,
        r: &mut TileRenderer,
        f: impl Fn([u8; 4], Option<Fill>) -> Option<Fill>,
    ) -> anyhow::Result<()> {
        let mut keys = self.select.keys.clone();
        keys.retain(|&k| (r.drawn(k)).is_some_and(|d| select::can_be_filled(d.stroke())));
        self.fill_with(keys, |(line, fill)| f(line, fill), r)
    }

    /// `f` gets the color of a line and what is inside of it.
    fn fill_with(
        &mut self,
        keys: Vec<u64>,
        f: impl Fn(([u8; 4], Option<Fill>)) -> Option<Fill>,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for d in keys.iter().filter_map(|&k| r.drawn(k)) {
            let s = d.stroke();
            let old = s.extra().fill;
            let new = f((s.color, old));
            if new != old {
                // Color without a line is nothing without its color.
                if new.is_some() || !select::only_fill(s) {
                    after.push(with(&d, |e| e.fill = new));
                }
                before.push(d);
            }
        }
        if before.is_empty() {
            return Ok(());
        }
        let over = r.bounds(&keys_of(&before));
        self.soften(over, SHADE, r);
        let mut step = Step {
            angles: [self.select.angle; 2],
            ..Step::default()
        };
        self.put(&mut step, before, after, r)?;
        self.note(step, r);
        Ok(())
    }

    // --- Arrows ---

    /// What an arrow can hold on to here: the smallest thing around this place.
    fn target(&self, at: P, r: &mut TileRenderer) -> Option<u64> {
        let near = 4.0 * self.pt();
        let most = [0, 1].map(|i| self.size[i] / self.cam.zoom * 0.9);
        let view = [at[0] - near, at[1] - near, at[0] + near, at[1] + near];
        let size = |s: &Stroke| {
            let b = bench_core::cull::bbox(s).map(f64::from);
            [b[2] - b[0], b[3] - b[1]]
        };
        let found = r.look(&view);
        let found = found.into_iter().map(|(k, s)| (k, size(s)));
        let mut found: Vec<(u64, P)> = found.collect();
        found.retain(|&(k, size)| {
            let fits = size[0] < most[0] && size[1] < most[1];
            let plain = r
                .drawn(k)
                .is_some_and(|d| d.stroke().extra().arrow.is_none() && d.stroke().color[3] == 255);
            // In a corner of the box around a circle there is nothing yet.
            let there = || r.drawn(k).is_some_and(|d| select::is_at(&d, at, near, r));
            fits && plain && there()
        });
        // A text in a box: the box is meant.
        let is_text = |k: u64| {
            r.drawn(k)
                .is_some_and(|d| d.stroke().extra().text.is_some())
        };
        if found.iter().any(|f| !is_text(f.0)) {
            found.retain(|f| !is_text(f.0));
        }
        let area = |s: &P| s[0] * s[1];
        found.sort_by(|a, b| area(&a.1).total_cmp(&area(&b.1)));
        found.first().map(|f| f.0)
    }

    /// The box around a stroke and its group.
    fn box_of(&self, key: u64, r: &mut TileRenderer) -> Option<[f64; 4]> {
        let group = r.drawn(key)?.stroke().extra().group;
        if group.is_none() {
            return r.bounds(&[key]);
        }
        let keys = select::members(&HashSet::from([group]), r);
        r.bounds(&keys)
    }

    /// The lines of a stroke and its group, for an arrow.
    fn body_of(&self, key: u64, r: &mut TileRenderer) -> Option<Body> {
        let group = r.drawn(key)?.stroke().extra().group;
        if group.is_none() {
            return body(&[key], r);
        }
        let keys = select::members(&HashSet::from([group]), r);
        body(&keys, r)
    }

    fn arrow_stroke(&self, ends: [P; 2]) -> Stroke {
        let pt = self.pt();
        let pen = self.settings.pens[0];
        let width = WIDTHS_PT[pen.width] * pt;
        let mut s = Stroke {
            points: shapes::arrow(ends[0], ends[1], width, pt),
            width: width as f32,
            color: pen.color,
            pressure: Vec::new(),
            curve: false,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        shapes::straighten(&mut s);
        if self.settings.dashed {
            s.set_extra(|e| e.arrow = Some(Arrow::default()));
            s.set_dashed(true);
        }
        s
    }

    /// Where the arrow that is being drawn begins and ends, and what it points at.
    fn pulled(&self, r: &mut TileRenderer) -> Option<([P; 2], Option<u64>)> {
        let p = self.arrow.as_ref()?;
        if p.done.is_some() {
            return p.done;
        }
        let to = self.world(self.pointer);
        let aim = self.target(to, r).filter(|k| p.of != Some(*k));
        let from = p.of.and_then(|k| self.body_of(k, r));
        let at = aim.and_then(|k| self.body_of(k, r));
        let width = WIDTHS_PT[self.settings.pens[0].width] * self.pt();
        let ends = shapes::ends(&(p.from, from), &(to, at), shapes::room(width));
        Some((ends, aim))
    }

    /// Otherwise it was only a tap.
    fn is_long(&self, [a, b]: [P; 2]) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) >= 6.0 * self.pt()
    }

    fn end_arrow(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some((ends, aim)) = self.pulled(r) else {
            return Ok(());
        };
        self.landing = false;
        let landed = self.landed.take();
        let of = self.arrow.take().and_then(|p| p.of);
        r.overlay(None);
        if !self.is_long(ends) {
            return Ok(());
        }
        // What it holds on to is known by its group.
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let link = Arrow {
            from: self.group_of(of, &mut before, &mut after, r),
            to: self.group_of(aim, &mut before, &mut after, r),
        };
        let mut step = Step::default();
        if !before.is_empty() {
            self.put(&mut step, before, after, r)?;
        }
        let mut s = self.arrow_stroke(ends);
        self.finish_extra(&mut s, landed.map(|d| d.id()).or(self.making.id));
        self.making.is_done();
        s.set_extra(|e| e.arrow = Some(link));
        self.arrows.insert(s.id);
        self.touched.drew(vec![s.id], false);
        let key = r.finish_live(s)?;
        step.add(Vec::new(), r.drawn(key).into_iter().collect());
        self.note(step, r);
        Ok(())
    }

    /// Lets the arrows follow what they hold on to after a step has moved it.
    fn pull_along(
        &mut self,
        who: u16,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if self.arrows.is_empty() {
            return Ok(());
        }
        let mut own: HashSet<u64> = step.strokes(1).map(|d| d.key).collect();
        if own.is_empty() {
            return Ok(());
        }
        // One that only has another color or another word has not moved.
        for p in &step.pieces {
            if let [Some(a), Some(b)] = &p.was
                && b.stroke().extra().arrow.is_some()
                && a.stroke().points == b.stroke().points
                && a.place.to(r.place()).at([0.0; 2]) == b.place.to(r.place()).at([0.0; 2])
            {
                own.remove(&b.key);
            }
        }
        let groups = groups_of(step.strokes(1));
        let (mut old, mut new) = (Vec::new(), Vec::new());
        let (mut bound, mut free) = (Vec::new(), Vec::new());
        for (d, a) in self.arrows_there(r) {
            let (moved, held) = (
                own.contains(&d.key),
                [a.from, a.to].map(|g| groups.contains(&g)),
            );
            // Moved alone, it lets go of what stays.
            if moved && held != [a.from.is_some(), a.to.is_some()] {
                let link = Arrow {
                    from: if held[0] { a.from } else { Id::NONE },
                    to: if held[1] { a.to } else { Id::NONE },
                };
                free.push(with(&d, |e| e.arrow = Some(link)));
                bound.push(d);
            } else if !moved && held.contains(&true) {
                new.extend(self.pointed_anew(&d, a, r));
                old.push(d);
            }
        }
        if !free.is_empty() {
            self.put_for(who, step, bound, free, r)?;
        }
        self.pull_words(&mut old, &mut new, r);
        if old.len() == new.len() && !old.is_empty() {
            self.put_for(who, step, old, new, r)?;
        }
        Ok(())
    }

    /// The word beside an arrow stays beside its middle.
    fn pull_words(&self, old: &mut Vec<Drawn>, new: &mut Vec<Drawn>, r: &mut TileRenderer) {
        if old.len() != new.len() || old.iter().all(|d| d.stroke().extra().group.is_none()) {
            return;
        }
        let all = r.document();
        for i in 0..old.len() {
            let own = words_beside(&old[i], &all);
            if own.is_empty() {
                continue;
            }
            let here = r.place().clone();
            let middle = |d: &Drawn| d.place.to(&here).at(shapes::at(d.stroke(), 0.5));
            let (from, to) = (middle(&old[i]), middle(&new[i]));
            let by = [to[0] - from[0], to[1] - from[1]];
            new.extend(TileRenderer::shifted(&own, by, &here));
            old.extend(own);
        }
    }

    /// Arrows that hold on to something of which a step has left nothing go with it, and the word beside each.
    fn drop_along(
        &mut self,
        who: u16,
        step: &mut Step,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if self.arrows.is_empty() {
            return Ok(());
        }
        // What only gets into another group is still there.
        let stay: HashSet<Id> = step.strokes(1).map(Drawn::id).collect();
        let mut gone = groups_of(step.strokes(0).filter(|d| !stay.contains(&d.id())));
        if gone.is_empty() {
            return Ok(());
        }
        let holds = |a: &Arrow, gone: &HashSet<Id>| gone.contains(&a.from) || gone.contains(&a.to);
        let mut arrows = self.arrows_there(r);
        arrows.retain(|(d, a)| holds(a, &gone) && !d.stroke().extra().locked);
        if arrows.is_empty() {
            return Ok(());
        }
        // There can be more in a group than what was taken away, also in a layer that is not shown.
        let all = r.document();
        let left = groups_of(all.iter().chain(&self.hidden));
        gone.retain(|g| !left.contains(g));
        arrows.retain(|(_, a)| holds(a, &gone));
        let mut before = Vec::new();
        for (d, _) in arrows {
            before.extend(words_beside(&d, &all));
            before.push(d);
        }
        before.retain(|d| !d.stroke().extra().locked);
        if !before.is_empty() {
            self.put_for(who, step, before, Vec::new(), r)?;
        }
        Ok(())
    }

    /// See `Act::CloseWord`. One step of the person.
    fn close_word(&mut self, group: Id, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some(typed) = self.typed.get(&group).filter(|_| !self.drawing()) else {
            return Ok(());
        };
        if typed.stays {
            let me = self.number();
            if let Some(t) = self.typed.get_mut(&group) {
                // Nobody is named in it any more.
                (t.by, t.turn) = (me, t.turn + 1);
                t.text.clear();
            }
            self.says += 1;
            return Ok(());
        }
        let own: HashSet<Id> = typed.ids.iter().copied().collect();
        let is = |d: &Drawn| own.contains(&d.id()) && !d.stroke().extra().locked;
        let before: Vec<Drawn> = r.document().into_iter().filter(is).collect();
        if before.is_empty() {
            return Ok(());
        }
        if before.iter().any(|d| self.select.keys.contains(&d.key)) {
            self.select.set(Vec::new(), r);
        }
        let mut step = Step::default();
        self.put(&mut step, before, Vec::new(), r)?;
        self.drop_along(self.doc.me, &mut step, r)?;
        self.note(step, r);
        Ok(())
    }

    /// All arrows that are shown, bottom first.
    fn arrows_there(&mut self, r: &mut TileRenderer) -> Vec<(Drawn, Arrow)> {
        let ids: Vec<Id> = self.arrows.iter().copied().collect();
        let all = ids.into_iter().filter_map(|id| self.find_shown(id, r));
        let arrow = |d: Drawn| d.stroke().extra().arrow.map(|a| (d, a));
        let mut all: Vec<(Drawn, Arrow)> = all.filter_map(arrow).collect();
        all.sort_by_key(|a| a.0.key);
        all
    }

    /// The points and handles of an arrow between places, or the boxes around what it holds on to.
    fn pointed(
        &self,
        ends: [shapes::End; 2],
        bend: Bend,
        width: f64,
        room: f64,
    ) -> (Vec<[f32; 2]>, Vec<[f32; 4]>) {
        let pt = self.pt();
        let ends = bend.ends(&ends[0], &ends[1], room);
        bend.arrow(ends, width, pt.min(width / 2.0))
    }

    /// An arrow between where its things are now.
    fn pointed_anew(&self, d: &Drawn, a: Arrow, r: &mut TileRenderer) -> Option<Drawn> {
        let s = d.stroke();
        let map = d.place.to(r.place());
        let end = |i: usize| s.points.get(i).map(|p| map.at(p.map(f64::from)));
        let (from, to) = (end(0)?, end(1)?);
        let mut held = |g: Id| {
            g.is_some().then(|| {
                let keys = select::members(&HashSet::from([g]), r);
                body(&keys, r)
            })?
        };
        let ends = [(from, held(a.from)), (to, held(a.to))];
        let width = f64::from(s.width) * map.scale;
        // The thin arrows of a form would touch the words that they lead to.
        let far = if s.color == orders::FORM { 3.0 } else { 1.0 };
        let room = shapes::room(width) * far;
        let (points, handles) = self.pointed(ends, Bend::of(s), width, room);
        let new = Stroke {
            points,
            handles,
            width: width as f32,
            ..s.clone()
        };
        let mut new = Drawn::new(r.place().clone(), new);
        new.key = d.key;
        Some(new)
    }

    // --- What the panels ask for ---

    pub fn act(&mut self, a: Act, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.land_change(r)?;
        // What is being written gets a form, and one goes on writing.
        let forms = matches!(a, Act::Bend(s) if s != TextShape::Along);
        if !forms && !matches!(a, Act::Type(..) | Act::Took(_) | Act::NextCard | Act::Ask) {
            self.end_typing(r)?;
        }
        if self.pressed() {
            return Ok(());
        }
        match a {
            Act::AddLayer => self.change_doc(Step::default(), r, Doc::add_layer),
            Act::UseLayer(id) => {
                self.doc.active = id;
                r.use_layer(self.doc.rank(id));
                self.changes += 1;
            }
            Act::ShowLayer(id, on) => {
                if let Some(l) = self.doc.layer(id) {
                    l.visible = on;
                }
                self.sync(r);
                self.changes += 1;
            }
            Act::MoveLayer(id, up) => {
                self.change_doc(Step::default(), r, |d| d.move_layer(id, up));
            }
            Act::RemoveLayer(id) if self.doc.layers.len() > 1 => {
                if let Some(l) = self.doc.layer(id) {
                    l.visible = true;
                }
                self.sync(r);
                let mut gone = r.document();
                gone.retain(|d| d.stroke().extra().layer == id);
                let mut step = Step::default();
                self.put(&mut step, gone, Vec::new(), r)?;
                self.change_doc(step, r, |d| d.remove_layer(id));
            }
            Act::RemoveLayer(_) => {}
            Act::IntoLayer(id) => {
                let rank = self.doc.rank(id);
                self.edit(r, None, |r, old| {
                    let keys = r.keys_at_end(old.len(), rank, true);
                    let new = old
                        .iter()
                        .zip(keys)
                        .map(|(d, key)| with(d, |e| e.layer = id).with_key(key));
                    new.collect()
                })?;
                if !self.doc.is_visible(id) {
                    self.sync(r);
                }
            }
            Act::NameLayer(id, name) => {
                self.change_doc(Step::default(), r, |d| {
                    if let Some(l) = d.layer(id).filter(|_| !name.trim().is_empty()) {
                        l.name = name.trim().into();
                    }
                });
            }
            Act::AddMark => {
                self.land(r);
                let mark = Mark {
                    id: self.doc.new_id(),
                    name: self.doc.new_mark_name(),
                    at: r.place().clone(),
                    cam: self.cam,
                };
                self.change_doc(Step::default(), r, |d| d.marks.push(mark));
            }
            Act::GoToMark(i) => {
                if let Some(m) = self.doc.marks.get(i).cloned() {
                    self.fly(m.at, m.cam, r)?;
                }
            }
            Act::Search => {
                self.land(r);
                self.looked_from = Some((r.place().clone(), self.cam, false));
                self.entries = Some(self.findable(r));
            }
            Act::LookAt(kind, sure) => self.look_at(kind, sure, r)?,
            Act::EndSearch(stay) => {
                let from = self.looked_from.take();
                if let Some((place, cam, true)) = from.filter(|_| !stay) {
                    self.glow = None;
                    self.fly(place, cam, r)?;
                } else {
                    self.leave_glow();
                }
            }
            Act::RemoveMark(i) if i < self.doc.marks.len() => {
                self.change_doc(Step::default(), r, |d| drop(d.marks.remove(i)));
            }
            Act::RemoveMark(_) => {}
            Act::GoTo(who) => self.go_to(who, r)?,
            Act::GoToNew(way) => self.go_to_new(way, r)?,
            Act::HideOthers(on) => self.others.hidden = on,
            // There is one for all.
            Act::OpenTable if self.visit.is_some() => self.go_to_table(r)?,
            Act::OpenTable if !self.calls => {}
            Act::OpenTable => self.open_table(r),
            Act::CloseTable => self.close_table(),
            Act::LetIn(name, yes) => self.let_in(&name, yes),
            Act::MayLoad(address, yes) => self.may_load(&address, yes),
            Act::AgentsAuto(on) => {
                self.settings.auto = on;
                if let (true, Some((_, address))) = (on, self.loading()) {
                    self.may_load(&address, true);
                }
            }
            Act::AgentsTalk(on) => self.settings.talk = on,
            Act::Fly(on) => self.settings.fly = on,
            Act::AgentsThorough(on) => self.settings.thorough = on,
            Act::AgentsBy(by) => self.settings.by = by,
            Act::Took(n) => {
                if let Some(s) = self.typing.as_mut().and_then(|t| t.shared.as_mut()) {
                    s.took(n);
                }
            }
            Act::EndTyping => self.end_typing(r)?,
            Act::Ask => self.send_question(r)?,
            Act::Question(text) => self.ask_agents(&text, r)?,
            Act::NextCard => self.next_card(r)?,
            Act::IntoCards => self.into_cards(r)?,
            Act::Bend(shape) => self.shape_texts(shape, r)?,
            Act::CloseWord(group) => self.close_word(group, r)?,
            Act::TakeBack => self.take_back_others(),
            Act::MoveMark(i, up) => {
                self.change_doc(Step::default(), r, |d| d.move_mark(i, up));
            }
            Act::NameMark(i, name) => {
                self.change_doc(Step::default(), r, |d| {
                    let mark = d.marks.get_mut(i);
                    if let Some(m) = mark.filter(|_| !name.trim().is_empty()) {
                        m.name = name.trim().into();
                    }
                });
            }
            Act::Pattern(p) => {
                self.soften(None, FADE, r);
                self.change_doc(Step::default(), r, |d| d.pattern = p);
                self.show_paper(r);
            }
            Act::Dark(on) => {
                self.soften(None, FADE, r);
                self.settings.dark = on;
                let after = f64::from(u8::from(on));
                match &mut self.fade {
                    Some(f) => f.dusk[1] = after,
                    None => self.dusk = after,
                }
                self.show_paper(r);
            }
            Act::Type(text, anchor, focus) => self.write(&text, anchor, focus, r)?,
            Act::BringTo(at) => self.brought_to = Some(at),
            Act::Image(data, at_pointer) => self.add_image(data, at_pointer, r)?,
            Act::PasteText(text, at_pointer) => {
                self.land(r);
                self.travel(r);
                self.use_tool(Tool::Text, r)?;
                let place = self.place_for(at_pointer);
                let old = std::mem::replace(&mut self.pointer, place);
                // Beside others, not into one.
                let found = self.world(self.pointer);
                if self.text_at(found, r).is_some() {
                    self.pointer[1] += 60.0 * self.scale;
                }
                self.refresh();
                self.begin_typing(r)?;
                self.pointer = old;
                self.write(&text.replace("\r\n", "\n"), text.len(), text.len(), r)?;
                self.pasting = true;
                let done = self.end_typing(r);
                self.pasting = false;
                done?;
                self.choose_last(r)?;
            }
        }
        self.refresh();
        Ok(())
    }

    /// Chooses what was added last, so that it can be moved at once.
    fn choose_last(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let last = self.history.of(self.doc.me, 0).last();
        let keys = last.map(|s| s.strokes(1).map(|d| d.key).collect());
        self.use_tool(Tool::Select, r)?;
        self.select.set(keys.unwrap_or_default(), r);
        Ok(())
    }

    fn add_image(
        &mut self,
        data: Arc<ImageData>,
        at_pointer: bool,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        self.land(r);
        self.travel(r);
        self.show_active(r);
        let px = [data.width, data.height].map(f64::from);
        let most = self.size.map(|v| v * 0.7);
        let by = (most[0] / px[0]).min(most[1] / px[1]).min(1.0) / self.cam.zoom;
        let place = self.place_for(at_pointer);
        let middle = self.world(place);
        let mut s = picture(data, middle, px.map(|v| v * by / 2.0));
        self.finish_extra(&mut s, None);
        let key = r.finish_live(s)?;
        let mut step = Step::default();
        step.add(Vec::new(), r.drawn(key).into_iter().collect());
        self.note(step, r);
        self.choose_last(r)
    }

    /// Takes the color at the pointer.
    fn pick_color(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let at = self.world(self.pointer);
        let (key, inside) = select::topmost(at, self.pt(), r).unzip();
        let color = key.and_then(|k| r.drawn(k)).and_then(|d| {
            let s = d.stroke();
            let Some(image) = s.image() else {
                let fill = s.extra().fill.filter(|_| inside == Some(true));
                let [r, g, b, a] = s.color;
                let [r, g, b] = fill.and_then(|f| f.color).unwrap_or([r, g, b]);
                return Some([r, g, b, a]);
            };
            // The pixel of an image.
            let p = r.place().to(&d.place).at(at);
            let at = |i: usize| s.points[i].map(f64::from);
            let (o, x, y) = (at(0), at(1), at(3));
            let part = |e: P| {
                let (u, q) = ([e[0] - o[0], e[1] - o[1]], [p[0] - o[0], p[1] - o[1]]);
                (u[0] * q[0] + u[1] * q[1]) / (u[0] * u[0] + u[1] * u[1])
            };
            let (w, h) = (image.data.width, image.data.height);
            let px = |t: f64, n: u32| ((t * f64::from(n)) as usize).min(n as usize - 1);
            let i = (px(part(y), h) * w as usize + px(part(x), w)) * 4;
            let c = image.data.rgba.get(i..i + 3)?;
            Some([c[0], c[1], c[2], 255])
        });
        let back = self.before;
        self.use_tool(back, r)?;
        if let Some(mut c) = color {
            let pen = self.look.pen();
            // The marker stays one that can be seen through, and the pen one that cannot.
            c[3] = if pen == MARKER { MARKERS[0][3] } else { 255 };
            self.settings.pens[pen].color = c;
        }
        Ok(())
    }

    pub fn handle(&mut self, at: Instant, e: Input, r: &mut TileRenderer) -> anyhow::Result<()> {
        // What is still on its way is there now.
        let looks = matches!(e, Input::Scroll(_) | Input::Wheel(_) | Input::Pinch(_));
        let waits = self.settling.is_some() && looks;
        if !waits && !matches!(e, Input::Move(_) | Input::Pressure(_) | Input::Also(_)) {
            self.land_change(r)?;
        }
        // Whoever moves the view takes over.
        if matches!(
            e,
            Input::Scroll(_) | Input::Wheel(_) | Input::Pinch(_) | Input::Pan(true)
        ) {
            if self.warps() {
                self.land(r);
            }
            self.flight = None;
        } else if !matches!(e, Input::Move(_) | Input::Pressure(_)) && self.flight.is_some() {
            self.land(r);
        }
        match e {
            Input::Move(p) => self.move_to(at, p, r)?,
            Input::Also(a) => self.select.also = a,
            Input::Pressure(p) => self.pressure = Some(p.clamp(0.0, 1.0)),
            Input::Primary(on) => {
                (self.speed, self.way) = (CALM, (0.0, Some(at)));
                if on {
                    self.press(at, r)?;
                } else {
                    self.release(at, r)?;
                    self.pressure = None;
                }
            }
            Input::Cancel => {
                (self.again, self.marking) = (false, None);
                self.let_go_table(false, r)?;
                self.end_erasing(false, r)?;
                self.let_go(false, r)?;
                self.smoother = None;
                self.line = None;
                self.goes_on = false;
                (self.shaped, self.morph) = (None, None);
                if self.arrow.take().is_some() {
                    r.overlay(None);
                }
                if self.live.take().is_some() {
                    r.cancel_live();
                }
                self.select.cancel(r);
            }
            // While drawing, it is the stroke under the pointer that is taken back.
            Input::Undo if self.pressed() => self.handle(at, Input::Cancel, r)?,
            Input::Undo => {
                self.end_typing(r)?;
                self.undo(self.doc.me, r)?;
            }
            Input::Redo if self.pressed() => {}
            Input::Redo => {
                self.end_typing(r)?;
                self.redo(self.doc.me, r)?;
            }
            Input::Use(tool) => {
                if tool != self.look.tool {
                    self.use_tool(tool, r)?;
                }
                self.select.folded = false;
            }
            Input::Pan(on) => self.panning = on,
            Input::Scroll(d) => self.pan_by(d.map(|d| d * self.scale)),
            Input::Wheel(n) => {
                self.leave_for(NOTCH.powf(n), r)?;
                self.zoom_by(NOTCH.powf(n));
            }
            Input::Pinch(d) => {
                self.leave_for((1.0 + d).max(0.1), r)?;
                self.zoom_by((1.0 + d).max(0.1));
            }
            Input::Delete
                if matches!(self.look.tool, Tool::Brush | Tool::Arrow | Tool::Hand)
                    && self.typing.is_none()
                    && !self.holds_table() =>
            {
                self.delete_touched(at, r)?;
            }
            // Not in the middle of a stroke or a move.
            _ if self.pressed() => {}
            _ => self.choose(at, e, r)?,
        }
        self.refresh();
        Ok(())
    }

    fn move_to(&mut self, at: Instant, p: P, r: &mut TileRenderer) -> anyhow::Result<()> {
        let from = std::mem::replace(&mut self.pointer, p);
        self.measure_speed(at, from, p);
        let still = self.still.1;
        if (still[0] - p[0]).hypot(still[1] - p[1]) > self.steady * self.scale {
            self.still = (at, p);
        }
        if let Some((_, q)) = self.last_tap
            && (q[0] - p[0]).hypot(q[1] - p[1]) > 8.0 * self.scale
        {
            // Whoever pulls does not tap.
            self.last_tap = None;
        }
        if self.marking.is_some() {
            self.mark_on();
            return Ok(());
        }
        if self.panning {
            self.pan_by([p[0] - from[0], p[1] - from[1]]);
        }
        if self.settling.is_some() {
            // It was let go.
            return Ok(());
        }
        self.pull(p, r)?;
        self.pull_bend(p);
        self.pull_table();
        if !self.pressed() {
            self.grip = self.grip_here(r);
        }
        if self.select.dragging() {
            let (at, pt) = (self.world(p), self.pt());
            self.select.drag(at, pt, r);
        }
        let to = self.world(p);
        if let Some(e) = &mut self.erasing {
            e.way.push(to);
        }
        if let (Some(Some(start)), Some(s)) = (self.shaped, &mut self.live) {
            // A straight line still follows the pointer.
            shapes::put(&Shape::Lines(vec![start, to]), s);
            self.drawn = 0;
        }
        self.draw_line(r)?;
        let t = self.seconds(at);
        if let Some(f) = &mut self.smoother {
            let p = f.push(t, p);
            self.draw_to(p, r)?;
        }
        Ok(())
    }

    fn press(&mut self, at: Instant, r: &mut TileRenderer) -> anyhow::Result<()> {
        if self.glow.take().is_some() {
            r.overlay(None);
        }
        self.still = (at, self.pointer);
        self.grip = self.grip_here(r);
        if let Some(grip) = self.grip {
            self.end_typing(r)?;
            self.travel(r);
            self.take_table(grip, r);
            return Ok(());
        }
        if self.typing.is_some() {
            // In the text, it moves the caret, elsewhere it ends the typing.
            if self.point_caret(at) {
                return Ok(());
            }
            self.end_typing(r)?;
            return Ok(());
        }
        self.travel(r);
        self.again = self.taps_again(at, r);
        self.last_tap = Some((at, self.pointer));
        self.taps = 1;
        match self.look.tool {
            Tool::Select => {
                self.select.cancel(r);
                self.select.press(self.world(self.pointer), self.pt());
                self.find_along(r);
            }
            Tool::Hand => self.take(r)?,
            Tool::Eraser => {
                self.end_erasing(true, r)?;
                self.erasing = Some(Erasing {
                    // A tap erases, too.
                    way: vec![self.world(self.pointer); 2],
                    gone: Vec::new(),
                    left: Vec::new(),
                    of: HashMap::new(),
                    image: None,
                    filled: None,
                });
            }
            Tool::Text | Tool::Card | Tool::Ask => self.begin_typing(r)?,
            Tool::Pipette => self.pick_color(r)?,
            Tool::Arrow => {
                self.making.ends();
                self.show_active(r);
                let from = self.world(self.pointer);
                let of = self.target(from, r);
                self.arrow = Some(Pull {
                    from,
                    of,
                    aim: None,
                    shown: [from; 2],
                    glide: None,
                    done: None,
                });
            }
            Tool::Brush => {
                self.finish(r)?;
                self.making.ends();
                self.show_active(r);
                self.shaped = None;
                let (pen, nib) = (self.settings.pens[self.look.pen()], self.look.nib);
                let widths = self.look.widths();
                let pressed = self.settings.pressure && nib != Nib::Marker;
                let mut s = Stroke {
                    points: vec![self.world(self.pointer).map(|v| v as f32)],
                    width: (widths[pen.width] * self.pt()) as f32,
                    color: pen.color,
                    pressure: if pressed {
                        vec![thickness(self.force().into())]
                    } else {
                        Vec::new()
                    },
                    curve: true,
                    handles: Vec::new(),
                    id: Id::NONE,
                    extra: None,
                };
                s.set_extra(|e| e.glow = nib == Nib::Glow);
                self.live = Some(s);
                self.drawn = 0;
                if self.filter == Filter::Line {
                    self.begin_line();
                } else {
                    let f = Smoother::new(self.filter, self.seconds(at), self.pointer);
                    self.smoother = Some(f);
                }
            }
        }
        Ok(())
    }

    fn release(&mut self, at: Instant, r: &mut TileRenderer) -> anyhow::Result<()> {
        if self.marking.take().is_some() {
            return Ok(());
        }
        if self.holds_table() {
            return self.let_go_table(true, r);
        }
        if self.opens_text(at, r)? {
            return Ok(());
        }
        if self.erasing.is_some() {
            return self.end_erasing(true, r);
        }
        if self.arrow.is_some() {
            let done = self.pulled(r);
            if let Some(p) = self.arrow.as_mut().filter(|p| p.glide.is_some()) {
                (p.done, self.landing) = (done, true);
                // Should the app end now, it holds on to nothing.
                let ends = done.map(|d| d.0).filter(|e| self.is_long(*e));
                let s = ends.map(|e| self.arrow_stroke(e));
                self.landed = s.map(|s| self.as_newest(s, r));
                return Ok(());
            }
            return self.end_arrow(r);
        }
        if self.begin_settling(at, r) {
            return Ok(());
        }
        if self.look.tool == Tool::Hand {
            if self.begin_swing() {
                return Ok(());
            }
            return self.let_go(true, r);
        }
        if self.look.tool == Tool::Select {
            let pt = self.pt();
            match self.select.release(pt, r) {
                Done::Move(m) => {
                    let keys = self.select.keys.clone();
                    let before = self.moved_from();
                    let after = self.after_motion(&keys, &m, r);
                    self.edit_held(r, Some(m.rotation), true, before, |_, _| after)?;
                }
                Done::Tap | Done::Nothing => {}
            }
            return Ok(());
        }
        self.line = None;
        // A filtered stroke still ends where the pointer was lifted.
        if self.smoother.take().is_some() {
            self.draw_to(self.pointer, r)?;
        }
        if let (Some(_), Some(s)) = (&self.morph, &self.live) {
            let mut s = s.clone();
            s.tidy();
            self.landed = Some(self.as_newest(s, r));
            (self.landing, self.shaped) = (true, None);
            return Ok(());
        }
        self.finish(r)
    }

    /// A press within so many points of the one before, and soon after it.
    fn taps_near(&self, at: Instant, most: f64) -> bool {
        let p = self.pointer;
        self.last_tap.is_some_and(|(t, q)| {
            let far = (p[0] - q[0]).hypot(p[1] - q[1]);
            far < most * self.scale && at.saturating_duration_since(t) < DOUBLE
        })
    }

    /// A press on a text, at the same place as the one before and soon after it. Only the eraser erases, and where one press
    /// is enough there is no second one.
    fn taps_again(&self, at: Instant, r: &mut TileRenderer) -> bool {
        let (p, tool) = (self.pointer, self.look.tool);
        if !matches!(tool, Tool::Hand | Tool::Select | Tool::Arrow | Tool::Brush) {
            return false;
        }
        let brush = tool == Tool::Brush;
        // Two dots beside each other may be meant.
        let (most, near) = if brush { (4.0, 12.0) } else { (8.0, 40.0) };
        self.taps_near(at, most)
            && self.text_near(self.world(p), near, r).is_some()
            && (!brush || self.was_dot(r))
    }

    /// Two taps on a text open it, whatever one holds. Whoever pulls after the first one moves it.
    fn opens_text(&mut self, at: Instant, r: &mut TileRenderer) -> anyhow::Result<bool> {
        let quick = |(t, _): &(Instant, P)| at.saturating_duration_since(*t) < DOUBLE;
        let taps = self.last_tap.as_ref().is_some_and(quick);
        if !std::mem::take(&mut self.again) || !taps {
            return Ok(false);
        }
        let brush = self.look.tool == Tool::Brush;
        // Nothing is left of both: the hand may have trembled, and the brush has drawn dots.
        self.handle(at, Input::Cancel, r)?;
        if brush {
            self.undo(self.doc.me, r)?;
            self.history.pop(self.doc.me, 1);
        }
        self.last_tap = None;
        self.use_tool(Tool::Text, r)?;
        self.begin_typing(r)?;
        Ok(true)
    }

    /// The last thing that was done here is a dot at the pointer.
    fn was_dot(&self, r: &TileRenderer) -> bool {
        let last = self.history.of(self.doc.me, 0).last();
        let Some([piece]) = last.map(|s| &s.pieces[..]) else {
            return false;
        };
        let [None, Some(d)] = &piece.was else {
            return false;
        };
        let (s, map) = (d.stroke(), d.place.to(r.place()));
        let near = |q: &[f32; 2]| {
            let q = self.pixel(map.at(q.map(f64::from)));
            (q[0] - self.pointer[0]).hypot(q[1] - self.pointer[1]) < 8.0 * self.scale
        };
        let drawn = s.extra().text.is_none() && s.extra().arrow.is_none() && s.image().is_none();
        drawn && s.points.iter().all(near)
    }

    /// What needs no pointer and does not happen while something is being drawn.
    fn choose(&mut self, at: Instant, e: Input, r: &mut TileRenderer) -> anyhow::Result<()> {
        // Colors and sizes also change the text that is being typed.
        if self.typing.is_some() {
            match e {
                Input::Color(_) | Input::Ink(_) | Input::Width(_) | Input::Size(_) => {
                    return self.restyle(e, r);
                }
                Input::Leave => return self.end_typing(r),
                _ => self.end_typing(r)?,
            }
        }
        let chosen = !self.select.keys.is_empty();
        let changes = matches!(
            e,
            Input::Cut
                | Input::Delete
                | Input::Color(_)
                | Input::Ink(_)
                | Input::Width(_)
                | Input::Group(_)
                | Input::Front(_)
                | Input::Nudge(_)
                | Input::Fill(_)
                | Input::FillColor(_)
                | Input::Dashed(_)
        );
        if chosen && self.select.locked && changes {
            return Ok(());
        }
        match e {
            Input::Go(v) => self.go(v, r)?,
            Input::Copy => self.copy(r),
            Input::Cut => {
                self.copy(r);
                self.edit(r, None, |_, _| Vec::new())?;
            }
            Input::Paste(at_pointer) => self.paste(at_pointer, r)?,
            Input::All => {
                self.use_tool(Tool::Select, r)?;
                let mut all = r.document();
                all.retain(|d| !d.stroke().extra().locked);
                self.select.set(keys_of(&all), r);
            }
            Input::Nudge(by) if chosen => {
                let m = Motion {
                    pivot: [0.0; 2],
                    rotation: 0.0,
                    scale: 1.0,
                    shift: by.map(|v| v * self.pt()),
                };
                self.edit(r, Some(0.0), |r, old| r.moved(&keys_of(old), &m))?;
                let now = self.seconds(at);
                self.history.join_quick(self.doc.me, Quick::Nudge, now);
            }
            Input::Nudge(_) => {}
            Input::Delete => self.edit(r, None, |_, _| Vec::new())?,
            Input::Leave => {
                if chosen {
                    self.select.set(Vec::new(), r);
                } else {
                    self.use_tool(Tool::Brush, r)?;
                }
            }
            Input::Nib(nib) => {
                self.settings.nib = nib;
                if !matches!(self.look.tool, Tool::Brush) {
                    self.use_tool(Tool::Brush, r)?;
                }
            }
            Input::Fill(what) => self.fill(what, r)?,
            Input::FillColor(i) => {
                let [red, green, blue, _] = COLORS[usize::from(i).min(COLORS.len() - 1)];
                self.fill_chosen(r, |line, fill| {
                    let own = Some([red, green, blue]).filter(|c| c[..] != line[..3]);
                    fill.map(|f| Fill { color: own, ..f })
                })?;
            }
            Input::Dashed(on) if chosen => {
                self.edit(r, None, |_, old| {
                    let new = |d: &Drawn| match d.stroke().extra().arrow {
                        Some(_) => d.changed(|s| s.set_dashed(on)),
                        None => d.clone(),
                    };
                    old.iter().map(new).collect()
                })?;
            }
            Input::Dashed(on) => self.settings.dashed = on,
            Input::UsePressure(on) => self.settings.pressure = on,
            Input::Parts(on) => self.settings.parts = on,
            Input::Size(i) if self.look.tool == Tool::Eraser => {
                self.settings.eraser = usize::from(i).min(ERASERS_PT.len() - 1);
            }
            Input::Width(up) if self.look.tool == Tool::Eraser => {
                let i = self.settings.eraser as i32 + if up { 1 } else { -1 };
                self.settings.eraser = i.clamp(0, ERASERS_PT.len() as i32 - 1) as usize;
            }
            // The eraser has none, so it is meant for the brush.
            Input::Color(_) | Input::Ink(_) if self.look.tool == Tool::Eraser => {
                self.use_tool(Tool::Brush, r)?;
                self.refresh();
                self.choose(at, e, r)?;
            }
            Input::Color(i) => {
                let i = usize::from(i).min(COLORS.len() - 1);
                if chosen {
                    // The one that is shown. Among other lines, those of a marker can still be seen through.
                    let [red, green, blue, own] = self.look.palette()[i];
                    let marker = own < 255;
                    self.recolor(r, |alpha| {
                        [red, green, blue, if marker { own } else { alpha }]
                    })?;
                } else {
                    let pen = self.look.pen();
                    self.settings.pens[pen].color = self.look.palette()[i];
                }
            }
            Input::Ink(c) => {
                let [red, green, blue, _] = c.to_be_bytes();
                let of = |alpha| [red, green, blue, alpha];
                if chosen {
                    self.recolor(r, of)?;
                    let now = self.seconds(at);
                    self.history.join_quick(self.doc.me, Quick::Ink, now);
                } else {
                    let pen = self.look.pen();
                    let alpha = if pen == MARKER { MARKERS[0][3] } else { 255 };
                    self.settings.pens[pen].color = of(alpha);
                }
            }
            Input::Width(up) if chosen => {
                let by = if up { THICKER } else { 1.0 / THICKER } as f32;
                self.edit(r, None, |_, old| {
                    let new = |d: &Drawn| d.changed(|s| s.width *= by);
                    old.iter().map(new).collect()
                })?;
            }
            Input::Width(up) => {
                let pen = &mut self.settings.pens[self.look.pen()];
                let i = pen.width as i32 + if up { 1 } else { -1 };
                pen.width = i.clamp(0, WIDTHS_PT.len() as i32 - 1) as usize;
            }
            Input::Size(i) => {
                let pen = self.look.pen();
                self.settings.pens[pen].width = usize::from(i).min(WIDTHS_PT.len() - 1);
            }
            Input::Group(on) => {
                let group = if on { self.doc.new_id() } else { Id::NONE };
                self.edit(r, None, |_, old| {
                    // A text stays one, and arrows keep what they hold on to only if it stays a group.
                    let new = |d: &Drawn| match &d.stroke().extra().text {
                        Some(_) if !on => d.clone(),
                        _ => with(d, |e| e.group = group),
                    };
                    old.iter().map(new).collect()
                })?;
                let keys = std::mem::take(&mut self.select.keys);
                self.select.set(keys, r);
            }
            Input::Lock(on) => {
                self.edit(r, None, |_, old| {
                    old.iter().map(|d| with(d, |e| e.locked = on)).collect()
                })?;
                // Nothing can be done with it any more, so it is not chosen either.
                let keys = std::mem::take(&mut self.select.keys);
                self.select.set(if on { Vec::new() } else { keys }, r);
            }
            Input::Front(front) => {
                let doc = self.doc.clone();
                self.edit(r, None, |r, old| {
                    let mut old = old.to_vec();
                    old.sort_by_key(|d| d.key);
                    // Everything stays in its layer.
                    let mut new = Vec::with_capacity(old.len());
                    for l in &doc.layers {
                        let own = |d: &&Drawn| d.stroke().extra().layer == l.id;
                        let count = old.iter().filter(own).count();
                        let keys = r.keys_at_end(new.len() + count, doc.rank(l.id), front);
                        let keys = keys.into_iter().skip(new.len());
                        let own: Vec<&Drawn> = old.iter().filter(own).collect();
                        new.extend(
                            own.into_iter()
                                .zip(keys)
                                .map(|(d, key)| d.clone().with_key(key)),
                        );
                    }
                    new
                })?;
            }
            _ => {}
        }
        Ok(())
    }

    /// `f` gets how opaque a stroke is.
    fn recolor(&mut self, r: &mut TileRenderer, f: impl Fn(u8) -> [u8; 4]) -> anyhow::Result<()> {
        self.edit(r, None, |_, old| {
            let new = |d: &Drawn| d.changed(|s| recolor(s, &f));
            old.iter().map(new).collect()
        })
    }

    fn finish(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        (self.landing, self.morph) = (false, None);
        let landed = self.landed.take();
        let Some(mut s) = self.live.take() else {
            return Ok(());
        };
        if let [p] = s.points[..] {
            // A dot: the shortest line that is not nothing at this zoom. `show_live` draws the same.
            s.points.push([p[0] + s.width * 0.01, p[1]]);
            if let [p] = s.pressure[..] {
                s.pressure.push(p);
            }
        }
        // Now, and not when it is saved: what is drawn later beside it, however deep, sees it like
        // this.
        s.tidy();
        self.finish_extra(&mut s, landed.map(|d| d.id()).or(self.making.id));
        self.making.is_done();
        let key = if s.color[3] < 255 {
            let key = self.below_ink(&s, self.doc.active, r);
            r.finish_live_at(s, key)?;
            key
        } else {
            r.finish_live(s)?
        };
        let new: Vec<Drawn> = r.drawn(key).into_iter().collect();
        self.know(&new);
        self.touched
            .drew(new.iter().map(Drawn::id).collect(), self.goes_on);
        if !(std::mem::take(&mut self.goes_on) && self.history.go_on(self.doc.me, new.clone())) {
            let mut step = Step::default();
            step.add(Vec::new(), new);
            self.note(step, r);
        }
        Ok(())
    }

    /// A marker goes below everything in its layer, as real ink would shine through it, but above the
    /// images that it touches.
    fn below_ink(&self, s: &Stroke, layer: Id, r: &mut TileRenderer) -> u64 {
        let view = bench_core::cull::bbox(s).map(f64::from);
        let images = r.look(&view).into_iter().filter(|l| l.1.image().is_some());
        let images: Vec<u64> = images.map(|l| l.0).collect();
        let own = |k: &&u64| {
            r.drawn(**k).is_some_and(|d| {
                let e = d.stroke().extra();
                e.layer == layer && e.text.is_none()
            })
        };
        match images.iter().rev().find(own) {
            Some(&k) => r.keys_of_pieces(k, 1)[0],
            None => r.keys_at_end(1, self.doc.rank(layer), false)[0],
        }
    }

    /// The eraser's ring, for a finger on the trackpad.
    fn eraser(&self) -> Stroke {
        let (at, pt) = (self.world(self.pointer), self.pt());
        let radius = self.eraser_pt() / 2.0 * pt;
        let circle = (0..=24).map(|k| {
            let (sin, cos) = (f64::from(k) / 24.0 * std::f64::consts::TAU).sin_cos();
            [at[0] + cos * radius, at[1] + sin * radius].map(|v| v as f32)
        });
        Stroke {
            points: circle.collect(),
            width: pt as f32,
            color: ERASER,
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        }
    }

    /// Shows the frame around what is chosen, the line that chooses, or the caret.
    pub fn show_choice(&self, r: &mut TileRenderer) {
        if self.holds_table() {
            r.above_with(&[], &[], &self.arrows_along(r));
        } else if self.typing.is_some() {
            if self.bending.is_none() {
                let (faces, lines) = self.caret();
                r.above(&faces, &lines);
            }
        } else if self.look.tool == Tool::Select {
            let (faces, lines) = self.select.shape(self.pt());
            r.above_with(&faces, &lines, &self.arrows_along(r));
        }
    }

    // --- Finding ---

    /// Places, layers with the uppermost first, and texts with the newest first.
    fn findable(&self, r: &mut TileRenderer) -> Vec<Entry> {
        let marks = self.doc.marks.iter().enumerate();
        let marks = marks.map(|(i, m)| Entry::new(Kind::Place(i), m.name.clone(), false));
        let layers = self.doc.layers.iter().rev();
        let layers = layers.map(|l| Entry::new(Kind::Layer(l.id), l.name.clone(), !l.visible));
        let mut out: Vec<Entry> = marks.chain(layers).collect();
        let shown = r.document();
        let all: Vec<&Drawn> = self.hidden.iter().chain(&shown).collect();
        let found = library::texts(all.iter().map(|d| d.stroke()));
        let mut found: Vec<(Vec<u64>, Id, Arc<str>)> = found
            .into_iter()
            .map(|(strokes, text)| {
                let layer = all[strokes[0]].stroke().extra().layer;
                let keys = strokes.iter().map(|&i| all[i].key).collect();
                (keys, layer, text.content.clone())
            })
            .collect();
        found.sort_by_key(|f| std::cmp::Reverse(f.0.last().map(|k| k & PLACE_BITS)));
        let several = self.doc.layers.len() > 1;
        out.extend(found.into_iter().map(|(keys, layer, content)| {
            let own = self.doc.layers.iter().find(|l| l.id == layer);
            let name = own.filter(|_| several).map(|l| l.name.clone());
            let hidden = own.is_some_and(|l| !l.visible);
            Entry::new(Kind::Text(keys, name), content.to_string(), hidden)
        }));
        out
    }

    /// Shows something in this drawing that was found before it was opened.
    pub fn visit(&mut self, name: &str, spot: &Spot, r: &mut TileRenderer) -> anyhow::Result<()> {
        // It can have changed since then, so the name counts more than the rest.
        let all = self.findable(r);
        let score = |e: &Entry| match (spot, &e.kind) {
            (Spot::Place(i), Kind::Place(k)) => Some(i == k),
            (Spot::Layer(i), Kind::Layer(k)) => Some(i == k),
            (Spot::Text(place, at), Kind::Text(keys, _)) => {
                let here = |d: &Drawn| {
                    let text = d.stroke().extra().text.as_ref();
                    keys.contains(&d.key) && d.place == *place && text.is_some_and(|t| t.at == *at)
                };
                let hidden = self.hidden.iter().any(here);
                Some(hidden || keys.iter().filter_map(|&k| r.drawn(k)).any(|d| here(&d)))
            }
            _ => None,
        };
        let named = all.iter().filter(|e| e.name == name);
        let named = named.filter_map(|e| score(e).map(|s| (s, e)));
        // Of equal ones the first.
        let mut best: Option<(bool, &Entry)> = None;
        for (exact, e) in named {
            if best.is_none_or(|b| exact && !b.0) {
                best = Some((exact, e));
            }
        }
        let Some((_, e)) = best else { return Ok(()) };
        self.look_at(e.kind.clone(), true, r)?;
        // Flying there would begin at a view that nobody has seen.
        self.land(r);
        self.leave_glow();
        Ok(())
    }

    fn leave_glow(&mut self) {
        if let Some(g) = &mut self.glow {
            g.until = Some(self.now + GLOW + 2.0 * GLOW_FADE);
        }
    }

    fn look_at(&mut self, kind: Kind, sure: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        if let Some(f) = &mut self.looked_from {
            f.2 = true;
        }
        // Confirmed after it was looked at: it is seen already, so nothing has to move.
        let seen = matches!((&kind, &self.glow), (Kind::Text(k, _), Some(g)) if *k == g.keys);
        let glow = self.glow.take().filter(|_| seen);
        r.overlay(None);
        let hidden = |b: &Self, f: &dyn Fn(&Drawn) -> bool| -> Vec<Drawn> {
            b.hidden.iter().filter(|d| f(d)).cloned().collect()
        };
        match kind {
            // Not here.
            Kind::Far(..) => {}
            Kind::Place(i) => {
                if let Some(m) = self.doc.marks.get(i).cloned() {
                    self.fly(m.at, m.cam, r)?;
                }
            }
            Kind::Layer(id) => {
                let own = |d: &Drawn| d.stroke().extra().layer == id;
                let mut all = hidden(self, &own);
                all.extend(r.document().into_iter().filter(own));
                if sure {
                    self.show_layer(id, r);
                    self.doc.active = id;
                    r.use_layer(self.doc.rank(id));
                    self.changes += 1;
                }
                if let Some(shot) = Shot::new(&all, None) {
                    let (place, cam) = self.view_beside(&shot, ROOM_PT, f64::MAX, sure);
                    self.fly(place, cam, r)?;
                }
            }
            Kind::Text(keys, _) => {
                let mut all = hidden(self, &|d| keys.contains(&d.key));
                if let Some(d) = all.first().filter(|_| sure) {
                    self.show_layer(d.stroke().extra().layer, r);
                }
                all.extend(keys.iter().filter_map(|&k| r.drawn(k)));
                if glow.is_some() {
                    self.glow = glow;
                    return Ok(());
                }
                let Some(shot) = Shot::new(&all, None) else {
                    return Ok(());
                };
                let place = shot.world();
                let d = &all[0];
                let em = d.stroke().extra().text.as_ref();
                let em = em.map_or([1.0, 0.0], |t| t.em);
                let em = f64::from(em[0]).hypot(em[1].into()) * d.place.to(place).scale;
                // As it is, if the letters can be read well, and otherwise so that they can.
                let now = self.cam.zoom / r.place().to(place).scale;
                let readable = (12.0..72.0).contains(&(em * now / self.scale));
                let zoom = if readable {
                    now
                } else {
                    24.0 * self.scale / em
                };
                let (place, cam) = self.view_beside(&shot, 2.0 * ROOM_PT, zoom, sure);
                self.fly(place, cam, r)?;
                self.glow = Some(Glow {
                    keys,
                    since: None,
                    until: None,
                });
            }
        }
        Ok(())
    }

    /// A view of something with `room` points around it, not larger than at `most`. While the search
    /// is open, beside its window, or below it if the window is narrow.
    fn view_beside(&self, shot: &Shot, room: f64, most: f64, closed: bool) -> (Place, Camera) {
        let taken = crate::search::beside(self.size[0] / self.scale);
        let left = taken.filter(|_| !closed).map_or(0.0, |v| v * self.scale);
        let free = [self.size[0] - left, self.size[1]];
        let (place, mut cam) = shot.view(free, room * self.scale);
        cam.zoom = cam.zoom.min(most);
        cam.center[0] -= left / 2.0 / cam.zoom;
        if taken.is_none() && !closed {
            cam.center[1] -= self.size[1] * 0.17 / cam.zoom;
        }
        (place, cam)
    }

    fn show_layer(&mut self, id: Id, r: &mut TileRenderer) {
        if let Some(l) = self.doc.layer(id).filter(|l| !l.visible) {
            l.visible = true;
            self.sync(r);
            self.changes += 1;
        }
    }

    /// Changes on its own.
    fn glows(&self) -> bool {
        self.glow.as_ref().is_some_and(|g| {
            let new = g.since.is_none_or(|t| self.now - t < GLOW_FADE);
            new || g.until.is_some()
        })
    }

    pub fn show_glow(&mut self, r: &mut TileRenderer) {
        let Some(g) = &mut self.glow else { return };
        let since = *g.since.get_or_insert(self.now);
        let left = g.until.map_or(1.0, |t| (t - self.now) / GLOW_FADE);
        if left <= 0.0 {
            self.glow = None;
            r.overlay(None);
            self.show_choice(r);
            self.show_hand(r);
            return;
        }
        let there = ((self.now - since) / GLOW_FADE).clamp(0.0, 1.0);
        let text = g.keys.iter().find_map(|&k| r.drawn(k));
        let em = text.and_then(|d| d.stroke().extra().text.as_ref().map(|t| t.em));
        let angle = em.map_or(0.0, |e| f64::from(e[1]).atan2(e[0].into()));
        let Some([middle, half]) = r.box_around(&g.keys, angle) else {
            return;
        };
        let pt = self.pt();
        let (mut faces, mut lines) = if self.look.tool == Tool::Select {
            self.select.shape(pt)
        } else {
            Default::default()
        };
        let (face, line) = select::glow(middle, half, angle, pt, there, left.min(1.0));
        faces.push(face);
        lines.push(line);
        r.above(&faces, &lines);
    }

    // --- The hand ---

    /// What the hand would take here: outlines first, then what is inside of something. The place is
    /// in the coordinates of that stroke, and the last number is how long a point is in them.
    fn found(&self, r: &mut TileRenderer) -> Option<(Drawn, Hold, P, f64)> {
        let (p, near) = (self.world(self.pointer), HOLD_PT * self.pt());
        let view = [p[0] - near, p[1] - near, p[0] + near, p[1] + near];
        let mut keys: Vec<u64> = r.look(&view).into_iter().map(|l| l.0).collect();
        keys.dedup();
        let mut inside = None;
        for key in keys.into_iter().rev() {
            let Some(d) = r.drawn(key).filter(|d| !d.stroke().extra().locked) else {
                continue;
            };
            let map = r.place().to(&d.place);
            let (at, pt) = (map.at(p), self.pt() * map.scale);
            let (s, e) = (d.stroke(), d.stroke().extra());
            let hold = if s.image().is_some() {
                s.image_holds(at).then_some(Hold::Whole)
            } else {
                pull::hold(s, at, HOLD_PT * pt)
            };
            let Some(mut hold) = hold else { continue };
            let line = hold.is_line() || s.points.len() == 2 && s.image().is_none();
            // Letters stay as they are, shift moves everything as it is, and so does a group of several lines.
            let whole = e.text.is_some() || self.select.also == Also::Add;
            if whole || hold.is_line() && self.is_figure(&d, r) {
                hold = Hold::Whole;
            }
            if line {
                return Some((d, hold, at, pt));
            }
            inside.get_or_insert((d, hold, at, pt));
        }
        inside
    }

    fn take(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.let_go(true, r)?;
        r.overlay(None);
        let from = self.world(self.pointer);
        self.touched.forget();
        if self.take_bend(r) {
            return Ok(());
        }
        let Some((old, hold, at, pt)) = self.found(r) else {
            self.panning = true;
            return Ok(());
        };
        self.touched.held(vec![old.id()]);
        let s = old.stroke();
        let (mut end, mut bend) = (0, None);
        let grab = match (&hold, s.extra().arrow) {
            (Hold::Whole, _) => {
                let keys = select::with_group(old.key, r);
                let all = keys.iter().filter_map(|k| r.drawn(*k));
                self.touched.held(all.map(|d| d.id()).collect());
                self.select.set(keys, r);
                self.select.hold(from);
                self.find_along(r);
                return Ok(());
            }
            // The two ends of an arrow, and its line, which gives way. Its head is a part of the second one.
            (_, Some(_)) => {
                (end, bend) = held_arrow(s, at);
                None
            }
            _ => Some(Grab::new(s.clone(), hold, at, BEND_PT * pt, MAX_POINTS)),
        };
        self.held = Some(Held {
            old,
            grab,
            end,
            bend,
            from,
            new: None,
            swing: None,
        });
        Ok(())
    }

    /// The pointer has moved to `px`.
    fn pull(&mut self, px: P, r: &mut TileRenderer) -> anyhow::Result<()> {
        let to = self.world(px);
        let Some(h) = self.held.as_ref().filter(|h| h.swing.is_none()) else {
            return Ok(());
        };
        let way = (to[0] - h.from[0]).hypot(to[1] - h.from[1]);
        if h.new.is_none() {
            if way < 2.0 * self.pt() {
                return Ok(());
            }
            r.erase(&[h.old.key], &[])?;
        }
        let new = match &h.grab {
            Some(g) => {
                let map = r.place().to(&h.old.place);
                g.pulled(map.at(to))
            }
            None => self
                .turned_arrow(h, r)
                .map_or(h.old.stroke().clone(), |a| a.0),
        };
        self.held.as_mut().expect("just seen").new = Some(new);
        Ok(())
    }

    /// The arrow whose end is held, and what that end points at now.
    fn turned_arrow(&self, h: &Held, r: &mut TileRenderer) -> Option<(Stroke, Option<u64>)> {
        let s = h.old.stroke();
        let link = s.extra().arrow?;
        let map = h.old.place.to(r.place());
        let ends = [0, 1].map(|i| map.at(s.points[i].map(f64::from)));
        let width = f64::from(s.width) * map.scale;
        let back = r.place().to(&h.old.place);
        let drawn = |bend: Bend, ends: [P; 2]| {
            let (points, handles) = bend.arrow(ends, width, self.pt().min(width / 2.0));
            // The handles are ways, not places.
            let handles = handles
                .iter()
                .map(|h| h.map(|v| (f64::from(v) * back.scale) as f32));
            let points = points.iter().map(|p| back.at(p.map(f64::from)));
            Stroke {
                points: points.map(|p| p.map(|v| v as f32)).collect(),
                handles: handles.collect(),
                ..s.clone()
            }
        };
        let (bend, room) = (Bend::of(s), shapes::room(width));
        if let Some(part) = h.bend {
            let mut held = |g: Id| {
                g.is_some().then(|| {
                    let keys = select::members(&HashSet::from([g]), r);
                    body(&keys, r)
                })?
            };
            let (from, to) = ((ends[0], held(link.from)), (ends[1], held(link.to)));
            // It was not held exactly on its line.
            let was = map.at(shapes::at(s, part));
            let now = self.world(self.pointer);
            let goal = [0, 1].map(|i| was[i] + now[i] - h.from[i]);
            let bend = bend.pulled(&from, &to, room, (part, goal), 4.0 * self.pt());
            return Some((drawn(bend, bend.ends(&from, &to, room)), None));
        }
        let other = if h.end == 0 { link.to } else { link.from };
        let there = other
            .is_some()
            .then(|| select::members(&HashSet::from([other]), r));
        let aim = self.target(self.world(self.pointer), r);
        let aim = aim.filter(|k| there.as_ref().is_none_or(|t| !t.contains(k)));
        let mut held = [
            (
                self.world(self.pointer),
                aim.and_then(|k| self.body_of(k, r)),
            ),
            (ends[1 - h.end], there.and_then(|t| body(&t, r))),
        ];
        if h.end == 1 {
            held.swap(0, 1);
        }
        Some((drawn(bend, bend.ends(&held[0], &held[1], room)), aim))
    }

    /// `keep`: what is held stays as it is now.
    fn let_go(&mut self, keep: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        if self.look.tool == Tool::Hand {
            self.panning = false;
            if self.select.dragging() {
                if !keep {
                    self.select.cancel(r);
                } else if let Done::Move(m) = self.select.finish_hold() {
                    let keys = self.select.keys.clone();
                    let before = self.moved_from();
                    let after = self.after_motion(&keys, &m, r);
                    self.edit_held(r, Some(0.0), false, before, |_, _| after)?;
                }
                self.select.set(Vec::new(), r);
            }
        }
        self.end_bend(keep, r)?;
        let Some(h) = self.held.take() else {
            return Ok(());
        };
        (self.landing, self.landed) = (false, None);
        let Some(new) = h.new.clone() else {
            return Ok(());
        };
        if !keep {
            r.cancel_live();
            self.know([&h.old]);
            return r.replace(&[], &[h.old]);
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut link = None;
        if h.grab.is_none() && h.bend.is_none() {
            let aim = self.turned_arrow(&h, r).and_then(|a| a.1);
            let mut arrow = h.old.stroke().extra().arrow.unwrap_or_default();
            let group = self.group_of(aim, &mut before, &mut after, r);
            *(if h.end == 0 {
                &mut arrow.from
            } else {
                &mut arrow.to
            }) = group;
            link = Some(arrow);
        }
        let mut step = Step::default();
        if !before.is_empty() {
            self.put(&mut step, before, after, r)?;
        }
        let new = h.old.changed(|s| {
            *s = new;
            if link.is_some() {
                s.set_extra(|e| e.arrow = link);
            }
        });
        r.finish_live_as(&new)?;
        if h.grab.is_none() {
            // The word beside an arrow goes where its middle goes.
            let (mut before, mut after) = (vec![h.old.clone()], vec![new.clone()]);
            self.pull_words(&mut before, &mut after, r);
            step.add(vec![h.old], vec![new]);
            if before.len() > 1 {
                self.put(&mut step, before.split_off(1), after.split_off(1), r)?;
            }
        } else {
            step.add(vec![h.old], vec![new]);
            self.pull_along(self.doc.me, &mut step, r)?;
        }
        self.note(step, r);
        Ok(())
    }

    /// The group of what an arrow points at. It gets one if it has none.
    fn group_of(
        &mut self,
        key: Option<u64>,
        before: &mut Vec<Drawn>,
        after: &mut Vec<Drawn>,
        r: &TileRenderer,
    ) -> Id {
        let Some(d) = key.and_then(|k| r.drawn(k)) else {
            return Id::NONE;
        };
        let own = d.stroke().extra().group;
        if own.is_some() {
            return own;
        }
        let new = self.doc.new_id();
        after.push(with(&d, |e| e.group = new));
        before.push(d);
        new
    }

    /// Shows what the hand holds, or where it could take hold.
    pub fn show_hand(&self, r: &mut TileRenderer) {
        if self.look.tool != Tool::Hand || self.holds_table() {
            return;
        }
        if let Some(h) = &self.held {
            r.overlay(None);
            if let Some(new) = &h.new {
                let swung = self.swung(h, r);
                let new = swung.as_ref().unwrap_or(new);
                let seen = self.size[0].hypot(self.size[1]) / self.cam.zoom;
                r.draw_held(new, &h.old.place, (self.cam.center, seen));
            }
            return;
        }
        if self.select.dragging() {
            r.above_with(&[], &[], &self.arrows_along(r));
            return;
        }
        if self.panning || self.pad {
            r.overlay(None);
            return;
        }
        if let Some(lines) = self.bend_lines() {
            r.above_with(&[], &lines, self.bent_letters(r));
            return;
        }
        let Some((d, hold, at, pt)) = self.found(r).filter(|f| f.1.is_line()) else {
            r.overlay(None);
            return;
        };
        let map = d.place.to(r.place());
        let mut dots = pull::dots(d.stroke(), &hold, HOLD_PT * pt);
        if d.stroke().extra().arrow.is_some() {
            // What would be held comes first.
            let s = d.stroke();
            let (end, bend) = held_arrow(s, at);
            let [a, b] = [0, 1].map(|i| s.points[i].map(f64::from));
            dots = match bend {
                Some(part) => vec![shapes::at(s, part), a, b],
                None if end == 1 => vec![b, a, shapes::at(s, 0.5)],
                None => vec![a, b, shapes::at(s, 0.5)],
            };
        } else if dots.len() > 60 {
            dots.truncate(1);
        }
        let dots: Vec<P> = dots.into_iter().map(|p| map.at(p)).collect();
        r.above(&[], &select::dots(&dots, self.pt()));
    }

    /// Hands what came since the last frame to the renderer.
    pub fn show_live(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.show_growing(r);
        self.erase(r)?;
        if self.flight.is_some() {
            return Ok(());
        }
        self.look_for_bends(r);
        self.follow_bend(r)?;
        self.show_choice(r);
        self.show_hand(r);
        self.show_glow(r);
        if let Some((ends, aim)) = self.pulled(r) {
            let ends = self.glided(ends, aim);
            r.overlay(Some(&self.arrow_stroke(ends)));
        }
        if self.erasing.is_some() && self.pad {
            r.overlay(Some(&self.eraser()));
        }
        let Some(s) = &self.live else { return Ok(()) };
        if let Some((since, morph)) = &self.morph {
            let t = (self.now - since) / SNAP;
            self.drawn = 0;
            if t < 1.0 {
                r.draw_live(&morph.at(s, spring(t)), 0);
                return Ok(());
            }
            if !self.landing {
                self.morph = None;
            }
        }
        if let [p] = s.points[..]
            && self.drawn == 0
        {
            // A press shows a dot at once, in the middle of the pointer's ring.
            let dot = Stroke {
                points: vec![p, [p[0] + s.width * 0.01, p[1]]],
                pressure: s.pressure.repeat(2),
                ..s.clone()
            };
            r.draw_live(&dot, 0);
            self.drawn = 1;
        } else if s.points.len() >= 2 && (s.points.len() != self.drawn || self.shaped.is_some()) {
            r.draw_live(s, if self.shaped.is_some() { 0 } else { self.drawn });
            self.drawn = s.points.len();
        }
        Ok(())
    }
}

/// The part of the full width at this pressure.
fn thickness(pressure: f64) -> f32 {
    (LIGHTEST + (1.0 - LIGHTEST) * pressure.clamp(0.0, 1.0).powf(0.8)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Trace;
    use std::time::Duration;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
        let mut b = Board::new(Camera {
            center: [100.0, 50.0],
            zoom: 2.0,
        });
        b.size = [800.0, 600.0];
        b.scale = 2.0;
        (b, TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24))
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let (mut b, mut r) = board();
        b.handle(Instant::now(), Input::Move([700.0, 20.0]), &mut r)
            .unwrap();
        let before = b.world(b.pointer);
        b.handle(Instant::now(), Input::Wheel(5.0), &mut r).unwrap();
        b.handle(Instant::now(), Input::Pinch(-0.3), &mut r)
            .unwrap();
        let after = b.world(b.pointer);
        assert!((0..2).all(|i| (before[i] - after[i]).abs() < 1e-9));
    }

    #[test]
    fn a_stroke_can_be_taken_back() {
        let (mut b, mut r) = board();
        let now = Instant::now();
        for e in [
            Input::Primary(true),
            Input::Move([10.0, 10.0]),
            Input::Cancel,
            Input::Move([90.0, 10.0]),
            Input::Primary(false),
        ] {
            b.handle(now, e, &mut r).unwrap();
        }
        assert!(!b.drawing());
        assert_eq!(r.stroke_count(), 0);
    }

    #[test]
    fn undo_takes_back_one_stroke_at_a_time() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let now = Instant::now();
        let play = |b: &mut Board, r: &mut TileRenderer, all: &[Input]| {
            all.iter().for_each(|&e| b.handle(now, e, r).unwrap());
            r.document().len()
        };
        let line = |y: f64| {
            [
                Input::Move([10.0, y]),
                Input::Primary(true),
                Input::Move([90.0, y]),
                Input::Primary(false),
            ]
        };
        play(&mut b, &mut r, &line(10.0));
        play(&mut b, &mut r, &line(20.0));
        assert_eq!(play(&mut b, &mut r, &line(30.0)), 3);
        let first = r.document()[0].stroke().clone();
        assert_eq!(play(&mut b, &mut r, &[Input::Undo, Input::Undo]), 1);
        assert_eq!(r.document()[0].stroke(), &first);
        assert_eq!(play(&mut b, &mut r, &[Input::Redo]), 2);
        // Undo while drawing only ends that stroke, and the release does nothing.
        let part = [&line(40.0)[..3], &[Input::Undo, Input::Primary(false)]].concat();
        assert_eq!(play(&mut b, &mut r, &part), 2);
        // A new stroke ends what could be brought back.
        play(&mut b, &mut r, &line(50.0));
        assert_eq!(play(&mut b, &mut r, &[Input::Redo]), 3);
        assert_eq!(play(&mut b, &mut r, &[Input::Undo; 5]), 0);
        assert_eq!(play(&mut b, &mut r, &[Input::Redo; 5]), 3);
    }

    #[test]
    fn a_new_gpu_gets_all_that_was_drawn() {
        let (mut b, _) = board();
        let fresh = || TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        let mut r = fresh();
        r.init(200, 100).unwrap();
        b.size = [200.0, 100.0];
        for y in [20.0, 40.0, 60.0] {
            stroke(&mut b, &mut r, &[[20.0, y], [180.0, y]]);
        }
        play(&mut b, &mut r, &[Input::Undo]);
        let seen = |b: &mut Board, r: &mut TileRenderer| {
            let sharp = (0..200).any(|_| {
                let sharp = r.frame(b.cam).unwrap().sharp;
                r.finish();
                sharp
            });
            assert!(sharp);
            r.finish();
            r.read_pixels().unwrap()
        };
        let (all, before) = (r.document(), seen(&mut b, &mut r));
        let mut new = fresh();
        new.init(200, 100).unwrap();
        // One that was not finished.
        play(
            &mut b,
            &mut r,
            &[Input::Move([5.0, 5.0]), Input::Primary(true)],
        );
        crate::desk::move_over(&mut b, &mut r, new).unwrap();
        let keys = |all: &[Drawn]| all.iter().map(|d| (d.key, d.id())).collect::<Vec<_>>();
        assert_eq!(keys(&r.document()), keys(&all));
        assert!(seen(&mut b, &mut r) == before);
        // What was done before can still be undone.
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 1);
        play(&mut b, &mut r, &[Input::Redo, Input::Redo]);
        assert_eq!(r.document().len(), 3);
    }

    /// Whoever turns the wheel sees every color on what is chosen, and undoes all of them at once.
    #[test]
    fn a_color_that_is_turned_is_one_step() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        b.size = [200.0, 100.0];
        stroke(&mut b, &mut r, &[[20.0, 50.0], [180.0, 50.0]]);
        play(&mut b, &mut r, &[Input::All, Input::Nudge([0.0, 1.0])]);
        let look = |r: &mut TileRenderer| {
            let all = r.document();
            (all[0].stroke().color, all[0].stroke().points[0])
        };
        let before = look(&mut r);
        let inks = [0xff00_00ff, 0x00ff_00ff, 0x0000_ffff].map(Input::Ink);
        play(&mut b, &mut r, &inks);
        assert_eq!(look(&mut r).0, [0, 0, 255, 255]);
        // The step with the arrow key stays one of its own.
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(look(&mut r), before);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(look(&mut r).0, [0, 0, 255, 255]);
    }

    /// Whatever pen is in use, the colors that are shown for what is chosen are the ones that it gets.
    #[test]
    fn what_is_chosen_gets_the_color_that_is_shown() {
        let nibs = [Nib::Pen, Nib::Marker, Nib::Glow];
        let own = [COLORS, MARKERS, GLOWS];
        let line = |b: &mut Board, r: &mut TileRenderer, nib: Nib, y: f64| {
            play(b, r, &[Input::Nib(nib)]);
            stroke(b, r, &[[20.0, y], [180.0, y]]);
        };
        for (k, first) in nibs.into_iter().enumerate() {
            for last in nibs {
                let (mut b, mut r) = board();
                r.init(200, 100).unwrap();
                b.size = [200.0, 100.0];
                line(&mut b, &mut r, first, 30.0);
                line(&mut b, &mut r, last, 80.0);
                play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
                let id = r.document().iter().map(Drawn::id).min().unwrap();
                let color = |r: &mut TileRenderer, id: Id| {
                    let all = r.document();
                    all.iter().find(|d| d.id() == id).unwrap().stroke().color
                };
                let key = r.document().iter().find(|d| d.id() == id).unwrap().key;
                b.select.set(vec![key], &r);
                b.refresh();
                assert_eq!(b.look.palette(), own[k], "{first:?} after {last:?}");
                assert_eq!(b.look.current(), Some(color(&mut r, id)));
                for i in 0..6 {
                    let shown = b.look.palette()[i];
                    play(&mut b, &mut r, &[Input::Color(i as u8)]);
                    assert_eq!(color(&mut r, id), shown, "{first:?} after {last:?}");
                    assert_eq!(b.look.current(), Some(shown));
                }
                // Both together: one color for all, and what one can see through stays so.
                play(&mut b, &mut r, &[Input::All]);
                let alphas = |r: &mut TileRenderer| -> Vec<bool> {
                    let all = r.document();
                    all.iter().map(|d| d.stroke().color[3] < 255).collect()
                };
                let before = alphas(&mut r);
                for i in 0..6 {
                    let shown = b.look.palette()[i];
                    play(&mut b, &mut r, &[Input::Color(i as u8)]);
                    let all = r.document();
                    let same = |d: &Drawn| d.stroke().color[..3] == shown[..3];
                    assert!(all.iter().all(same), "{first:?} and {last:?}");
                    assert_eq!(alphas(&mut r), before);
                }
                // The pens keep their own colors.
                play(&mut b, &mut r, &[Input::Leave, Input::Nib(last)]);
                assert_eq!(
                    b.look.palette(),
                    own[nibs.iter().position(|n| *n == last).unwrap()]
                );
                assert_eq!(b.look.current(), Some(b.look.color));
            }
        }
    }

    /// Three lines, one below the other, and the tool to choose them.
    fn three_lines() -> (Board, TileRenderer) {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        for y in [100.0, 200.0, 300.0] {
            stroke(&mut b, &mut r, &[[100.0, y], [200.0, y], [300.0, y]]);
        }
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        (b, r)
    }

    #[test]
    fn copies_come_out_at_the_pointer_and_are_chosen() {
        let (mut b, mut r) = three_lines();
        // The first line, from 100 to 300.
        let tap = [
            Input::Move([200.0, 100.0]),
            Input::Primary(true),
            Input::Primary(false),
        ];
        play(&mut b, &mut r, &tap);
        play(&mut b, &mut r, &[Input::Copy, Input::Move([400.0, 400.0])]);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Paste(true), Input::Paste(true)]);
        let old = [[100, 100], [100, 200], [100, 300]];
        assert_eq!(begins(&b, &mut r)[..3], old);
        // 16 pt at a scale of 2.
        assert_eq!(begins(&b, &mut r)[3..], [[300, 400], [332, 432]]);
        assert_eq!(b.select.keys.len(), 1);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 4);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(r.document().len(), 5);
        // Without a choice nothing is copied, and what was copied stays.
        play(&mut b, &mut r, &[Input::Copy, Input::All, Input::Cut]);
        assert_eq!((r.document().len(), b.look.can_undo), (0, true));
        // In another drawing, and in the middle of the window.
        r.load(&[]);
        b.reset(b.cam, Doc::default(), &mut r);
        play(&mut b, &mut r, &[Input::Paste(false)]);
        assert_eq!(b.select.keys.len(), 5);
        let left = begins(&b, &mut r).iter().map(|p| p[0]).min();
        // From 100 to 532 before.
        assert_eq!(left, Some(184));
    }

    /// Three lines, and one sweep across the second and the third.
    #[test]
    fn a_sweep_of_the_eraser_is_one_step() {
        let (mut b, mut r) = three_lines();
        let before: Vec<u64> = keys_of(&r.document());
        let down = [
            Input::Use(Tool::Eraser),
            Input::Move([200.0, 150.0]),
            Input::Primary(true),
        ];
        play(&mut b, &mut r, &down);
        assert_eq!(r.document().len(), 3);
        // Two events far apart, with both lines between them.
        play(&mut b, &mut r, &[Input::Move([210.0, 350.0])]);
        assert_eq!(keys_of(&r.document()), before[..1]);
        // Until the release, it can be taken back like a stroke.
        play(&mut b, &mut r, &[Input::Cancel]);
        assert_eq!(keys_of(&r.document()), before);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        play(&mut b, &mut r, &down);
        play(
            &mut b,
            &mut r,
            &[Input::Move([200.0, 350.0]), Input::Primary(false)],
        );
        assert_eq!(keys_of(&r.document()), before[..1]);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(keys_of(&r.document()), before);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(keys_of(&r.document()), before[..1]);
        // Beside everything it leaves no step.
        let changes = b.changes;
        play(&mut b, &mut r, &down);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert_eq!(b.changes, changes);
        // A color is for the brush.
        play(&mut b, &mut r, &[Input::Color(2)]);
        assert_eq!((b.look.tool, b.look.color), (Tool::Brush, COLORS[2]));
    }

    #[test]
    fn a_stroke_wider_than_the_window_is_not_erased_from_inside() {
        let (mut b, mut r) = three_lines();
        // On the first line, first from close and then from another depth.
        for zoom in [100.0, 2000.0] {
            play(&mut b, &mut r, &[Input::Move([200.0, 100.0])]);
            while f64::from(r.place().depth * BITS).exp2() * b.cam.zoom < zoom {
                play(&mut b, &mut r, &[Input::Wheel(1.0)]);
            }
            let tap = [
                Input::Use(Tool::Eraser),
                Input::Primary(true),
                Input::Primary(false),
            ];
            play(&mut b, &mut r, &tap);
            assert_eq!(r.document().len(), 3, "{zoom}");
        }
        assert!(r.depth() > 0);
        while r.depth() > 0 || b.cam.zoom > 2.0 {
            play(&mut b, &mut r, &[Input::Wheel(-1.0)]);
        }
        play(
            &mut b,
            &mut r,
            &[Input::Primary(true), Input::Primary(false)],
        );
        assert_eq!(r.document().len(), 2);
    }

    /// Whatever is let go is in its place at once.
    fn play(b: &mut Board, r: &mut TileRenderer, all: &[Input]) {
        for &e in all {
            b.handle(Instant::now(), e, r).unwrap();
            b.travel(r);
            b.show_live(r).unwrap();
        }
        b.land_change(r).unwrap();
    }

    fn stroke(b: &mut Board, r: &mut TileRenderer, points: &[[f64; 2]]) {
        play(b, r, &[Input::Move(points[0]), Input::Primary(true)]);
        points.iter().for_each(|&p| play(b, r, &[Input::Move(p)]));
        play(b, r, &[Input::Primary(false)]);
    }

    /// Where the lines begin, in px.
    fn begins(b: &Board, r: &mut TileRenderer) -> Vec<[i32; 2]> {
        let px = |p: [f32; 2], i: usize| {
            ((f64::from(p[i]) - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0).round() as i32
        };
        let all = r.document();
        all.iter()
            .map(|d| [0, 1].map(|i| px(d.stroke().points[0], i)))
            .collect()
    }

    #[test]
    fn a_line_around_strokes_chooses_them() {
        let (mut b, mut r) = three_lines();
        // Around the upper two, crossing nothing. The third is only touched at its end.
        let around = [
            [60.0, 60.0],
            [350.0, 60.0],
            [350.0, 240.0],
            [280.0, 320.0],
            [60.0, 240.0],
        ];
        // As a hand does it: with many places on the way.
        let sides = around.windows(2).flat_map(|w| {
            (0..20).map(|k| [0, 1].map(|i| between(w[0][i], w[1][i], f64::from(k) / 20.0)))
        });
        let around: Vec<P> = sides.chain([around[4]]).collect();
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys, [r.key_of(0), r.key_of(1)]);
        assert!(b.look.chosen);
        // Dragged from inside the frame.
        stroke(
            &mut b,
            &mut r,
            &[[200.0, 150.0], [210.0, 160.0], [250.0, 170.0]],
        );
        let moved = [[150, 120], [150, 220], [100, 300]];
        assert_eq!(begins(&b, &mut r), moved);
        assert_eq!(b.select.keys, [r.key_of(0), r.key_of(1)], "still chosen");
        assert!(b.look.chosen && b.look.folded);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(begins(&b, &mut r), [[100, 100], [100, 200], [100, 300]]);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(begins(&b, &mut r), moved);
        // What can be done with them comes back when it is asked for, and when nothing was moved after all.
        assert!(b.look.folded);
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        assert!(b.look.chosen && !b.look.folded);
        let away = [
            Input::Move([200.0, 170.0]),
            Input::Primary(true),
            Input::Move([260.0, 190.0]),
        ];
        play(&mut b, &mut r, &away);
        assert!(b.look.folded, "already on the way");
        play(&mut b, &mut r, &[Input::Cancel, Input::Primary(false)]);
        assert!(b.look.chosen && !b.look.folded);
        stroke(&mut b, &mut r, &[[250.0, 170.0], [200.0, 150.0]]);
        assert!(b.look.folded);
        stroke(&mut b, &mut r, &[[150.0, 104.0]]);
        assert!(b.look.chosen && !b.look.folded, "a tap on one of them");
        // Outside: nothing is chosen any more.
        stroke(&mut b, &mut r, &[[600.0, 500.0]]);
        assert!(!b.look.chosen);
    }

    #[test]
    fn chosen_strokes_change_and_come_back() {
        let (mut b, mut r) = three_lines();
        stroke(&mut b, &mut r, &[[150.0, 204.0]]);
        assert_eq!(b.select.keys, [r.key_of(1)], "a tap next to the line");
        let of = |r: &mut TileRenderer| {
            let d = r.document();
            let all = d.iter().map(|d| (d.stroke().color, d.stroke().width));
            all.collect::<Vec<_>>()
        };
        let before = of(&mut r);
        play(&mut b, &mut r, &[Input::Color(2), Input::Width(true)]);
        let after = of(&mut r);
        assert_eq!((after[0], after[2]), (before[0], before[2]));
        assert_eq!(after[1], (COLORS[2], before[1].1 * 1.25));
        play(&mut b, &mut r, &[Input::Delete]);
        assert_eq!(of(&mut r).len(), 2);
        assert!(!b.look.chosen);
        play(&mut b, &mut r, &[Input::Undo; 3]);
        assert_eq!(of(&mut r), before, "also in the old order");
        play(&mut b, &mut r, &[Input::Redo; 3]);
        assert_eq!(of(&mut r).len(), 2);
        // The first undo of all takes back drawing, which came before the changes.
        play(&mut b, &mut r, &[Input::Undo; 6]);
        assert_eq!(of(&mut r).len(), 0);
    }

    /// The frame's points in px.
    fn frame(b: &Board) -> Vec<[f64; 2]> {
        let (_, lines) = b.select.shape(b.pt());
        let points = lines[0].runs.iter().flatten();
        points.map(|p| b.pixel(*p)).collect()
    }

    fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
        let near = |(a, b): (&[f64; 2], &[f64; 2])| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.1;
        a.len() == b.len() && a.iter().zip(b).all(near)
    }

    #[test]
    fn the_frame_stays_turned_with_its_strokes() {
        let (mut b, mut r) = three_lines();
        let around = [[60.0, 60.0], [350.0, 60.0], [350.0, 240.0], [60.0, 240.0]];
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys, [r.key_of(0), r.key_of(1)]);
        let upright = frame(&b);
        let knob = upright[6];
        let (press, to) = (Input::Primary(true), [knob[0] + 90.0, knob[1] + 50.0]);
        play(&mut b, &mut r, &[Input::Move(knob), press, Input::Move(to)]);
        let held = frame(&b);
        assert!(!same(&held, &upright));
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert!(same(&frame(&b), &held), "nothing jumps when it is let go");
        // It can be held at its new place, and goes on from there.
        let knob = held[6];
        let to = [knob[0] + 40.0, knob[1] + 90.0];
        play(&mut b, &mut r, &[Input::Move(knob), press, Input::Move(to)]);
        let further = frame(&b);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert!(same(&frame(&b), &further) && !same(&further, &held));
        play(&mut b, &mut r, &[Input::Color(3)]);
        assert!(same(&frame(&b), &further));
        play(&mut b, &mut r, &[Input::Undo, Input::Undo]);
        assert!(same(&frame(&b), &held));
        play(&mut b, &mut r, &[Input::Undo]);
        assert!(same(&frame(&b), &upright));
        play(&mut b, &mut r, &[Input::Redo]);
        assert!(same(&frame(&b), &held));
    }

    #[test]
    fn a_second_finger_or_undo_ends_a_move() {
        let (mut b, mut r) = three_lines();
        stroke(&mut b, &mut r, &[[150.0, 200.0]]);
        let start = begins(&b, &mut r);
        for end in [Input::Cancel, Input::Undo, Input::Use(Tool::Brush)] {
            play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
            stroke(&mut b, &mut r, &[[150.0, 200.0]]);
            let drag = [
                Input::Move([200.0, 200.0]),
                Input::Primary(true),
                Input::Move([400.0, 400.0]),
                end,
                Input::Primary(false),
            ];
            play(&mut b, &mut r, &drag);
            assert_eq!(begins(&b, &mut r), start, "{end:?}");
            assert!(!b.drawing());
        }
    }

    #[test]
    fn strokes_are_chosen_and_moved_from_another_depth() {
        let (mut b, mut r) = three_lines();
        // Out by 2^10: the lines are tiny, and what is drawn now belongs to the depth above.
        play(&mut b, &mut r, &[Input::Move([200.0, 200.0])]);
        for _ in 0..90 {
            play(&mut b, &mut r, &[Input::Wheel(-1.0)]);
        }
        assert_eq!(r.depth(), -1);
        let small = begins_here(&b, &mut r);
        let around = [
            [150.0, 150.0],
            [250.0, 150.0],
            [250.0, 250.0],
            [150.0, 250.0],
        ];
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys.len(), 3);
        stroke(
            &mut b,
            &mut r,
            &[[200.0, 200.0], [230.0, 220.0], [300.0, 260.0]],
        );
        let to = begins_here(&b, &mut r);
        assert!((to[0] - small[0] - 100.0).abs() < 0.5 && (to[1] - small[1] - 60.0).abs() < 0.5);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(begins_here(&b, &mut r), small);
    }

    /// The upper left corner of everything, in px.
    fn begins_here(b: &Board, r: &mut TileRenderer) -> [f64; 2] {
        let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
        let f = r.bounds(&keys).unwrap();
        [0, 1].map(|i| (f[i] - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0)
    }

    #[test]
    fn a_very_long_stroke_is_one_step() {
        for filter in [Filter::None, Filter::Line] {
            very_long_stroke(filter);
        }
    }

    fn very_long_stroke(filter: Filter) {
        let (mut b, mut r) = board();
        b.filter = filter;
        r.init(200, 100).unwrap();
        let now = Instant::now();
        b.handle(now, Input::Primary(true), &mut r).unwrap();
        for i in 0..MAX_POINTS + 100 {
            let at = [(i % 700) as f64, (i / 700) as f64].map(|v| match filter {
                Filter::Line => v * 4.0,
                _ => v,
            });
            b.handle(now, Input::Move(at), &mut r).unwrap();
        }
        b.handle(now, Input::Primary(false), &mut r).unwrap();
        assert_eq!(r.document().len(), 2);
        b.handle(now, Input::Undo, &mut r).unwrap();
        assert_eq!(r.document().len(), 0);
        b.handle(now, Input::Redo, &mut r).unwrap();
        assert_eq!(r.document().len(), 2);
    }

    /// Down to 2^350x and back, with a stroke on every stop.
    #[test]
    fn zoom_has_no_end() {
        let (mut b, mut r) = board();
        b.filter = Filter::Line;
        r.init(200, 100).unwrap();
        let now = Instant::now();
        let mut sum = 0.0;
        let wheel = |b: &mut Board, r: &mut TileRenderer, n: f64| {
            b.handle(now, Input::Wheel(n), r).unwrap();
            b.travel(r);
            assert!(b.cam.center.iter().all(|c| c.abs() < 40_000.0));
            assert!((1.0 / 64.0..=4096.0).contains(&b.cam.zoom));
        };
        for i in 0..510 {
            wheel(&mut b, &mut r, 5.0);
            sum += 5.0;
            if i % 30 == 0 {
                b.handle(now, Input::Move([300.0, 200.0]), &mut r).unwrap();
                b.handle(now, Input::Primary(true), &mut r).unwrap();
                b.handle(now, Input::Move([500.0, 350.0]), &mut r).unwrap();
                b.handle(now, Input::Wheel(200.0), &mut r).unwrap();
                assert_eq!(b.cam.zoom, ZOOM_DRAWING[1]);
                b.handle(now, Input::Wheel(-1.0), &mut r).unwrap();
                b.handle(now, Input::Primary(false), &mut r).unwrap();
                sum = 0.0;
                b.travel(&mut r);
            }
        }
        assert!(r.depth() >= 30, "{}", r.depth());
        assert!(sum > 0.0);
        while r.depth() > 0 {
            wheel(&mut b, &mut r, -5.0);
        }
        assert_eq!(r.depth(), 0);
    }

    #[test]
    fn pan_moves_the_content_with_the_pointer() {
        let (mut b, mut r) = board();
        b.handle(Instant::now(), Input::Move([10.0, 10.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Pan(true), &mut r).unwrap();
        b.handle(Instant::now(), Input::Move([30.0, 0.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Pan(false), &mut r).unwrap();
        b.handle(Instant::now(), Input::Move([99.0, 99.0]), &mut r)
            .unwrap();
        assert_eq!(b.cam.center, [90.0, 55.0]);
        b.handle(Instant::now(), Input::Scroll([5.0, 0.0]), &mut r)
            .unwrap();
        assert_eq!(b.cam.center, [85.0, 55.0]);
    }

    /// Every recording through every filter, then seen from 1x to the deepest zoom.
    #[test]
    fn filtered_strokes_at_any_zoom() {
        for filter in Filter::ALL.into_iter().chain([Filter::Line]) {
            let (mut b, _) = board();
            b.cam.zoom = 1.0;
            b.filter = filter;
            rune::gpu::register_wgsl_compiler();
            let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 26);
            r.init(800, 600).unwrap();
            r.load(&[]);
            let start = Instant::now();
            for name in ["handwriting", "sketching", "circles"] {
                let path = format!("{}/../traces/{name}.csv", env!("CARGO_MANIFEST_DIR"));
                let trace = Trace::load(std::path::Path::new(&path)).unwrap();
                let mut frame = Duration::ZERO;
                for (t, e) in trace.0 {
                    // A frame every 8.3 ms, which lets a filtered stroke catch up.
                    while frame + Duration::from_micros(8333) < t {
                        frame += Duration::from_micros(8333);
                        b.settle(start + frame, &mut r).unwrap();
                        b.show_live(&mut r).unwrap();
                    }
                    b.handle(start + t, e, &mut r).unwrap();
                }
            }
            for zoom in [1.0, 64.0, 1024.0, 4096.0] {
                for _ in 0..300 {
                    let cam = Camera {
                        center: b.world([400.0, 300.0]),
                        zoom,
                    };
                    let sharp = r.frame(cam).unwrap().sharp;
                    r.finish();
                    if sharp {
                        break;
                    }
                }
            }
        }
    }

    /// A press alone shows a dot at once, and the stroke goes on from it.
    #[test]
    fn a_press_shows_a_dot() {
        let (mut b, _) = board();
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(800, 600).unwrap();
        r.load(&[]);
        b.handle(Instant::now(), Input::Move([10.0, 10.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Primary(true), &mut r)
            .unwrap();
        b.show_live(&mut r).unwrap();
        assert_eq!(b.drawn, 1);
        b.show_live(&mut r).unwrap();
        assert_eq!(b.drawn, 1);
        b.handle(Instant::now(), Input::Move([20.0, 10.0]), &mut r)
            .unwrap();
        b.show_live(&mut r).unwrap();
        assert_eq!(b.drawn, 2);
    }

    #[test]
    fn a_stroke_gets_every_point() {
        let (mut b, mut r) = board();
        b.handle(Instant::now(), Input::Primary(true), &mut r)
            .unwrap();
        for i in 0..50 {
            b.handle(Instant::now(), Input::Move([f64::from(i), 7.0]), &mut r)
                .unwrap();
        }
        b.handle(Instant::now(), Input::Move([49.0, 7.0]), &mut r)
            .unwrap();
        // The press at the pointer's old position, then every new position once.
        assert_eq!(b.live.as_ref().unwrap().points.len(), 51);
        // 7 pt at a scale of 2 and a zoom of 2.
        assert_eq!(b.live.as_ref().unwrap().width, 7.0);
    }

    fn at(p: P) -> [Input; 1] {
        [Input::Move(p)]
    }

    fn tap(b: &mut Board, r: &mut TileRenderer, p: P) {
        play(b, r, &at(p));
        play(b, r, &[Input::Primary(true), Input::Primary(false)]);
    }

    fn choose(b: &mut Board, r: &mut TileRenderer, from: P, to: P) {
        play(b, r, &[Input::Use(Tool::Select)]);
        let around = [from, [to[0], from[1]], to, [from[0], to[1]], from];
        play(b, r, &at(from));
        play(b, r, &[Input::Primary(true)]);
        around.iter().for_each(|p| play(b, r, &at(*p)));
        play(b, r, &[Input::Primary(false)]);
    }

    #[test]
    fn a_group_is_chosen_as_a_whole_and_can_be_undone() {
        let (mut b, mut r) = three_lines();
        choose(&mut b, &mut r, [50.0, 50.0], [350.0, 250.0]);
        assert_eq!(b.select.keys.len(), 2);
        play(&mut b, &mut r, &[Input::Group(true)]);
        assert!(b.look.grouped && b.look.chosen);
        tap(&mut b, &mut r, [600.0, 550.0]);
        assert!(!b.look.chosen);
        tap(&mut b, &mut r, [200.0, 100.0]);
        assert_eq!(b.select.keys.len(), 2);
        // Only a part of it is held.
        choose(&mut b, &mut r, [50.0, 150.0], [350.0, 350.0]);
        assert_eq!(b.select.keys.len(), 1);
        play(&mut b, &mut r, &[Input::Undo]);
        tap(&mut b, &mut r, [200.0, 100.0]);
        assert_eq!(b.select.keys.len(), 1);
        // Copies are a group of their own.
        play(&mut b, &mut r, &[Input::Redo]);
        tap(&mut b, &mut r, [200.0, 100.0]);
        play(&mut b, &mut r, &[Input::Copy, Input::Paste(false)]);
        let groups: HashSet<Id> = r
            .document()
            .iter()
            .map(|d| d.stroke().extra().group)
            .collect();
        assert_eq!(groups.len(), 3);
        assert!(b.look.grouped);
        play(&mut b, &mut r, &[Input::Group(false)]);
        assert!(!b.look.grouped);
    }

    #[test]
    fn what_is_locked_stays() {
        let (mut b, mut r) = three_lines();
        tap(&mut b, &mut r, [200.0, 100.0]);
        play(&mut b, &mut r, &[Input::Lock(true)]);
        assert!(!b.look.chosen);
        play(&mut b, &mut r, &[Input::All]);
        assert_eq!(b.select.keys.len(), 2);
        // It can be chosen alone, and only be unlocked.
        tap(&mut b, &mut r, [200.0, 100.0]);
        assert!(b.look.locked);
        play(
            &mut b,
            &mut r,
            &[Input::Delete, Input::Color(3), Input::Width(true)],
        );
        play(
            &mut b,
            &mut r,
            &[Input::Primary(true), Input::Move([400.0, 400.0])],
        );
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert_eq!(begins(&b, &mut r)[0], [100, 100]);
        play(&mut b, &mut r, &[Input::Use(Tool::Eraser)]);
        tap(&mut b, &mut r, [200.0, 100.0]);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        tap(&mut b, &mut r, [200.0, 100.0]);
        play(&mut b, &mut r, &[Input::Lock(false), Input::Delete]);
        assert_eq!(r.document().len(), 2);
    }

    #[test]
    fn to_the_front_and_to_the_back() {
        let (mut b, mut r) = three_lines();
        tap(&mut b, &mut r, [200.0, 100.0]);
        play(&mut b, &mut r, &[Input::Front(true)]);
        let ys = |b: &Board, r: &mut TileRenderer| -> Vec<i32> {
            begins(b, r).iter().map(|p| p[1]).collect()
        };
        assert_eq!(ys(&b, &mut r), [200, 300, 100]);
        assert!(b.look.chosen);
        play(&mut b, &mut r, &[Input::Front(false)]);
        assert_eq!(ys(&b, &mut r), [100, 200, 300]);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(ys(&b, &mut r), [200, 300, 100]);
        play(&mut b, &mut r, &[Input::Undo, Input::Redo]);
        assert_eq!(ys(&b, &mut r), [200, 300, 100]);
    }

    fn act(b: &mut Board, r: &mut TileRenderer, a: Act) {
        b.act(a, r).unwrap();
        b.show_live(r).unwrap();
    }

    #[test]
    fn layers_hold_strokes_and_can_be_undone() {
        let (mut b, mut r) = three_lines();
        play(&mut b, &mut r, &[Input::Use(Tool::Brush)]);
        act(&mut b, &mut r, Act::AddLayer);
        let new = b.doc.active;
        assert_eq!(b.doc.layers.len(), 2);
        stroke(&mut b, &mut r, &[[100.0, 400.0], [300.0, 400.0]]);
        let layer = |b: &Board, r: &mut TileRenderer| -> Vec<Id> {
            let all = b.rest().picture(r).strokes;
            all.iter().map(|d| d.stroke().extra().layer).collect()
        };
        let first = Id::NONE;
        assert_eq!(layer(&b, &mut r), [first, first, first, new]);
        // Below the others now, and nothing is lost while it is not shown.
        act(&mut b, &mut r, Act::MoveLayer(new, false));
        assert_eq!(layer(&b, &mut r), [new, first, first, first]);
        act(&mut b, &mut r, Act::ShowLayer(new, false));
        assert_eq!(
            (r.document().len(), b.picture(&mut r).strokes.len()),
            (3, 4)
        );
        // Undoing the stroke shows its layer again.
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(b.doc.layers[1].id, new);
        play(&mut b, &mut r, &[Input::Undo]);
        assert!(b.doc.is_visible(new));
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Redo, Input::Redo]);
        assert_eq!(layer(&b, &mut r), [new, first, first, first]);
        // Deleted with what is in it, and brought back.
        act(&mut b, &mut r, Act::RemoveLayer(first));
        assert_eq!((layer(&b, &mut r).len(), b.doc.layers.len()), (1, 1));
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(layer(&b, &mut r), [new, first, first, first]);
        // What is hidden stays hidden: the drawing goes to the layer that is shown.
        act(&mut b, &mut r, Act::UseLayer(first));
        act(&mut b, &mut r, Act::ShowLayer(first, false));
        assert_eq!((r.document().len(), b.doc.active), (1, first));
        stroke(&mut b, &mut r, &[[100.0, 420.0], [300.0, 420.0]]);
        assert_eq!((r.document().len(), b.doc.active), (2, new));
        assert!(!b.doc.is_visible(first));
        assert_eq!(layer(&b, &mut r), [new, new, first, first, first]);
        play(&mut b, &mut r, &[Input::Undo]);
        assert!(!b.doc.is_visible(first) && r.document().len() == 1);
        // Only without any other the hidden one comes back.
        act(&mut b, &mut r, Act::UseLayer(first));
        act(&mut b, &mut r, Act::ShowLayer(new, false));
        stroke(&mut b, &mut r, &[[100.0, 450.0], [300.0, 450.0]]);
        assert_eq!((r.document().len(), b.doc.active), (4, first));
        assert!(!b.doc.is_visible(new));
        act(&mut b, &mut r, Act::ShowLayer(new, true));
        // To another layer.
        tap(&mut b, &mut r, [500.0, 500.0]);
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        tap(&mut b, &mut r, [200.0, 450.0]);
        act(&mut b, &mut r, Act::IntoLayer(new));
        assert_eq!(layer(&b, &mut r).iter().filter(|l| **l == new).count(), 2);
    }

    fn type_text(b: &mut Board, r: &mut TileRenderer, text: &str) {
        for i in 1..=text.chars().count() {
            let t: String = text.chars().take(i).collect();
            let n = t.len();
            act(b, r, Act::Type(t, n, n));
        }
    }

    #[test]
    fn a_text_is_typed_moved_and_opened_again() {
        let (mut b, mut r) = three_lines();
        play(&mut b, &mut r, &[Input::Use(Tool::Text)]);
        tap(&mut b, &mut r, [400.0, 400.0]);
        assert!(b.look.typing && b.opened.take() == Some((String::new(), [0; 2])));
        type_text(&mut b, &mut r, "Hallo du");
        let count = r.document().len() - 3;
        assert!(count > 8, "{count}");
        // Saved in the middle of typing, it is a text.
        let saved = b.picture(&mut r).strokes;
        let of = |d: &Drawn| {
            d.stroke()
                .extra()
                .text
                .as_ref()
                .map(|t| t.content.to_string())
        };
        assert_eq!(
            saved
                .iter()
                .filter(|d| of(d).as_deref() == Some("Hallo du"))
                .count(),
            count
        );
        // Another size while typing.
        play(&mut b, &mut r, &[Input::Size(4)]);
        assert_eq!(r.document().len() - 3, count);
        let steps = b.history.of(b.doc.me, 0).len();
        play(&mut b, &mut r, &[Input::Leave]);
        assert!(!b.look.typing);
        assert_eq!(b.history.of(b.doc.me, 0).len(), steps + 1);
        let texts = |r: &mut TileRenderer| -> Vec<String> {
            let all = r.document();
            let all = all.iter().filter_map(|d| d.stroke().extra().text.clone());
            all.map(|t| t.content.to_string()).collect()
        };
        assert_eq!(texts(&mut r).len(), count);
        // One tap chooses all of it, two open it.
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        let keys: Vec<u64> = r.document()[3..].iter().map(|d| d.key).collect();
        let f = r.bounds(&keys).unwrap();
        let on = b.pixel([f[0] + (f[2] - f[0]) * 0.02, f[1] + 12.0]);
        tap(&mut b, &mut r, on);
        assert_eq!(b.select.keys.len(), count);
        tap(&mut b, &mut r, on);
        assert!(b.look.typing);
        assert_eq!(b.opened.take().unwrap().0, "Hallo du");
        act(&mut b, &mut r, Act::Type("Hallo".into(), 5, 5));
        play(&mut b, &mut r, &[Input::Leave]);
        assert!(texts(&mut r).iter().all(|t| t == "Hallo"));
        play(&mut b, &mut r, &[Input::Undo]);
        assert!(texts(&mut r).iter().all(|t| t == "Hallo du"));
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 3);
        // Nothing typed leaves nothing, not even a step.
        let steps = b.history.of(b.doc.me, 0).len();
        play(&mut b, &mut r, &[Input::Use(Tool::Text)]);
        tap(&mut b, &mut r, [400.0, 400.0]);
        play(&mut b, &mut r, &[Input::Use(Tool::Brush)]);
        assert_eq!(
            (b.history.of(b.doc.me, 0).len(), r.document().len()),
            (steps, 3)
        );
        // From the clipboard.
        act(&mut b, &mut r, Act::PasteText("Eins\nzwei".into(), true));
        assert!(b.look.chosen && b.look.tool == Tool::Select);
        assert!(texts(&mut r).iter().all(|t| t == "Eins\nzwei"));
    }

    #[test]
    fn arrows_follow_what_they_hold_on_to() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let boxed = |x: f64, y: f64| {
            [
                [x, y],
                [x + 80.0, y],
                [x + 80.0, y + 40.0],
                [x, y + 40.0],
                [x, y],
            ]
        };
        stroke(&mut b, &mut r, &boxed(100.0, 100.0));
        stroke(&mut b, &mut r, &boxed(500.0, 100.0));
        play(&mut b, &mut r, &[Input::Use(Tool::Arrow)]);
        play(&mut b, &mut r, &at([140.0, 120.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        play(&mut b, &mut r, &at([540.0, 120.0]));
        play(&mut b, &mut r, &[Input::Primary(false)]);
        let ends = |b: &Board, r: &mut TileRenderer| {
            let all = r.document();
            let a = all
                .iter()
                .find(|d| d.stroke().extra().arrow.is_some())
                .unwrap()
                .clone();
            let p = |i: usize| {
                b.pixel(a.stroke().points[i].map(f64::from))
                    .map(|v| v.round() as i32)
            };
            (p(0), p(1), a.stroke().extra().arrow.unwrap())
        };
        let (from, to, link) = ends(&b, &mut r);
        assert!(
            (180..220).contains(&from[0]) && (460..500).contains(&to[0]),
            "{from:?} {to:?}"
        );
        assert!(link.from.is_some() && link.to.is_some());
        // Down with the second box.
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        tap(&mut b, &mut r, [500.0, 120.0]);
        assert_eq!(b.select.keys.len(), 1);
        play(&mut b, &mut r, &at([540.0, 120.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        play(&mut b, &mut r, &at([540.0, 520.0]));
        play(&mut b, &mut r, &[Input::Primary(false)]);
        let (_, down, _) = ends(&b, &mut r);
        assert!((400..500).contains(&down[1]), "{down:?}");
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(ends(&b, &mut r).1, to);
        // Recolored it keeps hold, moved alone it lets go.
        tap(&mut b, &mut r, [340.0, 120.0]);
        assert_eq!(b.select.keys.len(), 1);
        play(&mut b, &mut r, &[Input::Color(1)]);
        assert_eq!(ends(&b, &mut r).2, link);
        play(&mut b, &mut r, &[Input::Primary(true)]);
        play(&mut b, &mut r, &at([340.0, 320.0]));
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert_eq!(ends(&b, &mut r).2, Arrow::default());
        // Copied together, the new ones belong together.
        play(
            &mut b,
            &mut r,
            &[Input::Undo, Input::All, Input::Copy, Input::Paste(false)],
        );
        let links: Vec<Arrow> = {
            let all = r.document();
            all.iter()
                .filter_map(|d| d.stroke().extra().arrow)
                .collect()
        };
        assert_eq!(links.len(), 2);
        assert!(links[1].from > links[0].to && links[1].to != links[1].from);
    }

    /// It ends at the line of a figure and not at the box around it, and as near whatever the zoom is.
    #[test]
    fn arrows_come_close_to_round_things() {
        let gaps = |zoom: f64| {
            let (mut b, mut r) = board();
            r.init(200, 100).unwrap();
            b.cam.zoom = zoom;
            let circle = Shape::Ellipse([600.0, 450.0], [100.0; 2]);
            let key = shape(&mut b, &mut r, &circle);
            let half = f64::from(r.drawn(key).unwrap().stroke().width) / 2.0;
            let middle = b.world([600.0, 450.0]);
            play(&mut b, &mut r, &[Input::Use(Tool::Arrow)]);
            // In the corner of its box there is nothing to hold on to.
            play(&mut b, &mut r, &at([505.0, 355.0]));
            let corner = b.world([505.0, 355.0]);
            assert_eq!(b.target(corner, &mut r), None);
            play(&mut b, &mut r, &at([300.0, 150.0]));
            play(&mut b, &mut r, &[Input::Primary(true)]);
            play(&mut b, &mut r, &at([560.0, 420.0]));
            play(&mut b, &mut r, &[Input::Primary(false)]);
            let away = |b: &mut Board, r: &mut TileRenderer, m: P| {
                b.land_change(r).unwrap();
                let all = r.document();
                let a = all.iter().find(|d| d.stroke().extra().arrow.is_some());
                let s = a.unwrap().stroke().clone();
                let tip = s.points[1].map(f64::from);
                let away = (tip[0] - m[0]).hypot(tip[1] - m[1]) - 100.0 / zoom - half;
                away / f64::from(s.width)
            };
            let first = away(&mut b, &mut r, middle);
            // Moved while one sees it from far away, it is as near as before.
            b.cam.zoom = zoom / 8.0;
            play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
            let key = r
                .document()
                .iter()
                .find(|d| d.stroke().extra().arrow.is_none())
                .unwrap()
                .key;
            b.select.set(vec![key], &r);
            play(&mut b, &mut r, &[Input::Nudge([40.0, 0.0])]);
            let now = r.bounds(&[key]).unwrap();
            let middle = [(now[0] + now[2]) / 2.0, (now[1] + now[3]) / 2.0];
            [first, away(&mut b, &mut r, middle)]
        };
        for zoom in [2.0, 0.5, 9.0] {
            for gap in gaps(zoom) {
                assert!((gap - 1.2).abs() < 0.1, "{zoom}: {gap}");
            }
        }
    }

    /// Color goes where lines go around something, whoever drew them and in how many strokes.
    #[test]
    fn color_fills_what_several_lines_go_around() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let fills = |r: &mut TileRenderer| -> Vec<(usize, bool)> {
            let all = r.document();
            let all = all.iter().filter_map(|d| {
                let s = d.stroke();
                s.extra().fill.map(|f| (usize::from(s.color[3]), f.hatch))
            });
            all.collect()
        };
        // Straight, as by a hand that does not only give its corners.
        let straight = |c: &[P]| -> Vec<P> {
            let part = |w: &[P]| {
                let (a, b) = (w[0], w[1]);
                (0..20).map(move |i| [0, 1].map(|k| between(a[k], b[k], f64::from(i) / 20.0)))
            };
            let all = c.windows(2).flat_map(part);
            all.chain(c.last().copied()).collect()
        };
        // A large box, and in it a small one from two strokes that do not quite meet.
        stroke(
            &mut b,
            &mut r,
            &straight(&[
                [50.0, 50.0],
                [750.0, 50.0],
                [750.0, 550.0],
                [50.0, 550.0],
                [50.0, 50.0],
            ]),
        );
        stroke(
            &mut b,
            &mut r,
            &straight(&[[200.0, 200.0], [400.0, 200.0], [400.0, 400.0]]),
        );
        stroke(
            &mut b,
            &mut r,
            &straight(&[[390.0, 408.0], [200.0, 400.0], [200.0, 215.0]]),
        );
        play(&mut b, &mut r, &at([300.0, 300.0]));
        let next = [Input::Fill(Inside::Next)];
        play(&mut b, &mut r, &next);
        assert_eq!(fills(&mut r), [(0, false)], "only the small one");
        let new = r.document()[0].clone();
        let (_, size) = bench_core::area::outline(new.stroke()).unwrap();
        assert!((size / 10_000.0 - 1.0).abs() < 0.06, "{size}");
        assert!(select::only_fill(new.stroke()));
        // Once more it is hatched, and then empty again, without anything that is left.
        play(&mut b, &mut r, &next);
        assert_eq!(fills(&mut r), [(0, true)]);
        play(&mut b, &mut r, &next);
        assert!(fills(&mut r).is_empty() && r.document().len() == 3);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(fills(&mut r), [(0, true)]);
        play(&mut b, &mut r, &[Input::Undo, Input::Undo]);
        assert!(r.document().len() == 3);
        // Beside it, the large one is meant.
        play(&mut b, &mut r, &at([600.0, 300.0]));
        play(&mut b, &mut r, &next);
        assert_eq!(fills(&mut r), [(255, false)]);
        // Then the small one again: it is not the large one that changes.
        play(&mut b, &mut r, &at([300.0, 300.0]));
        play(&mut b, &mut r, &next);
        assert_eq!(fills(&mut r).len(), 2);
        // The eraser takes it away as a whole.
        play(&mut b, &mut r, &[Input::Undo, Input::Undo]);
        // The same for two strokes that are chosen, as on a phone.
        let keys = keys_of(&r.document())[1..].to_vec();
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        b.select.set(keys.clone(), &r);
        assert_eq!(b.select.fill, Some(None));
        play(&mut b, &mut r, &[Input::Fill(Inside::Hatching)]);
        assert_eq!((fills(&mut r), b.select.keys.len()), (vec![(0, true)], 3));
        play(&mut b, &mut r, &[Input::Color(1)]);
        let all = r.document();
        let new = all.iter().find(|d| select::only_fill(d.stroke())).unwrap();
        let [red, green, blue, _] = COLORS[1];
        assert_eq!(
            new.stroke().extra().fill.unwrap().color,
            Some([red, green, blue])
        );
        play(&mut b, &mut r, &[Input::Fill(Inside::Nothing)]);
        assert!(fills(&mut r).is_empty() && b.select.fill == Some(None));
        // One of them alone goes around nothing.
        b.select.set(keys[..1].to_vec(), &r);
        assert_eq!(b.select.fill, None);
    }

    /// A line that goes on after it has come back has color only where it goes around something.
    #[test]
    fn ends_that_go_too_far_get_no_color() {
        let turn = |from: f64, to: f64| -> Vec<P> {
            let at = |i: i32| {
                let t = f64::from(i) / 120.0;
                let a = (from + (to - from) * t).to_radians();
                // Its end crosses its beginning and goes on outside.
                let out = 100.0
                    + 30.0 * ((t - 0.85) / 0.15).clamp(0.0, 1.0)
                    + 30.0 * ((0.1 - t) / 0.1).clamp(0.0, 1.0);
                [out * a.cos(), out * a.sin()]
            };
            (0..=120).map(at).collect()
        };
        let s = Stroke {
            points: turn(20.0, 395.0)
                .iter()
                .map(|p| p.map(|v| v as f32))
                .collect(),
            width: 2.0,
            color: COLORS[0],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        let (ring, _) = bench_core::area::outline(&s).unwrap();
        let end = s.points.last().unwrap().map(f64::from);
        let far = |p: &P| (p[0] - end[0]).hypot(p[1] - end[1]);
        assert!(ring.iter().map(far).fold(f64::MAX, f64::min) > 5.0);
        assert!(bench_core::area::holds(&s, [0.0, 0.0]));
    }

    #[test]
    fn parts_of_strokes_can_be_erased() {
        let (mut b, mut r) = three_lines();
        play(
            &mut b,
            &mut r,
            &[Input::Use(Tool::Eraser), Input::Parts(true)],
        );
        play(&mut b, &mut r, &at([200.0, 60.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        for y in [120.0, 180.0, 240.0] {
            play(&mut b, &mut r, &at([200.0, y]));
        }
        // Again across a piece in the same sweep.
        play(&mut b, &mut r, &at([140.0, 60.0]));
        play(&mut b, &mut r, &at([140.0, 120.0]));
        assert!(r.document().len() > 5);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        let n = r.document().len();
        let keys = keys_of(&r.document());
        assert!(keys.is_sorted());
        assert_eq!(
            b.history.of(b.doc.me, 0).last().unwrap().strokes(0).count(),
            2
        );
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(keys_of(&r.document()), keys);
        assert_eq!(r.document().len(), n);
        // Taken back in the middle of a sweep.
        play(&mut b, &mut r, &at([250.0, 280.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        play(&mut b, &mut r, &at([250.0, 320.0]));
        assert_eq!(r.document().len(), n + 1);
        play(&mut b, &mut r, &[Input::Cancel]);
        assert_eq!(keys_of(&r.document()), keys);
    }

    #[test]
    fn images_are_added_and_can_be_erased() {
        let (mut b, mut r) = three_lines();
        let png = crate::photo::encode(&[200; 40 * 20 * 4], 40, 20).unwrap();
        let data = crate::photo::read(png).unwrap();
        play(&mut b, &mut r, &at([200.0, 250.0]));
        act(&mut b, &mut r, Act::Image(data, true));
        assert!(b.look.chosen);
        // As large as its pixels, 2 to a unit.
        let f = r.bounds(&b.select.keys).unwrap();
        assert!((f[2] - f[0] - 20.0).abs() < 1e-3, "{f:?}");
        play(&mut b, &mut r, &[Input::Use(Tool::Eraser)]);
        tap(&mut b, &mut r, [205.0, 250.0]);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 4);
        // First what is drawn on it.
        play(&mut b, &mut r, &[Input::Use(Tool::Brush)]);
        stroke(&mut b, &mut r, &[[196.0, 246.0], [196.0, 254.0]]);
        play(&mut b, &mut r, &[Input::Use(Tool::Eraser)]);
        tap(&mut b, &mut r, [196.0, 250.0]);
        assert_eq!(r.document().len(), 4);
        // Inside, not only at its edge.
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        tap(&mut b, &mut r, [212.0, 254.0]);
        assert_eq!(b.select.keys.len(), 1);
        assert!(
            r.drawn(b.select.keys[0])
                .unwrap()
                .stroke()
                .image()
                .is_some()
        );
        // Its color for the pen.
        play(
            &mut b,
            &mut r,
            &[Input::Use(Tool::Brush), Input::Use(Tool::Pipette)],
        );
        tap(&mut b, &mut r, [212.0, 254.0]);
        assert_eq!(
            (b.look.tool, b.look.color),
            (Tool::Brush, [200, 200, 200, 255])
        );
        play(&mut b, &mut r, &[Input::Undo; 3]);
        assert_eq!(r.document().len(), 3);
    }

    #[test]
    fn a_color_is_drawn_as_it_was_seen_when_it_was_picked() {
        for (dark, dusk) in [(false, 0.0), (true, 1.0)] {
            let look = Look {
                dark,
                dusk,
                ..Look::default()
            };
            for c in [[255, 255, 255, 255], [0, 0, 0, 255], [250, 30, 90, 255]] {
                let seen = look.shown(look.meant(c));
                // Dark paper is not quite black, and white on it not quite white.
                assert!(
                    (0..3).all(|i| seen[i].abs_diff(c[i]) < 36),
                    "{c:?} {seen:?}"
                );
            }
        }
    }

    #[test]
    fn a_resting_pointer_makes_a_shape() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        b.filter = Filter::Line;
        let mut now = Instant::now();
        let mut go = |b: &mut Board, r: &mut TileRenderer, e: Input, ms: u64| {
            now += Duration::from_millis(ms);
            b.handle(now, e, r).unwrap();
            b.tick(now, r);
            b.show_live(r).unwrap();
        };
        let ring = |i: u32| {
            let (sin, cos) = (f64::from(i) / 60.0 * std::f64::consts::TAU).sin_cos();
            Input::Move([400.0 + cos * 150.0, 300.0 + sin * 146.0 + f64::from(i % 3)])
        };
        go(&mut b, &mut r, ring(0), 8);
        go(&mut b, &mut r, Input::Primary(true), 8);
        (1..=60).for_each(|i| go(&mut b, &mut r, ring(i), 8));
        assert!(b.shaped.is_none());
        go(&mut b, &mut r, ring(60), 700);
        assert_eq!(b.shaped, Some(None));
        go(&mut b, &mut r, Input::Primary(false), 8);
        // It is on its way for a moment. Should the app end now, the drawing has it.
        assert!(r.document().is_empty() && b.moving());
        assert_eq!(
            b.rest().picture(&mut r).strokes[0].stroke().handles.len(),
            9
        );
        go(&mut b, &mut r, Input::Move([90.0, 90.0]), 400);
        let all = r.document();
        assert_eq!((all.len(), all[0].stroke().handles.len()), (1, 9));
        assert!(!b.moving() && b.rest().picture(&mut r).strokes.len() == 1);
        // A line follows the pointer until the end.
        go(&mut b, &mut r, Input::Move([100.0, 100.0]), 8);
        go(&mut b, &mut r, Input::Primary(true), 8);
        (0..40).for_each(|i| {
            let i = f64::from(i);
            go(
                &mut b,
                &mut r,
                Input::Move([100.0 + i * 6.0, 100.0 + i.sin()]),
                8,
            );
        });
        go(&mut b, &mut r, Input::Move([334.0, 100.0]), 700);
        go(&mut b, &mut r, Input::Move([300.0, 400.0]), 8);
        go(&mut b, &mut r, Input::Primary(false), 8);
        b.land_change(&mut r).unwrap();
        let line = r.document()[1].stroke().points.clone();
        assert_eq!(line.len(), 2);
        assert_eq!(
            b.pixel(line[1].map(f64::from)).map(f64::round),
            [300.0, 400.0]
        );
    }

    #[test]
    fn everything_can_be_shown_from_anywhere() {
        let (mut b, mut r) = three_lines();
        b.land(&mut r);
        let far = |b: &mut Board, r: &mut TileRenderer, wheel: f64, n: usize| {
            play(b, r, &at([700.0, 500.0]));
            for _ in 0..n {
                play(b, r, &[Input::Wheel(wheel)]);
                b.travel(r);
            }
            b.handle(Instant::now(), Input::Go(View::All), r).unwrap();
            let mut t = Instant::now();
            while b.flight.is_some() {
                t += Duration::from_millis(30);
                b.tick(t, r);
            }
            let keys: Vec<u64> = keys_of(&r.document());
            let f = r.bounds(&keys).unwrap();
            let (from, to) = (b.pixel([f[0], f[1]]), b.pixel([f[2], f[3]]));
            assert!(from[0] >= 90.0 && to[0] <= 710.0, "{from:?} {to:?}");
            assert!(from[1] >= 90.0 && to[1] <= 510.0, "{from:?} {to:?}");
            // One side fills the window.
            let fills =
                (to[0] - from[0] - 608.0).abs() < 8.0 || (to[1] - from[1] - 408.0).abs() < 8.0;
            assert!(fills, "{from:?} {to:?}");
        };
        far(&mut b, &mut r, 1.0, 20);
        far(&mut b, &mut r, 1.0, 400);
        far(&mut b, &mut r, -1.0, 300);
        // A place to come back to, from deep down.
        play(&mut b, &mut r, &[Input::Wheel(1.0); 200]);
        b.travel(&mut r);
        act(&mut b, &mut r, Act::AddMark);
        let (place, cam) = (r.place().clone(), b.cam);
        play(&mut b, &mut r, &[Input::Go(View::Full)]);
        b.land(&mut r);
        assert_eq!((r.depth(), b.cam.zoom), (0, 1.0));
        act(&mut b, &mut r, Act::GoToMark(0));
        b.land(&mut r);
        assert_eq!((r.place(), b.cam), (&place, cam));
    }

    #[test]
    fn without_a_sensor_quick_lines_are_thinner() {
        for pad in [false, true] {
            let (mut b, mut r) = board();
            r.init(200, 100).unwrap();
            (b.filter, b.pad) = (Filter::Line, pad);
            play(&mut b, &mut r, &[Input::UsePressure(true)]);
            let mut now = Instant::now();
            // px in 8 ms.
            for step in [2.0, 40.0] {
                b.handle(now, Input::Move([50.0, 100.0]), &mut r).unwrap();
                b.handle(now, Input::Primary(true), &mut r).unwrap();
                for i in 1..60 {
                    now += Duration::from_millis(8);
                    let to = Input::Move([50.0 + f64::from(i) * step, 100.0]);
                    b.handle(now, to, &mut r).unwrap();
                }
                b.handle(now, Input::Primary(false), &mut r).unwrap();
            }
            let end = |d: &Drawn| *d.stroke().pressure.last().unwrap();
            let ends: Vec<f32> = r.document().iter().map(end).collect();
            assert!(ends[0] > 0.8 && ends[1] < 0.5, "{ends:?}");
        }
    }

    #[test]
    fn a_choice_grows_and_shrinks() {
        let (mut b, mut r) = three_lines();
        let on = |b: &mut Board, r: &mut TileRenderer, a: Also, y: f64| {
            play(b, r, &[Input::Also(a)]);
            tap(b, r, [200.0, y]);
            play(b, r, &[Input::Also(Also::No)]);
            b.select.keys.len()
        };
        assert_eq!(on(&mut b, &mut r, Also::No, 100.0), 1);
        assert_eq!(on(&mut b, &mut r, Also::Add, 200.0), 2);
        assert_eq!(on(&mut b, &mut r, Also::Add, 300.0), 3);
        // Once more takes it away, and so does the other key. Beside everything nothing happens.
        assert_eq!(on(&mut b, &mut r, Also::Add, 300.0), 2);
        assert_eq!(on(&mut b, &mut r, Also::Remove, 100.0), 1);
        assert_eq!(on(&mut b, &mut r, Also::Add, 500.0), 1);
        assert_eq!(on(&mut b, &mut r, Also::No, 500.0), 0);
        // With a lasso.
        choose(&mut b, &mut r, [50.0, 50.0], [350.0, 150.0]);
        play(&mut b, &mut r, &[Input::Also(Also::Add)]);
        choose(&mut b, &mut r, [50.0, 150.0], [350.0, 350.0]);
        assert_eq!(b.select.keys.len(), 3);
        play(&mut b, &mut r, &[Input::Also(Also::Remove)]);
        choose(&mut b, &mut r, [50.0, 50.0], [350.0, 250.0]);
        assert_eq!(b.select.keys.len(), 1);
    }

    #[test]
    fn arrow_keys_move_what_is_chosen_in_one_step() {
        let (mut b, mut r) = three_lines();
        tap(&mut b, &mut r, [200.0, 100.0]);
        let old = begins(&b, &mut r);
        play(&mut b, &mut r, &[Input::Nudge([10.0, 0.0]); 3]);
        play(&mut b, &mut r, &[Input::Nudge([0.0, -1.0])]);
        // 2 px to a point.
        assert_eq!(begins(&b, &mut r)[0], [old[0][0] + 60, old[0][1] - 2]);
        assert_eq!(begins(&b, &mut r)[1..], old[1..]);
        assert_eq!(b.select.keys.len(), 1);
        let new = begins(&b, &mut r);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(begins(&b, &mut r), old);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(begins(&b, &mut r), new);
    }

    /// Somebody else works on the drawing from here on, with all the tools.
    fn sit(b: &mut Board, r: &mut TileRenderer, number: u64) -> u16 {
        play(b, r, &[Input::Use(Tool::Hand), Input::Use(Tool::Select)]);
        b.doc.sit_down(number);
        b.doc.me
    }

    /// Of all strokes: where they begin, and their color.
    fn seen(b: &Board, r: &mut TileRenderer) -> Vec<([i32; 2], [u8; 4])> {
        let colors: Vec<_> = r.document().iter().map(|d| d.stroke().color).collect();
        begins(b, r).into_iter().zip(colors).collect()
    }

    #[test]
    fn everybody_takes_back_what_they_did() {
        let (mut b, mut r) = board();
        let (b, r) = (&mut b, &mut r);
        r.init(200, 100).unwrap();
        let ann = sit(b, r, 1);
        play(b, r, &[Input::Use(Tool::Brush)]);
        stroke(b, r, &[[100.0, 100.0], [300.0, 100.0]]);
        let first = seen(b, r);
        let ben = sit(b, r, 2);
        assert_ne!(ann, ben);
        play(b, r, &[Input::Use(Tool::Brush)]);
        stroke(b, r, &[[100.0, 400.0], [300.0, 400.0]]);
        let both = seen(b, r);
        // The older one goes, because it is hers.
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r), both[1..]);
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r), both[1..]);
        b.redo(ann, r).unwrap();
        assert_eq!(seen(b, r), both);
        b.undo(ben, r).unwrap();
        assert_eq!(seen(b, r), first);
        b.redo(ben, r).unwrap();
        // He colors what she has moved. Each takes back only their own part.
        sit(b, r, 1);
        choose(b, r, [80.0, 60.0], [320.0, 140.0]);
        play(b, r, &[Input::Nudge([0.0, 25.0])]);
        sit(b, r, 2);
        choose(b, r, [80.0, 110.0], [320.0, 190.0]);
        play(b, r, &[Input::Color(3)]);
        let (at, old) = (both[0].0, both[0].1);
        let there = [at[0], at[1] + 50];
        assert_eq!(seen(b, r)[0], (there, COLORS[3]));
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r)[0], (at, COLORS[3]));
        // To take back the stroke itself would take his color from the drawing.
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r)[0], (at, COLORS[3]));
        b.redo(ann, r).unwrap();
        assert_eq!(seen(b, r)[0], (there, COLORS[3]));
        b.undo(ben, r).unwrap();
        assert_eq!(seen(b, r)[0], (there, old));
        // Now it is as she has left it.
        b.undo(ann, r).unwrap();
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r), both[1..]);
        // Both paint the same. Hers cannot come back, because his is there by now.
        b.redo(ann, r).unwrap();
        sit(b, r, 1);
        choose(b, r, [80.0, 60.0], [320.0, 140.0]);
        play(b, r, &[Input::Color(1)]);
        sit(b, r, 2);
        choose(b, r, [80.0, 60.0], [320.0, 140.0]);
        play(b, r, &[Input::Color(2)]);
        b.undo(ann, r).unwrap();
        assert_eq!(seen(b, r)[0], (at, COLORS[2]));
        b.undo(ben, r).unwrap();
        assert_eq!(seen(b, r)[0], (at, COLORS[1]));
    }

    #[test]
    fn what_belongs_together_is_taken_back_together() {
        let (mut b, mut r) = board();
        let (b, r) = (&mut b, &mut r);
        r.init(200, 100).unwrap();
        let ann = sit(b, r, 1);
        play(b, r, &[Input::Use(Tool::Brush)]);
        stroke(b, r, &[[100.0, 100.0], [700.0, 100.0]]);
        play(b, r, &[Input::Use(Tool::Eraser), Input::Parts(true)]);
        stroke(b, r, &[[400.0, 60.0], [400.0, 140.0]]);
        play(b, r, &[Input::Use(Tool::Text)]);
        tap(b, r, [400.0, 400.0]);
        type_text(b, r, "Hallo\nWelt");
        play(b, r, &[Input::Use(Tool::Select)]);
        let all = seen(b, r);
        let strokes = r.document().len();
        // Another one moves the left half, and paints the text.
        let ben = sit(b, r, 2);
        choose(b, r, [80.0, 60.0], [390.0, 140.0]);
        assert_eq!(b.select.keys.len(), 1);
        play(b, r, &[Input::Nudge([0.0, 20.0]), Input::All]);
        play(b, r, &[Input::Color(4)]);
        // Of her steps, none can be taken back as a whole. So nothing goes, not even a part of one.
        let now = seen(b, r);
        for _ in 0..3 {
            b.undo(ann, r).unwrap();
            assert_eq!(seen(b, r), now);
        }
        for _ in 0..3 {
            b.redo(ann, r).unwrap();
            assert_eq!(seen(b, r), now);
        }
        b.undo(ben, r).unwrap();
        b.undo(ben, r).unwrap();
        assert_eq!(seen(b, r), all);
        b.undo(ann, r).unwrap();
        assert!(r.document().len() < strokes);
        b.undo(ann, r).unwrap();
        assert_eq!(r.document().len(), 1);
        b.undo(ann, r).unwrap();
        assert!(r.document().is_empty());
    }

    #[test]
    fn a_layer_stays_if_somebody_else_uses_it() {
        let (mut b, mut r) = board();
        let (b, r) = (&mut b, &mut r);
        r.init(200, 100).unwrap();
        let ann = sit(b, r, 1);
        act(b, r, Act::AddLayer);
        let layer = b.doc.active;
        let ben = sit(b, r, 2);
        play(b, r, &[Input::Use(Tool::Brush)]);
        stroke(b, r, &[[100.0, 100.0], [300.0, 100.0]]);
        b.undo(ann, r).unwrap();
        assert_eq!((b.doc.layers.len(), b.doc.active), (2, layer));
        // She deletes it with everything on it, and he adds another one.
        let ann = sit(b, r, 1);
        act(b, r, Act::RemoveLayer(layer));
        assert!(r.document().is_empty());
        sit(b, r, 2);
        act(b, r, Act::AddLayer);
        let his = b.doc.active;
        b.undo(ann, r).unwrap();
        let ids: Vec<Id> = b.doc.layers.iter().map(|l| l.id).collect();
        assert_eq!(ids, [Id::NONE, layer, his]);
        assert_eq!(r.document()[0].stroke().extra().layer, layer);
        assert_eq!(b.doc.active, his);
        // What comes back finds its layer gone.
        choose(b, r, [80.0, 60.0], [320.0, 140.0]);
        play(b, r, &[Input::Delete]);
        sit(b, r, 1);
        act(b, r, Act::RemoveLayer(layer));
        b.undo(ben, r).unwrap();
        assert_eq!(r.document().len(), 1);
        assert_eq!(r.document()[0].stroke().extra().layer, Id::NONE);
    }

    #[test]
    fn an_arrow_of_another_one_keeps_its_hold() {
        let (mut b, mut r) = board();
        let (b, r) = (&mut b, &mut r);
        r.init(200, 100).unwrap();
        let ann = sit(b, r, 1);
        shape(b, r, &Shape::Lines(vec![[100.0, 100.0], [300.0, 100.0]]));
        play(b, r, &[Input::Use(Tool::Arrow)]);
        stroke(b, r, &[[200.0, 500.0], [200.0, 102.0]]);
        let ben = sit(b, r, 2);
        play(b, r, &[Input::Use(Tool::Arrow)]);
        stroke(b, r, &[[500.0, 500.0], [202.0, 102.0]]);
        let link = |r: &mut TileRenderer, i: usize| r.document()[i].stroke().extra().clone();
        let to = link(r, 2).arrow.unwrap().to;
        assert!(to.is_some() && to == link(r, 0).group);
        // Hers goes, but what his points at still has its name.
        b.undo(ann, r).unwrap();
        let left = r.document().len();
        assert_eq!(link(r, 0).group, to);
        b.undo(ben, r).unwrap();
        assert!(r.document().len() < left);
    }

    #[test]
    fn places_can_be_sorted_and_come_back() {
        let (mut b, mut r) = three_lines();
        for _ in 0..3 {
            act(&mut b, &mut r, Act::AddMark);
            play(&mut b, &mut r, &[Input::Wheel(1.0)]);
        }
        let names =
            |b: &Board| -> Vec<String> { b.doc.marks.iter().map(|m| m.name.clone()).collect() };
        act(&mut b, &mut r, Act::NameMark(2, " Hof ".into()));
        act(&mut b, &mut r, Act::MoveMark(2, true));
        assert_eq!(names(&b), ["Place 1", "Hof", "Place 2"]);
        act(&mut b, &mut r, Act::MoveMark(0, true));
        act(&mut b, &mut r, Act::RemoveMark(0));
        act(&mut b, &mut r, Act::NameMark(1, "Baum".into()));
        assert_eq!(names(&b), ["Hof", "Baum"]);
        // Names stay when something else is taken back, and so do the layers that are shown.
        act(&mut b, &mut r, Act::ShowLayer(Id::NONE, false));
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(names(&b), ["Place 1", "Hof", "Baum"]);
        assert!(!b.doc.layers[0].visible);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(names(&b), ["Place 1", "Baum", "Hof"]);
        play(&mut b, &mut r, &[Input::Redo; 2]);
        assert_eq!(names(&b), ["Hof", "Baum"]);
    }

    #[test]
    fn emojis_are_a_part_of_the_text() {
        let (mut b, mut r) = three_lines();
        play(&mut b, &mut r, &at([200.0, 500.0]));
        act(&mut b, &mut r, Act::PasteText("Hi 😀👍🏽".into(), true));
        let images = |r: &mut TileRenderer| -> Vec<Drawn> {
            let mut all = r.document();
            all.retain(|d| d.stroke().image().is_some());
            all
        };
        let found = images(&mut r);
        assert_eq!(found.len(), 2);
        assert!(found[0].stroke().image() != found[1].stroke().image());
        let text = found[0].stroke().extra().text.clone().unwrap();
        assert_eq!(&*text.content, "Hi 😀👍🏽");
        // It is a picture in colors.
        let px = &found[0].stroke().image().unwrap().data.rgba;
        let yellow = |p: &[u8; 4]| p[3] == 255 && p[0] > 200 && p[1] > 150 && p[2] < 130;
        assert!(px.as_chunks::<4>().0.iter().filter(|p| yellow(p)).count() > 2000);
        // Saved and read again.
        let p = b.picture(&mut r);
        let file = crate::file::encode(&p.strokes, &p.at, p.cam, &p.doc);
        let read = crate::file::decode(&file).unwrap();
        let again = read
            .strokes
            .iter()
            .filter(|(_, s)| s.image().is_some() && s.extra().text.is_some());
        assert_eq!(again.count(), 2);
        // Erased with the text, by a touch of the picture alone.
        let n = r.document().len();
        let b0 = bench_core::cull::bbox(found[0].stroke()).map(f64::from);
        let middle = b.pixel([(b0[0] + b0[2]) / 2.0, (b0[1] + b0[3]) / 2.0]);
        play(&mut b, &mut r, &[Input::Use(Tool::Eraser)]);
        tap(&mut b, &mut r, middle);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), n);
        // Opened again with a double tap, more can be typed.
        play(&mut b, &mut r, &[Input::Use(Tool::Text)]);
        tap(&mut b, &mut r, middle);
        assert_eq!(b.opened.as_ref().map(|o| o.0.as_str()), Some("Hi 😀👍🏽"));
    }

    /// With the hand from one place to another.
    fn pull(b: &mut Board, r: &mut TileRenderer, from: P, to: P) {
        play(b, r, &[Input::Use(Tool::Hand)]);
        play(b, r, &at(from));
        play(b, r, &[Input::Primary(true)]);
        for k in 1..=5 {
            let t = f64::from(k) / 5.0;
            play(b, r, &at([0, 1].map(|i| between(from[i], to[i], t))));
            b.show_live(r).unwrap();
        }
        play(b, r, &[Input::Primary(false)]);
    }

    fn shape(b: &mut Board, r: &mut TileRenderer, s: &Shape) -> u64 {
        let px = |p: P| b.world(p);
        let s = match s {
            Shape::Lines(c) => Shape::Lines(c.iter().map(|p| px(*p)).collect()),
            Shape::Ellipse(m, r) => Shape::Ellipse(px(*m), r.map(|v| v / b.cam.zoom)),
        };
        let mut new = Stroke {
            points: Vec::new(),
            width: 2.0,
            color: COLORS[0],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        shapes::put(&s, &mut new);
        b.finish_extra(&mut new, None);
        let key = r.finish_live(new).unwrap();
        let mut step = Step::default();
        step.add(Vec::new(), r.drawn(key).into_iter().collect());
        b.note(step, r);
        key
    }

    #[test]
    fn the_hand_moves_and_bends() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let points = |b: &Board, r: &TileRenderer, k: u64| -> Vec<P> {
            let d = r.drawn(k).unwrap();
            let all = d.stroke().points.iter();
            all.map(|p| b.pixel(p.map(f64::from)).map(f64::round))
                .collect()
        };
        let c = [
            [100.0, 100.0],
            [300.0, 100.0],
            [300.0, 200.0],
            [100.0, 200.0],
            [100.0, 100.0],
        ];
        let k = shape(&mut b, &mut r, &Shape::Lines(c.to_vec()));
        // A corner, which is the first and the last point.
        pull(&mut b, &mut r, [101.0, 99.0], [61.0, 69.0]);
        let mut new = c;
        (new[0], new[4]) = ([60.0, 70.0], [60.0, 70.0]);
        assert_eq!(points(&b, &r, k), new);
        assert!(!b.look.chosen && !b.pressed());
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(points(&b, &r, k), c);
        // An edge of a rectangle, which stays one.
        pull(&mut b, &mut r, [300.0, 150.0], [350.0, 190.0]);
        assert_eq!(points(&b, &r, k)[1..3], [[350.0, 100.0], [350.0, 200.0]]);
        // Inside it moves as a whole, and beside it the canvas does.
        pull(&mut b, &mut r, [200.0, 150.0], [230.0, 160.0]);
        assert_eq!(points(&b, &r, k)[0], [130.0, 110.0]);
        assert_eq!(points(&b, &r, k)[2], [380.0, 210.0]);
        let (doc, cam) = (keys_of(&r.document()), b.cam.center);
        pull(&mut b, &mut r, [600.0, 500.0], [620.0, 500.0]);
        assert_eq!(
            (keys_of(&r.document()), b.cam.center),
            (doc, [cam[0] - 10.0, cam[1]])
        );
        b.cam.center = cam;
        // Taken back while it is held.
        let before = points(&b, &r, k);
        play(&mut b, &mut r, &at([130.0, 110.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        play(&mut b, &mut r, &at([30.0, 10.0]));
        assert!(r.drawn(k).is_none());
        // Should the app end now, the drawing has it.
        assert_eq!(b.rest().picture(&mut r).strokes.len(), 1);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(points(&b, &r, k), before);
        assert!(!b.pressed());
    }

    #[test]
    fn a_curve_gives_way_near_the_hand() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let k = shape(
            &mut b,
            &mut r,
            &Shape::Ellipse([400.0, 300.0], [150.0, 150.0]),
        );
        // Its right end is pulled out.
        pull(&mut b, &mut r, [550.0, 300.0], [650.0, 300.0]);
        let d = r.drawn(k).unwrap();
        let all: Vec<P> = d
            .stroke()
            .points
            .iter()
            .map(|p| b.pixel(p.map(f64::from)))
            .collect();
        let most =
            |i: usize, sign: f64| all.iter().map(|p| p[i] * sign).fold(f64::MIN, f64::max) * sign;
        assert!((most(0, 1.0) - 650.0).abs() < 1.0, "{}", most(0, 1.0));
        assert!((most(0, -1.0) - 250.0).abs() < 1.0, "{}", most(0, -1.0));
        assert!((most(1, 1.0) - 450.0).abs() < 3.0, "{}", most(1, 1.0));
        // No corners.
        let bend = |w: &[P]| {
            let (u, v) = (
                [w[1][0] - w[0][0], w[1][1] - w[0][1]],
                [w[2][0] - w[1][0], w[2][1] - w[1][1]],
            );
            (u[0] * v[1] - u[1] * v[0])
                .atan2(u[0] * v[0] + u[1] * v[1])
                .abs()
        };
        let worst = all.windows(3).map(bend).fold(0.0, f64::max);
        assert!(worst < 0.35, "{worst}");
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.drawn(k).unwrap().stroke().points.len(), 9);
    }

    #[test]
    fn an_arrow_gets_another_aim() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let square = |x: f64, y: f64| {
            let c = [
                [x, y],
                [x + 60.0, y],
                [x + 60.0, y + 60.0],
                [x, y + 60.0],
                [x, y],
            ];
            Shape::Lines(c.to_vec())
        };
        let keys = [(100.0, 100.0), (500.0, 100.0), (500.0, 400.0)]
            .map(|(x, y)| shape(&mut b, &mut r, &square(x, y)));
        play(&mut b, &mut r, &[Input::Use(Tool::Arrow)]);
        stroke(&mut b, &mut r, &[[130.0, 130.0], [530.0, 130.0]]);
        let arrow = |r: &mut TileRenderer| {
            let all = r.document();
            all.into_iter()
                .find(|d| d.stroke().extra().arrow.is_some())
                .unwrap()
        };
        let group = |r: &TileRenderer, k: u64| r.drawn(k).unwrap().stroke().extra().group;
        let old = arrow(&mut r);
        assert_eq!(old.stroke().extra().arrow.unwrap().to, group(&r, keys[1]));
        let tip = b.pixel(old.stroke().points[1].map(f64::from));
        pull(&mut b, &mut r, tip, [530.0, 430.0]);
        let new = arrow(&mut r);
        let link = new.stroke().extra().arrow.unwrap();
        assert_eq!(link.from, group(&r, keys[0]));
        assert!(link.to.is_some() && link.to == group(&r, keys[2]));
        // It ends before the third square, and follows that one now.
        let tip = b.pixel(new.stroke().points[1].map(f64::from));
        assert!(
            (400.0..505.0).contains(&tip[0]) && tip[1] > 380.0,
            "{tip:?}"
        );
        pull(&mut b, &mut r, [530.0, 440.0], [630.0, 440.0]);
        let moved = b.pixel(arrow(&mut r).stroke().points[1].map(f64::from));
        assert!(moved[0] > tip[0] + 60.0, "{moved:?} {tip:?}");
        play(&mut b, &mut r, &[Input::Undo, Input::Undo]);
        assert_eq!(arrow(&mut r).stroke().points, old.stroke().points);
        assert!(group(&r, keys[2]).is_none());
    }

    #[test]
    fn finds_are_shown_where_they_are() {
        let (mut b, mut r) = three_lines();
        let mut now = Instant::now();
        let mut rest = |b: &mut Board, r: &mut TileRenderer| {
            for _ in 0..200 {
                now += Duration::from_millis(8);
                b.tick(now, r);
                b.travel(r);
                b.show_live(r).unwrap();
            }
        };
        play(&mut b, &mut r, &at([200.0, 500.0]));
        act(&mut b, &mut r, Act::PasteText("Hochbeet".into(), true));
        act(&mut b, &mut r, Act::AddMark);
        act(&mut b, &mut r, Act::AddLayer);
        let upper = b.doc.active;
        // Far away and small, in a layer that is then hidden.
        play(
            &mut b,
            &mut r,
            &[Input::Scroll([-9000.0, 300.0]), Input::Wheel(-9.0)],
        );
        act(&mut b, &mut r, Act::PasteText("Rechnung\nMai".into(), true));
        play(
            &mut b,
            &mut r,
            &[Input::Wheel(-6.0), Input::Scroll([2000.0, 0.0])],
        );
        act(&mut b, &mut r, Act::UseLayer(Id::NONE));
        act(&mut b, &mut r, Act::ShowLayer(upper, false));
        play(&mut b, &mut r, &[Input::Leave, Input::Leave]);
        let (place, cam) = (r.place().clone(), b.cam);
        act(&mut b, &mut r, Act::Search);
        let all = b.entries.take().unwrap();
        let names: Vec<(&str, bool)> = all.iter().map(|e| (e.name.as_str(), e.hidden)).collect();
        let expected = [
            ("Place 1", false),
            ("Layer 2", true),
            ("Layer 1", false),
            ("Rechnung\nMai", true),
            ("Hochbeet", false),
        ];
        assert_eq!(names, expected);
        let middle = |b: &Board, r: &mut TileRenderer, e: &Entry| {
            let Kind::Text(keys, _) = &e.kind else {
                panic!()
            };
            let f = r.bounds(keys).unwrap();
            let (p, q) = (b.pixel([f[0], f[1]]), b.pixel([f[2], f[3]]));
            ([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0], q[1] - p[1])
        };
        // Only looked at: nothing in the drawing changes.
        let doc = b.doc.clone();
        act(&mut b, &mut r, Act::LookAt(all[4].kind.clone(), false));
        rest(&mut b, &mut r);
        let (at, high) = middle(&b, &mut r, &all[4]);
        assert!(
            (at[0] - 400.0).abs() < 30.0 && (330.0..460.0).contains(&at[1]),
            "{at:?}"
        );
        assert!((15.0..150.0).contains(&high), "{high}");
        assert!(b.glow.is_some() && !b.moving());
        act(&mut b, &mut r, Act::LookAt(all[3].kind.clone(), false));
        rest(&mut b, &mut r);
        assert_eq!(b.doc, doc);
        // Back to where it began.
        act(&mut b, &mut r, Act::EndSearch(false));
        rest(&mut b, &mut r);
        assert_eq!((r.place(), b.glow.is_none()), (&place, true));
        assert!((b.cam.zoom / cam.zoom - 1.0).abs() < 1e-9);
        // For sure: the layer is shown, and the frame goes after a while.
        act(&mut b, &mut r, Act::Search);
        act(&mut b, &mut r, Act::LookAt(all[3].kind.clone(), true));
        act(&mut b, &mut r, Act::EndSearch(true));
        assert!(b.doc.is_visible(upper));
        rest(&mut b, &mut r);
        let (at, _) = middle(&b, &mut r, &all[3]);
        assert!((at[0] - 400.0).abs() < 60.0, "{at:?}");
        assert!(b.glow.is_none() && !b.moving());
        act(&mut b, &mut r, Act::LookAt(all[1].kind.clone(), true));
        assert_eq!(b.doc.active, upper);
    }

    #[test]
    fn finds_are_beside_the_search() {
        let (mut b, mut r) = three_lines();
        (b.size, b.scale) = ([1200.0, 800.0], 1.0);
        play(&mut b, &mut r, &at([200.0, 700.0]));
        act(&mut b, &mut r, Act::PasteText("Hochbeet".into(), true));
        play(&mut b, &mut r, &[Input::Leave, Input::Leave]);
        let to = |b: &mut Board, r: &mut TileRenderer, sure: bool| {
            act(b, r, Act::Search);
            let all = b.entries.take().unwrap();
            let e = all.iter().find(|e| e.name == "Hochbeet").unwrap();
            let Kind::Text(keys, _) = &e.kind else {
                panic!()
            };
            b.act(Act::LookAt(e.kind.clone(), sure), r).unwrap();
            b.land(r);
            let f = r.bounds(keys).unwrap();
            b.pixel([(f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0])
                .map(f64::round)
        };
        // From 436 to 1200.
        let beside = to(&mut b, &mut r, false);
        assert!(
            (beside[0] - 818.0).abs() < 2.0 && (beside[1] - 400.0).abs() < 2.0,
            "{beside:?}"
        );
        // Confirmed, it stays there. Without a look before, it goes to the middle.
        assert_eq!(to(&mut b, &mut r, true), beside);
        b.glow = None;
        let middle = to(&mut b, &mut r, true);
        assert!((middle[0] - 600.0).abs() < 2.0, "{middle:?}");
    }

    #[test]
    fn a_text_is_erased_as_a_whole_and_nothing_else() {
        let (mut b, mut r) = three_lines();
        play(&mut b, &mut r, &at([200.0, 500.0]));
        act(&mut b, &mut r, Act::PasteText("Hallo".into(), true));
        let n = r.document().len();
        assert!(n > 6);
        let e = |d: &&Drawn| d.stroke().extra().text.is_some();
        let p = r.document().iter().find(e).unwrap().stroke().points[0];
        play(&mut b, &mut r, &[Input::Use(Tool::Eraser)]);
        let p = b.pixel(p.map(f64::from));
        tap(&mut b, &mut r, p);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), n);
        // In one group with the lines it is a part of one thing, which goes as a whole.
        play(&mut b, &mut r, &[Input::Use(Tool::Select), Input::All]);
        play(
            &mut b,
            &mut r,
            &[Input::Group(true), Input::Use(Tool::Eraser)],
        );
        tap(&mut b, &mut r, p);
        assert!(r.document().is_empty());
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), n);
    }

    #[test]
    fn pressure_makes_thinner_lines() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        b.filter = Filter::Line;
        play(
            &mut b,
            &mut r,
            &[Input::UsePressure(true), Input::Pressure(0.1)],
        );
        play(&mut b, &mut r, &at([100.0, 100.0]));
        play(&mut b, &mut r, &[Input::Primary(true)]);
        for i in 0..100 {
            let v = f64::from(i);
            play(&mut b, &mut r, &[Input::Pressure((v / 100.0) as f32)]);
            play(&mut b, &mut r, &at([100.0 + v * 5.0, 100.0]));
        }
        play(&mut b, &mut r, &[Input::Primary(false)]);
        let all = r.document();
        let s = all[0].stroke();
        assert_eq!(s.pressure.len(), s.points.len());
        assert!(s.pressure[2] < 0.5 && *s.pressure.last().unwrap() > 0.8);
        assert!(s.pressure.windows(2).all(|p| p[1] > p[0] - 0.02));
    }

    #[test]
    fn a_marker_lies_below_ink_and_above_images() {
        let (mut b, mut r) = three_lines();
        let order = |r: &mut TileRenderer| -> Vec<char> {
            let kind = |s: &Stroke| match s {
                s if s.image().is_some() => 'i',
                s if s.color[3] < 255 => 'm',
                _ => 'l',
            };
            r.document().iter().map(|d| kind(d.stroke())).collect()
        };
        play(&mut b, &mut r, &[Input::Nib(Nib::Marker)]);
        stroke(&mut b, &mut r, &[[90.0, 100.0], [310.0, 100.0]]);
        assert_eq!(order(&mut r), ['m', 'l', 'l', 'l']);
        let png = crate::photo::encode(&[200; 40 * 20 * 4], 40, 20).unwrap();
        play(&mut b, &mut r, &at([600.0, 400.0]));
        act(
            &mut b,
            &mut r,
            Act::Image(crate::photo::read(png).unwrap(), true),
        );
        play(&mut b, &mut r, &[Input::Nib(Nib::Pen)]);
        stroke(&mut b, &mut r, &[[500.0, 400.0], [700.0, 400.0]]);
        play(&mut b, &mut r, &[Input::Nib(Nib::Marker)]);
        stroke(&mut b, &mut r, &[[500.0, 405.0], [700.0, 405.0]]);
        assert_eq!(order(&mut r), ['m', 'l', 'l', 'l', 'i', 'm', 'l']);
        play(
            &mut b,
            &mut r,
            &[Input::Undo, Input::Undo, Input::Redo, Input::Redo],
        );
        assert_eq!(order(&mut r), ['m', 'l', 'l', 'l', 'i', 'm', 'l']);
    }
}
