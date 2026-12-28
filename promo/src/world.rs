//! From the moment one is alone until the name comes back, everything is one single shot: one canvas with
//! four lights, a plan, and one camera. Where anything is depends on nothing but the time.

use crate::draw::*;
use crate::film::*;
use crate::gpu::{H, One, W};
use crate::score::*;
use crate::sketch::{self, Spot, sketch};
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// The colors of those who are here. Blue is only for the person.
pub const YOU: Color = BLUE;
const WHITE: Color = [1.0; 4];
/// Whoever thinks along, and two friends.
pub const TEAM: [(&str, Color); 3] = [("Claude Code", PINK), ("Mia", GREEN), ("Ben", ORANGE)];

/// Goes from place to place, and rests a little at each.
fn track(t: f64, all: &[(f64, P)]) -> P {
    let i = all.partition_point(|k| k.0 <= t);
    if i == 0 {
        return all[0].1;
    }
    if i == all.len() {
        return all[i - 1].1;
    }
    let (a, b) = (all[i - 1], all[i]);
    mix(a.1, b.1, soft(span(t, a.0, b.0 - a.0)))
}

/// Along a line, from here to there.
fn on_line(p: &[P], u: f64) -> P {
    let q = part(p, 0.0, u.max(1e-6));
    q.last().copied().unwrap_or(p[0])
}

fn sway(t: f64, id: f64) -> P {
    [
        13.0 * (t * 1.7 + id * 2.1).sin(),
        11.0 * (t * 2.3 + id * 1.3).cos(),
    ]
}

fn by(p: P, q: P) -> P {
    [p[0] + q[0], p[1] + q[1]]
}

/// Something is drawn: from, how long, and the way of the pen.
type Work<'a> = (f64, f64, &'a dyn Fn(f64) -> P);

