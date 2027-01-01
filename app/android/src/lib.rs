//! Denkink in the hand: a phone, and fingers. What a drawing is, and how others take part in it, is in `denkink_core`.
//! Here is only what is different: how fingers draw, controls within reach of a thumb, and an app that the system may
//! end at any moment.
//!
//! It also runs in a window on the Mac, where the mouse is one finger: `cargo run -p denkink-android --example phone`.

mod asking;
mod bar;
mod canvas;
mod desk;
mod drawings;
mod find;
mod fingers;
mod opens;
mod people;
#[cfg(test)]
mod shaders;
#[cfg(target_os = "android")]
mod system;
mod talking;
#[cfg(test)]
mod tests;
mod thought;

use bench_core::Id;
use canvas::{Canvas, Shown};
use denkink_core::around;
use denkink_core::board::{Act, GRIP_PT, Look, Scene};
use denkink_core::contacts::Contacts;
use denkink_core::doc::Doc;
use denkink_core::gallery::Gallery;
use denkink_core::input::{Input, Tool};
use denkink_core::library::Library;
use denkink_core::link::Invitation;
use denkink_core::people::{self as people_seen, Order};
use denkink_core::picture::Painter;
use denkink_core::script::{Retyped, shown};
use denkink_core::search::Search;
use denkink_core::session::Session;
use denkink_core::skin::Skin;
use denkink_core::store::{Store, TITLE};
use desk::{Arrived, CAME, Command};
use rune::{
    App, AppSpec, Color, ColorScheme, Cx, Drag, El, Haptic, ImpactStrength, Phase, Share, TextEdit,
    TouchEvent, TouchPhase, Tx, Waker, el,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const SLOT: u32 = 1;
/// Points: what a phone has, for the window on the Mac and for tests.
pub const PHONE: (f32, f32) = (385.0, 836.0);

/// What is open above the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// What the tool in use can be set to.
    Tool,
    /// The wheel for any color.
    Colors,
    /// A photo or a picture.
    Picture,
    Menu,
    Layers,
    Places,
    Search,
    People,
    /// All drawings, over the whole window.
    Drawings,
}

/// Whose name is being written.
#[derive(Clone, Debug, PartialEq)]
enum Naming {
    Drawing(PathBuf),
    Layer(Id),
    Place(usize),
    /// How others see the one here.
    Me,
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
    /// The system says that nothing should move that does not have to.
    calm: bool,
    store: Option<Store>,
    /// Of the board, as the controls show it.
    look: Look,
    doc: Doc,
    /// A text that was opened, and the bytes that what is marked ends before, the caret last.
    opened: Option<(String, [usize; 2])>,
    /// Where a finger finds the ends of what is marked. Points.
    ends: Option<[[f64; 2]; 2]>,
    /// What others have written in the text that is typed here.
    retyped: Option<Retyped>,
    /// Points.
    caret: Option<[f64; 2]>,
    open: Option<Open>,
    /// Where any color can be chosen.
    wheel: denkink_core::wheel::Wheel,
    naming: Option<Naming>,
    commands: Vec<Command>,
    /// The same from other threads, which read files.
    arrived: Arc<Mutex<Vec<Arrived>>>,
    painter: Option<Painter>,
    gallery: Gallery,
    /// What to do with this drawing? True: whether it is really to be deleted.
    asked: Option<(PathBuf, bool)>,
    /// A picture of the drawing that the painter makes, to be sent once it is there.
    sends: Option<PathBuf>,
    session: Option<Session>,
    /// Who lets a program think along there.
    thinks: Option<thought::Visit>,
    people: people_seen::Seen,
    orders: Vec<Order>,
    /// What the system says to the wish to use the microphone or the camera.
    answers: Arc<Mutex<Vec<(talking::Device, bool)>>>,
    /// Whether the camera may be used to take a photo now.
    may_photo: Arc<Mutex<Option<bool>>>,
    /// Whose face was made large.
    large: Option<u16>,
    /// Where they are kept, and they themselves.
    keeps: Option<PathBuf>,
    contacts: Option<Contacts>,
    /// Where to go once the own copy of that drawing is open.
    goes_to: Option<Invitation>,
    others: Scene,
    search: Search,
    /// Knows the other drawings, since the first search.
    library: Option<Library>,
    /// What the search was told last. None: it has to look again.
    asks: Option<String>,
    /// The search is on. The canvas has to hear of it when that ends, however it does.
    searches: bool,
    /// Something went wrong, in words for the person.
    note: Option<String>,
    /// When something was copied here, in ms since 1970.
    copied: Option<u64>,
    /// How often a line became a neat shape, and what the hand has felt of that.
    snaps: [u32; 2],
    /// A drawing is on its way.
    opens: Option<denkink_core::opens::Opens>,
    /// The place that was visited last.
    place: Option<Id>,
    scale: f64,
    /// Above, right, below and left of what the system does not cover, and how high the keyboard is. Points.
    safe: [f32; 4],
    keyboard: f32,
    /// What nothing covers while one types: its upper left and lower right corner. Points.
    free: [[f64; 2]; 2],
}

