//! What a hand does on computers with Linux or Windows, as far as Rune does not say it: how hard a pen is pressed, where the
//! fingers lie on the touchpad, whether something was scrolled with them or with a wheel, and drawing on the screen itself.
//!
//! A pen and fingers on a screen are not a pointer for Rune. `Screen` makes one of the first finger, and moves the canvas and
//! zooms with two, as the drawing pad does.

use crate::input::{Input, Tool};
use crate::pad::{Finger, Pad};
use rune::{TouchPhase, Waker, WheelDelta, WindowEvent};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
pub mod dialog;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as own;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as own;

// --- The touchpad ---

/// Fingers at one time, and the shape of the touchpad.
pub type Report = (Instant, Vec<Finger>, [f64; 2]);

/// What was reported since the window has looked last.
static REPORTS: Mutex<Vec<Report>> = Mutex::new(Vec::new());
static WAKER: OnceLock<Waker> = OnceLock::new();

/// Begins to listen for pens and touchpads. `wake` is called when there is something new.
pub fn watch(wake: Waker) {
    if WAKER.set(wake).is_ok() {
        own::watch();
    }
}

fn report(fingers: Vec<Finger>, shape: [f64; 2]) {
    let mut all = REPORTS.lock().unwrap_or_else(PoisonError::into_inner);
    // Nobody looks while the window is hidden.
    if all.len() < 1000 {
        all.push((Instant::now(), fingers, shape));
    }
    drop(all);
    wake();
}

fn wake() {
    if let Some(wake) = WAKER.get() {
        wake();
    }
}

