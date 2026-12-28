//! The picture above the README: the film's cards and lights on one canvas that goes on past its edges.

use crate::cards::{Spot, card_at};
use crate::draw::*;
use crate::film::{DENK, NAME, grid, wave};
use crate::gpu::{Look, Moment};
use crate::world::{YOU, tagged};
use std::f64::consts::TAU;

/// Less high than a picture of the film.
pub const HIGH: u32 = 860;

/// None of the camera: it is a drawing, not a shot.
pub const LOOK: Look = Look {
    bloom: 0.0,
    split: 0.0,
    dark: 0.0,
    grain: 0.0,
    flash: [0.0; 4],
    seed: 0.0,
    level: 1.0,
    warp: 0.0,
    pad: 0.0,
};

/// The film's cards as they lie here: which one, where, and how askew. The way goes through them in this order.
const CARDS: [(usize, P, f64); 6] = [
    (1, [240.0, -222.0], -0.06),
    (2, [578.0, -262.0], 0.04),
    (4, [900.0, -112.0], -0.035),
    (3, [835.0, 215.0], 0.05),
    (0, [455.0, 150.0], -0.04),
    (5, [945.0, -455.0], 0.05),
];
const SIZE: f64 = 0.50;

const LEFT: f64 = -850.0;

/// Agents at a table, each in a color.
const TEAM: [(&str, Color); 3] = [("scout", PINK), ("skeptic", ORANGE), ("designer", GREEN)];

fn icon(s: &mut Stage, m: P, wide: f64) {
    for j in (1..=8).rev() {
        let more = 5.0 * f64::from(j);
        let c = alpha(INK, 0.016);
        s.panel(
            [m[0], m[1] + 8.0],
            [wide + more; 2],
            wide * 0.24 + more / 2.0,
            c,
        );
    }
    s.panel(m, [wide; 2], wide * 0.24, [1.0; 4]);
    let k = wide / 460.0;
    let line = wave([m[0] - 16.0 * k, m[1] + 14.0 * k], 268.0 * k);
    s.line(&line, 44.0 * k, INK);
    s.line(&circle(line[line.len() - 1], 53.0 * k), 10.0 * k, INK);
}

/// A text that begins at `at`.
fn write(s: &mut Stage, words: &Text, at: P, size: f64, weight: f64, c: impl Fn(usize) -> Color) {
    let m = [at[0] + words.wide * size / 2.0, at[1]];
    s.write(words, m, size, weight, c, |_| Put::default());
}

pub fn moment(atlas: &Atlas) -> Moment {
    let mut s = Stage::new(atlas);
    grid(&mut s, 48.0, blend(PAPER, INK, 0.15), |_| 1.9);

    icon(&mut s, [LEFT + 62.0, -238.0], 124.0);
    let name = text(NAME, 0.05);
    write(&mut s, &name, [LEFT + 6.0, 32.0], 206.0, 0.15, |n| {
        if n >= DENK { BLUE } else { INK }
    });
    let soft_ink = blend(PAPER, INK, 0.78);
    let blue = |n| (2..5).contains(&n) || (9..12).contains(&n);
    let words = text("Think in ink. Without edges.", 0.02);
    write(&mut s, &words, [LEFT + 4.0, 142.0], 62.0, 0.105, |n| {
        if blue(n) { BLUE } else { soft_ink }
    });
    let words = text("Alone, together, and with agents.", 0.02);
    let pale = blend(PAPER, INK, 0.62);
    write(&mut s, &words, [LEFT + 4.0, 222.0], 42.0, 0.1, |_| pale);

    let way = through(&CARDS[..5].iter().map(|c| c.1).collect::<Vec<_>>(), false);
    s.line(&way, 17.0, blend(PAPER, GREEN, 0.25));
    s.line(&way, 8.5, GREEN);
    for (i, at, angle) in CARDS {
        let spot = Spot {
            at,
            angle,
            size: SIZE,
        };
        // Every card is there, and has its number.
        card_at(&mut s, i, spot);
    }

    // The person likes one of them, and has just drawn a ring around it.
    let (_, m, _) = CARDS[4];
    let liked: Path = ring(m, [205.0, 168.0], -1.25, TAU * 1.05)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let x = i as f64 / 64.0;
            [p[0] + 16.0 * x, p[1] - 16.0 * x]
        })
        .collect();
    s.line(&liked, 9.0, BLUE);
    let end = liked[liked.len() - 1];
    let lights = [[150.0, -48.0], [752.0, -372.0], [612.0, 338.0]];
    for ((name, c), p) in TEAM.into_iter().zip(lights) {
        tagged(&mut s, p, c, name, 0.8, 0.0, 1.0);
    }
    tagged(&mut s, end, YOU, "you", 0.8, 0.0, 1.0);
    s.moment()
}
