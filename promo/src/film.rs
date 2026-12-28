//! The film, scene by scene. Everything begins with a dot, and everything is made of strokes.

use crate::draw::*;
use crate::gpu::{H, Look, Moment, W};
use crate::score::{self, BAR, BEAT, *};
use crate::shapes::{self, Shape};
use crate::world;
use std::f64::consts::TAU;
use std::sync::OnceLock;

pub const BOLD: f64 = 0.13;
const THIN: f64 = 0.085;

/// Of the picture, seen from its middle.
pub const RIGHT: f64 = W as f64 / 2.0;
pub const DOWN: f64 = H as f64 / 2.0;

/// 1 at every kick, then quickly less.
pub fn thump(t: f64) -> f64 {
    static ALL: OnceLock<Vec<f64>> = OnceLock::new();
    let all = ALL.get_or_init(score::kicks);
    let i = all.partition_point(|k| *k <= t);
    if i == 0 {
        0.0
    } else {
        (-(t - all[i - 1]) * 8.0).exp()
    }
}

pub fn shaken(t: f64, much: f64) -> P {
    let a = thump(t) * much;
    [(t * 91.0).sin() * a, (t * 77.0 + 1.0).cos() * a]
}

/// Letters that jump up one after the other.
fn pop(t: f64, from: f64, apart: f64) -> impl Fn(usize) -> Put {
    move |n| {
        let s = over(span(t, from + n as f64 * apart, 0.26));
        Put {
            by: [0.0, 46.0 * (1.0 - s)],
            angle: 0.5 * (1.0 - s) * if n % 2 == 0 { 1.0 } else { -1.0 },
            size: [s.max(0.0); 2],
        }
    }
}

/// The same, and they leave again: they fall and shrink.
pub fn pop_and_go(t: f64, from: f64, to: f64) -> impl Fn(usize) -> Put {
    move |n| {
        let mut p = pop(t, from, 0.022)(n);
        let g = into(span(t, to - 0.22 + n as f64 * 0.008, 0.2));
        p.by[1] += 120.0 * g;
        p.size = p.size.map(|s| s * (1.0 - g));
        p
    }
}

fn title(s: &mut Stage, words: &str, at: P, size: f64, c: Color, f: impl Fn(usize) -> Put) {
    let t = text(words, 0.03);
    s.write(&t, at, size, BOLD, |_| c, f);
}

/// The ring around the pen, as the app shows it.
fn pen(s: &mut Stage, p: P, r: f64, c: Color) {
    s.line(&circle(p, r), 4.0, c);
}

pub fn grid(s: &mut Stage, apart: f64, c: Color, r: impl Fn(P) -> f64) {
    let reach = [RIGHT / s.cam.zoom + apart, DOWN / s.cam.zoom + apart];
    let first = [0, 1].map(|i| ((s.cam.at[i] - reach[i]) / apart).floor() as i64);
    let last = [0, 1].map(|i| ((s.cam.at[i] + reach[i]) / apart).ceil() as i64);
    for y in first[1]..=last[1] {
        for x in first[0]..=last[0] {
            let p = [x as f64 * apart, y as f64 * apart];
            s.dot(p, r(p), c);
        }
    }
}

pub fn wave(m: P, size: f64) -> Path {
    // The wave of the app's icon.
    let p = [
        [-0.58, 0.42],
        [-0.40, -0.02],
        [-0.22, -0.28],
        [0.0, -0.02],
        [0.24, 0.26],
        [0.46, 0.02],
        [0.60, -0.36],
    ];
    through(&p.map(|q| [m[0] + q[0] * size, m[1] + q[1] * size]), false)
}

// --- 1. A dot ---

const BULB: P = [2350.0, -40.0];

fn bulb() -> (Path, f64) {
    let r = 215.0;
    // From the lower left once around to the lower right, then the socket in zigzag.
    let mut p = vec![[BULB[0] - 88.0, BULB[1] + 258.0]];
    p.extend(ring(BULB, [r, r], TAU * 0.355, TAU * 0.79));
    let (x, y) = (BULB[0], BULB[1]);
    let socket = [
        [x + 92.0, y + 262.0],
        [x - 84.0, y + 276.0],
        [x + 84.0, y + 306.0],
        [x - 74.0, y + 320.0],
        [x + 62.0, y + 350.0],
        [x, y + 368.0],
    ];
    p.extend(socket);
    let n = length(&p);
    (p, n)
}

