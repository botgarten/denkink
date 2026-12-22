//! The trackpad as a drawing pad: the finger's place on it is the place on the canvas.
//!
//! One finger draws. Two or more move the canvas and zoom, which arrives as ordinary scrolling and
//! pinching. `Pad` only knows fingers, so a touch screen can use it as well.

use crate::input::Input;
use std::time::{Duration, Instant};

/// A second finger that lands this soon after the first one, or after this little drawing, was
/// meant to move the canvas: the stroke is taken back.
const SECOND_FINGER: Duration = Duration::from_millis(150);
const BARELY_MOVED: f64 = 0.02;

/// Fingers now on the pad. Places from 0 to 1, from its upper left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: usize,
    pub at: [f64; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Up,
    Drawing {
        id: usize,
        since: Instant,
        from: [f64; 2],
        moved: f64,
    },
    /// Several fingers were down. Nothing is drawn before all of them are up.
    Moving,
}

#[derive(Default)]
pub struct Pad {
    state: State,
}

/// The part of the window, [x, y, width, height], that a pad of this shape covers.
pub fn frame(window: [f64; 2], pad: [f64; 2], share: f64) -> [f64; 4] {
    let scale = (window[0] / pad[0]).min(window[1] / pad[1]) * share;
    let size = pad.map(|v| v * scale);
    [
        (window[0] - size[0]) / 2.0,
        (window[1] - size[1]) / 2.0,
        size[0],
        size[1],
    ]
}

impl Pad {
    /// `frame`: where the pad lies in the window.
    pub fn touch(&mut self, now: Instant, fingers: &[Finger], frame: [f64; 4]) -> Vec<Input> {
        let place =
            |at: [f64; 2]| Input::Move([frame[0] + at[0] * frame[2], frame[1] + at[1] * frame[3]]);
        let mut out = Vec::new();
        if let State::Drawing {
            id,
            since,
            from,
            moved,
        } = &mut self.state
        {
            let finger = fingers.iter().find(|f| f.id == *id);
            if fingers.len() > 1 {
                let slip = now.duration_since(*since) < SECOND_FINGER || *moved < BARELY_MOVED;
                out.push(if slip {
                    Input::Cancel
                } else {
                    Input::Primary(false)
                });
                self.state = State::Moving;
            } else if let Some(f) = finger {
                let step = (f.at[0] - from[0]).hypot(f.at[1] - from[1]);
                if step > 0.0 {
                    *moved += step;
                    *from = f.at;
                    out.push(place(f.at));
                }
                return out;
            } else {
                out.push(Input::Primary(false));
                self.state = State::Up;
            }
        }
        match (self.state, fingers) {
            (_, []) => self.state = State::Up,
            (State::Up, [f]) => {
                out.push(place(f.at));
                out.push(Input::Primary(true));
                self.state = State::Drawing {
                    id: f.id,
                    since: now,
                    from: f.at,
                    moved: 0.0,
                };
            }
            (_, [_]) => {}
            (_, many) => {
                self.state = State::Moving;
                // Zooming keeps the place between the fingers.
                let n = many.len() as f64;
                let mid = [0, 1].map(|i| many.iter().map(|f| f.at[i]).sum::<f64>() / n);
                out.push(place(mid));
            }
        }
        out
    }

    /// Ends whatever is going on.
    pub fn leave(&mut self) -> Option<Input> {
        let state = std::mem::take(&mut self.state);
        matches!(state, State::Drawing { .. }).then_some(Input::Primary(false))
    }
}

#[cfg(target_os = "macos")]
pub mod mac {
    use super::Finger;
    use block2::RcBlock;
    use objc2::encode::{Encode, Encoding};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use std::sync::atomic::{AtomicU32, Ordering};

    const GESTURE_EVENTS: u64 = 1 << 29;
    /// `NSTouchTypeMaskIndirect`: touches on something that is not the screen.
    const INDIRECT: u64 = 1 << 1;
    /// `NSTouchPhaseEnded` and `NSTouchPhaseCancelled`.
    const GONE: u64 = 8 | 16;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Pair {
        x: f64,
        y: f64,
    }

