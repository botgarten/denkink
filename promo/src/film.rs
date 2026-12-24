//! The film, scene by scene. Everything begins with a dot, and everything is made of strokes.

use crate::draw::*;
use crate::gpu::{H, Look, Moment, One, W};
use crate::pull::{Grab, Hold};
use crate::score::{self, BAR, BEAT, *};
use crate::shapes::{self, Shape};
use bench_core::{Id, Stroke};
use std::f64::consts::TAU;
use std::sync::OnceLock;

const BOLD: f64 = 0.13;
const LIGHT: f64 = 0.085;

/// Of the picture, seen from its middle.
const RIGHT: f64 = W as f64 / 2.0;
const DOWN: f64 = H as f64 / 2.0;

/// 1 at every kick, then quickly less.
fn thump(t: f64) -> f64 {
    static ALL: OnceLock<Vec<f64>> = OnceLock::new();
    let all = ALL.get_or_init(score::kicks);
    let i = all.partition_point(|k| *k <= t);
    if i == 0 {
        0.0
    } else {
        (-(t - all[i - 1]) * 8.0).exp()
    }
}

fn shaken(t: f64, much: f64) -> P {
    let a = thump(t) * much;
    [(t * 91.0).sin() * a, (t * 77.0 + 1.0).cos() * a]
}

fn stroke(p: &[P], straight: bool) -> Stroke {
    Stroke {
        points: p.iter().map(|p| p.map(|v| v as f32)).collect(),
        width: 4.0,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: true,
        handles: if straight {
            vec![[0.0; 4]; p.len()]
        } else {
            Vec::new()
        },
        id: Id::NONE,
        extra: None,
    }
}