/// One line without lifting the pen, and which share of it comes before the bulb.
fn one_line() -> &'static (Path, f64) {
    static LINE: OnceLock<(Path, f64)> = OnceLock::new();
    LINE.get_or_init(|| {
        let mut p: Path = vec![[0.0, 0.0]];
        for i in 1..=120 {
            let x = f64::from(i) / 120.0;
            p.push([
                x * 820.0,
                -105.0 * (x * TAU * 1.75).sin() * soft((x * 2.2).min(1.0)),
            ]);
        }
        let (x0, y0) = (p[120][0], p[120][1]);
        for i in 1..=200 {
            let x = f64::from(i) / 200.0;
            let a = x * TAU * 3.0;
            let r = 118.0 * (x * TAU / 2.0).sin().powf(0.6).max(0.0);
            p.push([
                x0 + 760.0 * x + r * a.sin(),
                y0 + (30.0 - y0) * x - r * (1.0 - a.cos()),
            ]);
        }
        let (b, _) = bulb();
        let last = p[p.len() - 1];
        let gap = through(
            &[
                [last[0] - 60.0, last[1]],
                last,
                [last[0] + 170.0, last[1] + 150.0],
                b[0],
                b[1],
            ],
            false,
        );
        p.extend(&gap[15..gap.len() - 14]);
        let before = length(&p);
        p.extend(b);
        let p = even(&p, 2400);
        let share = before / length(&p);
        (p, share)
    })
}

fn tip(u: f64) -> P {
    let l = &one_line().0;
    let x = u.clamp(0.0, 1.0) * (l.len() - 1) as f64;
    let i = (x as usize).min(l.len() - 2);
    mix(l[i], l[i + 1], x - i as f64)
}

const IDEA: &str = "A week in Lisbon?";

fn dot_scene(s: &mut Stage, t: f64) {
    s.back = NIGHT;
    let drawn = |t: f64| {
        let x = span(t, 1.0, LIGHT - 1.0);
        // A little faster on every beat.
        (x + 0.012
            * ((t - 1.0) / BEAT * TAU).sin()
            * (x * 8.0).min(1.0)
            * ((1.0 - x) * 8.0).min(1.0))
        .powf(1.12)
    };
    let u = drawn(t);
    let near = soft(span(t, LIGHT - 0.8, 1.2));
    let slow: P = {
        let n = 12;
        let all = (0..n)
            .map(|k| tip(drawn(t - 0.05 * f64::from(k))))
            .fold([0.0; 2], |a, p| [a[0] + p[0], a[1] + p[1]]);
        all.map(|v| v / f64::from(n))
    };
    s.cam.at = mix(
        [slow[0] + 90.0 * span(t, 1.0, 0.8), slow[1] * 0.6 + 30.0],
        [BULB[0], BULB[1] + 110.0],
        near,
    );
    s.cam.zoom = lerp(lerp(1.5, 1.22, soft(span(t, 0.9, 1.2))), 0.94, near);
    let line = &one_line().0;
    // Words on the way.
    let words = |s: &mut Stage, w: &str, at: P, from: f64| {
        let c = blend(NIGHT, PAPER, 0.92);
        s.hand(&text(w, 0.02), at, 66.0, THIN, c, span(t, from, 1.0));
    };
    words(s, "It starts with a drop of ink.", [330.0, 235.0], 0.45);
    let born = spring(t - 0.5, 16.0, 7.0);
    let (p, tail) = (part(line, 0.0, u), part(line, (u - 0.07).max(0.0), u));
    s.glow_line(&tail, 34.0, alpha(BLUE, 0.10));
    s.line(&p, 13.0, PAPER);
    let on = span(t, LIGHT, 0.12) * (0.82 + 0.18 * thump(t));
    if on > 0.0 {
        s.glow(BULB, 330.0, alpha(YELLOW, 0.55 * on));
        s.dot(BULB, 203.0, alpha(YELLOW, on * 0.92));
        s.line(&p, 13.0, PAPER);
        rays(s, t, LIGHT, 1.0);
    }
    let at = tip(u);
    let hit = thump(t);
    s.glow(at, 70.0 + 60.0 * hit, alpha(BLUE, 0.55 * born));
    s.dot(at, (17.0 + 9.0 * hit) * born, PAPER);
    // The heart is heard, and seen.
    for k in score::kicks()
        .into_iter()
        .filter(|k| (0.0..LIGHT + 0.1).contains(k))
    {
        let x = span(t, k + if k < 0.4 { 0.5 } else { 0.0 }, 0.9);
        if x > 0.0 && x < 1.0 {
            let c = alpha(blend(BLUE, PAPER, 0.3), (1.0 - x).powi(2));
            s.line(&circle(at, 24.0 + 330.0 * out(x)), 5.0 * (1.0 - x) + 0.5, c);
        }
    }
    if t > 0.8 {
        pen(
            s,
            at,
            34.0 * over(span(t, 0.8, 0.25)),
            blend(BLUE, PAPER, 0.35),
        );
    }
    // The idea, by hand. Then all of it falls into one dot.
    s.hand(
        &text(IDEA, 0.02),
        [BULB[0], BULB[1] + 545.0],
        142.0,
        0.105,
        YELLOW,
        span(t, LIGHT + 0.1, 0.75),
    );
    let fall = into(span(t, LOGO - 0.62, 0.55));
    if fall > 0.0 {
        let r = 1300.0 * (1.0 - fall);
        s.cam = Cam::default();
        // What is outside of the circle is gone.
        s.line(&circle([0.0; 2], r + 1300.0), 2600.0, NIGHT);
        s.line(&circle([0.0; 2], r), 14.0, YELLOW);
        let small = 13.0 + 3.0 * (t * 60.0).sin();
        s.glow([0.0; 2], 110.0 * fall, alpha(YELLOW, 0.8 * fall));
        s.dot([0.0; 2], small * fall, PAPER);
    }
}