/// Rests at places, and draws in between.
fn hand(t: f64, rests: &[(f64, P)], works: &[Work]) -> P {
    let mut keys = rests.to_vec();
    for (from, long, way) in works {
        if (*from..from + long).contains(&t) {
            return way(span(t, *from, *long));
        }
        keys.extend([(*from, way(0.0)), (from + long, way(1.0))]);
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    track(t, &keys)
}

// --- The camera ---

const FAR: f64 = 0.05;
const NEAR: f64 = 0.60;
/// How long it goes away in the end.
const AWAY: f64 = 2.4;
const MIDDLE: P = [0.0, 20.0];

fn eye(t: f64) -> (P, f64) {
    let keys: [(f64, P, f64); 23] = [
        (ALONE, [0.0, 0.0], 1.0),
        (ALONE + 1.8, [0.0, 70.0], 0.68),
        (CALL - 0.2, [0.0, 90.0], 0.62),
        (PRESS, [0.0, 0.0], 0.74),
        (PRESS + 0.5, [0.0, 0.0], 0.70),
        (TYPED, [0.0, 10.0], 0.76),
        (SENT, [0.0, 10.0], 0.80),
        (WORK - 0.15, [0.0, -30.0], 0.92),
        (WORK + 0.4, [-330.0, -270.0], 0.92),
        (DOODLES[1] + 0.3, [-60.0, -230.0], 0.90),
        (DOODLES[2] + 0.4, [240.0, -200.0], 0.86),
        (ASK - 0.2, [40.0, -20.0], 0.78),
        (AGREE, [60.0, 70.0], 0.76),
        (WAYS[0], [0.0, 215.0], 0.65),
        (WAYS[2] + 0.5, [0.0, 235.0], 0.63),
        (ORDERED, [0.0, 250.0], 0.62),
        (SORT - 0.25, [0.0, 230.0], 0.62),
        (SORT + 0.5, [0.0, 40.0], 0.64),
        (SHARE - 0.2, [0.0, 20.0], 0.625),
        (SHARE + 0.8, [0.0, -40.0], 0.565),
        (TALK, [0.0, -40.0], 0.565),
        (ALL - 0.6, [0.0, -20.0], 0.575),
        (ALL, MIDDLE, NEAR),
    ];
    let i = keys.partition_point(|k| k.0 <= t).clamp(1, keys.len() - 1);
    let (a, b) = (keys[i - 1], keys[i]);
    let x = span(t, a.0, b.0 - a.0);
    (mix(a.1, b.1, x), lerp(a.2.ln(), b.2.ln(), x).exp())
}

fn cam(t: f64) -> Cam {
    if t >= ALL {
        let x = soft(span(t, ALL, AWAY));
        return Cam {
            at: mix(MIDDLE, [0.0; 2], x),
            zoom: lerp(NEAR.ln(), FAR.ln(), x).exp(),
            ..Cam::default()
        };
    }
    // The mean of a while, so that it never stops at once.
    let n = 16;
    let long = 0.7 * soft(span(ALL - t, 0.0, 0.7)).max(1e-3);
    let mut sum = (P::default(), 0.0);
    for k in 0..n {
        let x = (f64::from(k) + 0.5) / f64::from(n) - 0.5;
        let (at, z) = eye(t + x * long);
        sum = ([sum.0[0] + at[0], sum.0[1] + at[1]], sum.1 + z.ln());
    }
    Cam {
        at: sum.0.map(|v| v / f64::from(n)),
        zoom: (sum.1 / f64::from(n)).exp(),
        ..Cam::default()
    }
}

// --- The plan ---

/// What the person has drawn, what was added, and the rain: as they lie there first.
const LOOSE: [Spot; 7] = {
    const fn s(x: f64, y: f64, angle: f64, size: f64) -> Spot {
        Spot {
            at: [x, y],
            angle,
            size,
        }
    }
    [
        s(-620.0, -190.0, -0.05, 1.0),
        s(0.0, -200.0, 0.04, 1.0),
        s(620.0, -200.0, -0.03, 1.0),
        s(-560.0, 465.0, 0.0, 0.92),
        s(0.0, 475.0, 0.0, 0.92),
        s(560.0, 465.0, 0.0, 0.92),
        s(-640.0, 190.0, 0.0, 0.80),
    ]
};
/// From one day to the next.
const DAY: f64 = 425.0;
const DAYS: [&str; 6] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
/// The arrow below everything.
const LINE: f64 = 235.0;

fn day(i: usize) -> f64 {
    (i as f64 - 2.5) * DAY
}

fn sorted(i: usize) -> Spot {
    let (x, y, size) = match i {
        // On the day when it rains one goes to the fish.
        6 => (day(3) + 8.0, -110.0, 0.55),
        3 => (day(3), 95.0, 0.88),
        _ => (day(i), 50.0, 0.98),
    };
    Spot {
        at: [x, y],
        angle: 0.0,
        size,
    }
}

/// When each goes to its day.
fn leaves(i: usize) -> f64 {
    SORT - 0.10 + 0.045 * if i == 6 { 3.5 } else { i as f64 }
}

fn spot(i: usize, t: f64) -> Spot {
    let e = spring(t - leaves(i), 15.0, 8.5);
    let mut s = LOOSE[i].toward(sorted(i), e);
    // Not straight, and nothing is drawn over the others.
    let x = span(t, leaves(i), 0.42);
    let hop = if i == 6 { 0.0 } else { 100.0 };
    s.at[1] -= hop * (x * TAU / 2.0).sin() * if i % 2 == 0 { 1.0 } else { -0.5 };
    let day = if i == 6 { 3 } else { i };
    if t > SORT + 0.5 && t < ALL {
        s.at[1] -= 12.0 * thump(t) * f64::from((day + ((t - SORT) / BEAT) as usize) % 2 == 0);
    }
    s
}

/// How much of it is drawn: the person's three, the three ways, the rain.
fn drawn(i: usize, t: f64) -> f64 {
    match i {
        0..=2 => soft(span(t, DOODLES[i], DOODLE)),
        3..=5 => soft(span(t, WAYS[i - 3], WAY)),
        _ => soft(span(t, ASK, 0.42)),
    }
}

const QUESTION: &str = "And if it rains?";
const QUESTION_AT: P = [60.0, 235.0];
const YES: P = [720.0, 150.0];
const NO: P = [720.0, 262.0];
const WAYS_NAMES: [&str; 3] = ["Aquarium", "Pastéis", "Fado"];
const ORDER_AT: P = [0.0, 850.0];

fn plan(s: &mut Stage, t: f64) {
    // In the end it is as small as everything else, and becomes strokes.
    let there = 1.0 - span(t, SMALL, 0.3);
    if there <= 0.0 {
        return;
    }
    let pink = alpha(PINK, there);
    // What it is about.
    let up = spring(t - SORT, 12.0, 7.0);
    let at = [0.0, lerp(-470.0, -330.0, up)];
    let words = text("A week in Lisbon", 0.03);
    s.write(
        &words,
        at,
        150.0,
        0.12,
        |_| alpha(INK, there),
        |n| {
            let e = over(span(t, WORK + 0.12 + 0.018 * n as f64, 0.24));
            Put {
                size: [e.max(0.0); 2],
                ..Put::default()
            }
        },
    );
    // Everything has its day.
    let u = out(span(t, SORT + 0.02, 0.5));
    if u > 0.0 {
        let (a, b) = (-1330.0, 1330.0);
        let end = lerp(a, b, u);
        for k in 0..6 {
            let e = over(span(t, SORT + 0.05 + 0.06 * k as f64, 0.25));
            s.line(
                &[[day(k), LINE - 20.0 * e], [day(k), LINE + 20.0 * e]],
                14.0 * e,
                pink,
            );
            s.write(
                &text(DAYS[k], 0.02),
                [day(k), LINE + 125.0],
                92.0 * e.max(0.0),
                0.115,
                |_| alpha(INK, there),
                |_| Put::default(),
            );
        }
        s.line(&[[a, LINE], [end, LINE]], 14.0, pink);
        s.line(
            &[
                [end - 40.0, LINE - 34.0],
                [end, LINE],
                [end - 40.0, LINE + 34.0],
            ],
            14.0,
            pink,
        );
    }
    for i in 0..7 {
        let u = drawn(i, t);
        if u <= 0.0 {
            continue;
        }
        let c = alpha(if i < 3 { YOU } else { PINK }, there);
        sketch(i).draw(s, spot(i, t), 14.0, c, u, i >= 3);
    }
    if t >= SORT + 0.3 {
        return;
    }
    // The question goes when it is answered by the plan.
    let gone = 1.0 - span(t, SORT - 0.05, 0.25);
    let c = alpha(PINK, gone);
    s.hand(
        &text(QUESTION, 0.02),
        QUESTION_AT,
        142.0,
        0.105,
        c,
        span(t, ASK + 0.3, 0.6),
    );
    for (k, name) in WAYS_NAMES.into_iter().enumerate() {
        let u = span(t, WAYS[k] + 0.25, 0.35);
        s.hand(
            &text(name, 0.02),
            [LOOSE[3 + k].at[0], 682.0],
            84.0,
            0.11,
            c,
            u,
        );
    }
    // Yes or no.
    let left = 1.0 - span(t, AGREE + 0.25, 0.2);
    for (at, yes) in [(YES, true), (NO, false)] {
        let e = over(span(t, ASK + 0.8 + 0.08 * f64::from(!yes), 0.25)) * left;
        if e <= 0.0 {
            continue;
        }
        let pressed = yes && t >= AGREE;
        let e = e * if yes {
            1.0 + 0.35 * (-(t - AGREE).abs() * 14.0).exp()
        } else {
            1.0
        };
        s.dot(by(at, [0.0, 6.0]), 53.0 * e, alpha(INK, 0.10));
        s.dot(at, 50.0 * e, if pressed { PINK } else { WHITE });
        let c = if pressed { WHITE } else { INK };
        let l = |p: &[P]| -> Path { p.iter().map(|p| by(at, p.map(|v| v * e))).collect() };
        if yes {
            s.line(&l(&[[-20.0, 2.0], [-5.0, 17.0], [22.0, -16.0]]), 9.0 * e, c);
        } else {
            s.line(&l(&[[-15.0, -15.0], [15.0, 15.0]]), 9.0 * e, c);
            s.line(&l(&[[15.0, -15.0], [-15.0, 15.0]]), 9.0 * e, c);
        }
    }
    order(s, t);
}

/// What the person writes on a card, and that is what is done.
fn order(s: &mut Stage, t: f64) {
    let away = into(span(t, DONE + 0.05, 0.3));
    let e = over(span(t, ORDERED - 0.4, 0.28)) * (1.0 - away);
    if e <= 0.01 {
        return;
    }
    let w = text(ORDER, 0.02);
    let at = mix(ORDER_AT, mate(0, t), away);
    let size = [1010.0 * e, 176.0 * e];
    for j in (1..=5).rev() {
        let more = 9.0 * f64::from(j);
        let c = alpha(INK, 0.02);
        s.panel(
            by(at, [0.0, 10.0]),
            size.map(|v| v + more),
            60.0 * e + more / 2.0,
            c,
        );
    }
    s.panel(at, size.map(|v| v + 12.0 * e), 66.0 * e, YOU);
    s.panel(at, size, 60.0 * e, WHITE);
    let n = (((t - ORDERED) / KEY).floor() + 1.0).clamp(0.0, w.letters.len() as f64) as usize;
    typed(s, &w, n, by(at, [0.0, 34.0 * e]), 108.0 * e, |_| INK, t);
}

/// The first `n` letters, and where the next one comes.
fn typed(s: &mut Stage, w: &Text, n: usize, at: P, size: f64, c: impl Fn(usize) -> Color, t: f64) {
    let hidden = [0.0; 4];
    s.write(
        w,
        at,
        size,
        0.105,
        |k| if k >= n { hidden } else { c(k) },
        |_| Put::default(),
    );
    if n < w.letters.len() || (t * 3.0).fract() < 0.6 {
        let left = at[0] - w.wide * size / 2.0;
        let x = match n {
            0 => left,
            n => left + (w.letters[n - 1][0] + w.letters[n - 1][1] / 2.0) * size + 0.11 * size,
        };
        s.line(
            &[[x, at[1] - 0.85 * size], [x, at[1] + 0.15 * size]],
            0.062 * size,
            YOU,
        );
    }
}

// --- The friends ---

/// The seats of the person and the friends.
const SEATS: [P; 3] = [[0.0, -690.0], [-1240.0, -640.0], [1240.0, -640.0]];
const ROUND: f64 = 158.0;

/// How loud somebody speaks.
fn loud(who: usize, t: f64) -> f64 {
    SPOKEN
        .into_iter()
        .filter(|(w, from, long)| *w == who && (*from..from + long).contains(&t))
        .map(|(_, from, long)| {
            let ends = (span(t, from, 0.05)) * (1.0 - span(t, from + long - 0.08, 0.08));
            ends * (0.35 + 0.65 * ((t - from) * 6.4 * TAU / 2.0).sin().abs())
        })
        .sum()
}

/// From one device straight to the other.
fn wires(s: &mut Stage, t: f64, there: f64) {
    for (k, c) in [(1usize, GREEN), (2, ORANGE)] {
        let u = out(span(t, JOIN[k] - 0.42, 0.42));
        if u <= 0.0 {
            continue;
        }
        let (a, b) = (SEATS[0], SEATS[k]);
        let m = by(mix(a, b, 0.5), [0.0, -70.0]);
        let p = through(&[a, m, b], false);
        s.line(
            &part(&p, 0.0, u),
            11.0,
            alpha(blend(PAPER, INK, 0.22), there),
        );
        if u < 1.0 {
            s.dot(on_line(&p, u), 24.0, YOU);
        }
        // What goes to and fro: strokes, letters, voices.
        let n = 5;
        for i in 0..n {
            let x = (t * 0.55 + f64::from(i) / f64::from(n)).fract();
            let on = span(t, JOIN[k] + 0.2, 0.4) * there * (x * TAU / 2.0).sin().powf(0.4);
            s.dot(on_line(&p, 1.0 - x), 15.0 * on, c);
            s.dot(on_line(&p, (x + 0.1).fract()), 15.0 * on, YOU);
        }
    }
}

fn seats(s: &mut Stage, t: f64) {
    if t < SHARE - 0.1 || t > ALL + 0.4 {
        return;
    }
    let there = 1.0 - span(t, ALL - 0.05, 0.28);
    wires(s, t, there);
    for who in 0..3 {
        let e = over(span(t, JOIN[who], 0.32)) * there;
        let level = loud(who, t);
        let c = [YOU, GREEN, ORANGE][who];
        let ring = ROUND * e * (1.14 + 0.20 * level);
        if level > 0.02 {
            s.dot(SEATS[who], ring + 16.0, alpha(c, 0.18));
            s.line(&circle(SEATS[who], ring), 12.0, alpha(c, 0.75));
        }
        // Whoever has just come is seen.
        let x = out(span(t, JOIN[who], 0.7));
        if x > 0.0 && x < 1.0 {
            s.line(
                &circle(SEATS[who], 460.0 * x),
                26.0 * (1.0 - x),
                alpha(c, 1.0 - x),
            );
        }
        sketch::face(s, who, SEATS[who], ROUND * e, c, level, t);
    }
}

/// What the three of them draw at the same time.
const DRAWS: [(f64, f64); 3] = [(TALK + 0.55, 0.85), (TALK + 0.05, 0.6), (TALK + 0.25, 0.8)];
const HEARTS: Spot = Spot {
    at: [743.0, -205.0],
    angle: 0.12,
    size: 0.85,
};
const WAVES: Spot = Spot {
    at: [-212.5, -195.0],
    angle: -0.04,
    size: 0.9,
};

fn liked() -> &'static Path {
    static ALL: OnceLock<Path> = OnceLock::new();
    ALL.get_or_init(|| {
        ring([day(5), 50.0], [215.0, 205.0], -1.9, TAU * 1.06)
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let x = i as f64 / 64.0;
                [p[0] + 20.0 * x, p[1] - 22.0 * x]
            })
            .collect()
    })
}