impl Shared {
    fn show(&mut self, what: Open) {
        self.close();
        self.open = Some(what);
        self.wake();
    }

    fn close(&mut self) {
        (self.open, self.naming, self.asked) = (None, None, None);
        if std::mem::take(&mut self.searches) {
            // The view stays where the search has led.
            self.acts.push(Act::EndSearch(true));
        }
        self.wake();
    }

    /// The place that was visited last, if it is still there.
    fn at_place(&self) -> Option<usize> {
        self.doc.marks.iter().position(|m| Some(m.id) == self.place)
    }

    fn go_to_place(&mut self, i: usize) {
        self.place = self.doc.marks.get(i).map(|m| m.id);
        self.acts.push(Act::GoToMark(i));
        self.wake();
    }

    /// To wake the window from another thread.
    fn waking(&self) -> impl Fn() + Send + Sync + 'static {
        let (due, waker) = (self.due.clone(), self.waker.clone());
        move || {
            due.store(true, Ordering::Relaxed);
            waker.iter().for_each(|w| w());
        }
    }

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
    /// A name, while it is written.
    name: TextEdit,
    /// What is looked for.
    find: TextEdit,
    /// A question to agents that is not sent yet, and for whom it is.
    question: TextEdit,
    to: Vec<String>,
    /// The system draws the time and its buttons for dark paper. None: nobody has told it anything.
    dusk: Option<bool>,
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
        name: TextEdit::default(),
        find: TextEdit::default(),
        question: TextEdit::default(),
        to: Vec::new(),
        dusk: None,
    }
}

/// `folder`: where the drawings are.
fn begin(folder: PathBuf) -> Rc<RefCell<Canvas>> {
    let link = Link::default();
    {
        let mut l = link.borrow_mut();
        l.people.name = people_seen::name_in(&folder);
        l.keeps = Some(private(&folder));
        (l.store, l.scale) = (Some(Store::new(folder)), 1.0);
    }
    let canvas = Rc::new(RefCell::new(Canvas::new(link.clone())));
    // The system can begin a second time in the same process. Nothing of the first one is used again.
    BEGUN.set(Some((link, canvas.clone())));
    canvas
}

/// Asks the system, and that the person if it is the first time.
#[cfg(target_os = "android")]
use system::may_use;

#[cfg(target_os = "android")]
use system::photo;

/// Only the phone has an app for that.
#[cfg(not(target_os = "android"))]
fn photo() -> bool {
    #[cfg(test)]
    tests::PHOTOS.set(tests::PHOTOS.get() + 1);
    cfg!(test)
}

/// Asks whether the camera may be used, and then lets the system's app take a photo. The answer can come long after that.
fn take_photo(s: &State) {
    let (may, wake) = {
        let mut l = s.link.borrow_mut();
        l.open = None;
        l.wake();
        (l.may_photo.clone(), l.waking())
    };
    may_use(talking::Device::Camera, move |yes| {
        *may.lock().expect("an answer") = Some(yes);
        wake();
    });
}

/// The window on the Mac is only for looking at it, and tests ask nobody.
#[cfg(not(target_os = "android"))]
fn may_use(_: talking::Device, done: impl FnOnce(bool) + Send + 'static) {
    done(true);
}

/// People can talk in it, and see each other.
#[cfg(target_os = "android")]
fn with_devices(s: Session) -> Session {
    s.with_sound(Box::new(system::sound))
        .with_sight(system::camera())
}

#[cfg(not(any(target_os = "android", test)))]
fn with_devices(s: Session) -> Session {
    s.with_sound(Box::new(denkink_core::talk::device))
        .with_sight(denkink_core::face::camera())
}

/// No test opens what is really there.
#[cfg(test)]
fn with_devices(s: Session) -> Session {
    s.with_sound(Box::new(tests::sound))
        .with_sight(Arc::new(|_| anyhow::bail!("there is no camera in a test")))
}