fn path(s: &Stroke) -> Path {
    s.points.iter().map(|p| p.map(f64::from)).collect()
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
fn pop_and_go(t: f64, from: f64, to: f64) -> impl Fn(usize) -> Put {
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

fn grid(s: &mut Stage, apart: f64, c: Color, r: impl Fn(P) -> f64) {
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

fn wave(m: P, size: f64) -> Path {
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

fn dot_scene(s: &mut Stage, t: f64) {
    s.back = NIGHT;
    let drawn = |t: f64| {
        let x = span(t, 2.0, 5.0);
        // A little faster on every beat.
        (x + 0.012
            * ((t - 2.0) / BEAT * TAU).sin()
            * (x * 8.0).min(1.0)
            * ((1.0 - x) * 8.0).min(1.0))
        .powf(1.12)
    };
    let u = drawn(t);
    let near = soft(span(t, 6.1, 1.5));
    let slow: P = {
        let n = 12;
        let all = (0..n)
            .map(|k| tip(drawn(t - 0.05 * f64::from(k))))
            .fold([0.0; 2], |a, p| [a[0] + p[0], a[1] + p[1]]);
        all.map(|v| v / f64::from(n))
    };
    s.cam.at = mix(
        [slow[0] + 90.0 * span(t, 2.0, 1.0), slow[1] * 0.6 + 30.0],
        [BULB[0], BULB[1] + 60.0],
        near,
    );
    s.cam.zoom = lerp(lerp(1.5, 1.22, soft(span(t, 1.8, 1.5))), 1.0, near);
    let line = &one_line().0;
    // Words on the way.
    let words = |s: &mut Stage, w: &str, at: P, from: f64| {
        let c = blend(NIGHT, PAPER, 0.92);
        s.hand(&text(w, 0.02), at, 66.0, LIGHT, c, span(t, from, 1.0));
    };
    words(s, "It starts with a drop of ink.", [0.0, 215.0], 0.75);
    words(s, "Then a line.", [770.0, 215.0], 2.85);
    words(s, "Then a thought.", [1400.0, 215.0], 4.1);
    let born = spring(t - 0.5, 16.0, 7.0);
    let (p, tail) = (part(line, 0.0, u), part(line, (u - 0.07).max(0.0), u));
    s.glow_line(&tail, 34.0, alpha(BLUE, 0.10));
    s.line(&p, 13.0, PAPER);
    let on = span(t, 7.0, 0.12) * (0.82 + 0.18 * thump(t));
    if on > 0.0 {
        s.glow(BULB, 330.0, alpha(YELLOW, 0.55 * on));
        s.dot(BULB, 203.0, alpha(YELLOW, on * 0.92));
        s.line(&p, 13.0, PAPER);
        rays(s, t, 7.0, 1.0);
    }
    let at = tip(u);
    let hit = thump(t);
    s.glow(at, 70.0 + 60.0 * hit, alpha(BLUE, 0.55 * born));
    s.dot(at, (17.0 + 9.0 * hit) * born, PAPER);
    // The heart is heard, and seen.
    for k in score::kicks()
        .into_iter()
        .filter(|k| (0.0..2.4).contains(k) || (6.9..7.1).contains(k))
    {
        let x = span(t, k + if k < 0.4 { 0.5 } else { 0.0 }, 0.9);
        if x > 0.0 && x < 1.0 {
            let c = alpha(blend(BLUE, PAPER, 0.3), (1.0 - x).powi(2));
            s.line(&circle(at, 24.0 + 330.0 * out(x)), 5.0 * (1.0 - x) + 0.5, c);
        }
    }
    if t > 1.7 {
        pen(
            s,
            at,
            34.0 * over(span(t, 1.7, 0.25)),
            blend(BLUE, PAPER, 0.35),
        );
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

// --- 2. Everything one can draw ---

/// Small pictures between -1 and 1.
fn icons() -> &'static Vec<Vec<Path>> {
    static ALL: OnceLock<Vec<Vec<Path>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let l = |p: &[P]| p.to_vec();
        let c = |x: f64, y: f64, r: f64| circle([x, y], r);
        let bow = |x: f64, y: f64, rx: f64, ry: f64, a: f64, b: f64| {
            ring([x, y], [rx, ry], a * TAU, (b - a) * TAU)
        };
        let smooth = |p: &[P]| through(p, false);
        let round = |p: &[P]| through(p, true);
        vec![
            // House
            vec![
                l(&[[-0.9, 0.0], [0.0, -0.85], [0.9, 0.0]]),
                l(&[[-0.65, -0.2], [-0.65, 0.85], [0.65, 0.85], [0.65, -0.2]]),
                l(&[[-0.2, 0.85], [-0.2, 0.3], [0.2, 0.3], [0.2, 0.85]]),
            ],
            // Tree
            vec![
                round(&[
                    [0.0, -0.95],
                    [0.6, -0.6],
                    [0.75, 0.0],
                    [0.3, 0.35],
                    [-0.3, 0.35],
                    [-0.75, 0.0],
                    [-0.6, -0.6],
                ]),
                l(&[[0.0, 0.95], [0.0, -0.3]]),
                l(&[[0.0, 0.1], [0.32, -0.2]]),
            ],
            // Star
            vec![star([0.0, 0.05], 0.9, 0.0)],
            // Heart
            vec![heart([0.0, 0.0], 0.85)],
            // Note
            vec![
                c(-0.5, 0.6, 0.27),
                c(0.55, 0.42, 0.27),
                l(&[[-0.23, 0.6], [-0.23, -0.65], [0.82, -0.85], [0.82, 0.42]]),
            ],
            // Rocket
            vec![
                smooth(&[
                    [-0.35, 0.5],
                    [-0.42, -0.1],
                    [0.0, -0.98],
                    [0.42, -0.1],
                    [0.35, 0.5],
                ]),
                l(&[[-0.35, 0.5], [0.35, 0.5]]),
                c(0.0, -0.18, 0.17),
                smooth(&[[-0.4, 0.05], [-0.78, 0.4], [-0.72, 0.8], [-0.35, 0.45]]),
                smooth(&[[0.4, 0.05], [0.78, 0.4], [0.72, 0.8], [0.35, 0.45]]),
                smooth(&[[-0.15, 0.62], [0.0, 1.0], [0.15, 0.62]]),
            ],
            // Cup
            vec![
                l(&[
                    [-0.7, -0.35],
                    [-0.6, 0.75],
                    [0.4, 0.75],
                    [0.5, -0.35],
                    [-0.7, -0.35],
                ]),
                bow(0.5, 0.15, 0.38, 0.32, -0.2, 0.22),
                smooth(&[
                    [-0.35, -0.55],
                    [-0.25, -0.72],
                    [-0.38, -0.86],
                    [-0.28, -1.0],
                ]),
                smooth(&[[0.08, -0.55], [0.18, -0.72], [0.05, -0.86], [0.15, -1.0]]),
            ],
            // Sun
            {
                let mut v = vec![c(0.0, 0.0, 0.42)];
                v.extend((0..8).map(|i| {
                    let (s, k) = (TAU * f64::from(i) / 8.0).sin_cos();
                    vec![[0.64 * k, 0.64 * s], [0.95 * k, 0.95 * s]]
                }));
                v
            },
            // Mountains
            vec![
                l(&[
                    [-1.0, 0.7],
                    [-0.3, -0.6],
                    [0.15, 0.15],
                    [0.45, -0.2],
                    [1.0, 0.7],
                    [-1.0, 0.7],
                ]),
                l(&[[-0.52, -0.18], [-0.3, 0.0], [-0.08, -0.22]]),
            ],
            // Fish
            vec![
                smooth(&[
                    [0.55, 0.0],
                    [0.05, -0.48],
                    [-0.6, -0.2],
                    [-0.85, 0.0],
                    [-0.6, 0.2],
                    [0.05, 0.48],
                    [0.55, 0.0],
                ]),
                l(&[[0.55, 0.0], [0.98, -0.42], [0.98, 0.42], [0.55, 0.0]]),
                vec![[-0.5, -0.07], [-0.49, -0.07]],
            ],
            // Flower
            {
                let mut v = vec![c(0.0, -0.3, 0.17)];
                v.extend((0..6).map(|i| {
                    let (s, k) = (TAU * f64::from(i) / 6.0).sin_cos();
                    circle([0.38 * k, -0.3 + 0.38 * s], 0.2)
                }));
                v.push(smooth(&[[0.0, 0.1], [0.06, 0.5], [0.0, 0.98]]));
                v.push(smooth(&[[0.03, 0.7], [0.3, 0.42], [0.5, 0.5], [0.03, 0.7]]));
                v
            },
            // Speech
            vec![
                smooth(&[
                    [-0.35, 0.45],
                    [-0.82, 0.25],
                    [-0.85, -0.45],
                    [-0.3, -0.75],
                    [0.4, -0.72],
                    [0.88, -0.35],
                    [0.8, 0.25],
                    [0.2, 0.48],
                    [-0.05, 0.48],
                ]),
                l(&[[-0.05, 0.48], [-0.5, 0.92], [-0.35, 0.45]]),
                l(&[[-0.4, -0.12], [-0.39, -0.12]]),
                l(&[[0.0, -0.12], [0.01, -0.12]]),
                l(&[[0.4, -0.12], [0.41, -0.12]]),
            ],
            // Key
            vec![
                c(-0.5, 0.0, 0.36),
                l(&[[-0.14, 0.0], [0.95, 0.0], [0.95, 0.34]]),
                l(&[[0.58, 0.0], [0.58, 0.28]]),
            ],
            // Boat
            vec![
                l(&[
                    [-0.9, 0.35],
                    [0.9, 0.35],
                    [0.55, 0.85],
                    [-0.55, 0.85],
                    [-0.9, 0.35],
                ]),
                l(&[[0.0, 0.35], [0.0, -0.95]]),
                l(&[[0.0, -0.9], [0.68, 0.12], [0.0, 0.12]]),
                l(&[[0.0, -0.6], [-0.5, 0.12], [0.0, 0.12]]),
            ],
            // Bolt
            vec![l(&[
                [0.15, -0.95],
                [-0.55, 0.12],
                [-0.02, 0.12],
                [-0.18, 0.95],
                [0.58, -0.2],
                [0.05, -0.2],
                [0.15, -0.95],
            ])],
            // Cat
            vec![
                smooth(&[
                    [-0.6, -0.35],
                    [-0.72, 0.1],
                    [-0.5, 0.6],
                    [0.0, 0.8],
                    [0.5, 0.6],
                    [0.72, 0.1],
                    [0.6, -0.35],
                ]),
                l(&[
                    [-0.6, -0.35],
                    [-0.62, -0.9],
                    [-0.22, -0.55],
                    [0.22, -0.55],
                    [0.62, -0.9],
                    [0.6, -0.35],
                ]),
                l(&[[-0.3, 0.02], [-0.29, 0.02]]),
                l(&[[0.3, 0.02], [0.31, 0.02]]),
                smooth(&[
                    [-0.2, 0.35],
                    [-0.08, 0.45],
                    [0.0, 0.33],
                    [0.08, 0.45],
                    [0.2, 0.35],
                ]),
            ],
            // Moon
            vec![
                smooth(&[
                    [0.25, -0.9],
                    [-0.45, -0.7],
                    [-0.8, 0.0],
                    [-0.45, 0.7],
                    [0.3, 0.88],
                    [0.75, 0.55],
                ]),
                smooth(&[[0.25, -0.9], [0.0, -0.3], [0.2, 0.35], [0.75, 0.55]]),
            ],
            // Pencil
            vec![
                l(&[
                    [-0.8, 0.8],
                    [-0.68, 0.28],
                    [0.45, -0.85],
                    [0.85, -0.45],
                    [-0.28, 0.68],
                    [-0.8, 0.8],
                ]),
                l(&[[-0.68, 0.28], [-0.28, 0.68]]),
                l(&[[0.2, -0.6], [0.6, -0.2]]),
            ],
            // Flag
            vec![
                l(&[[-0.65, 0.95], [-0.65, -0.9]]),
                smooth(&[[-0.65, -0.85], [-0.15, -0.98], [0.3, -0.72], [0.8, -0.85]]),
                smooth(&[[-0.65, 0.05], [-0.15, -0.08], [0.3, 0.18], [0.8, 0.05]]),
                l(&[[0.8, -0.85], [0.8, 0.05]]),
            ],
            // Leaf
            vec![
                smooth(&[
                    [-0.75, 0.75],
                    [-0.7, -0.2],
                    [0.0, -0.75],
                    [0.85, -0.85],
                    [0.75, 0.0],
                    [0.2, 0.7],
                    [-0.75, 0.75],
                ]),
                smooth(&[[-0.95, 0.95], [-0.2, 0.2], [0.45, -0.45]]),
            ],
            // Diamond
            vec![
                l(&[
                    [-0.55, -0.7],
                    [0.55, -0.7],
                    [0.95, -0.2],
                    [0.0, 0.9],
                    [-0.95, -0.2],
                    [-0.55, -0.7],
                ]),
                l(&[[-0.95, -0.2], [0.95, -0.2]]),
                l(&[
                    [-0.3, -0.2],
                    [0.0, 0.9],
                    [0.3, -0.2],
                    [0.0, -0.7],
                    [-0.3, -0.2],
                ]),
            ],
            // Camera
            vec![
                l(&[
                    [-0.95, -0.45],
                    [-0.45, -0.45],
                    [-0.25, -0.75],
                    [0.25, -0.75],
                    [0.45, -0.45],
                    [0.95, -0.45],
                    [0.95, 0.7],
                    [-0.95, 0.7],
                    [-0.95, -0.45],
                ]),
                c(0.0, 0.1, 0.36),
            ],
            // Crown
            vec![l(&[
                [-0.85, 0.65],
                [-0.95, -0.5],
                [-0.42, 0.02],
                [0.0, -0.75],
                [0.42, 0.02],
                [0.95, -0.5],
                [0.85, 0.65],
                [-0.85, 0.65],
            ])],
            // Chart
            vec![
                l(&[[-0.85, -0.85], [-0.85, 0.85], [0.9, 0.85]]),
                l(&[[-0.45, 0.45], [-0.1, 0.0], [0.2, 0.25], [0.8, -0.6]]),
                l(&[[0.42, -0.6], [0.8, -0.6], [0.8, -0.2]]),
            ],
        ]
    })
}

fn build_scene(s: &mut Stage, t: f64) {
    s.back = NIGHT;
    let x = span(t, BUILD, 2.0 * BAR);
    let fall = into(span(t, LOGO - 1.75, 1.3));
    let left = 1.0 - fall;
    let hit = thump(t);
    s.cam.at = [
        BULB[0],
        BULB[1] + lerp(60.0, -26.0, soft((x * 5.0).min(1.0))) * left,
    ];
    s.cam.zoom = lerp(1.0, 0.66, soft(span(t, BUILD, 6.0))) * (1.0 + 0.035 * hit);
    s.cam.angle = 0.10 * ((t - BUILD) * 0.8).sin() + 0.9 * fall;
    s.cam.shake = shaken(t, 4.0 + 10.0 * span(t, bar(6.0), 3.0));
    let twist = |p: P| {
        let q = [p[0] - BULB[0], p[1] - BULB[1]];
        let q = turn([q[0] * left, q[1] * left], fall * 4.5 + (t - BUILD) * 0.09);
        [q[0] + BULB[0], q[1] + BULB[1]]
    };
    let when = score::icons();
    let n = when.len();
    let mut put = 0;
    for (i, from) in when.iter().enumerate() {
        let age = t - from;
        if age < 0.0 {
            continue;
        }
        put += 1;
        // Outwards in a spiral.
        let ring_n = if i < 7 {
            (i, 7, 610.0)
        } else {
            (i - 7, n - 7, 1090.0)
        };
        let order = (ring_n.0 * if i < 7 { 3 } else { 5 }) % ring_n.1;
        let x = (order as f64 + 0.5) / ring_n.1 as f64;
        let a = TAU * (0.75 + if i < 7 { 0.58 } else { 0.68 } * (x - 0.5));
        let r = [ring_n.2 * 1.14, ring_n.2 * if i < 7 { 0.76 } else { 0.60 }];
        let at = [BULB[0] + r[0] * a.cos(), BULB[1] + 40.0 + r[1] * a.sin()];
        let c = BRIGHT[i % 7];
        let size = 118.0 * over(span(age, 0.0, 0.24)) * left.powf(0.6) * (1.0 + 0.10 * hit);
        let lean = 0.16 * dice2(i as u64 + 5) + 0.05 * (t * 3.0 + i as f64).sin();
        let m = twist(at);
        s.glow(
            m,
            150.0 * (-age * 5.0).exp() + 20.0,
            alpha(c, 0.8 * (-age * 5.0).exp()),
        );
        for (k, p) in icons()[i % 24].iter().enumerate() {
            let q: Path = p
                .iter()
                .map(|q| {
                    let q = turn([q[0] * size, q[1] * size], lean + fall * 5.0);
                    [q[0] + m[0], q[1] + m[1]]
                })
                .collect();
            let q = part(&q, 0.0, out(span(age, 0.03 * k as f64, 0.35)));
            s.line(&q, 13.0 * (size / 118.0).min(1.0), c);
        }
        // Sparks.
        for k in 0..9 {
            let id = (i * 31 + k) as u64;
            let e = out(span(age, 0.0, 0.5));
            let (sin, cos) = (TAU * dice(id)).sin_cos();
            let far = 60.0 + 190.0 * e * (0.5 + dice(id + 900));
            let p = |f: f64| [m[0] + cos * f, m[1] + sin * f];
            s.line(&[p(far), p(far + 34.0 * (1.0 - e))], 7.0 * (1.0 - e), c);
        }
    }
    let _ = put;
    let (line, share) = one_line();
    let gone = lerp(0.0, *share, soft(span(t, BUILD, 1.4)));
    let p: Path = part(line, gone, 1.0).into_iter().map(twist).collect();
    s.glow(
        BULB,
        330.0 * left,
        alpha(YELLOW, 0.5 * (0.7 + 0.3 * hit) * left),
    );
    s.dot(BULB, 203.0 * left, YELLOW);
    if fall < 0.02 {
        rays(s, t, 7.0, 1.0);
    }
    s.line(&p, 13.0 * left.max(0.15), PAPER);
    let small = span(t, LOGO - 0.62, 0.2);
    if small > 0.0 {
        s.cam = Cam::default();
        let r = 13.0 + 3.0 * (t * 60.0).sin() * small;
        s.glow([0.0; 2], 90.0, alpha(BLUE, 0.7 * small));
        s.dot([0.0; 2], r * small, PAPER);
    }
    // Words for what is seen.
    s.cam = Cam::default();
    s.cam.shake = shaken(t, 3.0);
    let say = [
        ("Notes.", 0.0, 2.0),
        ("Sketches.", 2.0, 4.0),
        ("Plans.", 4.0, 5.0),
        ("Dreams.", 5.0, 6.0),
        ("Everything.", 6.0, 7.1),
    ];
    for (i, (w, from, to)) in say.into_iter().enumerate() {
        let (from, to) = (BUILD + from, BUILD + to);
        if (from..to).contains(&t) {
            let size = 128.0 + 14.0 * i as f64;
            let c = [PAPER, PAPER, PAPER, PAPER, YELLOW][i];
            title(s, w, [0.0, DOWN - 62.0], size, c, pop_and_go(t, from, to));
        }
    }
}

// --- 3. The name ---

/// Colors of the picture on the beats of the second bar: the paper, what is written, and the "ink"
/// in the name.
const COATS: [(Color, Inks); 5] = [
    (PAPER, ON_PAPER),
    (BLUE, [PAPER, YELLOW]),
    (YELLOW, [INK, VIOLET]),
    (PINK, [PAPER, INK]),
    (PAPER, ON_PAPER),
];
type Inks = [Color; 2];
const ON_PAPER: Inks = [INK, BLUE];
const NAME: &str = "Denkink";
/// So many of its letters are from "denken", the others are "ink".
const DENK: usize = 4;
const TAGLINE: &str = "An infinite canvas for your ideas.";
const TAG_AT: P = [0.0, 262.0];
const TAG_SIZE: f64 = 72.0;

/// Where the name comes from, above its two halves.
fn origin(s: &mut Stage, t: f64, inks: Inks) {
    let word = text(NAME, 0.05);
    let size = 400.0;
    let x = |n: usize, side: f64| {
        let [m, w] = word.letters[n];
        (m + side * w / 2.0 - word.wide / 2.0) * size
    };
    let away = span(t, ZOOM - 0.55, 0.3);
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
            let quiet = 1.0 - soft(span(t, ZOOM - 0.4, 0.4));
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
    let echo = (1.0 - span(t, ZOOM - 0.5, 0.35)) * (4.0 + 20.0 * hit);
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
        LIGHT,
        inks[0],
        span(t, LOGO + 1.7, 0.9),
    );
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

const LEVELS: [Level; 9] = {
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
            words: TAGLINE,
            size: TAG_SIZE,
            at: TAG_AT,
            weight: LIGHT,
            back: PAPER,
            ink: INK,
        },
        l("Zoom in.", 330.0, BLUE, PAPER),
        l("Further.", 330.0, YELLOW, INK),
        l("Much further.", 260.0, PINK, PAPER),
        l("Still sharp.", 270.0, NIGHT, PAPER),
        l("No walls.", 310.0, GREEN, PAPER),
        l("No edges.", 310.0, VIOLET, PAPER),
        l("No end.", 360.0, ORANGE, INK),
        l("", 1.0, PAPER, INK),
    ]
};

/// The dot at the end of a level: where it is and how large.
fn full_stop(l: &Level) -> (P, f64) {
    let t = text(l.words, if l.weight == LIGHT { 0.02 } else { 0.03 });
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
    let x = ((t - ZOOM) / BAR * 2.0).min(7.9999);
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
        let w = text(l.words, if l.weight == LIGHT { 0.02 } else { 0.03 });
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
        name(s, t, ON_PAPER);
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

// --- 5. Rough in, neat out ---

const SPOTS: [f64; 3] = [-590.0, 0.0, 590.0];
const COLORS3: [Color; 3] = [PINK, BLUE, GREEN];

/// As a quick hand draws them.
fn rough() -> &'static [(Path, Path); 3] {
    static ALL: OnceLock<[(Path, Path); 3]> = OnceLock::new();
    ALL.get_or_init(|| {
        let r = 215.0;
        [
            boxed([0.0; 2], 2.0 * r, 1.9 * r),
            circle([0.0; 2], r),
            polygon([0.0, 40.0], r * 1.2, 3, 0.0),
        ]
        .map(|neat| {
            let n = 220;
            let p = even(&neat, n);
            let seed = (length(&neat) * 10.0) as u64;
            let shaky: Path = p
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let x = i as f64 / n as f64;
                    let w = |k: f64, a: f64| (x * TAU * k + a + seed as f64).sin();
                    // It does not end quite where it began.
                    let drift = 26.0 * (x - 0.5);
                    [
                        q[0] + 9.0 * w(3.0, 0.3) + 5.0 * w(7.0, 1.0) + drift * 0.6,
                        q[1] + 9.0 * w(2.0, 2.0) + 5.0 * w(5.0, 0.4) + drift,
                    ]
                })
                .collect();
            // The app finds out what was meant.
            let found = match shapes::recognize(&shaky, 1.0) {
                Some(Shape::Lines(c)) => c,
                Some(Shape::Ellipse(m, r)) => ring(m, r, -TAU / 4.0, TAU),
                None => neat,
            };
            (shaky, found)
        })
    })
}

