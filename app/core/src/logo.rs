//! The logo and the name, as in the film.
//!
//! The name is written in the app's own letters: "Denk" in ink and "ink" in blue.

use crate::font::Layout;
use crate::skin::Skin;
use bench_core::{Id, Stroke, curve};
use rune::tok::type_;
use rune::{Color, El, VectorScene, VectorShape, VectorStroke, canvas_vector, col, el, text};
use std::fmt::Write as _;

type P = [f64; 2];

// --- The logo: a line, and the ring of the pen at its end ---

/// All for a tile whose side is 1, seen from its middle, y down. Bezier curves: where the line is, and
/// between that the handles.
const WAVE: [P; 10] = [
    [-0.348, 0.256],
    [-0.275, 0.064],
    [-0.231, -0.124],
    [-0.153, -0.124],
    [-0.066, -0.124],
    [0.007, 0.169],
    [0.097, 0.169],
    [0.185, 0.169],
    [0.243, -0.015],
    [0.292, -0.167],
];
pub const LINE: f64 = 0.089;
pub const RING: [f64; 2] = [0.107, 0.021];
pub const CORNER: f64 = 0.243;

pub fn wave() -> Vec<[P; 4]> {
    let at = |i: usize| [0, 1, 2, 3].map(|k| WAVE[i + k]);
    [0, 3, 6].map(at).to_vec()
}

fn on(c: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|i| (0..4).map(|j| k[j] * c[j][i]).sum())
}

/// Where the line is after this share of its length.
pub fn tip(line: &[[P; 4]], share: f64) -> P {
    const STEPS: usize = 24;
    let mut all = vec![line[0][0]];
    for c in line {
        all.extend((1..=STEPS).map(|k| on(c, k as f64 / STEPS as f64)));
    }
    let long = |w: &[P]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let mut left = all.windows(2).map(long).sum::<f64>() * share;
    for w in all.windows(2) {
        let l = long(w);
        if left <= l {
            let t = left / l;
            return [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
        }
        left -= l;
    }
    all[all.len() - 1]
}

/// For SVG, moved and scaled.
fn path(line: &[[P; 4]], at: P, size: f64) -> String {
    let p = |p: P| [at[0] + p[0] * size, at[1] + p[1] * size];
    let [x, y] = p(line[0][0]);
    let mut out = format!("M{x:.2} {y:.2}");
    for c in line {
        let [from, a, b, c] = c.map(p);
        let (x, y) = (c[0] - from[0], c[1] - from[1]);
        let off = |q: P| ((q[0] - from[0]) * y - (q[1] - from[1]) * x).abs();
        if off(a).max(off(b)) < 1e-3 * x.hypot(y) {
            // Curves are drawn in pieces, whose ends would be seen on a straight edge.
            let _ = write!(out, " L{:.2} {:.2}", c[0], c[1]);
            continue;
        }
        let _ = write!(
            out,
            " C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
            a[0], a[1], b[0], b[1], c[0], c[1]
        );
    }
    out
}

/// One line, of which this share is there. Nothing at all does not leave a dot.
fn drawn(scene: VectorScene, d: &str, c: Color, width: f64, share: f64) -> VectorScene {
    if share <= 0.0 {
        return scene;
    }
    let stroke = VectorStroke::new(c, width as f32).trim_end(share.min(1.0) as f32);
    scene.shape(VectorShape::svg(d).stroke(stroke))
}

fn logo(scene: VectorScene, at: P, size: f64, ink: Color, share: f64) -> VectorScene {
    let line = wave();
    let scene = drawn(scene, &path(&line, at, size), ink, LINE * size, share);
    if share <= 0.0 {
        return scene;
    }
    let [x, y] = tip(&line, share.min(1.0));
    let ring = [at[0] + x * size, at[1] + y * size].map(|v| v as f32);
    let ring = VectorShape::circle(ring, (RING[0] * size) as f32);
    scene.shape(ring.stroke(VectorStroke::new(ink, (RING[1] * size) as f32)))
}

fn tile(size: f64, skin: Skin) -> El {
    el().size(size as f32, size as f32)
        .radius((size * CORNER) as f32)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow((size * 0.04) as f32, (size * 0.18) as f32, skin.shade())
}

// --- Words in the app's letters ---

struct Words<'a> {
    parts: &'a [(&'a str, Color)],
    /// Height of the letters, and of that the width of their lines and what is added between them.
    em: f64,
    bold: f64,
    apart: f64,
}