/// Two phones with the same identity would be in each other's way, so it is where Android makes no backup of.
fn private(folder: &Path) -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(own) = folder.parent().and_then(Path::parent) {
        return own.join("no_backup");
    }
    folder.into()
}

pub fn run(folder: PathBuf) {
    let canvas = begin(folder);
    let mut spec = AppSpec::new(TITLE, PHONE, state, view);
    spec.setup = Some(|s: &mut State, w| s.link.borrow_mut().waker = Some(w));
    spec.poll = Some(poll);
    App::new(spec)
        .on_focus(on_focus)
        .on_open_url(on_open_url)
        .on_close(|s: &mut State, _| save(s))
        .on_quit(|s: &mut State, _| save(s))
        .compositor(Shown(canvas))
        .run();
}

/// Called when a thread or the canvas has woken the window. True asks for a frame.
fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let opened = s.link.borrow_mut().opened.take();
    if let Some((text, [from, at])) = opened {
        let mut edit = TextEdit::new(text.clone());
        (edit.anchor, edit.focus) = (from, at);
        s.text = edit;
        *s.told.borrow_mut() = (text, from, at);
        tx.focus_when_shown("typing", false);
    }
    {
        // Only if everything from the field is there already, or it would be lost.
        let (l, told) = (&mut *s.link.borrow_mut(), &mut *s.told.borrow_mut());
        let edit = &mut s.text;
        let field = Retyped::fits(edit, told);
        let types = l.acts.iter().any(|a| matches!(a, Act::Type(..)));
        if let Some(new) = l.retyped.take_if(|_| field && !types) {
            l.acts.push(Act::Took(new.serial));
            new.put_into(edit);
            *told = (edit.text.clone(), edit.anchor, edit.focus);
            l.wake();
        }
    }
    let sends = s.link.borrow_mut().sends.take_if(|p| p.exists());
    if let Some(path) = sends {
        share(Share::new().title(TITLE).file(path), tx);
    }
    if s.link.borrow_mut().people.forget_said() {
        s.link.borrow().wake();
    }
    {
        let l = &mut *s.link.borrow_mut();
        if l.snaps[0] != l.snaps[1] {
            l.snaps[1] = l.snaps[0];
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
    }
    let dusk = s.link.borrow().look.dusk > 0.5;
    if s.dusk.replace(dusk) != Some(dusk) {
        tx.set_color_scheme(if dusk {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        });
    }
    s.link.borrow().due.swap(false, Ordering::Relaxed)
}

/// A drawing or an invitation. Android knows neither, so it gets to hear what it is. Otherwise other apps call it "bin".
fn send_file(path: &Path, tx: &mut Tx) {
    #[cfg(target_os = "android")]
    if system::send(path) {
        return;
    }
    share(Share::new().title(TITLE).file(path), tx);
}

fn share(what: Share, tx: &mut Tx) {
    tx.share(what, "more", |s: &mut State, done, _| {
        if let Err(e) = done {
            let mut l = s.link.borrow_mut();
            l.note = Some(format!("Not sent: {e}"));
            l.wake();
        }
    });
}

/// The system has opened a link of this app, or a file that another app has handed over, see `DenkinkActivity`.
fn on_open_url(s: &mut State, url: &str, _: &mut Tx) {
    if people::invited(s, url) {
        return;
    }
    // Only what was put there for it, and not whatever another app names.
    let name = url.strip_prefix("denkink://came/").unwrap_or("");
    let folder = s
        .link
        .borrow()
        .store
        .as_ref()
        .map(|k| k.folder().join(CAME));
    if let Some(f) = folder.filter(|_| !name.is_empty() && !name.contains(['/', '\\'])) {
        ask(s, Command::Came(f.join(name)));
    }
}

