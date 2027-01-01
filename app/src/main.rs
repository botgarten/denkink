//! One window, one canvas, one brush.
//!
//! Draw with the left button. Move the canvas with two fingers or the right button, zoom by
//! pinching or with the wheel.
//!
//! B is the pen, M the marker, S a pen that glows, E the eraser, W writes text, A draws arrows that hold
//! on to things, V chooses strokes, D moves and bends them, I takes a color. 1 to 6 are colors, + and -
//! the width. A stroke at whose end the pointer rests becomes a line, a rectangle, a triangle or a
//! circle. C colors its inside: that of what is chosen, or of the shape at the pointer.
//!
//! What is chosen can be dragged, scaled at the corners and turned at the knob. Command-C, X and V
//! also work between drawings and with other apps, Command-G makes a group, Command-] and [ put it in
//! front or behind, Shift-Command-L locks it. Backspace deletes it, and also what the pen, the marker, the arrow or the
//! hand has just drawn or held.
//!
//! F shows everything, 0 the actual size, K the places to come back to, L the layers, N dark paper, G
//! all drawings, H hides the controls, ? shows all keys. U or Command-Z takes back, with Shift it comes back.
//!
//! Drawings are saved on their own. Command-S gives one a name and a place, Command-O opens one,
//! Command-N starts a new one, Shift-Command-E exports, Shift-Command-I inserts an image.
//!
//! T turns the trackpad into a drawing pad and back, Escape also ends it: one finger draws where it
//! lies within the frame, two fingers move and zoom.
//!
//! denkink mcp --agent NAME    lets a program that speaks MCP sit down at the table, see `mcp`
//! denkink [FILE] [--strokes N] [--taper] [--log out.csv]
//!   --record FILE     records 20 s of input from the first press on, then ends
//!   --replay FILE     plays a recording with its original timing, then ends
//!   --phase MS        how long before a frame the first event of a recording arrives
//!   --warm MS         how often to do so, to keep the document mapped for the GPU, 0 = never
//!   --steps           also logs when the GPU began, with threads that watch it all the time
//!   --rest            lets the window rest between the strokes of a recording
//!   --smooth FILTER   none, line, window, exponential or one-euro. Drawing by hand starts
//!                     with line, recordings and benchmarks with none
//!   --smooth-table F  prints lag, jitter and cost of all filters for recordings, no window
//!   --pad             starts with the trackpad as a drawing pad
//!   --pad-size SHARE  part of the window that the trackpad covers, 0.7 by default
//!   --run SCENARIO    pan, zoom, append or idle at the display's own pace, then ends
//!   --frames N        length of `--run`
//!   --queue N         pictures that may wait for the display, 1 or 2
//!   --try             paper of its own in a temporary folder, and no drawing is touched
//!   --share           shares the drawing at once, and writes the invitation here
//!   --join LINK       asks there to come in
//!   --name NAME       how others see the person here, this time
//!   --others N        so many simulated others work at the same board, on paper as with --try
//!   --pictures FOLDER they bring the images in there and order them by the folders inside of it
//!   --rate R          how many changes each of them makes in a second, 0.5 by default
//!   --check           compares the last picture with the same strokes drawn directly

// Without a black window beside the app. What is written there is seen nevertheless, see `keep_messages`.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod along;
mod controls;
#[cfg(test)]
mod demo;
mod gallery;
mod keys;
mod log;
mod pad;
mod panels;
#[cfg(any(target_os = "linux", windows))]
mod pc;
mod people;
mod seats;
mod warm;

use denkink_core::{
    agents, board, brand, contacts, crew, crowd, cursor, desk, doc, face, icons, input, kept,
    library, link, logo, mcp, opens, photo, picture, script, search, session, settings, skin,
    smooth, store, system, talk, wheel,
};
#[cfg(test)]
use denkink_core::{font, trial};

use anyhow::Context as _;
use backend_capsule::{Drawn, Kit, Shot, TileRenderer};
use bench_core::camera::{Cameras, Scenario};
use bench_core::{Id, Stroke, workload};
use board::{Act, Board, Look, Rest, Scene};
use contacts::{Contacts, Next};
use controls::{Controls, Goes, Naming, Open, Seen};
use crowd::Crowd;
use desk::HOME;
use doc::Doc;
use input::{Also, Input, Inside, Recorder, Tool, Trace, View};
use kept::{Back, Kept};
use library::{Glance, Library, News, Spot};
use log::{GpuClock, Log, Row};
use opens::Coming;
use people::Device;
use photo::here;
use picture::{Gpu, Job, Painter, Take, To, clipboard};
use rune::compose::{Compositor, Frame};
use rune::{
    App, AppSpec, Color, Cx, El, FileDialogOptions, LogicalKey, PointerGrab, PointerMode, TextEdit,
    Tx, Waker, WindowEvent, el,
};
use search::Kind;
use settings::{Nib, Settings};
use smooth::Filter;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::{Store, TITLE, title_of};
use warm::Warmer;

const SLOT: u32 = 1;
/// The window in points: 2560x1600 px on the built-in display, like the benchmarks.
const WINDOW: (f32, f32) = (1280.0, 800.0);
const RECORDING: Duration = Duration::from_secs(20);
/// Frames before `--run` moves anything, so that the first tiles are done and the clock is up.
const WARM_UP: usize = 120;
/// When the trackpad's events arrive before the frame that shows them. While drawing by hand it was
/// 0.5 ms at the median and at most 0.8 ms at the 95th percentile, because macOS delivers them in
/// step with the display.
const PHASE_MS: f64 = 0.5;
/// How often a resting window uses the document, so that it stays mapped for the GPU.
const WARM_MS: u64 = 250;
/// How long the document stays mapped for the GPU after the last frame.
const KEEP_WARM: Duration = Duration::from_secs(10);
/// Frames after the last measured one, until its time on the screen is known.
const TAIL: usize = 12;
/// Times of so many frames are kept while nobody measures. Those of the GPU arrive a few frames later.
const KEPT_FRAMES: usize = 2048;
const PAD_TITLE: &str = "Drawing with the trackpad. Esc ends it";
const PAD_SHARE: f64 = 0.7;
/// Shape of a trackpad, until the first touch tells it.
const PAD_SHAPE: [f64; 2] = [1.6, 1.0];

/// What is at the top of this file.
fn help() -> String {
    let lines = include_str!("main.rs").lines();
    let lines = lines.map_while(|l| l.strip_prefix("//!"));
    let lines: Vec<&str> = lines.map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
    lines.join("\n")
}

#[derive(Default)]
struct Args {
    file: Option<PathBuf>,
    strokes: usize,
    taper: bool,
    check: bool,
    frames: Option<usize>,
    phase: Option<f64>,
    rest: bool,
    steps: bool,
    warm: Option<u64>,
    smooth: Option<Filter>,
    table: Vec<PathBuf>,
    queue: Option<u32>,
    log: Option<PathBuf>,
    pad: bool,
    pad_size: Option<f64>,
    trying: bool,
    share: bool,
    join: Option<String>,
    name: Option<String>,
    others: usize,
    rate: Option<f64>,
    pictures: Option<PathBuf>,
    record: Option<PathBuf>,
    replay: Option<PathBuf>,
    run: Option<Scenario>,
}

impl Args {
    fn parse() -> anyhow::Result<Self> {
        let mut a = Self::default();
        let mut it = std::env::args().skip(1);
        while let Some(name) = it.next() {
            let mut value = || it.next().with_context(|| format!("{name} needs a value"));
            match name.as_str() {
                "--strokes" => a.strokes = value()?.parse()?,
                "--frames" => a.frames = Some(value()?.parse()?),
                "--queue" => a.queue = Some(value()?.parse()?),
                "--log" => a.log = Some(value()?.into()),
                "--record" => a.record = Some(value()?.into()),
                "--replay" => a.replay = Some(value()?.into()),
                "--run" => {
                    let v = value()?;
                    let v = if v == "idle" { "static" } else { &v };
                    a.run = Some(Scenario::parse(v).context("unknown scenario")?);
                }
                "--phase" => a.phase = Some(value()?.parse()?),
                "--warm" => a.warm = Some(value()?.parse()?),
                "--steps" => a.steps = true,
                "--rest" => a.rest = true,
                "--smooth" => a.smooth = Some(Filter::parse(&value()?).context("unknown filter")?),
                "--smooth-table" => a.table = it.by_ref().map(PathBuf::from).collect(),
                "--pad" => a.pad = true,
                "--pad-size" => {
                    let v: f64 = value()?.parse()?;
                    anyhow::ensure!((0.1..=1.0).contains(&v), "--pad-size goes from 0.1 to 1");
                    a.pad_size = Some(v);
                }
                "--taper" => a.taper = true,
                "--check" => a.check = true,
                "--try" => a.trying = true,
                "--help" | "-h" => {
                    println!("{}", help());
                    std::process::exit(0);
                }
                "--share" => a.share = true,
                "--join" => a.join = Some(value()?),
                "--name" => a.name = Some(value()?),
                "--others" => a.others = value()?.parse()?,
                "--pictures" => a.pictures = Some(value()?.into()),
                "--rate" => {
                    let v: f64 = value()?.parse()?;
                    anyhow::ensure!((0.01..=100.0).contains(&v), "--rate goes from 0.01 to 100");
                    a.rate = Some(v);
                }
                _ if !name.starts_with('-') && a.file.is_none() => a.file = Some(name.into()),
                _ => anyhow::bail!("unknown option {name}"),
            }
        }
        anyhow::ensure!(
            a.pictures.is_none() || a.others > 0,
            "--pictures is for --others"
        );
        // They must not scribble into anybody's drawing.
        a.trying |= a.others > 0;
        let own = !a.trying || a.file.is_none();
        anyhow::ensure!(
            own,
            "--try and --others use paper of their own, without a file"
        );
        Ok(a)
    }

    /// Benchmarks and recordings do not touch anybody's drawings.
    fn keeps_drawings(&self) -> bool {
        let tests = self.record.is_some() || self.replay.is_some() || self.run.is_some();
        self.file.is_some() || !(tests || self.strokes > 0 || self.trying)
    }
}

/// What the keyboard asks of the drawing as a whole.
enum Command {
    New,
    Open(PathBuf),
    SaveAs(PathBuf),
    Save,
    /// Of what is chosen, or everything.
    Picture(PathBuf),
    /// Looks which drawings there are.
    List,
    Trash(PathBuf),
    Rename(PathBuf, String),
    /// Opens a drawing where something with this name was found.
    Visit(PathBuf, String, Spot),
    /// The drawing of somebody else has come.
    Joined(Box<session::Drawing>),
}

/// What was found in another drawing, as it looks there.
struct Peek {
    source: Arc<library::Source>,
    spot: Spot,
    /// None: it is still being made, or it cannot be.
    picture: Option<rune::Pixels>,
}

/// What the window's callbacks share.
#[derive(Default)]
struct Shared {
    queue: Vec<(Instant, Input)>,
    log: Log,
    waker: Option<Waker>,
    /// A recorded event is due while the window rests.
    due: Arc<AtomicBool>,
    pad: PadMode,
    #[cfg(not(target_os = "macos"))]
    scrolls: pc::Scrolls,
    #[cfg(not(target_os = "macos"))]
    screen: pc::Screen,
    #[cfg(not(target_os = "macos"))]
    turned: pc::Turned,
    commands: Vec<Command>,
    store: Option<Store>,
    painter: Option<Painter>,
    /// For the window's title: the drawing, or what went wrong.
    title: String,
    shown_title: String,
    look: Look,
    shown_look: Look,
    /// What the panels asked for.
    acts: Vec<Act>,
    /// The same from other threads, which read images.
    arrived: Arc<Mutex<Vec<Act>>>,
    /// Of the drawing, as the panels show it.
    doc: Doc,
    /// A text that was opened, and the bytes that what is marked ends before, the caret last.
    opened: Option<(String, [usize; 2])>,
    /// What others have written in the text that is typed here.
    retyped: Option<script::Retyped>,
    /// Where the caret is, points.
    caret: Option<[f64; 2]>,
    /// The panels have to be drawn again, whatever `look` says.
    new_view: bool,
    /// The clipboard's count when something was copied here.
    copied_at: Option<isize>,
    gallery: gallery::Gallery,
    search: search::Search,
    /// There is something else to search in.
    new_search: bool,
    /// Knows the other drawings, since the first search.
    library: Option<Library>,
    peek: Option<Peek>,
    /// Where the pictures for it are made.
    gpu: Option<Gpu>,
    settings: Settings,
    /// Somebody uses the app, so it also takes what other apps have copied. Not in measurements.
    by_hand: bool,
    controls: Controls,
    /// The system says that nothing should move that does not have to.
    calm: bool,
    /// Something is being drawn, moved or erased.
    pressed: bool,
    /// What is seen of others at the board.
    others: Scene,
    /// Names that fit to what is being typed after an @, the best one first.
    names: Vec<String>,
    /// Which of them is taken next.
    name_at: usize,
    /// What Return does with what is typed, where that is not known by itself.
    hint: Option<&'static str>,
    /// What agents ask for, and the way in for them while a table is open.
    questions: agents::Questions,
    /// Agents that are started from here, what the window shows of them, and what the person wants of them.
    crew: Option<crew::Crew>,
    helpers: crew::Seen,
    orders: Vec<crew::Order>,
    door: Option<agents::Door>,
    /// Others at other computers, what the window shows of that, and what the person wants of it.
    session: Option<session::Session>,
    people: people::Seen,
    people_orders: Vec<people::Order>,
    contacts: Option<Contacts>,
    /// The file of an invitation that the app was started with.
    #[cfg(not(target_os = "macos"))]
    invitation: Option<PathBuf>,
    /// Where to go once the own copy of that drawing is open.
    goes_to: Option<link::Invitation>,
    /// What the system says to the microphone, once it has said it.
    answers: Arc<Mutex<Vec<(Device, bool)>>>,
    /// The app says hello on paper with nothing on it: since when, until somebody begins.
    hello: Option<Instant>,
    /// A drawing is on its way.
    opens: Option<opens::Opens>,
    /// Somebody who thinks along.
    mind: along::Mind,
}

struct PadMode {
    on: bool,
    /// Turn it on with the first event of the window.
    wanted: bool,
    fingers: pad::Pad,
    /// When fingers were reported since the pad was turned on.
    reports: Vec<Instant>,
    /// Width and height of the trackpad.
    shape: [f64; 2],
    share: f64,
    /// Points.
    window: [f64; 2],
    scale: f64,
}

impl Default for PadMode {
    fn default() -> Self {
        Self {
            on: false,
            wanted: false,
            fingers: Default::default(),
            reports: Vec::new(),
            shape: PAD_SHAPE,
            share: PAD_SHARE,
            window: [WINDOW.0, WINDOW.1].map(f64::from),
            scale: 2.0,
        }
    }
}

impl PadMode {
    /// In points.
    fn frame(&self) -> [f64; 4] {
        pad::frame(self.window, self.shape, self.share)
    }

    /// How often the trackpad reported while a finger was down.
    fn summary(&mut self) -> String {
        let times = std::mem::take(&mut self.reports);
        let mut gaps: Vec<f64> = times
            .windows(2)
            .map(|t| (t[1] - t[0]).as_secs_f64() * 1e3)
            .filter(|&ms| ms < 50.0)
            .collect();
        gaps.sort_by(f64::total_cmp);
        let at = |share: f64| gaps.get((gaps.len() as f64 * share) as usize);
        match (at(0.5), at(0.95)) {
            (Some(p50), Some(p95)) => format!(
                "trackpad: {} reports, one every {p50:.1} ms (p95 {p95:.1} ms)",
                times.len()
            ),
            _ => format!("trackpad: {} reports", times.len()),
        }
    }
}

type Link = Rc<RefCell<Shared>>;
type Renderer = Rc<RefCell<Option<TileRenderer>>>;

struct State(Link, Fields);

/// The fields for typing.
#[derive(Default)]
struct Fields {
    /// The text on the canvas. Its field cannot be seen: the letters are drawn on the canvas.
    text: TextEdit,
    /// A new name for a layer, a place or a drawing.
    name: TextEdit,
    /// What a new agent does.
    does: TextEdit,
    /// What the canvas was told last.
    told: RefCell<(String, usize, usize)>,
    /// What had a field for its name in the last picture, and what was in there.
    named: RefCell<Option<Named>>,
    /// What is looked for, and what the search was told last. None: it is not open.
    find: TextEdit,
    asked: RefCell<Option<String>>,
}

struct Named {
    what: Naming,
    text: String,
    /// Before anything was typed.
    old: String,
}

thread_local! {
    /// The window makes its state with a plain function, which can only find it here.
    static SHARED: Link = Link::default();
    /// The renderer, and what it does not know about the drawing in the last frame, for saving when
    /// the app ends.
    static DRAWING: (Renderer, Rc<RefCell<Option<Rest>>>) = Default::default();
    /// For what has to go on without frames.
    static CANVAS: RefCell<Option<Rc<RefCell<Canvas>>>> = const { RefCell::new(None) };
}

fn state() -> State {
    State(SHARED.with(Link::clone), Fields::default())
}

