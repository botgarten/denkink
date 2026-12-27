//! What fingers on the canvas mean. One draws, two move and zoom, a tap with two takes back, one with three brings back.
//! Three that go to the side turn to the next place, as one turns a page.
//!
//! The board knows one pointer. So there is one rule for everything here: at most one finger is that pointer, and
//! whatever it has begun is either ended or taken back before anything else begins.

use denkink_core::input::Input;
use rune::TouchPhase;

type P = [f64; 2];

/// Seconds. A second finger that comes this soon was meant from the beginning, so what the first one drew was not.
const TOGETHER: f64 = 0.35;
/// Points. If the first has drawn more than this by then, it draws, and the second one is a hand that rests.
const DRAWN: f64 = 24.0;
/// A tap takes no more seconds than this, and moves no farther than this in points.
const TAP: f64 = 0.32;
const STILL: f64 = 12.0;
/// Three fingers have to go this far to the side, and twice as far as up or down.
const TURNS: f64 = 44.0;
/// Fingers that hardly change their distance only move the canvas. This many points begin a zoom.
const ZOOMS: f64 = 14.0;

#[derive(Clone, Copy)]
struct Finger {
    id: u64,
    from: P,
    at: P,
}

fn distance(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Doing {
    #[default]
    Nothing,
    /// This finger is the pointer, and presses.
    Draws(u64),
    /// This one does something where it is let go, and moves the canvas if it does not stand still.
    Taps(u64),
    Pushes(u64),
    /// Two or more move the canvas.
    Moves {
        zooms: bool,
        /// How far the first two were apart.
        apart: f64,
    },
    /// Three that came together. Whether they turn to another place is seen by where they go.
    Swipes,
    /// Until all are up: what was meant is done, and whatever is left on the glass means nothing.
    Waits,
}

/// All that fingers do on the canvas. Places are in points.
#[derive(Default)]
pub struct Fingers {
    down: Vec<Finger>,
    doing: Doing,
    /// When the first one came, by the clock of the events.
    since: f64,
    /// The most that were down at once, and the farthest that any of them went.
    most: usize,
    far: f64,
    /// They have turned to the next place, or to the one before.
    turned: Option<bool>,
}

impl Fingers {
    /// True for the next place, false for the one before. Only once for each swipe.
    pub fn turned(&mut self) -> Option<bool> {
        self.turned.take()
    }

    /// What a finger does now, as the board understands it. `scale`: pixels per point. `taps`: the tool does something
    /// at a place, and nothing on the way, so a finger that moves can have the canvas.
    pub fn touch(
        &mut self,
        (id, phase): (u64, TouchPhase),
        at: P,
        time: f64,
        scale: f64,
        taps: bool,
    ) -> Vec<Input> {
        let mut out = Vec::new();
        let px = at.map(|v| v * scale);
        match phase {
            TouchPhase::Started => {
                // One that never ended would draw for ever.
                if self.down.iter().any(|f| f.id == id) {
                    out = self.leave();
                }
                if self.down.is_empty() {
                    (self.since, self.most, self.far) = (time, 0, 0.0);
                }
                self.down.push(Finger { id, from: at, at });
                self.most = self.most.max(self.down.len());
                let soon = time - self.since <= TOGETHER && self.far <= DRAWN;
                match self.doing {
                    Doing::Nothing if taps => self.doing = Doing::Taps(id),
                    Doing::Nothing => {
                        out.extend([Input::Move(px), Input::Primary(true)]);
                        self.doing = Doing::Draws(id);
                    }
                    Doing::Draws(_) if soon => {
                        out.push(Input::Cancel);
                        self.move_with_two();
                    }
                    Doing::Moves { zooms: false, .. } if soon && self.down.len() == 3 => {
                        self.doing = Doing::Swipes;
                    }
                    Doing::Taps(_) | Doing::Pushes(_) | Doing::Moves { .. } | Doing::Swipes => {
                        self.move_with_two()
                    }
                    Doing::Draws(_) | Doing::Waits => {}
                }
            }
            TouchPhase::Moved => {
                let before = self.two();
                let Some(f) = self.down.iter_mut().find(|f| f.id == id) else {
                    return out;
                };
                let was = std::mem::replace(&mut f.at, at);
                self.far = self.far.max(distance(f.from, at));
                match self.doing {
                    Doing::Draws(first) if first == id => out.push(Input::Move(px)),
                    Doing::Taps(first) if first == id && self.far > STILL => {
                        self.doing = Doing::Pushes(id);
                    }
                    Doing::Pushes(first) if first == id => {
                        out.push(Input::Scroll([at[0] - was[0], at[1] - was[1]]));
                    }
                    Doing::Moves { zooms, apart } => {
                        let ((m, d), (n, e)) = (before, self.two());
                        if m != n {
                            out.push(Input::Scroll([n[0] - m[0], n[1] - m[1]]));
                        }
                        if zooms && d != e {
                            // What is between the fingers stays between them.
                            out.push(Input::Move(n.map(|v| v * scale)));
                            out.push(Input::Pinch(e / d - 1.0));
                        } else if (e - apart).abs() > ZOOMS {
                            self.doing = Doing::Moves { zooms: true, apart };
                        }
                    }
                    Doing::Swipes => {
                        let n = self.down.len() as f64;
                        let gone = |i: usize| -> f64 {
                            self.down.iter().map(|f| f.at[i] - f.from[i]).sum::<f64>() / n
                        };
                        let (x, y) = (gone(0), gone(1));
                        if x.abs() > TURNS && x.abs() > 2.0 * y.abs() {
                            // The canvas goes along with the fingers, so what comes is on the other side.
                            self.turned = Some(x < 0.0);
                            self.doing = Doing::Waits;
                        } else if y.abs() > TURNS || self.far > 3.0 * TURNS {
                            // They want to move the canvas.
                            self.move_with_two();
                        }
                    }
                    _ => {}
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let before = self.down.len();
                self.down.retain(|f| f.id != id);
                if self.down.len() == before {
                    return out;
                }
                let gone = phase == TouchPhase::Cancelled;
                if gone {
                    // The system wanted something with it, so it was no tap.
                    self.far = f64::INFINITY;
                }
                match self.doing {
                    Doing::Draws(first) if first == id => {
                        out.push(if gone {
                            Input::Cancel
                        } else {
                            Input::Primary(false)
                        });
                        self.doing = Doing::Waits;
                    }
                    Doing::Taps(first) if first == id => {
                        if !gone {
                            out.extend([
                                Input::Move(px),
                                Input::Primary(true),
                                Input::Primary(false),
                            ]);
                        }
                        self.doing = Doing::Waits;
                    }
                    Doing::Pushes(first) if first == id => self.doing = Doing::Waits,
                    // One finger that is left over does not begin a line.
                    Doing::Moves { .. } if self.down.len() < 2 => self.doing = Doing::Waits,
                    Doing::Moves { .. } => self.move_with_two(),
                    // Too few are left for that, and a tap is over.
                    Doing::Swipes => self.doing = Doing::Waits,
                    _ => {}
                }
                if self.down.is_empty() {
                    let short = time - self.since <= TAP && self.far <= STILL;
                    match self.most {
                        2 if short => out.push(Input::Undo),
                        3 if short => out.push(Input::Redo),
                        _ => {}
                    }
                    self.doing = Doing::Nothing;
                }
            }
        }
        out
    }

    /// Forgets all fingers, as if the system had taken them: something comes over the canvas in the middle of a line.
    pub fn leave(&mut self) -> Vec<Input> {
        let draws = matches!(self.doing, Doing::Draws(_));
        *self = Self::default();
        if draws {
            vec![Input::Cancel]
        } else {
            Vec::new()
        }
    }

    /// From here on, distances count from where the fingers are now. A zoom that has begun goes on.
    fn move_with_two(&mut self) {
        let zooms = matches!(self.doing, Doing::Moves { zooms: true, .. });
        let apart = self.two().1;
        self.doing = Doing::Moves { zooms, apart };
    }

    /// The middle of the first two, and how far they are apart. More fingers change nothing.
    fn two(&self) -> (P, f64) {
        let [a, b, ..] = self.down[..] else {
            return ([0.0; 2], 1.0);
        };
        let middle = [0, 1].map(|i| (a.at[i] + b.at[i]) / 2.0);
        (middle, distance(a.at, b.at).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::{Cancelled, Ended, Moved, Started};

    /// Each step: which finger, what it does, where, and when.
    fn all(steps: &[(u64, TouchPhase, P, f64)], taps: bool) -> Vec<Input> {
        let mut f = Fingers::default();
        let step = |&(id, phase, at, time): &_| f.touch((id, phase), at, time, 2.0, taps);
        steps.iter().flat_map(step).collect()
    }

    #[test]
    fn one_finger_draws() {
        let out = all(
            &[
                (1, Started, [10.0, 10.0], 0.0),
                (1, Moved, [20.0, 10.0], 0.01),
                (1, Ended, [20.0, 10.0], 0.02),
            ],
            false,
        );
        let (a, b) = (Input::Move([20.0, 20.0]), Input::Move([40.0, 20.0]));
        assert_eq!(out, [a, Input::Primary(true), b, Input::Primary(false)]);
    }

    /// What the first of two fingers has drawn by then is taken back, and what is between them stays there.
    #[test]
    fn two_fingers_move_and_zoom() {
        let out = all(
            &[
                (1, Started, [100.0, 100.0], 0.0),
                (1, Moved, [102.0, 100.0], 0.02),
                (2, Started, [202.0, 100.0], 0.05),
                (2, Moved, [202.0, 110.0], 0.5),
                (1, Moved, [62.0, 100.0], 0.6),
                (1, Moved, [22.0, 100.0], 0.7),
                (1, Ended, [22.0, 100.0], 0.8),
                (2, Moved, [300.0, 300.0], 0.9),
                (2, Ended, [300.0, 300.0], 1.0),
            ],
            false,
        );
        assert_eq!(out[3], Input::Cancel);
        assert_eq!(out[4], Input::Scroll([0.0, 5.0]));
        assert_eq!(out[5], Input::Scroll([-20.0, 0.0]));
        // The distance has changed enough: from now on it zooms.
        assert_eq!(out[6], Input::Scroll([-20.0, 0.0]));
        assert_eq!(out[7], Input::Move([224.0, 210.0]));
        assert!(matches!(out[8], Input::Pinch(z) if (0.2..0.4).contains(&z)));
        // The finger that is left does nothing.
        assert_eq!(out.len(), 9);
    }

    #[test]
    fn taps_with_more_fingers_take_back_and_bring_back() {
        let tap = |n: u64, hold: f64, last: TouchPhase| {
            let mut s: Vec<_> = (0..n)
                .map(|i| (i, Started, [50.0 * i as f64, 9.0], 0.01))
                .collect();
            s.extend((0..n).map(|i| (i, last, [50.0 * i as f64, 9.0], hold)));
            all(&s, false).into_iter().skip(3).collect::<Vec<_>>()
        };
        assert_eq!(tap(2, 0.2, Ended), [Input::Undo]);
        assert_eq!(tap(3, 0.2, Ended), [Input::Redo]);
        assert_eq!(tap(4, 0.2, Ended), []);
        assert_eq!(tap(2, 1.0, Ended), []);
        assert_eq!(tap(2, 0.2, Cancelled), []);
    }

    /// To the side with three, and nothing is drawn, moved or brought back on the way.
    #[test]
    fn three_fingers_turn_to_another_place() {
        let swipe = |by: P, late: f64| {
            let mut f = Fingers::default();
            let mut out = Vec::new();
            let mut turns = Vec::new();
            let at =
                |i: u64, part: f64| [80.0 * i as f64 + 90.0 + by[0] * part, 300.0 + by[1] * part];
            let mut step = |id, phase, at, time| {
                out.extend(f.touch((id, phase), at, time, 2.0, false));
                turns.extend(f.turned());
            };
            for i in 0..3 {
                step(
                    i,
                    Started,
                    at(i, 0.0),
                    0.02 + if i == 2 { late } else { 0.0 },
                );
            }
            for k in 1..=10 {
                for i in 0..3 {
                    step(
                        i,
                        Moved,
                        at(i, f64::from(k) / 10.0),
                        late + 0.1 + f64::from(k) * 0.01,
                    );
                }
            }
            (0..3).for_each(|i| step(i, Ended, at(i, 1.0), late + 0.25));
            assert!(f.doing == Doing::Nothing && f.down.is_empty());
            out.retain(|i| !matches!(i, Input::Move(_)));
            (turns, out)
        };
        let nothing = vec![Input::Primary(true), Input::Cancel];
        assert_eq!(swipe([-120.0, 10.0], 0.0), (vec![true], nothing.clone()));
        assert_eq!(swipe([120.0, -30.0], 0.0), (vec![false], nothing.clone()));
        // Too short.
        assert_eq!(swipe([30.0, 0.0], 0.0), (vec![], nothing));
        // Up, or a third finger that comes later: the canvas is moved as ever.
        for (by, late) in [([10.0, -200.0], 0.0), ([-200.0, 0.0], 0.6)] {
            let (turns, out) = swipe(by, late);
            assert!(turns.is_empty());
            assert!(out.iter().any(|i| matches!(i, Input::Scroll(_))), "{by:?}");
        }
    }

    /// Somebody draws, and the hand comes down beside it.
    #[test]
    fn a_hand_that_rests_does_not_end_a_line() {
        let out = all(
            &[
                (1, Started, [0.0, 0.0], 0.0),
                (1, Moved, [60.0, 0.0], 0.1),
                (2, Started, [200.0, 300.0], 0.2),
                (2, Moved, [205.0, 300.0], 0.3),
                (1, Moved, [90.0, 0.0], 0.4),
                (1, Ended, [90.0, 0.0], 0.5),
                (2, Ended, [205.0, 300.0], 0.6),
            ],
            false,
        );
        assert!(!out.contains(&Input::Cancel));
        assert_eq!(out[3..], [Input::Move([180.0, 0.0]), Input::Primary(false)]);
    }

    /// With a tool for letters, a finger that moves has the canvas, and only a tap writes.
    #[test]
    fn a_tool_that_taps_leaves_the_canvas_to_the_finger() {
        let still = [(1, Started, [5.0; 2], 0.0), (1, Ended, [6.0; 2], 0.9)];
        let press = [
            Input::Move([12.0; 2]),
            Input::Primary(true),
            Input::Primary(false),
        ];
        assert_eq!(all(&still, true), press);
        let moves = [
            (1, Started, [5.0; 2], 0.0),
            (1, Moved, [30.0, 5.0], 0.1),
            (1, Moved, [40.0, 5.0], 0.2),
            (1, Ended, [40.0, 5.0], 0.3),
        ];
        assert_eq!(all(&moves, true), [Input::Scroll([10.0, 0.0])]);
    }

    /// Whatever fingers do, a press is always ended, and nothing begins before that.
    #[test]
    fn every_press_ends() {
        let mut seed = 7_u64;
        let mut dice = |n: u64| {
            seed = seed
                .wrapping_mul(0x5851_f42d_4c95_7f2d)
                .wrapping_add(0x1405_7b7e_f767_814f);
            (seed >> 33) % n
        };
        for _ in 0..3000 {
            let (mut f, mut pressed, mut time) = (Fingers::default(), false, 0.0);
            let taps = dice(3) == 0;
            let mut check = |out: Vec<Input>| {
                for i in out {
                    match i {
                        Input::Primary(on) => {
                            assert_ne!(pressed, on);
                            pressed = on;
                        }
                        Input::Cancel => {
                            assert!(pressed);
                            pressed = false;
                        }
                        Input::Move(_) => {}
                        Input::Pinch(z) => assert!(!pressed && z.is_finite() && z > -1.0),
                        _ => assert!(!pressed, "{i:?} in the middle of a press"),
                    }
                }
                pressed
            };
            for _ in 0..40 {
                time += dice(200) as f64 / 1000.0;
                let phase = [Started, Moved, Moved, Moved, Ended, Cancelled][dice(6) as usize];
                let at = [dice(400) as f64, dice(800) as f64];
                let pressed = check(f.touch((dice(4), phase), at, time, 3.0, taps));
                assert_eq!(pressed, matches!(f.doing, Doing::Draws(_)));
                assert!(f.turned().is_none() || !pressed);
                if dice(50) == 0 {
                    assert!(!check(f.leave()));
                }
            }
            for id in 0..4 {
                check(f.touch((id, Ended), [0.0; 2], time, 3.0, taps));
            }
            assert!(!check(Vec::new()) && f.down.is_empty() && f.doing == Doing::Nothing);
        }
    }
}