fn together(s: &mut Stage, t: f64) {
    let there = 1.0 - span(t, SMALL, 0.3);
    if t < TALK || there <= 0.0 {
        return;
    }
    let u = |k: usize| soft(span(t, DRAWS[k].0, DRAWS[k].1));
    s.line(&part(liked(), 0.0, u(0)), 15.0, alpha(YOU, there));
    sketch(sketch::HEART).draw(s, HEARTS, 16.0, alpha(GREEN, there), u(1), false);
    sketch(sketch::WAVE).draw(s, WAVES, 16.0, alpha(ORANGE, there), u(2), false);
}

// --- The lights ---

/// Where all of them are when the camera goes away.
const LAST: [P; 4] = [
    [1090.0, 430.0],
    [820.0, -420.0],
    [-1480.0, 330.0],
    [1390.0, 90.0],
];

/// "Denk it!" is here before it is pressed.
const BUTTON: P = [0.0, -40.0];
const ANSWER: P = [0.0, 190.0];

pub fn you(t: f64) -> P {
    if t >= ALL {
        return busy(t, 0);
    }
    let doodle = |i: usize| move |u: f64| LOOSE[i].on(sketch(i).tip(soft(u)));
    let (a, b, c) = (doodle(0), doodle(1), doodle(2));
    let ring = |u: f64| on_line(liked(), soft(u));
    let p = hand(
        t,
        &[
            (CALL - 0.3, [0.0, 0.0]),
            (CALL + 0.2, [420.0, 360.0]),
            (PRESS - 0.4, [420.0, 340.0]),
            (PRESS - 0.05, [300.0, 30.0]),
            (PRESS + 0.12, [300.0, 30.0]),
            (PRESS + 0.8, [760.0, 420.0]),
            (SENT, [800.0, 400.0]),
            (WORK - 0.4, [420.0, 330.0]),
            (WORK, LOOSE[0].on(sketch(0).tip(0.0))),
            (ASK - 0.3, [900.0, 40.0]),
            (AGREE - 0.55, [960.0, 60.0]),
            (AGREE - 0.08, by(YES, [6.0, 8.0])),
            (AGREE + 0.12, by(YES, [6.0, 8.0])),
            (WAYS[1], [1010.0, 330.0]),
            (ORDERED - 0.35, [700.0, 940.0]),
            (DONE, [690.0, 930.0]),
            (SORT, [900.0, 760.0]),
            (SORT + 0.8, [1060.0, 520.0]),
            (SHARE - 0.1, [1080.0, 500.0]),
            (SHARE + 0.8, [-1010.0, -390.0]),
            (DEVICES + 0.8, [-1030.0, -370.0]),
            (DRAWS[0].0 - 0.7, [-900.0, -330.0]),
            (ALL, LAST[0]),
        ],
        &[
            (DOODLES[0], DOODLE, &a),
            (DOODLES[1], DOODLE, &b),
            (DOODLES[2], DOODLE, &c),
            (DRAWS[0].0, DRAWS[0].1, &ring),
        ],
    );
    let calm = span(t, ALONE, 1.0) * (1.0 - span(t, CALL - 0.5, 0.4));
    by(p, sway(t, 0.0).map(|v| v * calm))
}