/// Called when a thread has woken the window. True asks for a frame.
fn poll(state: &mut State, _: f64, tx: &mut Tx) -> bool {
    #[cfg(not(target_os = "macos"))]
    for (at, fingers, shape) in pc::reports() {
        on_touch(&state.0, at, &fingers, shape);
    }
    #[cfg(target_os = "linux")]
    for (then, paths) in pc::dialog::answers() {
        then(&state.0, paths);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(i) = { state.0.borrow_mut().invitation.take() } {
        open_invitation(state, &i);
    }
    // Not with a frame: an agent mostly works while its own window covers this one.
    let canvas = CANVAS.with(|c| c.borrow().clone());
    if let Some(mut canvas) = canvas.as_ref().and_then(|c| c.try_borrow_mut().ok()) {
        canvas.serve();
    }
    let mut s = state.0.borrow_mut();
    // Not with a frame: there are none while another app covers the window, which is where a copied
    // picture is wanted.
    let mut new_pictures = false;
    if let Some(p) = &mut s.painter {
        let result = p.receive();
        let small = std::mem::take(&mut p.small);
        new_pictures = !small.is_empty();
        small.into_iter().for_each(|p| s.gallery.put(p));
        if let Err(e) = result {
            s.title = format!("No picture: {e:#}");
        }
    }
    new_pictures |= hear_library(&mut s);
    if !s.pad.on && s.title != s.shown_title {
        s.shown_title = s.title.clone();
        tx.set_title(s.title.clone());
        s.new_view = true;
    }
    let new_look = s.look != s.shown_look;
    if new_look {
        s.shown_look = s.look;
        // At once, not only when the pointer moves.
        if !s.controls.over {
            tx.set_cursor(Some(cursor::of(s.look)));
        }
    }
    if let Some((text, [from, at])) = s.opened.take() {
        let mut edit = TextEdit::new(text.clone());
        (edit.anchor, edit.focus) = (from, at);
        state.1.text = edit;
        *state.1.told.borrow_mut() = (text, from, at);
        tx.focus_when_shown("typing", false);
    }
    // Only if everything from the field is there already, or it would be lost.
    let edit = &mut state.1.text;
    let mut told = state.1.told.borrow_mut();
    let field = script::Retyped::fits(edit, &told);
    let types = s.acts.iter().any(|a| matches!(a, Act::Type(..)));
    if let Some(new) = s.retyped.take_if(|_| field && !types) {
        s.acts.push(Act::Took(new.serial));
        new.put_into(edit);
        *told = (edit.text.clone(), edit.anchor, edit.focus);
    }
    drop(told);
    let said = s.people.forget_said();
    let tidied = s.controls.tidy(Instant::now()) || said;
    let new_look = new_look || new_pictures || tidied || std::mem::take(&mut s.new_view);
    s.due.swap(false, Ordering::Relaxed) || new_look
}

/// Takes over what the library has found. True if it is something to look at.
fn hear_library(s: &mut Shared) -> bool {
    let news: Vec<News> = s.library.iter().flat_map(|l| l.news.try_iter()).collect();
    let mut new = false;
    for n in news {
        match n {
            News::Found(entries, more) => {
                s.search.set_far(entries, more);
                // It may have been closed in the meantime.
                new |= s.controls.open == Some(Open::Search);
            }
            News::Picture(source, spot, picture) => {
                if let Some(p) = &mut s.peek
                    && p.source == source
                    && p.spot == spot
                {
                    p.picture = picture.map(|([w, h], px)| rune::Pixels::from_rgba(w, h, px));
                    new = true;
                }
            }
        }
    }
    new
}

/// The end of the window or the app: nothing drawn may be lost.
fn save_at_the_end(state: &mut State, _: &mut Tx) {
    let mut s = state.0.borrow_mut();
    if let Some(c) = &mut s.crew {
        c.stop_all();
    }
    along::end(&mut s);
    // The others hear that it ends, or that it goes on another time.
    let stays = s.store.as_ref().and_then(|k| k.kept.as_ref());
    if stays.is_some_and(|k| !k.with.is_empty()) {
        s.session.iter_mut().for_each(session::Session::pause);
    }
    s.session = None;
    if let Some(p) = &mut s.painter
        && let Err(e) = p.finish()
    {
        eprintln!("no picture: {e:#}");
    }
    let (r, cam) = DRAWING.with(Clone::clone);
    let settings = s.settings;
    let (Some(store), Ok(mut r), Some(rest)) =
        (&mut s.store, r.try_borrow_mut(), cam.borrow().clone())
    else {
        return;
    };
    if let Err(e) = settings.save(store.folder()) {
        eprintln!("could not save the settings: {e:#}");
    }
    if let Some(r) = r.as_mut()
        && let Err(e) = desk::save_now(&rest, store, r)
    {
        eprintln!("could not save: {e:#}");
    }
}

/// Another app comes to the front. If it covers the window there are no more frames, and with them no
/// saving, until the window is seen again.
fn save_when_left(shared: &Link) {
    let Ok(mut s) = shared.try_borrow_mut() else {
        return;
    };
    let (r, cam) = DRAWING.with(Clone::clone);
    let pressed = s.pressed;
    let (Some(store), Ok(mut r), Some(rest)) =
        (&mut s.store, r.try_borrow_mut(), cam.borrow().clone())
    else {
        return;
    };
    // What was let go is in there already, even if it still moves.
    let ready = rest.landed() || store.has_changes() && !pressed;
    if let Some(r) = r.as_mut().filter(|_| ready) {
        store.save(rest.picture(r));
    }
}

fn setup(state: &mut State, waker: Waker) {
    #[cfg(not(target_os = "macos"))]
    if state.0.borrow().by_hand {
        pc::watch(waker.clone());
    }
    state.0.borrow_mut().waker = Some(waker);
}

/// The most that tiles of the drawing may take, by the memory of the computer. It is enough for the view and what is
/// around it in two zooms, and some more.
fn tile_memory((w, h): (u32, u32)) -> u64 {
    let view = u64::from(w + 1024) * u64::from(h + 1024) * 4;
    (system::memory() / 64).max(3 * view).min(512 << 20)
}

/// Wakes a resting window at each recorded event, like the real pointer does.
fn wake_at(times: Vec<Instant>, waker: Waker, due: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        for t in times {
            let now = Instant::now();
            if t > now {
                std::thread::sleep(t - now);
            }
            due.store(true, Ordering::Relaxed);
            waker();
        }
    });
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    tell_text(state);
    tell_name(state);
    tell_search(state);
    {
        let mut s = state.0.borrow_mut();
        s.controls.strip = !cx.is_full_screen();
        s.calm = cx.system_reduced_motion();
    }
    let shared = state.0.borrow();
    let pad = &shared.pad;
    let look = shared.look;
    let controls = shared.controls.view(&Seen {
        window: cx.window_size().into(),
        look,
        pad: pad.on,
        files: shared.store.is_some(),
        doc: &shared.doc,
        gallery: &shared.gallery,
        name: &state.1.name,
        does: &state.1.does,
        others: &shared.others,
        crew: &shared.helpers,
        people: &shared.people,
        search: &shared.search,
        peek: shared.peek.as_ref(),
        find: &state.1.find,
        along: along::in_menu(&shared),
    });
    let [r, g, b, _] = look.shown([255; 4]);
    let paper = Color::srgba_u8(r, g, b, 255);
    let mut page = el()
        .w_full()
        .h_full()
        .fill(paper)
        .child(cursor::canvas(SLOT, look).on_drop_files(on_drop));
    if let (true, Some([x, y])) = (look.typing, shared.caret) {
        // Only for the keyboard and the system's help with typing. What is typed is drawn on the
        // canvas.
        let field = rune::text_input(&state.1.text, rune::TextStyle::new(12.0, 400.0))
            .key("typing")
            .return_inserts_newline(true)
            .size(2.0, 14.0)
            .on_edit(|s: &mut State| &mut s.1.text);
        page = page.child(
            el().absolute(x as f32, y as f32 - 12.0)
                .size(2.0, 14.0)
                .opacity(0.01)
                .child(field),
        );
    }
    let seen = !pad.on && !shared.controls.hidden;
    let skin = panels::Skin { dark: look.dusk };
    if let Some(since) = shared.hello.filter(|_| seen && !along::asks(&shared)) {
        let t = since.elapsed().as_secs_f64();
        page = page.child(logo::hello(cx.window_size().into(), skin, t));
    }
    let window = cx.window_size().into();
    page = page.children(along::view(&shared, &state.1.name, window, skin));
    let over = matches!(shared.controls.open, Some(Open::Gallery | Open::Keys));
    if !over {
        page = page.children(seats::on_paper(
            &shared.others,
            look.grip.map(|g| g.0),
            true,
            |s: &State, group| act(s, Act::CloseWord(group)),
            skin,
        ));
    }
    // The buttons of the window lie on the strip, where the Mac has its own.
    #[cfg(not(target_os = "macos"))]
    cx.caption_color(skin.ink());
    let insets = cx.chrome_insets();
    let beside = insets.leading.max(insets.trailing);
    let strip = |paper| {
        let title = if pad.on {
            &*skin::words(PAD_TITLE)
        } else {
            &shared.title
        };
        let strip = panels::strip(skin, title, cx.window_size().0, beside, paper);
        shared.controls.strip.then_some(strip)
    };
    page = if shared.controls.open == Some(Open::Gallery) {
        // That page has a color of its own.
        page.children(controls).children(strip(None))
    } else {
        page.children(strip(Some(paper))).children(controls)
    };
    if let (false, Some(caret)) = (shared.names.is_empty(), shared.caret) {
        let window = cx.window_size().into();
        page = page.children(seats::names(
            &shared.names,
            shared.name_at,
            caret,
            window,
            skin,
        ));
    } else if let (Some(words), Some(caret)) = (shared.hint, shared.caret) {
        page = page.child(seats::hint(words, caret, cx.window_size().into(), skin));
    }
    if let Some(o) = &shared.opens {
        let t = o.since.elapsed().as_secs_f64();
        let window = cx.window_size().into();
        page = page.child(logo::opens(&o.name, window, paper, skin, t, o.first));
    }
    if !pad.on {
        return page;
    }
    let [x, y, w, h] = pad.frame().map(|v| v as f32);
    page.child(
        el().size(w, h)
            .absolute(x, y)
            .radius(12.0)
            .border(1.0, brand::clear(brand::BLUE, 0.5)),
    )
}

/// Ends a text that is said to an agent, who gets it with that. False if it is said to nobody.
fn send(state: &State) -> bool {
    let said = seats::is_said(&state.1.text.text, &state.0.borrow().others);
    if said {
        // With its last letters, however fast they came.
        tell_text(state);
        act(state, Act::EndTyping);
    }
    said
}

/// Ends the card that is being written, and goes on with an empty one.
fn next_card(state: &mut State, tx: &mut Tx) {
    if state.1.text.text.trim().is_empty() {
        return;
    }
    tell_text(state);
    act(state, Act::NextCard);
    // At once, so that the next letters are on the new one.
    state.1.text = TextEdit::new(String::new());
    *state.1.told.borrow_mut() = (String::new(), 0, 0);
    // A field that gets another text from here loses the keys.
    tx.focus_when_shown("typing", false);
}

/// Tells the canvas what is in the field for typing.
fn tell_text(state: &State) {
    let edit = &state.1.text;
    let now = script::shown(edit);
    let typing = state.0.borrow().look.typing && state.0.borrow().opened.is_none();
    if typing && now != *state.1.told.borrow() {
        act(state, Act::Type(now.0.clone(), now.1, now.2));
        *state.1.told.borrow_mut() = now;
    }
    let s = &mut *state.0.borrow_mut();
    let names = if typing {
        seats::fitting(edit, &s.others, s.look.asks)
    } else {
        Vec::new()
    };
    if names != s.names {
        (s.names, s.name_at) = (names, 0);
    }
    s.hint = match () {
        // A question says it in its own box.
        () if !typing || s.look.asks || !s.names.is_empty() => None,
        () if seats::is_said(&edit.text, &s.others) => Some(seats::SENDS),
        // A card that has just begun.
        () if s.look.card && edit.text.is_empty() => Some(seats::WRITES),
        () => None,
    };
    let window = s.pad.window.map(|v| v as f32);
    let caret = s.caret.unwrap_or_default();
    s.controls.names = seats::name_areas(s.names.len(), caret, window);
}

/// Puts a whole name where one has begun to write it.
fn write_name(state: &mut State, name: &str, tx: &mut Tx) {
    seats::complete(&mut state.1.text, name);
    state.0.borrow_mut().names.clear();
    tx.focus_when_shown("typing", false);
}

/// Keys of a question: Tab opens the list of agents, the arrows choose one, and Tab or Return takes it. Without the list,
/// Return asks. True if the key is done with.
fn on_question(state: &mut State, key: &str, shift: bool, tx: &mut Tx) -> bool {
    match key {
        "Tab" => begin_name(state, tx),
        // Another line.
        "Enter" if shift => return false,
        "Enter" if seats::is_said(&state.1.text.text, &state.0.borrow().others) => {
            tell_text(state);
            act(state, Act::Ask);
        }
        // Whom?
        "Enter" => begin_name(state, tx),
        "Escape" if !state.0.borrow().names.is_empty() => {
            seats::drop_name(&mut state.1.text);
            tell_text(state);
            tx.focus_when_shown("typing", false);
        }
        _ => return false,
    }
    true
}

/// Lets somebody who asks choose an agent, if there is one who is not named yet.
fn begin_name(state: &mut State, tx: &mut Tx) {
    let mut edit = state.1.text.clone();
    if state.0.borrow().names.is_empty() {
        seats::begin_name(&mut edit);
    }
    if seats::fitting(&edit, &state.0.borrow().others, true).is_empty() {
        return;
    }
    state.1.text = edit;
    // At once: the next key can come before the next picture.
    tell_text(state);
    tx.focus_when_shown("typing", false);
}

/// Keeps every change of a name at once, however the field is left. Only a file gets its name at the
/// end.
fn tell_name(state: &State) {
    let now = state.0.borrow().controls.naming.clone();
    let text = state.1.name.text.clone();
    let mut named = state.1.named.borrow_mut();
    let name = |what: &Naming, name: String| match *what {
        Naming::Layer(id) => act(state, Act::NameLayer(id, name)),
        Naming::Mark(i) => act(state, Act::NameMark(i, name)),
        Naming::Me => state.0.borrow_mut().people.name = session::clean_name(&name),
        Naming::Drawing(_)
        | Naming::Role(_)
        | Naming::Model
        | Naming::Block
        | Naming::Plan
        | Naming::Tell => {}
    };
    if let Some(n) = named.as_mut().filter(|n| Some(&n.what) == now.as_ref()) {
        if n.text != text {
            name(&n.what, text.clone());
            n.text = text;
        }
        return;
    }
    // The field is gone, or it is one for something else.
    let old = text.clone();
    let next = now.map(|what| Named { what, text, old });
    let Some(n) = std::mem::replace(&mut *named, next) else {
        return;
    };
    match n.what {
        Naming::Drawing(path) => {
            if !n.text.trim().is_empty() && n.text != n.old {
                ask(&state.0, Command::Rename(path, n.text));
            }
        }
        // However the field was left, what is in it is not lost.
        Naming::Plan => along::plan(&mut state.0.borrow_mut(), &n.text),
        Naming::Tell => along::left(&mut state.0.borrow_mut(), &n.text),
        // Nothing is left of the name but its last letter.
        what if n.text.trim().is_empty() => name(&what, n.old),
        Naming::Me => {
            let s = state.0.borrow();
            if let Some(store) = &s.store
                && let Err(e) = people::keep_name(store.folder(), &s.people.name)
            {
                eprintln!("could not save the name: {e:#}");
            }
        }
        _ => {}
    }
}

/// Looks for what is in the field, with every letter. If the search was left by a press beside it,
/// the view stays.
fn tell_search(state: &State) {
    let mut asked = state.1.asked.borrow_mut();
    let Some(before) = &mut *asked else { return };
    if state.0.borrow().controls.open != Some(Open::Search) {
        *asked = None;
        end_peek(&state.0);
        act(state, Act::EndSearch(true));
        return;
    }
    let mut s = state.0.borrow_mut();
    if std::mem::take(&mut s.new_search) || *before != state.1.find.text {
        before.clone_from(&state.1.find.text);
        s.search.look_for(before);
    }
    s.controls.found = s.search.hits.len();
    let far = |e: &search::Entry| matches!(e.kind, Kind::Far(..));
    s.controls.peek = s.search.seen && s.search.chosen().is_some_and(far);
}

/// With what was looked for last, marked, so that typing replaces it.
fn open_search(state: &mut State, tx: &mut Tx) {
    let text = &mut state.1.find;
    (text.anchor, text.focus) = (0, text.text.len());
    *state.1.asked.borrow_mut() = Some(text.text.clone());
    {
        let c = &mut state.0.borrow_mut().controls;
        c.toggle(Open::Search);
        c.open = Some(Open::Search);
    }
    ask_library(&state.0);
    act(state, Act::Search);
    tx.focus_when_shown("find", false);
}

/// Looks what is in the other drawings, which can have changed since the last time.
fn ask_library(shared: &Link) {
    let s = &mut *shared.borrow_mut();
    let Some(store) = &s.store else { return };
    s.search.is_open(&store.path);
    let library = s.library.get_or_insert_with(|| {
        let (due, waker) = (s.due.clone(), s.waker.clone());
        Library::new(move || {
            due.store(true, Ordering::Relaxed);
            waker.iter().for_each(|w| w());
        })
    });
    library.list(store.folder(), &store.path);
}