fn moved(p: &[P], by: P, size: f64, angle: f64) -> Path {
    p.iter()
        .map(|q| {
            let q = turn([q[0] * size, q[1] * size], angle);
            [q[0] + by[0], q[1] + by[1]]
        })
        .collect()
}

fn frame_shape() -> Path {
    boxed([0.0, -80.0], 860.0, 470.0)
}

fn shapes_scene(s: &mut Stage, t: f64) {
    s.back = PAPER;
    let hit = thump(t);
    s.cam.shake = shaken(t, 5.0);
    let shown = out(span(t, SHAPES, 0.5));
    let c = blend(PAPER, INK, 0.16);
    grid(s, 60.0, c, |p| {
        (2.2 + 3.0 * hit * (1.0 - (far(p, [0.0; 2]) / 900.0).min(1.0))) * shown
    });
    let snaps = score::snaps();
    let last = SHAPES + 3.0 * BAR;
    let y = -80.0;
    for i in 0..3 {
        let (shaky, neat) = &rough()[i];
        let at = [SPOTS[i], y];
        let from = SHAPES + 0.1 + 0.52 * i as f64;
        let u = span(t, from, 0.62);
        let age = t - snaps[i];
        if age < 0.0 {
            let p = part(&moved(shaky, at, 1.0, 0.0), 0.0, soft(u));
            s.line(&p, 17.0, INK);
            if u > 0.0 && u < 1.0 {
                pen(s, *p.last().unwrap_or(&at), 24.0, BLUE);
            }
            continue;
        }
        let c = COLORS3[i];
        let e = spring(age, 20.0, 9.0);
        let bump = 1.0 + 0.22 * (-age * 8.0).exp() + 0.05 * hit;
        // On every beat of the last bar another shape.
        let r = 232.0;
        let forms: [Path; 5] = match i {
            0 => [
                neat.clone(),
                star([0.0; 2], r, 0.0),
                circle([0.0; 2], r),
                heart([0.0; 2], r),
                polygon([0.0; 2], r, 6, 0.0),
            ],
            1 => [
                neat.clone(),
                polygon([0.0; 2], r * 1.1, 4, 0.0),
                star([0.0; 2], r, 0.3),
                polygon([0.0; 2], r, 5, 0.0),
                circle([0.0; 2], r),
            ],
            _ => [
                neat.clone(),
                circle([0.0; 2], r),
                heart([0.0; 2], r),
                polygon([0.0; 2], r, 8, 0.2),
                star([0.0; 2], r, 0.0),
            ],
        };
        let since = (t - (SHAPES + 2.0 * BAR)) / BEAT;
        let k = since.floor().clamp(-1.0, 3.0) as i64;
        let form = if k < 0 {
            morph(shaky, neat, e, 0.0)
        } else {
            let k = k as usize;
            let x = spring((since - k as f64) * BEAT, 17.0, 9.0);
            morph(&forms[k], &forms[k + 1], x, 1.3)
        };
        // In the end they become one.
        let g = both(span(t, last - 0.42, 0.42));
        let turned = 0.35 * since.max(0.0) * (1.0 - g);
        let p = moved(&form, at, bump, turned);
        let p = if g > 0.0 {
            morph(&p, &frame_shape(), g, 0.9)
        } else {
            p
        };
        let c = blend(c, INK, g);
        for k in (1..=3).rev() {
            let far = 11.0 * hit * k as f64 * (1.0 - g);
            if far > 0.5 {
                s.line(
                    &moved(&p, [far, far], 1.0, 0.0),
                    17.0,
                    blend(c, PAPER, 0.25 * k as f64),
                );
            }
        }
        let full = soft(span(age, 0.06, 0.4)) * (1.0 - span(t, last - 0.42, 0.2));
        for h in hatch(&p, 27.0, -0.8, full) {
            s.line(&h, 9.0, blend(PAPER, c, 0.42 + 0.3 * hit));
        }
        s.line(&p, 17.0, c);
        let x = out(span(age, 0.0, 0.5));
        if x < 1.0 {
            s.line(
                &circle(at, 230.0 + 230.0 * x),
                22.0 * (1.0 - x),
                alpha(c, 1.0 - x),
            );
            for k in 0..12 {
                let (sin, cos) = (TAU * f64::from(k) / 12.0).sin_cos();
                let p = |r: f64| [at[0] + cos * r, at[1] + sin * r];
                s.line(
                    &[
                        p(280.0 + 180.0 * x),
                        p(280.0 + 180.0 * x + 70.0 * (1.0 - x)),
                    ],
                    10.0 * (1.0 - x),
                    c,
                );
            }
        }
    }
    let low = [0.0, DOWN - 110.0];
    let half = SHAPES + BAR;
    if t < half {
        title(
            s,
            "Rough in.",
            low,
            170.0,
            INK,
            pop_and_go(t, SHAPES + 0.25, half),
        );
    } else if t < half + BAR {
        title(
            s,
            "Neat out.",
            low,
            170.0,
            INK,
            pop_and_go(t, half, half + BAR),
        );
    } else if t < last - 0.2 {
        title(
            s,
            "Any shape.",
            low,
            170.0,
            INK,
            pop_and_go(t, half + BAR, last - 0.2),
        );
    }
}

