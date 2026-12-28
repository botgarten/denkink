//! What is drawn on the paper: small drawings of a few lines, and the faces of those who are there.

use crate::draw::*;
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// A drawing around its middle, about 340 wide. The pen goes from line to line in this order.
pub struct Sketch {
    lines: Vec<Path>,
    /// Where each line begins and ends on the way of the pen, 0 to 1.
    spans: Vec<[f64; 2]>,
}

/// Where a drawing lies.
#[derive(Clone, Copy)]
pub struct Spot {
    pub at: P,
    pub angle: f64,
    pub size: f64,
}

impl Spot {
    pub fn on(&self, p: P) -> P {
        let q = turn(p.map(|v| v * self.size), self.angle);
        [q[0] + self.at[0], q[1] + self.at[1]]
    }

    pub fn toward(self, to: Spot, x: f64) -> Self {
        Self {
            at: mix(self.at, to.at, x),
            angle: lerp(self.angle, to.angle, x),
            size: lerp(self.size, to.size, x),
        }
    }
}

impl Sketch {
    fn new(lines: Vec<Path>) -> Self {
        // A hand is never quite steady.
        let lines: Vec<Path> = lines
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let n = ((length(l) / 9.0) as usize).max(2);
                let seed = k as f64 * 1.7;
                even(l, n)
                    .iter()
                    .map(|p| {
                        let w = |a: f64, b: f64| ((p[0] * a + p[1] * b) * 0.03 + seed).sin();
                        [p[0] + 2.2 * w(1.0, 1.6), p[1] + 2.2 * w(1.4, -1.0)]
                    })
                    .collect()
            })
            .collect();
        let mut at = 0.0;
        let mut spans = Vec::new();
        for (k, l) in lines.iter().enumerate() {
            if k > 0 {
                // The pen is lifted, which is quicker than drawing.
                at += 0.6 * far(lines[k - 1][lines[k - 1].len() - 1], l[0]);
            }
            let from = at;
            at += length(l);
            spans.push([from, at]);
        }
        for s in &mut spans {
            *s = s.map(|v| v / at);
        }
        Self { lines, spans }
    }

    /// `u`: how much of it is drawn. `soft_shadow`: as those who think along draw.
    pub fn draw(&self, s: &mut Stage, spot: Spot, width: f64, c: Color, u: f64, shadow: bool) {
        for pass in usize::from(!shadow)..2 {
            for (l, [from, to]) in self.lines.iter().zip(&self.spans) {
                let x = ((u - from) / (to - from)).clamp(0.0, 1.0);
                if x <= 0.0 {
                    continue;
                }
                let by = if pass == 0 { 9.0 * spot.size } else { 0.0 };
                let p: Path = part(l, 0.0, x)
                    .iter()
                    .map(|p| {
                        let q = spot.on(*p);
                        [q[0] + by, q[1] + by]
                    })
                    .collect();
                let c = if pass == 0 {
                    blend(PAPER, INK, 0.13 * c[3])
                } else {
                    c
                };
                s.line(&p, width * spot.size, c);
            }
        }
    }

    /// Where the pen is.
    pub fn tip(&self, u: f64) -> P {
        let u = u.clamp(0.0, 1.0);
        let k = self
            .spans
            .partition_point(|s| s[1] < u)
            .min(self.lines.len() - 1);
        let [from, to] = self.spans[k];
        if u < from {
            let before = &self.lines[k - 1];
            let x = (u - self.spans[k - 1][1]) / (from - self.spans[k - 1][1]);
            return mix(before[before.len() - 1], self.lines[k][0], x);
        }
        let q = part(&self.lines[k], 0.0, ((u - from) / (to - from)).max(1e-6));
        q.last().copied().unwrap_or(self.lines[k][0])
    }
}

fn arc(m: P, r: P, from: f64, long: f64) -> Path {
    ring(m, r, from * TAU, long * TAU)
}

/// The first seven belong to the plan, see `drawn` in world.rs.
pub const HEART: usize = 7;
pub const WAVE: usize = 8;