/// While the camera goes away they are everywhere.
fn busy(t: f64, id: usize) -> P {
    let from = LAST[id];
    let k = ((t - ALL) / BEAT).max(0.0);
    let place = |n: f64| -> P {
        if n < 0.5 {
            return cam(ALL).px(from).map(|v| v - 0.0);
        }
        let seed = id as u64 * 101 + n as u64 * 7;
        [
            W as f64 * (0.1 + 0.8 * dice(seed)),
            H as f64 * (0.12 + 0.72 * dice(seed + 3)),
        ]
    };
    let p = mix(place(k.floor()), place(k.floor() + 1.0), both(k.fract()));
    // Back from the screen to the canvas.
    let c = cam(t);
    [
        (p[0] - W as f64 / 2.0) / c.zoom + c.at[0],
        (p[1] - H as f64 / 2.0) / c.zoom + c.at[1],
    ]
}

pub fn mate(k: usize, t: f64) -> P {
    if t >= ALL {
        return busy(t, k + 1);
    }
    let p = match k {
        0 => {
            let planning = |u: f64| {
                [
                    lerp(-560.0, 560.0, u),
                    BUTTON[1] + 34.0 + 12.0 * (u * 60.0).sin(),
                ]
            };
            let rain = |u: f64| LOOSE[6].on(sketch(6).tip(soft(u)));
            let asks = |u: f64| [lerp(-500.0, 600.0, u), 275.0 + 12.0 * (u * 55.0).sin()];
            let way = |i: usize| move |u: f64| LOOSE[3 + i].on(sketch(3 + i).tip(soft(u)));
            let (a, b, c) = (way(0), way(1), way(2));
            let line = |u: f64| [lerp(-1330.0, 1330.0, out(u)), LINE];
            hand(
                t,
                &[
                    (PRESS, BUTTON),
                    (PRESS + 0.6, [-620.0, -200.0]),
                    (PLANNING.0 + PLANNING.1 + 0.3, [300.0, -340.0]),
                    (SENT + 0.3, [260.0, -330.0]),
                    (WORK - 0.1, [300.0, -320.0]),
                    (WORK + 0.8, [980.0, -420.0]),
                    (DOODLES[2] + 0.3, [1010.0, -330.0]),
                    (ASK - 0.45, [-240.0, 180.0]),
                    (AGREE, [420.0, 345.0]),
                    (WAYS[2] + WAY + 0.4, [960.0, 560.0]),
                    (DONE + 0.05, [900.0, 590.0]),
                    (SORT + 1.3, [820.0, -300.0]),
                    (SHARE + 1.0, [800.0, -400.0]),
                    (TALK, [790.0, -410.0]),
                    (ALL, LAST[1]),
                ],
                &[
                    (PLANNING.0, PLANNING.1, &planning),
                    (ASK, 0.42, &rain),
                    (ASK + 0.45, 0.5, &asks),
                    (WAYS[0], 0.249, &a),
                    (WAYS[1], 0.249, &b),
                    (WAYS[2], WAY, &c),
                    (SORT, 0.5, &line),
                ],
            )
        }
        1 => {
            let heart = |u: f64| HEARTS.on(sketch(sketch::HEART).tip(soft(u)));
            hand(
                t,
                &[
                    (JOIN[1], [-1180.0, -420.0]),
                    (JOIN[1] + 0.9, [-1500.0, 60.0]),
                    (DEVICES + 1.0, [-1520.0, 320.0]),
                    (ALL, LAST[2]),
                ],
                &[(DRAWS[1].0, DRAWS[1].1, &heart)],
            )
        }
        _ => {
            let wave = |u: f64| WAVES.on(sketch(sketch::WAVE).tip(soft(u)));
            hand(
                t,
                &[
                    (JOIN[2], [1180.0, -420.0]),
                    (JOIN[2] + 0.9, [1400.0, 80.0]),
                    (DEVICES + 1.2, [1390.0, -60.0]),
                    (ALL, LAST[3]),
                ],
                &[(DRAWS[2].0, DRAWS[2].1, &wave)],
            )
        }
    };
    by(p, sway(t, k as f64 + 1.0).map(|v| v * 0.4))
}

