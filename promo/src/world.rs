//! From the moment one is alone until the name comes back, everything is one single shot: one canvas with
//! four lights, six cards, and one camera. Where anything is depends on nothing but the time.

use crate::draw::*;
use crate::film::*;
use crate::gpu::{H, One, W};
use crate::score::*;
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// The colors of those who are here. Blue is only for the person.
pub const YOU: Color = BLUE;
pub const TEAM: [(&str, Color); 3] = [("scout", PINK), ("skeptic", ORANGE), ("designer", GREEN)];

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

// --- The camera ---

const FAR: f64 = 0.05;
const NEAR: f64 = 0.60;
/// How long it goes away in the end.
const AWAY: f64 = 2.4;
const MIDDLE: P = [0.0, 20.0];

fn eye(t: f64) -> (P, f64) {
    let keys: [(f64, P, f64); 19] = [
        (ALONE, [0.0, 0.0], 1.0),
        (ALONE + 1.8, [0.0, 70.0], 0.68),
        (CALL, [0.0, 90.0], 0.62),
        (CALL + 1.5, [0.0, 90.0], 0.64),
        (SENT, [0.0, 70.0], 0.68),
        (WORK - 0.15, [0.0, 20.0], 0.86),
        (WORK + 0.25, [-560.0, 240.0], 0.84),
        (WORK + 1.0, [-420.0, -60.0], 0.80),
        (WORK + 1.7, [110.0, 60.0], 0.78),
        (WORK + 2.4, [850.0, 130.0], 0.92),
        (TURN + 0.2, [880.0, 130.0], 1.0),
        (ROUTE + 0.5, [-160.0, 20.0], 0.66),
        (REACHED[4], [-20.0, 110.0], 0.57),
        (MESS, [0.0, 110.0], 0.56),
        (TIDY[0] - 0.3, [0.0, 125.0], 0.55),
        (TIDY[0] + 0.3, [0.0, 60.0], 0.62),
        (THROWN[1] + 0.4, MIDDLE, 0.56),
        (TIDY[1] + 0.3, MIDDLE, 0.62),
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

// --- The cards ---

pub const CARD: P = [560.0, 460.0];
/// From one to the next when all is in order.
const CELL: P = [640.0, 540.0];
/// As they come: pastry, tram, sea, music, castle, and the date.
const LOOSE: [(P, f64); 6] = [
    ([-590.0, 400.0], 0.05),
    ([-890.0, -120.0], -0.05),
    ([-270.0, -210.0], 0.035),
    ([60.0, 390.0], -0.04),
    ([350.0, -190.0], 0.03),
    ([980.0, 10.0], -0.03),
];
const DATE: usize = 5;
/// The order in which one goes there.
const TOUR: [usize; 5] = [1, 2, 4, 3, 0];
const NAMES: [&str; 6] = [
    "Pastéis",
    "Tram 28",
    "Cascais",
    "Fado night",
    "The castle",
    "October",
];

/// Its cell among all cards: column and row.
fn cell(i: usize) -> [i64; 2] {
    // The date first, then as one goes there.
    let k = TOUR.iter().position(|k| *k == i).map_or(0, |k| k + 1) as i64;
    [k % 3 - 1, k / 3 - 1]
}

fn cell_at(c: [i64; 2]) -> P {
    [c[0] as f64 * CELL[0], (c[1] as f64 + 0.5) * CELL[1]]
}

/// Where something lies on the canvas.
#[derive(Clone, Copy)]
pub struct Spot {
    pub at: P,
    pub angle: f64,
    pub size: f64,
    /// Less than 1 while it is turned around.
    pub wide: f64,
}

impl Spot {
    fn on(&self, p: P) -> P {
        let q = turn([p[0] * self.size * self.wide, p[1] * self.size], self.angle);
        [q[0] + self.at[0], q[1] + self.at[1]]
    }

    fn toward(self, at: P, angle: f64, x: f64) -> Self {
        Self {
            at: mix(self.at, at, x),
            angle: lerp(self.angle, angle, x),
            ..self
        }
    }
}

/// Thrown there, the first and the second time.
fn thrown(i: usize, k: usize) -> (P, f64) {
    const ALL: [[(P, f64); 6]; 2] = [
        [
            ([-1040.0, 330.0], 2.6),
            ([330.0, 370.0], -0.9),
            ([-820.0, -330.0], -2.2),
            ([1130.0, -300.0], 0.8),
            ([-330.0, 130.0], 1.9),
            ([470.0, -260.0], -0.5),
        ],
        [
            ([780.0, -340.0], -2.4),
            ([-1130.0, -240.0], 1.2),
            ([960.0, 430.0], 0.6),
            ([-520.0, 420.0], -1.4),
            ([230.0, 120.0], 2.7),
            ([-420.0, -280.0], -0.7),
        ],
    ];
    ALL[k][i]
}

fn spot(i: usize, t: f64) -> Spot {
    let age = t - CARDS[i];
    let (at, angle) = LOOSE[i];
    let hop = 1.0 - out(span(age, 0.0, 0.3));
    let mut s = Spot {
        at: [at[0] - 260.0 * hop, at[1] - 200.0 * hop],
        angle: angle - 0.8 * hop,
        size: if age < 0.0 {
            0.0
        } else {
            1.0 + 0.35 * hop + 0.06 * (1.0 - spring(age, 18.0, 7.0))
        },
        wide: 1.0,
    };
    let tidy = cell_at(cell(i));
    for k in 0..2 {
        let side = if k == 0 { 1.0 } else { -1.0 };
        let wait = [0.5, 0.26][k] * (s.at[0] * side + 1300.0).max(0.0) / 2600.0;
        let e = out(span(t, THROWN[k] + wait, [0.95, 0.6][k]));
        let (at, angle) = thrown(i, k);
        s = s.toward(at, angle, e);
        let e = spring(t - TIDY[k], 24.0, 13.0);
        s = s.toward(tidy, 0.0, e);
        s.size *= 1.0 + 0.10 * (1.0 - span(t, TIDY[k], 0.25)) * f64::from(t >= TIDY[k]);
    }
    if i == DATE {
        s.wide = (span(t, TURN - 0.12, 0.34) * TAU / 2.0)
            .cos()
            .abs()
            .max(0.02);
    }
    s
}

/// Draws on a card.
struct On<'a, 'b> {
    s: &'a mut Stage<'b>,
    spot: Spot,
}

impl On<'_, '_> {
    fn sheet(&mut self, m: P, size: P, round: f64, c: Color) {
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|q| {
            let p = [m[0] + q[0] * size[0], m[1] + q[1] * size[1]];
            (self.s.cam.px(self.spot.on(p)), 1.0)
        });
        self.s.sheet(corners, size, round, c, None);
    }

    fn line(&mut self, p: &[P], width: f64, c: Color) {
        let p: Path = p.iter().map(|p| self.spot.on(*p)).collect();
        self.s.line(&p, width * self.spot.size, c);
    }

    fn dot(&mut self, p: P, r: f64, c: Color) {
        self.s
            .dot(self.spot.on(p), r * self.spot.size * self.spot.wide, c);
    }

    fn text(&mut self, words: &str, m: P, size: f64, weight: f64, c: Color) {
        let w = text(words, 0.02);
        let left = m[0] - w.wide * size / 2.0;
        for (_, p) in &w.lines {
            let p: Path = p
                .iter()
                .map(|p| [left + p[0] * size, m[1] + p[1] * size])
                .collect();
            self.line(&p, weight * size, c);
        }
    }
}

const WHITE: Color = [1.0; 4];

/// The upper part of a card is 520 wide and 286 high, its middle is at -72.
fn scenery(o: &mut On, i: usize, t: f64, flipped: bool) {
    let sky = |o: &mut On, c: Color| o.sheet([0.0, -72.0], [520.0, 286.0], 22.0, c);
    match i {
        0 => {
            sky(o, rgb(0xffe2b8));
            for (x, y, r) in [
                (-150.0, -60.0, 78.0),
                (20.0, -92.0, 88.0),
                (178.0, -48.0, 70.0),
            ] {
                o.dot([x, y + 9.0], r + 5.0, rgb(0xe9b978));
                o.dot([x, y], r, rgb(0xc9792c));
                o.dot([x, y], r * 0.80, rgb(0xffd45a));
                for k in 0..6u64 {
                    let a = TAU * dice(k + x as i64 as u64 % 97);
                    let far = r * 0.55 * dice(k + 40);
                    let at = [x + far * a.cos(), y + far * a.sin()];
                    o.dot(at, r * (0.07 + 0.08 * dice(k + 9)), rgb(0x8a4a1a));
                }
            }
        }
        1 => {
            sky(o, rgb(0xbfe9ff));
            o.dot([188.0, -160.0], 30.0, YELLOW);
            for (x, h, c) in [
                (-200.0, 120.0, 0xff9f8a),
                (-110.0, 165.0, 0xfff3df),
                (-10.0, 135.0, 0x9ad4c2),
                (90.0, 175.0, 0xffc2d4),
                (190.0, 110.0, 0xfff3df),
            ] {
                o.sheet([x, 30.0 - h / 2.0], [96.0, h], 6.0, rgb(c));
                for k in 0..2 {
                    let y = 60.0 - h + 40.0 * f64::from(k);
                    for side in [-22.0, 22.0] {
                        o.sheet([x + side, y], [18.0, 24.0], 4.0, rgb(0x6f8fb0));
                    }
                }
            }
            o.sheet([0.0, 48.0], [520.0, 46.0], 14.0, rgb(0x8d93a8));
            o.line(&[[-250.0, -118.0], [250.0, -118.0]], 4.0, INK);
            tram(o, [20.0 * (t * 2.0).sin(), 34.0], 0.62);
        }
        2 => {
            sky(o, rgb(0xaee4ff));
            o.dot([-160.0, -145.0], 38.0, YELLOW);
            o.sheet([0.0, 6.0], [520.0, 130.0], 20.0, rgb(0x2ea8d8));
            // A boat.
            let x = 90.0 + 16.0 * (t * 1.3).sin();
            o.line(&[[x - 52.0, -46.0], [x + 52.0, -46.0]], 24.0, INK);
            for k in 0..9 {
                let y = -160.0 + 11.0 * f64::from(k);
                o.line(&[[x, y], [x + 8.0 * f64::from(k), y]], 13.0, WHITE);
            }
            o.line(&[[x - 6.0, -172.0], [x - 6.0, -50.0]], 7.0, INK);
            for (k, y) in [-18.0, 12.0, 44.0].into_iter().enumerate() {
                let p: Path = (0..=40)
                    .map(|i| {
                        let x = -225.0 + 450.0 * f64::from(i) / 40.0;
                        [x, y + 7.0 * (x * 0.045 + t * 2.5 + k as f64 * 2.0).sin()]
                    })
                    .collect();
                o.line(&p, 6.0, [1.0, 1.0, 1.0, 0.75]);
            }
        }
        3 => {
            sky(o, rgb(0x2a2350));
            for k in 0..14u64 {
                let p = [250.0 * dice2(k + 3), -72.0 + 130.0 * dice2(k + 70)];
                o.dot(p, 2.0 + 3.0 * dice(k), [1.0, 1.0, 1.0, 0.55]);
            }
            // A guitar.
            let c = rgb(0xf0a04b);
            o.line(&[[-20.0, -52.0], [150.0, -168.0]], 20.0, rgb(0x9c5a24));
            o.line(&[[138.0, -160.0], [166.0, -179.0]], 34.0, rgb(0x7a421a));
            o.dot([-84.0, -8.0], 66.0, c);
            o.dot([-18.0, -53.0], 48.0, c);
            o.dot([-46.0, -34.0], 23.0, rgb(0x3a2030));
            for k in [-6.0, 0.0, 6.0] {
                o.line(&[[-92.0, k], [146.0, -164.0 + k]], 2.0, WHITE);
            }
            for (k, x) in [40.0, 130.0, 205.0].into_iter().enumerate() {
                let y = -20.0 - 26.0 * k as f64 + 10.0 * (t * 4.0 + k as f64).sin();
                let c = [PINK, YELLOW, CYAN][k];
                o.dot([x, y], 13.0, c);
                o.line(
                    &[[x + 11.0, y], [x + 11.0, y - 50.0], [x + 30.0, y - 40.0]],
                    6.0,
                    c,
                );
            }
        }
        4 => {
            sky(o, rgb(0xffc7a8));
            o.dot([-170.0, -150.0], 34.0, rgb(0xff7a59));
            let hill: Path = (0..=20)
                .map(|k| {
                    let x = f64::from(k) / 20.0;
                    [-225.0 + 450.0 * x, 52.0 - 64.0 * (x * TAU / 2.0).sin()]
                })
                .collect();
            o.line(&hill, 40.0, rgb(0x4f9d69));
            o.sheet([0.0, 40.0], [470.0, 56.0], 20.0, rgb(0x4f9d69));
            let stone = rgb(0xb98a6a);
            o.sheet([10.0, -44.0], [250.0, 80.0], 4.0, stone);
            for (x, h) in [(-110.0, 150.0), (10.0, 190.0), (130.0, 140.0)] {
                o.sheet([x, -4.0 - h / 2.0], [62.0, h], 4.0, stone);
                for k in [-24.0, 0.0, 24.0] {
                    o.sheet([x + k, -8.0 - h], [15.0, 20.0], 2.0, stone);
                }
                o.sheet([x, -h + 34.0], [14.0, 28.0], 7.0, rgb(0x5a3b35));
            }
            o.sheet([10.0, -28.0], [40.0, 56.0], 18.0, rgb(0x5a3b35));
        }
        _ => {
            // The sheet of a calendar: first the wrong month.
            let (c, words) = if flipped {
                (rgb(0xd9f5e6), "24°")
            } else {
                (rgb(0xffd9cf), "35°")
            };
            sky(o, c);
            let sun = if flipped { YELLOW } else { rgb(0xff5a36) };
            let hot = if flipped { 0.0 } else { 6.0 * (t * 17.0).sin() };
            o.dot([-130.0, -72.0], 58.0 + hot * 0.6, sun);
            for k in 0..10 {
                let (sin, cos) = (TAU * f64::from(k) / 10.0 + t * 0.4).sin_cos();
                let p = |r: f64| [-130.0 + cos * r, -72.0 + sin * r];
                o.line(&[p(76.0), p(98.0 + hot)], 10.0, sun);
            }
            o.text(words, [110.0, -20.0], 150.0, 0.13, INK);
        }
    }
}

/// `m`: the middle of its wheels.
fn tram(o: &mut On, m: P, k: f64) {
    let at = |x: f64, y: f64| [m[0] + x * k, m[1] + y * k];
    o.line(&[at(-20.0, -190.0), at(30.0, -245.0)], 7.0 * k, INK);
    o.sheet(at(0.0, -100.0), [330.0 * k, 170.0 * k], 24.0 * k, YELLOW);
    o.sheet(at(0.0, -186.0), [280.0 * k, 22.0 * k], 10.0 * k, INK);
    o.sheet(at(0.0, -46.0), [330.0 * k, 26.0 * k], 4.0 * k, WHITE);
    for x in [-115.0, -38.0, 38.0, 115.0] {
        o.sheet(at(x, -118.0), [58.0 * k, 66.0 * k], 10.0 * k, INK);
    }
    for x in [-90.0, 90.0] {
        o.dot(at(x, 0.0), 30.0 * k, INK);
        o.dot(at(x, 0.0), 12.0 * k, PAPER);
    }
}

fn card(s: &mut Stage, i: usize, t: f64) {
    card_at(s, i, t, spot(i, t));
}

pub fn card_at(s: &mut Stage, i: usize, t: f64, spot: Spot) {
    if spot.size <= 0.01 {
        return;
    }
    let mut o = On { s, spot };
    for j in (1..=5).rev() {
        let more = 9.0 * f64::from(j);
        let size = CARD.map(|v| v + more);
        o.sheet([0.0, 14.0], size, 30.0 + more / 2.0, alpha(INK, 0.022));
    }
    let edge = if i == DATE && t > TURN + 0.05 {
        GREEN
    } else {
        PINK
    };
    o.sheet([0.0; 2], CARD.map(|v| v + 12.0), 40.0, edge);
    o.sheet([0.0; 2], CARD, 34.0, WHITE);
    let flipped = t > TURN + 0.05;
    scenery(&mut o, i, t, flipped);
    let name = if i == DATE && !flipped {
        "August"
    } else {
        NAMES[i]
    };
    o.text(name, [0.0, 150.0], 78.0, 0.125, INK);
    // Where it is from.
    let gray = blend(WHITE, INK, 0.28);
    o.line(&[[-86.0, 194.0], [86.0, 194.0]], 8.0, gray);
    // Its number on the way.
    if let Some(k) = TOUR.iter().position(|k| *k == i) {
        let e = over(span(t, REACHED[k], 0.24));
        if e > 0.0 {
            let m = [-CARD[0] / 2.0 + 14.0, -CARD[1] / 2.0 + 14.0];
            o.dot(m, 54.0 * e, WHITE);
            o.dot(m, 46.0 * e, GREEN);
            let n = (k + 1).to_string();
            o.text(&n, [m[0], m[1] + 24.0 * e], 66.0 * e, 0.15, WHITE);
        }
    }
}

/// The way through all of them, wherever they are.
fn tour(t: f64) -> Path {
    let all = TOUR.map(|i| spot(i, t).at);
    let mut p = through(&all, false);
    // It comes from outside.
    p.insert(0, [all[0][0] - 60.0, all[0][1] + 40.0]);
    p
}

/// Which share of the way is drawn.
fn toured(t: f64) -> f64 {
    let p = tour(ROUTE);
    let whole = length(&p);
    let all = TOUR.map(|i| {
        let at = spot(i, ROUTE).at;
        let n = (0..p.len())
            .min_by(|a, b| far(p[*a], at).total_cmp(&far(p[*b], at)))
            .unwrap_or(0);
        length(&p[..=n]) / whole
    });
    let k = REACHED.partition_point(|r| *r <= t);
    match k {
        0 => 0.0,
        5 => 1.0,
        _ => lerp(all[k - 1], all[k], both(span(t, REACHED[k - 1], BEAT))),
    }
}

// --- The lights ---

/// Straight across everything, and back again in zigzag.
fn sweep(k: usize) -> [P; 2] {
    [
        [[-1500.0, -420.0], [1450.0, 430.0]],
        [[1450.0, -300.0], [-1450.0, 400.0]],
    ][k]
}

fn scribble(k: usize) -> &'static Path {
    static ALL: OnceLock<[Path; 2]> = OnceLock::new();
    &ALL.get_or_init(|| {
        [0usize, 1].map(|k| {
            let side = if k == 0 { 1.0 } else { -1.0 };
            let mut p = vec![sweep(k)[1]];
            let n = 11;
            for i in 0..n {
                let x = side * (1150.0 - 2300.0 * f64::from(i) / f64::from(n - 1));
                let y = if i % 2 == 0 { -480.0 } else { 520.0 };
                let id = (i as u64) * 7 + k as u64;
                p.push([x + 130.0 * dice2(id), y + 150.0 * dice2(id + 50)]);
            }
            through(&p, false)
        })
    })[k]
}

