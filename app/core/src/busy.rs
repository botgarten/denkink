//! The one sign for "somebody is at it": three dots, lit one after the other. It is the same at the seats of agents, below a
//! question, beside a thought and on the shelf, so that one has to learn it only once.
//!
//! Rune moves it on its own. The window is not built again for it, so it goes on evenly, also while the hand draws.

use rune::{Color, Cycle, DotCycle, DotCycleDot, El, el};

/// How wide it is, points. It is as high, with the dots in the middle.
pub const WIDE: f32 = 21.0;
const DOT: f32 = 5.0;
/// From one dot to the next.
const STEP: f32 = 8.0;
/// Seconds until the first one is lit again, and how much of that is between two of them: a third, so that one is always lit
/// and there is no pause after the last one.
const ROUND: f32 = 1.2;
const LATER: f32 = 1.0 / 3.0;
/// Of a dot that is not lit.
const FAINT: f32 = 0.25;
const PER_SECOND: f32 = 30.0;

const fn dot(i: usize) -> DotCycleDot {
    DotCycleDot {
        x: i as f32 * STEP,
        y: (WIDE - DOT) / 2.0,
        size: DOT,
        radius: DOT / 2.0,
        still: 0.6,
        cycle: Some(Cycle {
            period: ROUND,
            phase: i as f32 * LATER,
            // It ends as it begins, so nothing jumps.
            stops: &[
                (0.0, FAINT),
                (0.1, 0.45),
                (0.2, 0.85),
                (0.27, 1.0),
                (0.34, 0.85),
                (0.48, 0.45),
                (0.62, FAINT),
                (1.0, FAINT),
            ],
            still: 0.6,
            fps: PER_SECOND,
        }),
    }
}

const DOTS: &[DotCycleDot] = &[dot(0), dot(1), dot(2)];

pub fn dots(color: Color) -> El {
    el().size(WIDE, WIDE).dot_cycle(DotCycle {
        view: WIDE,
        color,
        fps: PER_SECOND,
        dots: DOTS,
        // Nothing changes its place, and standing still it would look as if it had stopped.
        essential: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_never_jumps_and_one_is_lit_after_the_other() {
        let at = |i: usize, t: f64| DOTS[i].cycle.unwrap().sample(t);
        let (step, all) = (1.0 / 60.0, 0..3);
        for i in all.clone() {
            assert!(DOTS[i].x + DOT <= WIDE);
            for n in 0..300 {
                let t = f64::from(n) * step;
                assert!((at(i, t) - at(i, t + step)).abs() < 0.12, "{i} at {t}");
            }
        }
        let lit = |t| {
            let best = all.clone().max_by(|a, b| at(*a, t).total_cmp(&at(*b, t)));
            best.unwrap()
        };
        // One is always lit well, so it never looks as if it had stopped.
        for n in 0..120 {
            let t = f64::from(n) * step;
            assert!(at(lit(t), t) > 0.5, "at {t}");
        }
        let peaks = all
            .clone()
            .map(|i| f64::from(ROUND * (0.27 + i as f32 * LATER)));
        assert_eq!(peaks.map(lit).collect::<Vec<_>>(), [0, 1, 2]);
    }
}
