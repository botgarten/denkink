//! The cards of a trip to Lisbon, as agents put them down. They are in the picture above the README.

use crate::draw::*;
use std::f64::consts::TAU;

const CARD: P = [560.0, 460.0];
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
const WHITE: Color = [1.0; 4];
/// What moves on them stands still at this moment.
const NOW: f64 = 37.9;

/// Where something lies on the canvas.
#[derive(Clone, Copy)]
pub struct Spot {
    pub at: P,
    pub angle: f64,
    pub size: f64,
}

impl Spot {
    fn on(&self, p: P) -> P {
        let q = turn([p[0] * self.size, p[1] * self.size], self.angle);
        [q[0] + self.at[0], q[1] + self.at[1]]
    }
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
        self.s.dot(self.spot.on(p), r * self.spot.size, c);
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

/// The upper part of a card is 520 wide and 286 high, its middle is at -72.
fn scenery(o: &mut On, i: usize) {
    let t = NOW;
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
            sky(o, rgb(0xd9f5e6));
            o.dot([-130.0, -72.0], 58.0, YELLOW);
            for k in 0..10 {
                let (sin, cos) = (TAU * f64::from(k) / 10.0 + t * 0.4).sin_cos();
                let p = |r: f64| [-130.0 + cos * r, -72.0 + sin * r];
                o.line(&[p(76.0), p(98.0)], 10.0, YELLOW);
            }
            o.text("24°", [110.0, -20.0], 150.0, 0.13, INK);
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

pub fn card_at(s: &mut Stage, i: usize, spot: Spot) {
    let mut o = On { s, spot };
    for j in (1..=5).rev() {
        let more = 9.0 * f64::from(j);
        let size = CARD.map(|v| v + more);
        o.sheet([0.0, 14.0], size, 30.0 + more / 2.0, alpha(INK, 0.022));
    }
    let edge = if i == DATE { GREEN } else { PINK };
    o.sheet([0.0; 2], CARD.map(|v| v + 12.0), 40.0, edge);
    o.sheet([0.0; 2], CARD, 34.0, WHITE);
    scenery(&mut o, i);
    o.text(NAMES[i], [0.0, 150.0], 78.0, 0.125, INK);
    // Where it is from.
    let gray = blend(WHITE, INK, 0.28);
    o.line(&[[-86.0, 194.0], [86.0, 194.0]], 8.0, gray);
    // Its number on the way.
    if let Some(k) = TOUR.iter().position(|k| *k == i) {
        let m = [-CARD[0] / 2.0 + 14.0, -CARD[1] / 2.0 + 14.0];
        o.dot(m, 54.0, WHITE);
        o.dot(m, 46.0, GREEN);
        o.text(&(k + 1).to_string(), [m[0], m[1] + 24.0], 66.0, 0.15, WHITE);
    }
}