fn rays(s: &mut Stage, t: f64, from: f64, size: f64) {
    for i in 0..11 {
        let a = TAU * (0.75 + 0.62 * (f64::from(i) / 10.0 - 0.5));
        let x = out(span(t, from + 0.02 * f64::from(i), 0.3));
        let far = 282.0 + 16.0 * thump(t);
        let (sin, cos) = a.sin_cos();
        let at = |r: f64| [BULB[0] + cos * r * size, BULB[1] + sin * r * size];
        s.line(&[at(far), at(far + 78.0 * x)], 13.0 * x * size, YELLOW);
    }
}

// --- 2. The name ---

/// Colors of the picture on the beats of the second bar: the paper, what is written, and the "ink"
/// in the name.
const COATS: [(Color, Inks); 5] = [
    (PAPER, ON_PAPER),
    (VIOLET, [PAPER, YELLOW]),
    (YELLOW, [INK, BLUE]),
    (PINK, [PAPER, INK]),
    (PAPER, ON_PAPER),
];
type Inks = [Color; 2];
const ON_PAPER: Inks = [INK, BLUE];
pub const NAME: &str = "Denkink";
/// So many of its letters are from "denken", the others are "ink".
pub const DENK: usize = 4;
const TAGLINE: &str = "Endless paper that thinks along.";
const TAG_AT: P = [0.0, 318.0];
const TAG_SIZE: f64 = 72.0;

/// Where the name comes from, above its two halves.
fn origin(s: &mut Stage, t: f64, inks: Inks) {
    let word = text(NAME, 0.05);
    let size = 400.0;
    let x = |n: usize, side: f64| {
        let [m, w] = word.letters[n];
        (m + side * w / 2.0 - word.wide / 2.0) * size
    };
    let away = span(t, SHAPES - 0.55, 0.3);
    let halves = [
        (x(0, -1.0), x(DENK - 1, 1.0), "denken = to think", 0.5),
        (
            x(DENK, -1.0),
            x(word.letters.len() - 1, 1.0),
            "ink = ink",
            1.0,
        ),
    ];
    for (i, (a, b, words, from)) in halves.into_iter().enumerate() {
        let (m, y) = ((a + b) / 2.0, -318.0);
        let (a, b) = (a + 12.0, b - 12.0);
        let come = |after: f64, long: f64| span(t, LOGO + from + after, long).min(1.0 - away);
        // Both arms of the bracket grow from its middle.
        for end in [a, b] {
            let side = (end - m).signum();
            let r = 26.0;
            let mut arm = Path::new();
            for i in 0..=8 {
                let (sin, cos) = (TAU / 4.0 * f64::from(i) / 8.0).sin_cos();
                arm.push([m + side * r * (1.0 - cos), y - r * (1.0 - sin)]);
            }
            for i in 0..=8 {
                let (sin, cos) = (TAU / 4.0 * f64::from(i) / 8.0).sin_cos();
                arm.push([end - side * r * (1.0 - sin), y + r * (1.0 - cos)]);
            }
            s.line(&part(&arm, 0.0, soft(come(0.0, 0.35))), 9.0, inks[i]);
        }
        let words = text(words, 0.02);
        s.hand(&words, [m, y - 58.0], 72.0, 0.1, inks[i], come(0.15, 0.6));
    }
}

fn name(s: &mut Stage, t: f64, inks: Inks) {
    let word = text(NAME, 0.05);
    let (at, size) = ([0.0, 95.0], 400.0);
    let age = t - LOGO;
    let hit = thump(t);
    let left = -word.wide * size / 2.0;
    let f = |k: f64| {
        let word = &word;
        move |n: usize| {
            let x = left + word.letters[n][0] * size;
            let a = age - 0.028 * (n as f64 - 3.0).abs() - 0.024 * k;
            let e = spring(a, 13.0, 6.0);
            let side = if n % 2 == 0 { 1.0 } else { -1.0 };
            // They jump by turns.
            let beat = ((t - LOGO) / BEAT).floor() as i64;
            let up = if (beat + n as i64) % 2 == 0 {
                -46.0
            } else {
                14.0
            };
            let quiet = 1.0 - soft(span(t, SHAPES - 0.4, 0.4));
            Put {
                by: [-x * (1.0 - e), up * hit * quiet + 7.0 * k],
                angle: (1.0 - e) * side * 1.6 + 0.05 * hit * side * quiet,
                size: [
                    e * (1.0 - 0.10 * hit * quiet),
                    e * (1.0 + 0.14 * hit * quiet),
                ],
            }
        }
    };
    let echo = (1.0 - span(t, SHAPES - 0.5, 0.35)) * (4.0 + 20.0 * hit);
    if echo > 0.5 {
        for k in (1..=5).rev() {
            let c = BRIGHT[(k + 1) % 7];
            let by = [
                at[0] + echo * k as f64 * 0.62,
                at[1] + echo * k as f64 * 0.62,
            ];
            s.write(&word, by, size, 0.155, |_| c, f(k as f64 * 0.25));
        }
    }
    let c = |n| inks[usize::from(n >= DENK)];
    s.write(&word, at, size, 0.155, c, f(0.0));
}

