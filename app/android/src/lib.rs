//! Denkink in the hand: a phone, and fingers. What a drawing is, and how others take part in it, is in `denkink_core`.
//! Here is only what is different: how fingers draw, controls within reach of a thumb, and an app that the system may
//! end at any moment.
//!
//! It also runs in a window on the Mac, where the mouse is one finger: `cargo run -p denkink-android --example phone`.

mod bar;
mod canvas;
mod fingers;
#[cfg(test)]
mod shaders;
#[cfg(test)]
mod tests;

use canvas::{Canvas, Shown};
use denkink_core::board::{Act, Look};
use denkink_core::cursor::{ERASER, ERASERS_PT};
use denkink_core::doc::Doc;
use denkink_core::input::{Input, Tool};
use denkink_core::skin::Skin;
use denkink_core::store::{Store, TITLE};
use rune::{
    App, AppSpec, Color, Cx, Drag, El, Phase, TextEdit, TouchEvent, TouchPhase, Tx, Waker, el,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const SLOT: u32 = 1;
/// Points, of the ring around the finger.
const RING: f32 = 72.0;
/// Points: what a phone has, for the window on the Mac and for tests.
pub const PHONE: (f32, f32) = (385.0, 836.0);

/// What is open above the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// What the tool in use can be set to.
    Tool,
    Menu,
}

/// What the window and the canvas share.
#[derive(Default)]
struct Shared {
    queue: Vec<(Instant, Input)>,
    acts: Vec<Act>,
    fingers: fingers::Fingers,
    waker: Option<Waker>,
    /// The canvas has something new for the window.
    due: Arc<AtomicBool>,
    store: Option<Store>,
    /// Of the board, as the controls show it.
    look: Look,
    doc: Doc,
    /// A text that was opened, and the byte that the caret is before.
    opened: Option<(String, usize)>,
    /// Points.
    caret: Option<[f64; 2]>,
    open: Option<Open>,
    /// Something went wrong, in words for the person.
    note: Option<String>,
    scale: f64,
    /// Above, right, below and left of what the system does not cover, and how high the keyboard is. Points.
    safe: [f32; 4],
    keyboard: f32,
}

impl Shared {
    /// Asks for another picture.
    fn wake(&self) {
        self.due.store(true, Ordering::Relaxed);
        if let Some(w) = &self.waker {
            w();
        }
    }
}

type Link = Rc<RefCell<Shared>>;

struct State {
    link: Link,
    canvas: Rc<RefCell<Canvas>>,
    /// The text on the canvas. Its field cannot be seen: the letters are drawn on the canvas.
    text: TextEdit,
    /// What the canvas was told last.
    told: RefCell<(String, usize, usize)>,
}

thread_local! {
    /// The window makes its state with a plain function, which can only find it here.
    static BEGUN: RefCell<Option<(Link, Rc<RefCell<Canvas>>)>> = const { RefCell::new(None) };
}

fn state() -> State {
    let begun = BEGUN.with_borrow(Clone::clone);
    let (link, canvas) = begun.expect("the app has begun");
    State {
        link,
        canvas,
        text: TextEdit::default(),
        told: RefCell::default(),
    }
}

/// `folder`: where the drawings are.
fn begin(folder: PathBuf) -> Rc<RefCell<Canvas>> {
    let link = Link::default();
    link.borrow_mut().store = Some(Store::new(folder));
    link.borrow_mut().scale = 1.0;
    let canvas = Rc::new(RefCell::new(Canvas::new(link.clone())));
    // The system can begin a second time in the same process. Nothing of the first one is used again.
    BEGUN.set(Some((link, canvas.clone())));
    canvas
}

pub fn run(folder: PathBuf) {
    let canvas = begin(folder);
    let mut spec = AppSpec::new(TITLE, PHONE, state, view);
    spec.setup = Some(|s: &mut State, w| s.link.borrow_mut().waker = Some(w));
    spec.poll = Some(poll);
    App::new(spec)
        .on_focus(on_focus)
        .on_close(|s: &mut State, _| save(s))
        .on_quit(|s: &mut State, _| save(s))
        .compositor(Shown(canvas))
        .run();
}

/// Called when a thread or the canvas has woken the window. True asks for a frame.
fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let opened = s.link.borrow_mut().opened.take();
    if let Some((text, at)) = opened {
        let mut edit = TextEdit::new(text.clone());
        (edit.anchor, edit.focus) = (at, at);
        s.text = edit;
        *s.told.borrow_mut() = (text, at, at);
        tx.focus_when_shown("typing", false);
    }
    s.link.borrow().due.swap(false, Ordering::Relaxed)
}

/// Not `El::on_window_focus`, which waits for the next picture: there may never be one.
fn on_focus(s: &mut State, here: bool, _: &mut Tx) {
    if !here {
        save(s);
    }
}

/// The app may be ended from now on, without another word.
fn save(s: &mut State) {
    if let Ok(mut c) = s.canvas.try_borrow_mut() {
        c.save_now();
    }
}

fn act(s: &State, a: Act) {
    let mut l = s.link.borrow_mut();
    l.acts.push(a);
    l.wake();
}

fn push(s: &State, e: Input) {
    let mut l = s.link.borrow_mut();
    l.queue.push((Instant::now(), e));
    l.wake();
}

