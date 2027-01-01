//! Uses the whole app with fingers, without a window and without a phone.

use super::*;
use backend_capsule::Drawn;
use denkink_core::settings::Nib;
use denkink_core::store::title_of;
use rune::{Env, Runtime};
use std::path::Path;
use std::time::Duration;

/// As large as a phone's glass, in pixels, but coarser, so that the tests do not take long.
/// `PHONE_SCALE`: as fine as a certain phone, to run on it.
static TEST_SCALE: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| set("PHONE_SCALE", 1.0));

fn set<T: std::str::FromStr>(name: &str, or: T) -> T {
    let v = std::env::var(name).ok();
    v.and_then(|v| v.parse().ok()).unwrap_or(or)
}

thread_local! {
    /// So many photos were asked for.
    pub static PHOTOS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(crate) struct Phone {
    pub rt: Runtime<State>,
    pub time: f64,
    size: (f32, f32),
    begun: Instant,
}

/// The same phone when it lies, with the camera at the left and the buttons of the system at the right.
const LIES: (f32, f32) = (842.0, 388.0);
const LIES_SAFE: [f32; 4] = [49.0, 49.0, 0.0, 49.0];

impl Phone {
    pub fn new(folder: &Path) -> Self {
        Self::held(folder, PHONE, [32.0, 0.0, 20.0, 0.0])
    }

    fn held(folder: &Path, size: (f32, f32), safe: [f32; 4]) -> Self {
        begin(folder.into());
        let mut rt = Runtime::new(state(), view, size, Env::new(true, *TEST_SCALE as f32));
        rt.set_safe_area(safe);
        rt.frame(0.0);
        let mut p = Self {
            rt,
            time: 0.0,
            size,
            begun: Instant::now(),
        };
        p.frames(3);
        p
    }

    pub fn link(&self) -> Link {
        self.rt.state.link.clone()
    }

    pub fn canvas(&self) -> Rc<RefCell<Canvas>> {
        self.rt.state.canvas.clone()
    }

    /// As the window does it: first what the canvas has to do, then the picture of the controls.
    pub fn frame(&mut self) {
        self.time += 1.0 / 120.0;
        let now = self.begun + Duration::from_secs_f64(self.time);
        NOW.set(Some(now));
        let (canvas, link) = (self.canvas(), self.link());
        let size = [self.size.0, self.size.1].map(|v| f64::from(v) * *TEST_SCALE);
        canvas
            .borrow_mut()
            .without_window(&mut link.borrow_mut(), size, *TEST_SCALE, now);
        self.rt.update(|s, tx| {
            poll(s, 0.0, tx);
        });
        self.rt.frame(self.time);
    }

    pub fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.frame());
    }

    pub fn touch(&mut self, id: u64, phase: TouchPhase, [x, y]: [f64; 2]) {
        self.rt.touch(id, phase, x as f32, y as f32, self.time);
        self.frame();
    }

    pub fn draw(&mut self, way: &[[f64; 2]]) {
        self.touch(1, TouchPhase::Started, way[0]);
        for w in way.windows(2) {
            for k in 1..=8 {
                let t = f64::from(k) / 8.0;
                let at = [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                self.touch(1, TouchPhase::Moved, at);
            }
        }
        self.touch(1, TouchPhase::Ended, way[way.len() - 1]);
        self.frames(2);
    }

    pub fn tap(&mut self, at: [f64; 2]) {
        self.touch(1, TouchPhase::Started, at);
        self.touch(1, TouchPhase::Ended, at);
        self.frames(3);
    }

    /// A button of the controls.
    pub fn press(&mut self, key: &str) {
        let Some((x, y)) = self.rt.find(key) else {
            panic!("there is no {key}");
        };
        self.tap([x.into(), y.into()]);
    }

    pub fn strokes(&self) -> Vec<Drawn> {
        self.canvas().borrow_mut().strokes()
    }

    pub fn look(&self) -> Look {
        self.canvas().borrow().board.look
    }

    /// A table with agents, as if somebody else had it: there is none of their own on a phone.
    fn meet(&mut self, names: &[&str]) {
        self.canvas().borrow_mut().board.calls = true;
        act(&self.rt.state, Act::OpenTable);
        self.frames(2);
        for n in names {
            self.canvas().borrow_mut().board.hire(n);
        }
        self.frames(3);
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            let mods = rune::Mods::default();
            let key = rune::Key::Text(c.to_string());
            self.rt.key(rune::KeyEvent { key, mods });
            self.frame();
        }
        self.frames(2);
    }

    /// The canvas without the controls, as it was drawn last.
    pub fn pixels(&self) -> Vec<u8> {
        self.canvas().borrow().pixels()
    }
}

/// A microphone in which it is quiet, and a loudspeaker that nobody hears.
pub(crate) fn sound(mic: bool) -> anyhow::Result<denkink_core::talk::Device> {
    let spec = rune::VoiceSpec::new(48_000, 1).muted(!mic);
    let (voice, mic, speaker) = rune::Voice::open_fake(spec, &rune::FakeVoice::new())?;
    voice.start();
    Ok(denkink_core::talk::Device::Both(voice, mic, speaker))
}

pub(crate) fn folder(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("denkink-phone-{}-{name}", std::process::id()));
    std::fs::remove_dir_all(&f).ok();
    f
}

#[test]
fn a_finger_draws_and_two_take_back() {
    let folder = folder("draws");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [200.0, 420.0], [320.0, 300.0]]);
    assert_eq!(p.strokes().len(), 1);
    p.draw(&[[60.0, 500.0], [320.0, 500.0]]);
    assert_eq!(p.strokes().len(), 2);
    let tap = |p: &mut Phone, n: u64| {
        let at = |i: u64| [100.0 + 60.0 * i as f64, 400.0];
        (0..n).for_each(|i| p.touch(i, TouchPhase::Started, at(i)));
        (0..n).for_each(|i| p.touch(i, TouchPhase::Ended, at(i)));
        p.frames(3);
    };
    tap(&mut p, 2);
    assert_eq!(p.strokes().len(), 1);
    tap(&mut p, 2);
    assert_eq!(p.strokes().len(), 0);
    tap(&mut p, 3);
    assert_eq!(p.strokes().len(), 1);
    std::fs::remove_dir_all(folder).ok();
}

/// What is below two fingers stays below them, whatever they do.
#[test]
fn the_canvas_sticks_to_two_fingers() {
    let folder = folder("sticks");
    let mut p = Phone::new(&folder);
    let world = |p: &Phone, at: [f64; 2]| {
        let c = p.canvas();
        let b = &c.borrow().board;
        [0, 1].map(|i| (at[i] * *TEST_SCALE - b.size[i] / 2.0) / b.cam.zoom + b.cam.center[i])
    };
    p.touch(1, TouchPhase::Started, [100.0, 300.0]);
    p.touch(2, TouchPhase::Started, [200.0, 300.0]);
    // Far enough apart that it zooms from now on.
    p.touch(2, TouchPhase::Moved, [230.0, 300.0]);
    // Moves wait for the next picture.
    p.frame();
    let (mut a, mut b) = ([100.0, 300.0], [230.0, 300.0]);
    let before = [world(&p, a), world(&p, b)];
    let far = |v: [[f64; 2]; 2]| (v[0][0] - v[1][0]).hypot(v[0][1] - v[1][1]);
    for i in 0..40 {
        a = [a[0] - 1.5, a[1] + f64::from(i % 3)];
        p.touch(1, TouchPhase::Moved, a);
        b = [b[0] + 2.0, b[1] + f64::from(i % 3)];
        p.touch(2, TouchPhase::Moved, b);
    }
    p.frame();
    let after = [world(&p, a), world(&p, b)];
    // They turn a little against each other, which the canvas does not.
    for i in 0..2 {
        assert!(far([before[i], after[i]]) < 0.5, "{before:?} {after:?}");
    }
    assert!(p.canvas().borrow().board.cam.zoom > 1.8);
    p.touch(1, TouchPhase::Ended, a);
    p.touch(2, TouchPhase::Ended, b);
    assert!(p.strokes().is_empty());
    std::fs::remove_dir_all(folder).ok();
}

#[test]
fn tools_are_chosen_with_the_thumb() {
    let folder = folder("tools");
    let mut p = Phone::new(&folder);
    // The first press chooses a tool, the second one shows what it can be set to.
    p.press("brush");
    p.press("marker");
    assert_eq!(p.look().nib, Nib::Marker);
    p.press("color-2");
    p.press("width-4");
    let look = p.look();
    assert_eq!((look.width, look.color), (4, look.palette()[2]));
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    // The panel has gone with the first line.
    assert!(p.rt.find("marker").is_none());
    p.press("eraser");
    assert_eq!(p.look().tool, Tool::Eraser);
    p.draw(&[[200.0, 200.0], [200.0, 400.0]]);
    assert!(p.strokes().is_empty());
    p.press("undo");
    assert_eq!(p.strokes().len(), 1);
    p.press("select");
    p.tap([200.0, 300.0]);
    assert!(p.look().chosen);
    p.press("delete");
    assert!(p.strokes().is_empty());
    p.press("more");
    p.press("Dark paper");
    assert!(p.look().dark && p.rt.find("Dark paper").is_none());
    std::fs::remove_dir_all(folder).ok();
}

/// While something chosen is moved, the picture below it is made anew. Nobody may see that.
#[test]
fn nothing_flashes_when_it_is_moved() {
    for dark in [false, true] {
        let folder = folder(&format!("flash-{dark}"));
        let mut p = Phone::new(&folder);
        if dark {
            p.press("more");
            p.press("Dark paper");
            p.frames(60);
        }
        for i in 0..12 {
            let y = 200.0 + 40.0 * f64::from(i);
            p.draw(&[[40.0, y], [200.0, y + 60.0], [340.0, y]]);
        }
        p.press("select");
        // Beside the corner, which is a little round.
        p.tap([120.0, 230.0]);
        assert!(p.look().chosen);
        p.frames(60);
        let bright = |p: &Phone| {
            let px = p.pixels();
            let all: u64 = px.iter().map(|&v| u64::from(v)).sum();
            all as f64 / px.len() as f64
        };
        let before = bright(&p);
        p.touch(1, TouchPhase::Started, [120.0, 230.0]);
        let mut all = vec![bright(&p)];
        for i in 0..60 {
            p.touch(1, TouchPhase::Moved, [120.0 + f64::from(i), 230.0]);
            all.push(bright(&p));
        }
        p.touch(1, TouchPhase::Ended, [180.0, 230.0]);
        for _ in 0..30 {
            p.frame();
            all.push(bright(&p));
        }
        let far = all.iter().map(|v| (v - before).abs());
        assert!(far.fold(0.0, f64::max) < 1.0, "{dark}: {before} {all:.1?}");
        std::fs::remove_dir_all(folder).ok();
    }
}

/// What can be done with something is not in the way while that is moved, and comes back with a tap.
#[test]
fn a_move_folds_the_panel() {
    let folder = folder("folds");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    p.press("select");
    p.tap([200.0, 300.0]);
    assert!(p.rt.find("delete").is_some());
    p.touch(1, TouchPhase::Started, [200.0, 300.0]);
    p.touch(1, TouchPhase::Moved, [200.0, 340.0]);
    p.frames(2);
    assert!(p.rt.find("delete").is_none(), "in the way");
    p.touch(1, TouchPhase::Ended, [200.0, 340.0]);
    p.frames(3);
    assert!(p.look().chosen && p.rt.find("delete").is_none());
    p.tap([200.0, 340.0]);
    assert!(p.rt.find("delete").is_some());
    p.draw(&[[200.0, 340.0], [200.0, 300.0]]);
    assert!(p.rt.find("delete").is_none());
    p.press("select");
    assert!(p.look().chosen && p.rt.find("delete").is_some());
    std::fs::remove_dir_all(folder).ok();
}