fn logo_scene(s: &mut Stage, t: f64) {
    let age = t - LOGO;
    s.back = NIGHT;
    s.cam.shake = shaken(t, 13.0 * (-age * 0.7).exp());
    s.cam.zoom = 1.0 + 0.25 * (-age * 7.0).exp();
    let corner = [[0.0, 0.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0], [0.0, 1.2]];
    let mut inks = [PAPER, YELLOW];
    for (i, (back, front)) in COATS.into_iter().enumerate() {
        let from = if i == 0 {
            LOGO
        } else {
            LOGO + BAR + (i as f64 - 1.0) * BEAT
        };
        let x = out(span(t, from, if i == 0 { 0.4 } else { 0.24 }));
        if x > 0.9999 {
            // It covers everything, so nothing below it counts.
            (s.back, inks) = (back, front);
            s.all.clear();
        } else if x > 0.0 {
            let m = [corner[i][0] * RIGHT, corner[i][1] * DOWN];
            s.dot(m, 2350.0 * x, back);
            inks = if x > 0.45 { front } else { inks };
        }
    }
    // A burst out of the dot.
    for k in 0..140u64 {
        let e = out(span(age, 0.0, 0.5 + 0.5 * dice(k)));
        if e >= 1.0 {
            continue;
        }
        let (sin, cos) = (TAU * dice(k + 300)).sin_cos();
        let r = 60.0 + 1250.0 * e * (0.35 + 0.65 * dice(k + 600));
        let p = |r: f64| [cos * r, sin * r];
        s.line(
            &[p(r), p(r + 130.0 * (1.0 - e))],
            16.0 * (1.0 - e),
            BRIGHT[k as usize % 7],
        );
    }
    origin(s, t, inks);
    name(s, t, inks);
    s.hand(
        &text(TAGLINE, 0.02),
        TAG_AT,
        TAG_SIZE,
        THIN,
        inks[0],
        span(t, LOGO + 1.7, 0.9),
    );
}

// --- 3. Rough in, neat out ---

const BEND: &str = "Bend it.";
const WORD: f64 = 170.0;
const WORD_AT: P = [0.0, DOWN - 80.0];
/// Where the street lies, and the sun.
const STREET: f64 = 190.0;
const SUN: P = [660.0, -300.0];

fn moved(p: &[P], by: P, size: f64, angle: f64) -> Path {
    p.iter()
        .map(|q| {
            let q = turn([q[0] * size, q[1] * size], angle);
            [q[0] + by[0], q[1] + by[1]]
        })
        .collect()
}

/// As a quick hand draws it, and what the app makes of that.
fn rough() -> &'static [(Path, Path); 3] {
    static ALL: OnceLock<[(Path, Path); 3]> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            boxed([0.0; 2], 560.0, 290.0),
            circle([0.0; 2], 125.0),
            vec![[-840.0, 0.0], [840.0, 0.0]],
        ]
        .map(|neat| {
            let n = 220;
            let seed = (length(&neat) * 10.0) as u64;
            let shaky: Path = even(&neat, n)
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let x = i as f64 / n as f64;
                    let w = |k: f64, a: f64| (x * TAU * k + a + seed as f64).sin();
                    // It does not end quite where it began.
                    let drift = 24.0 * (x - 0.5);
                    [
                        q[0] + 8.0 * w(3.0, 0.3) + 4.0 * w(7.0, 1.0) + drift * 0.6,
                        q[1] + 8.0 * w(2.0, 2.0) + 4.0 * w(5.0, 0.4) + drift,
                    ]
                })
                .collect();
            let found = match shapes::recognize(&shaky, 1.0) {
                Some(Shape::Lines(c)) if c.len() == neat.len() => c,
                Some(Shape::Ellipse(m, r)) if neat.len() > 5 => ring(m, r, -TAU / 4.0, TAU),
                _ => neat,
            };
            (shaky, found)
        })
    })
}