// --- 6. A hand ---

fn hand_scene(s: &mut Stage, t: f64) {
    let (bend, play) = (HAND + BAR, HAND + 2.0 * BAR);
    let flood = out(span(t, HAND, 0.32));
    s.back = PAPER;
    s.dot([0.0, -60.0], 2300.0 * flood, BLUE);
    s.cam.shake = shaken(t, 6.0);
    let ink = if flood > 0.3 { PAPER } else { INK };
    let hit = thump(t);
    // Out on the beat, held, and let go.
    let pull = |t: f64, from: f64, long: f64| {
        let x = t - from;
        if x < 0.0 {
            0.0
        } else if x < long {
            out(x / long)
        } else {
            (-(x - long) * 7.0).exp() * ((x - long) * 26.0).cos()
        }
    };
    let grip = |s: &mut Stage, p: P, held: f64| {
        s.dot(p, 21.0 + 9.0 * held, PAPER);
        s.dot(p, 14.0 + 7.0 * held, if held > 0.3 { YELLOW } else { BLUE });
    };
    if t < bend {
        let shape = stroke(&frame_shape(), true);
        let pulls = [
            (0.0, vec![1usize], [230.0, -150.0]),
            (1.0, vec![3], [-250.0, 120.0]),
            (2.0, vec![0, 4], [-190.0, -170.0]),
            (3.0, vec![2], [240.0, 150.0]),
        ];
        let mut now = shape.clone();
        let mut grips: Vec<(P, f64)> = Vec::new();
        for (k, at, by) in pulls {
            let e = pull(t, HAND + k * BEAT, 0.24);
            let from = now.points[at[0]].map(f64::from);
            // The same code that bends shapes in the app.
            let g = Grab::new(now.clone(), Hold::Corner(at), from, 1.0, 10_000);
            let to = [from[0] + by[0] * e, from[1] + by[1] * e];
            now = g.pulled(to);
            grips.push((to, e.max(0.0)));
        }
        let p = path(&now);
        let gone = into(span(t, bend - 0.16, 0.16));
        for k in (1..=4).rev() {
            let far = 13.0 * k as f64 * (0.25 + hit);
            s.line(
                &moved(&p, [0.0, far], 1.0, 0.0),
                19.0,
                blend(BLUE, NIGHT, 0.11 * (5 - k) as f64),
            );
        }
        s.line(&p, 19.0, ink);
        for (p, held) in grips {
            grip(s, p, held * (1.0 - gone));
        }
    } else if t < play {
        let r = 235.0;
        let m = [0.0, -60.0];
        let ball = even(&circle(m, r), 160);
        let grown = morph(&frame_shape(), &ball, spring(t - bend, 16.0, 9.0), 0.6);
        let mut now = stroke(&grown, false);
        let mut held = (m, 0.0);
        for (k, a, long) in [
            (1.0, 0.0, 270.0),
            (1.5, 2.6, 240.0),
            (2.0, 4.4, 250.0),
            (2.5, 1.2, 240.0),
            (3.0, 3.5, 300.0),
            (3.5, 5.4, 260.0),
        ] {
            let e = pull(t, bend + k * BEAT, 0.2);
            if e.abs() < 1e-3 {
                continue;
            }
            let (sin, cos) = f64::sin_cos(a);
            let q = [m[0] + r * cos, m[1] + r * sin];
            let near = (0..now.points.len())
                .min_by(|&a, &b| {
                    far(now.points[a].map(f64::from), q)
                        .total_cmp(&far(now.points[b].map(f64::from), q))
                })
                .unwrap_or(0);
            let p = path(&now);
            let along: f64 = length(&p[..=near]);
            let from = p[near];
            let to = [from[0] + cos * long * e, from[1] + sin * long * e];
            now = Grab::new(now, Hold::Curve(along), from, 90.0, 10_000).pulled(to);
            if e > held.1 {
                held = (to, e);
            }
        }
        let p = path(&now);
        for k in (1..=5).rev() {
            let c = BRIGHT[(k + 1) % 7];
            let q = moved(&p, [0.0, 0.0], 1.0, 0.0);
            let grown: Path = q
                .iter()
                .map(|q| mix(m, *q, 1.0 + (0.11 + 0.05 * hit) * k as f64))
                .collect();
            s.line(&grown, 10.0, blend(c, BLUE, 0.12 * k as f64));
        }
        s.line(&p, 19.0, ink);
        if held.1 > 0.05 {
            grip(s, held.0, held.1);
        }
    } else {
        // Strings, played by the tune.
        let born = t - play;
        for i in 0..7 {
            let y = -330.0 + 90.0 * i as f64;
            let c = [YELLOW, PINK, GREEN, PAPER, ORANGE, CYAN, rgb(0xc9a7ff)][i];
            let mut high = 0.0;
            let mut place = 0.5;
            for k in 0..16 {
                if (k * 5 + 2) % 7 != i {
                    continue;
                }
                let age = born - k as f64 * score::STEP;
                if age > 0.0 {
                    high += 125.0 * (-age * 3.2).exp() * (age * (58.0 + 9.0 * i as f64)).sin();
                    place = 0.25 + 0.5 * dice(k as u64 + 40);
                }
            }
            let come = out(span(born, 0.03 * i as f64, 0.35));
            let gone = into(span(t, LINKS - 0.4 + 0.02 * i as f64, 0.26));
            let p: Path = (0..=90)
                .map(|k| {
                    let x = f64::from(k) / 90.0;
                    // Highest where it was plucked.
                    let up = if x < place {
                        x / place
                    } else {
                        (1.0 - x) / (1.0 - place)
                    };
                    let up = lerp(up, (x * TAU / 2.0).sin(), 0.6);
                    let ripple = 0.25 * (x * TAU * 3.0).sin();
                    [
                        lerp(-RIGHT - 60.0, RIGHT + 60.0, x),
                        y + high * (up + ripple * up),
                    ]
                })
                .collect();
            s.line(
                &part(&p, gone, come),
                13.0 + 7.0 * (high.abs() / 90.0).min(1.0),
                c,
            );
        }
    }
    let low = [0.0, DOWN - 74.0];
    for (w, from, to) in [
        ("Grab it.", HAND, bend),
        ("Bend it.", bend, play),
        ("Play with it.", play, LINKS - 0.1),
    ] {
        if (from..to).contains(&t) {
            title(s, w, low, 165.0, PAPER, pop_and_go(t, from + 0.03, to));
        }
    }
}