/// Along a line, from here to there.
fn on_line(p: &[P], u: f64) -> P {
    let q = part(p, 0.0, u.max(1e-6));
    q.last().copied().unwrap_or(p[0])
}

/// When the scribbles are drawn: from, and how long.
const SCRAWL: [(f64, f64); 2] = [(THROWN[0] + 0.62, 0.85), (THROWN[1] + 0.32, 0.5)];

/// The card that one likes gets a ring.
const LIKED: (f64, f64) = (REACHED[4] + 0.3, 0.7);

fn liked() -> Path {
    let (at, _) = LOOSE[0];
    ring(at, [400.0, 330.0], -1.9, TAU * 1.06)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let x = i as f64 / 64.0;
            [p[0] + 26.0 * x, p[1] - 30.0 * x]
        })
        .collect()
}

fn sway(t: f64, id: f64) -> P {
    [
        13.0 * (t * 1.7 + id * 2.1).sin(),
        11.0 * (t * 2.3 + id * 1.3).cos(),
    ]
}

pub fn you(t: f64) -> P {
    let rest = |a: P, s: P| [a[0] + s[0], a[1] + s[1]];
    let ring_from = liked()[0];
    match t {
        ..MESS => {
            if (LIKED.0..LIKED.0 + LIKED.1).contains(&t) {
                return on_line(&liked(), soft(span(t, LIKED.0, LIKED.1)));
            }
            let end = *liked().last().unwrap_or(&ring_from);
            let p = track(
                t,
                &[
                    (CALL + 1.2, [0.0, 0.0]),
                    (TYPED, [-60.0, -200.0]),
                    (WORK, [-60.0, -200.0]),
                    (WORK + 0.7, [-1240.0, 560.0]),
                    (LIKED.0 - 0.6, [-1240.0, 600.0]),
                    (LIKED.0, ring_from),
                    (LIKED.0 + LIKED.1, end),
                    (MESS, sweep(0)[0]),
                ],
            );
            let calm = span(t, ALONE, 1.0) * (1.0 - span(t, LIKED.0 - 0.7, 0.3));
            rest(p, sway(t, 0.0).map(|v| v * calm))
        }
        ..ALL => {
            for k in 0..2 {
                let [a, b] = sweep(k);
                let (from, long) = SCRAWL[k];
                let run = from - THROWN[k];
                if (THROWN[k]..from).contains(&t) {
                    return mix(a, b, soft(span(t, THROWN[k], run)));
                }
                if (from..from + long).contains(&t) {
                    return on_line(scribble(k), span(t, from, long));
                }
            }
            let end = |k: usize| scribble(k)[scribble(k).len() - 1];
            // Once more? Somebody is in the way.
            track(
                t,
                &[
                    (MESS, sweep(0)[0]),
                    (SCRAWL[0].0 + SCRAWL[0].1, end(0)),
                    (THROWN[1], sweep(1)[0]),
                    (SCRAWL[1].0 + SCRAWL[1].1, end(1)),
                    (TIDY[1] + 0.35, [1330.0, 640.0]),
                    (TIDY[1] + 0.85, [470.0, 40.0]),
                    (TIDY[1] + 1.15, [450.0, 30.0]),
                    (TIDY[1] + 1.6, [900.0, 420.0]),
                    (ALL, [700.0, 330.0]),
                ],
            )
        }
        _ => busy(t, 0),
    }
}

