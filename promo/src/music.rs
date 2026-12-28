//! The music, made from nothing: a small synthesizer with drums, bass, chords, a tune and the sounds
//! of what is seen. F sharp minor, D, A, E at 120 beats a minute.

use crate::score::{self, BAR, BARS, BEAT, END, STEP, bar};
use std::f64::consts::TAU;
use std::io::Write as _;

pub const RATE: usize = 48_000;
const R: f64 = RATE as f64;

pub type Sound = Vec<[f32; 2]>;

fn silence() -> Sound {
    vec![[0.0; 2]; (END * R) as usize]
}

pub struct Noise(pub u64);

impl Noise {
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// Half tones from A4.
pub fn pitch(n: f64) -> f64 {
    440.0 * (n / 12.0).exp2()
}

/// Lets through low, middle or high parts. Stays calm when the cutoff moves.
#[derive(Default, Clone, Copy)]
pub struct Filter {
    a: f64,
    b: f64,
}

impl Filter {
    pub fn run(&mut self, x: f64, cutoff: f64, res: f64) -> [f64; 3] {
        let g = (std::f64::consts::PI * (cutoff / R).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / res;
        let h = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = h * self.a + g * h * v3;
        let v2 = self.b + g * h * self.a + g * g * h * v3;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        [v2, v1, x - k * v1 - v2]
    }
}

/// A saw without the harsh parts that do not fit into the sampling rate.
pub struct Saw {
    pub at: f64,
}

impl Saw {
    pub fn next(&mut self, f: f64) -> f64 {
        let d = f / R;
        self.at = (self.at + d).fract();
        let t = self.at;
        let edge = if t < d {
            let x = t / d;
            x + x - x * x - 1.0
        } else if t > 1.0 - d {
            let x = (t - 1.0) / d;
            x * x + x + x + 1.0
        } else {
            0.0
        };
        2.0 * t - 1.0 - edge
    }
}

pub fn pan(v: f64, p: f64) -> [f64; 2] {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * TAU / 8.0;
    [v * a.cos() * 1.2, v * a.sin() * 1.2]
}

/// Adds `f(seconds since the start)` from `at` on.
pub fn play(out: &mut Sound, at: f64, long: f64, mut f: impl FnMut(f64) -> [f64; 2]) {
    let first = (at * R).round().max(0.0) as usize;
    let n = (long * R) as usize;
    for i in 0..n {
        let Some(o) = out.get_mut(first + i) else {
            break;
        };
        // No clicks at the end.
        let end = ((n - i) as f64 / 200.0).min(1.0);
        let v = f(i as f64 / R);
        o[0] += (v[0] * end) as f32;
        o[1] += (v[1] * end) as f32;
    }
}

pub fn mix(into: &mut Sound, from: &Sound, loud: f64) {
    for (a, b) in into.iter_mut().zip(from) {
        a[0] += b[0] * loud as f32;
        a[1] += b[1] * loud as f32;
    }
}

/// Everything but the kick makes room for it.
fn duck(s: &mut Sound, kicks: &[f64], depth: f64) {
    let mut k = 0;
    for (i, v) in s.iter_mut().enumerate() {
        let t = i as f64 / R;
        while k + 1 < kicks.len() && kicks[k + 1] <= t {
            k += 1;
        }
        let since = t - kicks[k];
        if since < 0.0 {
            continue;
        }
        let back = (since / 0.30).min(1.0);
        let g =
            1.0 - depth * (1.0 - back * back * (3.0 - 2.0 * back)) * (1.0 - (-since * 600.0).exp());
        v[0] *= g as f32;
        v[1] *= g as f32;
    }
}

/// A large room.
pub fn room(dry: &Sound, long: f64, bright: f64) -> Sound {
    let mut out = vec![[0.0; 2]; dry.len()];
    const COMBS: [usize; 8] = [1687, 1601, 2053, 2251, 1777, 1933, 2137, 2399];
    const PASSES: [usize; 4] = [557, 441, 341, 225];
    let ready = (0.018 * R) as usize;
    for side in 0..2 {
        let spread = side * 37;
        let mut combs: Vec<(Vec<f64>, usize, f64)> = COMBS
            .iter()
            .map(|n| (vec![0.0; n + spread], 0, 0.0))
            .collect();
        let mut passes: Vec<(Vec<f64>, usize)> =
            PASSES.iter().map(|n| (vec![0.0; n + spread], 0)).collect();
        let mut low = Filter::default();
        for i in 0..out.len() {
            let x = if i >= ready {
                f64::from(dry[i - ready][side]) * 0.8 + f64::from(dry[i - ready][1 - side]) * 0.2
            } else {
                0.0
            };
            // Mud stays out.
            let x = low.run(x, 180.0, 0.7)[2];
            let mut sum = 0.0;
            for (buf, at, damp) in &mut combs {
                let n = buf.len();
                let y = buf[*at];
                *damp += (y - *damp) * bright;
                let back = 10f64.powf(-3.0 * n as f64 / R / long);
                buf[*at] = x + *damp * back;
                *at = (*at + 1) % n;
                sum += y;
            }
            let mut y = sum / 8.0;
            for (buf, at) in &mut passes {
                let n = buf.len();
                let b = buf[*at];
                buf[*at] = y + b * 0.5;
                y = b - y * 0.5;
                *at = (*at + 1) % n;
            }
            out[i][side] = y as f32;
        }
    }
    out
}

/// Repeats that jump from one side to the other.
fn echo(dry: &Sound, time: f64, back: f64) -> Sound {
    let n = (time * R) as usize;
    let mut out = silence();
    let mut soft = [Filter::default(); 2];
    for i in n..out.len() {
        let d = dry[i - n];
        let o = out[i - n];
        let mono = f64::from(d[0] + d[1]) * 0.5;
        let l = mono + f64::from(o[1]) * back;
        let r = f64::from(o[0]) * back;
        out[i] = [
            soft[0].run(l, 4200.0, 0.7)[0] as f32,
            soft[1].run(r, 4200.0, 0.7)[0] as f32,
        ];
    }
    out
}

// --- Harmony ---

/// Lowest note and the chord above it, for each bar.
const CHORDS: [(f64, [f64; 4]); 4] = [
    // F sharp minor 7
    (-39.0, [-15.0, -12.0, -8.0, -5.0]),
    // D major 7
    (-43.0, [-19.0, -12.0, -8.0, -3.0]),
    // A
    (-36.0, [-12.0, -8.0, -5.0, 0.0]),
    // E
    (-41.0, [-17.0, -10.0, -5.0, -1.0]),
];

/// Both drops begin with the first one, and the end is in major.
fn turn(bar: usize) -> usize {
    match bar {
        0..=2 => bar + 1,
        3..=9 => (bar - 3) % 4,
        10..=14 => (bar + 1) % 4,
        15..=22 => (bar - 15) % 4,
        // The way home.
        23..=25 => [0, 1, 3][bar - 23],
        _ => 2,
    }
}

fn chord(bar: usize) -> (f64, [f64; 4]) {
    CHORDS[turn(bar)]
}

/// 16 steps a bar over four bars, half tones from A4. 99: nothing new.
const TUNE: [f64; 64] = {
    const O: f64 = 99.0;
    [
        4.0, O, O, 4.0, 7.0, O, O, 9.0, O, O, 7.0, O, 4.0, O, 2.0, O, //
        0.0, O, O, 0.0, 2.0, O, O, 4.0, O, O, 2.0, O, 0.0, O, -3.0, O, //
        4.0, O, O, 7.0, O, O, 12.0, O, O, O, 11.0, O, 7.0, O, 4.0, O, //
        2.0, O, O, 2.0, 4.0, O, 7.0, O, 11.0, O, 9.0, O, 7.0, O, O, O,
    ]
};

// --- Drums ---

pub fn kick(out: &mut Sound, at: f64, loud: f64, soft: bool) {
    let mut phase = 0.0;
    let mut n = Noise(91);
    play(out, at, 0.42, |t| {
        let f =
            if soft { 44.0 } else { 47.0 } + 150.0 * (-t * 38.0).exp() + 260.0 * (-t * 190.0).exp();
        phase += f / R;
        let body = (phase * TAU).sin() * (-t * if soft { 9.0 } else { 7.5 }).exp();
        let click = if soft {
            0.0
        } else {
            n.next() * (-t * 900.0).exp() * 0.35
        };
        let v = ((body * 1.9).tanh() + click) * loud;
        [v, v]
    });
}

fn snare(out: &mut Sound, at: f64, loud: f64, seed: u64) {
    let mut n = Noise(0x9e37 + seed * 77);
    let mut bands = [Filter::default(); 2];
    let mut phase = 0.0;
    play(out, at, 0.32, |t| {
        phase += (185.0 + 90.0 * (-t * 60.0).exp()) / R;
        let body = (phase * TAU).sin() * (-t * 26.0).exp() * 0.5;
        // Several hands that are not quite together.
        let claps: f64 = [0.0, 0.011, 0.022]
            .iter()
            .map(|d| {
                if t >= *d {
                    (-(t - d) * 160.0).exp()
                } else {
                    0.0
                }
            })
            .sum();
        let tail = (-t * 17.0).exp();
        let env = claps * 0.45 + tail * 0.55;
        let l = bands[0].run(n.next(), 1900.0, 0.8)[1] + n.next() * 0.12;
        let r = bands[1].run(n.next(), 2300.0, 0.8)[1] + n.next() * 0.12;
        [(l * env * 1.5 + body) * loud, (r * env * 1.5 + body) * loud]
    });
}

fn hat(out: &mut Sound, at: f64, loud: f64, open: bool, p: f64, seed: u64) {
    let mut n = Noise(0x51ed + seed * 131);
    let mut f = Filter::default();
    let long = if open { 0.22 } else { 0.05 };
    let tones = [3120.0, 4710.0, 6370.0, 8230.0, 9410.0, 11_300.0];
    play(out, at, long, |t| {
        let metal: f64 = tones
            .iter()
            .map(|f| (t * f * TAU).sin().signum())
            .sum::<f64>()
            / 6.0;
        let v = f.run(metal * 0.5 + n.next() * 0.7, 8200.0, 0.8)[2];
        pan(v * (-t * if open { 15.0 } else { 80.0 }).exp() * loud, p)
    });
}

fn crash(out: &mut Sound, at: f64, loud: f64) {
    let mut n = [Noise(4242), Noise(777)];
    let mut f = [Filter::default(); 2];
    play(out, at, 3.2, |t| {
        let env = (-t * 1.7).exp() * loud;
        let side = |i: usize, n: &mut Noise, f: &mut Filter| {
            let shimmer = (t * (5230.0 + 371.0 * i as f64) * TAU).sin() * 0.1;
            f.run(n.next() + shimmer, 5200.0 - 2600.0 * (t / 3.2), 0.7)[2] * env
        };
        let [a, b] = &mut n;
        let [fa, fb] = &mut f;
        [side(0, a, fa), side(1, b, fb)]
    });
}

/// The floor falls away.
fn boom(out: &mut Sound, at: f64, loud: f64) {
    let mut phase = 0.0;
    let mut n = Noise(31);
    let mut f = Filter::default();
    play(out, at, 2.4, |t| {
        phase += (34.0 + 60.0 * (-t * 5.0).exp()) / R;
        let low = (phase * TAU).sin() * (-t * 1.9).exp();
        let dust = f.run(n.next(), 700.0 * (-t * 4.0).exp() + 60.0, 0.7)[0] * (-t * 5.0).exp();
        let v = ((low * 1.4).tanh() * 0.9 + dust * 0.8) * loud;
        [v, v]
    });
}

fn drums() -> (Sound, Sound) {
    let (mut dry, mut wet) = (silence(), silence());
    for t in score::kicks() {
        let quiet = t < bar(2.0) || (score::ALONE..score::CALL).contains(&t);
        let soft = t < score::LOGO || (score::ALONE..score::WORK).contains(&t);
        kick(
            &mut dry,
            t,
            if quiet {
                0.62
            } else if soft {
                0.72
            } else {
                0.95
            },
            soft,
        );
        if quiet {
            // The second half of a heartbeat.
            kick(&mut dry, t + 0.21, 0.36, true);
        }
    }
    for (i, t) in score::snares().into_iter().enumerate() {
        snare(&mut dry, t, 0.52, i as u64);
        snare(&mut wet, t, 0.20, i as u64);
    }
    for (i, (t, loud)) in score::rolls().into_iter().enumerate() {
        snare(&mut dry, t, loud * 0.34, 100 + i as u64);
        snare(&mut wet, t, loud * 0.12, 100 + i as u64);
    }
    for s in 0..(BARS * 16) {
        let (bar_n, step) = (s / 16, s % 16);
        let t = s as f64 * STEP + if step % 2 == 1 { 0.012 } else { 0.0 };
        let full = score::is_full(bar_n);
        let some = matches!(bar_n, 2 | 13);
        if full || some {
            let loud = [0.34, 0.12, 0.24, 0.16][step % 4] * if full { 0.80 } else { 0.50 };
            hat(&mut dry, t, loud, false, 0.25, s as u64);
        }
        if full && step % 4 == 2 {
            hat(&mut dry, t, 0.30, true, -0.2, 9000 + s as u64);
        }
    }
    for t in [
        score::LOGO,
        score::SHAPES,
        score::ZOOM,
        score::WORK,
        bar(17.0),
        score::PRESS,
        score::SORT,
        score::ALL,
        score::OUTRO,
    ] {
        let big = [
            score::LOGO,
            score::PRESS,
            score::WORK,
            score::ALL,
            score::OUTRO,
        ]
        .contains(&t);
        crash(&mut dry, t, if big { 0.30 } else { 0.15 });
        crash(&mut wet, t, 0.12);
        if big {
            boom(&mut dry, t, 0.62);
        }
    }
    // The world has no end, and there is nobody.
    boom(&mut dry, score::ALONE, 0.42);
    (dry, wet)
}

// --- Notes ---

fn bass() -> Sound {
    let mut out = silence();
    // Between the kicks, and a run at the end of the bar.
    let hits: [(usize, f64, f64); 7] = [
        (2, 1.6, 0.0),
        (3, 1.0, 12.0),
        (6, 1.8, 0.0),
        (9, 0.9, 0.0),
        (10, 1.8, 0.0),
        (13, 0.9, 12.0),
        (14, 1.8, 7.0),
    ];
    for b in 0..BARS {
        let root = chord(b).0;
        let from = b as f64 * BAR;
        let groove = score::is_full(b);
        if groove {
            for (step, long, up) in hits {
                let f = pitch(root + up);
                let (mut a, mut c) = (Saw { at: 0.0 }, Saw { at: 0.5 });
                let mut low = Filter::default();
                let mut phase = 0.0;
                let long = long * STEP;
                play(&mut out, from + step as f64 * STEP, long + 0.05, |t| {
                    phase += f / R;
                    let env = (1.0 - (-t * 400.0).exp())
                        * if t > long {
                            (-(t - long) * 90.0).exp()
                        } else {
                            1.0
                        };
                    let sub = (phase * TAU).sin();
                    let mid = a.next(f * 2.0 * 1.004) + c.next(f * 2.0 * 0.996);
                    let cut = 240.0 + 2100.0 * (-t * 16.0).exp();
                    let v = (sub * 0.95 + low.run(mid * 0.55, cut, 1.6)[0] * 0.62) * env;
                    let v = (v * 1.5).tanh() * 0.52;
                    [v, v]
                });
            }
        } else if matches!(b, 1..=2 | 12..=13 | 20..=22 | 26) {
            // Long notes that only carry.
            let f = pitch(root);
            let mut phase = 0.0;
            let long = if b == 26 { 3.6 } else { BAR };
            play(&mut out, from, long, |t| {
                phase += f / R;
                let env = (t / 0.05).min(1.0) * if b == 26 { (-t * 0.9).exp() } else { 1.0 };
                let v = ((phase * TAU).sin() + (phase * 2.0 * TAU).sin() * 0.25) * 0.34 * env;
                [v, v]
            });
        }
    }
    out
}

/// Seven saws for every note, spread from left to right.
fn supersaw(
    out: &mut Sound,
    at: f64,
    long: f64,
    notes: &[f64],
    loud: f64,
    cut: impl Fn(f64) -> f64,
) {
    let mut n = Noise(0xabc ^ (at * 1000.0) as u64);
    let detune = [-0.19, -0.12, -0.055, 0.0, 0.06, 0.115, 0.2];
    let mut voices: Vec<(Saw, f64, f64)> = Vec::new();
    for note in notes {
        for (i, d) in detune.iter().enumerate() {
            let at = (n.next() + 1.0) / 2.0;
            voices.push((Saw { at }, pitch(note + d), i as f64 / 3.0 - 1.0));
        }
    }
    let mut f = [Filter::default(); 2];
    let share = 1.0 / (voices.len() as f64).sqrt();
    let tail = 0.09;
    play(out, at, long + tail * 3.0, |t| {
        let mut v = [0.0; 2];
        for (s, f, p) in &mut voices {
            let x = s.next(*f);
            let q = pan(x, *p * 0.85);
            v[0] += q[0];
            v[1] += q[1];
        }
        let env = (t / 0.004).min(1.0)
            * if t > long {
                (-(t - long) / tail).exp()
            } else {
                1.0
            };
        let c = cut(t);
        [0, 1].map(|i| {
            let y = f[i].run(v[i] * share, c, 0.9);
            y[0] * env * loud
        })
    });
}

fn chords() -> Sound {
    let mut out = silence();
    let stabs: [(usize, f64); 6] = [(0, 2.0), (3, 1.0), (6, 2.0), (8, 1.0), (11, 2.0), (14, 1.6)];
    for b in 0..BARS {
        let (_, notes) = chord(b);
        let from = b as f64 * BAR;
        match b {
            _ if score::is_full(b) => {
                let high = b >= 23 || (3..5).contains(&b) || (15..17).contains(&b);
                let mut all = notes.to_vec();
                if high {
                    all.push(notes[0] + 24.0);
                }
                for (step, long) in stabs {
                    let bright = if high { 7200.0 } else { 3600.0 };
                    let loud = if high { 0.25 } else { 0.20 };
                    supersaw(
                        &mut out,
                        from + step as f64 * STEP,
                        long * STEP,
                        &all,
                        loud,
                        |t| 650.0 + bright * (-t * 9.0).exp(),
                    );
                }
            }
            // Opens slowly.
            1..=2 | 13..=14 | 21..=22 => {
                let first = [1, 13, 21][usize::from(b > 12) + usize::from(b > 20)];
                let long = if b == first + 1 { BAR * 0.74 } else { BAR };
                let loud = if b > 20 { 0.12 } else { 0.17 };
                supersaw(&mut out, from, long, &notes, loud, |t| {
                    let x = ((b - first) as f64 + t / BAR) / 2.0;
                    260.0 * (x * 4.6).exp2()
                });
            }
            26 => supersaw(
                &mut out,
                from,
                2.4,
                &[-24.0, -12.0, -8.0, -5.0, 0.0, 4.0],
                0.24,
                |t| 400.0 + 6000.0 * (-t * 1.4).exp(),
            ),
            _ => {}
        }
    }
    // It is there, and all is in order: all of it at once.
    for t in [score::PRESS, score::SORT] {
        let mut all = CHORDS[2].1.to_vec();
        all.extend([0.0, 4.0, 7.0]);
        supersaw(&mut out, t, 2.5 * STEP, &all, 0.27, |t| {
            650.0 + 7200.0 * (-t * 6.0).exp()
        });
    }
    out
}

/// Soft and wide, for the quiet parts.
fn pad() -> Sound {
    let mut out = silence();
    for b in 0..BARS {
        if score::is_full(b) {
            continue;
        }
        let (_, notes) = chord(b);
        for (k, n) in notes.iter().enumerate() {
            let f = pitch(n + if k == 0 { 12.0 } else { 0.0 });
            let p = k as f64 / 1.5 - 1.0;
            let loud = if b < 2 {
                0.034 + 0.012 * b as f64
            } else if (10..12).contains(&b) {
                // Nearly nothing.
                0.022
            } else {
                0.058
            };
            let last = b == BARS - 1;
            play(&mut out, b as f64 * BAR, BAR + 0.7, |t| {
                let env = (t / 0.6).min(1.0) * if t > BAR { 1.0 - (t - BAR) / 0.7 } else { 1.0 };
                let end = if last { (-t * 1.3).exp() } else { 1.0 };
                let slow = (t * 0.7 * TAU + k as f64).sin() * 0.0016;
                let w = (t * f * (1.0 + slow) * TAU).sin();
                let v = w + (t * f * 2.003 * TAU).sin() * 0.28 + (t * f * 1.497 * TAU).sin() * 0.12;
                pan(v * env * end * loud, p * 0.8)
            });
        }
    }
    out
}

/// Short and bright, runs through the chords.
fn plucks() -> Sound {
    let mut out = silence();
    let order = [0, 2, 1, 3, 2, 1, 3, 2, 0, 3, 1, 2, 3, 1, 2, 3];
    for s in 0..(BARS * 16) {
        let (b, step) = (s / 16, s % 16);
        let on = match b {
            1 => step % 4 == 0,
            2 => step % 2 == 0,
            7..=9 | 17..=19 | 23..=25 => true,
            13 | 20 | 21 | 26 => step % 4 == 0,
            14 | 22 => step % 2 == 0,
            _ => false,
        };
        if !on || matches!(b, 2 | 14 | 22) && step >= 12 {
            continue;
        }
        let (_, notes) = chord(b);
        let up = if step % 8 >= 6 || (17..20).contains(&b) {
            24.0
        } else {
            12.0
        };
        let f = pitch(notes[order[step]] + up);
        let loud = match b {
            1..=2 | 13..=14 | 20..=22 => 0.15,
            _ => 0.10,
        };
        let open = match b {
            1 | 13 | 20 => 1500.0,
            2 | 14 | 21 | 22 => 3000.0,
            _ => 3600.0,
        };
        let (mut a, mut c) = (Saw { at: 0.0 }, Saw { at: 0.3 });
        let mut low = Filter::default();
        let p = ((s * 5 % 7) as f64 / 3.0 - 1.0) * 0.6;
        play(&mut out, s as f64 * STEP, 0.34, |t| {
            let v = a.next(f) * 0.5 + c.next(f * 1.005) * 0.5 + (t * f * TAU).sin() * 0.5;
            let v = low.run(v, 300.0 + open * (-t * 22.0).exp(), 1.4)[0];
            pan(v * (-t * 11.0).exp() * loud, p)
        });
    }
    out
}

fn tune() -> Sound {
    let mut out = silence();
    for b in 0..BARS {
        let loud = match b {
            3..=4 | 7..=8 => 0.18,
            15..=19 => 0.13,
            23..=25 => 0.20,
            _ => continue,
        };
        for step in 0..16 {
            let note = TUNE[turn(b) * 16 + step];
            if note > 90.0 {
                continue;
            }
            let rest = (1..8)
                .take_while(|k| step + k < 16 && TUNE[turn(b) * 16 + step + k] > 90.0)
                .count();
            let long = (rest + 1) as f64 * STEP * 0.92;
            let f = pitch(note + 12.0);
            let (mut a, mut c) = (Saw { at: 0.1 }, Saw { at: 0.6 });
            let mut low = Filter::default();
            play(
                &mut out,
                b as f64 * BAR + step as f64 * STEP,
                long + 0.12,
                |t| {
                    // It slides into the note and then trembles a little.
                    let slide = 1.0 - 0.055 * (-t * 60.0).exp();
                    let shake = 1.0 + 0.004 * (t * 5.6 * TAU).sin() * (t * 3.0).min(1.0);
                    let g = f * slide * shake;
                    let v = a.next(g) * 0.45
                        + c.next(g * 0.5 * 1.003) * 0.35
                        + (t * f * TAU).sin() * 0.35;
                    let env = (t / 0.006).min(1.0)
                        * if t > long {
                            (-(t - long) * 40.0).exp()
                        } else {
                            1.0
                        };
                    let v = low.run(v, 1500.0 + 4200.0 * (-t * 7.0).exp(), 1.1)[0];
                    [v * env * loud, v * env * loud]
                },
            );
        }
    }
    out
}

// --- Sounds of what is seen ---

fn effects() -> Sound {
    let mut out = silence();
    for (t, n, p) in score::pops() {
        let f = pitch(n);
        let mut phase = 0.0;
        play(&mut out, t, 0.24, |t| {
            phase += f * (1.0 + 0.9 * (-t * 70.0).exp()) / R;
            let v = (phase * TAU).sin() + (phase * 3.0 * TAU).sin() * 0.18;
            pan(v * (-t * 20.0).exp() * 0.17, p)
        });
    }
    for (i, t) in score::keys().into_iter().enumerate() {
        let mut n = Noise(700 + i as u64);
        let mut f = Filter::default();
        play(&mut out, t, 0.06, |t| {
            let v =
                f.run(n.next(), 2600.0 + 260.0 * (i * 7 % 5) as f64, 3.0)[1] * (-t * 130.0).exp();
            let low = (t * 210.0 * TAU).sin() * (-t * 90.0).exp() * 0.4;
            pan((v * 1.6 + low) * 0.34, (i % 5) as f64 * 0.12 - 0.24)
        });
    }
    for (k, (from, to, loud)) in score::whooshes().into_iter().enumerate() {
        let mut n = [Noise(3 + k as u64), Noise(900 + k as u64)];
        let mut f = [Filter::default(); 2];
        let long = to - from;
        play(&mut out, from, long, |t| {
            let x = t / long;
            let env = (x * TAU / 2.0).sin().powi(2) * loud * 0.42;
            let cut = 300.0 + 5200.0 * (x * TAU / 2.0).sin().powi(2);
            let side = |i: usize, n: &mut Noise, f: &mut Filter| {
                let away = if i == 0 { 1.0 - x } else { x };
                f.run(n.next(), cut, 1.3)[1] * env * (0.45 + 0.8 * away)
            };
            let [a, b] = &mut n;
            let [fa, fb] = &mut f;
            [side(0, a, fa), side(1, b, fb)]
        });
    }
    for (from, to) in score::scribbles() {
        let mut n = Noise(55);
        let mut f = Filter::default();
        play(&mut out, from, to - from, |t| {
            // Faster and slower, as a hand goes.
            let hand = 0.55 + 0.45 * (t * 5.3 * TAU / 2.0).sin() * (t * 1.7).cos();
            let env = (t / 0.05).min(1.0) * ((to - from - t) / 0.1).clamp(0.0, 1.0);
            let grain = f.run(n.next(), 2500.0 + 2600.0 * hand, 1.2)[1];
            pan(grain * hand * env * 0.075, (t * 0.8).sin() * 0.4)
        });
    }
    // Those who help, each with a voice like a small bell.
    for (who, at, loud, off) in score::voices() {
        let f = pitch(score::NOTES[who] + off);
        play(&mut out, at, 2.2, |t| {
            let ring = (t * f * TAU).sin() * (-t * 2.6).exp()
                + (t * f * 2.0 * TAU).sin() * 0.45 * (-t * 4.5).exp()
                + (t * f * 3.01 * TAU).sin() * 0.22 * (-t * 9.0).exp()
                + (t * f * 5.4 * TAU).sin() * 0.10 * (-t * 22.0).exp();
            let env = (t / 0.003).min(1.0);
            pan(ring * env * loud * 0.17, score::SIDES[who])
        });
    }
    // People who talk, as one hears them from the next room: no words, only how it goes up and down.
    for (k, (who, at, long)) in score::SPOKEN.into_iter().enumerate() {
        let high = [150.0, 215.0, 118.0][who];
        let mut buzz = Saw { at: 0.0 };
        let mut mouth = [Filter::default(); 2];
        play(&mut out, at, long, |t| {
            let part = (t * 6.4 + k as f64 * 0.7).fract();
            let open = (part * TAU / 2.0).sin().powf(0.7);
            let ends = (t / 0.03).min(1.0) * ((long - t) / 0.08).clamp(0.0, 1.0);
            let f = high * (1.0 + 0.13 * (t * 9.0 + k as f64).sin() - 0.12 * t / long);
            let v = buzz.next(f);
            let a = mouth[0].run(v, 380.0 + 420.0 * open, 5.0)[1];
            let b = mouth[1].run(v, 1150.0 + 700.0 * (t * 11.0 + k as f64).sin().abs(), 6.0)[1];
            let v = (a + 0.5 * b) * open * ends * 0.16;
            pan(v, [0.0, -0.6, 0.6][who])
        });
    }
    // Everything rises before it falls.
    for (to, long) in [(score::LOGO, 4.0), (score::WORK, 4.0), (score::ALL, 2.0)] {
        let mut n = [Noise(17), Noise(18)];
        let mut f = [Filter::default(); 2];
        let mut s = [Saw { at: 0.0 }, Saw { at: 0.4 }];
        // Silence just before.
        let play_for = long - if long > 2.0 { 0.5 } else { 0.0 };
        play(&mut out, to - long, play_for, |t| {
            let x = t / long;
            let env = x.powi(2) * if long > 2.0 { 0.34 } else { 0.16 };
            let tone = pitch(-27.0 + 36.0 * x * x);
            let cut = 300.0 * (x * 5.0).exp2();
            let trem = 1.0 - 0.5 * x * ((t * 16.0).fract());
            [0, 1].map(|i| {
                let v = n[i].next() * 0.55 + s[i].next(tone * (1.0 + 0.004 * i as f64)) * 0.30;
                f[i].run(v, cut, 1.6)[0] * env * trem
            })
        });
    }
    out
}

/// Loud, but nothing is cut off.
pub fn master(s: &mut Sound) {
    let mut low = [Filter::default(); 2];
    let mut air = [Filter::default(); 2];
    let mut mud = [Filter::default(); 2];
    let mut level = 0.0f64;
    for v in s.iter_mut() {
        let x = [0, 1].map(|i| low[i].run(f64::from(v[i]), 27.0, 0.7)[2]);
        // More air, less mud.
        let x = [0, 1].map(|i| {
            x[i] + 0.75 * air[i].run(x[i], 3800.0, 0.7)[2] - 0.30 * mud[i].run(x[i], 260.0, 0.9)[1]
        });
        // Holds everything together.
        let now = x[0].abs().max(x[1].abs());
        let speed = if now > level { 0.004 } else { 0.00012 };
        level += (now - level) * speed;
        let squeeze = if level > 0.42 {
            (0.42 / level).powf(0.45)
        } else {
            1.0
        };
        *v = x.map(|x| ((x * squeeze * 1.15).tanh()) as f32);
    }
    let peak = s.iter().flatten().fold(0f32, |a, b| a.max(b.abs()));
    let n = s.len();
    for (i, v) in s.iter_mut().enumerate() {
        let fade = ((n - i) as f32 / (0.6 * RATE as f32)).min(1.0);
        *v = v.map(|x| x / peak * 0.86 * fade);
    }
}

pub fn make() -> Vec<[f32; 2]> {
    let kicks = score::kicks();
    let (mut parts, mut hall) = (silence(), silence());
    std::thread::scope(|s| {
        let drums = s.spawn(drums);
        let low = s.spawn(bass);
        let wide = s.spawn(chords);
        let soft = s.spawn(pad);
        let runs = s.spawn(plucks);
        let lead = s.spawn(tune);
        let seen = s.spawn(effects);
        let (dry, wet) = drums.join().expect("drums");
        let (mut low, mut wide, mut soft) = (
            low.join().expect("bass"),
            wide.join().expect("chords"),
            soft.join().expect("pad"),
        );
        let (mut runs, mut lead) = (runs.join().expect("plucks"), lead.join().expect("tune"));
        let seen = seen.join().expect("effects");
        duck(&mut low, &kicks, 0.85);
        duck(&mut wide, &kicks, 0.72);
        duck(&mut soft, &kicks, 0.45);
        duck(&mut runs, &kicks, 0.35);
        duck(&mut lead, &kicks, 0.35);
        let mut to_echo = silence();
        mix(&mut to_echo, &runs, 0.7);
        mix(&mut to_echo, &lead, 0.6);
        mix(&mut to_echo, &seen, 0.12);
        let repeats = echo(&to_echo, 3.0 * STEP, 0.42);
        for (p, loud, far) in [
            (&dry, 0.86, 0.0),
            (&wet, 0.0, 1.0),
            (&low, 0.46, 0.0),
            (&wide, 1.35, 0.42),
            (&soft, 0.95, 0.60),
            (&runs, 1.45, 0.45),
            (&lead, 1.30, 0.42),
            (&seen, 1.0, 0.28),
            (&repeats, 0.42, 0.25),
        ] {
            mix(&mut parts, p, loud);
            mix(&mut hall, p, far);
        }
    });
    let hall = room(&hall, 2.3, 0.55);
    mix(&mut parts, &hall, 0.62);
    master(&mut parts);
    parts
}

pub fn save(s: &[[f32; 2]], path: &std::path::Path) -> anyhow::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = (s.len() * 6) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    f.write_all(&(RATE as u32).to_le_bytes())?;
    f.write_all(&(RATE as u32 * 6).to_le_bytes())?;
    f.write_all(b"\x06\0\x18\0data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for v in s.iter().flatten() {
        let v = (f64::from(*v) * 8_388_607.0).round() as i32;
        f.write_all(&v.to_le_bytes()[..3])?;
    }
    let _ = BEAT;
    Ok(())
}