// --- 7. Things that belong together ---

const NODES: [(&str, &str, P); 5] = [
    ("💡", "Idea", [0.0, -70.0]),
    ("🌍", "Trip", [-600.0, -290.0]),
    ("📅", "Dates", [-560.0, 190.0]),
    ("💰", "Budget", [610.0, -260.0]),
    ("📸", "Photos", [590.0, 200.0]),
];

fn node_box(i: usize, at: P) -> [f64; 4] {
    let (w, h) = if i == 0 {
        (150.0, 150.0)
    } else {
        (190.0, 82.0)
    };
    [at[0] - w, at[1] - h, at[0] + w, at[1] + h]
}

/// Where everything is, and how much of it is there.
fn nodes(t: f64) -> [(P, f64); 5] {
    let mut all = [([0.0; 2], 0.0); 5];
    for (i, n) in NODES.iter().enumerate() {
        let mut at = n.2;
        if i == 0 {
            // Taken around, and everything holds on.
            let x = span(t, LINKS + BAR + 0.1, 1.6);
            let a = soft(x) * TAU;
            at = [at[0] + 210.0 * a.sin(), at[1] + 95.0 * (a * 2.0).sin()];
        }
        all[i] = (at, spring(t - (LINKS + i as f64 * BEAT), 15.0, 8.0));
    }
    all
}

fn links(t: f64) -> Vec<Path> {
    let all = nodes(t);
    (1..5)
        .map(|i| {
            let (a, b) = (all[0].0, all[i].0);
            let ends = shapes::ends((a, Some(node_box(0, a))), (b, Some(node_box(i, b))), 16.0);
            let p = shapes::arrow(ends[0], ends[1], 9.0, 2.4);
            p.iter().map(|p| p.map(f64::from)).collect()
        })
        .collect()
}

fn round_box(b: [f64; 4], r: f64) -> Path {
    let mut p = Path::new();
    for (x, y, a) in [
        (b[2] - r, b[1] + r, -0.25),
        (b[2] - r, b[3] - r, 0.0),
        (b[0] + r, b[3] - r, 0.25),
        (b[0] + r, b[1] + r, 0.5),
    ] {
        p.extend((0..=10).map(|i| {
            let (s, c) = (TAU * (a + 0.25 * f64::from(i) / 10.0)).sin_cos();
            [x + r * c, y + r * s]
        }));
    }
    p.push(p[0]);
    p
}

const NODE_COLORS: [Color; 5] = [ORANGE, BLUE, PINK, GREEN, VIOLET];

fn links_scene(s: &mut Stage, t: f64) {
    s.back = BLUE;
    let come = out(span(t, LINKS - 0.05, 0.5));
    s.dot([0.0, DOWN + 200.0], 2500.0 * come, PAPER);
    let x = span(t, LINKS, 2.0 * BAR);
    s.cam.zoom = 1.06 - 0.06 * soft(x);
    let c = blend(PAPER, INK, 0.12 * come);
    for i in -20..=20 {
        let v = f64::from(i) * 60.0;
        s.line(&[[v, -DOWN - 60.0], [v, DOWN + 60.0]], 1.6, c);
        s.line(&[[-RIGHT - 60.0, v], [RIGHT + 60.0, v]], 1.6, c);
    }
    let all = nodes(t);
    for (i, p) in links(t).into_iter().enumerate() {
        let u = span(t, LINKS + (i as f64 + 1.0) * BEAT - 0.14, 0.3);
        if u > 0.0 {
            s.line(&part(&p[..2], 0.0, out(u)), 9.0, INK);
            if u > 0.8 {
                s.line(&[p[2], p[1], p[4]], 9.0, INK);
            }
        }
    }
    for (i, (at, e)) in all.into_iter().enumerate() {
        node(s, i, at, e, INK, PAPER, t);
    }
    if span(t, LINKS + BAR + 0.1, 1.6) > 0.0 && t < LAYERS - 0.25 {
        let p = [all[0].0[0] + 112.0, all[0].0[1] + 112.0];
        s.dot(p, 21.0, PAPER);
        s.dot(p, 15.0, BLUE);
    }
    let words = text("Everything stays connected.", 0.02);
    let leave = 1.0 - span(t, LAYERS - 0.3, 0.25);
    s.hand(
        &words,
        [0.0, DOWN - 86.0],
        108.0,
        0.1,
        alpha(INK, leave),
        span(t, LINKS + 0.4, 1.5),
    );
}

fn node(s: &mut Stage, i: usize, at: P, e: f64, ink: Color, back: Color, t: f64) {
    let c = NODE_COLORS[i];
    let b = node_box(i, at);
    let big = |p: P| [at[0] + (p[0] - at[0]) * e, at[1] + (p[1] - at[1]) * e];
    if e <= 0.01 {
        return;
    }
    let line: Path = if i == 0 {
        circle(at, 150.0)
    } else {
        round_box(b, 34.0)
    };
    let line: Path = line.into_iter().map(big).collect();
    if i == 0 {
        s.dot(at, 150.0 * e, blend(c, back, 0.78));
    } else {
        s.panel(at, [380.0 * e, 164.0 * e], 34.0 * e, blend(c, back, 0.84));
    }
    s.line(&line, 11.0, c);
    let (emoji, name, _) = NODES[i];
    let (pic, word) = if i == 0 {
        ([0.0, -34.0], [0.0, 84.0])
    } else {
        ([-116.0, 0.0], [48.0, 21.0])
    };
    let size = if i == 0 { 128.0 } else { 92.0 };
    let swing = 0.12 * (t * 5.0 + i as f64).sin();
    s.picture(
        emoji,
        big([at[0] + pic[0], at[1] + pic[1]]),
        [size * e; 2],
        swing,
        [1.0; 4],
    );
    s.write(
        &text(name, 0.02),
        big([at[0] + word[0], at[1] + word[1]]),
        58.0 * e,
        0.11,
        |_| ink,
        |_| Put::default(),
    );
}

// --- 8. Layers ---

/// Places in space to the screen: turned, tilted, and smaller far away.
struct Space {
    spin: f64,
    tilt: f64,
    away: f64,
    up: f64,
}

impl Space {
    fn px(&self, p: P, z: f64) -> (P, f64) {
        let q = turn(p, self.spin);
        let (s, c) = self.tilt.sin_cos();
        let y = q[1] * c - z * s;
        let depth = q[1] * s + z * c;
        let w = 1.0 + (self.away - depth) / 2300.0;
        ([q[0] / w + RIGHT, (y + self.up) / w + DOWN], w)
    }
}

