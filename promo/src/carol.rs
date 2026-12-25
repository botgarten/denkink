//! The music of the Christmas demo: a music box, sleigh bells and a few soft instruments that play "Jingle Bells"
//! (James Lord Pierpont, 1857, free for everybody), and the sounds of what is seen. The app says when that is.

use crate::music::{Filter, Noise, Saw, Sound, kick, master, mix, pan, pitch, play, room};
use anyhow::Context as _;
use std::f64::consts::TAU;

/// 100 beats a minute.
const BAR: f64 = 2.4;
const STEP: f64 = BAR / 8.0;
const BARS: f64 = 28.0;

/// Half tones from A4, and how long, in eighths. G major.
type Tune = [(f64, f64)];
const LOW: f64 = -7.0; // D
const E: f64 = -5.0;
const FIS: f64 = -3.0;
const G: f64 = -2.0;
const A: f64 = 0.0;
const B: f64 = 2.0;
const C: f64 = 3.0;
const D: f64 = 5.0;
const HIGH: f64 = 7.0; // E

const VERSE: [&Tune; 8] = [
    &[
        (LOW, 1.0),
        (B, 1.0),
        (A, 1.0),
        (G, 1.0),
        (LOW, 3.0),
        (LOW, 0.5),
        (LOW, 0.5),
    ],
    &[(LOW, 1.0), (B, 1.0), (A, 1.0), (G, 1.0), (E, 4.0)],
    &[(E, 1.0), (C, 1.0), (B, 1.0), (A, 1.0), (FIS, 4.0)],
    &[(D, 1.0), (D, 1.0), (C, 1.0), (A, 1.0), (B, 4.0)],
    &[(LOW, 1.0), (B, 1.0), (A, 1.0), (G, 1.0), (LOW, 4.0)],
    &[(LOW, 1.0), (B, 1.0), (A, 1.0), (G, 1.0), (E, 3.0), (E, 1.0)],
    &[
        (E, 1.0),
        (C, 1.0),
        (B, 1.0),
        (A, 1.0),
        (D, 1.0),
        (D, 1.0),
        (D, 1.0),
        (D, 1.0),
    ],
    &[
        (HIGH, 1.0),
        (D, 1.0),
        (C, 1.0),
        (A, 1.0),
        (G, 2.0),
        (D, 2.0),
    ],
];
const CHORUS: [&Tune; 8] = [
    &[(B, 1.0), (B, 1.0), (B, 2.0), (B, 1.0), (B, 1.0), (B, 2.0)],
    &[(B, 1.0), (D, 1.0), (G, 1.5), (A, 0.5), (B, 4.0)],
    &[
        (C, 1.0),
        (C, 1.0),
        (C, 1.5),
        (C, 0.5),
        (C, 1.0),
        (B, 1.0),
        (B, 1.0),
        (B, 0.5),
        (B, 0.5),
    ],
    &[(B, 1.0), (A, 1.0), (A, 1.0), (B, 1.0), (A, 2.0), (D, 2.0)],
    &[(B, 1.0), (B, 1.0), (B, 2.0), (B, 1.0), (B, 1.0), (B, 2.0)],
    &[(B, 1.0), (D, 1.0), (G, 1.5), (A, 0.5), (B, 4.0)],
    &[
        (C, 1.0),
        (C, 1.0),
        (C, 1.5),
        (C, 0.5),
        (C, 1.0),
        (B, 1.0),
        (B, 1.0),
        (B, 0.5),
        (B, 0.5),
    ],
    &[(D, 1.0), (D, 1.0), (C, 1.0), (A, 1.0), (G, 4.0)],
];