/// Since when somebody is there.
const COME: [f64; 3] = [PRESS + 0.35, JOIN[1] + 0.1, JOIN[2] + 0.1];

/// Always the same size, however near the camera is.
pub fn lamp(s: &mut Stage, p: P, c: Color, name: &str, on: f64, night: f64) {
    tagged(s, p, c, name, on, night, 1.0);
}

/// `side`: where its name is, 1 right and -1 left.
pub fn tagged(s: &mut Stage, p: P, c: Color, name: &str, on: f64, night: f64, side: f64) {
    if on <= 0.01 {
        return;
    }
    let k = 1.35 * on / s.cam.zoom;
    if night > 0.0 {
        s.glow(p, 66.0 * k, alpha(c, 0.75 * night));
    } else {
        s.dot(p, 34.0 * k, alpha(c, 0.18));
    }
    s.dot(p, 19.0 * k, WHITE);
    s.dot(p, 13.0 * k, c);
    if name.is_empty() {
        return;
    }
    let w = text(name, 0.02);
    let (size, high) = (34.0, 50.0);
    let wide = w.wide * size + 36.0;
    let m = [p[0] + side * (24.0 + wide / 2.0) * k, p[1] + 42.0 * k];
    s.panel(m, [wide * k, high * k], 25.0 * k, c);
    s.write(
        &w,
        [m[0], m[1] + 12.0 * k],
        size * k,
        0.13,
        |_| WHITE,
        |_| Put::default(),
    );
}

// --- What is written ---

const ASKS: [(&str, P); 3] = [
    ("Where?", [-980.0, -430.0]),
    ("When?", [960.0, -300.0]),
    ("What first?", [-300.0, 800.0]),
];

fn questions(s: &mut Stage, t: f64) {
    let gone = 1.0 - span(t, PRESS - 0.05, 0.4);
    if gone <= 0.0 {
        return;
    }
    for (i, (w, at)) in ASKS.into_iter().enumerate() {
        let u = span(t, ASKED[i], 0.55);
        let dim = 0.9 - 0.5 * span(t, CALL - 0.2, 0.6);
        let c = alpha(blend(NIGHT, PAPER, dim), gone);
        s.hand(&text(w, 0.02), at, 150.0, 0.1, c, u);
    }
}

/// The button, and what becomes of it.
fn denk_it(s: &mut Stage, t: f64) {
    let words = text("Denk it!", 0.03);
    let age = t - PRESS;
    if age < 0.0 {
        let e = over(span(t, CALL - 0.05, 0.36));
        let down = soft(span(t, PRESS - 0.09, 0.09));
        let k = e * (1.0 + 0.025 * thump(t)) * (1.0 - 0.10 * down);
        if k <= 0.01 {
            return;
        }
        s.glow(BUTTON, 380.0 * k, alpha(BLUE, 0.30));
        s.panel(BUTTON, [1180.0 * k, 330.0 * k], 165.0 * k, BLUE);
        let at = by(BUTTON, [0.0, 72.0 * k]);
        s.write(&words, at, 215.0 * k, 0.14, |_| WHITE, |_| Put::default());
        return;
    }
    // Pressed: it bursts, and the words jump out of it.
    let x = out(span(age, 0.0, 0.55));
    if x < 1.0 {
        for k in 0..70u64 {
            let (sin, cos) = (TAU * dice(k + 300)).sin_cos();
            let r = 260.0 + 1300.0 * x * (0.35 + 0.65 * dice(k + 600));
            let p = |r: f64| [BUTTON[0] + cos * r, BUTTON[1] + sin * r * 0.8];
            s.line(
                &[p(r), p(r + 150.0 * (1.0 - x))],
                18.0 * (1.0 - x),
                BRIGHT[k as usize % 7],
            );
        }
        let c = alpha(PINK, 0.8 * (1.0 - x));
        s.line(&circle(BUTTON, 1700.0 * x), 90.0 * (1.0 - x) + 1.0, c);
    }
    let away = into(span(age, 0.62, 0.28));
    if away >= 1.0 {
        return;
    }
    s.glow(
        BUTTON,
        620.0,
        alpha(PINK, 0.35 * (1.0 - away) * (-age * 1.5).exp()),
    );
    let put = |late: f64| {
        move |n: usize| {
            let a = age - 0.018 * n as f64 - late;
            let e = 1.0 + 0.55 * (-a.max(0.0) * 9.0).exp() * f64::from(a > 0.0);
            let side = if n % 2 == 0 { 1.0 } else { -1.0 };
            let jump = (-a.max(0.0) * 6.0).exp() * (a.max(0.0) * 26.0).sin();
            Put {
                by: [0.0, -90.0 * jump - 420.0 * away],
                angle: 0.22 * side * jump,
                size: [e * (1.0 - away); 2],
            }
        }
    };
    let at = by(BUTTON, [0.0, 100.0]);
    let far_echo = 46.0 * (-age * 3.2).exp();
    for k in (1..=6).rev() {
        let d = far_echo * f64::from(k) * 0.6;
        let c = BRIGHT[(k as usize + 1) % 7];
        s.write(
            &words,
            by(at, [d, d]),
            330.0,
            0.15,
            |_| c,
            put(0.012 * f64::from(k)),
        );
    }
    s.write(&words, at, 330.0, 0.15, |_| WHITE, put(0.0));
}