fn layers_scene(s: &mut Stage, t: f64) {
    let night = soft(span(t, LAYERS + BAR, 0.45));
    let back = blend(PAPER, NIGHT, night);
    let ink = blend(INK, PAPER, night);
    s.back = back;
    let open = spring(t - LAYERS, 7.0, 4.0) * (1.0 - both(span(t, SEARCH - 0.55, 0.5)));
    let hit = thump(t);
    let space = Space {
        spin: -0.55 * open - 0.16 * (t - LAYERS) * open,
        tilt: 0.98 * open,
        away: 330.0 * open,
        up: -46.0 * open,
    };
    let at = nodes(LINKS + 2.0 * BAR);
    let apart = (190.0 + 26.0 * hit) * open;
    let flat = Cam::default();
    let line = |s: &mut Stage, p: &[P], z: f64, width: f64, c: Color| {
        s.cam = flat;
        let q: Vec<(P, f64)> = p.iter().map(|p| space.px(*p, z)).collect();
        for w in q.windows(2) {
            let r = [w[0].1, w[1].1].map(|d| width / d);
            // The stage puts its middle back by itself.
            let a = [w[0].0[0] - RIGHT, w[0].0[1] - DOWN];
            let b = [w[1].0[0] - RIGHT, w[1].0[1] - DOWN];
            s.taper(&[a, b], r[0], r[1], c);
        }
    };
    let sheet = |s: &mut Stage, m: P, size: P, z: f64, round: f64, c: Color, name: Option<&str>| {
        let q = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let q = q.map(|q| space.px([m[0] + q[0] * size[0], m[1] + q[1] * size[1]], z));
        s.sheet(q, size, round, c, name);
    };
    for k in 0..4 {
        let z = (f64::from(k) - 1.5) * apart;
        // A sheet of glass with a shadow on what is below.
        if open > 0.01 {
            let size = [1660.0, 860.0];
            let m = [0.0, -40.0];
            for j in (1..=5).rev() {
                let more = 16.0 * f64::from(j);
                let c = alpha(blend(INK, NIGHT, night), 0.028 * open);
                sheet(
                    s,
                    [m[0], m[1] + 14.0],
                    [size[0] + more, size[1] + more],
                    z - apart * 0.10,
                    60.0,
                    c,
                    None,
                );
            }
            let glass = blend(blend(PAPER, [1.0; 4], 0.8), rgb(0x232838), night);
            sheet(
                s,
                m,
                size,
                z,
                44.0,
                alpha(glass, if k == 0 { 0.97 } else { 0.40 } * open),
                None,
            );
            let edge: Path = round_box(
                [m[0] - 830.0, m[1] - 430.0, m[0] + 830.0, m[1] + 430.0],
                44.0,
            );
            line(
                s,
                &edge,
                z,
                4.0,
                alpha(BRIGHT[[6, 1, 0, 2][k as usize]], open),
            );
        }
        match k {
            0 => {
                let c = blend(back, ink, 0.13);
                for i in -13..=13 {
                    let v = f64::from(i) * 60.0;
                    line(s, &[[v, -470.0], [v, 390.0]], z, 1.8, c);
                }
                for i in -7..=6 {
                    let v = f64::from(i) * 60.0;
                    line(s, &[[-830.0, v], [830.0, v]], z, 1.8, c);
                }
            }
            1 => {
                // The marker.
                for (i, n) in NODES.iter().enumerate().skip(1) {
                    let u = out(span(t, LAYERS + 0.3 + 0.12 * i as f64, 0.35));
                    let w = 125.0;
                    let p = [
                        [n.2[0] - w, n.2[1] + 104.0],
                        [n.2[0] - w + 2.0 * w * u, n.2[1] + 98.0],
                    ];
                    if u > 0.0 {
                        line(s, &p, z, 34.0, alpha(BRIGHT[[1, 3, 1, 6, 1][i]], 0.85));
                    }
                }
            }
            2 => {
                for p in links(LINKS + 2.0 * BAR) {
                    line(s, &p, z, 10.0, ink);
                }
                for (i, (m, _)) in at.iter().enumerate() {
                    let c = NODE_COLORS[i];
                    let p = if i == 0 {
                        circle(*m, 150.0)
                    } else {
                        round_box(node_box(i, *m), 34.0)
                    };
                    line(s, &p, z, 12.0, c);
                }
            }
            _ => {
                for (i, (m, _)) in at.iter().enumerate() {
                    let (emoji, name, _) = NODES[i];
                    let (pic, word) = if i == 0 {
                        ([0.0, -34.0], [0.0, 84.0])
                    } else {
                        ([-116.0, 0.0], [48.0, 21.0])
                    };
                    let size = if i == 0 { 128.0 } else { 92.0 };
                    sheet(
                        s,
                        [m[0] + pic[0], m[1] + pic[1]],
                        [size; 2],
                        z,
                        0.0,
                        [1.0; 4],
                        Some(emoji),
                    );
                    let w = text(name, 0.02);
                    let left = m[0] + word[0] - w.wide * 29.0;
                    for (_, p) in &w.lines {
                        let q: Path = p
                            .iter()
                            .map(|q| [left + q[0] * 58.0, m[1] + word[1] + q[1] * 58.0])
                            .collect();
                        line(s, &q, z, 6.4, ink);
                    }
                }
            }
        }
    }
    s.cam = Cam::default();
    let low = [0.0, DOWN - 52.0];
    let (mid, end) = (LAYERS + BAR, SEARCH - 0.4);
    if t < mid {
        title(
            s,
            "In layers.",
            low,
            150.0,
            ink,
            pop_and_go(t, LAYERS + 0.1, mid),
        );
    } else {
        title(s, "Day or night.", low, 150.0, ink, pop_and_go(t, mid, end));
    }
}

// --- 9. The search ---

const FINDS: [(&str, P, Color); 5] = [
    ("Garden plan", [1250.0, 150.0], GREEN),
    ("Ideas for the garden 🌱", [2750.0, -900.0], BLUE),
    ("Call the gardener", [3400.0, 500.0], PINK),
    ("Shopping: soil, boards", [1000.0, -900.0], ORANGE),
    ("Paint the fence", [1000.0, 780.0], VIOLET),
];

fn search_scene(s: &mut Stage, t: f64) {
    let day = out(span(t, SEARCH, 0.4));
    s.back = NIGHT;
    s.dot([0.0; 2], 2300.0 * day, PAPER);
    if day > 0.985 {
        s.back = PAPER;
        s.all.clear();
    }
    let flights: Vec<f64> = (0..3).map(|i| SEARCH + BAR + i as f64 * BEAT).collect();
    // From find to find.
    let beside = |i: usize| ([FINDS[i].1[0] - 425.0, FINDS[i].1[1] - 30.0], 1.0);
    let stops: [(P, f64); 4] = [([1130.0, 40.0], 0.36), beside(0), beside(1), beside(2)];
    let mut at = stops[0].0;
    let mut zoom: f64 = stops[0].1;
    for (i, from) in flights.iter().enumerate() {
        let x = both(span(t, from - 0.18, 0.36));
        at = mix(at, stops[i + 1].0, x);
        zoom = lerp(zoom.ln(), stops[i + 1].1.ln(), x).exp();
        // Higher up on its way.
        if i > 0 {
            zoom *= 1.0 - 0.55 * (x * TAU / 2.0).sin();
        }
    }
    let end = into(span(t, GATHER - 0.35, 0.35));
    s.cam = Cam {
        at,
        zoom: zoom * (1.0 - 0.5 * end),
        angle: 0.0,
        shake: shaken(t, 4.0),
    };
    let shown = out(span(t, SEARCH + 0.12, 0.35));
    let dots = blend(PAPER, INK, 0.17 * shown);
    let step = if s.cam.zoom < 0.5 { 180.0 } else { 90.0 };
    let there = if day > 0.6 { FINDS.len() } else { 0 };
    if there > 0 {
        grid(s, step, dots, |_| 3.4 / s_zoom(zoom));
    }
    for (i, (w, m, c)) in FINDS.into_iter().enumerate().take(there) {
        let t0 = SEARCH + 0.12 + 0.05 * i as f64;
        let words = text(w, 0.02);
        let size = 88.0;
        let wide = words.wide * size;
        if i < 3 {
            let from = flights[i];
            let g = over(span(t, from, 0.22));
            if g > 0.0 {
                let room = 44.0 + 60.0 * (1.0 - g);
                let glow = blend(PAPER, rgb(0xffbe14), 0.34 * g);
                s.panel(
                    [m[0], m[1] - 30.0],
                    [wide + 2.0 * room, 96.0 + 2.0 * room],
                    4.0,
                    glow,
                );
                let b = [
                    m[0] - wide / 2.0 - room,
                    m[1] - 78.0 - room,
                    m[0] + wide / 2.0 + room,
                    m[1] + 18.0 + room,
                ];
                s.line(&round_box(b, 6.0), 9.0, blend(PAPER, rgb(0xfaaa00), g));
            }
        }
        s.write(&words, m, size, 0.105, |_| INK, pop(t, t0, 0.008));
        s.line(
            &through(
                &[
                    [m[0] - wide / 2.0, m[1] + 116.0],
                    [m[0], m[1] + 126.0],
                    [m[0] + wide / 2.0, m[1] + 112.0],
                ],
                false,
            ),
            12.0,
            blend(PAPER, c, shown),
        );
    }
    // What the app really shows, letter by letter.
    s.cam = Cam::default();
    s.cam.shake = shaken(t, 2.0);
    let n = score::keys().iter().filter(|k| **k <= t).count();
    let come = over(span(t, SEARCH - 0.02, 0.4));
    let k = 0.92;
    let (w, h) = (904.0 * k, 720.0 * k);
    let typed = score::keys()
        .iter()
        .map(|k| (-(t - k).max(0.0) * 26.0).exp() * f64::from(u8::from(t >= *k)))
        .sum::<f64>();
    let m = [
        -RIGHT + w / 2.0 - 4.0 - 980.0 * (1.0 - come) - 1100.0 * end,
        -DOWN + h / 2.0 + 20.0,
    ];
    s.picture(
        &format!("search{n}"),
        m,
        [w * (1.0 + 0.012 * typed), h * (1.0 + 0.012 * typed)],
        0.0,
        [1.0; 4],
    );
    let right = [420.0, DOWN - 80.0];
    let mid = SEARCH + BAR;
    if t < mid {
        title(
            s,
            "Find anything.",
            right,
            128.0,
            INK,
            pop_and_go(t, SEARCH + 0.1, mid),
        );
    } else {
        title(
            s,
            "Even with typos.",
            right,
            118.0,
            INK,
            pop_and_go(t, mid, GATHER - 0.15),
        );
    }
}

fn s_zoom(z: f64) -> f64 {
    z.clamp(0.4, 1.0)
}

// --- 10 and 11. A hundred thousand ---

const MANY: usize = 100_000;

#[derive(Clone, Copy)]
struct Mote {
    p: [f64; 3],
}