/// How far the street is pulled up and down.
fn hill(x: f64, t: f64) -> f64 {
    let pull = |k: f64| spring(t - (SHAPES + BAR + k * BEAT), 13.0, 6.5);
    let bump = |m: f64, w: f64| (-((x - m) / w).powi(2)).exp();
    -250.0 * pull(0.0) * bump(330.0, 270.0) + 95.0 * pull(1.0) * bump(-420.0, 250.0)
}

/// The idea takes shape: a street, the sun, and a tram that goes uphill.
fn lisbon(s: &mut Stage, t: f64) {
    let hit = thump(t);
    let c = blend(PAPER, INK, 0.16);
    grid(s, 60.0, c, |_| 2.4 + 1.2 * hit);
    let snap = SHAPES + BAR / 2.0;
    let age = t - snap;
    let e = spring(age, 20.0, 9.0);
    let bump = 1.0 + 0.16 * (-age.max(0.0) * 8.0).exp() * f64::from(age > 0.0);
    // Where it is on the street, and how steep that is.
    let x = lerp(-330.0, 210.0, soft(span(t, SHAPES + BAR + 0.1, 1.75)));
    let under = |x: f64| STREET + hill(x, t);
    let (left, right) = (under(x - 150.0), under(x + 150.0));
    let lean = ((right - left) / 300.0).atan();
    let tram = [x, (left + right) / 2.0];
    let spots = [[-330.0, -20.0], SUN, [0.0, STREET]];
    for i in [2usize, 1, 0] {
        let (shaky, neat) = &rough()[i];
        if age < 0.0 {
            let u = span(t, SHAPES + 0.05 + 0.27 * i as f64, 0.42);
            let p = part(&moved(shaky, spots[i], 1.0, 0.0), 0.0, soft(u));
            s.line(&p, 17.0, INK);
            if u > 0.0 && u < 1.0 {
                pen(s, *p.last().unwrap_or(&spots[i]), 24.0, BLUE);
            }
            continue;
        }
        match i {
            2 => {
                let p: Path = even(neat, 140)
                    .iter()
                    .map(|q| [q[0] * lerp(1.0, 1.35, e), under(q[0])])
                    .collect();
                s.line(&p, 18.0, INK);
            }
            1 => {
                let p = moved(&morph(shaky, neat, e, 0.0), SUN, bump + 0.04 * hit, 0.0);
                s.dot(SUN, 125.0 * bump, alpha(YELLOW, span(age, 0.0, 0.2)));
                for h in hatch(&p, 25.0, -0.8, soft(span(age, 0.05, 0.4))) {
                    s.line(&h, 9.0, ORANGE);
                }
                s.line(&p, 17.0, ORANGE);
                for k in 0..12 {
                    let a = TAU * f64::from(k) / 12.0 + 0.25 * age;
                    let at = |r: f64| [SUN[0] + r * a.cos(), SUN[1] + r * a.sin()];
                    let long = 55.0 * over(span(age, 0.02 * f64::from(k), 0.3));
                    s.line(&[at(168.0), at(168.0 + long)], 15.0, ORANGE);
                }
            }
            _ => body(s, &morph(shaky, neat, e, 0.0), tram, lean, bump, age),
        }
    }
    // The hand that bends the street.
    let held = span(t, SHAPES + BAR - 0.15, 0.15) * (1.0 - span(t, ZOOM - 0.1, 0.3));
    if held > 0.0 {
        let k = span(t, SHAPES + BAR + BEAT - 0.12, 0.12);
        let gx = lerp(330.0, -420.0, soft(k));
        let p = [gx, under(gx)];
        s.dot(p, 30.0 * held, PAPER);
        s.dot(p, 21.0 * held, BLUE);
    }
}

/// The tram. `age`: since it became neat.
fn body(s: &mut Stage, outline: &[P], at: P, lean: f64, bump: f64, age: f64) {
    let put = |p: P| {
        let q = turn([p[0] * bump, p[1] * bump], lean);
        [q[0] + at[0], q[1] + at[1]]
    };
    let all = |p: &[P]| -> Path { p.iter().map(|p| put(*p)).collect() };
    let up = 210.0;
    let frame: Path = outline.iter().map(|p| [p[0], p[1] - up]).collect();
    let fill = soft(span(age, 0.02, 0.3));
    let wide = 560.0 * fill * bump;
    let m = put([-280.0 + 280.0 * fill, -up]);
    s.tile(m, [wide, 290.0 * bump], 6.0, lean, YELLOW);
    let pop = |i: usize| over(span(age, 0.05 + 0.045 * i as f64, 0.22));
    for (i, x) in [-190.0, -64.0, 64.0, 190.0].into_iter().enumerate() {
        let e = pop(i) * bump;
        let m = put([x, -up - 36.0]);
        s.tile(m, [98.0 * e, 116.0 * e], 16.0 * e, lean, INK);
    }
    s.line(&all(&frame), 17.0, INK);
    for (i, x) in [-150.0, 150.0].into_iter().enumerate() {
        let e = pop(i + 3);
        s.dot(put([x, -40.0]), 50.0 * e, INK);
        s.dot(put([x, -40.0]), 20.0 * e, PAPER);
    }
    let e = pop(5);
    let wire = [[-40.0, -up - 150.0], [-10.0, -up - 150.0 - 90.0 * e]];
    s.line(&all(&wire), 13.0 * e, INK);
    let top = -up - 150.0 - 90.0 * e;
    s.line(&all(&[[-60.0, top], [40.0, top]]), 13.0 * e, INK);
}