pub fn sketch(i: usize) -> &'static Sketch {
    static ALL: OnceLock<Vec<Sketch>> = OnceLock::new();
    &ALL.get_or_init(|| {
        vec![
            // A plane made of paper, and the way it came.
            Sketch::new(vec![
                through(
                    &[
                        [-250.0, 120.0],
                        [-190.0, 150.0],
                        [-130.0, 125.0],
                        [-85.0, 85.0],
                    ],
                    false,
                ),
                vec![
                    [170.0, -120.0],
                    [-150.0, -10.0],
                    [-40.0, 40.0],
                    [170.0, -120.0],
                    [40.0, 110.0],
                    [-10.0, 55.0],
                ],
                vec![[-40.0, 40.0], [-35.0, 118.0], [6.0, 74.0]],
            ]),
            // The tram.
            Sketch::new(vec![
                vec![
                    [-165.0, 80.0],
                    [-165.0, -80.0],
                    [165.0, -80.0],
                    [165.0, 80.0],
                    [-165.0, 80.0],
                ],
                vec![[-165.0, 18.0], [165.0, 18.0]],
                boxed([-98.0, -32.0], 66.0, 58.0),
                boxed([0.0, -32.0], 66.0, 58.0),
                boxed([98.0, -32.0], 66.0, 58.0),
                circle([-88.0, 100.0], 27.0),
                circle([88.0, 100.0], 27.0),
                vec![[-8.0, -80.0], [26.0, -132.0]],
                vec![[-30.0, -132.0], [82.0, -132.0]],
            ]),
            // A parasol at the sea, and the sun.
            Sketch::new(vec![
                arc([-30.0, 0.0], [135.0, 125.0], 0.5, 0.5),
                through(&[[105.0, 0.0], [60.0, -26.0], [15.0, 0.0]], false),
                through(&[[15.0, 0.0], [-30.0, -26.0], [-75.0, 0.0]], false),
                through(&[[-75.0, 0.0], [-120.0, -26.0], [-165.0, 0.0]], false),
                vec![[-30.0, -14.0], [-14.0, 135.0]],
                through(
                    &[
                        [-170.0, 135.0],
                        [-90.0, 122.0],
                        [-10.0, 138.0],
                        [80.0, 124.0],
                        [170.0, 136.0],
                    ],
                    false,
                ),
                circle([152.0, -112.0], 33.0),
            ]),
            // A fish.
            Sketch::new(vec![
                through(
                    &[
                        [80.0, 0.0],
                        [10.0, -72.0],
                        [-100.0, -58.0],
                        [-160.0, 0.0],
                        [-100.0, 58.0],
                        [10.0, 72.0],
                        [80.0, 0.0],
                    ],
                    false,
                ),
                vec![
                    [80.0, 0.0],
                    [160.0, -68.0],
                    [142.0, 0.0],
                    [160.0, 68.0],
                    [80.0, 0.0],
                ],
                circle([-104.0, -14.0], 9.0),
                arc([-70.0, 0.0], [28.0, 44.0], -0.2, 0.4),
                circle([-178.0, -64.0], 13.0),
                circle([-150.0, -108.0], 19.0),
            ]),
            // A small cake, still warm.
            Sketch::new(vec![
                arc([0.0, -10.0], [150.0, 52.0], 0.5, 1.0),
                vec![[-150.0, -6.0], [-104.0, 112.0]],
                through(&[[-104.0, 112.0], [0.0, 134.0], [104.0, 112.0]], false),
                vec![[104.0, 112.0], [150.0, -6.0]],
                vec![[-62.0, 52.0], [-46.0, 120.0]],
                vec![[0.0, 56.0], [0.0, 126.0]],
                vec![[62.0, 52.0], [46.0, 120.0]],
                circle([-52.0, -16.0], 11.0),
                circle([18.0, 6.0], 14.0),
                circle([64.0, -22.0], 9.0),
                through(
                    &[
                        [-30.0, -84.0],
                        [-46.0, -108.0],
                        [-26.0, -130.0],
                        [-40.0, -154.0],
                    ],
                    false,
                ),
                through(
                    &[
                        [34.0, -84.0],
                        [18.0, -108.0],
                        [38.0, -130.0],
                        [24.0, -154.0],
                    ],
                    false,
                ),
            ]),
            // A guitar.
            Sketch::new(vec![
                through(
                    &[
                        [0.0, -34.0],
                        [-34.0, -62.0],
                        [-84.0, -34.0],
                        [-98.0, 8.0],
                        [-152.0, 44.0],
                        [-142.0, 116.0],
                        [-64.0, 134.0],
                        [-24.0, 78.0],
                        [20.0, 62.0],
                        [42.0, 14.0],
                        [16.0, -18.0],
                    ],
                    false,
                ),
                circle([-52.0, 30.0], 24.0),
                vec![[0.0, -34.0], [112.0, -138.0]],
                vec![[16.0, -18.0], [128.0, -122.0]],
                vec![
                    [104.0, -146.0],
                    [138.0, -166.0],
                    [158.0, -142.0],
                    [136.0, -114.0],
                    [104.0, -146.0],
                ],
                vec![[-104.0, 82.0], [-76.0, 108.0]],
            ]),
            // Rain.
            Sketch::new(vec![
                through(
                    &[
                        [-120.0, 40.0],
                        [-160.0, 0.0],
                        [-118.0, -44.0],
                        [-72.0, -48.0],
                        [-20.0, -108.0],
                        [48.0, -70.0],
                        [62.0, -44.0],
                        [130.0, -44.0],
                        [150.0, 10.0],
                        [108.0, 42.0],
                        [-120.0, 40.0],
                    ],
                    false,
                ),
                vec![[-78.0, 76.0], [-104.0, 138.0]],
                vec![[0.0, 76.0], [-26.0, 138.0]],
                vec![[78.0, 76.0], [52.0, 138.0]],
            ]),
            Sketch::new(vec![through(
                &[
                    [0.0, 74.0],
                    [-82.0, -4.0],
                    [-68.0, -66.0],
                    [-18.0, -62.0],
                    [0.0, -26.0],
                    [18.0, -62.0],
                    [68.0, -66.0],
                    [82.0, -4.0],
                    [0.0, 74.0],
                ],
                false,
            )]),
            Sketch::new(vec![through(
                &[
                    [-170.0, 20.0],
                    [-120.0, -26.0],
                    [-70.0, 20.0],
                    [-20.0, -26.0],
                    [30.0, 20.0],
                    [80.0, -26.0],
                    [130.0, 20.0],
                    [170.0, -14.0],
                ],
                false,
            )]),
        ]
    })[i]
}