/// Shows something in this or in another drawing, without leaving this one.
fn look_at_hit(state: &State, kind: Kind) {
    let Kind::Far(source, spot) = kind else {
        act(state, Act::LookAt(kind, false));
        return;
    };
    let s = &mut *state.0.borrow_mut();
    let same = |p: &Peek| p.source == source && p.spot == spot;
    if s.peek.as_ref().is_some_and(same) {
        return;
    }
    let window = s.pad.window.map(|v| v as f32);
    let area = controls::peek(window, s.search.hits.len());
    if let (Some(area), Some(gpu), Some(library)) = (area, &s.gpu, &s.library) {
        let size = controls::peek_picture(area).map(f64::from);
        library.look(Glance {
            dark: s.look.dark,
            source: source.clone(),
            spot: spot.clone(),
            size,
            share: size[0] / s.pad.window[0].max(1.0),
            scale: s.pad.scale,
            gpu: gpu.clone(),
        });
    }
    s.peek = Some(Peek {
        source,
        spot,
        picture: None,
    });
    s.new_view = true;
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

/// However the search ends, nobody looks at other drawings anymore.
fn end_peek(shared: &Link) {
    let s = &mut *shared.borrow_mut();
    (s.peek, s.controls.peek) = (None, false);
    if let Some(l) = &s.library {
        l.rest();
    }
}

fn close_search(state: &State, stay: bool) {
    *state.1.asked.borrow_mut() = None;
    state.0.borrow_mut().controls.close();
    end_peek(&state.0);
    act(state, Act::EndSearch(stay));
}

fn go_to_hit(state: &State, i: usize) {
    let found = {
        let mut s = state.0.borrow_mut();
        s.search.at = i;
        let e = s.search.chosen();
        e.map(|e| (e.kind.clone(), e.name.clone()))
    };
    match found {
        Some((Kind::Far(source, spot), name)) => {
            // This drawing is left as it was before the search.
            close_search(state, false);
            ask(&state.0, Command::Visit(source.path.clone(), name, spot));
        }
        Some((kind, _)) => {
            act(state, Act::LookAt(kind, true));
            close_search(state, true);
        }
        None => {}
    }
}

/// Keys while the search is open. The rest belongs to its field.
fn on_search(state: &mut State, k: &rune::RawKeyEvent, tx: &mut Tx) -> bool {
    let named = |n: &str| matches!(&k.logical_key, LogicalKey::Named(k) if k == n);
    let typed =
        |c: &str| matches!(&k.logical_key, LogicalKey::Character(k) if k.eq_ignore_ascii_case(c));
    if !k.pressed {
        return false;
    }
    if named("Escape") || k.mods.cmd && typed("f") {
        close_search(state, false);
        return true;
    }
    if named("Enter") {
        let at = state.0.borrow().search.at;
        go_to_hit(state, at);
        return true;
    }
    let next = match way(&k.logical_key) {
        Some([0, y]) => Some(y > 0),
        _ if named("Tab") || k.mods.cmd && typed("g") => Some(!k.mods.shift),
        _ => None,
    };
    if let Some(next) = next {
        step_hits(state, next, tx);
    }
    next.is_some()
}

/// Looks at the next or the previous find.
fn step_hits(state: &mut State, next: bool, tx: &mut Tx) {
    let found = {
        let search = &mut state.0.borrow_mut().search;
        search.step(next);
        search.seen = true;
        search.chosen().map(|e| (search.at, e.kind.clone()))
    };
    if let Some((at, kind)) = found {
        look_at_hit(state, kind);
        tx.scroll_into_view(format!("hit-{at}"));
    }
}

fn act(state: &State, a: Act) {
    let mut s = state.0.borrow_mut();
    let marks = s.doc.marks.len();
    s.controls.follow(&a, marks);
    s.acts.push(a);
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

fn order_people(state: &State, o: people::Order) {
    let s = &mut *state.0.borrow_mut();
    s.people_orders.push(o);
    show_again(s);
}

fn copy_invitation(state: &State) {
    let s = &mut *state.0.borrow_mut();
    let Some(i) = s.people.session.as_ref().and_then(|n| n.invitation.clone()) else {
        return;
    };
    here::copy_text(&i);
    has_copied(s);
}

/// The panel has done what it was open for.
fn has_copied(s: &mut Shared) {
    s.people_orders.push(people::Order::Expect);
    s.controls.close();
    say(s, "Invitation copied".into());
}

/// With an app of the system's choice, or to somebody near.
fn send_invitation(state: &mut State, tx: &mut Tx) {
    let file = {
        let s = &mut *state.0.borrow_mut();
        let folder = std::env::temp_dir().join("denkink-invitation");
        match people::write_invitation(&folder, &s.people) {
            Ok(path) => {
                s.people_orders.push(people::Order::Expect);
                s.controls.close();
                show_again(s);
                path
            }
            Err(e) => {
                s.people.note = Some(format!("That did not work: {e:#}."));
                return show_people(s);
            }
        }
    };
    tx.share(
        rune::Share::new().file(file),
        "people",
        |s: &mut State, done, _| {
            if let Err(e) = done {
                let s = &mut *s.0.borrow_mut();
                s.people.note = Some(format!("Not sent: {e}"));
                show_people(s);
            }
        },
    );
}

/// A few words for a moment, in the place of the panel.
fn say(s: &mut Shared, words: String) {
    let stays = people::stays(&words);
    s.people.said = Some((Instant::now(), words));
    if let Some(wake) = s.waker.clone() {
        std::thread::spawn(move || {
            std::thread::sleep(stays + Duration::from_millis(20));
            wake();
        });
    }
    show_again(s);
}

#[cfg(not(test))]
fn may_use(device: Device, done: impl FnOnce(bool) + Send + 'static) {
    use rune::privacy::{Permission, PermissionStatus as Is, request};
    let what = match device {
        Device::Mic => Permission::Microphone,
        Device::Camera => Permission::Camera,
    };
    request(what, move |status| {
        done(!matches!(status, Is::Denied | Is::Restricted));
    });
}

/// Tests ask nobody.
#[cfg(test)]
fn may_use(_: Device, done: impl FnOnce(bool) + Send + 'static) {
    done(true);
}

/// Turns the microphone or the camera on or off. The system asks the person the first time.
fn turn_device(state: &State, device: Device) {
    let link = &state.0;
    let voices = link.borrow().people.voices().cloned();
    let Some(v) = voices else { return };
    match device {
        Device::Mic if v.on => return order_people(state, people::Order::Speak(false)),
        Device::Camera if v.shows => return order_people(state, people::Order::Show(false)),
        _ => {}
    }
    let (answers, due) = {
        let s = link.borrow();
        (s.answers.clone(), s.due.clone())
    };
    let waker = link.borrow().waker.clone();
    may_use(device, move |yes| {
        answers.lock().expect("an answer").push((device, yes));
        due.store(true, Ordering::Relaxed);
        waker.iter().for_each(|w| w());
    });
}

/// Makes the face of somebody large, or small again.
fn enlarge(state: &State, who: u16) {
    let s = &mut *state.0.borrow_mut();
    s.controls.face = (s.controls.face != Some(who)).then_some(who);
    // These would lie above it.
    if matches!(s.controls.open, Some(Open::People | Open::Helper(_))) {
        s.controls.open = None;
    }
    see_people(s);
}

/// If there is an invitation on the clipboard, asks whether to go there.
fn paste_invitation(state: &State) {
    let text = match here::clipboard() {
        here::Found::Text(t) => t,
        _ => String::new(),
    };
    if !invited(state, &text) {
        let s = &mut *state.0.borrow_mut();
        let note =
            "There is no invitation on the clipboard. Copy the whole link that was sent to you.";
        s.people.note = Some(note.into());
        show_people(s);
    }
}

/// Shows the question whether to join. False: this is no invitation.
fn invited(state: &State, text: &str) -> bool {
    let Some(found) = link::Invitation::find(text) else {
        return false;
    };
    let s = &mut *state.0.borrow_mut();
    if s.store.is_none() {
        return false;
    }
    match found {
        // The own one, or that of the session one is in.
        Ok(i) if s.session.as_ref().and_then(|s| s.invitation()) == Some(&i) => {
            let host = s.session.as_ref().is_some_and(|s| s.is_host());
            s.people.note = host.then(|| people::OWN.into());
        }
        Ok(i) => {
            (s.people.invited, s.people.note) = (Some(i), None);
            if s.people.goes_at_once() {
                s.people_orders.push(people::Order::Join);
            }
        }
        Err(e) => s.people.note = Some(format!("That did not work: {e:#}.")),
    }
    show_people(s);
    true
}

fn open_invitation(state: &State, path: &Path) {
    let text = people::read_invitation(path).unwrap_or_default();
    if !invited(state, &text) {
        let s = &mut *state.0.borrow_mut();
        s.people.note = Some("There is no invitation in this file.".into());
        show_people(s);
    }
}

fn show_people(s: &mut Shared) {
    s.controls.show(Open::People);
    s.controls.hidden = false;
    see_people(s);
}

/// The controls know what the panel shows, and how high it is.
fn see_people(s: &mut Shared) {
    let large = s.controls.face;
    if large.is_some_and(|who| s.people.face_of(who).is_none()) {
        s.controls.face = None;
    }
    s.controls
        .see_others(&s.others, &s.helpers, &s.people, s.pad.window);
    show_again(s);
}

/// The window has this size now, in points. What stands at its edges takes a press where it is drawn.
fn fit(s: &mut Shared, window: [f64; 2]) {
    if s.pad.window != window {
        s.pad.window = window;
        see_people(s);
    }
}

/// The system has opened a link of this app.
fn on_open_url(state: &mut State, url: &str, _: &mut Tx) {
    invited(state, url);
}

fn order(state: &State, o: crew::Order) {
    let s = &mut *state.0.borrow_mut();
    s.orders.push(o);
    show_again(s);
}

/// Shows the fields for a role: an empty one, or one to change.
fn begin_role(state: &mut State, old: Option<&crew::Role>, tx: &mut Tx) {
    let (name, does) = old.map_or(("", ""), |r| (&r.name, &r.does));
    state.1.does = TextEdit::new(does);
    {
        let c = &mut state.0.borrow_mut().controls;
        (c.wrong, c.forget) = (None, None);
    }
    begin_naming(state, Naming::Role(old.map(|r| r.name.clone())), name, tx);
}

/// Keeps the role that is in the fields. Somebody new sits down at once, if there is a seat.
fn keep_role(state: &mut State) {
    let role = crew::Role::new(&state.1.name.text, &state.1.does.text);
    let old = {
        let s = &mut *state.0.borrow_mut();
        let Some(Naming::Role(old)) = s.controls.naming.clone() else {
            return;
        };
        let taken = |r: &crew::Role| {
            let other = |n: &String| *n == r.name && old.as_ref() != Some(n);
            let mut all = s.helpers.roles.iter().map(|r| &r.name);
            all.any(other) || s.others.seats.iter().any(|x| x.here && other(&x.name))
        };
        s.controls.wrong = match &role {
            Err(e) => Some(*e),
            Ok(r) if taken(r) => Some("Somebody has this name already"),
            Ok(_) => None,
        };
        if s.controls.wrong.is_some() {
            return;
        }
        old
    };
    let Ok(role) = role else { return };
    end_naming(state);
    let full = state.0.borrow().helpers.full;
    if old.is_some() || full {
        return order(state, crew::Order::Keep(old, role));
    }
    state.0.borrow_mut().controls.close();
    order(state, crew::Order::Start(role));
}

/// Shows the models of opencode, and asks for them again: there may be others now.
fn begin_model(state: &mut State, tx: &mut Tx) {
    order(state, crew::Order::LookForModels);
    begin_naming(state, Naming::Model, "", tx);
}

fn choose_model(state: &mut State, model: Option<crew::Model>) {
    order(state, crew::Order::Model(model));
    end_naming(state);
}

/// Opens a table where one looks now, or closes the one that is open. That of somebody else is shown.
fn turn_table(state: &mut State) {
    let open = state.0.borrow().look.table;
    act(
        state,
        if open {
            Act::CloseTable
        } else {
            Act::OpenTable
        },
    );
}

fn begin_naming(state: &mut State, what: Naming, old: &str, tx: &mut Tx) {
    let mut edit = TextEdit::new(old);
    (edit.anchor, edit.focus) = (0, old.len());
    state.1.name = edit;
    let controls = &mut state.0.borrow_mut().controls;
    (controls.naming, controls.leaving) = (Some(what), None);
    tx.focus_when_shown("name", false);
}

/// What is in the field has been told already, see `tell_name`.
fn end_naming(state: &mut State) {
    state.0.borrow_mut().controls.naming = None;
}

fn on_drop(state: &mut State, paths: &[PathBuf], _: &mut Tx) {
    let (images, others): (Vec<_>, Vec<_>) =
        paths.iter().cloned().partition(|p| photo::is_image(p));
    if let Some(p) = others
        .iter()
        .find(|p| p.extension().is_some_and(|e| e == store::EXTENSION))
    {
        ask(&state.0, Command::Open(p.clone()));
    }
    read_images(
        &state.0,
        images.into_iter().map(Source::File).collect(),
        Put::Pointer,
    );
}

enum Source {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// Reading a photo takes longer than a frame, so another thread does it.
/// Where something goes that is brought from elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Put {
    Middle,
    Pointer,
    /// Here, px, wherever the pointer is by then.
    There([f64; 2]),
}

fn read_images(shared: &Link, from: Vec<Source>, to: Put) {
    if from.is_empty() {
        return;
    }
    let s = shared.borrow();
    let (arrived, due, waker) = (s.arrived.clone(), s.due.clone(), s.waker.clone());
    std::thread::spawn(move || {
        for source in from {
            let bytes = match source {
                Source::File(p) => std::fs::read(&p).map_err(anyhow::Error::from),
                Source::Bytes(b) => Ok(b),
            };
            match bytes.and_then(photo::read) {
                Ok(d) => {
                    let there = match to {
                        Put::There(at) => Some(Act::BringTo(at)),
                        _ => None,
                    };
                    let image = Act::Image(d, to != Put::Middle);
                    let all = there.into_iter().chain([image]);
                    arrived.lock().expect("acts").extend(all);
                }
                Err(e) => eprintln!("no image: {e:#}"),
            }
            due.store(true, Ordering::Relaxed);
            waker.iter().for_each(|w| w());
        }
    });
}

fn choose_images(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions::default().filter("Images", &photo::ENDINGS);
    let other = options.clone();
    tx.open_files(options, move |s: &mut State, paths, _| {
        let read = |shared: &Link, paths: Vec<PathBuf>| {
            let all = paths.into_iter().map(Source::File).collect();
            read_images(shared, all, Put::Middle);
        };
        match paths {
            Ok(paths) => read(&s.0, paths.unwrap_or_default()),
            Err(e) => no_dialog(&s.0, &e.to_string(), Way::Several, &other, read),
        }
    });
    let _ = state;
}

/// What was copied last: strokes here, or something in another app.
/// From the menu that was opened with the right button: it goes where that was pressed.
fn paste_at_menu(state: &mut State) {
    let there = {
        let s = state.0.borrow();
        let at = s.controls.menu_at;
        at.map(|p| p.map(|v| f64::from(v) * s.pad.scale))
    };
    let Some(there) = there else {
        return paste(state, Put::Middle);
    };
    // The pointer is on the menu by now.
    push(state, Input::Move(there));
    paste(state, Put::There(there));
}

fn paste(state: &mut State, to: Put) {
    let at_pointer = to != Put::Middle;
    use here::{Found, clipboard as look};
    let ours = {
        let s = state.0.borrow();
        let now = clipboard::count();
        let own = s.painter.as_ref().and_then(|p| p.own);
        s.look.can_paste && (Some(now) == own || Some(now) == s.copied_at)
    };
    if !ours && state.0.borrow().by_hand {
        match look() {
            Found::Image(b) => {
                read_images(&state.0, vec![Source::Bytes(b)], to);
                return;
            }
            Found::Files(f) if f.iter().any(|p| photo::is_image(p)) => {
                let images = f.into_iter().filter(|p| photo::is_image(p));
                read_images(&state.0, images.map(Source::File).collect(), to);
                return;
            }
            Found::Files(f) if f.iter().any(|p| people::is_invitation(p)) => {
                let one = f.iter().find(|p| people::is_invitation(p));
                one.into_iter().for_each(|p| open_invitation(state, p));
                return;
            }
            Found::Text(t) if invited(state, &t) => return,
            Found::Text(t) => {
                act(state, Act::PasteText(t, at_pointer));
                return;
            }
            _ => {}
        }
    }
    push(state, Input::Paste(at_pointer));
}

/// How hard is pressed now, if something can tell.
fn pressure() -> Option<f32> {
    #[cfg(target_os = "macos")]
    return pad::mac::pressure();
    #[cfg(not(target_os = "macos"))]
    pc::pressure()
}

/// For the canvas. A pen can have an end that erases, wherever the system says so.
fn push_by_pen(s: &mut Shared, now: Instant, i: Input) {
    #[cfg(not(target_os = "macos"))]
    let [before, after] = s.turned.around(i, s.look.tool);
    #[cfg(target_os = "macos")]
    let [before, after] = [None, None];
    let all = [before, Some(i), after].into_iter().flatten();
    s.queue.extend(all.map(|i| (now, i)));
}

/// What a finger on the trackpad does while it is a drawing pad.
fn on_touch(shared: &Link, now: Instant, fingers: &[pad::Finger], shape: [f64; 2]) {
    // AppKit can report touches while a frame is being made.
    let Ok(mut s) = shared.try_borrow_mut() else {
        return;
    };
    if !s.pad.on {
        return;
    }
    s.pad.shape = shape;
    if !fingers.is_empty() {
        s.pad.reports.push(now);
        if s.pad.reports.len() > 20_000 {
            s.pad.reports.drain(..10_000);
        }
    }
    let (frame, scale) = (s.pad.frame(), s.pad.scale);
    let events = s.pad.fingers.touch(now, fingers, frame.map(|v| v * scale));
    if events.is_empty() {
        return;
    }
    if let Some(p) = pressure().filter(|_| s.look.pressure) {
        s.queue.push((now, Input::Pressure(p)));
    }
    s.queue.extend(events.into_iter().map(|e| (now, e)));
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

fn use_pad(state: &mut State, on: bool, tx: &mut Tx) {
    #[cfg(not(target_os = "macos"))]
    if let Err(why) = pc::report_touches(on) {
        state.0.borrow_mut().pad.wanted = false;
        // Before the first event nobody has asked for it here.
        state.0.borrow_mut().title = why;
        return;
    }
    let mut s = state.0.borrow_mut();
    if s.pad.on && !on {
        println!("{}", s.pad.summary());
    }
    s.pad.on = on;
    s.pad.wanted = false;
    s.controls.start_over();
    let rest = s.pad.fingers.leave();
    s.queue.extend(rest.map(|e| (Instant::now(), e)));
    drop(s);
    #[cfg(target_os = "macos")]
    pad::mac::report_touches(on);
    // The pointer would follow the finger as well, and could leave the window.
    tx.set_pointer_mode(if on {
        PointerMode::new(PointerGrab::Locked, true)
    } else {
        PointerMode::FREE
    });
    // The other title comes back with the next `poll`.
    if on {
        tx.set_title(&*skin::words(PAD_TITLE));
        state.0.borrow_mut().shown_title.clear();
    }
}

fn ask(shared: &Link, c: Command) {
    let mut s = shared.borrow_mut();
    s.commands.push(c);
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

fn dialog(shared: &Link) -> FileDialogOptions {
    let s = shared.borrow();
    let path = s.store.as_ref().map(|s| s.path.clone()).unwrap_or_default();
    FileDialogOptions {
        directory: path.parent().map(Path::to_path_buf),
        ..Default::default()
    }
    .filter("Drawing", &[store::EXTENSION])
}

/// Files that the system wants opened: from the Finder, or dropped onto the app's icon. There is one
/// window, so the last one is shown.
fn on_open_files(state: &mut State, paths: &[PathBuf], _: &mut Tx) {
    if let Some(path) = paths.iter().find(|p| people::is_invitation(p)) {
        open_invitation(state, path);
    } else if let Some(path) = paths.last() {
        ask(&state.0, Command::Open(path.clone()));
    }
}

/// The answer of a dialog. Nothing happens if it was cancelled.
fn chosen(shared: &Link, answer: Option<PathBuf>, c: fn(PathBuf) -> Command) {
    if let Some(path) = answer {
        ask(shared, c(path));
    }
}

#[cfg(target_os = "linux")]
use pc::dialog::Way;

#[cfg(not(target_os = "linux"))]
enum Way {
    Open,
    Several,
    Save,
}

/// Some computers with Linux have nothing that Rune could ask. Then there may be something else.
fn no_dialog(
    shared: &Link,
    why: &str,
    way: Way,
    options: &FileDialogOptions,
    then: fn(&Link, Vec<PathBuf>),
) {
    #[cfg(target_os = "linux")]
    if pc::dialog::choose(way, options, then) {
        return;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (way, options, then);
    eprintln!("no dialog: {why}");
    #[cfg(target_os = "linux")]
    let why = "zenity, kdialog or a desktop portal has to be installed for that";
    shared.borrow_mut().title = format!("No dialog: {why}");
}

fn save_as(state: &mut State, tx: &mut Tx) {
    let mut options = dialog(&state.0);
    let name = state.0.borrow().title.clone();
    options.file_name = Some(format!("{name}.{}", store::EXTENSION));
    // Not next to the app's own files, where nobody would look for it.
    options.directory = None;
    let other = options.clone();
    tx.save_file(options, move |s: &mut State, path, _| {
        let then = |shared: &Link, all: Vec<PathBuf>| {
            chosen(shared, all.into_iter().next(), Command::SaveAs);
        };
        match path {
            Ok(path) => then(&s.0, path.into_iter().collect()),
            Err(e) => no_dialog(&s.0, &e.to_string(), Way::Save, &other, then),
        }
    });
}

fn save_picture(state: &mut State, tx: &mut Tx) {
    let name = state.0.borrow().title.clone();
    let options = FileDialogOptions {
        file_name: Some(format!("{name}.png")),
        ..Default::default()
    };
    let options = options.filter("PNG, a picture", &["png"]);
    let options = options.filter("PDF, for printing", &["pdf"]);
    let options = options.filter("SVG, for other programs", &["svg"]);
    let other = options.clone();
    tx.save_file(options, move |s: &mut State, path, _| {
        let then = |shared: &Link, all: Vec<PathBuf>| {
            chosen(shared, all.into_iter().next(), Command::Picture);
        };
        match path {
            Ok(path) => then(&s.0, path.into_iter().collect()),
            Err(e) => no_dialog(&s.0, &e.to_string(), Way::Save, &other, then),
        }
    });
}

fn choose_file(state: &mut State, tx: &mut Tx) {
    let options = dialog(&state.0);
    let other = options.clone();
    tx.open_file(options, move |s: &mut State, path, _| {
        let then = |shared: &Link, all: Vec<PathBuf>| {
            chosen(shared, all.into_iter().next(), Command::Open);
        };
        match path {
            Ok(path) => then(&s.0, path.into_iter().collect()),
            Err(e) => no_dialog(&s.0, &e.to_string(), Way::Open, &other, then),
        }
    });
}

/// Command and a letter.
fn on_shortcut(state: &mut State, key: &LogicalKey, shift: bool, tx: &mut Tx) -> bool {
    let LogicalKey::Character(c) = key else {
        return false;
    };
    let c = c.to_lowercase();
    if c == "z" {
        push(state, if shift { Input::Redo } else { Input::Undo });
        return true;
    }
    if c == "v" {
        // While the trackpad is drawn on, the pointer stands still somewhere.
        let to = match state.0.borrow().pad.on {
            true => Put::Middle,
            false => Put::Pointer,
        };
        paste(state, to);
        return true;
    }
    let input = match (c.as_str(), shift) {
        ("c", _) => Some(Input::Copy),
        ("x", _) => Some(Input::Cut),
        ("a", _) => Some(Input::All),
        ("g", _) => Some(Input::Group(!shift)),
        ("l", true) => Some(Input::Lock(!state.0.borrow().look.locked)),
        ("]", _) => Some(Input::Front(true)),
        ("[", _) => Some(Input::Front(false)),
        ("0", _) => Some(Input::Go(View::Full)),
        _ => None,
    };
    if let Some(e) = input {
        push(state, e);
        return true;
    }
    let Some(named) = state.0.borrow().store.as_ref().map(Store::is_named) else {
        return false;
    };
    match c.as_str() {
        "n" => ask(&state.0, Command::New),
        "s" if named && !shift => ask(&state.0, Command::Save),
        "s" | "o" | "e" | "i" if state.0.borrow().pad.on => {
            // A dialog needs the pointer.
            use_pad(state, false, tx);
            return on_shortcut(state, key, shift, tx);
        }
        "s" => save_as(state, tx),
        "e" if shift => save_picture(state, tx),
        "i" if shift => choose_images(state, tx),
        "o" => choose_file(state, tx),
        _ => return false,
    }
    true
}

fn push(state: &State, e: Input) {
    state.0.borrow_mut().queue.push((Instant::now(), e));
}

/// As in most programs: shift adds to what is chosen, and option takes away.
fn also(shift: bool, alt: bool) -> Also {
    match (shift, alt) {
        (_, true) => Also::Remove,
        (true, _) => Also::Add,
        _ => Also::No,
    }
}

/// Where an arrow key points.
fn way(key: &LogicalKey) -> Option<[i32; 2]> {
    let LogicalKey::Named(n) = key else {
        return None;
    };
    match n.as_str() {
        "ArrowUp" => Some([0, -1]),
        "ArrowDown" => Some([0, 1]),
        "ArrowLeft" => Some([-1, 0]),
        "ArrowRight" => Some([1, 0]),
        _ => None,
    }
}

/// A new layer or place, with the field for its name.
fn add_to(state: &mut State, list: Open, tx: &mut Tx) {
    let (what, name, row) = if list == Open::Marks {
        act(state, Act::AddMark);
        let doc = &mut state.0.borrow_mut().doc;
        let (n, name) = (doc.marks.len(), doc.new_mark_name());
        // Only until the next picture, when the canvas tells where it is. The field needs its row.
        doc.marks.push(doc::Mark {
            id: Id::NONE,
            name: name.clone(),
            at: bench_core::deep::Place::root(),
            cam: HOME,
        });
        (Naming::Mark(n), name, format!("mark-{n}"))
    } else {
        act(state, Act::AddLayer);
        let doc = &mut state.0.borrow_mut().doc;
        let before = doc.layers.len();
        doc.add_layer();
        if doc.layers.len() == before {
            return;
        }
        let id = doc.active;
        let name = doc.layers[usize::from(doc.rank(id))].name.clone();
        (Naming::Layer(id), name, format!("layer-{id}"))
    };
    begin_naming(state, what, &name, tx);
    tx.scroll_into_view(row);
}

/// Flies to the next or the previous place, round and round.
fn fly_on(state: &mut State, next: bool, tx: &mut Tx) -> bool {
    let to = {
        let s = state.0.borrow();
        s.doc.mark_beside(s.controls.mark, next)
    };
    let Some(to) = to else { return false };
    act(state, Act::GoToMark(to));
    tx.scroll_into_view(format!("mark-{to}"));
    true
}

/// Keys for the list of layers or places, if it is open, and the arrows that lead to places. True
/// if the key means something here.
fn on_list(state: &mut State, key: &LogicalKey, shift: bool, alt: bool, tx: &mut Tx) -> bool {
    let (open, marks, mark, active, layers) = {
        let s = state.0.borrow();
        let layers: Vec<_> = s.doc.layers.iter().map(|l| (l.id, l.visible)).collect();
        let marks = s.doc.marks.len();
        let mark = s.controls.mark.filter(|&m| m < marks);
        (s.controls.open, marks, mark, s.doc.active, layers)
    };
    if open == Some(Open::Gallery) {
        return false;
    }
    let list = matches!(open, Some(Open::Layers | Open::Marks));
    let chosen = {
        let look = state.0.borrow().look;
        look.chosen && look.tool == Tool::Select
    };
    if let Some(w) = way(key).filter(|_| chosen && !list && !alt) {
        let far = if shift { 10.0 } else { 1.0 };
        push(state, Input::Nudge(w.map(|v| f64::from(v) * far)));
        return true;
    }
    if let Some([x, _]) = way(key).filter(|w| w[0] != 0) {
        return !alt && !shift && fly_on(state, x > 0, tx);
    }
    let named = |names: &[&str]| matches!(key, LogicalKey::Named(n) if names.contains(&&**n));
    let typed = |c: &str| matches!(key, LogicalKey::Character(k) if &**k == c);
    let plus = typed("+") || typed("=");
    match open {
        Some(Open::Marks) => {
            if let Some([_, y]) = way(key) {
                if !alt {
                    return fly_on(state, y > 0, tx);
                }
                if let Some(m) = mark {
                    act(state, Act::MoveMark(m, y < 0));
                    let to = m.saturating_add_signed(y as isize).min(marks - 1);
                    tx.scroll_into_view(format!("mark-{to}"));
                }
                return true;
            }
            if alt {
                return false;
            }
            if plus {
                add_to(state, Open::Marks, tx);
                return true;
            }
            if let LogicalKey::Character(c) = key
                && let Some(i @ 1..=9) = c.parse::<usize>().ok()
            {
                if i <= marks {
                    act(state, Act::GoToMark(i - 1));
                }
                return true;
            }
            let Some(m) = mark else {
                return named(&["Enter", "Backspace", "Delete"]);
            };
            if named(&["Enter", "F2"]) {
                let old = state.0.borrow().doc.marks[m].name.clone();
                begin_naming(state, Naming::Mark(m), &old, tx);
            } else if named(&["Backspace", "Delete"]) {
                act(state, Act::RemoveMark(m));
            } else {
                return false;
            }
        }
        Some(Open::Layers) => {
            // The list shows the uppermost first.
            let at = layers.iter().position(|l| l.0 == active).unwrap_or(0);
            if let Some([_, y]) = way(key) {
                if alt {
                    act(state, Act::MoveLayer(active, y < 0));
                    tx.scroll_into_view(format!("layer-{active}"));
                    return true;
                }
                let to = at.checked_add_signed(-y as isize);
                if let Some(&(id, _)) = to.and_then(|to| layers.get(to)) {
                    act(state, Act::UseLayer(id));
                    // The next key can come before the next picture.
                    state.0.borrow_mut().doc.active = id;
                    tx.scroll_into_view(format!("layer-{id}"));
                }
                return true;
            }
            if alt {
                return false;
            }
            if plus {
                add_to(state, Open::Layers, tx);
            } else if named(&["Enter"]) && shift {
                act(state, Act::IntoLayer(active));
            } else if named(&["Enter", "F2"]) {
                let old = state.0.borrow().doc.layers[at].name.clone();
                begin_naming(state, Naming::Layer(active), &old, tx);
            } else if named(&["Backspace", "Delete"]) {
                act(state, Act::RemoveLayer(active));
            } else if named(&["Space"]) || typed(" ") {
                act(state, Act::ShowLayer(active, !layers[at].1));
            } else {
                return false;
            }
        }
        _ => return false,
    }
    true
}

/// True if the key means something.
fn on_key(state: &mut State, key: &LogicalKey, shift: bool, tx: &mut Tx) -> bool {
    let (on, look) = {
        let s = state.0.borrow();
        (s.pad.on, s.look)
    };
    let gallery = state.0.borrow().controls.open == Some(Open::Gallery);
    if let (LogicalKey::Character(c), false) = (key, gallery) {
        let c = c.to_lowercase();
        let input = match c.as_str() {
            "m" | "v" if shift => None,
            "v" => Some(Input::Use(Tool::Select)),
            "e" => Some(Input::Use(Tool::Eraser)),
            "b" => Some(Input::Nib(Nib::Pen)),
            "m" => Some(Input::Nib(Nib::Marker)),
            "s" => Some(Input::Nib(Nib::Glow)),
            "c" => Some(Input::Fill(Inside::Next)),
            // Once more: a card.
            "w" if look.tool == Tool::Text => Some(Input::Use(Tool::Card)),
            // And once more, with a table: a question to agents.
            "w" if look.tool == Tool::Card && (look.table || look.visits) => {
                Some(Input::Use(Tool::Ask))
            }
            "w" => Some(Input::Use(Tool::Text)),
            // Once more: with gaps, or without.
            "a" if look.tool == Tool::Arrow => Some(Input::Dashed(look.dashed != Some(true))),
            "a" => Some(Input::Use(Tool::Arrow)),
            "d" => Some(Input::Use(Tool::Hand)),
            "i" => Some(Input::Use(Tool::Pipette)),
            "f" => Some(Input::Go(View::All)),
            "0" => Some(Input::Go(View::Full)),
            "+" | "=" | "]" => Some(Input::Width(true)),
            "-" | "[" => Some(Input::Width(false)),
            n => n
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=cursor::COLORS.len() as u8).contains(n))
                .map(|n| Input::Color(n - 1)),
        };
        if let Some(e) = input {
            push(state, e);
            return true;
        }
        let panel = match c.as_str() {
            "k" => Some(Open::Marks),
            "l" => Some(Open::Layers),
            // With buttons only, so not while the trackpad is drawn on.
            "p" if !on => Some(Open::Paper),
            _ => None,
        };
        if let Some(p) = panel {
            if shift && p != Open::Paper {
                state.0.borrow_mut().controls.open = Some(p);
                state.0.borrow_mut().controls.hidden = false;
                add_to(state, p, tx);
            } else {
                state.0.borrow_mut().controls.toggle(p);
            }
            return true;
        }
        if c == "n" {
            act(state, Act::Dark(!look.dark));
            return true;
        }
        if c == "m" && shift {
            turn_device(state, Device::Mic);
            return true;
        }
        if c == "v" && shift {
            turn_device(state, Device::Camera);
            return true;
        }
        if c == "j" && shift {
            if !on && state.0.borrow().store.is_some() {
                state.0.borrow_mut().controls.toggle(Open::People);
            }
            return true;
        }
        if c == "j" {
            turn_table(state);
            return true;
        }
        // Alone at the board, there is nobody to hide.
        let others = state.0.borrow().controls.others;
        if c == "o" && others > 0 {
            state.0.borrow_mut().controls.others_hidden ^= true;
            let hidden = state.0.borrow().controls.others_hidden;
            act(state, Act::HideOthers(hidden));
            return true;
        }
    }
    let open = state.0.borrow().controls.open.is_some();
    let leaving = state.0.borrow().controls.leaving.is_some();
    match key {
        // The answer to the question.
        LogicalKey::Named(n) if leaving && (n == "Escape" || n == "Enter") => {
            gallery::answer(state, n == "Enter");
        }
        LogicalKey::Named(n) if n == "Escape" && look.grip.is_some_and(|g| g.1) => {
            push(state, Input::Cancel);
        }
        LogicalKey::Named(n) if n == "Escape" && open => {
            state.0.borrow_mut().controls.close();
        }
        LogicalKey::Character(c) if c.eq_ignore_ascii_case("g") => {
            if gallery {
                state.0.borrow_mut().controls.close();
            } else if state.0.borrow().store.is_some() {
                if on {
                    use_pad(state, false, tx);
                }
                gallery::open(state);
            }
        }
        LogicalKey::Character(c) if gallery && c.eq_ignore_ascii_case("n") => {
            gallery::change_paper(state, !look.dark);
        }
        LogicalKey::Character(c) if c == "?" && !gallery => {
            state.0.borrow_mut().controls.toggle(Open::Keys);
        }
        // Over all drawings, nothing is drawn.
        _ if gallery => return false,
        LogicalKey::Character(c) if c.eq_ignore_ascii_case("h") => {
            let controls = &mut state.0.borrow_mut().controls;
            controls.hidden = !controls.hidden;
        }
        LogicalKey::Named(n) if n == "Backspace" || n == "Delete" => push(state, Input::Delete),
        // First what is chosen, then the tool, then the drawing pad.
        LogicalKey::Named(n) if n == "Escape" && look.tool != Tool::Brush => {
            push(state, Input::Leave)
        }
        LogicalKey::Character(c) if c.eq_ignore_ascii_case("u") => {
            push(state, if shift { Input::Redo } else { Input::Undo });
        }
        LogicalKey::Character(c) if c.eq_ignore_ascii_case("t") => use_pad(state, !on, tx),
        LogicalKey::Named(n) if n == "Escape" && on => use_pad(state, false, tx),
        _ => return false,
    }
    true
}

/// Where there is no command key, the control key takes its place, and is not one of its own then.
fn own(mut m: rune::Mods) -> rune::Mods {
    m.ctrl &= cfg!(target_os = "macos") || !m.cmd;
    m
}

/// Fingers and pens on the screen, and fingers that scroll. None: that is something else.
#[cfg(not(target_os = "macos"))]
fn on_hand(state: &mut State, e: &WindowEvent, tx: &mut Tx) -> Option<bool> {
    let now = Instant::now();
    let link = state.0.clone();
    let mut s = link.borrow_mut();
    let s = &mut *s;
    let known = pc::is_touchpad();
    if let Some(i) = s.scrolls.moves(e, known, now) {
        let (window, look) = (s.pad.window.map(|v| v as f32), s.look);
        let (goes, _) = s.controls.route(i, window, look, &s.doc);
        if goes == Goes::Controls {
            return None;
        }
        s.queue.push((now, i));
        tx.live_only();
        return Some(true);
    }
    if matches!(e, WindowEvent::Focused(false)) {
        let rest = s.screen.leave();
        s.queue.extend(rest.map(|i| (now, i)));
        return None;
    }
    if !matches!(e, WindowEvent::Touch { .. }) {
        return None;
    }
    let (points, look, scale) = (s.pad.window, s.look, s.pad.scale);
    let (controls, doc) = (&mut s.controls, &s.doc);
    let free = |at: [f64; 2]| {
        let window = points.map(|v| v as f32);
        let at = Input::Move(at.map(|v| v / scale));
        controls.route(at, window, look, doc).0 != Goes::Controls
    };
    let all = s
        .screen
        .touch(e, points.map(|v| v * scale), scale, free, now)?;
    let window = points.map(|v| v as f32);
    for i in all {
        // Rests and panels go by it as well.
        let of_points = match i {
            Input::Move(p) => Input::Move(p.map(|v| v / scale)),
            other => other,
        };
        along::point(s, of_points);
        let _ = s.controls.route(of_points, window, look, &s.doc);
        if let Some(p) = pressure().filter(|_| look.pressure) {
            s.queue.push((now, Input::Pressure(p)));
        }
        push_by_pen(s, now, i);
    }
    s.due.store(true, Ordering::Relaxed);
    show_again(s);
    Some(true)
}

fn on_event(state: &mut State, e: &WindowEvent, tx: &mut Tx) -> bool {
    #[cfg(not(target_os = "macos"))]
    if let Some(done) = on_hand(state, e, tx) {
        return done;
    }
    if let WindowEvent::Key(k) = e {
        let (m, key) = (own(k.mods), &k.logical_key);
        let undo =
            matches!(key, LogicalKey::Character(c) if matches!(&*c.to_lowercase(), "u" | "z"));
        if state.0.borrow().controls.open == Some(Open::Search) {
            return on_search(state, k, tx);
        }
        // Any key ends the page with all keys, and then does what it says there.
        let held = [
            "Shift", "Control", "Alt", "AltGraph", "Super", "Meta", "CapsLock", "Fn",
        ];
        let held = matches!(key, LogicalKey::Named(n) if held.contains(&n.as_str()));
        if k.pressed && !k.repeat && !held && state.0.borrow().controls.open == Some(Open::Keys) {
            state.0.borrow_mut().controls.close();
            show_again(&mut state.0.borrow_mut());
            if matches!(key, LogicalKey::Named(n) if n == "Escape")
                || matches!(key, LogicalKey::Character(c) if c == "?")
            {
                return true;
            }
        }
        let find = matches!(key, LogicalKey::Character(c) if c.eq_ignore_ascii_case("f"));
        if k.pressed && !k.repeat && m.cmd && find {
            open_search(state, tx);
            return true;
        }
        // Holding the key down only repeats undoing.
        // A field gets everything that has a meaning in it.
        let (typing, naming) = {
            let s = state.0.borrow();
            (s.look.typing, s.controls.naming.is_some())
        };
        if typing || naming {
            let escape = matches!(key, LogicalKey::Named(n) if n == "Escape");
            if k.pressed && escape && naming {
                along::gives_up(&mut state.0.borrow_mut());
                end_naming(state);
                return true;
            }
            // On to the next one.
            let role = matches!(
                state.0.borrow().controls.naming,
                Some(Naming::Role(_) | Naming::Model | Naming::Block | Naming::Plan | Naming::Tell)
            );
            if k.pressed && naming && !role && matches!(way(key), Some([0, _])) {
                end_naming(state);
                return on_list(state, key, false, false, tx);
            }
            let asks = state.0.borrow().look.asks && !naming && !m.cmd && !m.alt && !m.ctrl;
            if let (true, LogicalKey::Named(n)) = (k.pressed && asks, key) {
                // Tab and Return take a name first, if there is a list.
                let list = !state.0.borrow().names.is_empty();
                let takes = list && (n == "Tab" || n == "Enter" && !m.shift);
                if !takes && on_question(state, n.as_str(), m.shift, tx) {
                    return true;
                }
            }
            if k.pressed && escape {
                tell_text(state);
                act(state, Act::EndTyping);
                return true;
            }
            let return_key = matches!(key, LogicalKey::Named(n) if n == "Enter");
            let on_card = typing && !naming && state.0.borrow().look.card;
            if k.pressed && m.cmd && return_key && on_card {
                next_card(state, tx);
                return true;
            }
            let plain = k.pressed && !m.shift && !m.alt && !m.ctrl;
            let tab = matches!(key, LogicalKey::Named(n) if n == "Tab");
            let enter = plain && return_key;
            let (name, count) = {
                let s = state.0.borrow();
                (s.names.get(s.name_at).cloned(), s.names.len())
            };
            if let (true, Some(name)) = (k.pressed && tab || enter, &name) {
                write_name(state, name, tx);
                return true;
            }
            if let (true, Some([0, y])) = (plain && !m.cmd && count > 0, way(key)) {
                let s = &mut *state.0.borrow_mut();
                s.name_at = (s.name_at + count).saturating_add_signed(y as isize) % count;
                show_again(s);
                return true;
            }
            if enter && typing && !naming && send(state) {
                return true;
            }
            let own = matches!(key, LogicalKey::Character(c)
                if matches!(&*c.to_lowercase(), "n" | "s" | "o" | "e" | "i" | "g" | "]" | "["));
            if naming || !(k.pressed && m.cmd && own) {
                return false;
            }
        }
        let calm = k.pressed && !m.ctrl && !m.cmd && (!k.repeat || way(key).is_some());
        if calm && on_list(state, key, m.shift, m.alt, tx) {
            return true;
        }
        if !k.pressed || k.repeat && !undo || m.ctrl || m.alt {
            return false;
        }
        return if m.cmd {
            on_shortcut(state, key, m.shift, tx)
        } else {
            on_key(state, key, m.shift, tx)
        };
    }
    // From the system's window with emojis, while no text is being typed.
    if let WindowEvent::Ime(rune::Ime::Commit(text)) = e {
        let s = state.0.borrow();
        let search = s.controls.open == Some(Open::Search);
        let field = s.look.typing || s.controls.naming.is_some() || search;
        drop(s);
        if !field && !text.trim().is_empty() {
            act(state, Act::PasteText(text.clone(), true));
            return true;
        }
    }
    if let WindowEvent::ModifiersChanged(m) = e {
        push(state, Input::Also(also(m.shift, m.alt)));
        return false;
    }
    if matches!(e, WindowEvent::Focused(false) | WindowEvent::Occluded(true)) {
        push(state, Input::Also(Also::No));
        save_when_left(&state.0);
    }
    if matches!(e, WindowEvent::Focused(true)) {
        state
            .0
            .borrow()
            .contacts
            .iter()
            .for_each(Contacts::look_again);
    }
    if matches!(e, WindowEvent::Focused(true)) && state.0.borrow().pad.wanted {
        use_pad(state, true, tx);
        return true;
    }
    // Fingers that are lifted elsewhere are not reported here.
    if matches!(e, WindowEvent::Focused(false)) && state.0.borrow().pad.on {
        use_pad(state, false, tx);
        return true;
    }
    if matches!(e, WindowEvent::PointerLeft { .. }) {
        let s = &mut *state.0.borrow_mut();
        s.controls.leave();
        show_again(s);
        return false;
    }
    let Some(input) = Input::from_window(e) else {
        return false;
    };
    if state.0.borrow().pad.on
        && matches!(input, Input::Move(_) | Input::Primary(_) | Input::Pan(_))
    {
        // The same finger as a pointer.
        tx.live_only();
        return true;
    }
    let link = state.0.clone();
    let mut s = link.borrow_mut();
    let (window, look, scale) = (s.pad.window.map(|v| v as f32), s.look, s.pad.scale);
    let s = &mut *s;
    let points = match input {
        Input::Move(p) => Input::Move(p.map(|v| v / scale)),
        other => other,
    };
    let taken = along::point(s, points);
    if let Some(words) = along::opens(s) {
        state.1.name = TextEdit::new(&words);
        tx.focus_when_shown("name", false);
    }
    let (goes, changed) = s.controls.route(points, window, look, &s.doc);
    let mut changed = changed || taken;
    // Only here one knows the right button from the middle one.
    if let WindowEvent::PointerButton {
        button: rune::PointerButton::Secondary,
        pressed,
        ..
    } = e
    {
        let menu = s.controls.right(*pressed);
        if menu {
            show_again(s);
        }
        changed |= menu;
    }
    let open = s.controls.open;
    if let Some(wait) = s.controls.watch(Instant::now())
        && let Some(wake) = s.waker.clone()
    {
        std::thread::spawn(move || {
            std::thread::sleep(wait + Duration::from_millis(20));
            wake();
        });
    }
    // Rune only looks again on its own if something of its own has changed.
    if goes == Goes::Controls && changed || open != s.controls.open {
        show_again(s);
    }
    // The canvas always knows where the pointer is, for zooming.
    if goes == Goes::Canvas || matches!(input, Input::Move(_)) {
        if let Some(p) = pressure().filter(|_| look.pressure) {
            s.queue.push((Instant::now(), Input::Pressure(p)));
        }
        push_by_pen(s, Instant::now(), input);
    }
    let over = s.controls.over;
    if goes == Goes::Controls {
        tx.set_cursor((!over).then(|| cursor::of(look)));
        return false;
    }
    // Rune does not see these events, so it would not show the canvas's cursor on its own. It
    // keeps one set here until the pointer leaves the window.
    tx.set_cursor(Some(cursor::of(look)));
    if !changed {
        tx.live_only();
    }
    true
}

fn show_again(s: &mut Shared) {
    s.new_view = true;
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

/// Something that plays on its own and ends the app.
enum Script {
    None,
    Replay {
        trace: Trace,
        next: usize,
        start: Option<Instant>,
    },
    Run {
        scenario: Scenario,
        cams: Cameras,
        frames: usize,
        new: Vec<Stroke>,
        active: usize,
    },
}

/// Does something with the drawing that is open, if it is shared for good.
fn with_kept<T>(s: &mut Shared, what: impl FnOnce(&mut Kept) -> T) -> Option<T> {
    s.store.as_mut()?.kept.as_mut().map(what)
}

/// People can talk in it, and see each other.
fn with_devices(s: session::Session) -> session::Session {
    s.with_sound(Box::new(talk::device))
        .with_sight(face::camera())
}

struct Canvas {
    args: Args,
    shared: Link,
    r: Renderer,
    rest: Rc<RefCell<Option<Rest>>>,
    /// `Board::changes` when the store last heard of them.
    told: u64,
    board: Board,
    script: Script,
    recorder: Option<Recorder>,
    /// The GPU as it was at the last frame.
    device: Option<rune::compose::DeviceKey>,
    clock: GpuClock,
    /// When the GPU began a frame. It can start late, which says nothing about its speed.
    begin: GpuClock,
    began: Vec<Option<Instant>>,
    /// For `Row::steps`.
    steps: Option<[GpuClock; 2]>,
    warmer: Option<Warmer>,
    /// When the GPU finished the latest frame that it has finished.
    free_at: Option<Instant>,
    /// Submit time of each frame.
    submitted: Vec<Instant>,
    /// Frames before those in `submitted`, `began` and the log.
    gone: usize,
    /// Frames since the script ended.
    tail: usize,
    sharp: bool,
    busy: bool,
    /// A thread will wake the window to see if something has to be saved.
    ticking: Flag,
    /// The same for others whose pointers go away.
    resting: Flag,
    /// The same for agents that work.
    beating: Flag,
    tidying: Flag,
    /// The same for telling others where one points.
    pointing: Flag,
    /// Whose drawing one was at last.
    host: Option<String>,
    /// When an agent has to be called next.
    watching: Arc<Mutex<Option<Instant>>>,
    last_frame: Instant,
    crowd: Option<Crowd>,
    /// What renderers for this graphics card have made already.
    kit: Kit,
    /// A drawing that is on its way here.
    coming: Option<Coming>,
}

#[derive(Clone, Default)]
struct Flag(Arc<AtomicBool>);

impl Flag {
    fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, on: bool) {
        self.0.store(on, Ordering::Relaxed);
    }
}

impl Canvas {
    fn new(args: Args, shared: Link) -> anyhow::Result<Self> {
        let script = match (&args.replay, args.run) {
            (Some(path), _) => Script::Replay {
                trace: Trace::load(path)?,
                next: 0,
                start: None,
            },
            (_, Some(scenario)) => {
                let frames = args.frames.unwrap_or(scenario.frames());
                let count = match scenario {
                    Scenario::Append => workload::append_state(frames).0,
                    _ => 0,
                };
                Script::Run {
                    scenario,
                    cams: Cameras::new(WINDOW.0 as u32 * 2, WINDOW.1 as u32 * 2),
                    frames,
                    new: workload::generate_append(count, 43),
                    active: 0,
                }
            }
            _ => Script::None,
        };
        let warm = args.warm.unwrap_or(WARM_MS);
        let steps = args.steps;
        let mut board = Board::new(HOME);
        let by_hand = args.keeps_drawings();
        board.filter = args.smooth.unwrap_or(match by_hand || args.trying {
            true => Filter::Line,
            false => Filter::None,
        });
        let (r, rest) = DRAWING.with(Clone::clone);
        Ok(Self {
            recorder: args.record.is_some().then(|| Recorder::new(RECORDING)),
            args,
            shared,
            r,
            rest,
            told: 0,
            board,
            script,
            device: None,
            clock: GpuClock::new(steps),
            begin: GpuClock::new(false),
            began: Vec::new(),
            steps: steps.then(|| [GpuClock::new(true), GpuClock::new(true)]),
            warmer: (warm > 0).then(|| Warmer::new(Duration::from_millis(warm))),
            free_at: None,
            submitted: Vec::new(),
            gone: 0,
            tail: 0,
            sharp: false,
            busy: true,
            ticking: Flag::default(),
            resting: Flag::default(),
            beating: Flag::default(),
            tidying: Flag::default(),
            pointing: Flag::default(),
            host: None,
            watching: Arc::default(),
            last_frame: Instant::now(),
            crowd: None,
            kit: Kit::default(),
            coming: None,
        })
    }

    fn renderer(&mut self, f: &Frame<'_, State>) -> anyhow::Result<TileRenderer> {
        self.kit = Kit::default();
        let memory = tile_memory(f.size);
        let mut r = desk::renderer(f.device, f.queue, f.format, f.size, memory, &self.kit)?;
        let mut strokes = workload::generate(self.args.strokes, 42, false);
        if self.args.taper {
            workload::taper(&mut strokes);
        }
        desk::load(&mut self.board, strokes, &mut r);
        Ok(r)
    }

    /// The GPU has started anew, for example because its driver did. Nothing on it is left, but the drawing is with us.
    fn move_over(&mut self, f: &Frame<'_, State>, r: &mut TileRenderer) -> anyhow::Result<()> {
        eprintln!("the GPU has started anew");
        self.kit = Kit::default();
        let memory = tile_memory(f.size);
        let new = desk::renderer(f.device, f.queue, f.format, f.size, memory, &self.kit)?;
        desk::move_over(&mut self.board, r, new)?;
        let steps = self.steps.is_some();
        self.clock = GpuClock::new(steps);
        self.begin = GpuClock::new(false);
        self.steps = steps.then(|| [GpuClock::new(true), GpuClock::new(true)]);
        self.free_at = None;
        let gpu = Gpu {
            device: f.device.clone(),
            queue: f.queue.clone(),
            kit: self.kit.clone(),
        };
        let shared = self.shared.clone();
        let mut s = shared.borrow_mut();
        s.new_view = true;
        // What was on its way was meant for the old one.
        if let Some(old) = self.coming.take() {
            let (due, waker) = (s.due.clone(), s.waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            let size = self.board.size;
            let mut new = Coming::begin(gpu.clone(), f.format, size, memory, old.path, wake);
            (new.then, new.first) = (old.then, old.first);
            self.coming = Some(new);
        }
        s.gpu = Some(gpu);
        Ok(())
    }

    /// Shows the drawing once it is there. True: one is still on its way.
    fn still_opens(&mut self, s: &mut Shared, r: &mut TileRenderer, size: (u32, u32)) -> bool {
        let Some(c) = &self.coming else { return false };
        // Until then the logo moves, and after that the drawing is there.
        s.new_view = true;
        let Some(done) = c.look() else { return true };
        let c = self.coming.take().expect("seen above");
        s.opens = None;
        let b = &mut self.board;
        let took = done.and_then(|new| {
            let store = s.store.as_mut().context("no folder")?;
            opens::take(b, new, b.size, tile_memory(size), store, r)?;
            s.controls.mark = None;
            c.then.map_or(Ok(()), |to| opens::visit(b, &to, store, r))
        });
        let here = s.store.as_ref().map(|s| title_of(&s.path));
        s.title = match took {
            Ok(()) => here.unwrap_or_default(),
            // A drawing that cannot be read stays as it is, and what was here before is still here.
            Err(e) => {
                eprintln!("could not open {}: {e:#}", c.path.display());
                format!("Could not open {}: {e:#}", title_of(&c.path))
            }
        };
        self.told = self.board.changes;
        false
    }

    /// On empty paper the app shows its name until something is done. True while that is moving.
    fn greet(&mut self, s: &mut Shared) -> bool {
        let blank =
            self.board.untouched() && matches!(self.script, Script::None) && self.coming.is_none();
        if blank != s.hello.is_some() {
            s.hello = blank.then(Instant::now);
            s.new_view = true;
        }
        // A little longer, so that the last picture is the whole one.
        let writes = |t: Instant| t.elapsed().as_secs_f64() < logo::HELLO + 0.1;
        let writes = s.hello.is_some_and(writes);
        s.new_view |= writes;
        writes
    }

    /// What was asked for with the keyboard, and saving on its own.
    fn keep(&mut self, shared: &mut Shared, r: &mut TileRenderer, f: &Frame<'_, State>) {
        let Some(store) = &mut shared.store else {
            return;
        };
        let scale = self.board.scale;
        let gpu = Gpu {
            device: f.device.clone(),
            queue: f.queue.clone(),
            kit: self.kit.clone(),
        };
        shared.gpu.get_or_insert_with(|| gpu.clone());
        let mut start = |job: Job| {
            let (due, waker) = (shared.due.clone(), shared.waker.clone());
            let painter = shared.painter.get_or_insert_with(|| {
                Painter::new(move || {
                    due.store(true, Ordering::Relaxed);
                    waker.iter().for_each(|w| w());
                })
            });
            painter.start(job);
        };
        let mut paint = |strokes: Vec<Drawn>, shot: Option<Shot>, to| {
            let shot = shot.context("there is nothing to be seen")?;
            start(Job::Shot(Box::new(Take {
                strokes,
                shot,
                device: f.device.clone(),
                queue: f.queue.clone(),
                scale,
                to,
            })));
            anyhow::Ok(())
        };
        if std::mem::take(&mut self.board.copied) {
            let seen = Some((r.place(), self.board.cam.zoom));
            let count = clipboard::count();
            shared.copied_at = Some(count);
            let to = To::Clipboard(count);
            let strokes = self.board.clip().to_vec();
            let shot = Shot::new(&strokes, seen);
            if let Err(e) = paint(strokes, shot, to) {
                eprintln!("no picture of the copy: {e:#}");
            }
        }
        let (due, waker) = (shared.due.clone(), shared.waker.clone());
        let size = self.board.size;
        let begin = |path| {
            let (due, waker) = (due.clone(), waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            Coming::begin(gpu.clone(), f.format, size, tile_memory(f.size), path, wake)
        };
        let mut looks = Vec::new();
        // Whatever comes after a drawing waits until that is there.
        while self.coming.is_none() && !shared.commands.is_empty() {
            let c = shared.commands.remove(0);
            let ended = self.board.land_change(r);
            if let Err(e) = ended.and_then(|()| self.board.end_typing(r)) {
                eprintln!("the text: {e:#}");
            }
            let leaves = match &c {
                Command::New | Command::Joined(_) => true,
                Command::Open(p) | Command::Visit(p, ..) => *p != store.path,
                Command::Trash(p) => *p == store.path,
                _ => false,
            };
            // What is shared is this drawing, not whatever is looked at here.
            if leaves && !matches!(c, Command::Joined(_)) {
                let gone = matches!(c, Command::Trash(_));
                desk::part(&mut self.board, &mut shared.session, store, gone);
            }
            if leaves {
                // Not left in the middle of a flight.
                self.board.land(r);
            }
            if !matches!(c, Command::List | Command::Picture(_)) {
                // If a save on its way does not work, there is something to save again. And it must not
                // bring a file back that is deleted.
                store.settle();
            }
            // The drawing that is left, or the one that goes on elsewhere, is saved first.
            let changed = store.has_changes() || self.board.changes != self.told;
            let now = |b: &mut Board, r: &mut TileRenderer| b.picture(r);
            let result = match &c {
                Command::SaveAs(_) | Command::Picture(_) => Ok(()),
                Command::Save => store.save_now(now(&mut self.board, r)),
                _ if changed => store.save_now(now(&mut self.board, r)),
                _ => Ok(()),
            };
            let result = result.and_then(|()| match c {
                Command::Save => Ok(()),
                Command::Picture(path) => {
                    let strokes = self.board.chosen_or_all(r);
                    let shot = Shot::new(&strokes, None);
                    paint(strokes, shot, To::File(path))
                }
                Command::New => {
                    desk::start_new(&mut self.board, store, r);
                    shared.controls.mark = None;
                    Ok(())
                }
                // Undoing and the view stay as they are.
                Command::Open(path) if path == store.path => Ok(()),
                Command::Open(path) => {
                    self.coming = Some(begin(path));
                    Ok(())
                }
                Command::Joined(d) => {
                    shared.controls.mark = None;
                    desk::open_shared(&mut self.board, *d, &mut shared.session, store, r)
                }
                Command::Visit(path, name, spot) if path != store.path => {
                    let mut c = begin(path);
                    c.then = Some((name, spot));
                    self.coming = Some(c);
                    Ok(())
                }
                Command::Visit(_, name, spot) => {
                    opens::visit(&mut self.board, &(name, spot), store, r)
                }
                Command::SaveAs(mut path) => {
                    path.set_extension(store::EXTENSION);
                    let old = std::mem::replace(&mut store.path, path);
                    let saved = store.save_now(now(&mut self.board, r));
                    if saved.is_err() {
                        store.path = old;
                    } else if let Some(k) = &mut store.kept {
                        // It is this one that the others have from now on.
                        k.follow(&store.path)?;
                    }
                    saved
                }
                Command::List => Ok(()),
                Command::Trash(path) => {
                    here::trash(&path)?;
                    kept::moved(store.folder(), &path, None)?;
                    if path == store.path {
                        desk::leave(&mut self.board, store, r);
                        shared.controls.mark = None;
                    }
                    Ok(())
                }
                Command::Rename(path, name) => store.rename(&path, &name),
            });
            if shared.controls.open == Some(Open::Gallery) {
                let dark = self.board.settings.dark;
                shared.gallery.shared = kept::paths(store.folder());
                let (all, now) = (store.all(), store.path.clone());
                looks.extend(shared.gallery.list(all, now, dark, store.folder(), &gpu));
            }
            self.told = self.board.changes;
            shared.title = match result {
                Ok(()) => title_of(&store.path),
                Err(e) => format!("That did not work: {e:#}"),
            };
            if let Some(c) = &self.coming {
                shared.opens = Some(c.shown());
                shared.new_view = true;
            }
            shared.due.store(true, Ordering::Relaxed);
        }
        looks.into_iter().for_each(&mut start);
        if let Some(Err(e)) = store.finished() {
            shared.title = format!("Not saved: {e:#}");
            shared.due.store(true, Ordering::Relaxed);
        }
        if self.board.changes != self.told {
            self.told = self.board.changes;
            store.note_change();
        }
        if store.due() && !self.board.pressed() {
            store.save(self.board.picture(r));
        }
        if self.board.settings != shared.settings && !self.board.pressed() {
            shared.settings = self.board.settings;
            // Writing can take longer than a frame.
            shared.settings.save_soon(store.folder().to_path_buf());
        }
        // Whether the window rests or not, it looks again in time.
        if let (true, Some(w)) = (store.has_changes() && !self.ticking.get(), &shared.waker) {
            let (w, due, ticking) = (w.clone(), shared.due.clone(), self.ticking.clone());
            ticking.set(true);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                ticking.set(false);
                due.store(true, Ordering::Relaxed);
                w();
            });
        }
    }

    /// Tells others at other computers what is new here, and hears what is new there.
    fn meet(&mut self, shared: &mut Shared, r: &mut TileRenderer) {
        let Some(store) = &shared.store else { return };
        let title = title_of(&store.path);
        // It has been read.
        if shared.session.is_some() && shared.controls.open != Some(Open::People) {
            shared.people.note = None;
        }
        // The answer of the system can come long after the press.
        let answers = std::mem::take(&mut *shared.answers.lock().expect("an answer"));
        for (device, yes) in answers {
            let (order, name, below) = match device {
                Device::Mic => (people::Order::Speak(true), "microphone", "Microphone"),
                Device::Camera => (people::Order::Show(true), "camera", "Camera"),
            };
            if yes {
                shared.people_orders.push(order);
                continue;
            }
            shared.people.note = Some(format!(
                "The system does not let Denkink use the {name}. You can change that in the System Settings, below Privacy & Security, {below}."
            ));
            show_people(shared);
        }
        let Some(store) = &mut shared.store else {
            return;
        };
        let mut kept_mine = None;
        let mut orders = VecDeque::from(std::mem::take(&mut shared.people_orders));
        if let (Some(k), Some(c)) = (&mut store.kept, &mut shared.contacts) {
            orders.extend(k.comes_back(c, shared.session.as_ref()).map(|b| match b {
                Back::Share => people::Order::Share,
                Back::Go(i) => {
                    shared.people.invited = Some(i);
                    people::Order::Join
                }
            }));
        }
        // The copy of a drawing to which somebody has called is open now.
        if shared.commands.is_empty()
            && let Some(i) = shared.goes_to.take()
            && store.kept.as_ref().is_some_and(|k| Some(k.id) == i.share)
        {
            shared.people.invited = Some(i);
            orders.push_back(people::Order::Join);
        }
        while let Some(o) = orders.pop_front() {
            let (due, waker) = (shared.due.clone(), shared.waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            let (reach, name) = (link::Reach::World, shared.people.name.clone());
            let who = shared.contacts.as_ref().and_then(Contacts::identity);
            let session = &mut shared.session;
            match o {
                people::Order::Contact(o) => {
                    let Some(c) = &mut shared.contacts else {
                        continue;
                    };
                    if let contacts::Order::Remove(key, _) = &o {
                        kept::without(store.folder(), key);
                        if let Some(Err(e)) = store.kept.as_mut().map(|k| k.remove(key)) {
                            eprintln!("they are still in it: {e:#}");
                        }
                    }
                    orders.extend(match c.obey(o, session.as_mut(), &mut self.board) {
                        Some(Next::Share) => Some(people::Order::Share),
                        Some(Next::Join(i)) => {
                            shared.people.invited = Some(i);
                            Some(people::Order::Join)
                        }
                        Some(Next::End) => Some(people::Order::End),
                        None => None,
                    });
                }
                people::Order::Share => {
                    if session.is_some() {
                        desk::part(&mut self.board, session, store, false);
                    }
                    match desk::share(&mut self.board, who.is_some(), store, r) {
                        Ok(id) => {
                            let number = self.board.number();
                            let new = session::Session::host(reach, who, id, &name, number, wake);
                            *session = Some(with_devices(new));
                        }
                        Err(e) => shared.title = format!("Not shared: {e:#}"),
                    }
                    (shared.people.note, shared.people.said) = (None, None);
                }
                people::Order::Join => {
                    let Some(to) = shared.people.invited.take() else {
                        continue;
                    };
                    shared.people.note = None;
                    let copy = to.share.and_then(|id| kept::find_id(store.folder(), &id));
                    if copy.as_ref().is_some_and(|c| c.0.host) {
                        shared.people.note = Some(people::OWN.into());
                        continue;
                    }
                    let new = match copy {
                        Some((_, path)) if path != store.path => {
                            shared.commands.push(Command::Open(path));
                            shared.goes_to = Some(to);
                            continue;
                        }
                        Some(_) => {
                            desk::part(&mut self.board, session, store, false);
                            desk::go_on(&mut self.board, store, r);
                            session::Session::come_back(reach, to, who, &name, &self.board, wake)
                        }
                        None => {
                            if let Err(e) = desk::set_aside(&mut self.board, session, store, r) {
                                shared.title = format!("Not saved: {e:#}");
                                continue;
                            }
                            let me = shared.settings.me;
                            session::Session::join(reach, to, who, &name, me, wake)
                        }
                    };
                    *session = Some(with_devices(new));
                }
                people::Order::Forget => {
                    shared.people.invited = None;
                    shared.controls.close();
                }
                people::Order::End => {
                    desk::part(&mut self.board, session, store, true);
                    desk::go_on(&mut self.board, store, r);
                    shared.controls.close();
                }
                people::Order::AskTable => {
                    if let Some(s) = session {
                        s.ask_for_table(&self.board);
                    }
                }
                people::Order::HandOver(number, yes) => {
                    let Some(s) = session else { continue };
                    let crew = shared.crew.as_ref().filter(|_| yes);
                    let crew = crew.map(crew::Crew::colleagues);
                    let table = crew.and_then(|c| self.board.hand_over(&c));
                    s.answer_table(number, table);
                }
                people::Order::Speak(on) => {
                    if let Some(s) = session {
                        s.speak(on);
                    }
                }
                people::Order::Show(on) => {
                    if let Some(s) = session {
                        s.show(on);
                    }
                }
                people::Order::KeepMine(yes) => {
                    if let Some(words) = people::keep_mine(&mut shared.people, yes, store) {
                        kept_mine = Some(words);
                    }
                }
                people::Order::Expect => {
                    if let Some(s) = session {
                        s.expect();
                    }
                }
                people::Order::LetIn(guest, yes) => {
                    if let Some(s) = session {
                        s.let_in(guest, yes, &title, &mut self.board, r);
                    }
                }
            }
        }
        let mut events = Vec::new();
        let mut show = false;
        if let Some(c) = &mut shared.contacts {
            c.use_name(&shared.people.name);
            if shared.controls.open != Some(Open::People) {
                c.forget_question();
            }
            if let Some(s) = &mut shared.session {
                s.show_code(shared.controls.open == Some(Open::People));
            }
            for e in c.step(shared.session.as_mut(), &title, store.kept.as_ref()) {
                match e {
                    contacts::Event::IsIt(who, id) => {
                        if kept::find_id(store.folder(), &id).is_none() {
                            c.it_is_not(who, id);
                        }
                    }
                    contacts::Event::ItIsNot(who, id) => {
                        let from = |k: &Kept| !k.host && k.id == id && k.with[0].key == who;
                        if store.kept.as_ref().is_some_and(from) {
                            let name = store.kept.as_ref().map(Kept::names);
                            let why = people::farewell(link::End::Over, name.as_deref());
                            desk::part(&mut self.board, &mut shared.session, store, true);
                            shared.people.note = Some(why);
                            show = true;
                        }
                    }
                    contacts::Event::Called => {
                        here::call();
                    }
                    contacts::Event::Declined(name) => {
                        shared.people.note = Some(format!("{name} does not come now."));
                        show = true;
                    }
                }
            }
        }
        if let Some(s) = &mut shared.session {
            events = s.step(&title, self.board.time(), &mut self.board, r);
        }
        for e in events {
            match e {
                session::Event::Came(name) => {
                    say(shared, format!("{name} is here"));
                    here::call();
                }
                session::Event::Met(key, name, device) => {
                    if let Some(c) = &mut shared.contacts {
                        c.met(key, &name, device);
                    }
                    if let Some(Err(e)) = with_kept(shared, |k| k.add(key, &name)) {
                        eprintln!("they do not come back by themselves: {e:#}");
                    }
                }
                session::Event::Known(key, name, device) => {
                    if let Some(c) = &mut shared.contacts {
                        c.introduced(key, &name, device);
                    }
                }
                session::Event::Left(key) => {
                    with_kept(shared, |k| k.remove(&key));
                }
                session::Event::Back(r) => say(shared, people::together(&r)),
                session::Event::Overruled(name, p) => {
                    if let Some(store) = &mut shared.store {
                        people::overruled(&mut shared.people, name, *p, store);
                        see_people(shared);
                    }
                }
                session::Event::Opened(d) => {
                    shared.commands.push(Command::Joined(d));
                    shared.controls.close();
                }
                session::Event::Table(name) => {
                    let note = "had opened a table before you. There is one for all.";
                    shared.people.note = Some(format!("{name} {note}"));
                    show = true;
                }
                session::Event::Handed(all) => {
                    shared.orders.push(crew::Order::TakeOver(all));
                }
                session::Event::Keeps(name) => {
                    shared.people.note = Some(format!("{name} keeps the table for now."));
                    show = true;
                }
                session::Event::Mute(why) => {
                    shared.people.note = Some(format!("You cannot be heard: {why}"));
                    show = true;
                }
                session::Event::Hidden(why) => {
                    shared.people.note = Some(format!("You cannot be seen: {why}"));
                    show = true;
                }
                session::Event::Asks => {
                    here::call();
                }
                session::Event::Over(why) => {
                    let host = shared.people.session.as_ref();
                    let host = host.and_then(|s| s.inside.first()).map(|p| &p.1);
                    let host = host.or(self.host.as_ref());
                    let host = host.filter(|_| self.board.shared.is_some());
                    let words = people::farewell(why, host.map(|h| &h[..]));
                    let Some(store) = &mut shared.store else {
                        continue;
                    };
                    let ends = matches!(why, link::End::Over | link::End::Refused);
                    desk::part(&mut self.board, &mut shared.session, store, ends);
                    if store.kept.is_some() && self.board.shared.is_some() {
                        // It goes on by itself when they are there again.
                        say(shared, words);
                        continue;
                    }
                    desk::go_on(&mut self.board, store, r);
                    shared.people.note = Some(words);
                    show = true;
                }
                session::Event::Failed(e) => {
                    let Some(store) = &mut shared.store else {
                        continue;
                    };
                    desk::part(&mut self.board, &mut shared.session, store, false);
                    desk::go_on(&mut self.board, store, r);
                    shared.people.note = Some(format!("That did not work: {e}"));
                    show = true;
                }
            }
        }
        if let Some(words) = kept_mine {
            say(shared, words);
        }
        let kept = shared.store.as_ref().and_then(|s| s.kept.as_ref());
        let kept = kept.filter(|k| !k.with.is_empty());
        let kept = kept.map(|k| (k.names(), k.host));
        if kept != shared.people.kept {
            shared.people.kept = kept;
            see_people(shared);
        }
        let known = shared.contacts.as_ref().map(Contacts::seen);
        let known = known.unwrap_or_default();
        if known != shared.people.contacts {
            shared.people.contacts = known;
            see_people(shared);
        }
        let now = shared.session.as_ref().map(session::Session::seen);
        if now != shared.people.session {
            if let Some(s) = now.as_ref().filter(|s| !s.host) {
                self.host = s.inside.first().map(|p| p.1.clone()).or(self.host.take());
            }
            let invitation = |s: &Option<session::Seen>| s.as_ref()?.invitation.clone();
            if let Some(i) = invitation(&now).filter(|_| self.args.share)
                && invitation(&shared.people.session).is_none()
            {
                println!("{i}");
            }
            shared.people.session = now;
            see_people(shared);
        }
        if show {
            show_people(shared);
        }
    }

    /// Opens and closes the way in for agents, and does what they ask for.
    fn answer(&mut self, shared: &mut Shared, r: &mut TileRenderer) -> bool {
        if self.board.table.is_none() {
            shared.door = None;
        } else if shared.door.is_none() {
            let (due, waker) = (shared.due.clone(), shared.waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            let path = agents::path().context("no home folder");
            match path.and_then(|p| agents::Door::open(p, shared.questions.clone(), wake)) {
                Ok(d) => shared.door = Some(d),
                Err(e) => {
                    shared.title = format!("No table: {e:#}");
                    self.board.table = None;
                }
            }
        }
        let done = agents::answer(&shared.questions, &mut self.board, r);
        self.steer(shared, r) || done
    }

    /// Starts and stops agents, and hears what they do.
    fn steer(&mut self, shared: &mut Shared, r: &mut TileRenderer) -> bool {
        if shared.crew.is_none() && self.board.any_table() {
            let (due, waker) = (shared.due.clone(), shared.waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            let folder = shared.store.as_ref().map(Store::folder);
            let roles = folder.map_or_else(crew::first_roles, crew::read_roles);
            let model = folder.and_then(crew::read_model);
            shared.crew = Some(crew::Crew::new(roles, model, Arc::new(wake)));
        }
        let Some(crew) = &mut shared.crew else {
            return false;
        };
        for o in std::mem::take(&mut shared.orders) {
            let known = crew.roles().to_vec();
            let model = crew.model().cloned();
            if let Err(e) = crew.order(o, &mut self.board) {
                shared.title = format!("No agent: {e:#}");
            }
            if let (true, Some(store)) = (known != crew.roles(), &shared.store)
                && let Err(e) = crew::save_roles(store.folder(), crew.roles())
            {
                eprintln!("could not save the roles: {e:#}");
            }
            if let (true, Some(store)) = (model.as_ref() != crew.model(), &shared.store)
                && let Err(e) = crew::save_model(store.folder(), crew.model())
            {
                eprintln!("could not save the model: {e:#}");
            }
        }
        let new = crew.step(&mut self.board, r);
        let seen = crew.seen();
        if seen != shared.helpers {
            shared.helpers = seen;
            show_again(shared);
        }
        new
    }

    /// The same between frames, or if there are none because the window is covered.
    fn serve(&mut self) {
        let shared = self.shared.clone();
        let Ok(mut shared) = shared.try_borrow_mut() else {
            return;
        };
        let crew = shared.crew.as_ref().is_some_and(|c| !c.is_empty());
        let any = crew || !shared.questions.lock().expect("questions").is_empty();
        let any = any && self.board.table.is_some();
        let meets = shared.session.as_ref().is_some_and(|s| s.has_news());
        let slot = self.r.clone();
        let (true, Ok(mut slot)) = (any || meets, slot.try_borrow_mut()) else {
            return;
        };
        let Some(r) = slot.as_mut() else { return };
        self.board.clock(Instant::now());
        let covered = self.last_frame.elapsed() > Duration::from_millis(500);
        if covered {
            r.show_now();
        }
        self.meet(&mut shared, r);
        self.board.let_others(r);
        let any = any || !shared.orders.is_empty();
        if any && self.answer(&mut shared, r) {
            // What they did goes out as well.
            self.meet(&mut shared, r);
        } else if !meets {
            return;
        }
        *self.rest.borrow_mut() = Some(self.board.rest());
        // With frames, `keep` does this a little later.
        if covered && self.board.changes != self.told && !self.board.pressed() {
            self.told = self.board.changes;
            if let Some(store) = &mut shared.store {
                store.note_change();
                store.save(self.board.picture(r));
            }
        }
        shared.due.store(true, Ordering::Relaxed);
    }

    /// Tells the window what is to be seen of others.
    fn show_others(&mut self, shared: &mut Shared, r: &TileRenderer) {
        let scene = self.board.scene(r);
        if scene != shared.others {
            {
                let s = &mut *shared;
                s.controls
                    .see_others(&scene, &s.helpers, &s.people, s.pad.window);
            }
            shared.others = scene;
            show_again(shared);
        }
        let look_again = |flag: &Flag, left: Duration| {
            if let (false, Some(w)) = (flag.get(), &shared.waker) {
                let (w, due, flag) = (w.clone(), shared.due.clone(), flag.clone());
                flag.set(true);
                std::thread::spawn(move || {
                    std::thread::sleep(left);
                    flag.set(false);
                    due.store(true, Ordering::Relaxed);
                    w();
                });
            }
        };
        // Where one points is told a few times a second, and the last time after that.
        let session = shared.session.as_ref();
        if let Some(left) = session.and_then(|s| s.waits(&self.board, r)) {
            look_again(&self.pointing, left);
        }
        // Pointers that rest go away, also if nothing else happens until then.
        if let Some(left) = self.board.rests_for(r) {
            look_again(&self.resting, Duration::from_secs_f64(left + 0.02));
        }
        // Somebody who keeps an eye on the table is called once it is quiet.
        if let Some(left) = self.board.watch_in() {
            // One that comes sooner does not wait for one that may still be an hour away.
            let at = Instant::now() + Duration::from_secs_f64(left + 0.02);
            let soon = Duration::from_millis(50);
            let mut next = self.watching.lock().expect("a time");
            if let (Some(w), None) = (&shared.waker, next.filter(|n| *n <= at + soon)) {
                *next = Some(at);
                let (w, due, next) = (w.clone(), shared.due.clone(), self.watching.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    let mut next = next.lock().expect("a time");
                    // Another one has taken its place.
                    if *next != Some(at) {
                        return;
                    }
                    *next = None;
                    drop(next);
                    due.store(true, Ordering::Relaxed);
                    w();
                });
            }
        }
        if let Some(beat) = shared.crew.as_ref().and_then(crew::Crew::beats) {
            look_again(&self.beating, beat);
        }
        // Memory that is not needed any more goes back, also if nothing else happens until then.
        if let Some(left) = r.tidies_in() {
            look_again(&self.tidying, left);
        }
    }

    /// Plays the script's next step. Returns the events that are due.
    fn step(
        &mut self,
        frame: usize,
        on_time: Option<(Instant, Duration)>,
        r: &mut TileRenderer,
        waker: Option<Waker>,
        due_flag: &Arc<AtomicBool>,
    ) -> anyhow::Result<Vec<(Instant, Input)>> {
        let mut due = Vec::new();
        let ended = match &mut self.script {
            Script::None => false,
            Script::Replay { trace, next, start } => {
                // Like in the hand of a person, nothing starts before the first picture is up.
                let from = start.map(|s| (s, Duration::ZERO));
                if let Some((begin, step)) = from.or(on_time.filter(|_| self.sharp)) {
                    let start = *start.get_or_insert_with(|| {
                        let phase = self.args.phase.unwrap_or(PHASE_MS);
                        let at = begin - Duration::from_secs_f64(phase / 1e3) - trace.offset(step);
                        if let (true, Some(w)) = (self.args.rest, waker) {
                            wake_at(
                                trace.0.iter().map(|e| at + e.0).collect(),
                                w,
                                due_flag.clone(),
                            );
                        }
                        at
                    });
                    let now = start.elapsed();
                    while let Some((t, e)) = trace.0.get(*next).filter(|(t, _)| *t <= now) {
                        due.push((start + *t, *e));
                        *next += 1;
                    }
                }
                *next == trace.0.len()
            }
            Script::Run {
                scenario,
                cams,
                frames,
                new,
                active,
            } => {
                let at = frame.saturating_sub(WARM_UP);
                if *scenario == Scenario::Append {
                    if frame >= WARM_UP && at < *frames {
                        let (count, points) = workload::append_state(at);
                        if count - 1 > *active {
                            r.finish_live(new[*active].clone())?;
                            *active = count - 1;
                        }
                        let s = &new[*active];
                        let live = Stroke {
                            points: s.points[..points].to_vec(),
                            pressure: Vec::new(),
                            handles: Vec::new(),
                            id: Id::NONE,
                            extra: None,
                            ..*s
                        };
                        r.draw_live(&live, points - 1);
                    }
                } else {
                    self.board.cam = cams.at(*scenario, at.min(*frames - 1) % scenario.frames());
                }
                at >= *frames
            }
        };
        self.tail += usize::from(ended);
        Ok(due)
    }

    fn draw(&mut self, f: &mut Frame<'_, State>) -> anyhow::Result<()> {
        let mut row = Row::new(Instant::now());
        let slot = self.r.clone();
        let r = slot.borrow_mut().take();
        let first_frame = r.is_none();
        let mut r = match r {
            Some(r) => r,
            None => self.renderer(f)?,
        };
        let device = f.device_key();
        if self.device.replace(device).is_some_and(|old| old != device) {
            self.move_over(f, &mut r)?;
        }
        let size = [f.size.0, f.size.1].map(f64::from);
        if self.board.size != size {
            r.resize(f.size.0, f.size.1);
            r.limit_tiles(tile_memory(f.size));
            self.board.size = size;
        }
        let scale = f.rt.env().scale.into();
        if self.board.scale != scale {
            self.board.scale = scale;
            self.board.show_paper(&mut r);
        }

        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        shared.pad.scale = self.board.scale;
        self.board.pad = shared.pad.on;
        fit(&mut shared, size.map(|v| v / self.board.scale));
        for (i, clock) in self.steps.iter().flatten().enumerate() {
            for (k, at) in clock.finished() {
                if let Some(row) = (k as usize - 1).checked_sub(self.gone) {
                    shared.log.rows[row].steps[i] = Some(at);
                }
            }
        }
        for (k, at) in self.begin.finished() {
            if let Some(row) = (k as usize - 1).checked_sub(self.gone) {
                self.began[row] = Some(at);
            }
        }
        for (k, at) in self.clock.finished() {
            let Some(i) = (k as usize - 1).checked_sub(self.gone) else {
                continue;
            };
            let done = &mut shared.log.rows[i];
            done.finished = Some(at);
            // The GPU works on one frame after the other.
            let began = self.began[i].unwrap_or(self.submitted[i]);
            let began = self.free_at.map_or(began, |t| t.max(began));
            let delay = began.saturating_duration_since(self.submitted[i]);
            r.learn_delay(delay.as_secs_f64() * 1e3);
            r.learn(
                done.estimate,
                at.saturating_duration_since(began).as_secs_f64(),
            );
            self.free_at = Some(at);
        }

        if first_frame {
            crew::sweep();
        }
        let state = &mut *shared;
        if first_frame && let Some(store) = &mut state.store {
            let old = self.args.file.clone().or_else(|| store.last());
            state.title = title_of(&store.path);
            state.settings = desk::settings(store);
            self.board.use_settings(state.settings, &mut r);
            state.people.name = match &self.args.name {
                Some(n) => session::clean_name(n),
                None => people::name_in(store.folder()),
            };
            let (due, waker) = (state.due.clone(), state.waker.clone());
            let wake = move || {
                due.store(true, Ordering::Relaxed);
                waker.iter().for_each(|w| w());
            };
            let (name, world) = (&state.people.name, link::Reach::World);
            state.contacts = Some(Contacts::open(store.folder(), name, world, wake));
            if self.args.share {
                state.people_orders.push(people::Order::Share);
            }
            if let Some(link) = &self.args.join {
                let found = link::Invitation::find(link).context("--join needs an invitation")?;
                state.people.invited = Some(found?);
                state.people_orders.push(people::Order::Join);
            }
            state.controls.shares = true;
            state.controls.see_others(
                &state.others,
                &state.helpers,
                &state.people,
                state.pad.window,
            );
            if old.is_none() {
                self.board.blank = Some(self.board.cam);
            }
            if let Some(path) = old.clone().filter(|_| matches!(self.script, Script::None)) {
                let gpu = Gpu {
                    device: f.device.clone(),
                    queue: f.queue.clone(),
                    kit: self.kit.clone(),
                };
                let (due, waker) = (state.due.clone(), state.waker.clone());
                let wake = move || {
                    due.store(true, Ordering::Relaxed);
                    waker.iter().for_each(|w| w());
                };
                let memory = tile_memory(f.size);
                let mut c = Coming::begin(gpu, f.format, self.board.size, memory, path, wake);
                c.first = true;
                state.title = title_of(&c.path);
                state.opens = Some(c.shown());
                self.coming = Some(c);
            } else if let Some(path) = old {
                match desk::open(&mut self.board, path.clone(), store, &mut r) {
                    Ok(()) => state.title = title_of(&path),
                    // A drawing that cannot be read stays as it is, and a new one begins.
                    Err(e) => {
                        eprintln!("could not open {}: {e:#}", path.display());
                        state.title = format!("Could not open {}: {e:#}", title_of(&path));
                    }
                }
            }
            state.due.store(true, Ordering::Relaxed);
            if let Some(wake) = &state.waker {
                wake();
            }
        }

        // Every event since the last frame, not only the latest position.
        let measured = self.args.log.is_some() || !matches!(self.script, Script::None);
        if !measured && shared.log.rows.len() >= KEPT_FRAMES * 2 {
            shared.log.rows.drain(..KEPT_FRAMES);
            self.began.drain(..KEPT_FRAMES);
            self.submitted.drain(..KEPT_FRAMES);
            self.gone += KEPT_FRAMES;
        }
        let frame = self.gone + shared.log.rows.len();
        let opens = self.still_opens(&mut shared, &mut r, f.size);
        let mut events = std::mem::take(&mut shared.queue);
        if opens {
            // They were not meant for the drawing that comes.
            events.clear();
            shared.acts.clear();
        }
        if let Some(rec) = &mut self.recorder {
            events.iter().for_each(|(at, e)| rec.note(*at, *e));
        }
        if !matches!(self.script, Script::None) {
            // A script is not disturbed by the real pointer.
            let on_time = shared.log.on_time(row.start);
            events = self.step(frame, on_time, &mut r, shared.waker.clone(), &shared.due)?;
        }
        row.events = events.iter().map(|e| e.0).collect();
        if events.is_empty() {
            self.board.settle(row.start, &mut r)?;
        }
        self.board.keep_calm(shared.calm);
        self.board.clock(row.start);
        for (at, e) in events {
            self.board.handle(at, e, &mut r)?;
        }
        let mut acts = std::mem::take(&mut shared.acts);
        if !opens {
            // What was brought from elsewhere waits for it.
            acts.append(&mut shared.arrived.lock().expect("acts"));
        }
        for a in acts {
            self.board.act(a, &mut r)?;
        }
        // Once there is a picture that they can work in.
        if self.args.others > 0 && self.sharp && !opens {
            let (n, rate) = (self.args.others, self.args.rate.unwrap_or(0.5));
            if self.crowd.is_none() {
                let mut crowd = Crowd::new(n, rate, &mut self.board, &r, 7);
                if let Some(folder) = &self.args.pictures {
                    crowd = crowd.bring(crowd::pictures_in(folder)?);
                }
                self.crowd = Some(crowd);
            }
        }
        if let Some(c) = &mut self.crowd {
            let since = self.board.time();
            c.step(since, &mut self.board, &r);
        }
        self.board.tick(row.start, &mut r);
        if !opens {
            self.meet(&mut shared, &mut r);
        }
        self.board.let_others(&mut r);
        self.answer(&mut shared, &mut r);
        let alone = !opens && self.crowd.is_none() && matches!(self.script, Script::None);
        along::step(&mut shared, &mut self.board, &mut r, alone);
        self.last_frame = Instant::now();
        shared.pressed = self.board.pressed();
        self.keep(&mut shared, &mut r, f);
        let caret = self.board.caret_pt();
        if let Some(entries) = self.board.entries.take() {
            shared.search.begin(entries);
            // The window asks again for what is in its field.
            shared.new_search = true;
        }
        let opened = self.board.opened.take();
        if opened.is_some() {
            shared.retyped = None;
        }
        if let Some(new) = self.board.cowriting.retyped.take() {
            shared.retyped = Some(new);
            shared.new_view = true;
        }
        let writes = self.greet(&mut shared);
        // Every stroke counts an id. That alone is no reason to make the window's panels anew.
        if self.board.doc.people != shared.doc.people {
            shared.doc.people.clone_from(&self.board.doc.people);
        }
        shared.doc.me = self.board.doc.me;
        let new = self.board.look != shared.look
            || self.board.doc != shared.doc
            || caret != shared.caret
            || shared.new_search
            || opened.is_some()
            || shared.new_view;
        if new {
            shared.look = self.board.look;
            if self.board.doc != shared.doc {
                shared.doc = self.board.doc.clone();
                shared.controls.check(&self.board.doc);
                shared.new_view = true;
            }
            shared.new_view |= caret != shared.caret || shared.new_search;
            shared.caret = caret;
            shared.opened = opened.or(shared.opened.take());
            // The window sees the pointer's new look.
            shared.due.store(true, Ordering::Relaxed);
            if let Some(wake) = &shared.waker {
                wake();
            }
        }
        self.board.travel(&mut r);
        self.board.show_live(&mut r)?;
        self.show_others(&mut shared, &r);
        *self.rest.borrow_mut() = Some(self.board.rest());

        let mut encoder = f.device.create_command_encoder(&Default::default());
        let info = r.prepare(self.board.cam, &mut encoder)?;
        // On the Mac this is when all of it is done, wherever it is said.
        #[cfg(target_os = "macos")]
        self.clock.watch(f.encoder, frame as u64 + 1);
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == SLOT {
                r.paint(pass);
                // On a graphics card of NVIDIA, Windows lets shine through what is not opaque. Rune wants that, so
                // that the screen keeps its rate.
                #[cfg(not(target_os = "macos"))]
                r.cover(pass);
            }
        });
        #[cfg(not(target_os = "macos"))]
        {
            let clocks = [&self.clock, &self.begin]
                .into_iter()
                .chain(self.steps.iter().flatten());
            clocks.for_each(|c| c.set_up(f.device, f.queue));
            self.clock.watch(f.encoder, frame as u64 + 1);
        }
        // Before the window's own commands, which show what these prepare.
        let mut first = f.device.create_command_encoder(&Default::default());
        self.begin.watch(&mut first, frame as u64 + 1);
        self.began.push(None);
        let own = [Some(first.finish()), r.uploads(), Some(encoder.finish())];
        let mut own: Vec<_> = own.into_iter().flatten().collect();
        if let Some(steps) = &self.steps {
            let marks = steps.each_ref().map(|clock| {
                let mut e = f.device.create_command_encoder(&Default::default());
                clock.watch(&mut e, frame as u64 + 1);
                e.finish()
            });
            let [first, last] = marks;
            own.insert(0, first);
            own.push(last);
        }
        f.queue.submit(own);

        self.sharp = info.sharp;
        self.busy = !info.sharp
            || self.board.moving()
            || writes
            || self.coming.is_some()
            || self.crowd.is_some()
            || self.recorder.is_some()
            || match self.script {
                Script::None => false,
                // The window only rests once the recording runs.
                Script::Replay { start, .. } => !self.args.rest || start.is_none(),
                Script::Run { .. } => true,
            }
            || self.tail > 0;
        self.submitted.push(Instant::now());
        if let Some(w) = &self.warmer {
            if self.busy {
                w.stop();
            } else {
                w.rest(r.resident(), KEEP_WARM);
            }
        }
        row.estimate = r.estimate();
        row.missing = info.missing;
        row.sharp = info.sharp;
        row.zoom = self.board.cam.zoom;
        row.points = self.board.live_points();
        row.update_ms = f.update_ms;
        row.cpu = row.start.elapsed();
        shared.log.rows.push(row);

        let recorded = self.recorder.as_mut().and_then(Recorder::take_if_done);
        if let (Some(trace), Some(path)) = (&recorded, &self.args.record) {
            trace.save(path)?;
            println!("recorded {} events in {}", trace.0.len(), path.display());
        }
        if recorded.is_some() || self.tail > TAIL {
            if let Some(path) = &self.args.log {
                shared.log.save(path)?;
            }
            if self.args.check {
                self.check(f, &mut r)?;
            }
            std::process::exit(0);
        }
        *slot.borrow_mut() = Some(r);
        Ok(())
    }

    /// The cached picture must be the one that the strokes give when they are all drawn directly.
    fn check(&self, f: &Frame<'_, State>, r: &mut TileRenderer) -> anyhow::Result<()> {
        let mut picture = |cached: bool| -> anyhow::Result<Vec<u8>> {
            r.cached = cached;
            r.draw_into(desk::texture(f.device, f.format, f.size));
            // The curves are made beside this, which takes its time on a slow computer.
            let from = Instant::now();
            while from.elapsed() < Duration::from_secs(60) {
                let mut encoder = f.device.create_command_encoder(&Default::default());
                let sharp = r.prepare(self.board.cam, &mut encoder)?.sharp;
                let view = r.target().context("target")?.view.clone();
                r.paint(&mut encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                a: 0.0,
                                ..wgpu::Color::WHITE
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                }));
                f.queue
                    .submit(r.uploads().into_iter().chain([encoder.finish()]));
                r.target().context("target")?.finish();
                // Drawn directly, too, a stroke is coarser until its level has been built.
                if sharp {
                    return r.read_pixels();
                }
            }
            anyhow::bail!("the picture never became sharp")
        };
        let (tiles, direct) = (picture(true)?, picture(false)?);
        let pixels = || tiles.chunks_exact(4).zip(direct.chunks_exact(4));
        let off = |a: &[u8], b: &[u8]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
        let visible = pixels().filter(|(a, _)| a[..3] != [255; 3]).count();
        let wrong = pixels().filter(|(a, b)| off(a, b) > 8).count();
        // The first few, to find the cause.
        let places = pixels().enumerate().filter(|(_, (a, b))| off(a, b) > 100);
        for (i, (a, b)) in places.take(5) {
            let w = f.size.0 as usize;
            println!("  at {},{}: tiles {a:?}, direct {b:?}", i % w, i / w);
        }
        println!(
            "check at {:.3}x: {} strokes, {visible} pixels drawn, largest difference {}, {wrong} above 8",
            self.board.cam.zoom,
            r.stroke_count(),
            pixels().map(|(a, b)| off(a, b)).max().unwrap_or(0),
        );
        Ok(())
    }
}

struct Shown(Rc<RefCell<Canvas>>);

impl Compositor<State> for Shown {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        if let Err(e) = self.0.borrow_mut().draw(f) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
    }

    fn animating(&self) -> bool {
        self.0.borrow().busy
    }

    #[cfg(not(target_os = "macos"))]
    fn features(&self) -> wgpu::Features {
        GpuClock::NEEDS
    }
}

