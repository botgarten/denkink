//! One window, one canvas, one brush.
//!
//! Draw with the left button. Move the canvas with two fingers or the right button, zoom by
//! pinching or with the wheel.
//!
//! U or Command-Z takes back the last stroke, with Shift it comes back. Drawings are saved on their
//! own. Command-S gives one a name and a place, Command-O opens one, Command-N starts a new one.
//!
//! V chooses strokes: draw around them or click one, then drag the frame, a corner or the knob above
//! it. Backspace deletes them, B goes back to the brush. 1 to 6 are colors, + and - the width, of
//! the chosen strokes or the brush.
//!
//! E erases every stroke that is touched. One sweep is one step for undoing.
//!
//! Command-C, X and V copy, cut and paste what is chosen, also from one drawing to another. It
//! comes out at the pointer, as large on the screen as it was. Command-A chooses everything.
//!
//! Other apps get a picture of what is copied. Shift-Command-E saves what is chosen, or everything,
//! as a PNG file.
//!
//! T turns the trackpad into a drawing pad and back, Escape also ends it: one finger draws where it
//! lies within the frame, two fingers move and zoom.
//!
//! stroke-app [FILE] [--strokes N] [--taper] [--log out.csv]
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
//!   --check           compares the last picture with the same strokes drawn directly

mod board;
mod controls;
mod cursor;
mod file;
mod input;
mod log;
mod pad;
mod picture;
mod select;
mod smooth;
mod store;
mod warm;

use anyhow::Context as _;
use backend_capsule::{Drawn, Shot, TileRenderer};
use bench_core::camera::{Camera, Cameras, Scenario};
use bench_core::{Stroke, WORLD_H, WORLD_W, workload};
use board::{Board, Look};
use controls::{Controls, Goes};
use input::{Input, Recorder, Tool, Trace};