/// Android ends an app without a word. What was drawn before it left the screen is there again.
#[test]
fn nothing_is_lost_when_the_app_is_ended() {
    let folder = folder("ended");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    // In the middle of the second line, a call comes.
    p.touch(1, TouchPhase::Started, [60.0, 500.0]);
    p.touch(1, TouchPhase::Moved, [160.0, 500.0]);
    p.rt.update(|s, tx| on_focus(s, false, tx));
    let note = p.link().borrow().note.clone();
    assert_eq!(note, None);
    let files = std::fs::read_dir(&folder).map(|d| d.count());
    assert!(files.is_ok_and(|n| n > 1), "nothing was saved");
    drop(p);
    let p = Phone::new(&folder);
    let note = p.link().borrow().note.clone();
    assert_eq!(note, None);
    assert_eq!(p.strokes().len(), 1);
    std::fs::remove_dir_all(folder).ok();
}

/// What is on the screen is inside of what the system leaves free, and a button is as large as a fingertip.
#[test]
fn a_thumb_can_hit_everything() {
    let folder = folder("thumb");
    let mut p = Phone::new(&folder);
    let all = |p: &mut Phone, keys: &[&str]| {
        for k in keys {
            let (x, y) = p.rt.find(k).unwrap_or_else(|| panic!("there is no {k}"));
            let half = bar::CELL / 2.0;
            let inside =
                x >= half && x <= PHONE.0 - half && y >= 32.0 + half && y <= PHONE.1 - 20.0 - half;
            assert!(inside, "{k} is at {x}, {y}");
        }
    };
    all(
        &mut p,
        &[
            "undo", "redo", "more", "brush", "eraser", "text", "arrow", "picture", "select", "hand",
        ],
    );
    p.press("brush");
    all(
        &mut p,
        &[
            "pen", "marker", "glow", "pressure", "pipette", "color-0", "color-5", "width-0",
            "width-5",
        ],
    );
    p.press("arrow");
    p.press("arrow");
    all(
        &mut p,
        &["whole-arrow", "dashed-arrow", "color-0", "width-5"],
    );
    p.press("dashed-arrow");
    p.frames(2);
    assert_eq!(p.look().dashed, Some(true));
    // A photo leaves the tool as it is.
    p.press("picture");
    all(&mut p, &["take-photo", "insert-picture"]);
    let before = PHOTOS.get();
    p.press("take-photo");
    p.frames(3);
    assert_eq!((PHOTOS.get() - before, p.look().tool), (1, Tool::Arrow));
    assert!(p.rt.find("take-photo").is_none());
    p.press("eraser");
    p.press("eraser");
    all(&mut p, &["whole", "parts", "eraser-0", "eraser-2"]);
    p.press("more");
    all(&mut p, &["Show everything", "Paste", "dots"]);
    std::fs::remove_dir_all(folder).ok();
}

/// A text is written where the finger was. While the keyboard is there, all of it can be seen, also a card, and then the
/// view is where it was.
#[test]
fn what_is_typed_stays_above_the_keyboard() {
    for (tool, at) in [
        ("text", [80.0, 700.0]),
        ("text", [340.0, 700.0]),
        ("card", [80.0, 690.0]),
        ("card", [300.0, 400.0]),
        ("card", [80.0, 150.0]),
    ] {
        let folder = folder(&format!("text-{tool}-{at:?}"));
        let mut p = Phone::new(&folder);
        let cam = |p: &Phone| p.canvas().borrow().board.cam;
        let from = cam(&p);
        p.press("text");
        if tool == "card" {
            // The second press shows what else it can be, and the third one hides that.
            for key in ["text", "card", "text"] {
                p.press(key);
            }
        }
        p.tap(at);
        assert!(p.look().typing);
        let sees = |p: &Phone, what: &str| {
            let (c, l) = (p.canvas(), p.link());
            let [a, b] = c.borrow().board.typed_pt().expect("a text");
            let [low, high] = l.borrow().free;
            let inside = (0..2).all(|i| a[i] >= low[i] - 0.5 && b[i] <= high[i] + 0.5);
            assert!(
                inside,
                "{tool} {at:?} {what}: {a:?} {b:?} in {low:?} {high:?}"
            );
        };
        for i in 1..=10 {
            p.rt.set_keyboard_inset(32.0 * i as f32);
            p.frames(1);
        }
        p.frames(3);
        sees(&p, "empty");
        assert!(p.link().borrow().free[1][1] < f64::from(PHONE.1) - 320.0 - 60.0);
        for c in "Hallo du".chars() {
            let mods = rune::Mods::default();
            let key = rune::Key::Text(c.to_string());
            p.rt.key(rune::KeyEvent { key, mods });
            p.frames(3);
        }
        sees(&p, "written");
        p.press("done");
        assert!(!p.look().typing);
        for i in (0..10).rev() {
            p.rt.set_keyboard_inset(32.0 * i as f32);
            p.frames(2);
        }
        let to = cam(&p);
        let far = |i: usize| (from.center[i] - to.center[i]).abs();
        assert!(
            far(0) < 0.01 && far(1) < 0.01,
            "{tool} {at:?}: {from:?} {to:?}"
        );
        let texts = p.strokes().into_iter().filter_map(|d| {
            let t = d.stroke().extra().text.clone()?;
            Some(t.content.to_string())
        });
        assert_eq!(texts.collect::<Vec<_>>().first().unwrap(), "Hallo du");
        std::fs::remove_dir_all(folder).ok();
    }
}

/// On a phone that lies, everything is at the sides, beside each other and as large as a finger, and nothing in the
/// middle. While one types, all of that makes room.
#[test]
fn a_phone_that_lies_keeps_its_middle_free() {
    let folder = folder("lies");
    // Also with a bar of the system below instead of at the side, which leaves less.
    for safe in [LIES_SAFE, [48.0, 0.0, 24.0, 40.0]] {
        let mut p = Phone::held(&folder, LIES, safe);
        let at = |p: &mut Phone, key: &str| {
            let at = p.rt.find(key);
            at.unwrap_or_else(|| panic!("there is no {key}"))
        };
        let left = ["brush", "eraser", "text", "arrow", "select", "hand"];
        let right = ["drawings", "people", "undo", "redo", "more"];
        for (keys, own) in [
            (&left[..], safe[3] + 42.0),
            (&right[..], LIES.0 - safe[1] - 42.0),
        ] {
            let mut last = safe[0] - 21.0;
            for k in keys {
                let (x, y) = at(&mut p, k);
                assert!((x - own).abs() < 1.0, "{k} is at {x}");
                assert!(
                    y - last >= 42.0 && y <= LIES.1 - safe[2] - 21.0,
                    "{k} is at {y}"
                );
                last = y;
            }
        }
        // What belongs to a tool is beside it.
        p.press("brush");
        if p.rt.find("pen").is_none() {
            p.press("brush");
        }
        for k in ["pen", "color-0", "width-0", "width-5"] {
            let (x, y) = at(&mut p, k);
            assert!((130.0..500.0).contains(&x), "{k} is at {x}");
            assert!(y > safe[0] + 24.0 && y < LIES.1 - safe[2] - 24.0);
        }
        p.press("more");
        assert!(at(&mut p, "Show everything").0 < LIES.0 - safe[1] - 80.0);
        p.press("more");
        // A text has some room, however little is left.
        p.press("text");
        p.tap([420.0, 330.0]);
        assert!(p.look().typing);
        for keyboard in [150.0, 230.0] {
            p.rt.set_keyboard_inset(keyboard);
            p.frames(5);
            assert!(p.rt.find("brush").is_none() && p.rt.find("more").is_none());
            let (_, y) = at(&mut p, "done");
            assert!(y < LIES.1 - keyboard - 24.0 && y > safe[0]);
            let [low, high] = p.link().borrow().free;
            assert!(
                high[1] - low[1] > 100.0 && high[0] - low[0] > 400.0,
                "{low:?} {high:?}"
            );
            let [a, b] = p.canvas().borrow().board.typed_pt().unwrap();
            assert!(a[1] >= low[1] - 0.5 && b[1] <= high[1] + 0.5);
        }
        p.press("done");
        p.rt.set_keyboard_inset(0.0);
        p.frames(3);
        assert!(p.rt.find("brush").is_some());
    }
    std::fs::remove_dir_all(folder).ok();
}

/// Only what changes something can be chosen: all cards have the same letters, and all questions look the same.
#[test]
fn a_tool_shows_only_what_belongs_to_it() {
    let folder = folder("kinds");
    let mut p = Phone::new(&folder);
    p.meet(&["scout"]);
    p.press("text");
    p.press("text");
    for (kind, colors, sizes) in [
        ("plain", true, true),
        ("card", true, false),
        ("ask", false, false),
    ] {
        p.press(kind);
        assert_eq!(p.rt.find("color-0").is_some(), colors, "{kind}");
        assert_eq!(p.rt.find("width-0").is_some(), sizes, "{kind}");
    }
    std::fs::remove_dir_all(folder).ok();
}

/// A question is written at the tools, and at the keyboard while that is there. Only when it is sent, it is on the
/// canvas: where one has pointed, or where nothing is yet.
#[test]
fn a_question_is_written_below_and_lands_on_the_canvas() {
    for (size, safe, keyboard, at) in [
        (PHONE, [32.0, 0.0, 20.0, 0.0], 320.0, [60.0, 500.0]),
        (LIES, LIES_SAFE, 210.0, [300.0, 220.0]),
    ] {
        let folder = folder(&format!("question-{keyboard}"));
        let mut p = Phone::held(&folder, size, safe);
        p.meet(&["scout", "otto"]);
        p.press("text");
        p.press("text");
        p.press("ask");
        p.tap(at);
        assert!(!p.look().typing);
        let place = p.link().borrow().others.ask_at.expect("a place");
        let tools = p.rt.find("brush").unwrap().1;
        let field = p.rt.find("question").expect("a field");
        if size == PHONE {
            assert!((40.0..80.0).contains(&(tools - field.1)));
        }
        p.press("question");
        p.rt.set_keyboard_inset(keyboard);
        p.frames(3);
        // The tools make room, so the field is right at the keyboard.
        assert!(p.rt.find("brush").is_none());
        let (_, y) = p.rt.find("question").unwrap();
        let left = size.1 - keyboard - y;
        assert!((24.0..60.0).contains(&left), "{left}");
        p.write("Was kostet das?");
        assert_eq!(p.rt.state.question.text, "Was kostet das?");
        // Nobody is named yet.
        p.press("ask-send");
        assert_eq!(p.strokes().len(), 0);
        p.press("to-otto");
        p.press("ask-send");
        assert_eq!(p.rt.state.question.text, "");
        p.rt.set_keyboard_inset(0.0);
        p.frames(3);
        let questions = p.link().borrow().others.questions.clone();
        let [q] = &questions[..] else {
            panic!("{questions:?}")
        };
        assert!(q.sent && q.to.len() == 1 && q.to[0].0 == "otto", "{q:?}");
        let [x, y, w, h] = q.area;
        assert!((x + 16.0 - place[0]).abs() < 1.0, "{q:?} {place:?}");
        assert!((y..y + h).contains(&place[1]) && w < 340.0, "{q:?}");
        // The next one goes beside it on its own. Whom one has chosen stays.
        assert_eq!(p.link().borrow().others.ask_at, None);
        // A second press would open the system's menu for pasting, which nobody closes here.
        p.rt.update(|_, tx| tx.focus_when_shown("question", false));
        p.frames(2);
        p.write("Und das?");
        p.press("ask-send");
        let all = p.link().borrow().others.questions.clone();
        assert_eq!(all.len(), 2);
        let [a, b] = [all[0].area, all[1].area];
        let apart = |i: usize| a[i] + a[i + 2] <= b[i] + 0.5 || b[i] + b[i + 2] <= a[i] + 0.5;
        if size == PHONE {
            assert!(apart(0) || apart(1), "{a:?} {b:?}");
        }
        // One step each.
        let n = p.strokes().len();
        p.press("undo");
        assert!(p.strokes().len() < n && !p.strokes().is_empty());
        std::fs::remove_dir_all(folder).ok();
    }
}