/// By default macOS merges the moves of a fast mouse that arrive while a frame is being made.
#[cfg(target_os = "macos")]
fn deliver_every_move() {
    // SAFETY: a class method of NSEvent that takes a BOOL and returns nothing. This is the main
    // thread, and AppKit is loaded because the app links it.
    unsafe {
        let _: () = objc2::msg_send![objc2::class!(NSEvent), setMouseCoalescingEnabled: false];
    }
}

/// Started with a click, nobody would see what went wrong. Then it goes to a file.
fn keep_messages() -> anyhow::Result<()> {
    if std::io::stderr().is_terminal() {
        return Ok(());
    }
    let folder = system::log_folder().context("no home folder")?;
    // The Mac has one folder for the messages of all apps.
    let folder = if cfg!(target_os = "macos") {
        folder
    } else {
        folder.join("Denkink")
    };
    std::fs::create_dir_all(&folder)?;
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(folder.join("Denkink.log"))?;
    write_errors_to(file)?;
    let now = std::time::SystemTime::now();
    let seconds = now.duration_since(std::time::UNIX_EPOCH)?.as_secs();
    eprintln!(
        "started {} at {seconds} s, version {}",
        store::date(now),
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

#[cfg(unix)]
fn write_errors_to(file: std::fs::File) -> anyhow::Result<()> {
    use std::os::fd::AsRawFd as _;
    unsafe extern "C" {
        fn dup2(from: i32, to: i32) -> i32;
    }
    // SAFETY: both are open files, and 2 stays open afterwards.
    let result = unsafe { dup2(file.as_raw_fd(), 2) };
    anyhow::ensure!(result == 2, std::io::Error::last_os_error());
    Ok(())
}

#[cfg(windows)]
fn write_errors_to(file: std::fs::File) -> anyhow::Result<()> {
    use std::os::windows::io::IntoRawHandle as _;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    // SAFETY: the file is open, and stays so until the app ends, because nobody closes it any more.
    unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle())) }?;
    Ok(())
}

