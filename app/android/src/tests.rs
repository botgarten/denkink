//! Uses the whole app with fingers, without a window and without a phone.

use super::*;
use backend_capsule::Drawn;
use denkink_core::settings::Nib;
use rune::{Env, Runtime};
use std::path::Path;
use std::time::Duration;

/// As large as a phone's glass, in pixels, but coarser, so that the tests do not take long.
const TEST_SCALE: f64 = 1.0;

pub(crate) struct Phone {
    pub rt: Runtime<State>,
    pub time: f64,
    begun: Instant,
}

impl Phone {
    pub fn new(folder: &Path) -> Self {
        begin(folder.into());
        let mut rt = Runtime::new(state(), view, PHONE, Env::new(true, TEST_SCALE as f32));
        rt.set_safe_area([32.0, 0.0, 20.0, 0.0]);
        rt.frame(0.0);
        let mut p = Self {
            rt,
            time: 0.0,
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
        let (canvas, link) = (self.canvas(), self.link());
        let size = [f64::from(PHONE.0), f64::from(PHONE.1)].map(|v| v * TEST_SCALE);
        canvas
            .borrow_mut()
            .without_window(&mut link.borrow_mut(), size, TEST_SCALE, now);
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
        [0, 1].map(|i| (at[i] * TEST_SCALE - b.size[i] / 2.0) / b.cam.zoom + b.cam.center[i])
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
            "undo", "redo", "more", "brush", "eraser", "text", "arrow", "select", "hand",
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
    p.press("eraser");
    p.press("eraser");
    all(&mut p, &["whole", "parts", "eraser-0", "eraser-2"]);
    p.press("more");
    all(&mut p, &["Show everything", "Paste", "dots"]);
    std::fs::remove_dir_all(folder).ok();
}

/// A text is written where the finger was, and stays in sight of whoever types when the keyboard comes.
#[test]
fn text_stays_above_the_keyboard() {
    let folder = folder("text");
    let mut p = Phone::new(&folder);
    p.press("text");
    p.tap([80.0, 700.0]);
    p.rt.set_keyboard_inset(320.0);
    p.frames(5);
    assert!(p.look().typing);
    for c in "Hallo".chars() {
        p.rt.key(rune::KeyEvent {
            key: rune::Key::Text(c.to_string()),
            mods: rune::Mods::default(),
        });
        p.frames(3);
    }
    let caret = p.link().borrow().caret.expect("a caret");
    assert!(caret[1] < f64::from(PHONE.1) - 320.0, "{caret:?}");
    p.press("done");
    p.rt.set_keyboard_inset(0.0);
    p.frames(3);
    assert!(!p.look().typing);
    let all = p.strokes();
    let words = all.iter().find_map(|d| {
        d.stroke()
            .extra()
            .text
            .as_ref()
            .map(|t| t.content.to_string())
    });
    assert_eq!(words.as_deref(), Some("Hallo"));
    std::fs::remove_dir_all(folder).ok();
}