/// While the camera goes away they are everywhere.
fn busy(t: f64, id: usize) -> P {
    let from = [
        [700.0, 330.0],
        [-1390.0, -260.0],
        [1060.0, -470.0],
        [180.0, 60.0],
    ][id];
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

fn by(p: P, q: P) -> P {
    [p[0] + q[0], p[1] + q[1]]
}

const NOTE: P = [930.0, 545.0];

pub fn mate(k: usize, t: f64) -> P {
    if t >= ALL {
        return busy(t, k + 1);
    }
    let corner = [225.0, 190.0];
    let home = [[-470.0, -330.0], [330.0, -450.0], [500.0, 470.0]][k];
    let p = match k {
        0 => {
            let mut keys = vec![(ALONE, home), (WORK - 0.2, home)];
            keys.extend((0..6).map(|i| (CARDS[i] + 0.05, by(LOOSE[i].0, corner))));
            keys.extend([
                (WORK + 2.5, [500.0, -700.0]),
                (TURN - 0.35, [560.0, -560.0]),
                (TURN - 0.05, by(LOOSE[DATE].0, [-230.0, 60.0])),
                (TURN + 0.6, [560.0, -560.0]),
                (ROUTE + 0.8, [-100.0, -610.0]),
                (MESS, [-190.0, -620.0]),
                (THROWN[0] + 0.3, [-1240.0, -640.0]),
                (TIDY[0] + 0.4, [-1400.0, -300.0]),
                (ALL, [-1390.0, -260.0]),
            ]);
            track(t, &keys)
        }
        1 => track(
            t,
            &[
                (ALONE, home),
                (WORK, home),
                (WORK + 1.0, [900.0, -420.0]),
                (DOUBT - 0.25, [1300.0, 640.0]),
                (DOUBT, by(NOTE, [265.0, 100.0])),
                (TURN + 0.2, by(NOTE, [285.0, 90.0])),
                (TURN + 1.2, [1330.0, 420.0]),
                (MESS, [1330.0, 300.0]),
                (THROWN[0] + 0.5, [1330.0, -660.0]),
                (TIDY[0] + 0.4, [1130.0, -480.0]),
                (ALL, [1060.0, -470.0]),
            ],
        ),
        _ => {
            if (ROUTE..REACHED[4]).contains(&t) {
                return by(on_line(&tour(t), toured(t)), [0.0, 0.0]);
            }
            track(
                t,
                &[
                    (ALONE, home),
                    (WORK, home),
                    (WORK + 0.8, [-1250.0, 300.0]),
                    (ROUTE - 0.5, [-1250.0, 60.0]),
                    (ROUTE, tour(ROUTE)[0]),
                    (REACHED[4], LOOSE[0].0),
                    (LIKED.0, [500.0, 700.0]),
                    (THROWN[0], [1180.0, 560.0]),
                    // It looks at all of this.
                    (THROWN[0] + 0.5, [1230.0, 610.0]),
                    (TIDY[0] - 0.2, [1220.0, 590.0]),
                    (TIDY[0], [0.0, 0.0]),
                    (THROWN[1], [0.0, 0.0]),
                    (THROWN[1] + 0.2, [0.0, 660.0]),
                    (TIDY[1] - 0.12, [0.0, 660.0]),
                    (TIDY[1], [0.0, 0.0]),
                    (TIDY[1] + 0.55, [120.0, 0.0]),
                    (TIDY[1] + 0.75, [330.0, 10.0]),
                    (TIDY[1] + 1.2, [345.0, 10.0]),
                    (ALL, [180.0, 60.0]),
                ],
            )
        }
    };
    let calm = if (WORK - 0.2..MESS).contains(&t) {
        0.4
    } else {
        1.0
    };
    by(p, sway(t, k as f64 + 1.0).map(|v| v * calm))
}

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
    let day = t >= WORK;
    let answered = [CARDS[5], TURN + 0.1, REACHED[4]];
    let gone = 1.0 - span(t, MESS - 0.1, 0.3);
    for (i, (w, at)) in ASKS.into_iter().enumerate() {
        let u = span(t, ASKED[i], 0.55);
        let yes = span(t, answered[i], 0.3);
        let c = if day {
            blend(blend(PAPER, INK, 0.34), TEAM[[0, 0, 2][i]].1, yes)
        } else {
            let dim = 0.9 - 0.5 * span(t, CALL - 0.2, 0.6);
            blend(NIGHT, PAPER, dim)
        };
        let words = text(w, 0.02);
        s.hand(&words, at, 150.0, 0.1, alpha(c, gone), u);
        if yes > 0.0 {
            let x = at[0] + words.wide * 75.0 + 70.0;
            let tick = [
                [x, at[1] - 50.0],
                [x + 36.0, at[1] - 8.0],
                [x + 110.0, at[1] - 112.0],
            ];
            s.line(&part(&tick, 0.0, out(yes)), 20.0, alpha(c, gone));
        }
    }
}

