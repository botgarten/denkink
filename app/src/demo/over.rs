//! What Rune shows over the canvas, painted into a picture of it: pointers with names, who sits at the table, what is
//! new, and the words of the film.

use crate::board::Scene;
use crate::brand::{BLUE, INK, PAPER, PENS};
use crate::font::{Layout, Line, WIDTH};

type P = [f64; 2];
type Rgb = [u8; 3];

pub struct Picture {
    pub rgba: Vec<u8>,
    pub size: [usize; 2],
}

/// The way of a line of a letter, close enough that nobody sees the corners.
pub fn way(l: &Line) -> Vec<P> {
    let mut all = Vec::new();
    for i in 1..l.points.len() {
        let (a, b) = (l.points[i - 1], l.points[i]);
        let out = l.handles.get(i - 1).map_or([0.0; 2], |h| [h[2], h[3]]);
        let back = l.handles.get(i).map_or([0.0; 2], |h| [h[0], h[1]]);
        let straight = out == [0.0; 2] && back == [0.0; 2];
        let n = if straight { 1 } else { 10 };
        if i == 1 {
            all.push(a);
        }
        for k in 1..=n {
            let t = f64::from(k) / f64::from(n);
            let u = 1.0 - t;
            all.push([0, 1].map(|j| {
                u * u * u * a[j]
                    + 3.0 * u * u * t * (a[j] + out[j])
                    + 3.0 * u * t * t * (b[j] + back[j])
                    + t * t * t * b[j]
            }));
        }
    }
    all
}

fn segment(p: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let long = d[0] * d[0] + d[1] * d[1];
    let t = if long > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

fn between(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| (f64::from(a[i]) + (f64::from(b[i]) - f64::from(a[i])) * t).round() as u8)
}

impl Picture {
    /// Paints where `far` is below 0, in pixels, inside of a box and a little around it.
    fn fill(
        &mut self,
        [x, y, right, bottom]: [f64; 4],
        c: Rgb,
        alpha: f64,
        far: impl Fn(P) -> f64,
    ) {
        let area = [
            x.floor() - 1.0,
            y.floor() - 1.0,
            right.ceil() + 1.0,
            bottom.ceil() + 1.0,
        ];
        self.only(area, c, alpha, far);
    }

    /// As `fill`, but only these pixels.
    fn only(&mut self, area: [f64; 4], c: Rgb, alpha: f64, far: impl Fn(P) -> f64) {
        if alpha <= 0.0 {
            return;
        }
        let [x0, y0, x1, y1] =
            [0, 1, 2, 3].map(|i| (area[i].max(0.0) as usize).min(self.size[i % 2]));
        for row in y0..y1 {
            for col in x0..x1 {
                let there = 0.5 - far([col as f64 + 0.5, row as f64 + 0.5]);
                let a = there.clamp(0.0, 1.0) * alpha;
                if a <= 0.0 {
                    continue;
                }
                let at = (row * self.size[0] + col) * 4;
                for (v, c) in self.rgba[at..at + 3].iter_mut().zip(c) {
                    *v = (f64::from(*v) * (1.0 - a) + f64::from(c) * a).round() as u8;
                }
            }
        }
    }

    pub fn veil(&mut self, c: Rgb, alpha: f64) {
        let [w, h] = self.size.map(|v| v as f64);
        self.fill([0.0, 0.0, w, h], c, alpha, |_| -1.0);
    }

    fn corner(p: P, [x, y, w, h]: [f64; 4], round: f64) -> f64 {
        let half = [w / 2.0, h / 2.0];
        let q = [
            (p[0] - x - half[0]).abs() - half[0] + round,
            (p[1] - y - half[1]).abs() - half[1] + round,
        ];
        q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - round
    }

    pub fn tile(&mut self, b: [f64; 4], round: f64, c: Rgb, alpha: f64) {
        let area = [b[0], b[1], b[0] + b[2], b[1] + b[3]];
        self.fill(area, c, alpha, |p| Self::corner(p, b, round));
    }

    /// Only the edge of it.
    pub fn edge(&mut self, b: [f64; 4], round: f64, wide: f64, c: Rgb, alpha: f64) {
        let [x, y, r, d] = [b[0], b[1], b[0] + b[2], b[1] + b[3]];
        let line = |p: P| Self::corner(p, b, round).abs() - wide / 2.0;
        // The middle would cost much and show nothing.
        let (out, k) = (wide.ceil() + 1.0, (round + wide).ceil());
        let [x0, y0, x1, y1] = [
            (x - out).floor(),
            (y - out).floor(),
            (r + out).ceil(),
            (d + out).ceil(),
        ];
        let (top, low) = ((y + k).ceil().min(y1), (d - k).floor().max((y + k).ceil()));
        for area in [
            [x0, y0, x1, top],
            [x0, low.min(y1), x1, y1],
            [x0, top, (x + k).ceil(), low],
            [(r - k).floor().max((x + k).ceil()), top, x1, low],
        ] {
            self.only(area, c, alpha, line);
        }
    }

    pub fn line(&mut self, way: &[P], wide: f64, c: Rgb, alpha: f64) {
        let far = |i: usize, f: fn(f64, f64) -> f64| way.iter().map(|p| p[i]).reduce(f).unwrap();
        if way.is_empty() {
            return;
        }
        let area = [
            far(0, f64::min) - wide,
            far(1, f64::min) - wide,
            far(0, f64::max) + wide,
            far(1, f64::max) + wide,
        ];
        self.fill(area, c, alpha, |p| {
            let all = way.windows(2).map(|w| segment(p, w[0], w[1]));
            all.fold(f64::MAX, f64::min) - wide / 2.0
        });
    }