fn on_touch(s: &mut State, e: TouchEvent, _: &mut Tx) -> bool {
    let at = [e.window_x, e.window_y].map(f64::from);
    finger(s, (e.id, e.phase), at, e.time);
    true
}

/// A mouse at a tablet, or in the window on the Mac: one finger.
fn on_drag(s: &mut State, d: &mut Drag, _: &mut Tx) {
    let phase = match d.phase {
        _ if d.cancelled => TouchPhase::Cancelled,
        Phase::Down => TouchPhase::Started,
        Phase::Move => TouchPhase::Moved,
        Phase::Up => TouchPhase::Ended,
    };
    finger(s, (u64::MAX, phase), [d.x, d.y].map(f64::from), d.time);
}

fn finger(s: &State, (id, phase): (u64, TouchPhase), at: [f64; 2], time: f64) {
    let mut l = s.link.borrow_mut();
    let l = &mut *l;
    // Whoever draws has seen enough of the panel.
    if phase == TouchPhase::Started && l.open.take().is_some() {
        l.wake();
    }
    let taps = l.look.typing
        || matches!(
            l.look.tool,
            Tool::Text | Tool::Card | Tool::Ask | Tool::Pipette
        );
    let now = Instant::now();
    let all = l.fingers.touch((id, phase), at, time, l.scale, taps);
    l.queue.extend(all.into_iter().map(|i| (now, i)));
    l.wake();
}

/// Tells the canvas what is in the field for typing.
fn tell_text(s: &State) {
    let now = (s.text.text.clone(), s.text.anchor, s.text.focus);
    let typing = s.link.borrow().look.typing && s.link.borrow().opened.is_none();
    if typing && now != *s.told.borrow() {
        act(s, Act::Type(now.0.clone(), now.1, now.2));
        *s.told.borrow_mut() = now;
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    tell_text(s);
    {
        let mut l = s.link.borrow_mut();
        (l.safe, l.keyboard) = (cx.safe_area(), cx.keyboard_inset());
    }
    let l = s.link.borrow();
    let [r, g, b, _] = l.look.shown([255; 4]);
    let canvas = rune::effect(SLOT)
        .key("canvas")
        .w_full()
        .h_full()
        .hit()
        .on_touch(on_touch)
        .on_drag(on_drag)
        .on_wheel(|s: &mut State, w: rune::WheelEvent, _| {
            push(s, Input::Scroll([w.dx, w.dy].map(f64::from)));
            true
        });
    let mut page = el()
        .w_full()
        .h_full()
        .fill(Color::srgba_u8(r, g, b, 255))
        .child(canvas);
    if let (true, Some([x, y])) = (l.look.typing, l.caret) {
        // Only for the keyboard. What is typed is drawn on the canvas.
        let field = rune::text_input(&s.text, rune::TextStyle::new(12.0, 400.0))
            .key("typing")
            .return_inserts_newline(true)
            .size(2.0, 14.0)
            .on_edit(|s: &mut State| &mut s.text);
        let field = el()
            .absolute(x as f32, y as f32 - 12.0)
            .size(2.0, 14.0)
            .opacity(0.01)
            .child(field);
        page = page.child(field);
    }
    page = page.children(ring(&l));
    page.children(bar::view(
        &l,
        cx.window_size().into(),
        Skin { dark: l.look.dusk },
    ))
}

/// Around the finger that draws, which hides what it does: how wide the line is, or what is erased.
fn ring(l: &Shared) -> Option<El> {
    let [x, y] = l.fingers.draws()?.map(|v| v as f32);
    let (width, color) = match l.look.tool {
        Tool::Brush => (l.look.width_pt(), l.look.shown(l.look.color)),
        Tool::Eraser => (ERASERS_PT[l.look.eraser], ERASER),
        _ => return None,
    };
    // Wider than a fingertip, or it would not be seen.
    let across = (width as f32).max(RING);
    let color = Color::srgba_u8(color[0], color[1], color[2], 150);
    let line = (width as f32 * 0.4).clamp(1.5, 5.0);
    let ring = el()
        .absolute(x - across / 2.0, y - across / 2.0)
        .size(across, across);
    Some(ring.key("ring").radius(across / 2.0).border(line, color))
}

/// Where drawings are kept: the app's own folder, which nobody else can read.
#[cfg(target_os = "android")]
fn start() {
    let folder = rune::android::files_dir().expect("the system has given a folder");
    run(folder.join("Denkink"));
}

#[cfg(target_os = "android")]
rune::android_main!(start);

/// `DenkinkActivity` calls this when it is made: the network needs the app's context to ask the system for the servers
/// of names.
///
/// # Safety
/// Only the virtual machine calls it, with an environment and a context of its own.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_local_denkink_DenkinkActivity_useContext(
    env: *mut jni::sys::JNIEnv,
    _: jni::sys::jobject,
    context: jni::sys::jobject,
) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut vm = std::ptr::null_mut();
        // SAFETY: the environment is valid during this call, and the new reference is never given back.
        unsafe {
            let f = &(**env).v1_2;
            if (f.GetJavaVM)(env, &raw mut vm) == 0 {
                let context = (f.NewGlobalRef)(env, context);
                denkink_core::link::use_context(vm.cast(), context.cast());
            }
        }
    });
}