/// The lowest note and three above it.
type Chord = (f64, [f64; 3]);
const ON_G: Chord = (-26.0, [-14.0, -10.0, -7.0]);
const ON_C: Chord = (-21.0, [-14.0, -9.0, -5.0]);
const ON_A: Chord = (-24.0, [-12.0, -9.0, -5.0]);
const ON_D: Chord = (-31.0, [-15.0, -12.0, -7.0]);
/// Both halves of each bar.
const UNDER_VERSE: [[Chord; 2]; 8] = [
    [ON_G, ON_G],
    [ON_G, ON_C],
    [ON_A, ON_D],
    [ON_D, ON_G],
    [ON_G, ON_G],
    [ON_G, ON_C],
    [ON_A, ON_D],
    [ON_D, ON_G],
];
const UNDER_CHORUS: [[Chord; 2]; 8] = [
    [ON_G, ON_G],
    [ON_G, ON_G],
    [ON_C, ON_G],
    [ON_A, ON_D],
    [ON_G, ON_G],
    [ON_G, ON_G],
    [ON_C, ON_G],
    [ON_D, ON_G],
];

fn silence() -> Sound {
    vec![[0.0; 2]; (BARS * BAR * crate::music::RATE as f64) as usize]
}

/// A comb of steel that is plucked.
fn music_box(out: &mut Sound, at: f64, n: f64, loud: f64, p: f64) {
    let f = pitch(n);
    play(out, at, 2.6, |t| {
        let one = |k: f64, a: f64, d: f64| (t * f * k * TAU).sin() * a * (-t * d).exp();
        let v =
            one(1.0, 1.0, 2.6) + one(2.0, 0.22, 4.5) + one(5.4, 0.16, 13.0) + one(8.9, 0.07, 30.0);
        pan(v * (1.0 - (-t * 1800.0).exp()) * loud * 0.30, p)
    });
}

/// A small bell.
fn bell(out: &mut Sound, at: f64, n: f64, loud: f64, p: f64) {
    let f = pitch(n);
    play(out, at, 2.8, |t| {
        let one = |k: f64, a: f64, d: f64| (t * f * k * TAU).sin() * a * (-t * d).exp();
        let v = one(1.0, 1.0, 2.0) + one(2.76, 0.42, 4.0) + one(5.4, 0.2, 8.0);
        pan(v * (1.0 - (-t * 2500.0).exp()) * loud * 0.2, p)
    });
}

/// A piano with felt on its strings.
fn felt(out: &mut Sound, at: f64, n: f64, loud: f64, long: f64) {
    let f = pitch(n);
    play(out, at, long + 0.5, |t| {
        let tone: f64 = (1..=5)
            .map(|k| {
                let k = f64::from(k);
                (t * f * k * (1.0 + 0.0003 * k * k) * TAU).sin() * (-t * (1.1 + k * 0.9)).exp()
                    / (k * k)
            })
            .sum();
        let let_go = (1.0 - (t - long) / 0.4).clamp(0.0, 1.0);
        pan(
            tone * (1.0 - (-t * 220.0).exp()) * let_go * loud * 0.26,
            n * 0.02 + 0.2,
        )
    });
}

fn plucked(out: &mut Sound, at: f64, n: f64, loud: f64) {
    let f = pitch(n);
    play(out, at, 0.8, |t| {
        let one = |k: f64, a: f64, d: f64| (t * f * k * TAU).sin() * a * (-t * d).exp();
        let v = one(1.0, 1.0, 4.5) + one(2.0, 0.5, 8.0) + one(3.0, 0.2, 14.0);
        let v = v * (1.0 - (-t * 600.0).exp()) * loud * 0.42;
        [v, v]
    });
}

fn sleigh(out: &mut Sound, at: f64, loud: f64, seed: u64) {
    let mut n = Noise(0xbe11 + seed * 977);
    let mut f = [Filter::default(); 2];
    let tones =
        [4310.0, 5270.0, 6120.0, 7480.0, 8890.0].map(|f| f * (1.0 + 0.01 * (seed % 5) as f64));
    play(out, at, 0.3, |t| {
        // Many small bells that do not hit together.
        let hits = (-t * 24.0).exp()
            + 0.6
                * if t > 0.045 {
                    (-(t - 0.045) * 22.0).exp()
                } else {
                    0.0
                };
        let ring: f64 = tones.iter().map(|f| (t * f * TAU).sin()).sum::<f64>() / 5.0;
        let v = f[0].run(n.next() * 0.55 + ring * 0.8, 5600.0, 1.2)[2];
        pan(f[1].run(v, 11_000.0, 0.7)[0] * hits * loud * 0.16, -0.35)
    });
}