/// Where each of them is in every figure.
fn figures() -> &'static [Vec<Mote>; 4] {
    static ALL: OnceLock<[Vec<Mote>; 4]> = OnceLock::new();
    ALL.get_or_init(|| {
        let golden = TAU * 0.381_966;
        let ball = (0..MANY).map(|i| {
            let x = (i as f64 + 0.5) / MANY as f64;
            let y = 1.0 - 2.0 * x;
            let r = (1.0 - y * y).sqrt();
            let (s, c) = (golden * i as f64).sin_cos();
            let k = 430.0 * (0.93 + 0.14 * dice(i as u64).powi(3));
            Mote {
                p: [r * c * k, y * k, r * s * k],
            }
        });
        let sea = (0..MANY).map(|i| {
            let (x, z) = (
                (i % 400) as f64 / 399.0 - 0.5,
                (i / 400) as f64 / 249.0 - 0.5,
            );
            Mote {
                p: [x * 3600.0, 0.0, z * 3000.0],
            }
        });
        let galaxy = (0..MANY).map(|i| {
            let x = dice(i as u64 + 7).powf(0.62);
            let arm = (i % 5) as f64 / 5.0 * TAU;
            let a = arm + x * 7.4 + 0.42 * dice2(i as u64 + 99) * (1.2 - x);
            let r = 40.0 + 900.0 * x;
            let y = 90.0 * dice2(i as u64 + 31) * (1.0 - x).powi(2);
            Mote {
                p: [r * a.cos(), y, r * a.sin()],
            }
        });
        let line = wave([0.0, 0.0], 830.0);
        let line = even(&line, 2000);
        let icon = (0..MANY).map(|i| {
            let seed = i as u64;
            // A sixth of them is the ring.
            if i % 6 == 0 {
                let a = TAU * dice(seed + 5);
                let r = 205.0 + 17.0 * dice2(seed + 6);
                let e = line[1999];
                return Mote {
                    p: [
                        e[0] + r * a.cos(),
                        e[1] + r * a.sin(),
                        24.0 * dice2(seed + 8),
                    ],
                };
            }
            let at = line[(dice(seed) * 1999.0) as usize];
            let (s, c) = (TAU * dice(seed + 1)).sin_cos();
            let r = 88.0 * dice(seed + 2).sqrt();
            Mote {
                p: [at[0] + r * c, at[1] + r * s, 88.0 * dice2(seed + 3)],
            }
        });
        [
            ball.collect(),
            sea.collect(),
            galaxy.collect(),
            icon.collect(),
        ]
    })
}

/// Blue, violet, pink, orange, yellow and back.
fn rainbow(x: f64) -> Color {
    const ALL: [Color; 8] = [BLUE, VIOLET, PINK, ORANGE, YELLOW, ORANGE, PINK, VIOLET];
    let x = x.rem_euclid(1.0) * 8.0;
    let i = x as usize % 8;
    blend(ALL[i], ALL[(i + 1) % 8], soft(x.fract()))
}

struct Flight {
    from: usize,
    to: usize,
    begin: f64,
    long: f64,
}

fn swarm(s: &mut Stage, t: f64) {
    let all = figures();
    let gather = t < SWARM;
    let flights = [
        Flight {
            from: 0,
            to: 1,
            begin: SWARM,
            long: 0.8,
        },
        Flight {
            from: 1,
            to: 2,
            begin: SWARM + BAR - 0.25,
            long: 0.8,
        },
        Flight {
            from: 2,
            to: 3,
            begin: SWARM + 2.0 * BAR - 0.25,
            long: 0.8,
        },
        Flight {
            from: 3,
            to: 0,
            begin: SWARM + 3.0 * BAR - 0.2,
            long: 0.7,
        },
    ];
    let hit = thump(t);
    let now = t - SWARM;
    let fall = into(span(t, OUTRO - 0.4, 0.4));
    // Every figure turns in its own way.
    let turned = |k: usize, p: [f64; 3], i: usize| -> [f64; 3] {
        let yaw = |p: [f64; 3], a: f64| {
            let q = turn([p[0], p[2]], a);
            [q[0], p[1], q[1]]
        };
        let pitch = |p: [f64; 3], a: f64| {
            let q = turn([p[1], p[2]], a);
            [p[0], q[0], q[1]]
        };
        match k {
            0 => {
                let big = 1.0 + 0.12 * hit + 0.05 * ((i % 97) as f64 * 0.4 + t * 9.0).sin();
                let p = p.map(|v| v * big);
                pitch(yaw(p, t * 0.9), 0.35)
            }
            1 => {
                // Rings run out from the middle on every beat.
                let r = p[0].hypot(p[2]);
                let since = (t / BEAT).fract();
                let up = -150.0 * (-((r - since * 1900.0) / 210.0).powi(2)).exp() * (1.0 - since)
                    + 58.0 * (p[0] * 0.006 + t * 3.0).sin() * (p[2] * 0.005 - t * 2.0).cos();
                pitch(yaw([p[0], up + 190.0, p[2]], now * 0.22), 0.36)
            }
            2 => pitch(yaw(p, -now * 1.1), 0.92),
            _ => {
                let p = yaw(p, 0.55 * ((t - SWARM - 2.0 * BAR) * 1.6).sin() * 0.7);
                p.map(|v| v * (1.0 + 0.06 * hit))
            }
        }
    };
    let place = |i: usize, t2: f64| -> [f64; 3] {
        let id = i as u64;
        if gather {
            // From everywhere into a ball.
            let from = GATHER + 2.9 * dice(id + 11);
            let x = out(span(t, from, 0.75));
            let b = turned(0, all[0][i].p, i);
            let (s, c) = (TAU * dice(id + 12)).sin_cos();
            let far = 1900.0 + 900.0 * dice(id + 13);
            let a = [c * far, s * far * 0.7, 900.0 * dice2(id + 14)];
            let swirl = (1.0 - x) * 2.2;
            let a = turn([a[0], a[1]], swirl);
            let a = [a[0], a[1], 0.0];
            let in_ = into(span(t, SWARM - 0.72, 0.5));
            return [0, 1, 2].map(|k| lerp(a[k], b[k], x) * (1.0 - in_));
        }
        let mut at = [0.0; 3];
        for (n, f) in flights.iter().enumerate() {
            if t2 < f.begin && n > 0 {
                break;
            }
            let wait = 0.35 * dice(id + 21 * (n as u64 + 1));
            let x = both(span(t2, f.begin + wait * 0.6, f.long - 0.2));
            let a = if n == 0 {
                [0.0; 3]
            } else {
                turned(f.from, all[f.from][i].p, i)
            };
            let b = turned(f.to, all[f.to][i].p, i);
            // Not straight: a swing that is different for everyone.
            let swing = (x * TAU / 2.0).sin() * 260.0;
            let d = [dice2(id + 51), dice2(id + 52), dice2(id + 53)];
            at = [0, 1, 2].map(|k| lerp(a[k], b[k], x) + d[k] * swing);
        }
        at.map(|v| v * (1.0 - fall))
    };
    let (cx, cy) = (RIGHT + s.cam.shake[0], DOWN + s.cam.shake[1]);
    let seen = |p: [f64; 3]| {
        let w = 1.0 + (p[2] + 500.0) / 1500.0;
        (w > 0.15).then(|| ([p[0] / w + cx, p[1] / w + cy], w))
    };
    let threads = 10;
    let share = MANY.div_ceil(threads);
    let made: Vec<Vec<One>> = std::thread::scope(|scope| {
        let work: Vec<_> = (0..threads)
            .map(|k| {
                let (place, seen) = (&place, &seen);
                scope.spawn(move || {
                    let mut out = Vec::with_capacity(share);
                    for i in k * share..((k + 1) * share).min(MANY) {
                        if gather && t < GATHER + 2.9 * dice(i as u64 + 11) {
                            continue;
                        }
                        let (a, b) = (place(i, t), place(i, t - 0.03));
                        let (Some((p, w)), Some((q, _))) = (seen(a), seen(b)) else {
                            continue;
                        };
                        if p[0] < -40.0
                            || p[0] > f64::from(W) + 40.0
                            || p[1] < -40.0
                            || p[1] > f64::from(H) + 40.0
                        {
                            continue;
                        }
                        // At least a short stroke.
                        let mut d = [q[0] - p[0], q[1] - p[1]];
                        let l = d[0].hypot(d[1]);
                        let least = 7.0 / w;
                        if l < least {
                            let (s, c) = (TAU * dice(i as u64 + 77)).sin_cos();
                            d = [c * least, s * least];
                        } else if l > 90.0 {
                            d = d.map(|v| v / l * 90.0);
                        }
                        // Colors run through the whole figure.
                        let hue =
                            a[0] / 1500.0 - a[1] / 1300.0 + t * 0.16 + 0.05 * dice2(i as u64 + 3);
                        let c = rainbow(hue);
                        let c = blend(c, PAPER, if i % 23 == 0 { 0.6 } else { 0.0 });
                        let light = (1.30 / w).clamp(0.18, 1.0);
                        let c = blend(NIGHT, c, light);
                        let r = (1.55 / w).clamp(0.45, 2.6);
                        out.push(One {
                            p: [
                                [p[0] as f32, p[1] as f32],
                                [(p[0] + d[0]) as f32, (p[1] + d[1]) as f32],
                                [0.0; 2],
                                [0.0; 2],
                            ],
                            w: [1.0; 4],
                            data: [r as f32, r as f32 * 0.3, 0.0, 0.0],
                            color: [c[0] as f32, c[1] as f32, c[2] as f32, 0.9],
                            uv: [0.0; 4],
                        });
                    }
                    out
                })
            })
            .collect();
        work.into_iter().map(|w| w.join().expect("motes")).collect()
    });
    made.into_iter().for_each(|m| s.all.extend(m));
}