#[test]
fn a_question_knows_for_whom_it_is() {
    let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let said = |words: &str, to: &[&str], there: &[&str]| {
        crate::asking::said(words, &names(to), &names(there))
    };
    assert_eq!(said("Was?", &[], &["a"]).unwrap(), "@a Was?");
    assert_eq!(said("Was?", &[], &["a", "b"]), None);
    assert_eq!(said("Was?", &["all"], &["a", "b"]).unwrap(), "@all Was?");
    assert_eq!(said("@b was?", &["a"], &["a", "b"]).unwrap(), "@b was?");
    // Somebody who was chosen has gone.
    assert_eq!(said("Was?", &["c"], &["a", "b"]), None);
    assert_eq!(said("  ", &["a"], &["a", "b"]), None);
    assert_eq!(said("Was?", &["a"], &[]), None);
}

/// Somebody who moves the canvas while typing stays there, also when the keyboard has gone.
#[test]
fn a_view_that_is_chosen_while_typing_stays() {
    let folder = folder("stays");
    let mut p = Phone::new(&folder);
    p.press("text");
    p.tap([80.0, 700.0]);
    p.rt.set_keyboard_inset(320.0);
    p.frames(5);
    p.draw(&[[200.0, 300.0], [200.0, 380.0]]);
    p.frames(60);
    let cam = p.canvas().borrow().board.cam;
    p.press("done");
    p.rt.set_keyboard_inset(0.0);
    p.frames(5);
    assert_eq!(p.canvas().borrow().board.cam, cam);
    std::fs::remove_dir_all(folder).ok();
}

/// The files that are drawings.
fn files(folder: &Path) -> Vec<String> {
    let all = denkink_core::store::all(folder);
    all.iter()
        .map(|i| denkink_core::store::title_of(&i.path))
        .collect()
}

fn write(p: &mut Phone, text: &str) {
    for c in text.chars() {
        p.rt.key(rune::KeyEvent {
            key: rune::Key::Text(c.to_string()),
            mods: rune::Mods::default(),
        });
        p.frames(2);
    }
}

fn enter(p: &mut Phone) {
    p.rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::default(),
    });
    p.frames(4);
}

#[test]
fn drawings_are_made_named_opened_and_deleted() {
    let folder = folder("gallery");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    p.press("drawings");
    p.press("new");
    assert!(p.strokes().is_empty() && p.rt.find("gallery").is_none());
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    p.draw(&[[60.0, 400.0], [320.0, 400.0]]);
    p.press("drawings");
    assert_eq!(files(&folder).len(), 2);
    let at = |p: &Phone, title: &str| {
        let l = p.link();
        let l = l.borrow();
        let is = |i: &denkink_core::store::Item| denkink_core::store::title_of(&i.path) == title;
        l.gallery.items.iter().position(is).unwrap()
    };
    let i = at(&p, "Drawing 1");
    p.press(&format!("more-{i}"));
    p.press("rename");
    write(&mut p, "Boats");
    enter(&mut p);
    let mut now = files(&folder);
    now.sort();
    assert_eq!(now, ["Boats", "Drawing 2"]);
    let i = at(&p, "Boats");
    p.press(&format!("drawing-{i}"));
    assert_eq!(p.strokes().len(), 1);
    // The one that is open, after a question.
    p.press("drawings");
    let i = at(&p, "Boats");
    p.press(&format!("more-{i}"));
    p.press("delete");
    assert_eq!(files(&folder).len(), 2);
    p.press("delete-it");
    assert_eq!(files(&folder), ["Drawing 2"]);
    go_back(&mut p.rt.state);
    p.frames(3);
    assert!(p.rt.find("gallery").is_none());
    assert_eq!(p.strokes().len(), 2);
    std::fs::remove_dir_all(folder).ok();
}