fn shapes_scene(s: &mut Stage, t: f64) {
    s.back = PAPER;
    s.cam.shake = shaken(t, 5.0);
    lisbon(s, t);
    let (neat, bend) = (SHAPES + BAR / 2.0, SHAPES + BAR);
    for (w, from, to) in [("Rough in.", SHAPES, neat), ("Neat out.", neat, bend)] {
        if (from..to).contains(&t) {
            title(s, w, WORD_AT, WORD, INK, pop_and_go(t, from + 0.02, to));
        }
    }
    if t >= bend {
        title(s, BEND, WORD_AT, WORD, INK, pop(t, bend, 0.022));
    }
}

// --- 4. In, and in, and in ---

struct Level {
    words: &'static str,
    size: f64,
    at: P,
    weight: f64,
    back: Color,
    ink: Color,
}

const LEVELS: [Level; 7] = {
    const fn l(words: &'static str, size: f64, back: Color, ink: Color) -> Level {
        Level {
            words,
            size,
            at: [0.0, 125.0],
            weight: BOLD,
            back,
            ink,
        }
    }
    [
        Level {
            words: BEND,
            size: WORD,
            at: WORD_AT,
            weight: BOLD,
            back: PAPER,
            ink: INK,
        },
        l("Zoom in.", 330.0, YELLOW, INK),
        l("Further.", 330.0, PINK, PAPER),
        l("Much further.", 260.0, GREEN, PAPER),
        l("Still sharp.", 270.0, VIOLET, PAPER),
        l("No end.", 360.0, ORANGE, INK),
        // Nothing but somebody who is alone.
        l("", 1.0, NIGHT, PAPER),
    ]
};

/// The dot at the end of a level: where it is and how large.
fn full_stop(l: &Level) -> (P, f64) {
    let t = text(l.words, if l.weight == THIN { 0.02 } else { 0.03 });
    let p = t.lines[t.lines.len() - 1].1[0];
    (
        [
            l.at[0] - t.wide * l.size / 2.0 + p[0] * l.size,
            l.at[1] + p[1] * l.size,
        ],
        l.weight * l.size / 2.0,
    )
}

const FILL: f64 = 1300.0;

fn zoom_scene(s: &mut Stage, t: f64) {
    let x = ((t - ZOOM) / BAR * 2.0).min(5.9999);
    let k = x.floor() as usize;
    let f = x.fract();
    // Time to read, then a dive that ends on the beat.
    let dive = both(span(f, 0.30, 0.70));
    let f_all = 0.02 * f * (1.0 - dive) + dive;
    let (dot, r) = full_stop(&LEVELS[k]);
    let step = r / FILL;
    let z = (-step.ln() * f_all).exp();
    let c = {
        let w = (1.0 / z - step) / (1.0 - step);
        [dot[0] * (1.0 - w), dot[1] * (1.0 - w)]
    };
    let lean = 0.35 * (dive * TAU / 2.0).sin() * if k % 2 == 0 { 1.0 } else { -1.0 };
    let shake = shaken(t, 5.0);
    let cam = Cam {
        at: c,
        zoom: z,
        angle: lean,
        shake,
    };
    s.back = LEVELS[k].back;
    s.cam = cam;
    let show = |s: &mut Stage, k: usize, born: f64| {
        let l = &LEVELS[k];
        if l.words.is_empty() {
            return;
        }
        let next = LEVELS[k + 1].back;
        let w = text(l.words, if l.weight == THIN { 0.02 } else { 0.03 });
        let last = w.letters.len() - 1;
        let hit = thump(t);
        let put = |n: usize| {
            let mut p = if k == 0 {
                Put::default()
            } else {
                pop(born, 0.0, 0.016)(n)
            };
            if n != last && k > 0 {
                p.by[1] -= 16.0 * hit * if n % 2 == 0 { 1.0 } else { 0.2 };
            }
            if n == last {
                p = Put::default();
            }
            p
        };
        s.write(
            &w,
            l.at,
            l.size,
            l.weight,
            |n| if n == last { next } else { l.ink },
            put,
        );
    };
    if k == 0 {
        lisbon(s, t);
    }
    show(s, k, (f + if k == 0 { 1.0 } else { 0.24 }) * 1.0);
    // The world inside of the dot.
    if z * step > 0.002 {
        s.cam = cam;
        s.dot(dot, r * 1.0, LEVELS[k + 1].back);
        let q = [(c[0] - dot[0]) / step, (c[1] - dot[1]) / step];
        s.cam = Cam {
            at: q,
            zoom: z * step,
            angle: lean,
            shake,
        };
        if z * step > 0.02 {
            show(s, k + 1, (f - 0.76).max(0.0));
            if k == 5 {
                world::lamp(s, [0.0; 2], BLUE, "", f, 1.0);
            }
        }
    }
    // Rings that fly past.
    s.cam = Cam::default();
    let fast = (dive * TAU / 2.0).sin();
    for i in 0..5 {
        let e = (f * 1.6 + f64::from(i) / 5.0).fract();
        let c = alpha(LEVELS[k].ink, 0.22 * fast * (1.0 - e));
        s.line(
            &circle([0.0; 2], 60.0 + 1200.0 * e * e),
            3.0 + 14.0 * e * fast,
            c,
        );
    }
    // How far it is by now.
    let mut digits = 0.0;
    for l in &LEVELS[..k] {
        digits -= (full_stop(l).1 / FILL).log10();
    }
    digits += z.log10();
    let ink = if dive > 0.6 {
        LEVELS[k + 1].ink
    } else {
        LEVELS[k].ink
    };
    let n = digits.floor().max(0.0) as i64;
    if n == 0 {
        return;
    }
    let (a, b) = (text("×10", 0.02), text(&n.to_string(), 0.02));
    let at = [RIGHT - 190.0, DOWN - 70.0];
    s.write(&a, at, 74.0, 0.11, |_| ink, |_| Put::default());
    let left = at[0] + a.wide * 37.0 + b.wide * 23.0 + 6.0;
    s.write(
        &b,
        [left, at[1] - 40.0],
        46.0,
        0.12,
        |_| ink,
        |_| Put::default(),
    );
}