pub fn reports() -> Vec<Report> {
    std::mem::take(&mut REPORTS.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Begins to report touches, or ends it. Err: why that is not possible here.
pub fn report_touches(on: bool) -> Result<(), String> {
    let done = own::report_touches(on);
    if !on {
        reports();
    }
    done
}

// --- The pen ---

/// How hard is pressed, in 65,536ths. `u32::MAX`: nobody knows.
static PRESSURE: AtomicU32 = AtomicU32::new(u32::MAX);

fn press(p: Option<f64>) {
    let p = p.map_or(u32::MAX, |p| (p.clamp(0.0, 1.0) * 65_536.0) as u32);
    PRESSURE.store(p, Ordering::Relaxed);
}

/// Whether the end of the pen that is turned to the screen is the one that erases.
static RUBBER: AtomicBool = AtomicBool::new(false);

fn turn(rubber: bool) {
    RUBBER.store(rubber, Ordering::Relaxed);
}

/// The eraser is taken while the other end of the pen is pressed, and then what was there before.
#[derive(Default)]
pub struct Turned(Option<Tool>);

impl Turned {
    /// What has to be done before `i`, and after it.
    pub fn around(&mut self, i: Input, tool: Tool) -> [Option<Input>; 2] {
        self.with(i, tool, RUBBER.load(Ordering::Relaxed))
    }

    fn with(&mut self, i: Input, tool: Tool, rubber: bool) -> [Option<Input>; 2] {
        match i {
            Input::Primary(true) if rubber && tool != Tool::Eraser => {
                self.0 = self.0.or(Some(tool));
                [Some(Input::Use(Tool::Eraser)), None]
            }
            Input::Primary(false) | Input::Cancel => [None, self.0.take().map(Input::Use)],
            _ => [None, None],
        }
    }
}

pub fn pressure() -> Option<f32> {
    let p = PRESSURE.load(Ordering::Relaxed);
    (p != u32::MAX).then_some(p as f32 / 65_536.0)
}

// --- Scrolling ---

/// Points for as much as one notch of a wheel, when a finger does it.
const NOTCH: f64 = 60.0;
/// So long after a movement that only fingers can make, all others are theirs as well.
const SAME: Duration = Duration::from_millis(400);

/// Whether a finger scrolls or a wheel.
#[derive(Default)]
pub struct Scrolls {
    fingers: Option<Instant>,
}

impl Scrolls {
    /// Two fingers on the touchpad move the canvas, and a wheel zooms. Both come in lines here. `known`: what the system
    /// says about it, if it does.
    pub fn moves(&mut self, e: &WindowEvent, known: Option<bool>, now: Instant) -> Option<Input> {
        let WindowEvent::Wheel {
            delta: WheelDelta::Lines { dx, dy },
            mods,
            ..
        } = e
        else {
            return None;
        };
        // With this key everybody zooms: that is also how a pinch arrives.
        if mods.ctrl || mods.cmd {
            return None;
        }
        let part = |v: f32| (v - v.round()).abs() > 0.001;
        let lately = self
            .fingers
            .is_some_and(|t| now.saturating_duration_since(t) < SAME);
        let fingers = known.unwrap_or(part(*dx) || part(*dy) || lately);
        if !fingers {
            return None;
        }
        self.fingers = Some(now);
        Some(Input::Scroll([
            f64::from(*dx) * NOTCH,
            f64::from(*dy) * NOTCH,
        ]))
    }
}

/// What the system says about the device that scrolls now.
pub fn is_touchpad() -> Option<bool> {
    own::is_touchpad()
}

// --- The screen ---

/// Fingers and pens that are on the screen.
#[derive(Default)]
pub struct Screen {
    /// Physical px.
    down: Vec<(u64, [f64; 2])>,
    pad: Pad,
    /// The middle of two fingers, and how far they are apart.
    two: Option<([f64; 2], f64)>,
    /// These began on a panel, and Rune has them.
    others: Vec<u64>,
}

impl Screen {
    /// None: Rune gets it. `free`: whether there is only canvas at that place. `window`: px. `scale`: px in a point.
    pub fn touch(
        &mut self,
        e: &WindowEvent,
        window: [f64; 2],
        scale: f64,
        free: impl FnOnce([f64; 2]) -> bool,
        now: Instant,
    ) -> Option<Vec<Input>> {
        let WindowEvent::Touch {
            id,
            phase,
            physical_x: x,
            physical_y: y,
            ..
        } = e
        else {
            return None;
        };
        let (id, at) = (*id, [*x, *y]);
        let ends = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        if self.others.contains(&id) {
            self.others.retain(|o| *o != id || !ends);
            return None;
        }
        let known = self.down.iter_mut().find(|d| d.0 == id);
        match (known, phase) {
            (Some(d), _) => d.1 = at,
            (None, TouchPhase::Started) => {
                if self.down.is_empty() && !free(at) {
                    self.others.push(id);
                    return None;
                }
                self.down.push((id, at));
            }
            // Its beginning was somewhere else.
            (None, _) => return None,
        }
        if ends {
            self.down.retain(|d| d.0 != id);
        }
        let fingers: Vec<Finger> = (self.down.iter())
            .map(|(id, at)| Finger {
                id: *id as usize,
                at: [at[0] / window[0].max(1.0), at[1] / window[1].max(1.0)],
            })
            .collect();
        let mut all = self
            .pad
            .touch(now, &fingers, [0.0, 0.0, window[0], window[1]]);
        // The system has taken it away: it was the hand, or a gesture of its own.
        if *phase == TouchPhase::Cancelled {
            for i in &mut all {
                if *i == Input::Primary(false) {
                    *i = Input::Cancel;
                }
            }
        }
        let two = match &self.down[..] {
            [(_, a), (_, b), ..] => {
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                Some((mid, (a[0] - b[0]).hypot(a[1] - b[1])))
            }
            _ => None,
        };
        if let (Some((was, far)), Some((is, now))) = (self.two, two) {
            let by = [0, 1].map(|i| (is[i] - was[i]) / scale);
            if by != [0.0; 2] {
                all.push(Input::Scroll(by));
            }
            // Nearly on top of each other they say nothing about it.
            if far > 40.0 && now > 40.0 && far != now {
                all.push(Input::Pinch(now / far - 1.0));
            }
        }
        self.two = two;
        Some(all)
    }

    /// Another window has them now.
    pub fn leave(&mut self) -> Option<Input> {
        (self.down, self.two, self.others) = Default::default();
        self.pad.leave()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn wheel(dx: f32, dy: f32, ctrl: bool) -> WindowEvent {
        WindowEvent::Wheel {
            delta: WheelDelta::Lines { dx, dy },
            phase: rune::GesturePhase::Moved,
            mods: Mods {
                ctrl,
                cmd: ctrl,
                ..Mods::default()
            },
        }
    }

    #[test]
    fn fingers_move_the_canvas_and_a_wheel_zooms() {
        let (mut s, now) = (Scrolls::default(), Instant::now());
        let after = |ms: u64| now + Duration::from_millis(ms);
        assert_eq!(s.moves(&wheel(0.0, 1.0, false), None, now), None);
        assert_eq!(s.moves(&wheel(0.0, -3.0, false), None, now), None);
        let by = Input::Scroll([0.0, 0.25 * NOTCH]);
        assert_eq!(s.moves(&wheel(0.0, 0.25, false), None, now), Some(by));
        // A whole number in between is still the same finger, but not a second later.
        let one = Some(Input::Scroll([0.0, NOTCH]));
        assert_eq!(s.moves(&wheel(0.0, 1.0, false), None, after(100)), one);
        assert_eq!(s.moves(&wheel(0.0, 1.0, false), None, after(1200)), None);
        // A pinch comes with the key.
        assert_eq!(s.moves(&wheel(0.0, 0.25, true), None, after(1300)), None);
        // If the system knows it, that counts.
        assert_eq!(
            s.moves(&wheel(0.0, 0.5, false), Some(false), after(1300)),
            None
        );
        assert_eq!(
            s.moves(&wheel(0.0, 1.0, false), Some(true), after(3000)),
            one
        );
    }

    #[test]
    fn the_other_end_of_the_pen_erases() {
        let (mut t, on, off) = (
            Turned::default(),
            Input::Primary(true),
            Input::Primary(false),
        );
        let erase = Some(Input::Use(Tool::Eraser));
        assert_eq!(t.with(on, Tool::Text, true), [erase, None]);
        assert_eq!(
            t.with(Input::Move([1.0, 2.0]), Tool::Eraser, true),
            [None, None]
        );
        // Also if it is turned around in the air at once.
        assert_eq!(
            t.with(off, Tool::Eraser, false),
            [None, Some(Input::Use(Tool::Text))]
        );
        assert_eq!(t.with(off, Tool::Text, false), [None, None]);
        assert_eq!(t.with(on, Tool::Brush, false), [None, None]);
        // Whoever has the eraser keeps it.
        assert_eq!(t.with(on, Tool::Eraser, true), [None, None]);
        assert_eq!(t.with(off, Tool::Eraser, true), [None, None]);
        t.with(on, Tool::Brush, true);
        let back = Some(Input::Use(Tool::Brush));
        assert_eq!(t.with(Input::Cancel, Tool::Eraser, true), [None, back]);
    }

    const WINDOW: [f64; 2] = [2000.0, 1000.0];

    fn touch(
        s: &mut Screen,
        id: u64,
        phase: TouchPhase,
        x: f64,
        y: f64,
        ms: u64,
        from: Instant,
    ) -> Option<Vec<Input>> {
        let e = WindowEvent::Touch {
            id,
            phase,
            x: x as f32 / 2.0,
            y: y as f32 / 2.0,
            physical_x: x,
            physical_y: y,
        };
        // On the left there is a panel.
        s.touch(
            &e,
            WINDOW,
            2.0,
            |p| p[0] > 200.0,
            from + Duration::from_millis(ms),
        )
    }

    #[test]
    fn one_finger_on_the_screen_draws() {
        use TouchPhase::{Cancelled, Ended, Moved, Started};
        let (mut s, t) = (Screen::default(), Instant::now());
        let begin = vec![Input::Move([600.0, 500.0]), Input::Primary(true)];
        assert_eq!(
            touch(&mut s, 7, Started, 600.0, 500.0, 0, t),
            Some(begin.clone())
        );
        assert_eq!(
            touch(&mut s, 7, Moved, 700.0, 500.0, 10, t),
            Some(vec![Input::Move([700.0, 500.0])])
        );
        assert_eq!(
            touch(&mut s, 7, Ended, 700.0, 500.0, 20, t),
            Some(vec![Input::Primary(false)])
        );
        // One that the system takes away has drawn nothing.
        assert_eq!(touch(&mut s, 8, Started, 600.0, 500.0, 30, t), Some(begin));
        touch(&mut s, 8, Moved, 900.0, 500.0, 40, t);
        assert_eq!(
            touch(&mut s, 8, Cancelled, 900.0, 500.0, 50, t),
            Some(vec![Input::Cancel])
        );
        // On a panel it belongs to the panel until it is lifted, wherever it goes.
        assert_eq!(touch(&mut s, 9, Started, 100.0, 500.0, 60, t), None);
        assert_eq!(touch(&mut s, 9, Moved, 900.0, 500.0, 70, t), None);
        assert_eq!(touch(&mut s, 9, Ended, 900.0, 500.0, 80, t), None);
        assert!(s.others.is_empty() && s.leave().is_none());
    }

    #[test]
    fn two_fingers_on_the_screen_move_and_zoom() {
        use TouchPhase::{Ended, Moved, Started};
        let (mut s, t) = (Screen::default(), Instant::now());
        touch(&mut s, 1, Started, 600.0, 500.0, 0, t);
        // What was begun to be drawn is taken back.
        let all = touch(&mut s, 2, Started, 800.0, 500.0, 30, t).unwrap();
        assert_eq!(all, [Input::Cancel, Input::Move([700.0, 500.0])]);
        // Apart: twice as far, and the middle goes 100 px to the right, which are 50 points.
        let all = touch(&mut s, 2, Moved, 1000.0, 500.0, 40, t).unwrap();
        assert_eq!(
            all,
            [
                Input::Move([800.0, 500.0]),
                Input::Scroll([50.0, 0.0]),
                Input::Pinch(1.0)
            ]
        );
        // The one that stays does not draw.
        assert_eq!(touch(&mut s, 1, Ended, 600.0, 500.0, 50, t), Some(vec![]));
        assert_eq!(touch(&mut s, 2, Moved, 1200.0, 500.0, 60, t), Some(vec![]));
        assert_eq!(touch(&mut s, 2, Ended, 1200.0, 500.0, 70, t), Some(vec![]));
        assert_eq!(
            touch(&mut s, 3, Started, 600.0, 500.0, 80, t).unwrap()[1],
            Input::Primary(true)
        );
    }
}