    // SAFETY: the layout of NSPoint on 64 bit systems.
    unsafe impl Encode for Pair {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        w: f64,
        h: f64,
    }

    // SAFETY: the layout of NSSize on 64 bit systems.
    unsafe impl Encode for Size {
        const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }

    /// Calls back with the fingers and the size of the trackpad whenever a finger changes.
    pub fn watch(f: impl Fn(&[Finger], [f64; 2]) + 'static) {
        let handler = RcBlock::new(move |event: *mut AnyObject| -> *mut AnyObject {
            // SAFETY: AppKit calls this on the main thread with a gesture event, which is the only
            // kind that `allTouches` accepts. The types match NSTouch.h.
            unsafe {
                let touches: Retained<AnyObject> = msg_send![event, allTouches];
                let touches: Retained<AnyObject> = msg_send![&touches, allObjects];
                let count: usize = msg_send![&touches, count];
                let mut fingers = Vec::with_capacity(count);
                let mut size = [0.0; 2];
                for i in 0..count {
                    let t: Retained<AnyObject> = msg_send![&touches, objectAtIndex: i];
                    let kind: isize = msg_send![&t, type];
                    let phase: u64 = msg_send![&t, phase];
                    let resting: Bool = msg_send![&t, isResting];
                    if kind != 1 || resting.as_bool() {
                        continue;
                    }
                    let s: Size = msg_send![&t, deviceSize];
                    size = [s.w, s.h];
                    if phase & GONE == 0 {
                        let p: Pair = msg_send![&t, normalizedPosition];
                        let id: Retained<AnyObject> = msg_send![&t, identity];
                        fingers.push(Finger {
                            id: msg_send![&id, hash],
                            // AppKit counts from the lower edge.
                            at: [p.x, 1.0 - p.y],
                        });
                    }
                }
                // Gesture events without any touch say nothing about the fingers.
                if size[0] > 0.0 && size[1] > 0.0 {
                    f(&fingers, size);
                }
            }
            event
        });
        // SAFETY: a class method of NSEvent. AppKit copies the block and keeps it, and the app never
        // removes the monitor. This is the main thread.
        let monitor: Option<Retained<AnyObject>> = unsafe {
            msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: GESTURE_EVENTS, handler: &*handler]
        };
        std::mem::forget(monitor);
    }

    /// How hard is pressed, in 65,536ths. `u32::MAX`: nobody knows.
    static PRESSURE: AtomicU32 = AtomicU32::new(u32::MAX);

    /// Presses and moves of the left button, and what pens and trackpads say in between.
    const PRESSED: u64 = 1 << 1 | 1 << 6 | 1 << TABLET | 1 << TRACKPAD;
    /// `NSEventTypeTabletPoint`, `NSEventTypePressure` and `NSEventSubtypeTabletPoint`.
    const TABLET: usize = 23;
    const TRACKPAD: usize = 34;
    const PEN: i16 = 1;

    /// Keeps the pressure of the trackpad, or of a pen on a tablet.
    pub fn watch_pressure() {
        let handler = RcBlock::new(move |event: *mut AnyObject| -> *mut AnyObject {
            // SAFETY: AppKit calls this on the main thread with one of the events asked for. All of
            // them have a pressure, only mouse events a subtype and only those of a trackpad a stage.
            let p: Option<f32> = unsafe {
                let kind: usize = msg_send![event, type];
                let p: f32 = msg_send![event, pressure];
                match kind {
                    TRACKPAD => {
                        let stage: isize = msg_send![event, stage];
                        // It counts from 0 again after the second click.
                        match stage {
                            0 => None,
                            1 => Some(0.3 + 0.7 * p.clamp(0.0, 1.0)),
                            _ => Some(1.0),
                        }
                    }
                    TABLET => Some(p),
                    // For anything but a pen, mouse events only tell that the button is down.
                    _ => {
                        let subtype: i16 = msg_send![event, subtype];
                        if subtype != PEN {
                            return event;
                        }
                        Some(p)
                    }
                }
            };
            let p = p.map_or(u32::MAX, |p| (p.clamp(0.0, 1.0) * 65_536.0) as u32);
            PRESSURE.store(p, Ordering::Relaxed);
            event
        });
        // SAFETY: as in `watch`.
        let monitor: Option<Retained<AnyObject>> = unsafe {
            msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: PRESSED, handler: &*handler]
        };
        std::mem::forget(monitor);
    }

    pub fn pressure() -> Option<f32> {
        let p = PRESSURE.load(Ordering::Relaxed);
        (p != u32::MAX).then_some(p as f32 / 65_536.0)
    }

    /// Asks AppKit to report touches over the window, or no longer.
    pub fn report_touches(on: bool) {
        let mask: u64 = if on { INDIRECT } else { 0 };
        // SAFETY: called on the main thread, from an event of the key window. The property exists on
        // every NSView.
        unsafe {
            let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
            let window: Option<Retained<AnyObject>> = msg_send![&app, keyWindow];
            let Some(window) = window else { return };
            let view: Option<Retained<AnyObject>> = msg_send![&window, contentView];
            let mut views: Vec<_> = view.into_iter().collect();
            while let Some(v) = views.pop() {
                let () = msg_send![&v, setAllowedTouchTypes: mask];
                let below: Retained<AnyObject> = msg_send![&v, subviews];
                let count: usize = msg_send![&below, count];
                for i in 0..count {
                    views.push(msg_send![&below, objectAtIndex: i]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: [f64; 4] = [100.0, 50.0, 1000.0, 500.0];

    fn finger(id: usize, x: f64, y: f64) -> Finger {
        Finger { id, at: [x, y] }
    }

    #[test]
    fn the_pad_keeps_its_shape_in_the_window() {
        let f = frame([1000.0, 1000.0], [160.0, 100.0], 0.5);
        assert_eq!(f, [250.0, 343.75, 500.0, 312.5]);
    }

    #[test]
    fn one_finger_draws_where_it_is() {
        let (mut p, now) = (Pad::default(), Instant::now());
        assert_eq!(
            p.touch(now, &[finger(1, 0.0, 0.0)], FRAME),
            [Input::Move([100.0, 50.0]), Input::Primary(true)]
        );
        assert_eq!(p.touch(now, &[finger(1, 0.0, 0.0)], FRAME), []);
        assert_eq!(
            p.touch(now, &[finger(1, 0.5, 1.0)], FRAME),
            [Input::Move([600.0, 550.0])]
        );
        assert_eq!(p.touch(now, &[], FRAME), [Input::Primary(false)]);
        // The next stroke starts at its own place, whatever came before.
        assert_eq!(
            p.touch(now, &[finger(2, 1.0, 0.0)], FRAME)[0],
            Input::Move([1100.0, 50.0])
        );
    }

    #[test]
    fn a_quick_second_finger_takes_the_stroke_back() {
        let (mut p, now) = (Pad::default(), Instant::now());
        p.touch(now, &[finger(1, 0.2, 0.2)], FRAME);
        let two = [finger(1, 0.2, 0.2), finger(2, 0.4, 0.4)];
        let soon = now + Duration::from_millis(40);
        assert_eq!(p.touch(soon, &two, FRAME)[0], Input::Cancel);
        // The finger that stays does not draw.
        assert_eq!(p.touch(soon, &two[1..], FRAME), []);
        assert_eq!(p.touch(soon, &[], FRAME), []);
        assert_eq!(p.touch(soon, &two[..1], FRAME)[1], Input::Primary(true));
    }

    #[test]
    fn a_late_second_finger_keeps_the_stroke() {
        let (mut p, now) = (Pad::default(), Instant::now());
        p.touch(now, &[finger(1, 0.2, 0.2)], FRAME);
        p.touch(now, &[finger(1, 0.6, 0.2)], FRAME);
        let two = [finger(1, 0.6, 0.2), finger(2, 0.4, 0.4)];
        let late = now + Duration::from_secs(1);
        assert_eq!(p.touch(late, &two, FRAME)[0], Input::Primary(false));
        assert_eq!(p.leave(), None);
    }
}
