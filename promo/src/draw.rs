//! What the scenes draw with: lines, letters made of lines, sheets in space, and ways to move them.

use crate::font;
use crate::gpu::{H, Moment, One, W};
use std::collections::HashMap;
use std::f64::consts::TAU;

pub type P = [f64; 2];
pub type Path = Vec<P>;
pub type Color = [f64; 4];

pub const fn rgb(c: u32) -> Color {
    let part = [(c >> 16) & 255, (c >> 8) & 255, c & 255];
    [
        part[0] as f64 / 255.0,
        part[1] as f64 / 255.0,
        part[2] as f64 / 255.0,
        1.0,
    ]
}

pub const PAPER: Color = rgb(0xfafaf7);
pub const INK: Color = rgb(0x1f2a4a);
pub const NIGHT: Color = rgb(0x11131c);
pub const BLUE: Color = rgb(0x2676ff);
pub const YELLOW: Color = rgb(0xffd021);
pub const PINK: Color = rgb(0xff4d94);
pub const ORANGE: Color = rgb(0xff8a1e);
pub const GREEN: Color = rgb(0x18c077);
pub const VIOLET: Color = rgb(0x8a4bff);
pub const CYAN: Color = rgb(0x27cfe6);
pub const BRIGHT: [Color; 7] = [BLUE, YELLOW, PINK, GREEN, ORANGE, VIOLET, CYAN];