/// What is asked, and what the person answers.
fn talk(s: &mut Stage, t: f64) {
    let away = into(span(t, WORK - 0.4, 0.38));
    if t < PLANNING.0 || away >= 1.0 {
        return;
    }
    let k = 1.0 - away;
    let words = text("What are you planning?", 0.02);
    let (from, long) = PLANNING;
    s.hand(
        &words,
        BUTTON,
        142.0 * k,
        0.105,
        alpha(PINK, k),
        span(t, from, long),
    );
    if t < TYPED - 0.25 {
        return;
    }
    let w = text(SAID, 0.02);
    let n = ((t - TYPED) / KEY).floor() + 1.0;
    let n = n.clamp(0.0, w.letters.len() as f64) as usize;
    let sent = span(t, SENT, 0.25);
    let size = 142.0 * (1.0 + 0.10 * (sent * TAU / 2.0).sin()) * k;
    if sent > 0.0 {
        s.write(&w, ANSWER, size, 0.105, |_| PAPER, |_| Put::default());
    } else {
        typed(s, &w, n, ANSWER, size, |_| PAPER, t);
    }
}

/// Waits for something: three dots by turns.
fn thinking(s: &mut Stage, p: P, c: Color, t: f64, on: f64) {
    let k = 1.0 / s.cam.zoom;
    for i in 0..3 {
        let up = (t * 9.0 - f64::from(i) * 0.9).sin().max(0.0);
        let at = [
            p[0] + (34.0 + 26.0 * f64::from(i)) * k,
            p[1] - (30.0 + 14.0 * up) * k,
        ];
        s.dot(at, 8.0 * k * on, c);
    }
}

// --- All of it ---

pub fn world_scene(s: &mut Stage, t: f64) {
    let hit = thump(t);
    let c = cam(t);
    s.cam = c;
    s.cam.zoom *= 1.0
        + if (WORK..SHARE).contains(&t) {
            0.014 * hit
        } else {
            0.0
        };
    let much = match t {
        ..WORK => 0.0,
        ..SHARE => 4.0,
        ..ALL => 0.0,
        _ => 4.0,
    };
    s.cam.shake = shaken(t, much);
    // Hit by the button, and by everything falling into its place.
    for k in [PRESS, SORT] {
        let a = 16.0 * (-(t - k) * 11.0).exp() * f64::from(t >= k);
        s.cam.shake = by(s.cam.shake, [a * (t * 97.0).sin(), a * (t * 83.0).cos()]);
    }
    let world = s.cam;
    s.back = NIGHT;
    let day = out(span(t, WORK, 0.55));
    if day < 0.985 {
        night(s, t);
    }
    if day > 0.0 {
        let at = you(WORK);
        if day < 0.985 {
            s.dot(at, 3400.0 * day, PAPER);
        } else {
            s.back = PAPER;
        }
    }
    if t < WORK {
        return;
    }
    if c.zoom > 0.25 {
        let dim = 0.16 * span(day, 0.6, 0.4);
        grid(s, 90.0, blend(PAPER, INK, dim), |_| 3.2);
    }
    field(s, t);
    s.cam = world;
    let x = out(span(t, SORT, 0.55));
    if x > 0.0 && x < 1.0 {
        let ring = circle([0.0, 100.0], 1900.0 * x);
        s.line(&ring, 60.0 * (1.0 - x), alpha(PINK, 0.8 * (1.0 - x)));
    }
    plan(s, t);
    together(s, t);
    seats(s, t);
    let lit = 1.0 - span(t, ALL + 2.3, 0.4);
    for (k, (name, c)) in TEAM.into_iter().enumerate() {
        let p = mate(k, t);
        let on = lit * over(span(t, COME[k], 0.25));
        tagged(s, p, c, name, on, 0.0, 1.0);
        if k == 0 {
            let waits = [
                (DOODLES[2] + 0.5, ASK),
                (AGREE + 0.1, WAYS[0]),
                (DONE + 0.1, SORT - 0.1),
            ];
            for (from, to) in waits {
                let on = span(t, from, 0.12) * (1.0 - span(t, to - 0.1, 0.1));
                thinking(s, p, c, t, on);
            }
        }
    }
    lamp(s, you(t), YOU, "you", lit, 0.0);
    say(s, t);
}

fn night(s: &mut Stage, t: f64) {
    let hit = thump(t);
    let shown = span(t, ALONE + 0.1, 1.2);
    grid(s, 180.0, blend(NIGHT, PAPER, 0.17 * shown), |_| 3.4);
    questions(s, t);
    let gone = 1.0 - span(t, CALL - 0.25, 0.25);
    s.hand(
        &text("You don't have to think alone.", 0.02),
        [0.0, 330.0],
        142.0,
        0.105,
        alpha(PAPER, gone),
        span(t, ALONE + 4.0 * BEAT, 1.1),
    );
    denk_it(s, t);
    talk(s, t);
    // The heart is seen as well, as in the beginning.
    let at = you(t);
    for k in kicks().into_iter().filter(|k| (ALONE..CALL).contains(k)) {
        let x = span(t, k, 1.0);
        if x > 0.0 && x < 1.0 {
            let c = alpha(blend(BLUE, PAPER, 0.3), 0.8 * (1.0 - x).powi(2));
            s.line(&circle(at, 40.0 + 420.0 * out(x)), 7.0 * (1.0 - x) + 0.8, c);
        }
    }
    // What was said goes out.
    for j in 0..3 {
        let x = span(t, SENT + 0.09 * f64::from(j), 1.0);
        if x > 0.0 && x < 1.0 {
            let c = alpha(BLUE, (1.0 - x) * (0.9 - 0.25 * f64::from(j)));
            s.line(&circle(ANSWER, 1900.0 * out(x)), 26.0 * (1.0 - x) + 1.0, c);
        }
    }
    let (name, c) = TEAM[0];
    let age = t - COME[0];
    if age > 0.0 {
        let p = mate(0, t);
        let heard = SENT + 0.16;
        let flash = (-age * 3.0).exp() + (-(t - heard) * 4.0).exp() * f64::from(t >= heard);
        s.glow(p, 420.0, alpha(c, 0.5 * flash.min(1.0)));
        lamp(s, p, c, name, spring(age, 15.0, 8.0), 1.0);
        let on = span(t, heard + 0.15, 0.2) * (1.0 - span(t, WORK - 0.3, 0.15));
        if on > 0.0 {
            thinking(s, p, c, t, on);
        }
    }
    let name = if t > CALL - 0.1 { "you" } else { "" };
    lamp(
        s,
        at,
        YOU,
        name,
        1.0 + 0.35 * hit * (1.0 - span(t, CALL, 0.3)),
        1.0,
    );
}