/// What the person says to all of them.
fn message(s: &mut Stage, t: f64) {
    if t < TYPED - 0.4 {
        return;
    }
    let w = text(SAID, 0.02);
    let n = ((t - TYPED) / KEY).floor() + 1.0;
    let n = n.clamp(0.0, w.letters.len() as f64) as usize;
    let sent = span(t, SENT, 0.25);
    let away = into(span(t, WORK - 0.45, 0.4));
    let size = 128.0 * (1.0 + 0.10 * (sent * TAU / 2.0).sin()) * (1.0 - away);
    if size < 1.0 {
        return;
    }
    let at = [lerp(0.0, -60.0, away), lerp(110.0, -200.0, away)];
    let left = at[0] - w.wide * size / 2.0;
    s.write(
        &w,
        at,
        size,
        0.105,
        |k| {
            if k >= n {
                [0.0; 4]
            } else if k < 4 {
                rgb(0x6fa5ff)
            } else {
                PAPER
            }
        },
        |k| {
            let e = over(span(t, TYPED + k as f64 * KEY, 0.12));
            Put {
                size: [e.max(0.0); 2],
                ..Put::default()
            }
        },
    );
    let blink = t < TYPED + 28.0 * KEY + 0.1 || (t * 3.0).fract() < 0.6;
    if sent == 0.0 && blink {
        let x = if n == 0 {
            left
        } else {
            left + (w.letters[n - 1][0] + w.letters[n - 1][1] / 2.0) * size + 14.0
        };
        s.line(
            &[[x, at[1] - 0.85 * size], [x, at[1] + 0.15 * size]],
            8.0,
            BLUE,
        );
    }
}