/// A file of another app becomes a drawing of its own, a picture goes on the one that is open, and anything else only
/// leaves a message.
#[test]
fn files_from_elsewhere_come_in() {
    let (from, folder) = (folder("sender"), folder("receiver"));
    let mut p = Phone::new(&from);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    save(&mut p.rt.state);
    let path = p.link().borrow().store.as_ref().unwrap().path.clone();
    let mut p = Phone::new(&folder);
    let came = folder.join(CAME);
    std::fs::create_dir_all(&came).unwrap();
    let wait = |p: &mut Phone, done: &dyn Fn(&mut Phone) -> bool| {
        for _ in 0..400 {
            p.frame();
            if done(p) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never came: {:?}", p.link().borrow().note);
    };
    std::fs::copy(&path, came.join("Boats.strokes")).unwrap();
    p.rt.update(|s, tx| on_open_url(s, "denkink://came/Boats.strokes", tx));
    wait(&mut p, &|p| p.strokes().len() == 1);
    assert_eq!(files(&folder), ["Boats"]);
    std::fs::copy(&path, came.join("DOC-20261226-WA0004")).unwrap();
    p.rt.update(|s, tx| on_open_url(s, "denkink://came/DOC-20261226-WA0004", tx));
    wait(&mut p, &|_| files(&folder).contains(&"Drawing".to_string()));
    std::fs::remove_file(folder.join("Drawing.strokes")).unwrap();
    p.rt.update(|s, _| ask(s, Command::Open(folder.join("Boats.strokes"))));
    p.frames(5);
    let png = denkink_core::photo::encode(&[90; 40 * 30 * 4], 40, 30).unwrap();
    std::fs::write(came.join("a.png"), png).unwrap();
    p.rt.update(|s, tx| on_open_url(s, "denkink://came/a.png", tx));
    wait(&mut p, &|p| p.strokes().len() == 2);
    std::fs::write(came.join("b.strokes"), b"no drawing").unwrap();
    p.rt.update(|s, tx| on_open_url(s, "denkink://came/b.strokes", tx));
    wait(&mut p, &|p| p.link().borrow().note.is_some());
    assert_eq!(p.strokes().len(), 2);
    assert_eq!(std::fs::read_dir(&came).unwrap().count(), 0);
    // Nobody can name a file somewhere else.
    p.link().borrow_mut().note = None;
    for url in [
        "denkink://came/../Boats.strokes",
        "denkink://came/",
        "file:///etc/hosts",
    ] {
        p.rt.update(|s, tx| on_open_url(s, url, tx));
    }
    p.frames(5);
    assert!(p.link().borrow().note.is_none() && files(&folder) == ["Boats"]);
    for f in [from, folder] {
        std::fs::remove_dir_all(f).ok();
    }
}

/// One phone shares, the other comes in with the link, and both draw. Then one leaves and keeps a copy.
#[test]
fn two_phones_draw_together() {
    let (one, two) = (folder("host"), folder("guest"));
    let mut a = Phone::new(&one);
    a.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    let mut b = Phone::new(&two);
    let wait = |a: &mut Phone,
                b: &mut Phone,
                what: &str,
                done: &dyn Fn(&mut Phone, &mut Phone) -> bool| {
        for _ in 0..2000 {
            a.frame();
            b.frame();
            if done(a, b) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!(
            "{what}: {:?} {:?}",
            a.link().borrow().people,
            b.link().borrow().people
        );
    };
    a.press("people");
    a.press("people-Share this drawing");
    let invitation = |p: &Phone| {
        p.link()
            .borrow()
            .people
            .session
            .as_ref()
            .and_then(|s| s.invitation.clone())
    };
    wait(&mut a, &mut b, "an invitation", &|a, _| {
        invitation(a).is_some()
    });
    let link = invitation(&a).unwrap();
    // As long as the code is on the screen, nobody would have to knock.
    a.link().borrow_mut().close();
    a.frames(3);
    b.rt.update(|s, tx| on_open_url(s, &link, tx));
    b.frames(3);
    wait(&mut a, &mut b, "a knock", &|a, _| {
        a.rt.find("knock-yes").is_some()
    });
    a.press("knock-yes");
    wait(&mut a, &mut b, "the drawing", &|_, b| {
        b.strokes().len() == 1
    });
    b.draw(&[[60.0, 500.0], [320.0, 500.0]]);
    wait(&mut a, &mut b, "the line of the guest", &|a, _| {
        a.strokes().len() == 2
    });
    // A tap with two fingers takes back what was drawn here, not what the other one did.
    a.draw(&[[60.0, 600.0], [320.0, 600.0]]);
    wait(&mut a, &mut b, "the line of the host", &|_, b| {
        b.strokes().len() == 3
    });
    a.press("undo");
    wait(&mut a, &mut b, "undo", &|_, b| b.strokes().len() == 2);
    assert_eq!(a.link().borrow().others.count, 1);
    a.press("people");
    a.press("people-Stop sharing");
    wait(&mut a, &mut b, "the end", &|_, b| {
        b.link().borrow().session.is_none()
    });
    assert!(b.link().borrow().people.note.is_some());
    assert_eq!(b.strokes().len(), 2);
    b.draw(&[[60.0, 650.0], [320.0, 650.0]]);
    assert_eq!((a.strokes().len(), b.strokes().len()), (2, 3));
    for f in [one, two] {
        std::fs::remove_dir_all(f).ok();
    }
}

/// Lets the second phone into the drawing of the first one.
fn together(a: &mut Phone, b: &mut Phone) {
    let both = |a: &mut Phone, b: &mut Phone, what: &str, done: &dyn Fn(&Phone) -> bool| {
        for _ in 0..2000 {
            a.frame();
            b.frame();
            if done(a) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{what}: {:?}", a.link().borrow().people);
    };
    let invitation = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        let s = l.people.session.as_ref();
        s.and_then(|s| s.invitation.clone())
    };
    a.press("people");
    a.press("people-Share this drawing");
    both(a, b, "an invitation", &|a| invitation(a).is_some());
    let link = invitation(a).unwrap();
    a.link().borrow_mut().close();
    b.rt.update(|s, tx| on_open_url(s, &link, tx));
    both(a, b, "a knock", &|a| a.rt.find("knock-yes").is_some());
    a.press("knock-yes");
    both(a, b, "together", &|a| a.link().borrow().others.count == 1);
}

/// With somebody there one can turn on the microphone, and the other one sees that. If the camera does not work, one is
/// told, and it is off.
#[test]
fn two_phones_talk() {
    let (one, two) = (folder("talk-host"), folder("talk-guest"));
    let (mut a, mut b) = (Phone::new(&one), Phone::new(&two));
    a.frames(3);
    assert!(a.rt.find("mic").is_none());
    together(&mut a, &mut b);
    let until =
        |a: &mut Phone, b: &mut Phone, what: &str, done: &dyn Fn(&Phone, &Phone) -> bool| {
            for _ in 0..1000 {
                a.frame();
                b.frame();
                if done(a, b) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("{what}: {:?}", b.link().borrow().people);
        };
    let on = |p: &Phone, key: &str| p.rt.find(key).is_some();
    until(&mut a, &mut b, "the buttons", &|a, b| {
        on(a, "mic") && on(b, "camera")
    });
    let who = b.link().borrow().others.seats[0].who;
    let voice = format!("voice-{who}");
    assert!(!on(&b, &voice));
    let speaks = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.voices().is_some_and(|v| v.on)
    };
    a.press("mic");
    until(&mut a, &mut b, "the microphone", &|a, b| {
        speaks(a) && !speaks(b) && on(b, &voice)
    });
    // Whoever writes needs the room.
    b.press("text");
    b.tap([80.0, 300.0]);
    assert!(b.look().typing && !on(&b, "mic") && !on(&b, &voice));
    act(&b.rt.state, Act::EndTyping);
    b.frames(3);
    a.press("mic");
    until(&mut a, &mut b, "silence", &|a, b| {
        !speaks(a) && !on(b, &voice)
    });
    a.press("camera");
    until(&mut a, &mut b, "a word about the camera", &|a, _| {
        let l = a.link();
        let l = l.borrow();
        let shows = l.people.voices().is_some_and(|v| v.shows);
        !shows && l.note.as_ref().is_some_and(|n| n.contains("no camera"))
    });
    for f in [one, two] {
        std::fs::remove_dir_all(f).ok();
    }
}

/// Two write in the same text with the fields of their phones. Everybody sees every letter, also of a word that the
/// keyboard of the other one is still at, and that word is not disturbed.
#[test]
fn two_phones_write_in_one_text() {
    let (one, two) = (folder("write-host"), folder("write-guest"));
    let (mut a, mut b) = (Phone::new(&one), Phone::new(&two));
    let both = |a: &mut Phone,
                b: &mut Phone,
                what: &str,
                done: &dyn Fn(&mut Phone, &mut Phone) -> bool| {
        for _ in 0..2000 {
            a.frame();
            b.frame();
            if done(a, b) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let text = |p: &Phone| p.canvas().borrow().board.typed_text().map(String::from);
        let fields = [&a.rt.state.text.text, &b.rt.state.text.text];
        panic!("{what}: {:?} {:?} {fields:?}", text(a), text(b));
    };
    let invitation = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        let s = l.people.session.as_ref();
        s.and_then(|s| s.invitation.clone())
    };
    a.press("people");
    a.press("people-Share this drawing");
    both(&mut a, &mut b, "an invitation", &|a, _| {
        invitation(a).is_some()
    });
    let link = invitation(&a).unwrap();
    a.link().borrow_mut().close();
    b.rt.update(|s, tx| on_open_url(s, &link, tx));
    both(&mut a, &mut b, "a knock", &|a, _| {
        a.rt.find("knock-yes").is_some()
    });
    a.press("knock-yes");
    both(&mut a, &mut b, "together", &|a, _| {
        a.link().borrow().others.count == 1
    });
    a.press("text");
    a.tap([80.0, 250.0]);
    a.write("Milk");
    both(&mut a, &mut b, "the text", &|_, b| b.strokes().len() >= 4);
    // Every phone has its own view, so it is where the text is there.
    b.press("text");
    let at = {
        let all = b.strokes();
        let points = all.iter().flat_map(|d| d.stroke().points.iter());
        let (low, high) = points.fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| {
            (
                [0, 1].map(|i| l[i].min(p[i])),
                [0, 1].map(|i| h[i].max(p[i])),
            )
        });
        let (c, size) = (b.canvas(), [b.size.0, b.size.1].map(f64::from));
        let cam = c.borrow().board.cam;
        [0, 1].map(|i| {
            let middle = f64::from(low[i] + high[i]) / 2.0;
            (middle - cam.center[i]) * cam.zoom / *TEST_SCALE + size[i] / 2.0
        })
    };
    b.tap(at);
    assert_eq!(b.rt.state.text.text, "Milk");
    let end = b.rt.state.text.text.len();
    b.rt.update(|s, _| s.text.set_caret(end));
    b.frames(2);
    let typed = |p: &Phone, what: &str| {
        let c = p.canvas();
        c.borrow().board.typed_text() == Some(what)
    };
    // The keyboard is still at the word.
    b.rt.ime(rune::Ime::Preedit(" te".into(), Some((3, 3)), Vec::new()));
    both(&mut a, &mut b, "half a word", &|a, b| {
        typed(a, "Milk te") && typed(b, "Milk te") && a.rt.state.text.text == "Milk te"
    });
    a.rt.update(|s, _| s.text.set_caret(0));
    a.write("Buy ");
    both(&mut a, &mut b, "letters before it", &|a, b| {
        typed(a, "Buy Milk te") && typed(b, "Buy Milk te")
    });
    let word = |p: &Phone| p.rt.state.text.preedit().map(|w| w.0.to_string());
    assert_eq!(word(&b).as_deref(), Some(" te"));
    let caret = |p: &Phone| p.link().borrow().others.carets.clone();
    let there = [caret(&a), caret(&b)];
    assert!(there.iter().all(|c| c.len() == 1), "{there:?}");
    b.rt.ime(rune::Ime::Preedit(" tea".into(), Some((4, 4)), Vec::new()));
    b.frames(2);
    b.rt.ime(rune::Ime::Commit(" tea".into()));
    both(&mut a, &mut b, "the whole word", &|a, b| {
        let all = [a, b];
        let same =
            |p: &&mut Phone| typed(p, "Buy Milk tea") && p.rt.state.text.text == "Buy Milk tea";
        all.iter().all(same)
    });
    b.write("!");
    a.write("2 ");
    both(&mut a, &mut b, "both at once", &|a, b| {
        typed(a, "Buy 2 Milk tea!") && typed(b, "Buy 2 Milk tea!")
    });
    for p in [&b, &a] {
        act(&p.rt.state, Act::EndTyping);
    }
    both(&mut a, &mut b, "the end", &|a, b| {
        let n = |p: &Phone| p.strokes().len();
        !a.look().typing && !b.look().typing && n(a) == n(b)
    });
    for f in [one, two] {
        std::fs::remove_dir_all(f).ok();
    }
}

/// Once two have drawn together, one tap calls and one tap comes. Somebody who was removed has to knock again.
#[test]
fn contacts_come_together_with_one_tap_each() {
    let (one, two) = (folder("mia"), folder("ben"));
    let named = |f: &Path, name: &str| {
        std::fs::create_dir_all(f).unwrap();
        people_seen::keep_name(f, name).unwrap();
        Phone::new(f)
    };
    let (mut a, mut b) = (named(&one, "Mia"), named(&two, "Ben"));
    let wait = |a: &mut Phone, b: &mut Phone, what: &str, done: &dyn Fn(&Phone, &Phone) -> bool| {
        let since = Instant::now();
        while !done(a, b) {
            assert!(
                since.elapsed().as_secs() < 25,
                "{what}: {:?} {:?}",
                a.link().borrow().people,
                b.link().borrow().people
            );
            a.frame();
            b.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let known = |p: &Phone| p.link().borrow().people.contacts.clone();
    let there = |p: &Phone| known(p).all.first().is_some_and(|o| o.here);
    let joined = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        let s = l.people.session.as_ref();
        s.is_some_and(|s| !s.host && s.state == denkink_core::session::State::Joined)
    };
    let link_of = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.session.as_ref().and_then(|s| s.invitation.clone())
    };
    let alone = |p: &Phone| p.link().borrow().people.session.is_none();
    // The first time, with a link.
    a.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    a.press("people");
    a.press("people-Share this drawing");
    wait(&mut a, &mut b, "an invitation", &|a, _| {
        link_of(a).is_some()
    });
    let link = link_of(&a).unwrap();
    a.link().borrow_mut().close();
    a.frames(3);
    b.rt.update(|s, tx| on_open_url(s, &link, tx));
    b.frames(3);
    wait(&mut a, &mut b, "a knock", &|a, _| {
        a.link().borrow().people.asks().is_some()
    });
    assert!(
        known(&a).all.is_empty(),
        "whoever only knocks is no contact"
    );
    a.press("knock-yes");
    wait(&mut a, &mut b, "both there", &|a, b| {
        joined(b) && there(a) && there(b)
    });
    assert_eq!(
        (&*known(&a).all[0].name, &*known(&b).all[0].name),
        ("Ben", "Mia")
    );
    a.press("people");
    a.frames(3);
    a.press("people-Stop sharing");
    wait(&mut a, &mut b, "the end", &|a, b| alone(a) && alone(b));
    b.link().borrow_mut().close();
    // From now on a tap shares the drawing and calls, and another one comes.
    let ben = known(&a).all[0].id();
    a.press("people");
    a.press(&format!("contact-{ben}"));
    wait(&mut a, &mut b, "a call", &|_, b| known(b).call.is_some());
    b.frames(3);
    b.press("knock-no");
    wait(&mut a, &mut b, "a no", &|a, _| !known(a).all[0].invited);
    a.link().borrow_mut().note = None;
    a.press(&format!("contact-{ben}"));
    wait(&mut a, &mut b, "another call", &|_, b| {
        known(b).call.is_some()
    });
    b.frames(3);
    b.press("knock-yes");
    wait(&mut a, &mut b, "no knocking", &|a, b| {
        joined(b) && known(a).all[0].inside
    });
    assert!(a.link().borrow().people.asks().is_none() && known(&b).call.is_none());
    // Removed, he has to go, and with the same link he knocks.
    a.frames(3);
    let link = link_of(&a).unwrap();
    a.rt.update(|s, _| {
        let key = s.link.borrow().people.contacts.all[0].key;
        crate::people::order(
            s,
            Order::Contact(denkink_core::contacts::Order::Ask(Some(key))),
        );
    });
    a.frames(3);
    a.press("people-Remove");
    wait(&mut a, &mut b, "he is gone", &|a, b| {
        known(a).all.is_empty() && alone(b) && !there(b)
    });
    b.rt.update(|s, tx| on_open_url(s, &link, tx));
    b.frames(3);
    wait(&mut a, &mut b, "a knock again", &|a, _| {
        a.link().borrow().people.asks().is_some()
    });
    for f in [one, two] {
        std::fs::remove_dir_all(f).ok();
    }
}

/// A drawing that two have shared once goes on by itself whenever both have it open, with all that each of them has drawn
/// alone. Nobody presses anything for that.
#[test]
fn a_shared_drawing_goes_on_by_itself() {
    use denkink_core::session::State;
    let folders = [folder("again-mia"), folder("again-ben")];
    let named = |f: &Path, name: &str| {
        std::fs::create_dir_all(f).unwrap();
        people_seen::keep_name(f, name).unwrap();
        Phone::new(f)
    };
    let mut all = [named(&folders[0], "Mia"), named(&folders[1], "Ben")];
    let wait = |all: &mut [Phone; 2], what: &str, done: &dyn Fn(&mut [Phone; 2]) -> bool| {
        let since = Instant::now();
        while !done(all) {
            let seen = all.each_ref().map(|p| p.link().borrow().people.clone());
            assert!(since.elapsed().as_secs() < 25, "{what}: {seen:?}");
            all.iter_mut().for_each(Phone::frame);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let state = |p: &Phone| {
        p.link()
            .borrow()
            .people
            .session
            .as_ref()
            .map(|s| s.state.clone())
    };
    let path = |p: &Phone| p.link().borrow().store.as_ref().unwrap().path.clone();
    let open = |p: &mut Phone, path: &Path| {
        p.rt.update(|s, _| ask(s, Command::Open(path.into())));
        p.frames(3);
    };
    let new = |p: &mut Phone| {
        p.rt.update(|s, _| ask(s, Command::New));
        p.frames(3);
    };
    let line = |p: &mut Phone, y: f64| {
        // Not at the edges, where the buttons are.
        p.draw(&[[80.0, y], [300.0, y]]);
        p.frames(10);
    };
    let n = |p: &Phone| p.strokes().len();
    line(&mut all[0], 250.0);
    all[0].press("people");
    all[0].press("people-Share this drawing");
    let link_of = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.session.as_ref().and_then(|s| s.invitation.clone())
    };
    wait(&mut all, "an invitation", &|all| link_of(&all[0]).is_some());
    let link = link_of(&all[0]).unwrap();
    all[0].link().borrow_mut().close();
    all[0].frames(3);
    all[1].rt.update(|s, tx| on_open_url(s, &link, tx));
    wait(&mut all, "a knock", &|all| {
        all[0].link().borrow().people.asks().is_some()
    });
    all[0].frames(2);
    all[0].press("knock-yes");
    let together = |all: &mut [Phone; 2]| {
        let inside = |p: &Phone| {
            let l = p.link();
            let l = l.borrow();
            l.people
                .session
                .as_ref()
                .is_some_and(|s| s.inside.len() == 1)
        };
        state(&all[1]) == Some(State::Joined) && inside(&all[0])
    };
    wait(&mut all, "both in it", &together);
    all.iter().for_each(|p| p.link().borrow_mut().close());
    let paths = [path(&all[0]), path(&all[1])];
    // Ben has something else to do for a while, and draws on alone after that, before Mia notices.
    new(&mut all[1]);
    wait(&mut all, "he has gone", &|all| {
        all[0]
            .link()
            .borrow()
            .people
            .session
            .as_ref()
            .is_some_and(|s| s.inside.is_empty())
    });
    line(&mut all[0], 300.0);
    open(&mut all[1], &paths[1]);
    wait(&mut all, "he is back", &together);
    wait(&mut all, "what she has drawn", &|all| n(&all[1]) == 2);
    // Mia closes it. He hears of that, and goes on. So does she, in another window.
    new(&mut all[0]);
    wait(&mut all, "she has gone", &|all| state(&all[1]).is_none());
    let l = all[1].link();
    assert!(l.borrow().people.kept.is_some() && l.borrow().open.is_none());
    line(&mut all[1], 350.0);
    line(&mut all[1], 400.0);
    // His app begins anew in the meantime.
    save(&mut all[1].rt.state);
    all[1] = Phone::new(&folders[1]);
    assert_eq!((n(&all[1]), path(&all[1])), (3 + 1, paths[1].clone()));
    line(&mut all[1], 450.0);
    open(&mut all[0], &paths[0]);
    line(&mut all[0], 500.0);
    wait(&mut all, "both back in it", &together);
    wait(&mut all, "everything", &|all| {
        n(&all[0]) == 6 && n(&all[1]) == 6
    });
    // A call to somebody who has a copy leads to that, and not to another one.
    new(&mut all[1]);
    wait(&mut all, "he has gone again", &|all| {
        all[0]
            .link()
            .borrow()
            .people
            .session
            .as_ref()
            .is_some_and(|s| s.inside.is_empty())
    });
    let ben = all[0].link().borrow().people.contacts.all[0].id();
    all[0].press("people");
    all[0].press(&format!("contact-{ben}"));
    wait(&mut all, "a call", &|all| {
        all[1].link().borrow().people.contacts.call.is_some()
    });
    all[1].frames(2);
    all[1].press("knock-yes");
    wait(&mut all, "he has come", &together);
    assert_eq!(path(&all[1]), paths[1]);
    // A new name comes by itself, also to the drawings that are shared.
    all[0].link().borrow_mut().people.name = "Maria".into();
    let kept = |p: &Phone| p.link().borrow().people.kept.clone();
    wait(&mut all, "a new name", &|all| {
        kept(&all[1]) == Some(("Maria".into(), false))
    });
    // It is marked in both overviews.
    for p in &mut all {
        p.link().borrow_mut().close();
        p.press("drawings");
        p.frames(3);
        assert!(p.rt.find("shared").is_some());
        go_back(&mut p.rt.state);
        p.frames(3);
    }
    // While he looks at something else, she stops it. When he comes back, it is only his.
    new(&mut all[1]);
    wait(&mut all, "he has gone once more", &|all| {
        all[0]
            .link()
            .borrow()
            .people
            .session
            .as_ref()
            .is_some_and(|s| s.inside.is_empty())
    });
    all[0].press("people");
    all[0].press("people-Stop sharing");
    all[0].frames(3);
    assert!(all[0].link().borrow().people.kept.is_none());
    open(&mut all[1], &paths[1]);
    wait(&mut all, "it is only his", &|all| {
        all[1].link().borrow().people.kept.is_none()
    });
    assert_eq!(n(&all[1]), 6);
    for f in folders {
        std::fs::remove_dir_all(f).ok();
    }
}

/// The wheel is beside the colors of everything that draws. What is touched in it is the color, on what is chosen too.
#[test]
fn any_color_comes_from_the_wheel() {
    let folder = folder("wheel");
    let stands = [32.0, 0.0, 20.0, 0.0];
    for (size, safe) in [((320.0, 640.0), stands), (PHONE, stands), (LIES, LIES_SAFE)] {
        let mut p = Phone::held(&folder, size, safe);
        for tool in ["brush", "arrow", "text"] {
            if p.look().tool != Tool::Brush || tool != "brush" {
                p.press(tool);
            }
            p.press(tool);
            // The phone before this one was gone at once, so its last color may be kept or not.
            p.press("color-0");
            p.press("colors");
            let (x, y) = p.rt.find("wheel").expect("the wheel");
            let [x, y] = [x, y].map(f64::from);
            let r = p.rt.find_by_role("slider", "Any color").unwrap().rect;
            assert!(
                r[0] >= 0.0 && r[1] >= 0.0 && r[2] >= 200.0,
                "{size:?} {tool} {r:?}"
            );
            assert!(
                r[0] + r[2] <= size.0 && r[1] + r[3] <= size.1,
                "{size:?} {tool}"
            );
            // Red is above. Ink is nearly black and becomes lively, then the upper right corner is the full color.
            let half = f64::from(r[2]) / 2.0;
            p.tap([x, y - half * 0.87]);
            let [red, green, blue, _] = p.look().color;
            assert!(red > 200 && green < 80 && blue < 80, "{:?}", p.look().color);
            p.touch(1, TouchPhase::Started, [x, y]);
            p.touch(1, TouchPhase::Moved, [x + half, y - half]);
            p.touch(1, TouchPhase::Ended, [x + half, y - half]);
            p.frames(2);
            assert_eq!(p.look().color, [255, 0, 0, 255], "{size:?} {tool}");
            // And back to the tool.
            p.press("colors");
            assert!(p.rt.find("wheel").is_none() && p.rt.find("color-0").is_some());
            p.press("color-0");
            p.press(tool);
        }
    }
    std::fs::remove_dir_all(folder).ok();
}

/// A line of the pen is chosen after the marker was used. It gets the colors of the pen, and the one that is pressed.
#[test]
fn what_is_chosen_keeps_its_own_colors() {
    use denkink_core::cursor::{COLORS, MARKERS};
    let folder = folder("colors");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 250.0], [320.0, 250.0]]);
    p.press("brush");
    p.press("marker");
    p.draw(&[[60.0, 420.0], [320.0, 420.0]]);
    p.press("select");
    for (y, palette) in [(250.0, COLORS), (420.0, MARKERS), (250.0, COLORS)] {
        p.tap([190.0, y]);
        assert!(p.look().chosen);
        assert_eq!(p.look().palette(), palette);
        for i in [1, 3] {
            p.press(&format!("color-{i}"));
            p.frames(2);
            assert_eq!(p.look().current(), Some(palette[i]));
            let all = p.strokes();
            assert_eq!(
                all.iter()
                    .filter(|d| d.stroke().color == palette[i])
                    .count(),
                1
            );
        }
        p.press("nothing");
        p.press("select");
    }
    std::fs::remove_dir_all(folder).ok();
}