pub fn blend(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn alpha(c: Color, a: f64) -> Color {
    [c[0], c[1], c[2], c[3] * a.clamp(0.0, 1.0)]
}

// --- Time ---

/// 0 before `from`, 1 after `from + long`.
pub fn span(t: f64, from: f64, long: f64) -> f64 {
    ((t - from) / long).clamp(0.0, 1.0)
}

pub fn soft(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

pub fn out(x: f64) -> f64 {
    1.0 - (1.0 - x).powi(4)
}

pub fn into(x: f64) -> f64 {
    x.powi(4)
}

pub fn both(x: f64) -> f64 {
    if x < 0.5 {
        8.0 * x.powi(4)
    } else {
        1.0 - 8.0 * (1.0 - x).powi(4)
    }
}

/// Goes a little too far and comes back.
pub fn over(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let y = x - 1.0;
    1.0 + 2.9 * y * y * y + 1.9 * y * y
}

/// Swings around its goal. `t`: seconds since it was let go.
pub fn spring(t: f64, speed: f64, calm: f64) -> f64 {
    if t <= 0.0 {
        0.0
    } else {
        1.0 - (-t * calm).exp() * (t * speed).cos()
    }
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn mix(a: P, b: P, t: f64) -> P {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
}

pub fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn turn(p: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// The same number for the same `n`, 0 to 1.
pub fn dice(n: u64) -> f64 {
    let mut x = n.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5bf0_3635;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn dice2(n: u64) -> f64 {
    dice(n) * 2.0 - 1.0
}

// --- Paths ---

pub fn length(p: &[P]) -> f64 {
    p.windows(2).map(|w| far(w[0], w[1])).sum()
}

/// `n` places at even distances.
pub fn even(p: &[P], n: usize) -> Path {
    let whole = length(p);
    if p.len() < 2 || whole < 1e-9 {
        return vec![p.first().copied().unwrap_or_default(); n];
    }
    let (mut i, mut gone) = (0, 0.0);
    (0..n)
        .map(|k| {
            let to = whole * k as f64 / (n - 1).max(1) as f64;
            while i + 2 < p.len() && gone + far(p[i], p[i + 1]) < to {
                gone += far(p[i], p[i + 1]);
                i += 1;
            }
            let part = far(p[i], p[i + 1]).max(1e-12);
            mix(p[i], p[i + 1], ((to - gone) / part).clamp(0.0, 1.0))
        })
        .collect()
}

/// The part between two shares of the length.
pub fn part(p: &[P], from: f64, to: f64) -> Path {
    let whole = length(p);
    let (from, to) = (from.clamp(0.0, 1.0) * whole, to.clamp(0.0, 1.0) * whole);
    let mut out = Path::new();
    if to <= from || p.is_empty() {
        return out;
    }
    let mut gone = 0.0;
    for w in p.windows(2) {
        let long = far(w[0], w[1]);
        let (a, b) = (gone, gone + long);
        if b >= from && a <= to && long > 0.0 {
            if out.is_empty() {
                out.push(mix(w[0], w[1], ((from - a) / long).clamp(0.0, 1.0)));
            }
            out.push(mix(w[0], w[1], ((to - a) / long).clamp(0.0, 1.0)));
        }
        gone = b;
    }
    out
}

/// A smooth line through some places.
pub fn through(p: &[P], closed: bool) -> Path {
    let n = p.len() as i64;
    let at = |i: i64| {
        if closed {
            p[i.rem_euclid(n) as usize]
        } else {
            p[i.clamp(0, n - 1) as usize]
        }
    };
    let mut out = vec![p[0]];
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 1..=14 {
            let t = f64::from(k) / 14.0;
            let (t2, t3) = (t * t, t * t * t);
            out.push([0, 1].map(|j| {
                0.5 * (2.0 * b[j]
                    + (c[j] - a[j]) * t
                    + (2.0 * a[j] - 5.0 * b[j] + 4.0 * c[j] - d[j]) * t2
                    + (3.0 * b[j] - a[j] - 3.0 * c[j] + d[j]) * t3)
            }));
        }
    }
    out
}

pub fn ring(m: P, r: P, from: f64, long: f64) -> Path {
    (0..=64)
        .map(|i| {
            let a = from + long * f64::from(i) / 64.0;
            [m[0] + r[0] * a.cos(), m[1] + r[1] * a.sin()]
        })
        .collect()
}

pub fn circle(m: P, r: f64) -> Path {
    ring(m, [r, r], -TAU / 4.0, TAU)
}

pub fn polygon(m: P, r: f64, n: usize, angle: f64) -> Path {
    (0..=n)
        .map(|i| {
            let (s, c) = (angle + TAU * i as f64 / n as f64).sin_cos();
            [m[0] + r * s, m[1] - r * c]
        })
        .collect()
}

pub fn star(m: P, r: f64, angle: f64) -> Path {
    (0..=10)
        .map(|i| {
            let (s, c) = (angle + TAU * f64::from(i) / 10.0).sin_cos();
            let r = if i % 2 == 0 { r * 1.12 } else { r * 0.5 };
            [m[0] + r * s, m[1] - r * c]
        })
        .collect()
}

pub fn heart(m: P, r: f64) -> Path {
    (0..=64)
        .map(|i| {
            let a = TAU * f64::from(i) / 64.0;
            let x = 16.0 * a.sin().powi(3);
            let y =
                13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
            [m[0] + x * r / 15.0, m[1] - (y + 2.0) * r / 15.0]
        })
        .collect()
}

pub fn boxed(m: P, w: f64, h: f64) -> Path {
    let (x, y) = (w / 2.0, h / 2.0);
    [[-x, -y], [x, -y], [x, y], [-x, y], [-x, -y]]
        .map(|p| [p[0] + m[0], p[1] + m[1]])
        .to_vec()
}

/// Lines across the inside of a closed shape, as with a pen. `t`: how many are there, 0 to 1.
pub fn hatch(p: &[P], gap: f64, angle: f64, t: f64) -> Vec<Path> {
    let q: Path = p.iter().map(|p| turn(*p, -angle)).collect();
    let low = q.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
    let high = q.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    let mut out = Vec::new();
    let n = ((high - low) / gap) as usize;
    for i in 1..=n {
        let x = i as f64 / (n + 1) as f64;
        let u = ((t * 1.6 - x) / 0.6).clamp(0.0, 1.0);
        if u <= 0.0 {
            break;
        }
        let y = low + i as f64 * gap;
        let mut cuts: Vec<f64> = q
            .windows(2)
            .filter(|w| (w[0][1] > y) != (w[1][1] > y))
            .map(|w| lerp(w[0][0], w[1][0], (y - w[0][1]) / (w[1][1] - w[0][1])))
            .collect();
        cuts.sort_by(f64::total_cmp);
        for c in cuts.chunks_exact(2) {
            if c[1] - c[0] > gap {
                let to = lerp(c[0] + gap * 0.5, c[1] - gap * 0.5, u);
                out.push(vec![
                    turn([c[0] + gap * 0.5, y], angle),
                    turn([to, y], angle),
                ]);
            }
        }
    }
    out
}

/// One line becomes another. `curl` lets it swing on its way.
pub fn morph(a: &[P], b: &[P], t: f64, curl: f64) -> Path {
    const N: usize = 72;
    let (a, b) = (even(a, N), even(b, N));
    let middle = |p: &Path| {
        let s = p.iter().fold([0.0; 2], |s, q| [s[0] + q[0], s[1] + q[1]]);
        s.map(|v| v / N as f64)
    };
    let (ma, mb) = (middle(&a), middle(&b));
    let m = mix(ma, mb, t);
    let bend = curl * (t * TAU / 2.0).sin();
    (0..N)
        .map(|i| {
            let p = mix(
                [a[i][0] - ma[0], a[i][1] - ma[1]],
                [b[i][0] - mb[0], b[i][1] - mb[1]],
                t,
            );
            let p = turn(p, bend);
            [p[0] + m[0], p[1] + m[1]]
        })
        .collect()
}

// --- Letters ---

/// Lines of a text, each with the number of its letter. The letters are 1 high, the text begins at 0.
#[derive(Clone, Default)]
pub struct Text {
    pub lines: Vec<(usize, Path)>,
    pub emojis: Vec<(usize, String, [P; 4])>,
    /// Middle of each letter, and how wide it is.
    pub letters: Vec<P>,
    pub wide: f64,
}

/// The app's own letters. `apart`: more room between them.
pub fn text(s: &str, apart: f64) -> Text {
    use unicode_segmentation::UnicodeSegmentation as _;
    let mut out = Text::default();
    let mut x = 0.0;
    for (n, g) in s.graphemes(true).enumerate() {
        let l = font::Layout::new(g, 0.0);
        for line in &l.lines {
            if let Some(e) = &line.emoji {
                let c = [0, 1, 2, 3].map(|i| [line.points[i][0] + x, line.points[i][1]]);
                out.emojis.push((n, e.to_string(), c));
                continue;
            }
            let mut path = vec![line.points[0]];
            for i in 0..line.points.len() - 1 {
                let (a, b) = (line.points[i], line.points[i + 1]);
                let (h, k) = (line.handles[i], line.handles[i + 1]);
                let q = [a, [a[0] + h[2], a[1] + h[3]], [b[0] + k[0], b[1] + k[1]], b];
                let bent = far(q[0], q[1]) + far(q[1], q[2]) + far(q[2], q[3]) > far(a, b) * 1.001;
                let n = if bent { 14 } else { 1 };
                for k in 1..=n {
                    let t = f64::from(k) / f64::from(n);
                    let u = 1.0 - t;
                    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    path.push([0, 1].map(|j| (0..4).map(|m| w[m] * q[m][j]).sum()));
                }
            }
            path.iter_mut().for_each(|p| p[0] += x);
            out.lines.push((n, path));
        }
        let w = l.size[0];
        out.letters.push([x + w / 2.0, w]);
        x += w + apart;
    }
    out.wide = x - apart;
    out
}

/// Where a letter is put: moved, turned and scaled around its middle.
#[derive(Clone, Copy)]
pub struct Put {
    pub by: P,
    pub angle: f64,
    pub size: P,
}

impl Default for Put {
    fn default() -> Self {
        Self {
            by: [0.0; 2],
            angle: 0.0,
            size: [1.0; 2],
        }
    }
}

// --- The stage ---

#[derive(Clone, Copy)]
pub struct Cam {
    pub at: P,
    pub zoom: f64,
    pub angle: f64,
    pub shake: P,
}

impl Default for Cam {
    fn default() -> Self {
        Self {
            at: [0.0; 2],
            zoom: 1.0,
            angle: 0.0,
            shake: [0.0; 2],
        }
    }
}

impl Cam {
    pub fn px(&self, p: P) -> P {
        let q = turn(
            [p[0] - self.at[0], p[1] - self.at[1]].map(|v| v * self.zoom),
            self.angle,
        );
        [
            q[0] + f64::from(W) / 2.0 + self.shake[0],
            q[1] + f64::from(H) / 2.0 + self.shake[1],
        ]
    }
}

/// Pictures by name: where they are in the atlas, 0 to 1, and their size.
pub type Atlas = HashMap<String, ([f32; 4], [f64; 2])>;

pub struct Stage<'a> {
    pub cam: Cam,
    pub back: Color,
    pub all: Vec<One>,
    pub atlas: &'a Atlas,
}

fn small(c: Color) -> [f32; 4] {
    c.map(|v| v as f32)
}

impl<'a> Stage<'a> {
    pub fn new(atlas: &'a Atlas) -> Self {
        Self {
            cam: Cam::default(),
            back: PAPER,
            all: Vec::new(),
            atlas,
        }
    }

    pub fn moment(self) -> Moment {
        Moment {
            back: [0, 1, 2].map(|i| self.back[i] as f32),
            all: self.all,
        }
    }

    fn put(&mut self, a: P, b: P, r: [f64; 2], c: Color, kind: f32) {
        let big = r[0].max(r[1]) * if kind > 2.5 { 3.2 } else { 1.0 } + 2.0;
        let (w, h) = (f64::from(W), f64::from(H));
        let seen = a[0].max(b[0]) > -big
            && a[0].min(b[0]) < w + big
            && a[1].max(b[1]) > -big
            && a[1].min(b[1]) < h + big;
        if !seen || c[3] <= 0.0 || r[0].max(r[1]) <= 0.0 {
            return;
        }
        let p = |p: P| p.map(|v| v as f32);
        self.all.push(One {
            p: [p(a), p(b), [0.0; 2], [0.0; 2]],
            w: [1.0; 4],
            data: [r[0] as f32, r[1] as f32, 0.0, kind],
            color: small(c),
            uv: [0.0; 4],
        });
    }

    pub fn line(&mut self, p: &[P], width: f64, c: Color) {
        let r = width * self.cam.zoom / 2.0;
        let mut last: Option<P> = None;
        for q in p {
            let q = self.cam.px(*q);
            match last {
                Some(l) if far(l, q) < 0.3 => continue,
                Some(l) => self.put(l, q, [r, r], c, 0.0),
                None if p.len() == 1 => self.put(q, q, [r, r], c, 0.0),
                None => {}
            }
            last = Some(q);
        }
        // Too short to be seen as a line, it is a dot.
        if let (Some(l), Some(f)) = (last, p.first())
            && p.len() > 1
            && far(l, self.cam.px(*f)) < 0.3
        {
            self.put(l, l, [r, r], c, 0.0);
        }
    }

    /// Its width goes from `a` to `b`.
    pub fn taper(&mut self, p: &[P], a: f64, b: f64, c: Color) {
        let whole = length(p).max(1e-9);
        let mut gone = 0.0;
        for w in p.windows(2) {
            let next = gone + far(w[0], w[1]);
            let r = [gone, next].map(|g| lerp(a, b, g / whole) * self.cam.zoom / 2.0);
            let (x, y) = (self.cam.px(w[0]), self.cam.px(w[1]));
            self.put(x, y, r, c, 0.0);
            gone = next;
        }
    }

    pub fn dot(&mut self, p: P, r: f64, c: Color) {
        let q = self.cam.px(p);
        let r = r * self.cam.zoom;
        self.put(q, q, [r, r], c, 0.0);
    }

    /// Light, which only adds.
    pub fn glow(&mut self, p: P, r: f64, c: Color) {
        let q = self.cam.px(p);
        let r = r * self.cam.zoom;
        self.put(q, q, [r, r], c, 3.0);
    }

    pub fn glow_line(&mut self, p: &[P], width: f64, c: Color) {
        let r = width * self.cam.zoom / 2.0;
        // Few and long parts: where they overlap it is brighter.
        let n = (length(p) * self.cam.zoom / (r * 2.2).max(6.0))
            .ceil()
            .clamp(1.0, 400.0);
        for q in even(p, n as usize + 1) {
            let q = self.cam.px(q);
            self.put(q, q, [r, r], c, 3.0);
        }
    }

    /// Four corners on the screen, clockwise, each with how far away it is.
    pub fn sheet(
        &mut self,
        c: [(P, f64); 4],
        size: P,
        round: f64,
        color: Color,
        picture: Option<&str>,
    ) {
        let uv = match picture {
            Some(n) => match self.atlas.get(n) {
                Some(a) => a.0,
                None => return,
            },
            None => [0.0; 4],
        };
        self.all.push(One {
            p: c.map(|c| c.0.map(|v| v as f32)),
            w: c.map(|c| c.1 as f32),
            data: [
                size[0] as f32,
                size[1] as f32,
                round as f32,
                if picture.is_some() { 2.0 } else { 1.0 },
            ],
            color: small(color),
            uv,
        });
    }

    pub fn picture(&mut self, name: &str, middle: P, size: P, angle: f64, c: Color) {
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|q| {
            let q = turn([q[0] * size[0], q[1] * size[1]], angle);
            (self.cam.px([middle[0] + q[0], middle[1] + q[1]]), 1.0)
        });
        self.sheet(corners, size, 0.0, c, Some(name));
    }

    pub fn panel(&mut self, middle: P, size: P, round: f64, c: Color) {
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|q| {
            (
                self.cam
                    .px([middle[0] + q[0] * size[0], middle[1] + q[1] * size[1]]),
                1.0,
            )
        });
        self.sheet(corners, size, round, c, None);
    }

    /// A text whose middle is at `at`. `f` puts each letter: its number and its share of the way.
    pub fn write(
        &mut self,
        t: &Text,
        at: P,
        size: f64,
        weight: f64,
        c: impl Fn(usize) -> Color,
        f: impl Fn(usize) -> Put,
    ) {
        let left = at[0] - t.wide * size / 2.0;
        let place = |n: usize, p: P| {
            let u = f(n);
            // Around the middle of the letter, at half its height.
            let m = [t.letters[n][0], -0.35];
            let q = [(p[0] - m[0]) * u.size[0], (p[1] - m[1]) * u.size[1]];
            let q = turn(q, u.angle);
            [
                left + (q[0] + m[0]) * size + u.by[0],
                at[1] + (q[1] + m[1]) * size + u.by[1],
            ]
        };
        for (n, line) in &t.lines {
            let u = f(*n);
            let s = (u.size[0].abs() * u.size[1].abs()).sqrt();
            if s < 0.01 {
                continue;
            }
            let p: Path = line.iter().map(|p| place(*n, *p)).collect();
            self.line(&p, weight * size * s, c(*n));
        }
        for (n, name, corners) in &t.emojis {
            let q = corners.map(|p| (self.cam.px(place(*n, p)), 1.0));
            self.sheet(q, [1.0, 1.0], 0.0, [1.0, 1.0, 1.0, c(*n)[3]], Some(name));
        }
    }

    /// Written by hand from left to right. `t`: 0 to 1.
    pub fn hand(&mut self, text: &Text, at: P, size: f64, weight: f64, c: Color, t: f64) {
        self.hand_in(text, at, size, weight, |_| c, t);
    }

    /// The same with a color for each letter.
    pub fn hand_in(
        &mut self,
        text: &Text,
        at: P,
        size: f64,
        weight: f64,
        c: impl Fn(usize) -> Color,
        t: f64,
    ) {
        let left = at[0] - text.wide * size / 2.0;
        let n = text.lines.len() as f64;
        for (i, (letter, line)) in text.lines.iter().enumerate() {
            // Two or three lines at a time.
            let x = ((t * (n + 2.5) - i as f64) / 2.5).clamp(0.0, 1.0);
            if x <= 0.0 {
                continue;
            }
            let p: Path = line
                .iter()
                .map(|p| [left + p[0] * size, at[1] + p[1] * size])
                .collect();
            self.line(&part(&p, 0.0, soft(x)), weight * size, c(*letter));
        }
    }
}