/// Started from a terminal, it writes there. Windows does not do that by itself for an app with a window.
#[cfg(windows)]
fn write_to_terminal() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE,
    };
    // SAFETY: both only ask, or do nothing if there is no terminal. What is written to somewhere else stays there.
    unsafe {
        if !GetStdHandle(STD_ERROR_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null()) {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// What a later start of the app was given, which has ended at once: a drawing or an invitation. On the Mac the system does
/// that, see `on_open_files`.
#[cfg(not(target_os = "macos"))]
fn on_open_args(state: &mut State, later: rune::LaunchArgs, tx: &mut Tx) {
    let words = later
        .args
        .iter()
        .filter(|a| !a.to_string_lossy().starts_with("--"));
    let paths = words.filter(|a| !a.to_string_lossy().contains("://"));
    let there = |a: &std::ffi::OsString| {
        later
            .cwd
            .as_ref()
            .map_or_else(|| PathBuf::from(a), |f| f.join(a))
    };
    let paths: Vec<PathBuf> = paths.map(there).filter(|p| p.is_file()).collect();
    if !paths.is_empty() {
        on_open_files(state, &paths, tx);
    }
    if let Some(open) = FRONT.get() {
        open();
    }
}

/// Brings the window to the front.
#[cfg(not(target_os = "macos"))]
static FRONT: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

fn main() -> anyhow::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|w| w == "mcp") {
        return mcp::run(&words[1..]);
    }
    #[cfg(windows)]
    write_to_terminal();
    #[cfg_attr(target_os = "macos", expect(unused_mut))]
    let mut args = Args::parse()?;
    // There is one window for all drawings of a person. If it is open already, it has got what was in the arguments.
    #[cfg(not(target_os = "macos"))]
    let given = {
        // So the desktop knows which windows belong to what was installed.
        rune::set_app_id("app.denkink");
        let _ = rune::set_app_icon(include_bytes!("../linux/icons/denkink.png").as_slice());
        rune::url_schemes(&["denkink"]);
        if args.keeps_drawings() && !rune::single_instance("app.denkink") {
            return Ok(());
        }
        // An invitation is no drawing, and a link of the app comes back from Rune.
        let is_link = |p: &PathBuf| p.to_string_lossy().contains("://");
        args.file = args.file.filter(|p| !is_link(p));
        args.file.take_if(|p| people::is_invitation(p))
    };
    // Tests and recordings are read where they were started.
    if args.keeps_drawings()
        && let Err(e) = keep_messages()
    {
        eprintln!("no log file: {e:#}");
    }
    if !args.table.is_empty() {
        let load = |p: &PathBuf| {
            let name = p.file_stem().unwrap_or_default().to_string_lossy().into();
            Ok((name, Trace::load(p)?))
        };
        let traces: Vec<_> = args.table.iter().map(load).collect::<anyhow::Result<_>>()?;
        smooth::table(&traces);
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    deliver_every_move();
    let shared = state().0;
    #[cfg(not(target_os = "macos"))]
    if let Some(i) = given {
        shared.borrow_mut().invitation = Some(i);
    }
    let title = match &args.record {
        Some(p) => format!("Recording {}: 20 s from the first press", p.display()),
        None => TITLE.into(),
    };
    {
        let mut s = shared.borrow_mut();
        s.pad.wanted = args.pad;
        s.by_hand =
            args.keeps_drawings() || args.trying && args.run.is_none() && args.replay.is_none();
        s.title = title.clone();
        s.shown_title = title.clone();
        s.store = if args.trying && s.by_hand {
            // Everything works as always, but in a folder that the system clears one day.
            let folder = format!("denkink-try-{}", std::process::id());
            Some(Store::new(std::env::temp_dir().join(folder)))
        } else {
            let folder = Store::default_folder().filter(|_| args.keeps_drawings());
            folder.map(Store::new)
        };
        s.pad.share = args.pad_size.unwrap_or(PAD_SHARE);
    }
    #[cfg(target_os = "macos")]
    {
        let shared = shared.clone();
        pad::mac::watch(move |fingers, shape| on_touch(&shared, Instant::now(), fingers, shape));
        pad::mac::watch_pressure();
    }
    let (encoded, presented) = (shared.clone(), shared.clone());
    let queue = args.queue.unwrap_or(2);
    let canvas = Rc::new(RefCell::new(Canvas::new(args, shared)?));
    CANVAS.with(|c| *c.borrow_mut() = Some(canvas.clone()));
    let mut spec = AppSpec::new(title, WINDOW, state, view);
    spec.setup = Some(setup);
    spec.poll = Some(poll);
    // It is the same on every desktop, so there is only one title.
    let bar = rune::Titlebar::new(controls::STRIP).own_frame(true);
    let app = App::new(spec);
    #[cfg(not(target_os = "macos"))]
    let app = {
        let front = app.handle();
        let _ = FRONT.set(Box::new(move || front.open()));
        app.on_open_args(on_open_args).on_window(|w| {
            let w = w.clone();
            let _ = here::CALL.set(Box::new(move || w.flash(true)));
        })
    };
    app.titlebar(bar)
        .frame_latency(queue)
        .on_window_event(on_event)
        .on_open_files(on_open_files)
        .on_open_url(on_open_url)
        .on_close(save_at_the_end)
        .on_quit(save_at_the_end)
        .on_frame_encoded(move |f| encoded.borrow_mut().log.encoded(f))
        .on_frame_presented(move |p| presented.borrow_mut().log.presented(p))
        .compositor(Shown(canvas))
        .run();
    Ok(())
}