/// Not `El::on_window_focus`, which waits for the next picture: there may never be one.
fn on_focus(s: &mut State, here: bool, _: &mut Tx) {
    if here {
        // While the app was away, it slept.
        s.link
            .borrow()
            .contacts
            .iter()
            .for_each(Contacts::look_again);
    } else {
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
    if let Act::GoToMark(i) = a {
        l.place = l.doc.marks.get(i).map(|m| m.id);
    }
    l.acts.push(a);
    l.wake();
}

fn ask(s: &State, c: Command) {
    let mut l = s.link.borrow_mut();
    l.commands.push(c);
    l.wake();
}

fn begin_naming(s: &mut State, what: Naming, old: &str, tx: &mut Tx) {
    s.name = TextEdit::new(old.to_string());
    (s.name.anchor, s.name.focus) = (0, old.len());
    let mut l = s.link.borrow_mut();
    (l.asked, l.naming) = (None, Some(what));
    l.wake();
    tx.focus_when_shown("name", false);
}

fn end_naming(s: &mut State, _: &mut Tx) {
    let name = s.name.text.trim().to_string();
    let what = s.link.borrow_mut().naming.take();
    match what {
        Some(Naming::Drawing(path)) if !name.is_empty() => ask(s, Command::Rename(path, name)),
        Some(Naming::Layer(id)) if !name.is_empty() => act(s, Act::NameLayer(id, name)),
        Some(Naming::Place(i)) if !name.is_empty() => act(s, Act::NameMark(i, name)),
        Some(Naming::Me) => {
            let l = &mut *s.link.borrow_mut();
            l.people.name = denkink_core::session::clean_name(&name);
            let kept = l
                .store
                .as_ref()
                .map(|k| people_seen::keep_name(k.folder(), &l.people.name));
            if let Some(Err(e)) = kept {
                l.note = Some(format!("The name is not kept: {e:#}"));
            }
        }
        _ => {}
    }
    s.link.borrow().wake();
}

/// To write a name into.
fn field(edit: &TextEdit, skin: Skin) -> El {
    rune::text_input(edit, rune::tok::type_::BODY)
        .key("name")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .single_line()
        .px(8.0)
        .py(8.0)
        .radius(8.0)
        .fill(skin.quiet())
        .on_edit(|s: &mut State| &mut s.name)
}

fn push(s: &State, e: Input) {
    let mut l = s.link.borrow_mut();
    l.queue.push((Instant::now(), e));
    l.wake();
}

/// Somebody turns the wheel.
fn on_wheel(s: &mut State, look: &Look, d: &Drag) {
    let l = &mut *s.link.borrow_mut();
    if let Some(ink) = l.wheel.drag(look, d) {
        // Only the last one of a picture is seen.
        l.queue.pop_if(|e| matches!(e.1, Input::Ink(_)));
        l.queue.push((Instant::now(), ink));
    }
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
    if phase == TouchPhase::Started && l.open.is_some() {
        l.close();
    }
    let taps = l.look.typing
        || matches!(
            l.look.tool,
            Tool::Text | Tool::Card | Tool::Ask | Tool::Pipette
        );
    // An end of what is marked goes with the finger.
    let near = |e: &[f64; 2]| (e[0] - at[0]).hypot(e[1] - at[1]) < GRIP_PT;
    let taps = taps && !l.ends.iter().flatten().any(near);
    let now = now();
    let all = l.fingers.touch((id, phase), at, time, l.scale, taps);
    l.queue.extend(all.into_iter().map(|i| (now, i)));
    if let Some(next) = l.fingers.turned() {
        turn(l, next);
    }
    l.wake();
}

#[cfg(not(test))]
fn now() -> Instant {
    Instant::now()
}

/// By the clock of the frames, which goes faster in a test.
#[cfg(test)]
fn now() -> Instant {
    tests::NOW.get().unwrap_or_else(Instant::now)
}

/// What another app has copied.
enum Pasted {
    Nothing,
    /// They come on their own, as if they were shared.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Files,
    Text(String),
    /// There is no picture on the clipboard, only where it is.
    OnlyAddress,
}

#[cfg(target_os = "android")]
use system::paste as copied_elsewhere;

/// The window on the Mac has no such clipboard. A test says what is there.
#[cfg(not(target_os = "android"))]
fn copied_elsewhere(since: u64) -> Pasted {
    #[cfg(test)]
    if let Some((_, p)) = tests::COPIED.take().filter(|c| c.0 > since) {
        return p;
    }
    let _ = since;
    Pasted::Nothing
}

#[cfg(target_os = "android")]
use system::notices;

/// They are a file in the app for Android.
#[cfg(not(target_os = "android"))]
fn notices() -> bool {
    false
}

fn millis() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as u64)
}