impl Words<'_> {
    fn letters(&self) -> impl Iterator<Item = (Layout, Color)> {
        let all = self.parts.iter();
        all.flat_map(|(s, c)| s.chars().map(|l| (Layout::new(&l.to_string(), 0.0), *c)))
    }

    fn wide(&self) -> f64 {
        let all: f64 = self.letters().map(|l| l.0.size[0] + self.apart).sum();
        (all - self.apart) * self.em
    }

    /// `at`: where the first letter begins and what it stands on. `share`: so much is written.
    fn write(&self, mut scene: VectorScene, at: P, share: f64) -> VectorScene {
        let count: usize = self.letters().map(|l| l.0.lines.len()).sum();
        let (mut x, mut i) = (at[0], 0);
        for (letter, c) in self.letters() {
            for l in &letter.lines {
                let s = Stroke {
                    points: l.points.iter().map(|p| p.map(|v| v as f32)).collect(),
                    width: 1.0,
                    color: [0; 4],
                    pressure: Vec::new(),
                    curve: true,
                    handles: l.handles.iter().map(|h| h.map(|v| v as f32)).collect(),
                    id: Id::NONE,
                    extra: None,
                };
                let line: Vec<_> = (0..s.points.len() - 1)
                    .map(|i| curve::cubic(&s, i))
                    .collect();
                let d = path(&line, [x, at[1]], self.em);
                let there = share * count as f64 - i as f64;
                scene = drawn(scene, &d, c, self.bold * self.em, there);
                i += 1;
            }
            x += (letter.size[0] + self.apart) * self.em;
        }
        scene
    }
}