/// Large words over all of it. They have a border of paper, so they can be read everywhere.
fn say(s: &mut Stage, t: f64) {
    let shake = s.cam.shake;
    s.cam = Cam::default();
    s.cam.shake = shake;
    let low = [0.0, DOWN - 62.0];
    for (w, size, from, to) in [
        ("It asks.", 165.0, ASK, AGREE),
        ("It draws.", 165.0, WAYS[0], ORDERED - 0.35),
        ("It sorts.", 165.0, SORT, SHARE - 0.02),
        ("Think together.", 165.0, SHARE, DEVICES - 0.02),
        ("Device to device. No account.", 120.0, DEVICES, TALK - 0.02),
        ("Talk while you draw.", 150.0, TALK, ALL - 0.02),
        ("One canvas.", 175.0, ALL, ALL + 1.95),
        ("100,000 strokes.", 165.0, ALL + 2.0, ALL + 3.7),
        ("Still fluid.", 175.0, ALL + 3.75, OUTRO - 0.35),
    ] {
        if (from..to).contains(&t) {
            let w = text(w, 0.03);
            let f = pop_and_go(t, from, to);
            s.write(&w, low, size, 0.34, |_| PAPER, &f);
            s.write(&w, low, size, BOLD, |_| INK, &f);
        }
    }
}

// --- A hundred thousand ---

const COLUMNS: i64 = 64;
const ROWS: i64 = 40;
const PARTS: usize = 40;
const MANY: usize = COLUMNS as usize * ROWS as usize * PARTS;
/// When the plan gets so small that it is made of strokes like everything else.
const SMALL: f64 = ALL + 1.05;
const CARD: P = [560.0, 460.0];
const CELL: P = [640.0, 540.0];

fn cell_at(c: [i64; 2]) -> P {
    [c[0] as f64 * CELL[0], (c[1] as f64 + 0.5) * CELL[1]]
}

/// The plan lies here.
fn is_covered(c: [i64; 2]) -> bool {
    c[0].abs() <= 2 && (-1..=0).contains(&c[1])
}

/// A stroke of one of all the cards, and where it goes when they become the sign.
struct Bit {
    cell: P,
    a: P,
    b: P,
    width: f64,
    color: Color,
    covered: bool,
    goal: [f64; 3],
}

fn bits() -> &'static Vec<Bit> {
    static ALL: OnceLock<Vec<Bit>> = OnceLock::new();
    ALL.get_or_init(|| {
        let goals = sign(MANY);
        let mut out = Vec::with_capacity(MANY);
        for r in 0..ROWS {
            for q in 0..COLUMNS {
                let c = [q - COLUMNS / 2, r - ROWS / 2];
                let id = (r * COLUMNS + q) as u64;
                let who = [PINK, PINK, ORANGE, GREEN, BLUE][(dice(id + 5) * 5.0) as usize];
                let inside = BRIGHT[(dice(id + 9000) * 7.0) as usize];
                let (x, y) = (CARD[0] / 2.0, CARD[1] / 2.0);
                for k in 0..PARTS {
                    let j = k as f64;
                    let u = dice(id * 41 + k as u64);
                    let (a, b, width, color) = match k {
                        0..=7 => {
                            let corners = [[-x, -y], [x, -y], [x, y], [-x, y], [-x, -y]];
                            let (a, b) = (corners[k / 2], corners[k / 2 + 1]);
                            let half = (k % 2) as f64 * 0.5;
                            (mix(a, b, half), mix(a, b, half + 0.5), 16.0, who)
                        }
                        8..=23 => {
                            let y = -205.0 + (j - 8.0) * 17.5;
                            let long = 235.0 - 40.0 * u;
                            let a = [-long, y];
                            (
                                a,
                                [long, y + 10.0 * (u - 0.5)],
                                15.0,
                                blend(inside, PAPER, 0.08),
                            )
                        }
                        24..=31 => {
                            let from = -200.0 + (j - 24.0) * 50.0;
                            let (h, g) = (24.0 * (u - 0.5), 24.0 * (dice(id + j as u64) - 0.5));
                            ([from, 126.0 + h], [from + 42.0, 126.0 + g], 15.0, INK)
                        }
                        _ => {
                            let from = -200.0 + (j - 32.0) * 50.0;
                            let c = blend(PAPER, INK, 0.4);
                            ([from, 190.0], [from + 38.0, 190.0], 9.0, c)
                        }
                    };
                    let i = out.len();
                    out.push(Bit {
                        cell: cell_at(c),
                        a,
                        b,
                        width,
                        color,
                        covered: is_covered(c),
                        // Neighbors do not stay together.
                        goal: goals[(i * 7919) % MANY],
                    });
                }
            }
        }
        out
    })
}