// --- 6. The name again ---

/// Blue, violet, pink, orange, yellow and back.
pub fn rainbow(x: f64) -> Color {
    const ALL: [Color; 8] = [BLUE, VIOLET, PINK, ORANGE, YELLOW, ORANGE, PINK, VIOLET];
    let x = x.rem_euclid(1.0) * 8.0;
    let i = x as usize % 8;
    blend(ALL[i], ALL[(i + 1) % 8], soft(x.fract()))
}

/// How askew the icon is: pushed by the person, put right by somebody who cares.
fn askew(t: f64) -> f64 {
    let push = 0.30 * spring(t - PUSHED, 15.0, 5.0);
    push * (1.0 - spring(t - RIGHTED, 26.0, 12.0))
}

pub fn outro_scene(s: &mut Stage, t: f64) {
    let age = t - OUTRO;
    s.back = PAPER;
    s.cam.shake = shaken(t, 10.0 * (-age * 4.0).exp());
    for k in 0..90u64 {
        let e = out(span(age, 0.0, 0.7 + 0.5 * dice(k)));
        if e < 1.0 {
            let (sin, cos) = (TAU * dice(k + 300)).sin_cos();
            let r = 260.0 + 1100.0 * e * (0.35 + 0.65 * dice(k + 600));
            let p = |r: f64| [cos * r, sin * r];
            s.line(
                &[p(r), p(r + 110.0 * (1.0 - e))],
                14.0 * (1.0 - e),
                BRIGHT[k as usize % 7],
            );
        }
    }
    // The strokes have become the sign. It makes room for the name.
    let up = both(span(age, 0.7, 0.7));
    let m = [0.0, lerp(0.0, -190.0, up)];
    let size = lerp(1.0, 0.62, up);
    let tile = over(span(age, -0.15, 0.4)) * size;
    let lean = askew(t);
    let on = |p: P| {
        let q = turn(p, lean);
        [q[0] + m[0], q[1] + m[1]]
    };
    let mut sheet = |by: f64, wide: f64, round: f64, c: Color| {
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|q| {
            let p = on([q[0] * wide, q[1] * wide]);
            (s.cam.px([p[0], p[1] + by]), 1.0)
        });
        s.sheet(corners, [wide; 2], round, c, None);
    };
    for j in (1..=8).rev() {
        let more = 9.0 * f64::from(j);
        let c = alpha(INK, 0.016);
        sheet(
            20.0 * size,
            460.0 * tile + more,
            118.0 * tile + more / 2.0,
            c,
        );
    }
    sheet(0.0, 460.0 * tile, 112.0 * tile, [1.0; 4]);
    let line: Path = wave([-16.0 * size, 14.0 * size], 268.0 * size)
        .into_iter()
        .map(on)
        .collect();
    s.line(&line, 44.0 * size, INK);
    let end = line[line.len() - 1];
    let glad = (-(t - RIGHTED - 0.12).abs() * 7.0).exp();
    s.line(
        &circle(end, 53.0 * size * (1.0 + 0.12 * glad)),
        10.0 * size,
        INK,
    );
    s.hand_in(
        &text(NAME, 0.05),
        [0.0, 225.0],
        230.0,
        0.14,
        |n| ON_PAPER[usize::from(n >= DENK)],
        span(age, 0.9, 0.8),
    );
    // The ink is in "think", too.
    let words = "Think in ink. Without edges.";
    let blue = |n| (2..5).contains(&n) || (9..12).contains(&n);
    s.hand_in(
        &text(words, 0.02),
        [0.0, 352.0],
        82.0,
        0.095,
        |n| {
            if blue(n) {
                BLUE
            } else {
                blend(PAPER, INK, 0.72)
            }
        },
        span(age, 1.6, 0.9),
    );
    let small = blend(PAPER, INK, 0.55 * span(age, 2.6, 0.4));
    s.write(
        &text(
            "Thinking along needs Claude Code or opencode on your Mac.",
            0.02,
        ),
        [0.0, DOWN - 40.0],
        36.0,
        0.1,
        |_| small,
        |_| Put::default(),
    );
    // One pushes it. The other one cannot leave it like that.
    let corner = |x: f64, y: f64| on([x * 230.0 * 0.62, y * 230.0 * 0.62]);
    let steps = |keys: &[(f64, P)]| {
        let i = keys.partition_point(|k| k.0 <= t).clamp(1, keys.len() - 1);
        let (a, b) = (keys[i - 1], keys[i]);
        mix(a.1, b.1, soft(span(t, a.0, b.0 - a.0)))
    };
    let touch = corner(1.02, -0.55);
    let you = steps(&[
        (PUSHED - 0.75, [1100.0, -330.0]),
        (PUSHED - 0.22, [touch[0] + 130.0, touch[1] - 25.0]),
        (PUSHED, touch),
        (PUSHED + 0.12, touch),
        (PUSHED + 0.5, [430.0, -300.0]),
    ]);
    let low = corner(-1.02, 0.62);
    let helps = steps(&[
        (RIGHTED - 0.75, [-1100.0, 40.0]),
        (RIGHTED - 0.25, [low[0] - 90.0, low[1] + 20.0]),
        (RIGHTED, low),
        (RIGHTED + 0.15, low),
        (RIGHTED + 0.6, [-330.0, -170.0]),
    ]);
    if t > PUSHED - 0.75 {
        world::lamp(s, you, BLUE, "you", 1.35, 0.0);
    }
    if t > RIGHTED - 0.75 {
        let (name, c) = world::TEAM[0];
        world::tagged(s, helps, c, name, 1.35, 0.0, -1.0);
    }
}