fn brush(out: &mut Sound, at: f64, loud: f64, seed: u64) {
    let mut n = Noise(0xb1 + seed * 53);
    let mut f = Filter::default();
    play(out, at, 0.22, |t| {
        let v = f.run(n.next(), 2600.0, 0.7)[1] * (1.0 - (-t * 300.0).exp()) * (-t * 19.0).exp();
        pan(v * loud * 0.4, 0.15)
    });
}

/// People far away that sing "ah".
fn choir(out: &mut Sound, at: f64, long: f64, n: f64, loud: f64) {
    for (k, detune) in [-0.09, 0.0, 0.08].into_iter().enumerate() {
        let mut saw = Saw {
            at: 0.31 * k as f64,
        };
        let (mut one, mut two) = (Filter::default(), Filter::default());
        let f = pitch(n + detune);
        play(out, at, long + 1.4, |t| {
            let wave = 1.0 + 0.003 * (t * 5.1 * TAU + k as f64).sin();
            let x = saw.next(f * wave);
            let v = one.run(x, 720.0, 2.2)[1] + 0.5 * two.run(x, 1150.0, 2.6)[1];
            let swell = (t / 0.9).min(1.0) * (1.0 - (t - long) / 1.4).clamp(0.0, 1.0);
            pan(v * swell * loud * 0.10, (k as f64 - 1.0) * 0.7)
        });
    }
}

/// `slow`: how many times slower than usual.
fn sing(
    out: &mut Sound,
    from: f64,
    tune: &Tune,
    slow: f64,
    mut note: impl FnMut(&mut Sound, f64, f64),
) {
    let mut at = from;
    for (n, long) in tune {
        note(out, at, *n);
        at += long * STEP * slow;
    }
}