// --- Faces ---

/// Somebody in their seat: 0 is the person, 1 and 2 are the friends. `open`: the mouth, 0 to 1.
pub fn face(s: &mut Stage, who: usize, m: P, r: f64, c: Color, open: f64, t: f64) {
    if r < 1.0 {
        return;
    }
    let (skin, hair, back) = [
        (rgb(0xf2c09a), rgb(0x3a2a22), rgb(0xcfe0ff)),
        (rgb(0xc98a5e), rgb(0x241a1c), rgb(0xcdf3e1)),
        (rgb(0xffd9bd), rgb(0xc9622c), rgb(0xffe3c6)),
    ][who];
    let nod = 0.03 * (t * 5.0 + who as f64 * 2.0).sin() * (0.3 + open);
    let at = |x: f64, y: f64| [m[0] + x * r, m[1] + (y + nod) * r];
    s.dot([m[0], m[1] + 0.06 * r], 1.13 * r, alpha(INK, 0.08));
    s.dot(m, 1.08 * r, [1.0; 4]);
    s.dot(m, r, c);
    s.dot(m, 0.9 * r, back);
    // Hair behind the head.
    match who {
        0 => s.dot(at(0.0, -0.12), 0.63 * r, hair),
        1 => {
            s.dot(at(0.0, -0.62), 0.24 * r, hair);
            s.dot(at(0.0, -0.08), 0.64 * r, hair);
        }
        _ => {
            for k in 0..7 {
                let a = TAU * (0.5 + 0.5 * f64::from(k) / 6.0);
                s.dot(at(0.50 * a.cos(), -0.10 + 0.50 * a.sin()), 0.20 * r, hair);
            }
        }
    }
    s.dot(at(0.0, 0.10), 0.56 * r, skin);
    if who == 0 {
        // Its hair falls to one side.
        let p = through(
            &[at(-0.46, -0.16), at(-0.12, -0.42), at(0.40, -0.26)],
            false,
        );
        s.line(&p, 0.22 * r, hair);
    } else if who == 1 {
        let p = through(&[at(-0.44, -0.14), at(0.0, -0.44), at(0.44, -0.14)], false);
        s.line(&p, 0.16 * r, hair);
    }
    // Everybody blinks now and then.
    let blink = ((t * 0.43 + who as f64 * 0.37).fract() * 60.0 - 1.0)
        .abs()
        .min(1.0);
    for x in [-0.21, 0.21] {
        let h = 0.055 * blink;
        s.line(&[at(x, 0.06 - h), at(x, 0.06 + h)], 0.085 * r, INK);
    }
    if who == 2 {
        for x in [-0.21, 0.21] {
            s.line(&circle(at(x, 0.06), 0.155 * r), 0.035 * r, INK);
        }
        s.line(&[at(-0.055, 0.05), at(0.055, 0.05)], 0.035 * r, INK);
    }
    // A smile that opens.
    let w = 0.20 - 0.04 * open;
    let smile = through(&[at(-w, 0.32), at(0.0, 0.41), at(w, 0.32)], false);
    s.line(&smile, 0.055 * r, INK);
    if open > 0.05 {
        let low = through(
            &[at(-w, 0.32), at(0.0, 0.41 + 0.17 * open), at(w, 0.32)],
            false,
        );
        for k in 0..5 {
            let x = f64::from(k) / 4.0;
            let p: Path = smile
                .iter()
                .zip(&low)
                .map(|(a, b)| mix(*a, *b, x))
                .collect();
            s.line(&p, 0.055 * r, rgb(0x7a2436));
        }
        s.line(&low, 0.04 * r, INK);
        s.line(&smile, 0.04 * r, INK);
    }
}