// --- All of it ---

pub fn moment<'a>(t: f64, atlas: &'a Atlas) -> Moment {
    let mut s = Stage::new(atlas);
    match t {
        ..LOGO => dot_scene(&mut s, t),
        LOGO..SHAPES => logo_scene(&mut s, t),
        SHAPES..ZOOM => shapes_scene(&mut s, t),
        ZOOM..ALONE => zoom_scene(&mut s, t),
        ALONE..OUTRO => world::world_scene(&mut s, t),
        _ => outro_scene(&mut s, t),
    }
    s.moment()
}

/// How many moments a picture needs: more, the faster things go.
pub fn moments(t: f64) -> usize {
    match t {
        ZOOM..ALONE => 28,
        LOGO..SHAPES => 18,
        ALL..OUTRO => 10,
        _ => 14,
    }
}

pub fn look(t: f64, back: [f32; 3], frame: u64) -> Look {
    let light = 0.3 * back[0] + 0.6 * back[1] + 0.1 * back[2];
    let hit = thump(t) as f32;
    let loud = matches!(t, LOGO..ALONE | WORK..SHARE | ALL..OUTRO);
    let mut split = if loud { 0.0010 + 0.0040 * hit } else { 0.0008 };
    // Where the picture is torn open.
    for at in [LOGO, PRESS, WORK, SORT, OUTRO] {
        split += 0.024 * (-(t - at).abs() * 9.0).exp() as f32;
    }
    let open = ((t / 0.4).min(1.0) * ((END - t) / 0.35).clamp(0.0, 1.0)) as f32;
    let dark = f64::from(1.0 - light) * 0.30 + 0.05;
    let white = [LOGO, PRESS, WORK]
        .iter()
        .map(|at| {
            if t >= *at {
                (-(t - at) * 13.0).exp()
            } else {
                0.0
            }
        })
        .sum::<f64>();
    Look {
        bloom: 0.20 * (1.0 - light).powi(2),
        split,
        dark: dark as f32,
        grain: 0.007,
        flash: [1.0, 1.0, 1.0, (white * 0.55) as f32],
        seed: (frame % 997) as f32 / 997.0,
        level: open,
        warp: if loud { 0.009 * hit } else { 0.0 },
        pad: 0.0,
    }
}