use log::{GpuClock, Log, Row};
use picture::{Job, Painter, To, clipboard};
use rune::compose::{Compositor, Frame};
use rune::{
    App, AppSpec, Color, Cx, El, FileDialogOptions, FileDialogResult, LogicalKey, PointerGrab,
    PointerMode, Tx, Waker, WindowEvent, el,
};
use smooth::Filter;
use std::cell::RefCell;
use std::io::IsTerminal;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use store::{Picture, Store};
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
const HOME: Camera = Camera {
    center: [WORLD_W / 2.0, WORLD_H / 2.0],
    zoom: 1.0,
};
const TITLE: &str = "Strokes";
const PAD_TITLE: &str = "Drawing with the trackpad. Esc ends it";
const PAD_SHARE: f64 = 0.7;
/// Shape of a trackpad, until the first touch tells it.
const PAD_SHAPE: [f64; 2] = [1.6, 1.0];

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
                _ if !name.starts_with('-') && a.file.is_none() => a.file = Some(name.into()),
                _ => anyhow::bail!("unknown option {name}"),
            }
        }
        Ok(a)
    }

    /// Benchmarks and recordings do not touch anybody's drawings.
    fn keeps_drawings(&self) -> bool {
        let tests = self.record.is_some() || self.replay.is_some() || self.run.is_some();
        self.file.is_some() || !(tests || self.strokes > 0)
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
    commands: Vec<Command>,
    store: Option<Store>,
    painter: Option<Painter>,
    /// For the window's title: the drawing, or what went wrong.
    title: String,
    shown_title: String,
    look: Look,
    shown_look: Look,
    controls: Controls,
    /// Something is being drawn, moved or erased.
    pressed: bool,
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

struct State(Link);

thread_local! {
    /// The window makes its state with a plain function, which can only find it here.
    static SHARED: Link = Link::default();
    /// The renderer and the camera of the last frame, for saving when the app ends.
    static DRAWING: (Renderer, Rc<RefCell<Option<Camera>>>) = Default::default();
}

fn state() -> State {
    State(SHARED.with(Link::clone))
}

/// Called when a thread has woken the window. True asks for a frame.
fn poll(state: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut s = state.0.borrow_mut();
    // Not with a frame: there are none while another app covers the window, which is where a copied
    // picture is wanted.
    if let Some(p) = &mut s.painter
        && let Err(e) = p.receive()
    {
        s.title = format!("No picture: {e:#}");
    }
    if !s.pad.on && s.title != s.shown_title {
        s.shown_title = s.title.clone();
        tx.set_title(s.title.clone());
    }
    let new_look = s.look != s.shown_look;
    if new_look {
        s.shown_look = s.look;
        // At once, not only when the pointer moves.
        if !s.controls.over {
            tx.set_cursor(Some(cursor::of(s.look)));
        }
    }
    s.due.swap(false, Ordering::Relaxed) || new_look
}

/// The end of the window or the app: nothing drawn may be lost.
fn save_at_the_end(state: &mut State, _: &mut Tx) {
    let mut s = state.0.borrow_mut();
    if let Some(p) = &mut s.painter
        && let Err(e) = p.finish()
    {
        eprintln!("no picture: {e:#}");
    }
    let (r, cam) = DRAWING.with(Clone::clone);
    let (Some(store), Ok(mut r), Some(cam)) = (&mut s.store, r.try_borrow_mut(), *cam.borrow())
    else {
        return;
    };
    // Also without changes, for the view, but not for a drawing that is still empty.
    if let Some(r) = r.as_mut()
        && (store.path.exists() || store.has_changes())
        && let Err(e) = store.save_now(&picture(r, cam))
    {
        eprintln!("could not save {}: {e:#}", store.path.display());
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
    let (Some(store), Ok(mut r), Some(cam)) = (&mut s.store, r.try_borrow_mut(), *cam.borrow())
    else {
        return;
    };
    if let Some(r) = r.as_mut().filter(|_| store.has_changes() && !pressed) {
        store.save(picture(r, cam));
    }
}

fn picture(r: &mut TileRenderer, cam: Camera) -> Picture {
    Picture {
        strokes: r.document(),
        at: r.place().clone(),
        cam,
    }
}

fn title_of(path: &Path) -> String {
    path.file_stem()
        .map_or(TITLE.into(), |n| n.to_string_lossy().into())
}

fn setup(state: &mut State, waker: Waker) {
    state.0.borrow_mut().waker = Some(waker);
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
    let shared = state.0.borrow();
    let pad = &shared.pad;
    let window = cx.window_size().into();
    let files = shared.store.is_some();
    let controls = shared.controls.view(window, shared.look, pad.on, files);
    let page = el()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(cursor::canvas(SLOT, shared.look))
        .children(controls);
    if !pad.on {
        return page;
    }
    let [x, y, w, h] = pad.frame().map(|v| v as f32);
    page.child(
        el().size(w, h)
            .absolute(x, y)
            .radius(12.0)
            .border(1.0, rune::oklch(0.85, 0.0, 0.0)),
    )
}

/// What a finger on the trackpad does while it is a drawing pad.
fn on_touch(shared: &Link, fingers: &[pad::Finger], shape: [f64; 2]) {
    // AppKit can report touches while a frame is being made.
    let Ok(mut s) = shared.try_borrow_mut() else {
        return;
    };
    if !s.pad.on {
        return;
    }
    s.pad.shape = shape;
    if !fingers.is_empty() {
        s.pad.reports.push(Instant::now());
    }
    let (frame, scale) = (s.pad.frame(), s.pad.scale);
    let now = Instant::now();
    let events = s.pad.fingers.touch(now, fingers, frame.map(|v| v * scale));
    if events.is_empty() {
        return;
    }
    s.queue.extend(events.into_iter().map(|e| (now, e)));
    s.due.store(true, Ordering::Relaxed);
    if let Some(wake) = &s.waker {
        wake();
    }
}

fn use_pad(state: &mut State, on: bool, tx: &mut Tx) {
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
        tx.set_title(PAD_TITLE);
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
    if let Some(path) = paths.last() {
        ask(&state.0, Command::Open(path.clone()));
    }
}

/// The answer of a dialog. Nothing happens if it was cancelled.
fn chosen(shared: &Link, answer: FileDialogResult, c: fn(PathBuf) -> Command) {
    match answer {
        Ok(Some(path)) => ask(shared, c(path)),
        Ok(None) => {}
        Err(e) => {
            eprintln!("no dialog: {e}");
            shared.borrow_mut().title = format!("No dialog: {e}");
        }
    }
}

fn save_as(state: &mut State, tx: &mut Tx) {
    let mut options = dialog(&state.0);
    let name = state.0.borrow().title.clone();
    options.file_name = Some(format!("{name}.{}", store::EXTENSION));
    // Not next to the app's own files, where nobody would look for it.
    options.directory = None;
    tx.save_file(options, |s: &mut State, path, _| {
        chosen(&s.0, path, Command::SaveAs);
    });
}

fn save_picture(state: &mut State, tx: &mut Tx) {
    let name = state.0.borrow().title.clone();
    let options = FileDialogOptions {
        file_name: Some(format!("{name}.png")),
        ..Default::default()
    };
    tx.save_file(options.filter("PNG", &["png"]), |s: &mut State, path, _| {
        chosen(&s.0, path, Command::Picture);
    });
}

fn choose_file(state: &mut State, tx: &mut Tx) {
    tx.open_file(dialog(&state.0), |s: &mut State, path, _| {
        chosen(&s.0, path, Command::Open);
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
    let input = match c.as_str() {
        "c" => Some(Input::Copy),
        "x" => Some(Input::Cut),
        // While the trackpad is drawn on, the pointer stands still somewhere.
        "v" => Some(Input::Paste(!state.0.borrow().pad.on)),
        "a" => Some(Input::All),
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
        "s" | "o" | "e" if state.0.borrow().pad.on => {
            // A dialog needs the pointer.
            use_pad(state, false, tx);
            return on_shortcut(state, key, shift, tx);
        }
        "s" => save_as(state, tx),
        "e" if shift => save_picture(state, tx),
        "o" => choose_file(state, tx),
        _ => return false,
    }
    true
}

fn push(state: &State, e: Input) {
    state.0.borrow_mut().queue.push((Instant::now(), e));
}

/// True if the key means something.
fn on_key(state: &mut State, key: &LogicalKey, shift: bool, tx: &mut Tx) -> bool {
    let (on, look) = {
        let s = state.0.borrow();
        (s.pad.on, s.look)
    };
    if let LogicalKey::Character(c) = key {
        let input = match &*c.to_lowercase() {
            "v" => Some(Input::Use(Tool::Select)),
            "e" => Some(Input::Use(Tool::Eraser)),
            "b" => Some(Input::Use(Tool::Brush)),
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
    }
    let open = state.0.borrow().controls.open.is_some();
    match key {
        LogicalKey::Named(n) if n == "Escape" && open => {
            state.0.borrow_mut().controls.open = None;
        }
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

fn on_event(state: &mut State, e: &WindowEvent, tx: &mut Tx) -> bool {
    if let WindowEvent::Key(k) = e {
        let (m, key) = (k.mods, &k.logical_key);
        let undo =
            matches!(key, LogicalKey::Character(c) if matches!(&*c.to_lowercase(), "u" | "z"));
        // Holding the key down only repeats undoing.
        if !k.pressed || k.repeat && !undo || m.ctrl || m.alt {
            return false;
        }
        return if m.cmd {
            on_shortcut(state, key, m.shift, tx)
        } else {
            on_key(state, key, m.shift, tx)
        };
    }
    if matches!(e, WindowEvent::Focused(false) | WindowEvent::Occluded(true)) {
        save_when_left(&state.0);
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
    let mut s = state.0.borrow_mut();
    let (window, look, scale) = (s.pad.window.map(|v| v as f32), s.look, s.pad.scale);
    let points = match input {
        Input::Move(p) => Input::Move(p.map(|v| v / scale)),
        other => other,
    };
    let (goes, changed) = s.controls.route(points, window, look);
    // The canvas always knows where the pointer is, for zooming.
    if goes == Goes::Canvas || matches!(input, Input::Move(_)) {
        s.queue.push((Instant::now(), input));
    }
    let over = s.controls.over;
    drop(s);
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

struct Canvas {
    args: Args,
    shared: Link,
    r: Renderer,
    last_cam: Rc<RefCell<Option<Camera>>>,
    /// `Board::changes` when the store last heard of them.
    told: u64,
    board: Board,
    script: Script,
    recorder: Option<Recorder>,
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
    /// Frames since the script ended.
    tail: usize,
    sharp: bool,
    busy: bool,
    /// A thread will wake the window to see if something has to be saved.
    ticking: Flag,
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
        board.filter = args.smooth.unwrap_or(match by_hand {
            true => Filter::Line,
            false => Filter::None,
        });
        let (r, last_cam) = DRAWING.with(Clone::clone);
        Ok(Self {
            recorder: args.record.is_some().then(|| Recorder::new(RECORDING)),
            args,
            shared,
            r,
            last_cam,
            told: 0,
            board,
            script,
            clock: GpuClock::new(steps),
            begin: GpuClock::new(false),
            began: Vec::new(),
            steps: steps.then(|| [GpuClock::new(true), GpuClock::new(true)]),
            warmer: (warm > 0).then(|| Warmer::new(Duration::from_millis(warm))),
            free_at: None,
            submitted: Vec::new(),
            tail: 0,
            sharp: false,
            busy: true,
            ticking: Flag::default(),
        })
    }

    fn renderer(&self, f: &Frame<'_, State>) -> anyhow::Result<TileRenderer> {
        rune::gpu::register_wgsl_compiler();
        let ms = Duration::from_millis;
        let mut r = TileRenderer::new(512, [ms(4), ms(7)], 512 << 20);
        let texture = texture(f.device, f.format, f.size);
        r.init_on(wgpu_target::Target {
            device: f.device.clone(),
            queue: f.queue.clone(),
            view: texture.create_view(&Default::default()),
            texture,
            adapter: String::new(),
            width: f.size.0,
            height: f.size.1,
        })?;
        let mut strokes = workload::generate(self.args.strokes, 42, false);
        if self.args.taper {
            workload::taper(&mut strokes);
        }
        r.load(&strokes);
        Ok(r)
    }

    fn open(&mut self, path: &Path, r: &mut TileRenderer) -> anyhow::Result<()> {
        let d = file::read(path)?;
        r.open(d.strokes, &d.at)?;
        self.board.reset(d.cam);
        Ok(())
    }

    /// What was asked for with the keyboard, and saving on its own.
    fn keep(&mut self, shared: &mut Shared, r: &mut TileRenderer, f: &Frame<'_, State>) {
        let Some(store) = &mut shared.store else {
            return;
        };
        let scale = self.board.scale;
        let mut paint = |strokes: Vec<Drawn>, shot: Option<Shot>, to| {
            let shot = shot.context("there is nothing to be seen")?;
            let (due, waker) = (shared.due.clone(), shared.waker.clone());
            let painter = shared.painter.get_or_insert_with(|| {
                Painter::new(move || {
                    due.store(true, Ordering::Relaxed);
                    waker.iter().for_each(|w| w());
                })
            });
            painter.start(Job {
                strokes,
                shot,
                device: f.device.clone(),
                queue: f.queue.clone(),
                format: f.format,
                scale,
                to,
            });
            anyhow::Ok(())
        };
        if std::mem::take(&mut self.board.copied) {
            let seen = Some((r.place(), self.board.cam.zoom));
            let to = To::Clipboard(clipboard::count());
            let strokes = self.board.clip().to_vec();
            let shot = Shot::new(&strokes, seen);
            if let Err(e) = paint(strokes, shot, to) {
                eprintln!("no picture of the copy: {e:#}");
            }
        }
        for c in std::mem::take(&mut shared.commands) {
            // The drawing that is left, or the one that goes on elsewhere, is saved first.
            let changed = store.has_changes() || self.board.changes != self.told;
            let result = match &c {
                Command::SaveAs(_) | Command::Picture(_) => Ok(()),
                Command::Save => store.save_now(&picture(r, self.board.cam)),
                _ if changed => store.save_now(&picture(r, self.board.cam)),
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
                    store.use_file(store.unused());
                    r.load(&[]);
                    self.board.reset(HOME);
                    Ok(())
                }
                // Undoing and the view stay as they are.
                Command::Open(path) if path == store.path => Ok(()),
                Command::Open(path) => {
                    self.open(&path, r)?;
                    store.use_file(path);
                    store.remember()
                }
                Command::SaveAs(mut path) => {
                    path.set_extension(store::EXTENSION);
                    let old = std::mem::replace(&mut store.path, path);
                    let saved = store.save_now(&picture(r, self.board.cam));
                    if saved.is_err() {
                        store.path = old;
                    }
                    saved
                }
            });
            self.told = self.board.changes;
            shared.title = match result {
                Ok(()) => title_of(&store.path),
                Err(e) => format!("That did not work: {e:#}"),
            };
            shared.due.store(true, Ordering::Relaxed);
        }
        if let Some(Err(e)) = store.finished() {
            shared.title = format!("Not saved: {e:#}");
            shared.due.store(true, Ordering::Relaxed);
        }
        if self.board.changes != self.told {
            self.told = self.board.changes;
            store.note_change();
        }
        if store.due() && !self.board.drawing() {
            store.save(picture(r, self.board.cam));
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
        let size = [f.size.0, f.size.1].map(f64::from);
        if self.board.size != size {
            r.resize(f.size.0, f.size.1);
            self.board.size = size;
        }
        self.board.scale = f.rt.env().scale.into();

        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        shared.pad.scale = self.board.scale;
        self.board.pad = shared.pad.on;
        shared.pad.window = size.map(|v| v / self.board.scale);
        for (i, clock) in self.steps.iter().flatten().enumerate() {
            for (k, at) in clock.finished() {
                shared.log.rows[k as usize - 1].steps[i] = Some(at);
            }
        }
        for (k, at) in self.begin.finished() {
            self.began[k as usize - 1] = Some(at);
        }
        for (k, at) in self.clock.finished() {
            let i = k as usize - 1;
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

        let state = &mut *shared;
        if first_frame && let Some(store) = &mut state.store {
            let old = self.args.file.clone().or_else(|| store.last());
            state.title = title_of(&store.path);
            if let Some(path) = old {
                match self.open(&path, &mut r) {
                    Ok(()) => {
                        state.title = title_of(&path);
                        store.use_file(path);
                    }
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
        let frame = shared.log.rows.len();
        let mut events = std::mem::take(&mut shared.queue);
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
        for (at, e) in events {
            self.board.handle(at, e, &mut r)?;
        }
        shared.pressed = self.board.drawing();
        self.keep(&mut shared, &mut r, f);
        if self.board.look != shared.look {
            shared.look = self.board.look;
            // The window sees the pointer's new look.
            shared.due.store(true, Ordering::Relaxed);
            if let Some(wake) = &shared.waker {
                wake();
            }
        }
        self.board.travel(&mut r);
        self.board.show_live(&mut r)?;
        *self.last_cam.borrow_mut() = Some(self.board.cam);

        let mut encoder = f.device.create_command_encoder(&Default::default());
        let info = r.prepare(self.board.cam, &mut encoder)?;
        self.clock.watch(f.encoder, frame as u64 + 1);
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == SLOT {
                r.paint(pass);
            }
        });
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
            || self.board.drawing()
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
            r.draw_into(texture(f.device, f.format, f.size));
            for _ in 0..1000 {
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

fn texture(d: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Compositor<State> for Canvas {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        if let Err(e) = self.draw(f) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
    }

    fn animating(&self) -> bool {
        self.busy
    }
}

/// By default macOS merges the moves of a fast mouse that arrive while a frame is being made.
fn deliver_every_move() {
    // SAFETY: a class method of NSEvent that takes a BOOL and returns nothing. This is the main
    // thread, and AppKit is loaded because the app links it.
    unsafe {
        let _: () = objc2::msg_send![objc2::class!(NSEvent), setMouseCoalescingEnabled: false];
    }
}

/// Started from the Finder, nobody would see what went wrong. Then it goes to a file.
fn keep_messages() -> anyhow::Result<()> {
    if std::io::stderr().is_terminal() {
        return Ok(());
    }
    let home = PathBuf::from(std::env::var_os("HOME").context("no home folder")?);
    let folder = home.join("Library/Logs");
    std::fs::create_dir_all(&folder)?;
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(folder.join("Strokes.log"))?;
    unsafe extern "C" {
        fn dup2(from: i32, to: i32) -> i32;
    }
    // SAFETY: both are open files, and 2 stays open afterwards.
    let result = unsafe { dup2(file.as_raw_fd(), 2) };
    anyhow::ensure!(result == 2, std::io::Error::last_os_error());
    let now = std::time::SystemTime::now();
    let seconds = now.duration_since(std::time::UNIX_EPOCH)?.as_secs();
    eprintln!(
        "started {} at {seconds} s, version {}",
        store::date(now),
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse()?;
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
    deliver_every_move();
    let shared = state().0;
    let title = match &args.record {
        Some(p) => format!("Recording {}: 20 s from the first press", p.display()),
        None => TITLE.into(),
    };
    {
        let mut s = shared.borrow_mut();
        s.pad.wanted = args.pad;
        s.title = title.clone();
        s.shown_title = title.clone();
        s.store = Store::default_folder()
            .filter(|_| args.keeps_drawings())
            .map(Store::new);
        s.pad.share = args.pad_size.unwrap_or(PAD_SHARE);
    }
    #[cfg(target_os = "macos")]
    {
        let shared = shared.clone();
        pad::mac::watch(move |fingers, shape| on_touch(&shared, fingers, shape));
    }
    let (encoded, presented) = (shared.clone(), shared.clone());
    let queue = args.queue.unwrap_or(2);
    let canvas = Canvas::new(args, shared)?;
    let mut spec = AppSpec::new(title, WINDOW, state, view);
    spec.setup = Some(setup);
    spec.poll = Some(poll);
    App::new(spec)
        .frame_latency(queue)
        .on_window_event(on_event)
        .on_open_files(on_open_files)
        .on_close(save_at_the_end)
        .on_quit(save_at_the_end)
        .on_frame_encoded(move |f| encoded.borrow_mut().log.encoded(f))
        .on_frame_presented(move |p| presented.borrow_mut().log.presented(p))
        .compositor(canvas)
        .run();
    Ok(())
}