/// A finger finds where a text can be bent: after one tap on it, its corners are there to be taken. And it gets a form
/// with one press.
#[test]
fn a_finger_bends_a_text() {
    let folder = folder("bends");
    let mut p = Phone::new(&folder);
    p.press("text");
    p.tap([80.0, 300.0]);
    write(&mut p, "Hallo Welt");
    p.press("done");
    let form = |p: &Phone| {
        let all = p.strokes();
        let text = all[0].stroke().extra().text.clone().expect("a text");
        assert_eq!(&*text.content, "Hallo Welt");
        text.form.is_some()
    };
    assert!(!form(&p));
    let plain = p.strokes();
    p.press("hand");
    p.tap([84.0, 300.0]);
    assert!(!p.look().typing);
    let knobs = p.canvas().borrow().board.knobs_seen();
    let corner = knobs[1].map(|v| v / *TEST_SCALE);
    // Nobody hits it exactly.
    let from = [corner[0] + 9.0, corner[1] - 7.0];
    p.draw(&[from, [from[0] + 40.0, from[1] - 90.0]]);
    assert!(form(&p) && !p.look().typing);
    assert_eq!(p.strokes().len(), plain.len());
    p.press("select");
    p.tap([84.0, 300.0]);
    assert!(p.look().words && p.rt.find("along").is_none());
    p.press("spiral");
    assert!(form(&p));
    p.press("straight");
    assert!(!form(&p));
    // Every button is on the screen, also beside a line.
    p.press("nothing");
    p.press("brush");
    p.draw(&[[60.0, 500.0], [300.0, 520.0]]);
    p.press("select");
    push(&p.rt.state, Input::All);
    p.frames(3);
    let at = denkink_core::board::FORMS.map(|f| p.rt.find(f.0).expect("a button").0);
    assert!(at[0] > 16.0 && at[at.len() - 1] < p.size.0 - 16.0, "{at:?}");
    assert!(at.windows(2).all(|w| w[1] - w[0] > 36.0), "{at:?}");
    // By its dots: then the finger has the hand.
    p.press("nothing");
    p.press("select");
    let all = p.strokes();
    let letter = all.iter().find(|d| d.stroke().extra().text.is_some());
    let on = letter.expect("a text").stroke().points[0].map(f64::from);
    let on = p.canvas().borrow().board.pixel(on).map(|v| v / *TEST_SCALE);
    p.tap(on);
    p.press("free");
    p.frames(2);
    assert!(form(&p) && p.look().tool == Tool::Hand);
    let dots = p.canvas().borrow().board.knobs_seen();
    assert!(dots.len() > 1);
    // Two taps, and one writes in it.
    p.tap(on);
    p.tap(on);
    assert!(p.look().typing);
    std::fs::remove_dir_all(folder).ok();
}

/// Two taps mark a word, a finger takes its end farther, and a color is only for that.
#[test]
fn a_finger_marks_a_part_and_colors_it() {
    let folder = folder("marks");
    let mut p = Phone::new(&folder);
    p.press("text");
    p.tap([80.0, 300.0]);
    write(&mut p, "so cos so");
    let center = |p: &Phone, i: usize| {
        let d = &p.strokes()[i];
        let s = d.stroke();
        let at = |k: usize| {
            s.points.iter().map(|q| f64::from(q[k])).sum::<f64>() / s.points.len() as f64
        };
        let px = p.canvas().borrow().board.pixel([at(0), at(1)]);
        px.map(|v| v / *TEST_SCALE)
    };
    let colors = |p: &Phone| -> Vec<bool> {
        let all = p.strokes();
        let first = all[0].stroke().color;
        all.iter().map(|d| d.stroke().color != first).collect()
    };
    let on = center(&p, 3);
    p.tap(on);
    p.tap(on);
    p.press("color-1");
    p.frames(2);
    let (x, o) = (true, false);
    assert_eq!(colors(&p), [o, o, x, x, x, o, o]);
    // Its last end goes to the end of the text.
    let ends = p.canvas().borrow().board.mark_ends().expect("it is marked");
    let from = ends[1].map(|v| v / *TEST_SCALE);
    let to = center(&p, 6);
    p.draw(&[[from[0] + 6.0, from[1] + 8.0], [to[0] + 14.0, to[1] + 6.0]]);
    assert!(p.look().typing);
    p.press("color-3");
    p.frames(2);
    assert_eq!(colors(&p), [o, o, x, x, x, x, x]);
    // Elsewhere, a finger still moves the canvas.
    let before = center(&p, 0);
    p.draw(&[[200.0, 420.0], [200.0, 380.0]]);
    assert!(p.look().typing && (center(&p, 0)[1] - before[1]).abs() > 20.0);
    p.press("done");
    assert_eq!(colors(&p), [o, o, x, x, x, x, x]);
    std::fs::remove_dir_all(folder).ok();
}