/// Whatever was copied last: here, or in another app.
fn paste(s: &mut State) {
    let copied = s.link.borrow().copied;
    match copied_elsewhere(copied.unwrap_or(0)) {
        Pasted::Files => {}
        Pasted::Text(t) => {
            let invited = people::invited_to(&mut s.link.borrow_mut(), &t);
            if !invited {
                act(s, Act::PasteText(t, false));
            }
        }
        Pasted::OnlyAddress => {
            let note = "The other app has only copied the address of that picture. Share it with Denkink instead.";
            s.link.borrow_mut().note = Some(note.into());
        }
        Pasted::Nothing if copied.is_some() => push(s, Input::Paste(false)),
        Pasted::Nothing => {
            let l = &mut *s.link.borrow_mut();
            desk::say(l, "Nothing was copied yet.".into());
        }
    }
    s.link.borrow().wake();
}

/// To the next place or the one before, and says which one it is.
fn turn(l: &mut Shared, next: bool) {
    match l.doc.mark_beside(l.at_place(), next) {
        Some(to) => {
            let marks = &l.doc.marks;
            let words = format!("{} · {} of {}", marks[to].name, to + 1, marks.len());
            l.go_to_place(to);
            desk::say(l, words);
        }
        None => desk::say(
            l,
            "There are no places yet. Remember one below ⋯, Places.".into(),
        ),
    }
}

/// Tells the canvas what is in the field for typing.
fn tell_text(s: &State) {
    let now = shown(&s.text);
    let typing = s.link.borrow().look.typing && s.link.borrow().opened.is_none();
    if typing && now != *s.told.borrow() {
        act(s, Act::Type(now.0.clone(), now.1, now.2));
        *s.told.borrow_mut() = now;
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    tell_text(s);
    find::step(s);
    {
        let mut l = s.link.borrow_mut();
        (l.safe, l.keyboard) = (cx.safe_area(), cx.keyboard_inset());
        l.calm = cx.system_reduced_motion();
        l.free = bar::free(&l, cx.window_size().into(), &s.text);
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
    if l.open.is_some() || l.naming.is_some() || l.look.typing || l.look.chosen {
        // The way back ends what is open before it leaves the app.
        page = page.on_back_gesture(|s: &mut State, e, _| {
            if e == rune::BackGestureEvent::Committed {
                go_back(s);
            }
            true
        });
    }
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
    let skin = Skin { dark: l.look.dusk };
    page = page.children(around::on_paper(
        &l.others,
        None,
        false,
        |s: &State, group| act(s, Act::CloseWord(group)),
        skin,
    ));
    if asking::shows(&l) {
        page = page.children(l.others.ask_at.map(|at| asking::place(at, skin)));
    }
    page = page.children(bar::view(s, &l, cx.window_size().into(), skin));
    if let Some(o) = &l.opens {
        let t = o.since.elapsed().as_secs_f64();
        let (window, paper) = (cx.window_size().into(), Color::srgba_u8(r, g, b, 255));
        page = page.child(denkink_core::logo::opens(
            &o.name, window, paper, skin, t, o.first,
        ));
    }
    page
}

/// The text is done. One that says something to an agent is sent with that.
fn end_typing(s: &mut State, _: &mut Tx) {
    // With its last letters, however fast they came.
    tell_text(s);
    let asks = s.link.borrow().look.asks;
    if asks && around::is_said(&s.text.text, &s.link.borrow().others) {
        act(s, Act::Ask);
    } else {
        act(s, Act::EndTyping);
    }
}

/// Puts the name of an agent where one writes, or takes the place of one that has begun there.
fn ask_whom(s: &mut State, name: &str, tx: &mut Tx) {
    if denkink_core::board::is_told(&s.text.text, &[name.to_string()]) {
        return;
    }
    if around::fitting(&s.text, &s.link.borrow().others, false).is_empty() {
        around::begin_name(&mut s.text);
    }
    around::complete(&mut s.text, name);
    tell_text(s);
    // A field that gets another text from here loses the keys.
    tx.focus_when_shown("typing", false);
}

fn go_back(s: &mut State) {
    let mut l = s.link.borrow_mut();
    if l.naming.take().is_some() || l.asked.take().is_some() {
        l.wake();
    } else if l.open.is_some() {
        l.close();
    } else {
        l.queue.push((Instant::now(), Input::Leave));
        l.wake();
    }
}

/// Where drawings are kept: the app's own folder, which nobody else can read.
#[cfg(target_os = "android")]
fn start() {
    denkink_core::photo::DRAW_EMOJI.set(system::emoji).ok();
    let folder = rune::android::files_dir().expect("the system has given a folder");
    run(folder.join("Denkink"));
}

#[cfg(target_os = "android")]
rune::android_main!(start);