fn doubt(s: &mut Stage, t: f64) {
    let e = over(span(t, DOUBT, 0.24)) * (1.0 - into(span(t, TURN + 0.05, 0.3)));
    if e <= 0.01 {
        return;
    }
    // The arrow hits the card.
    let to = by(LOOSE[DATE].0, [-10.0, 262.0]);
    let from = by(NOTE, [-10.0, -86.0]);
    let u = out(span(t, DOUBT, 0.16));
    let tip = mix(from, to, u);
    s.line(&[from, tip], 15.0 * e, ORANGE);
    s.line(
        &[by(tip, [-36.0, 38.0]), tip, by(tip, [36.0, 38.0])],
        15.0 * e,
        ORANGE,
    );
    let shake = 0.05 * (1.0 - span(t, DOUBT, 0.5)) * (t * 60.0).sin();
    let mut o = On {
        s,
        spot: Spot {
            at: NOTE,
            angle: 0.025 + shake,
            size: e,
            wide: 1.0,
        },
    };
    o.sheet([0.0, 8.0], [610.0, 170.0], 40.0, alpha(INK, 0.08));
    o.sheet([0.0; 2], [600.0, 160.0], 36.0, ORANGE);
    o.text("August? 35°", [0.0, 32.0], 92.0, 0.13, WHITE);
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
        + if (WORK..ALL).contains(&t) {
            0.018 * hit
        } else {
            0.0
        };
    let much = match t {
        ..WORK => 0.0,
        ..MESS => 6.0,
        ..ALL => 5.0,
        _ => 4.0,
    };
    s.cam.shake = shaken(t, much);
    // Hit by everything being put in order.
    for k in TIDY {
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
    if t < ALL {
        questions(s, t);
    }
    field(s, t);
    s.cam = world;
    if c.zoom > SMALL {
        let p = tour(t);
        let line = if t < ROUTE {
            Path::new()
        } else {
            part(&p, 0.0, toured(t))
        };
        s.line(&line, 34.0, blend(PAPER, GREEN, 0.25));
        s.line(&line, 17.0, GREEN);
        // The last one that was touched lies on top.
        for i in [1, 2, 4, 3, 0, 5] {
            card(s, i, t);
        }
        doubt(s, t);
        if t < MESS + 0.4 {
            let u = soft(span(t, LIKED.0, LIKED.1));
            let gone = 1.0 - span(t, MESS, 0.3);
            s.line(&part(&liked(), 0.0, u), 20.0, alpha(BLUE, gone));
        }
        for k in 0..2 {
            let (from, long) = SCRAWL[k];
            let u = span(t, from, long);
            let gone = 1.0 - out(span(t, TIDY[k], 0.22));
            if u > 0.0 && gone > 0.0 {
                s.line(&part(scribble(k), 0.0, u), 26.0 * gone, BLUE);
            }
            // The order comes from the middle.
            let x = out(span(t, TIDY[k], 0.55));
            if x > 0.0 && x < 1.0 {
                let ring = circle([0.0; 2], 1900.0 * x);
                s.line(&ring, 70.0 * (1.0 - x), alpha(GREEN, 1.0 - x));
            }
        }
    }
    let lit = 1.0 - span(t, ALL + 2.3, 0.4);
    for (k, (name, c)) in TEAM.into_iter().enumerate() {
        // Nobody's name is in the way when two of them meet.
        let meets = k == 2 && (TIDY[1] + 0.3..ALL).contains(&t);
        let side = if meets { -1.0 } else { 1.0 };
        tagged(s, mate(k, t), c, name, lit, 0.0, side);
    }
    lamp(s, you(t), YOU, "you", lit, 0.0);
    say(s, t);
}

fn night(s: &mut Stage, t: f64) {
    let hit = thump(t);
    let shown = span(t, ALONE + 0.1, 1.2);
    grid(s, 180.0, blend(NIGHT, PAPER, 0.17 * shown), |_| 3.4);
    questions(s, t);
    let u = span(t, ALONE + 4.0 * BEAT, 1.1);
    let gone = 1.0 - span(t, CALL - 0.15, 0.4);
    s.hand(
        &text("You don't have to think alone.", 0.02),
        [0.0, 330.0],
        142.0,
        0.105,
        alpha(PAPER, gone),
        u,
    );
    message(s, t);
    // The heart is seen as well, as in the beginning.
    let at = you(t);
    for k in kicks().into_iter().filter(|k| (ALONE..SENT).contains(k)) {
        let x = span(t, k, 1.0);
        if x > 0.0 && x < 1.0 {
            let c = alpha(blend(BLUE, PAPER, 0.3), 0.8 * (1.0 - x).powi(2));
            s.line(&circle(at, 40.0 + 420.0 * out(x)), 7.0 * (1.0 - x) + 0.8, c);
        }
    }
    // What was said goes out to all of them.
    for j in 0..3 {
        let x = span(t, SENT + 0.09 * f64::from(j), 1.0);
        if x > 0.0 && x < 1.0 {
            let c = alpha(BLUE, (1.0 - x) * (0.9 - 0.25 * f64::from(j)));
            s.line(&circle(at, 1900.0 * out(x)), 26.0 * (1.0 - x) + 1.0, c);
        }
    }
    for (k, (name, c)) in TEAM.into_iter().enumerate() {
        let age = t - COME[k];
        if age < 0.0 {
            continue;
        }
        let p = mate(k, t);
        let heard = SENT + 0.16 + 0.05 * k as f64;
        let flash = (-age * 4.0).exp() + (-(t - heard) * 5.0).exp() * f64::from(t >= heard);
        s.glow(p, 420.0, alpha(c, 0.55 * flash.min(1.0)));
        let x = out(span(age, 0.0, 0.8));
        if x < 1.0 {
            s.line(
                &circle(p, 330.0 * x),
                14.0 * (1.0 - x) + 0.5,
                alpha(c, 1.0 - x),
            );
        }
        lamp(s, p, c, name, spring(age, 15.0, 8.0), 1.0);
        let on = span(t, heard + 0.15, 0.2) * (1.0 - span(t, WORK - 0.3, 0.15));
        if on > 0.0 {
            thinking(s, p, c, t, on);
        }
    }
    let name = if t > CALL - 0.1 { "you" } else { "" };
    lamp(s, at, YOU, name, 1.0 + 0.35 * hit, 1.0);
}

/// Large words over all of it. They have a border of paper, so they can be read everywhere.
fn say(s: &mut Stage, t: f64) {
    let shake = s.cam.shake;
    s.cam = Cam::default();
    s.cam.shake = shake;
    let low = [0.0, DOWN - 62.0];
    for (w, size, from, to) in [
        ("Make a mess.", 165.0, MESS + 0.05, TIDY[0]),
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
/// Below this zoom the six cards are made of strokes like all others.
const SMALL: f64 = 0.17;

/// A stroke of one of all the cards, and where it goes when they become the sign.
struct Bit {
    cell: P,
    a: P,
    b: P,
    width: f64,
    color: Color,
    six: bool,
    goal: [f64; 3],
}

fn bits() -> &'static Vec<Bit> {
    static ALL: OnceLock<Vec<Bit>> = OnceLock::new();
    ALL.get_or_init(|| {
        let six: Vec<[i64; 2]> = (0..6).map(cell).collect();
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
                        six: six.contains(&c),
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
    let small = c.zoom > SMALL;
    let make = |i: usize, b: &Bit| -> Option<One> {
        if b.six && small {
            return None;
        }
        let id = i as u64;
        let d = b.cell[0].hypot(b.cell[1] * 1.5);
        let from = seen_at(d) - 0.05 + 0.4 * dice((i / PARTS) as u64 + 77);
        let e = if b.six {
            1.0
        } else {
            over(span(t, from, 0.24))
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// One shot: nobody and nothing is suddenly somewhere else.
    #[test]
    fn nothing_jumps() {
        let mut last: Option<Vec<P>> = None;
        let mut bad = Vec::new();
        for f in (ALONE * 240.0) as i64..(OUTRO * 240.0) as i64 {
            let t = f as f64 / 240.0;
            let c = cam(t);
            let mut now = vec![c.px([0.0; 2]), c.px([300.0, 0.0]), c.px(you(t))];
            now.extend((0..3).map(|k| c.px(mate(k, t))));
            if t < ALL + 1.0 {
                now.extend((0..6).map(|i| c.px(spot(i, t).at)));
            }
            if let Some(l) = &last {
                for (i, (a, b)) in l.iter().zip(&now).enumerate() {
                    if far(*a, *b) > 75.0 {
                        bad.push(format!("{t:.3} s: number {i} goes {:.0} px", far(*a, *b)));
                    }
                }
            }
            last = Some(now);
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