fn name(skin: Skin) -> [(&'static str, Color); 2] {
    [("Denk", skin.ink()), ("ink", skin.accent())]
}

/// The logo and the name beside it, for the top of a page.
pub fn head(skin: Skin) -> El {
    const TILE: f64 = 34.0;
    const APART: f64 = 12.0;
    let parts = name(skin);
    let words = Words {
        parts: &parts,
        em: 28.0,
        bold: 0.14,
        apart: 0.05,
    };
    let wide = TILE + APART + words.wide() + 2.0;
    let scene = VectorScene::new(wide as f32, TILE as f32);
    let scene = logo(scene, [TILE / 2.0; 2], TILE, skin.ink(), 1.0);
    let scene = words.write(scene, [TILE + APART, 27.0], 1.0);
    el().size(wide as f32, TILE as f32)
        .label("Denkink")
        .child(tile(TILE, skin).absolute(0.0, 0.0))
        .child(
            canvas_vector(&scene, 0.0)
                .absolute(0.0, 0.0)
                .size(wide as f32, TILE as f32),
        )
}

// --- On paper with nothing on it ---

/// Seconds until everything is there.
pub const HELLO: f64 = 1.7;

/// The logo draws itself, and the name writes itself below it. `t`: seconds since it began.
/// The pointer goes through it.
pub fn hello(window: [f32; 2], skin: Skin, t: f64) -> El {
    const SIZE: P = [460.0, 236.0];
    const TILE: f64 = 104.0;
    let span = |from: f64, long: f64| crate::soft::ease((t - from) / long);
    let middle = SIZE[0] / 2.0;
    let scene = VectorScene::new(SIZE[0] as f32, SIZE[1] as f32);
    let mut scene = logo(
        scene,
        [middle, TILE / 2.0],
        TILE,
        skin.ink(),
        span(0.1, 0.65),
    );
    let (parts, quiet) = (name(skin), skin.pale());
    let blue = skin.accent();
    let line = [
        ("Th", quiet),
        ("ink", blue),
        (" in ", quiet),
        ("ink", blue),
        (". Without edges.", quiet),
    ];
    let words = Words {
        parts: &parts,
        em: 56.0,
        bold: 0.14,
        apart: 0.05,
    };
    let left = middle - words.wide() / 2.0;
    scene = words.write(scene, [left, 180.0], span(0.45, 0.75));
    let words = Words {
        parts: &line,
        em: 19.0,
        bold: 0.09,
        apart: 0.02,
    };
    let left = middle - words.wide() / 2.0;
    scene = words.write(scene, [left, 220.0], span(0.9, 0.75));
    let size = SIZE.map(|v| v as f32);
    let at = |i: usize, up: f32| ((window[i] - size[i]) / 2.0 - up).round();
    el().key("hello")
        .absolute(at(0, 0.0), at(1, 30.0))
        .size(size[0], size[1])
        .inert()
        .label("Denkink. Think in ink. Without edges.")
        .child(
            tile(TILE, skin)
                .absolute((middle - TILE / 2.0) as f32, 0.0)
                .opacity(span(0.0, 0.2) as f32),
        )
        .child(
            canvas_vector(&scene, 0.0)
                .absolute(0.0, 0.0)
                .size(size[0], size[1]),
        )
        .transition(rune::Transition::opacity())
}

// --- While something is read ---

/// Whatever is there sooner needs no words.
pub const PATIENCE: f64 = 0.12;

/// Covers everything while a drawing is on its way: the line of the logo draws itself, and goes back, until it is there.
/// `t`: seconds since it began. `ready`: there is nothing below it that one would rather see for a moment.
pub fn opens(name: &str, window: [f32; 2], paper: Color, skin: Skin, t: f64, ready: bool) -> El {
    const TILE: f64 = 104.0;
    let t = if ready { t + PATIENCE } else { t };
    let scene = VectorScene::new(TILE as f32, TILE as f32);
    let scene = logo(scene, [TILE / 2.0; 2], TILE, skin.ink(), way(t - PATIENCE));
    let logo = el()
        .size(TILE as f32, TILE as f32)
        .child(tile(TILE, skin).absolute(0.0, 0.0))
        .child(
            canvas_vector(&scene, 0.0)
                .absolute(0.0, 0.0)
                .size(TILE as f32, TILE as f32),
        );
    let words = text(name.to_string())
        .font(type_::BODY)
        .color(skin.pale())
        .max_lines(1);
    let shown = if ready {
        1.0
    } else {
        crate::soft::ease((t - PATIENCE) / 0.15)
    };
    col()
        .key("opens")
        .label(format!("Opening {name}"))
        .absolute(0.0, 0.0)
        .size(window[0], window[1])
        // Nobody draws on something that goes.
        .hit()
        .justify_center()
        .items_center()
        .gap(18.0)
        .fill(paper)
        .opacity(shown as f32)
        .child(logo)
        .child(words)
        .transition(rune::Transition::opacity())
}

/// So much of the line is there: it goes forth and back, and rests a little at its end.
fn way(t: f64) -> f64 {
    const FORTH: f64 = 0.75;
    const RESTS: f64 = 0.2;
    const BACK: f64 = 0.55;
    const LEAST: f64 = 0.04;
    let t = t.max(0.0) % (FORTH + RESTS + BACK);
    let share = if t < FORTH + RESTS {
        crate::soft::ease(t / FORTH)
    } else {
        1.0 - crate::soft::ease((t - FORTH - RESTS) / BACK)
    };
    LEAST + (1.0 - LEAST) * share
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brand::{BLUE, INK};

    /// The icon is made by a script of its own, from the same line.
    #[test]
    fn the_icon_has_the_line_of_the_logo() {
        let line = path(&wave(), [512.0; 2], 824.0);
        let icon = include_str!("../../icon.swift");
        assert!(icon.contains(&line), "icon.swift needs this line:\n{line}");
        for (name, v) in [
            ("lineWidth", LINE),
            ("ring", RING[0]),
            ("ringWidth", RING[1]),
        ] {
            let line = format!("let {name} = {:.1}\n", v * 824.0);
            assert!(icon.contains(&line), "icon.swift needs: {line}");
        }
        for c in [INK, BLUE] {
            let [r, g, b] = c;
            let c = format!("0x{r:02x}{g:02x}{b:02x}");
            assert!(icon.contains(&c), "icon.swift needs {c}");
        }
        // For Android it is a drawing of its own, which has the ring as a path.
        let icon = include_str!("../../android/res/drawable/ink.xml");
        let [x, y] = WAVE[9].map(|v| v * 824.0 + 512.0);
        let (r, d) = (RING[0] * 824.0, RING[0] * 2.0 * 824.0);
        let ring = format!("M{:.2} {y:.2} a{r:.1} {r:.1} 0 1 0 {d:.1} 0", x - r);
        let width = |v: f64| format!("android:strokeWidth=\"{:.1}\"", v * 824.0);
        for part in [line, ring, width(LINE), width(RING[1])] {
            assert!(icon.contains(&part), "ink.xml needs: {part}");
        }
    }

    #[test]
    fn the_ring_goes_along_the_line_and_stays_on_the_tile() {
        let line = wave();
        assert_eq!(tip(&line, 0.0), line[0][0]);
        let [x, y] = tip(&line, 1.0);
        assert!((x - WAVE[9][0]).abs() < 1e-6);
        let edge = RING[0] + RING[1] / 2.0;
        assert!(x + edge < 0.44 && y - edge > -0.44);
        assert!(WAVE[0][0] - LINE / 2.0 > -0.44);
        let mut last = f64::MIN;
        for k in 0..=20 {
            let x = tip(&line, f64::from(k) / 20.0)[0];
            assert!(x > last);
            last = x;
        }
    }

    #[test]
    fn whoever_waits_sees_the_line_go_forth_and_back() {
        let all: Vec<f64> = (0..600).map(|i| way(f64::from(i) / 200.0)).collect();
        // Never away, never with a jump, and all of it more than once.
        assert!(all.iter().all(|s| (0.03..=1.0).contains(s)));
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
        let full = |w: &&[f64]| w[0] < 0.999 && w[1] >= 0.999;
        assert_eq!(all.windows(2).filter(full).count(), 2);
    }

    #[test]
    fn everything_is_written_at_the_end() {
        let skin = Skin { dark: 0.0 };
        let parts = name(skin);
        let words = Words {
            parts: &parts,
            em: 50.0,
            bold: 0.14,
            apart: 0.05,
        };
        let count = |share| {
            let scene = VectorScene::new(100.0, 100.0);
            words.write(scene, [0.0; 2], share).nodes().len()
        };
        let lines: usize = words.letters().map(|l| l.0.lines.len()).sum();
        assert_eq!((count(0.0), count(1.0)), (0, lines));
        assert!((1..lines).contains(&count(0.5)));
        assert!(words.wide() > 100.0);
    }
}