/// The phone sleeps until something asks for another picture. So whatever comes from another thread has to ask for as many
/// as it takes until it can be seen.
#[test]
fn a_photo_is_there_without_another_touch() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let folder = folder("photo");
    let mut p = Phone::new(&folder);
    p.frames(20);
    let asked = Arc::new(AtomicBool::new(false));
    let flag = asked.clone();
    p.link().borrow_mut().waker = Some(Arc::new(move || flag.store(true, Ordering::Relaxed)));
    let came = folder.join(crate::desk::CAME);
    std::fs::create_dir_all(&came).unwrap();
    let px = vec![200; 40 * 30 * 4];
    let png = denkink_core::photo::encode(&px, 40, 30).unwrap();
    for (name, bytes, count) in [
        ("Photo.jpg", png.clone(), 1),
        ("Photo.jpg", png, 2),
        ("Photo.jpg", b"no photo".to_vec(), 2),
    ] {
        std::fs::write(came.join(name), bytes).unwrap();
        p.rt.update(|s, tx| on_open_url(s, &format!("denkink://came/{name}"), tx));
        // Until nobody has asked for a while.
        let mut last = Instant::now();
        while last.elapsed() < Duration::from_millis(400) {
            if asked.swap(false, Ordering::Relaxed) {
                p.frame();
                last = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(p.strokes().len(), count);
        assert!(p.link().borrow().acts.is_empty());
    }
    assert!(
        p.link()
            .borrow()
            .note
            .as_ref()
            .unwrap()
            .contains("Could not read")
    );
    std::fs::remove_dir_all(folder).ok();
}

/// Somebody lets a program think along. On a phone one sees what it says and can agree, and has no shelf for the rest.
#[test]
fn a_thought_of_somebody_else_is_seen_and_answered() {
    use denkink_core::settings::By;
    use denkink_core::thinking::{Answer, Block, State as Told, Thought, Wish};
    let folders = ["Mia", "Ben"].map(|n| folder(&format!("thinks-{n}")));
    let mut all = [0, 1].map(|i| {
        std::fs::create_dir_all(&folders[i]).unwrap();
        people_seen::keep_name(&folders[i], ["Mia", "Ben"][i]).unwrap();
        Phone::new(&folders[i])
    });
    let wait = |all: &mut [Phone; 2], what: &str, done: &dyn Fn(&mut [Phone; 2]) -> bool| {
        let since = Instant::now();
        while !done(all) {
            assert!(since.elapsed().as_secs() < 25, "{what}");
            all.iter_mut().for_each(Phone::frame);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let link_of = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.session.as_ref().and_then(|s| s.invitation.clone())
    };
    all[0].draw(&[[80.0, 400.0], [300.0, 400.0]]);
    all[0].press("people");
    all[0].press("people-Share this drawing");
    wait(&mut all, "an invitation", &|all| link_of(&all[0]).is_some());
    all[0].frames(3);
    let link = link_of(&all[0]).unwrap();
    all[1].rt.update(|s, tx| on_open_url(s, &link, tx));
    wait(&mut all, "in", &|all| {
        let l = all[1].link();
        let l = l.borrow();
        l.people.session.as_ref().is_some_and(|s| !s.host) && l.session.as_ref().unwrap().is_ready()
    });
    all.iter().for_each(|p| p.link().borrow_mut().close());
    // Mia does what a Mac would do.
    let tell = |p: &Phone, question: &str, at: [f64; 2]| {
        let spot = p.canvas().borrow().beside(at);
        let line = vec![vec![[0.0, 0.0], [90.0, 90.0]]];
        let state = Told {
            by: By::Claude,
            blocks: vec![Block {
                name: "Zelt".into(),
                drawing: line.clone(),
            }],
            thought: Some((
                Thought {
                    question: question.into(),
                    at: [0.0; 2],
                    drawing: line,
                },
                spot,
            )),
            busy: [false; 3],
            drawn: None,
            spot: None,
            does: None,
            how: None,
        };
        let link = p.link();
        let mut l = link.borrow_mut();
        l.session
            .as_mut()
            .unwrap()
            .think_for_all(Some(state.encode()));
    };
    // Far outside of the window of Ben, and still he sees it.
    tell(&all[0], "Und bei Regen?", [9000.0, 9000.0]);
    let sees = |p: &Phone, key: &str| p.rt.find(key).is_some();
    wait(&mut all, "a thought", &|all| sees(&all[1], "thought"));
    let said = all[1].link().borrow().people.said.clone().unwrap().1;
    assert!(
        said.starts_with("Claude Code of Mia thinks along for all"),
        "{said}"
    );
    assert!(!sees(&all[0], "thought") && !sees(&all[1], "shelf"));
    // He agrees, and nothing is drawn below his finger.
    let before = all[1].strokes().len();
    all[1].press("thought-keep");
    all[1].frames(3);
    assert!(!sees(&all[1], "thought") && all[1].strokes().len() == before);
    let heard = std::cell::RefCell::new(Vec::new());
    wait(&mut all, "a wish", &|all| {
        let link = all[0].link();
        let wishes = link.borrow_mut().session.as_mut().unwrap().wishes();
        heard.borrow_mut().extend(wishes);
        !heard.borrow().is_empty()
    });
    let wish = heard.borrow()[0].clone();
    assert_eq!(wish.name, "Ben");
    assert!(matches!(Wish::decode(&wish.what), Ok(Wish::Keep(q)) if q == "Und bei Regen?"));
    // An answer is heard, and another thought can be closed. That one stays for the others.
    let answer = Answer::Say("Fertig".into()).encode();
    let mia = all[0].link();
    mia.borrow()
        .session
        .as_ref()
        .unwrap()
        .answer_wish(wish.number, &answer);
    wait(&mut all, "a word", &|all| {
        let l = all[1].link();
        let l = l.borrow();
        l.people.said.as_ref().is_some_and(|s| s.1 == "Fertig")
    });
    tell(&all[0], "Wer räumt auf?", [100.0, 300.0]);
    wait(&mut all, "another one", &|all| sees(&all[1], "thought"));
    all[1].press("thought-close");
    all[1].frames(5);
    assert!(!sees(&all[1], "thought"));
    assert!(
        mia.borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .wishes()
            .is_empty()
    );
    // While it searches one sees what for, also at the edge of a phone.
    let does = |words: &str| {
        let spot = all[0].canvas().borrow().beside([200.0, 420.0]);
        let state = Told {
            by: By::Claude,
            blocks: Vec::new(),
            thought: None,
            busy: [false, false, true],
            drawn: None,
            spot: Some((spot, [120.0, 40.0])),
            does: Some(words.into()),
            how: None,
        };
        mia.borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .think_for_all(Some(state.encode()));
    };
    does("searches for “Kugelgrill 57 cm unter 150 Euro kaufen”");
    wait(&mut all, "a search", &|all| sees(&all[1], "thinks"));
    let r = all[1].rt.presented("thinks").unwrap().0;
    assert!(
        r[0] >= 0.0 && r[0] + r[2] <= PHONE.0 && r[2] > 150.0,
        "{r:?}"
    );
    // It ends there.
    mia.borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .think_for_all(None);
    wait(&mut all, "the end", &|all| {
        all[1].link().borrow().thinks.is_none()
    });
}

/// Whoever scans the invitation on the screen is in, also the second one. Guests hear of each other, become contacts and
/// can call each other. Without a call they knock, because only the host has said who they are.
#[test]
fn guests_get_to_know_each_other() {
    use denkink_core::session::State;
    let names = ["Mia", "Ben", "Kim"];
    let folders = names.map(|n| folder(&format!("guests-{n}")));
    let new = |i: usize| {
        std::fs::create_dir_all(&folders[i]).unwrap();
        people_seen::keep_name(&folders[i], names[i]).unwrap();
        Phone::new(&folders[i])
    };
    let mut all = [new(0), new(1), new(2)];
    // What each of them reads, because it goes again after a moment.
    let read = std::cell::RefCell::new([const { Vec::<String>::new() }; 3]);
    let wait = |all: &mut [Phone; 3], what: &str, done: &dyn Fn(&mut [Phone; 3]) -> bool| {
        let since = Instant::now();
        while !done(all) {
            let seen = all.each_ref().map(|p| p.link().borrow().people.clone());
            assert!(since.elapsed().as_secs() < 25, "{what}: {read:?} {seen:?}");
            for (i, p) in all.iter_mut().enumerate() {
                p.frame();
                let said = p.link().borrow().people.said.clone();
                let mut read = read.borrow_mut();
                let last = read[i].last().cloned();
                read[i].extend(said.map(|s| s.1).filter(|s| last.as_ref() != Some(s)));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let joined = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        let s = l.people.session.as_ref();
        s.is_some_and(|s| !s.host && s.state == State::Joined)
    };
    let link_of = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.session.as_ref().and_then(|s| s.invitation.clone())
    };
    let path = |p: &Phone| p.link().borrow().store.as_ref().unwrap().path.clone();
    let knows = |p: &Phone, name: &str| {
        let l = p.link();
        let l = l.borrow();
        l.people
            .contacts
            .all
            .iter()
            .find(|o| o.name == name)
            .cloned()
    };
    all[0].press("people");
    all[0].press("people-Share this drawing");
    wait(&mut all, "an invitation", &|all| link_of(&all[0]).is_some());
    all[0].frames(3);
    assert!(all[0].rt.find("people-code").is_some());
    let link = link_of(&all[0]).unwrap();
    for i in [1, 2] {
        all[i].rt.update(|s, tx| on_open_url(s, &link, tx));
        wait(&mut all, "in without a question", &|all| joined(&all[i]));
    }
    wait(&mut all, "contacts", &|all| {
        knows(&all[1], "Kim").is_some_and(|o| o.here)
            && knows(&all[2], "Ben").is_some_and(|o| o.here)
    });
    wait(&mut all, "a word", &|_| {
        read.borrow()[1].contains(&"Kim is here".to_string())
    });
    assert!(!read.borrow()[2].iter().any(|s| s.contains("Ben")));
    all[0].link().borrow_mut().close();
    // Ben goes, draws on alone and comes back. Kim hears of it, too.
    let ben = path(&all[1]);
    all[1].rt.update(|s, _| ask(s, Command::New));
    wait(&mut all, "he has gone", &|all| {
        all[0]
            .link()
            .borrow()
            .people
            .session
            .as_ref()
            .is_some_and(|s| s.inside.len() == 1)
    });
    // Before he has it open again nobody can draw in it, so Mia has to be away for a moment.
    let mia = path(&all[0]);
    all[0].rt.update(|s, _| ask(s, Command::New));
    wait(&mut all, "she has gone", &|all| {
        all[2].link().borrow().people.session.is_none()
    });
    all[1].rt.update(|s, _| ask(s, Command::Open(ben)));
    all[1].frames(5);
    all[1].draw(&[[80.0, 400.0], [300.0, 400.0]]);
    all[1].frames(10);
    save(&mut all[1].rt.state);
    let ben = path(&all[1]);
    all[1].rt.update(|s, _| ask(s, Command::New));
    all[1].frames(5);
    all[0].rt.update(|s, _| ask(s, Command::Open(mia)));
    wait(&mut all, "Kim is back", &|all| joined(&all[2]));
    all[1].rt.update(|s, _| ask(s, Command::Open(ben)));
    wait(&mut all, "Ben is back", &|all| joined(&all[1]));
    let words = "Ben is back and has changed something".to_string();
    wait(&mut all, "both hear of it", &|_| {
        let read = read.borrow();
        read[0].contains(&words) && read[2].contains(&words)
    });
    // Now Ben shares one of his own. Kim comes with a link and has to knock, but not when he calls.
    all[1].rt.update(|s, _| ask(s, Command::New));
    all[2].rt.update(|s, _| ask(s, Command::New));
    all[1].frames(3);
    all[1].press("people");
    all[1].press("people-Share this drawing");
    wait(&mut all, "his invitation", &|all| {
        link_of(&all[1]).is_some()
    });
    all[1].link().borrow_mut().close();
    all[1].frames(3);
    // As long as she is with Mia, she is asked first.
    wait(&mut all, "she has gone, too", &|all| {
        all[2].link().borrow().people.session.is_none()
    });
    let link = link_of(&all[1]).unwrap();
    all[2].rt.update(|s, tx| on_open_url(s, &link, tx));
    wait(&mut all, "a knock", &|all| {
        all[1].link().borrow().people.asks().is_some()
    });
    if all[2].link().borrow().open != Some(Open::People) {
        all[2].press("people");
    }
    all[2].press("people-Leave");
    wait(&mut all, "nobody knocks", &|all| {
        all[1].link().borrow().people.asks().is_none()
    });
    all[1].press("people");
    let kim = knows(&all[1], "Kim").unwrap().id();
    all[1].press(&format!("contact-{kim}"));
    all[1].link().borrow_mut().close();
    wait(&mut all, "a call", &|all| {
        all[2].link().borrow().people.contacts.call.is_some()
    });
    all[2].frames(2);
    all[2].press("knock-yes");
    wait(&mut all, "she is in", &|all| joined(&all[2]));
    drop(all);
    for f in folders {
        std::fs::remove_dir_all(f).ok();
    }
}

/// The own version is there before the question is, stays if one wants it or says nothing, and goes with a no.
#[test]
fn an_own_version_can_be_kept() {
    let folder = folder("mine");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    save(&mut p.rt.state);
    let ask_about_it = |p: &mut Phone| {
        let (canvas, link) = (p.canvas(), p.link());
        let picture = canvas.borrow_mut().as_file();
        let mut l = link.borrow_mut();
        let l = &mut *l;
        let store = l.store.as_mut().unwrap();
        people_seen::overruled(&mut l.people, "Ben".into(), picture, store);
        store.settle();
    };
    ask_about_it(&mut p);
    p.frames(3);
    let own = "Drawing 1, my version".to_string();
    assert!(files(&folder).contains(&own));
    p.press("knock-no");
    p.frames(3);
    assert_eq!(files(&folder), ["Drawing 1"]);
    assert!(p.rt.find("knock").is_none());
    ask_about_it(&mut p);
    p.frames(3);
    p.press("knock-yes");
    p.frames(3);
    assert!(files(&folder).contains(&own) && p.rt.find("knock").is_none());
    assert!(p.link().borrow().people.said.is_some());
    std::fs::remove_dir_all(folder).ok();
}

/// An invitation goes as a file, and opening it is all it takes. That counts for the first one, everybody else knocks.
#[test]
fn whoever_opens_the_invitation_first_is_in() {
    let named = |called: &str, name: &str| {
        let f = folder(name);
        let p = Phone::new(&f);
        p.link().borrow_mut().people.name = called.into();
        p
    };
    let names = ["file-host", "file-first", "file-second"];
    let mut all = [
        named("Mia: B.", names[0]),
        named("Ben", names[1]),
        named("", names[2]),
    ];
    let wait = |all: &mut [Phone; 3], what: &str, done: &dyn Fn(&[Phone; 3]) -> bool| {
        let since = Instant::now();
        while !done(all) {
            let seen = all.each_ref().map(|p| p.link().borrow().people.clone());
            assert!(since.elapsed().as_secs() < 25, "{what}: {seen:?}");
            all.iter_mut().for_each(Phone::frame);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let session = |p: &Phone| p.link().borrow().people.session.clone();
    all[0].press("people");
    all[0].press("people-Share this drawing");
    wait(&mut all, "an invitation", &|all| {
        session(&all[0]).is_some_and(|s| s.invitation.is_some())
    });
    // The panel has grown by the code.
    all[0].frames(3);
    all[0].press("people-Send invitation");
    all[0].frames(3);
    assert!(all[0].link().borrow().open.is_none());
    let of = |p: &Phone| {
        p.link()
            .borrow()
            .store
            .as_ref()
            .unwrap()
            .folder()
            .to_path_buf()
    };
    let folders = all.each_ref().map(of);
    let file = folders[0].join("sent/Mia B invites you.denkink");
    let open = |p: &mut Phone, i: usize| {
        let came = folders[i].join(CAME);
        std::fs::create_dir_all(&came).unwrap();
        // The name that WhatsApp gives it.
        std::fs::copy(&file, came.join("DOC-20261226-WA0003")).unwrap();
        p.rt.update(|s, tx| on_open_url(s, "denkink://came/DOC-20261226-WA0003", tx));
    };
    // Whoever opens the own one stays where they are.
    open(&mut all[0], 0);
    wait(&mut all, "a word about the own one", &|all| {
        all[0].link().borrow().people.note.is_some()
    });
    assert!(session(&all[0]).is_some_and(|s| s.host));
    all[0].link().borrow_mut().close();
    open(&mut all[1], 1);
    wait(&mut all, "the first one is in", &|all| {
        session(&all[1]).is_some_and(|s| s.state == denkink_core::session::State::Joined)
    });
    let l = all[0].link();
    assert!(l.borrow().people.asks().is_none() && l.borrow().people.said.is_some());
    // Nobody knows how this one is called, so they are asked first. And then they knock.
    open(&mut all[2], 2);
    wait(&mut all, "a question", &|all| {
        all[2].link().borrow().people.invited.is_some()
    });
    all[2].frames(3);
    assert!(session(&all[2]).is_none());
    all[2].press("people-Join");
    wait(&mut all, "a knock", &|all| {
        all[0].link().borrow().people.asks().is_some()
    });
    drop(all);
    for f in folders {
        std::fs::remove_dir_all(f).ok();
    }
}

/// Only the table of somebody else brings agents here. One presses their names, and does not write them.
#[test]
fn agents_of_others_are_asked_by_a_press() {
    let folder = folder("asks");
    let mut p = Phone::new(&folder);
    p.link().borrow_mut().others = Scene {
        names: vec!["scout".into(), "otto".into()],
        table: Some([0.0, 0.0, 300.0, 300.0]),
        from: Some("Mia".into()),
        ..Scene::default()
    };
    let write = |p: &mut Phone, text: &str| {
        let mut edit = TextEdit::new(text.to_string());
        (edit.anchor, edit.focus) = (text.len(), text.len());
        p.rt.update(|s, _| s.text = edit);
    };
    let ask = |p: &mut Phone, name: &str| p.rt.update(|s, tx| ask_whom(s, name, tx));
    let text = |p: &Phone| p.rt.state.text.text.clone();
    write(&mut p, "Was kostet das?");
    ask(&mut p, "scout");
    assert_eq!(text(&p), "Was kostet das? @scout ");
    ask(&mut p, "scout");
    assert_eq!(text(&p), "Was kostet das? @scout ");
    ask(&mut p, "otto");
    assert_eq!(text(&p), "Was kostet das? @scout @otto ");
    // One that has begun is completed.
    write(&mut p, "@sc");
    ask(&mut p, "scout");
    assert_eq!(text(&p), "@scout ");
    let l = p.link();
    assert!(around::is_said("@scout hallo", &l.borrow().others));
    assert!(!around::is_said("hallo", &l.borrow().others));
    std::fs::remove_dir_all(folder).ok();
}

/// Anybody does anything, and now and then the system ends the app. Nothing breaks, no line hangs on a finger that is
/// gone, and all that was drawn is there again. `PHONE_SEED` and `PHONE_STEPS` ask for others and for more.
#[test]
fn whatever_the_fingers_do() {
    let number = |name: &str, or: u64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(or)
    };
    let mut seed = number("PHONE_SEED", 1);
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let folder = folder(&format!("any-{}", next(1 << 30)));
    let lies = next(2) == 0;
    let begin = |folder: &Path| {
        let mut p = match lies {
            true => Phone::held(folder, LIES, LIES_SAFE),
            false => Phone::new(folder),
        };
        p.meet(&["scout", "otto"]);
        p.rt.state.question = TextEdit::new("Was ist das?");
        p
    };
    let mut p = begin(&folder);
    let glass = if lies { [842, 388] } else { [385, 720] };
    const KEYS: [&str; 59] = [
        "ask",
        "ask",
        "ask-send",
        "to-scout",
        "undo",
        "redo",
        "more",
        "brush",
        "brush",
        "eraser",
        "text",
        "arrow",
        "select",
        "hand",
        "done",
        "pen",
        "marker",
        "glow",
        "pressure",
        "pipette",
        "color-1",
        "color-4",
        "width-0",
        "width-5",
        "whole",
        "parts",
        "picture",
        "take-photo",
        "whole-arrow",
        "dashed-arrow",
        "dashed",
        "card",
        "group",
        "lock",
        "unlock",
        "copy",
        "delete",
        "front",
        "back",
        "nothing",
        "Show everything",
        "Paste",
        "Dark paper",
        "White paper",
        "Search…",
        "Places",
        "add-place",
        "place-0",
        "Choose everything",
        "fill",
        "dots",
        "Layers",
        "add-layer",
        "layer-remove",
        "layer-up",
        "drawings",
        "new",
        "drawing-0",
        "close",
    ];
    let mut down: Vec<(u64, [f64; 2])> = Vec::new();
    let mut ids = 0;
    let mut said = Vec::new();
    for step in 0..number("PHONE_STEPS", 1500) {
        let at = [next(glass[0]) as f64, 100.0 + next(glass[1] - 100) as f64];
        match next(20) {
            0..=3 if down.len() < 4 => {
                ids += 1;
                down.push((ids, at));
                p.touch(ids, TouchPhase::Started, at);
            }
            4..=11 if !down.is_empty() => {
                let i = next(down.len() as u64) as usize;
                let near = [0, 1].map(|k| down[i].1[k] + next(61) as f64 - 30.0);
                down[i].1 = near;
                p.touch(down[i].0, TouchPhase::Moved, near);
            }
            12..=15 if !down.is_empty() => {
                let (id, at) = down.remove(next(down.len() as u64) as usize);
                let gone = next(6) == 0;
                p.touch(
                    id,
                    if gone {
                        TouchPhase::Cancelled
                    } else {
                        TouchPhase::Ended
                    },
                    at,
                );
            }
            16..=18 if down.is_empty() => {
                let key = KEYS[next(KEYS.len() as u64) as usize];
                if p.rt.find(key).is_some() {
                    said.push(key);
                    p.press(key);
                }
            }
            _ if next(12) == 0 => {
                // What is on its way comes first, because the last picture is what the person has seen.
                p.frames(2);
                p.rt.update(|s, tx| on_focus(s, false, tx));
                let l = p.link();
                let (note, path) = (
                    l.borrow().note.clone(),
                    l.borrow().store.as_ref().unwrap().path.clone(),
                );
                assert_eq!(note, None, "step {step} after {said:?}");
                let ids = |p: &Phone| {
                    let mut all: Vec<_> = p.strokes().iter().map(Drawn::id).collect();
                    all.sort_by_key(|i| (i.who, i.n));
                    all
                };
                let before = ids(&p);
                assert!(
                    !p.canvas().borrow().board.pressed(),
                    "step {step} after {said:?}"
                );
                p = begin(&folder);
                down.clear();
                // An empty drawing never gets a file, and then another one is opened.
                if path.exists() || !before.is_empty() {
                    assert_eq!(ids(&p), before, "step {step} after {said:?}");
                }
            }
            _ => p.frames(1 + next(4) as usize),
        }
        p.link().borrow_mut().note = None;
    }
    for (id, at) in down {
        p.touch(id, TouchPhase::Ended, at);
    }
    p.frames(3);
    assert!(!p.canvas().borrow().board.pressed(), "after {said:?}");
    std::fs::remove_dir_all(folder).ok();
}

/// What is written is found again, also from another drawing, and the way there ends the search.
#[test]
fn everything_is_found_again() {
    let folder = folder("find");
    let mut p = Phone::new(&folder);
    let write_down = |p: &mut Phone, at: [f64; 2], words: &str| {
        p.press("text");
        p.tap(at);
        p.frames(4);
        write(p, words);
        p.press("done");
        p.frames(3);
    };
    write_down(&mut p, [80.0, 300.0], "Segelboot");
    let look_for = |p: &mut Phone, words: &str| {
        p.press("more");
        p.press("Search…");
        write(p, words);
        for _ in 0..400 {
            p.frame();
            if p.rt.find("hit-0").is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let l = p.link();
        panic!(
            "not found: {:?} {}",
            p.rt.state.find.text,
            l.borrow().search.entries.len()
        );
    };
    look_for(&mut p, "segel");
    p.press("hit-0");
    p.frames(3);
    assert!(p.link().borrow().open.is_none() && !p.link().borrow().searches);
    let first = p.link().borrow().store.as_ref().unwrap().path.clone();
    p.press("drawings");
    p.press("new");
    write_down(&mut p, [80.0, 300.0], "Haus");
    assert_ne!(p.link().borrow().store.as_ref().unwrap().path, first);
    look_for(&mut p, "boot");
    p.press("hit-0");
    p.frames(4);
    assert_eq!(p.link().borrow().store.as_ref().unwrap().path, first);
    assert_eq!(p.link().borrow().note, None);
    std::fs::remove_dir_all(folder).ok();
}

/// Three fingers to the left lead to the next place and to the right to the one before, round and round.
#[test]
fn three_fingers_go_from_place_to_place() {
    let folder = folder("swipe");
    let mut p = Phone::new(&folder);
    let swipe = |p: &mut Phone, by: f64| {
        let at = |i: u64, k: f64| [90.0 + 70.0 * i as f64 + by * k, 400.0];
        (0..3).for_each(|i| p.touch(i, TouchPhase::Started, at(i, 0.0)));
        for k in 1..=6 {
            (0..3).for_each(|i| p.touch(i, TouchPhase::Moved, at(i, f64::from(k) / 6.0)));
        }
        (0..3).for_each(|i| p.touch(i, TouchPhase::Ended, at(i, 1.0)));
        p.frames(200);
    };
    let said = |p: &Phone| {
        let l = p.link();
        let l = l.borrow();
        l.people.said.as_ref().map(|s| s.1.clone()).unwrap()
    };
    let place = |p: &Phone| p.link().borrow().at_place();
    let cam = |p: &Phone| p.canvas().borrow().board.cam;
    // There is nothing yet to go to.
    let before = cam(&p);
    swipe(&mut p, -100.0);
    assert!(said(&p).contains("no places yet") && cam(&p) == before);
    let mut views = Vec::new();
    for zoom in [0.0, 0.7, 1.4] {
        push(&p.rt.state, Input::Pinch(zoom));
        p.frames(3);
        act(&p.rt.state, denkink_core::board::Act::AddMark);
        p.frames(3);
        views.push(cam(&p));
    }
    for (by, to) in [
        (-100.0, 0),
        (-100.0, 1),
        (-100.0, 2),
        (-100.0, 0),
        (100.0, 2),
        (100.0, 1),
    ] {
        swipe(&mut p, by);
        let (now, then) = (cam(&p), views[to]);
        assert!((now.zoom / then.zoom - 1.0).abs() < 1e-3, "{to}: {now:?}");
        assert_eq!(place(&p), Some(to));
        assert!(p.strokes().is_empty());
    }
    // Some phones take three fingers for a picture of the screen, so there are buttons too.
    for (key, to) in [
        ("place-next", 2),
        ("place-next", 0),
        ("place-before", 2),
        ("place-before", 1),
    ] {
        p.press(key);
        p.frames(200);
        assert!((cam(&p).zoom / views[to].zoom - 1.0).abs() < 1e-3);
        assert_eq!(place(&p), Some(to));
    }
    assert!(said(&p).ends_with(" · 2 of 3"));
    std::fs::remove_dir_all(folder).ok();
}

#[test]
fn places_are_remembered() {
    let folder = folder("places");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    p.press("more");
    p.press("Places");
    p.press("add-place");
    let cam = |p: &Phone| p.canvas().borrow().board.cam;
    let before = cam(&p);
    p.press("place-name-0");
    write(&mut p, "Start");
    enter(&mut p);
    assert_eq!(p.link().borrow().doc.marks[0].name, "Start");
    push(&p.rt.state, Input::Pinch(0.7));
    p.frames(3);
    assert_ne!(cam(&p), before);
    p.press("more");
    p.press("Places");
    p.press("place-0");
    p.frames(200);
    let now = cam(&p);
    assert!(
        (now.zoom / before.zoom - 1.0).abs() < 1e-3,
        "{now:?} {before:?}"
    );
    p.press("place-remove-0");
    assert!(p.link().borrow().doc.marks.is_empty());
    std::fs::remove_dir_all(folder).ok();
    // Only whoever has told the system to reduce motion is asked whether the view should fly.
    p.press("more");
    p.press("Places");
    assert!(p.rt.find("fly").is_none());
    p.rt.set_system_reduced_motion(true);
    p.frames(3);
    p.press("fly");
    p.frames(2);
    assert_eq!(p.look().flies, Some(false));
}

/// A drawing opens on another thread. Until it is there, its page covers everything, and nobody draws on the one that
/// goes.
#[test]
fn a_page_with_the_logo_waits_for_a_drawing() {
    let folder = folder("opens");
    let mut p = Phone::new(&folder);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    let first = p.link().borrow().store.as_ref().unwrap().path.clone();
    let open = |p: &Phone| p.link().borrow().store.as_ref().unwrap().path.clone();
    ask(&p.rt.state, Command::New);
    p.frames(3);
    p.draw(&[[60.0, 300.0], [320.0, 300.0]]);
    p.draw(&[[60.0, 500.0], [320.0, 500.0]]);
    let second = open(&p);
    assert!(first != second && p.strokes().len() == 2);
    let canvas = p.canvas();
    canvas.borrow_mut().has_window();
    canvas.borrow_mut().watches = true;
    let wait = |p: &mut Phone| {
        let begun = Instant::now();
        while p.link().borrow().opens.is_some() {
            assert!(begun.elapsed() < Duration::from_secs(20));
            p.frame();
        }
        p.frames(3);
    };
    ask(&p.rt.state, Command::Open(first.clone()));
    // What comes after it waits for it.
    ask(&p.rt.state, Command::Rename(first.clone(), "Early".into()));
    p.frame();
    assert_eq!(
        p.link().borrow().opens.as_ref().unwrap().name,
        title_of(&first)
    );
    assert_eq!(open(&p), second);
    push(&p.rt.state, Input::Undo);
    wait(&mut p);
    assert_eq!(title_of(&open(&p)), "Early");
    assert_eq!(p.strokes().len(), 1);
    // The one that was left has lost nothing, and the new one can be drawn on.
    p.draw(&[[60.0, 400.0], [320.0, 400.0]]);
    assert_eq!(p.strokes().len(), 2);
    ask(&p.rt.state, Command::Open(second.clone()));
    p.frame();
    wait(&mut p);
    assert_eq!((open(&p), p.strokes().len()), (second.clone(), 2));
    // One that cannot be read leaves everything as it is, and says so.
    let bad = folder.join("Bad.strokes");
    std::fs::write(&bad, "no drawing").unwrap();
    ask(&p.rt.state, Command::Open(bad));
    p.frame();
    wait(&mut p);
    assert!(
        p.link()
            .borrow()
            .note
            .as_ref()
            .unwrap()
            .contains("not a drawing")
    );
    assert_eq!((open(&p), p.strokes().len()), (second, 2));
    std::fs::remove_dir_all(folder).ok();
}

/// The arrows cover no other button, however the phone is held and whatever the place is called.
#[test]
fn the_arrows_for_places_have_their_own_place() {
    for lies in [false, true] {
        let folder = folder(if lies { "arrows-lies" } else { "arrows" });
        let mut p = match lies {
            true => Phone::held(&folder, LIES, LIES_SAFE),
            false => Phone::new(&folder),
        };
        assert!(p.rt.find("place-next").is_none());
        for _ in 0..2 {
            act(&p.rt.state, Act::AddMark);
            p.frames(3);
        }
        p.link().borrow_mut().doc.marks[0].name = "A place with quite a long name".into();
        p.press("place-next");
        p.frames(3);
        let at = |key: &str| p.rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        let arrows = ["place-before", "place-next"].map(at);
        // The microphone and the camera begin there once somebody else is here.
        let end = if lies { LIES.0 } else { PHONE.0 } - 12.0 - bar::surface_height(2);
        assert!(arrows[1].0 + bar::CELL / 2.0 < end, "{arrows:?}");
        assert!(arrows[1].0 - arrows[0].0 >= 30.0, "{arrows:?}");
        if !lies {
            // No row of its own.
            let y = p.rt.find("more").unwrap().1;
            assert!(arrows.iter().all(|a| (a.1 - y).abs() < 1.0));
        }
        for key in [
            "drawings", "people", "undo", "redo", "more", "pen-tool", "eraser",
        ] {
            let Some((x, y)) = p.rt.find(key) else {
                continue;
            };
            for a in arrows {
                let apart = (a.0 - x).abs().max((a.1 - y).abs());
                assert!(apart >= 42.0, "{key} is {apart} from an arrow");
            }
        }
        std::fs::remove_dir_all(folder).ok();
    }
}

thread_local! {
    /// The time of the last frame.
    pub static NOW: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    /// What another app has copied, and when.
    pub static COPIED: std::cell::RefCell<Option<(u64, Pasted)>> = const { std::cell::RefCell::new(None) };
}

/// A line that ends in a finger that rests becomes what it was meant to be, also if the finger trembles.
#[test]
fn a_finger_that_rests_makes_a_neat_shape() {
    let folder = folder("neat");
    let mut p = Phone::new(&folder);
    let ring = |i: u32| {
        let (sin, cos) = (f64::from(i) / 60.0 * std::f64::consts::TAU).sin_cos();
        [190.0 + cos * 90.0, 400.0 + sin * 86.0 + f64::from(i % 3)]
    };
    let draw = |p: &mut Phone, rests: usize| {
        p.touch(1, TouchPhase::Started, ring(0));
        for i in 1..=60 {
            p.touch(1, TouchPhase::Moved, ring(i));
            p.frame();
        }
        for i in 0..rests {
            // As a finger does it: not still, but it goes nowhere.
            if i % 7 == 0 {
                let [x, y] = ring(60);
                let off = [0.0, 1.5, -1.8, 2.0][i / 7 % 4];
                p.touch(1, TouchPhase::Moved, [x + off, y - off]);
            }
            p.frame();
        }
        p.touch(1, TouchPhase::Ended, ring(60));
        p.frames(80);
    };
    draw(&mut p, 5);
    let points = |p: &Phone, i: usize| p.strokes()[i].stroke().points.len();
    assert_ne!(points(&p, 0), 9);
    assert_eq!(p.link().borrow().snaps, [0, 0]);
    draw(&mut p, 100);
    // Eight arcs, and the hand has felt it.
    assert_eq!((p.strokes().len(), points(&p, 1)), (2, 9));
    assert_eq!(p.link().borrow().snaps, [1, 1]);
    std::fs::remove_dir_all(folder).ok();
}

/// Whatever was copied last is what comes, from here or from another app.
#[test]
fn what_was_copied_elsewhere_can_be_pasted() {
    let folder = folder("paste");
    let mut p = Phone::new(&folder);
    let paste = |p: &mut Phone, what: Option<(u64, Pasted)>| {
        COPIED.set(what);
        p.press("more");
        p.press("Paste");
        p.frames(3);
    };
    paste(&mut p, None);
    assert!(
        p.link()
            .borrow()
            .people
            .said
            .as_ref()
            .unwrap()
            .1
            .contains("Nothing")
    );
    paste(&mut p, Some((5, Pasted::Text("Milk".into()))));
    let words = p.strokes().len();
    assert!(words > 0);
    // Copied here after that: what the other app has is older.
    push(&p.rt.state, Input::All);
    push(&p.rt.state, Input::Copy);
    p.frames(3);
    paste(&mut p, Some((5, Pasted::Text("Eggs and more".into()))));
    assert_eq!(p.strokes().len(), 2 * words);
    // And the other way round.
    let later = millis() + 60_000;
    paste(&mut p, Some((later, Pasted::OnlyAddress)));
    assert!(p.link().borrow().note.as_ref().unwrap().contains("address"));
    assert_eq!(p.strokes().len(), 2 * words);
    std::fs::remove_dir_all(folder).ok();
}