fn band() -> (Sound, Sound) {
    let (mut near, mut drums) = (silence(), silence());
    let bar = |b: usize| b as f64 * BAR;
    // The tune: which part of which song in each bar.
    for b in 0..22usize {
        let (tune, under) = match b {
            0..=7 => (VERSE[b], UNDER_VERSE[b]),
            8..=15 => (CHORUS[b - 8], UNDER_CHORUS[b - 8]),
            16..=17 => (VERSE[b - 12], UNDER_VERSE[b - 12]),
            18..=19 => (CHORUS[b - 18], UNDER_CHORUS[b - 18]),
            _ => (CHORUS[b - 14], UNDER_CHORUS[b - 14]),
        };
        // While the person makes a mess, the music box is out of order too.
        let mess = (18..20).contains(&b);
        let full = (8..16).contains(&b) || b >= 20;
        let mut k = 0u32;
        sing(&mut near, bar(b), tune, 1.0, |out, at, n| {
            k += 1;
            let wrong = mess && b == 19 || mess && k % 3 == 0;
            let (off, late) = if wrong {
                ([1.0, -1.4, 0.6][k as usize % 3], 0.05 * f64::from(k % 4))
            } else {
                (0.0, 0.0)
            };
            music_box(out, at + late, n + 12.0 + off, 0.95, -0.12);
            if full {
                bell(out, at, n + 24.0, 0.34, 0.35);
                felt(out, at, n, 0.55, 0.5);
            }
        });
        if (4..18).contains(&b) || b >= 20 {
            for (half, (low, three)) in under.into_iter().enumerate() {
                let at = bar(b) + half as f64 * BAR / 2.0;
                plucked(&mut near, at, low, if full { 1.0 } else { 0.7 });
                plucked(
                    &mut near,
                    at + 2.0 * STEP,
                    low + if low < -26.0 { 7.0 } else { 7.0 - 12.0 },
                    0.6,
                );
                for (i, n) in three.into_iter().enumerate() {
                    let loud = if full { 0.62 } else { 0.42 };
                    felt(
                        &mut near,
                        at + STEP + 0.008 * i as f64,
                        n + 12.0,
                        loud,
                        0.28,
                    );
                    felt(
                        &mut near,
                        at + 3.0 * STEP + 0.008 * i as f64,
                        n + 12.0,
                        loud * 0.8,
                        0.28,
                    );
                }
            }
        }
        // Bells on every eighth, the beat louder.
        if (4..18).contains(&b) || b >= 20 {
            for i in 0..8 {
                let loud = [1.0, 0.45, 0.75, 0.45][i % 4] * if full { 1.0 } else { 0.55 };
                sleigh(
                    &mut drums,
                    bar(b) + i as f64 * STEP,
                    loud,
                    (b * 8 + i) as u64,
                );
            }
        }
        if full {
            for i in 0..4 {
                let at = bar(b) + i as f64 * BAR / 4.0;
                if i % 2 == 0 {
                    kick(&mut drums, at, 0.34, true);
                } else {
                    brush(&mut drums, at, 0.55, (b * 4 + i) as u64);
                }
                brush(
                    &mut drums,
                    at + STEP * 1.33 - STEP / 3.0,
                    0.14,
                    (b * 9 + i) as u64,
                );
            }
        }
    }
    // Up to the star, and there the music holds its breath.
    for (i, n) in [LOW, G, A, D, LOW + 12.0, D + 2.0, D + 7.0, D + 12.0]
        .into_iter()
        .enumerate()
    {
        music_box(
            &mut near,
            bar(22) + i as f64 * STEP / 2.0,
            n + 12.0,
            0.45 + 0.05 * i as f64,
            0.1,
        );
    }
    choir(&mut near, bar(22), BAR - 0.4, -7.0, 0.5);
    choir(&mut near, bar(22), BAR - 0.4, 0.0, 0.5);
    // Night: the same tune, half as fast.
    for (at, long, (low, three)) in [
        (23, 2.0, ON_G),
        (25, 0.5, ON_C),
        (26, 0.5, ON_D),
        (27, 1.0, ON_G),
    ] {
        choir(&mut near, bar(at), long * BAR, low + 12.0, 0.9);
        for n in three {
            choir(&mut near, bar(at), long * BAR, n + 12.0, 0.8);
        }
        felt(&mut near, bar(at), low, 0.9, long * BAR);
        felt(&mut near, bar(at), low + 12.0, 0.7, long * BAR);
    }
    let night = |out: &mut Sound, at: f64, n: f64| {
        music_box(out, at, n + 12.0, 0.95, -0.1);
        bell(out, at, n + 24.0, 0.3, 0.3);
    };
    sing(&mut near, bar(23), CHORUS[0], 1.5, night);
    sing(
        &mut near,
        bar(23) + 12.0 * STEP,
        &CHORUS[1][..4],
        1.5,
        night,
    );
    sing(&mut near, bar(23) + 18.0 * STEP, &[(B, 6.0)], 1.0, night);
    sing(&mut near, bar(26), &CHORUS[7][..4], 2.0, night);
    for (i, n) in [G, B, D, G + 12.0].into_iter().enumerate() {
        night(&mut near, bar(27) + 0.07 * i as f64, n);
    }
    (near, drums)
}