    /// `at`: where its first line stands. `bold`: how much wider than usual its lines are.
    pub fn text(&mut self, text: &str, at: P, em: f64, bold: f64, c: Rgb, alpha: f64) {
        for l in &Layout::new(text, 0.0).lines {
            let w = way(l);
            let w: Vec<P> = w
                .iter()
                .map(|p| [at[0] + p[0] * em, at[1] + p[1] * em])
                .collect();
            self.line(&w, WIDTH * em * bold, c, alpha);
        }
    }

    pub fn text_middle(&mut self, text: &str, at: P, em: f64, bold: f64, c: Rgb, alpha: f64) {
        let wide = Layout::new(text, 0.0).size[0] * em;
        self.text(text, [at[0] - wide / 2.0, at[1]], em, bold, c, alpha);
    }

    /// The arrow of a pointer whose tip is at `at`.
    pub fn arrow(&mut self, at: P, scale: f64, c: Rgb, edge: Rgb, alpha: f64) {
        const SHAPE: [P; 4] = [[0.0, 0.0], [14.5, 5.7], [8.1, 8.1], [5.7, 14.5]];
        let s: Vec<P> = SHAPE
            .iter()
            .map(|p| [at[0] + p[0] * scale, at[1] + p[1] * scale])
            .collect();
        let far = |p: P| {
            let (mut near, mut inside) = (f64::MAX, false);
            for i in 0..4 {
                let (a, b) = (s[i], s[(i + 1) % 4]);
                near = near.min(segment(p, a, b));
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                {
                    inside = !inside;
                }
            }
            if inside { -near } else { near }
        };
        let m = 3.0 * scale;
        let area = [
            at[0] - m,
            at[1] - m,
            at[0] + 15.0 * scale + m,
            at[1] + 15.0 * scale + m,
        ];
        self.fill(area, edge, alpha, |p| far(p) - 1.6 * scale);
        self.fill(area, c, alpha, far);
    }

    /// Everything that the window shows of others. `points`: pixels of one point.
    pub fn others(&mut self, s: &Scene, points: f64, dusk: f64) {
        let paper = between([255; 3], [30, 33, 45], dusk);
        let ink = between(INK, [226, 230, 242], dusk);
        let pen = |c: usize| between(PENS[c], PENS[c].map(|v| v + (255 - v) / 8), dusk);
        if let Some([x, y, w, h]) = s.table {
            let b = [x, y, w, h].map(f64::from);
            self.edge(b, 14.0 * points, 1.5 * points, BLUE, 0.35);
            let names: Vec<&str> = s
                .seats
                .iter()
                .filter(|s| s.agent)
                .map(|s| s.name.as_str())
                .collect();
            let name = if names.is_empty() {
                "Table, no agent here yet".into()
            } else {
                format!("Table with {}", names.join(", "))
            };
            let at = [b[0] + 12.0 * points, b[1] - 7.0 * points];
            self.text(&name, at, 12.5 * points, 1.2, BLUE, 1.0);
        }
        for w in &s.words {
            let c = if w.heard {
                between([104, 111, 134], [160, 166, 185], dusk)
            } else {
                BLUE
            };
            let at = [f64::from(w.at[0]) + 4.0, f64::from(w.at[1]) + 17.0 * points];
            self.text(&w.text, at, 12.5 * points, 1.2, c, 1.0);
        }
        for ([x, y, w, h], c, left) in &s.shines {
            let [x, y, w, h] = [*x, *y, *w, *h].map(f64::from);
            let r = 6.0 * points;
            let b = [x - r, y - r, w + 2.0 * r, h + 2.0 * r];
            self.edge(b, 9.0 * points, 1.8 * points, pen(*c), f64::from(*left));
        }
        for t in &s.tags {
            let (at, there) = (t.at.map(f64::from), f64::from(t.there));
            let c = pen(t.color);
            self.arrow(at, 1.15 * points, c, paper, there);
            let em = 12.5 * points;
            let wide = Layout::new(&t.name, 0.0).size[0] * em;
            let b = [
                at[0] + 13.0 * points,
                at[1] + 16.0 * points,
                wide + 14.0 * points,
                21.0 * points,
            ];
            self.tile(b, 5.0 * points, c, there);
            self.text(
                &t.name,
                [b[0] + 7.0 * points, b[1] + 15.0 * points],
                em,
                1.45,
                PAPER,
                there,
            );
        }
        let seat = 30.0 * points;
        for (i, one) in s.seats.iter().enumerate() {
            let left = (s.seats.len() - i) as f64;
            let x = self.size[0] as f64 - 22.0 * points - left * (seat + 8.0 * points);
            let b = [x, 20.0 * points, seat, seat];
            self.tile(
                [b[0], b[1] + 1.5 * points, seat, seat],
                8.0 * points,
                ink,
                0.12,
            );
            self.tile(b, 8.0 * points, pen(one.color), 1.0);
            let first = one
                .name
                .chars()
                .take(1)
                .flat_map(char::to_uppercase)
                .collect::<String>();
            let at = [x + seat / 2.0, b[1] + seat * 0.66];
            self.text_middle(&first, at, 15.0 * points, 1.5, PAPER, 1.0);
        }
    }

    /// A few words of the film at the lower edge.
    pub fn caption(&mut self, words: &str, there: f64, dusk: f64) {
        let em = 36.0;
        let wide = Layout::new(words, 0.0).size[0] * em;
        let [w, h] = self.size.map(|v| v as f64);
        let y = h - 116.0 + 14.0 * (1.0 - there);
        let b = [(w - wide) / 2.0 - 34.0, y, wide + 68.0, 72.0];
        self.tile(b, 36.0, between(INK, [240, 242, 250], dusk), 0.94 * there);
        let c = between(PAPER, INK, dusk);
        self.text(words, [b[0] + 34.0, y + 48.0], em, 1.15, c, there);
    }
}