fn field(s: &mut Stage, t: f64) {
    if t < ALL {
        return;
    }
    let c = cam(t);
    let shake = s.cam.shake;
    let edge = RIGHT / NEAR * 0.82;
    let fly = ALL + 3.55;
    let join = into(span(t, OUTRO - 0.5, 0.5));
    let tilt = -0.98 * soft(span(t, ALL + 2.0, 1.2));
    let waves = soft(span(t, ALL + 2.2, 0.7));
    let hit = thump(t);
    // The camera goes away evenly in its own time, and new cards appear where it has just come.
    let seen_at = |d: f64| {
        let y = ((d / edge).max(1.0).ln() / (NEAR / FAR).ln()).clamp(0.0, 1.0);
        ALL + AWAY * (0.5 - ((1.0 - 2.0 * y).asin() / 3.0).sin())
    };
    let make = |i: usize, b: &Bit| -> Option<One> {
        let id = i as u64;
        let d = b.cell[0].hypot(b.cell[1] * 1.5);
        let late = 0.4 * dice((i / PARTS) as u64 + 77);
        let from = if b.covered {
            SMALL + 0.6 * late
        } else {
            (seen_at(d) - 0.05).max(ALL + 0.25) + late
        };
        let e = over(span(t, from, 0.24));
        if e <= 0.0 {
            return None;
        }
        let px = |p: P| [0, 1].map(|k| (b.cell[k] + p[k] * e - c.at[k]) * c.zoom);
        let (p, q) = (px(b.a), px(b.b));
        if t < ALL + 2.0 && (p[0].abs() > RIGHT + 60.0 || p[1].abs() > DOWN + 60.0) {
            return None;
        }
        let put = |p: P| -> [f64; 3] {
            let r = p[0].hypot(p[1]);
            let since = ((t - ALL) / BEAT).fract();
            let up = 120.0 * (-((r - since * 1500.0) / 170.0).powi(2)).exp() * (1.0 - since)
                + 46.0 * (p[0] * 0.007 + t * 3.0).sin() * (p[1] * 0.009 - t * 2.4).cos();
            let y = turn([p[1], -up * waves], tilt);
            [p[0], y[0] - 40.0 * waves, y[1]]
        };
        let (a, z) = (put(p), put(q));
        // Into the sign, each in its own time and not straight.
        let x = both(span(t, fly + 0.45 * dice(id + 21), 0.85));
        let swing = (x * TAU / 2.0).sin() * 300.0;
        let g = {
            let yaw = 0.5 * ((t - fly) * 2.0).sin() * (1.0 - join);
            let k = lerp(0.80 + 0.05 * hit, 268.0 / 830.0, join);
            let q = turn([b.goal[0], b.goal[2] * (1.0 - join)], yaw);
            let mid = [lerp(0.0, -16.0, join), lerp(-45.0, 14.0, join)];
            [q[0] * k + mid[0], b.goal[1] * k + mid[1], q[1] * k]
        };
        let m = [0, 1, 2]
            .map(|k| lerp((a[k] + z[k]) / 2.0, g[k], x) + dice2(id + 51 + k as u64) * swing);
        let w = 1.0 + m[2] / 1500.0;
        if w < 0.2 {
            return None;
        }
        let (sin, cos) = (TAU * dice(id + 77) + x * 6.0).sin_cos();
        let d = [
            lerp((z[0] - a[0]) / 2.0, 4.5 * cos, x) / w,
            lerp((z[1] - a[1]) / 2.0, 4.5 * sin, x) / w,
        ];
        let at = [m[0] / w + RIGHT + shake[0], m[1] / w + DOWN + shake[1]];
        if at[0] < -80.0
            || at[0] > f64::from(W) + 80.0
            || at[1] < -80.0
            || at[1] > f64::from(H) + 80.0
        {
            return None;
        }
        let r = lerp((b.width * c.zoom * 0.5 * e).max(0.62), 1.9, x) / w;
        // Far away it gets paler.
        let pale = (0.55 * (w - 1.0)).clamp(0.0, 0.5);
        // In the sign the colors run through all of it.
        let hue = b.goal[0] / 1500.0 - b.goal[1] / 1300.0 + t * 0.2 + 0.04 * dice2(id + 3);
        let color = blend(b.color, rainbow(hue), x);
        let color = blend(blend(color, PAPER, pale * (1.0 - x)), INK, join);
        Some(One {
            p: [
                [(at[0] - d[0]) as f32, (at[1] - d[1]) as f32],
                [(at[0] + d[0]) as f32, (at[1] + d[1]) as f32],
                [0.0; 2],
                [0.0; 2],
            ],
            w: [1.0; 4],
            data: [r as f32, r as f32, 0.0, 0.0],
            color: [color[0] as f32, color[1] as f32, color[2] as f32, 0.95],
            uv: [0.0; 4],
        })
    };
    let all = bits();
    let threads = 10;
    let share = all.len().div_ceil(threads);
    let made: Vec<Vec<One>> = std::thread::scope(|scope| {
        let work: Vec<_> = all
            .chunks(share)
            .enumerate()
            .map(|(k, bits)| {
                let make = &make;
                scope.spawn(move || {
                    let first = k * share;
                    let all = bits.iter().enumerate();
                    all.filter_map(|(i, b)| make(first + i, b)).collect()
                })
            })
            .collect();
        work.into_iter()
            .map(|w| w.join().expect("strokes"))
            .collect()
    });
    made.into_iter().for_each(|m| s.all.extend(m));
}

/// Places in the sign of the app, a wave and a ring.
fn sign(n: usize) -> Vec<[f64; 3]> {
    let line = even(&wave([0.0, 0.0], 830.0), 2000);
    (0..n as u64)
        .map(|i| {
            // A sixth of them is the ring.
            if i % 6 == 0 {
                let a = TAU * dice(i + 5);
                let r = 164.0 + 17.0 * dice2(i + 6);
                let e = line[1999];
                return [e[0] + r * a.cos(), e[1] + r * a.sin(), 24.0 * dice2(i + 8)];
            }
            let at = line[(dice(i) * 1999.0) as usize];
            let (s, c) = (TAU * dice(i + 1)).sin_cos();
            let r = 70.0 * dice(i + 2).sqrt();
            [at[0] + r * c, at[1] + r * s, 70.0 * dice2(i + 3)]
        })
        .collect()
}

/// One shot: nobody and nothing is suddenly somewhere else. What does, and when.
pub fn jumps() -> Vec<String> {
    let mut last: Option<Vec<P>> = None;
    let mut bad = Vec::new();
    for f in (ALONE * 240.0) as i64..(OUTRO * 240.0) as i64 {
        let t = f as f64 / 240.0;
        let c = cam(t);
        let mut now = vec![c.px([0.0; 2]), c.px([300.0, 0.0]), c.px(you(t))];
        now.extend((0..3).map(|k| c.px(mate(k, t))));
        now.extend((0..7).map(|i| c.px(spot(i, t).at)));
        if let Some(l) = &last {
            for (i, (a, b)) in l.iter().zip(&now).enumerate() {
                if far(*a, *b) > 75.0 {
                    bad.push(format!("{t:.3} s: number {i} goes {:.0} px", far(*a, *b)));
                }
            }
        }
        last = Some(now);
    }
    bad
}