/// What is seen makes a sound.
fn seen(events: &str) -> anyhow::Result<Sound> {
    let mut out = silence();
    let mut all = Vec::new();
    for l in events.lines() {
        let (at, what) = l.split_once(' ').context("a time and a word")?;
        all.push((at.parse::<f64>()?, what));
    }
    let (mut cards, mut sits, mut changes) = (0, 0, 0);
    for (i, &(at, what)) in all.iter().enumerate() {
        let seed = i as u64;
        match what {
            "key" => {
                let mut n = Noise(0x4e1 + seed * 71);
                let mut f = Filter::default();
                let high = 1700.0 + 260.0 * (seed % 5) as f64;
                play(&mut out, at, 0.05, |t| {
                    pan(
                        f.run(n.next(), high, 1.6)[1] * (-t * 130.0).exp() * 0.17,
                        0.1,
                    )
                });
            }
            "draw" => {
                let end = all[i..]
                    .iter()
                    .find(|e| e.1 == "lift")
                    .map_or(at + 0.2, |e| e.0);
                let mut n = Noise(0xd7a + seed * 37);
                let mut f = [Filter::default(); 2];
                play(&mut out, at, end - at + 0.03, |t| {
                    let hand = 0.55 + 0.45 * (t * 7.0 + seed as f64).sin() * (t * 3.1).cos();
                    let v = f[0].run(n.next(), 2700.0, 1.0)[1];
                    pan(
                        f[1].run(v, 5200.0, 0.7)[0] * hand * 0.085 * (t * 60.0).min(1.0),
                        -0.2,
                    )
                });
            }
            "sit" => {
                let n = [LOW, G, B][sits % 3];
                sits += 1;
                bell(&mut out, at, n + 12.0, 1.1, 0.4);
                bell(&mut out, at + 0.09, n + 19.0, 0.6, 0.4);
            }
            "card_add" | "sketch_add" => {
                let n = [G, B, D, G + 12.0][cards % 4];
                cards += 1;
                bell(&mut out, at, n + 12.0, 0.75, 0.2);
                let mut phase = 0.0;
                play(&mut out, at, 0.12, |t| {
                    phase += (240.0 + 420.0 * (-t * 45.0).exp()) / crate::music::RATE as f64;
                    let v = (phase * TAU).sin() * (-t * 38.0).exp() * 0.34;
                    [v, v]
                });
            }
            "sketch_change" => {
                changes += 1;
                for (k, n) in [D, G + 12.0, B + 12.0, D + 12.0].into_iter().enumerate() {
                    let loud = if changes == 1 { 0.45 } else { 0.32 };
                    bell(
                        &mut out,
                        at + 0.055 * k as f64,
                        n + 12.0,
                        loud,
                        -0.4 + 0.2 * k as f64,
                    );
                }
            }
            "mark" => {
                let mut n = Noise(0x3a7 + seed);
                let mut f = Filter::default();
                play(&mut out, at, 0.26, |t| {
                    let two = (t * 24.0).sin().abs();
                    pan(
                        f.run(n.next(), 2300.0 + 3000.0 * t, 1.1)[1] * two * 0.22,
                        0.2,
                    )
                });
            }
            "sent" => {
                bell(&mut out, at, D + 12.0, 0.3, 0.0);
                bell(&mut out, at + 0.08, G + 24.0, 0.3, 0.0);
            }
            "grab" | "drop" => {
                let mut n = Noise(0x99 + seed);
                let mut f = Filter::default();
                let high = if what == "grab" { 500.0 } else { 300.0 };
                play(&mut out, at, 0.16, |t| {
                    let thud = (t * 95.0 * TAU).sin() * (-t * 34.0).exp() * 0.42;
                    let v = f.run(n.next(), high, 0.8)[0] * (-t * 40.0).exp() * 0.7 + thud;
                    [v, v]
                });
            }
            "card_remove" | "card_order" | "night" => {
                let long = if what == "night" { 1.4 } else { 0.55 };
                let mut n = [Noise(0x77 + seed), Noise(0x1077 + seed)];
                let mut f = [Filter::default(); 2];
                play(&mut out, at - 0.1, long, |t| {
                    let part = t / long;
                    let swell = (part * std::f64::consts::PI).sin().powi(2) * 0.24;
                    [0, 1].map(|k| f[k].run(n[k].next(), 500.0 + 3200.0 * part, 1.3)[1] * swell)
                });
                if what == "card_order" {
                    for (k, n) in [LOW, G, B, D, LOW + 12.0 + 12.0, B + 12.0]
                        .into_iter()
                        .enumerate()
                    {
                        bell(
                            &mut out,
                            at + 0.05 * k as f64,
                            n + 12.0,
                            0.4,
                            -0.5 + 0.2 * k as f64,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

pub fn make(events: &str) -> anyhow::Result<Sound> {
    let (near, drums) = band();
    let seen = seen(events)?;
    let (mut all, mut far) = (silence(), silence());
    for (p, loud, hall) in [
        (&near, 0.42, 0.26),
        (&drums, 0.30, 0.09),
        (&seen, 0.36, 0.15),
    ] {
        mix(&mut all, p, loud);
        mix(&mut far, p, hall);
    }
    mix(&mut all, &room(&far, 2.6, 0.45), 0.55);
    master(&mut all);
    Ok(all)
}