fn swarm_scene(s: &mut Stage, t: f64) {
    s.back = NIGHT;
    let hit = thump(t);
    if t < SWARM {
        // Night falls out of the last find.
        let x = out(span(t, GATHER - 0.05, 0.45));
        s.back = PAPER;
        s.dot([0.0; 2], 2300.0 * x, NIGHT);
        if x > 0.98 {
            s.back = NIGHT;
            s.all.clear();
        }
    }
    let age = t - SWARM;
    s.cam.shake = shaken(t, if age > 0.0 { 9.0 } else { 3.0 });
    s.glow(
        [0.0; 2],
        520.0 + 200.0 * hit,
        alpha(VIOLET, 0.05 + 0.07 * hit),
    );
    s.glow([-420.0, 160.0], 420.0, alpha(BLUE, 0.05));
    s.glow([430.0, -170.0], 420.0, alpha(PINK, 0.025));
    let shake = s.cam.shake;
    swarm(s, t);
    s.cam = Cam::default();
    s.cam.shake = shake;
    if t < SWARM {
        let small = span(t, SWARM - 0.34, 0.15);
        s.glow([0.0; 2], 120.0, alpha(PAPER, 0.8 * small));
        s.dot([0.0; 2], 15.0 * small, PAPER);
        // They are counted.
        // The same number while the shutter is open.
        let x = span((t * 60.0 + 1e-6).floor() / 60.0, GATHER + 0.2, 3.1);
        if t < SWARM - 0.55 {
            let n = (100_000.0 * x.powf(1.6)).round() as u64;
            let words = if n >= 1000 {
                format!("{},{:03}", n / 1000, n % 1000)
            } else {
                n.to_string()
            };
            let come = out(span(t, GATHER + 0.15, 0.3));
            let c = blend(NIGHT, PAPER, come);
            s.write(
                &text(&words, 0.02),
                [0.0, DOWN - 96.0],
                170.0 * (1.0 + 0.05 * hit),
                BOLD,
                |_| c,
                |_| Put::default(),
            );
        }
        return;
    }
    let x = out(span(age, 0.0, 0.7));
    if x < 1.0 {
        s.line(
            &circle([0.0; 2], 1500.0 * x),
            90.0 * (1.0 - x),
            alpha(PAPER, 0.8 * (1.0 - x)),
        );
    }
    let low = [0.0, DOWN - 84.0];
    let bars = |n: f64| SWARM + n * BAR;
    for (w, from, to) in [
        ("100,000 strokes.", 0.12, 1.0),
        ("Still fluid.", 1.0, 2.0),
        ("Always sharp.", 2.0, 2.98),
    ] {
        let (from, to) = (bars(from), bars(to));
        if (from..to).contains(&t) {
            title(s, w, low, 160.0, PAPER, pop_and_go(t, from, to));
        }
    }
    // Everything it can do, on every half beat.
    let words = [
        "Draw.", "Write.", "Shape.", "Bend.", "Link.", "Layer.", "Find.", "Zoom.",
    ];
    let x = (t - bars(3.0)) / (BEAT / 2.0);
    if (0.0..8.0).contains(&x) && fall_of(t) < 0.9 {
        let k = x as usize;
        let e = over(span(x.fract(), 0.0, 0.45));
        let big = 330.0 * (1.35 - 0.35 * e) * (1.0 - fall_of(t));
        let c = BRIGHT[k % 7];
        let w = text(words[k], 0.04);
        for j in (1..=4).rev() {
            let d = 9.0 * f64::from(j);
            s.write(
                &w,
                [d, 112.0 + d],
                big,
                0.15,
                |_| blend(NIGHT, c, 0.75 - 0.14 * f64::from(j)),
                |_| Put::default(),
            );
        }
        s.write(&w, [0.0, 112.0], big, 0.15, |_| PAPER, |_| Put::default());
    }
}

fn fall_of(t: f64) -> f64 {
    into(span(t, OUTRO - 0.3, 0.3))
}

// --- 12. The name again ---

fn outro_scene(s: &mut Stage, t: f64) {
    let age = t - OUTRO;
    s.back = NIGHT;
    let x = out(span(age, 0.0, 0.5));
    s.dot([0.0; 2], 2300.0 * x, PAPER);
    if x > 0.985 {
        s.back = PAPER;
        s.all.clear();
    }
    s.cam.shake = shaken(t, 10.0 * (-age * 4.0).exp());
    for k in 0..90u64 {
        let e = out(span(age, 0.0, 0.7 + 0.5 * dice(k)));
        if e < 1.0 {
            let (sin, cos) = (TAU * dice(k + 300)).sin_cos();
            let r = 40.0 + 1200.0 * e * (0.35 + 0.65 * dice(k + 600));
            let p = |r: f64| [cos * r, sin * r];
            s.line(
                &[p(r), p(r + 110.0 * (1.0 - e))],
                14.0 * (1.0 - e),
                BRIGHT[k as usize % 7],
            );
        }
    }
    // The icon draws itself, then makes room for the name.
    let up = both(span(age, 1.0, 0.7));
    let m = [0.0, lerp(0.0, -160.0, up)];
    let size = lerp(1.0, 0.62, up);
    let tile = over(span(age, 0.05, 0.4)) * size;
    for j in (1..=8).rev() {
        let more = 9.0 * f64::from(j);
        s.panel(
            [m[0], m[1] + 20.0 * size],
            [460.0 * tile + more, 460.0 * tile + more],
            118.0 * tile + more / 2.0,
            alpha(INK, 0.016),
        );
    }
    s.panel(m, [460.0 * tile; 2], 112.0 * tile, [1.0; 4]);
    let u = soft(span(age, 0.28, 0.75));
    let line = wave([m[0] - 16.0 * size, m[1] + 14.0 * size], 268.0 * size);
    s.line(&part(&line, 0.0, u), 44.0 * size, INK);
    if u > 0.0 {
        let p = part(&line, 0.0, u);
        let end = p[p.len() - 1];
        let r = 53.0
            * size
            * over(span(age, 0.25, 0.3))
            * (1.0 + 0.10 * (-(age - 1.0).abs() * 7.0).exp());
        s.line(&circle(end, r), 10.0 * size, INK);
        // It breathes until the end.
        let beat = ((age - 2.0) / 1.0).fract();
        if age > 2.0 && age < 4.2 {
            s.line(
                &circle(end, r + 60.0 * out(beat)),
                6.0 * (1.0 - beat),
                alpha(BLUE, 1.0 - beat),
            );
        }
    }
    s.hand_in(
        &text(NAME, 0.05),
        [0.0, 255.0],
        230.0,
        0.14,
        |n| ON_PAPER[usize::from(n >= DENK)],
        span(age, 1.25, 0.9),
    );
    // The ink is in "think", too.
    let words = "Think in ink. Without edges.";
    let blue = |n| (2..5).contains(&n) || (9..12).contains(&n);
    s.hand_in(
        &text(words, 0.02),
        [0.0, 380.0],
        82.0,
        0.095,
        |n| {
            if blue(n) {
                BLUE
            } else {
                blend(PAPER, INK, 0.72)
            }
        },
        span(age, 2.1, 1.1),
    );
}

// --- All of it ---

pub fn moment<'a>(t: f64, atlas: &'a Atlas) -> Moment {
    let mut s = Stage::new(atlas);
    match t {
        ..BUILD => dot_scene(&mut s, t),
        BUILD..LOGO => build_scene(&mut s, t),
        LOGO..ZOOM => logo_scene(&mut s, t),
        ZOOM..SHAPES => zoom_scene(&mut s, t),
        SHAPES..HAND => shapes_scene(&mut s, t),
        HAND..LINKS => hand_scene(&mut s, t),
        LINKS..LAYERS => links_scene(&mut s, t),
        LAYERS..SEARCH => layers_scene(&mut s, t),
        SEARCH..GATHER => search_scene(&mut s, t),
        GATHER..OUTRO => swarm_scene(&mut s, t),
        _ => outro_scene(&mut s, t),
    }
    s.moment()
}

/// How many moments a picture needs: more, the faster things go.
pub fn moments(t: f64) -> usize {
    match t {
        ZOOM..SHAPES => 28,
        LOGO..ZOOM | HAND..LINKS | SEARCH..GATHER => 18,
        GATHER..OUTRO => 9,
        _ => 14,
    }
}

pub fn look(t: f64, back: [f32; 3], frame: u64) -> Look {
    let light = 0.3 * back[0] + 0.6 * back[1] + 0.1 * back[2];
    let hit = thump(t) as f32;
    let loud = matches!(t, LOGO..LINKS | SEARCH..GATHER | SWARM..OUTRO);
    let mut split = if loud { 0.0012 + 0.0055 * hit } else { 0.0008 };
    // Where the picture is torn open.
    for at in [LOGO, SWARM, OUTRO] {
        split += 0.030 * (-(t - at).abs() * 9.0).exp() as f32;
    }
    let open = ((t / 0.5).min(1.0) * ((END - t) / 0.35).clamp(0.0, 1.0)) as f32;
    let dark = f64::from(1.0 - light) * 0.30 + 0.05;
    let white = [LOGO, SWARM]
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
        warp: if loud { 0.012 * hit } else { 0.0 },
        pad: 0.0,
    }
}
