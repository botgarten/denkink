//! Uses the app like a person does, and compares what is on the screen with what should be there.

use crate::board::{Act, Board};
use crate::input::{Input, Tool, View};
use crate::smooth::Filter;
use backend_capsule::TileRenderer;
use bench_core::{ImageData, camera::Camera};
use std::sync::Arc;
use std::time::{Duration, Instant};

type P = [f64; 2];
const SIZE: [u32; 2] = [1280, 800];

fn number(name: &str, or: u64) -> u64 {
    let v = std::env::var(name).ok();
    v.and_then(|v| v.parse().ok()).unwrap_or(or)
}

pub struct Trial {
    pub b: Board,
    pub r: TileRenderer,
    pub now: Instant,
    pub said: Vec<String>,
}

impl Trial {
    pub fn new() -> Self {
        rune::gpu::register_wgsl_compiler();
        let ms = Duration::from_millis;
        let mut r = TileRenderer::new(512, [ms(4), ms(7)], 128 << 20);
        r.init(SIZE[0], SIZE[1]).unwrap();
        r.load(&[]);
        let mut b = Board::new(Camera {
            center: [1280.0, 800.0],
            zoom: 1.0,
        });
        b.size = SIZE.map(f64::from);
        b.scale = 2.0;
        b.filter = Filter::Line;
        let mut t = Self {
            b,
            r,
            now: Instant::now(),
            said: Vec::new(),
        };
        t.frame();
        t
    }

    pub fn open(&mut self, path: &std::path::Path) {
        let d = crate::file::read(path).unwrap();
        let doc = d.doc;
        let rank = |s: &bench_core::Stroke| doc.rank(s.extra().layer);
        self.r.open_layers(d.strokes, &d.at, rank).unwrap();
        self.b.reset(d.cam, doc, &mut self.r);
    }

    /// One frame of the window. True if everything is as it should be.
    pub fn frame(&mut self) -> bool {
        self.now += Duration::from_millis(8);
        self.b.tick(self.now, &mut self.r);
        self.b.travel(&mut self.r);
        self.b.show_live(&mut self.r).unwrap();
        let sharp = self.r.frame(self.b.cam).unwrap().sharp;
        self.r.finish();
        sharp && !self.b.moving()
    }

    pub fn input(&mut self, e: Input) {
        self.said.push(format!("{e:?}"));
        self.b.handle(self.now, e, &mut self.r).unwrap();
        self.frame();
    }

    pub fn act(&mut self, a: Act) {
        let text = format!("{a:?}");
        self.said.push(text.chars().take(80).collect());
        self.b.act(a, &mut self.r).unwrap();
        self.frame();
    }

    pub fn drag(&mut self, way: &[P]) {
        self.input(Input::Move(way[0]));
        self.input(Input::Primary(true));
        for w in way.windows(2) {
            for k in 1..=6 {
                let t = f64::from(k) / 6.0;
                let at = [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                self.input(Input::Move(at));
            }
        }
        self.input(Input::Primary(false));
    }

    pub fn tap(&mut self, p: P) {
        // Not a second tap of the one before.
        self.now += Duration::from_secs(1);
        self.drag(&[p, p]);
    }

    fn picture(&mut self) -> Vec<u8> {
        for _ in 0..2000 {
            if self.frame() {
                return self.r.read_pixels().unwrap();
            }
        }
        if let Ok(dir) = std::env::var("TRIAL_OUT") {
            let png = crate::photo::encode(&self.r.read_pixels().unwrap(), SIZE[0], SIZE[1]);
            std::fs::write(format!("{dir}/seen.png"), png.unwrap()).unwrap();
        }
        panic!("never at rest after {:#?}", self.said);
    }

    /// What there is, without the order.
    pub fn all(&mut self) -> Vec<String> {
        let one = |d: &backend_capsule::Drawn| {
            let (s, e) = (d.stroke(), d.stroke().extra());
            let i = s.image().map(|i| (i.data.width, i.data.height, i.uv));
            let (n, first) = (s.points.len(), &s.points[0]);
            let last = s.points[n - 1];
            format!(
                "{} {:?} {n} {first:?} {last:?} {} {:?} {i:?} {} {}",
                d.key, d.place, s.width, s.color, e.group, e.layer
            )
        };
        let all = self.b.rest().picture(&mut self.r).strokes;
        all.iter().map(one).collect()
    }

    /// The tiles must show what the strokes show when they are all drawn directly, and that is what
    /// a renderer shows that knows nothing of what happened before.
    pub fn check(&mut self) {
        let seen = self.picture();
        let doc = self.r.document();
        let ms = Duration::from_millis;
        let mut fresh = TileRenderer::new(512, [ms(4); 2], 1 << 20);
        fresh.cached = false;
        fresh.init(SIZE[0], SIZE[1]).unwrap();
        fresh.set_paper(self.b.paper());
        let strokes = doc.iter().map(|d| (d.place.clone(), d.stroke().clone()));
        let place = self.r.place().clone();
        fresh.open(strokes.collect(), &place).unwrap();
        // The frame around what is chosen, too. Its curves depend on the zoom of the last frame.
        fresh.frame(self.b.cam).unwrap();
        fresh.finish();
        self.b.show_choice(&mut fresh);
        self.b.show_hand(&mut fresh);
        self.b.show_glow(&mut fresh);
        let mut tries = 0;
        while !fresh.frame(self.b.cam).unwrap().sharp {
            fresh.finish();
            tries += 1;
            assert!(tries < 2000);
        }
        fresh.finish();
        let right = fresh.read_pixels().unwrap();
        let pairs = seen.chunks_exact(4).zip(right.chunks_exact(4));
        let far = |(a, b): &(&[u8], &[u8])| (0..3).any(|i| a[i].abs_diff(b[i]) > 60);
        let off = pairs.filter(far).count();
        if off > 60 {
            let dir = std::env::var("TRIAL_OUT").unwrap_or_default();
            if !dir.is_empty() {
                for (name, px) in [("seen", &seen), ("right", &right)] {
                    let png = crate::photo::encode(px, SIZE[0], SIZE[1]).unwrap();
                    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
                }
            }
            let n = self.said.len().saturating_sub(40);
            panic!("{off} pixels are wrong after {:#?}", &self.said[n..]);
        }
    }
}

pub fn screenshot(w: u32, h: u32) -> Arc<ImageData> {
    let px = (0..h).flat_map(|y| {
        (0..w).flat_map(move |x| {
            let line = y % 40 < 3 || x % 200 < 3;
            let c = [30 + (x * 200 / w) as u8, 40 + (y * 200 / h) as u8, 160, 255];
            if line { [20, 20, 20, 255] } else { c }
        })
    });
    let png = crate::photo::encode(&px.collect::<Vec<u8>>(), w, h).unwrap();
    crate::photo::read(png).unwrap()
}

fn text(t: &mut Trial, at: P, s: &str) {
    t.input(Input::Move(at));
    t.act(Act::PasteText(s.into(), true));
}

#[test]
fn a_screenshot_is_moved_and_seen_from_afar() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    t.drag(&[[900.0, 600.0], [1200.0, 650.0]]);
    t.input(Input::Move([500.0, 400.0]));
    t.act(Act::Image(screenshot(1400, 900), true));
    t.check();
    t.drag(&[[500.0, 400.0], [700.0, 460.0]]);
    t.check();
    t.drag(&[[700.0, 460.0], [520.0, 390.0]]);
    t.check();
    for wheel in [-1.0, 1.0] {
        for _ in 0..14 {
            t.input(Input::Wheel(wheel));
        }
        t.check();
    }
    for _ in 0..40 {
        t.input(Input::Wheel(-1.0));
    }
    t.check();
    for _ in 0..40 {
        t.input(Input::Wheel(1.0));
    }
    t.check();
    assert_eq!(t.r.document().len(), 3);
    t.input(Input::Undo);
    t.input(Input::Undo);
    t.input(Input::Undo);
    t.check();
    assert_eq!(t.r.document().len(), 2);
}

/// While something is held it is seen once, where it will be when it is let go.
#[test]
fn what_is_moved_is_not_seen_twice() {
    for (wheels, turn) in [(0, false), (50, false), (-70, true), (110, true)] {
        let mut t = Trial::new();
        t.drag(&[[100.0, 100.0], [300.0, 150.0], [1100.0, 700.0]]);
        t.act(Act::Image(screenshot(700, 400), false));
        t.input(Input::Leave);
        t.input(Input::Move([640.0, 400.0]));
        (0..wheels).for_each(|_| t.input(Input::Wheel(0.3)));
        (wheels..0).for_each(|_| t.input(Input::Wheel(-0.3)));
        t.input(Input::Use(Tool::Select));
        t.tap([640.0, 400.0]);
        assert!(t.b.look.chosen);
        t.picture();
        let mut at = [640.0, 400.0];
        t.input(Input::Primary(true));
        for _ in 0..30 {
            at = [at[0] + 7.0, at[1] - 4.0];
            t.input(Input::Move(at));
        }
        if turn {
            // The view can change while something is held.
            t.input(Input::Scroll([-30.0, 20.0]));
        }
        // It never counts as being at rest.
        for _ in 0..150 {
            t.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
        let held = t.r.read_pixels().unwrap();
        t.input(Input::Primary(false));
        let done = t.picture();
        let pairs = held.chunks_exact(4).zip(done.chunks_exact(4));
        let far = |(a, b): &(&[u8], &[u8])| (0..3).any(|i| a[i].abs_diff(b[i]) > 90);
        let off = pairs.filter(far).count();
        assert!(off < 400, "{off} pixels differ, wheels {wheels}");
        t.check();
    }
}

#[test]
fn actual_size_from_everywhere() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0]]);
    t.act(Act::Image(screenshot(900, 500), false));
    for n in [-30, 30, 60, -60, 90, -90, 150] {
        for _ in 0..i32::abs(n) {
            t.input(Input::Wheel(f64::from(n.signum())));
        }
        t.input(Input::Go(View::Full));
        t.check();
        t.input(Input::Go(View::All));
        t.check();
    }
}

#[test]
fn a_lasso_chooses_everything_and_it_can_be_moved() {
    let mut t = Trial::new();
    t.act(Act::Image(screenshot(300, 200), false));
    text(&mut t, [200.0, 200.0], "Hallo Welt");
    t.drag(&[[900.0, 600.0], [1000.0, 650.0]]);
    t.input(Input::Use(Tool::Select));
    // Around the text.
    let around = |a: P, b: P| [a, [b[0], a[1]], b, [a[0], b[1]], a];
    t.drag(&around([150.0, 130.0], [600.0, 260.0]));
    assert!(t.b.look.chosen, "the text");
    let old = t.r.document();
    t.drag(&[[300.0, 200.0], [330.0, 500.0]]);
    t.check();
    let moved = |t: &mut Trial, old: &[backend_capsule::Drawn]| {
        let new = t.r.document();
        let pairs = new.iter().zip(old);
        pairs
            .filter(|(a, b)| a.stroke().points != b.stroke().points)
            .count()
    };
    assert!(moved(&mut t, &old) > 8, "{}", moved(&mut t, &old));
    t.tap([1200.0, 700.0]);
    t.drag(&around([450.0, 270.0], [830.0, 530.0]));
    assert!(t.b.look.chosen, "the image");
}

#[test]
fn a_careless_lasso_is_enough() {
    for wheels in [0, 12, 70, -40] {
        let mut t = Trial::new();
        t.act(Act::Image(screenshot(900, 500), false));
        text(&mut t, [300.0, 60.0], "Hallo Welt");
        t.input(Input::Leave);
        // At another depth than they were drawn at.
        t.input(Input::Move([640.0, 400.0]));
        (0..wheels).for_each(|_| t.input(Input::Wheel(1.0)));
        (wheels..0).for_each(|_| t.input(Input::Wheel(-1.0)));
        t.input(Input::Go(View::All));
        for _ in 0..100 {
            t.frame();
        }
        let old = t.all();
        let of = |t: &mut Trial, image: bool| {
            let all = t.r.document();
            let one = all.iter().filter(|d| d.stroke().image().is_some() == image);
            let keys: Vec<u64> = one.map(|d| d.key).collect();
            let b = t.r.bounds(&keys).unwrap();
            let px = |p: P| {
                let c = t.b.cam;
                let half = SIZE.map(|v| f64::from(v) / 2.0);
                [0, 1].map(|i| (p[i] - c.center[i]) * c.zoom + half[i])
            };
            (keys.len(), px([b[0], b[1]]), px([b[2], b[3]]))
        };
        for image in [false, true] {
            t.input(Input::Use(Tool::Select));
            let (n, a, c) = of(&mut t, image);
            // Only three quarters of it, and then a line that only goes across it.
            let to = [a[0] + (c[0] - a[0]) * 0.75, c[1] + 6.0];
            let from = a.map(|v| v - 6.0);
            let mid = [0, 1].map(|i| (a[i] + c[i]) / 2.0);
            let ways = [
                vec![from, [to[0], from[1]], to, [from[0], to[1]], from],
                vec![
                    [a[0] * 0.7 + c[0] * 0.3, mid[1]],
                    [a[0] * 0.3 + c[0] * 0.7, mid[1] + 4.0],
                ],
            ];
            for way in ways {
                t.tap([4.0, 4.0]);
                assert!(!t.b.look.chosen);
                t.drag(&way);
                assert_eq!(
                    t.b.select.keys.len(),
                    n,
                    "image {image} wheels {wheels} {way:?} {a:?} {c:?}"
                );
                t.drag(&[mid, [mid[0] + 60.0, mid[1] + 40.0]]);
                let (_, moved, _) = of(&mut t, image);
                assert!((moved[0] - a[0] - 60.0).abs() < 1.5, "{moved:?} {a:?}");
                t.check();
                t.input(Input::Undo);
                assert_eq!(t.all(), old);
                t.check();
            }
            // The eraser takes it away, and only it.
            t.input(Input::Use(Tool::Eraser));
            t.drag(&[[mid[0] - 30.0, a[1] + 2.0], [mid[0] - 30.0, c[1] - 2.0]]);
            assert_eq!(t.all().len(), old.len() - n);
            t.check();
            t.input(Input::Undo);
            assert_eq!(t.all(), old);
        }
    }
}

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn place(&mut self) -> P {
        [40 + self.next(1200), 40 + self.next(720)].map(|v| v as f64)
    }
}

fn anything(t: &mut Trial, d: &mut Dice) {
    let (a, b, c) = (d.place(), d.place(), d.place());
    match d.next(43) {
        0..=3 => {
            t.input(Input::Marker(d.next(4) == 0));
            t.drag(&[a, b, c]);
        }
        4 => {
            t.input(Input::Move(a));
            let (w, h) = (100 + d.next(1500), 80 + d.next(900));
            t.act(Act::Image(screenshot(w as u32, h as u32), true));
        }
        5 => text(t, a, "Hallo Welt\nzweite Zeile"),
        6..=9 => {
            t.input(Input::Use(Tool::Select));
            t.tap(a);
            t.drag(&[a, b]);
        }
        10..=11 => {
            t.input(Input::Use(Tool::Select));
            t.drag(&[a, [b[0], a[1]], b, [a[0], b[1]], a]);
            t.drag(&[c, b]);
        }
        12..=17 => {
            let way = if d.next(2) == 0 { 1.0 } else { -1.0 };
            t.input(Input::Move(a));
            for _ in 0..d.next(40) {
                t.input(Input::Wheel(way));
            }
        }
        18 => t.input(Input::Scroll(b.map(|v| v - 400.0))),
        19..=20 => {
            t.input(Input::Use(Tool::Eraser));
            t.input(Input::Parts(d.next(2) == 0));
            t.drag(&[a, b]);
        }
        21..=22 => (0..=d.next(3)).for_each(|_| t.input(Input::Undo)),
        23 => (0..=d.next(3)).for_each(|_| t.input(Input::Redo)),
        24 => t.act(Act::AddLayer),
        25..=26 => {
            let i = d.next(t.b.doc.layers.len() as u64) as usize;
            let (id, on) = (t.b.doc.layers[i].id, t.b.doc.layers[i].visible);
            t.act(match d.next(5) {
                0 | 1 => Act::ShowLayer(id, !on),
                2 => Act::UseLayer(id),
                3 => Act::MoveLayer(id, d.next(2) == 0),
                _ => Act::RemoveLayer(id),
            });
        }
        36..=39 => {
            t.input(Input::Use(Tool::Hand));
            t.input(Input::Move(a));
            t.drag(&[a, b, c]);
        }
        40..=41 => {
            t.act(Act::Search);
            let all = t.b.entries.take().unwrap();
            for _ in 0..d.next(3) {
                let e = &all[d.next(all.len() as u64) as usize];
                t.act(Act::LookAt(e.kind.clone(), d.next(2) == 0));
                (0..d.next(80)).for_each(|_| {
                    t.frame();
                });
            }
            t.act(Act::EndSearch(d.next(2) == 0));
        }
        27 => {
            t.input(Input::Use(Tool::Arrow));
            t.drag(&[a, b]);
        }
        28 => t.input(Input::Go(if d.next(2) == 0 {
            View::All
        } else {
            View::Full
        })),
        29 => {
            t.input(Input::Copy);
            t.input(Input::Paste(true));
        }
        30 => t.input(
            [
                Input::Also(crate::input::Also::Add),
                Input::Also(crate::input::Also::No),
                Input::Nudge([3.0, -5.0]),
            ][d.next(3) as usize],
        ),
        35 => {
            t.input(Input::UsePressure(d.next(2) == 0));
            t.input(Input::Pressure(0.4));
        }
        31 => t.input(
            [Input::Group(true), Input::Front(true), Input::Front(false)][d.next(3) as usize],
        ),
        32 => t.input([Input::Delete, Input::Color(2), Input::Width(true)][d.next(3) as usize]),
        33..=34 => {
            let i = d.next(4) as usize;
            t.act(match d.next(6) {
                0 | 1 => Act::AddMark,
                2 | 3 if i < t.b.doc.marks.len() => Act::GoToMark(i),
                4 => Act::MoveMark(i, d.next(2) == 0),
                _ => Act::RemoveMark(i),
            });
        }
        _ => t.act(Act::Dark(d.next(2) == 0)),
    }
}

/// `TRIALS` is how many, and `TRIAL_FILE` a drawing to begin with.
#[test]
fn whatever_somebody_does_the_picture_is_right() {
    let first = number("TRIAL_SEED", 1);
    for seed in first..first + number("TRIALS", 3) {
        let mut t = Trial::new();
        if let Ok(f) = std::env::var("TRIAL_FILE") {
            t.open(std::path::Path::new(&f));
        }
        t.said.push(format!("seed {seed}"));
        if std::env::var("SAY").is_ok() {
            println!("seed {seed}");
        }
        let mut d = Dice(seed * 0x9e37_79b9_7f4a_7c15);
        let begin = t.all();
        for _ in 0..number("TRIAL_STEPS", 25) {
            let from = t.said.len();
            let old = t.all().len();
            anything(&mut t, &mut d);
            if std::env::var("SAY").is_ok() {
                println!(
                    "{} zoom {} {:?}",
                    t.r.depth(),
                    t.b.cam.zoom,
                    &t.said[from..].last()
                );
            }
            let new = t.all().len();
            let chosen = t.b.look.tool == Tool::Select;
            let same = !matches!(t.said.last().map(|s| s.as_str()), Some("Primary(false)"));
            assert!(
                !chosen || same || old == new,
                "{old} {new} {:#?}",
                &t.said[from..]
            );
            // Not always at rest before the next thing happens.
            if d.next(3) == 0 {
                t.check();
            }
        }
        t.check();
        let steps = |t: &mut Trial, e: Input| (0..200).for_each(|_| t.input(e));
        steps(&mut t, Input::Redo);
        let end = t.all();
        steps(&mut t, Input::Undo);
        let now = t.all();
        differ(&t, &begin, &now, "undone");
        t.check();
        steps(&mut t, Input::Redo);
        let now = t.all();
        differ(&t, &end, &now, "done again");
        t.check();
    }
}

fn differ(t: &Trial, a: &[String], b: &[String], what: &str) {
    let gone: Vec<_> = a.iter().filter(|s| !b.contains(s)).take(5).collect();
    let new: Vec<_> = b.iter().filter(|s| !a.contains(s)).take(5).collect();
    if !gone.is_empty() || !new.is_empty() {
        let did = t.said.iter().filter(|s| *s != "Undo" && *s != "Redo");
        let did: Vec<_> = did.filter(|s| !s.starts_with("Move")).collect();
        panic!("{what}: missing {gone:#?} new {new:#?} after {did:#?}");
    }
}

#[test]
#[ignore = "shows what a file holds: TRIAL_FILE"]
fn what_is_in_it() {
    let d = crate::file::read(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap())).unwrap();
    println!(
        "{:?} zoom {} center {:?} at {:?}",
        d.doc, d.cam.zoom, d.cam.center, d.at
    );
    for (place, s) in &d.strokes {
        let e = s.extra();
        if e.image.is_some() || e.text.is_some() || e.layer != 0 || e.locked {
            let i = s.image().map(|i| (i.data.width, i.data.height, i.uv));
            println!(
                "{place:?} {:?} w {} img {i:?} text {:?} layer {} group {} locked {}",
                &s.points[..s.points.len().min(4)],
                s.width,
                e.text.as_ref().map(|t| &t.content),
                e.layer,
                e.group,
                e.locked
            );
        }
    }
    println!("{} strokes", d.strokes.len());
}

#[test]
#[ignore = "TRIAL_FILE"]
fn pressures() {
    let d = crate::file::read(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap())).unwrap();
    for (_, s) in d.strokes.iter().filter(|s| !s.1.pressure.is_empty()) {
        let p = &s.pressure;
        let (a, b) = p
            .iter()
            .fold((9f32, 0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
        println!(
            "{} points, thickness {a:.2} to {b:.2}, first {:?}",
            p.len(),
            &p[..p.len().min(8)]
        );
    }
}

#[test]
#[ignore = "TRIAL_FILE, prints times"]
fn how_long() {
    let mut t = Trial::new();
    // Like the window's.
    t.open(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap()));
    let until = |t: &mut Trial, what: &str, first: Duration| {
        let (from, mut longest) = (Instant::now(), first);
        let mut n = 0;
        loop {
            let one = Instant::now();
            n += 1;
            if t.frame() {
                break;
            }
            longest = longest.max(one.elapsed());
            std::thread::sleep(Duration::from_millis(8).saturating_sub(one.elapsed()));
        }
        let all = (first + from.elapsed()).as_secs_f64() * 1e3;
        println!(
            "{what:28} {all:7.1} ms, {n:4} frames, longest {:6.1} ms",
            longest.as_secs_f64() * 1e3
        );
    };
    until(&mut t, "opened", Duration::ZERO);
    let go = |t: &mut Trial, v| t.b.handle(t.now, Input::Go(v), &mut t.r).unwrap();
    go(&mut t, View::All);
    until(&mut t, "everything", Duration::ZERO);
    let act = |t: &mut Trial, what: &str, a: Act| {
        let from = Instant::now();
        t.b.act(a, &mut t.r).unwrap();
        until(t, what, from.elapsed());
    };
    let first = t.b.doc.layers[0].id;
    for _ in 0..2 {
        act(&mut t, "add a layer", Act::AddLayer);
        act(&mut t, "hide the first", Act::ShowLayer(first, false));
        act(&mut t, "show the first", Act::ShowLayer(first, true));
        act(&mut t, "move it up", Act::MoveLayer(first, true));
        act(&mut t, "move it down", Act::MoveLayer(first, false));
    }
    let second = t.b.doc.active;
    act(
        &mut t,
        "image on the second",
        Act::Image(screenshot(1500, 900), false),
    );
    act(&mut t, "hide the second", Act::ShowLayer(second, false));
    act(&mut t, "show the second", Act::ShowLayer(second, true));
}

/// Everything looks the same wherever it is drawn.
#[test]
fn far_out_lines_are_as_fine_as_in_the_middle() {
    let mut first: Option<Vec<[f64; 2]>> = None;
    for screens in [0.0, 30.0, 60.0, 90.0, 5e3, 1e6, 1e12] {
        let mut t = Trial::new();
        t.b.cam.center[0] += screens * 1280.0;
        t.frame();
        let way: Vec<P> = (0..40)
            .map(|i| {
                let a = f64::from(i) / 12.0;
                [640.0 + 250.0 * a.cos(), 400.0 + 200.0 * (a * 1.3).sin()]
            })
            .collect();
        t.drag(&way);
        t.check();
        let all = t.r.document();
        let c = t.b.cam;
        let map = all[0].place.to(t.r.place());
        let points = all[0].stroke().points.iter();
        let points: Vec<P> = points
            .map(|p| {
                let p = map.at(p.map(f64::from));
                [0, 1].map(|i| (p[i] - c.center[i]) * c.zoom)
            })
            .collect();
        let first = first.get_or_insert_with(|| points.clone());
        assert_eq!(first.len(), points.len(), "{screens} screens away");
        for (a, b) in first.iter().zip(&points) {
            let off = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(off < 0.02, "{off} px, {screens} screens away");
        }
        // Moved back over the border between two worlds, and undone.
        let old = t.all();
        t.input(Input::Use(Tool::Select));
        t.tap(way[20]);
        assert!(t.b.look.chosen);
        t.input(Input::Scroll([400.0, 0.0]));
        t.drag(&[
            [way[20][0] + 800.0, way[20][1]],
            [way[20][0] + 300.0, way[20][1] + 80.0],
        ]);
        t.check();
        t.input(Input::Undo);
        t.check();
        assert_eq!(t.all(), old);
    }
}

#[test]
fn images_that_nobody_can_bring_back_are_freed() {
    let mut t = Trial::new();
    let mut made = Vec::new();
    for i in 0..6 {
        let data = screenshot(200 + i, 100);
        made.push(Arc::downgrade(&data));
        t.act(Act::Image(data, false));
        // From another depth, which has a copy of it.
        t.act(Act::AddMark);
        (0..80).for_each(|_| t.input(Input::Wheel(1.0)));
        t.check();
        t.act(Act::GoToMark(0));
        t.check();
        // The place, and the image.
        t.input(Input::Undo);
        t.input(Input::Undo);
        t.check();
    }
    // The last one can come back.
    t.input(Input::Redo);
    t.check();
    assert_eq!(t.r.document().len(), 1);
    let alive: Vec<bool> = made.iter().map(|d| d.strong_count() > 0).collect();
    assert_eq!(alive, [false, false, false, false, false, true]);
}

/// Memory of this process, in MB, as the Activity Monitor shows it.
fn footprint() -> f64 {
    let id = std::process::id().to_string();
    let out = std::process::Command::new("footprint")
        .arg(id)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text
        .lines()
        .find(|l| l.contains("Footprint:"))
        .unwrap_or("");
    let mut words = line
        .split("Footprint:")
        .nth(1)
        .unwrap_or("")
        .split_whitespace();
    let n: f64 = words.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    match words.next() {
        Some("GB") => n * 1024.0,
        Some("KB") => n / 1024.0,
        _ => n,
    }
}

/// `TRIAL_FILE`: a drawing to open again and again.
#[test]
#[ignore = "prints how much memory is in use after many rounds of the same"]
fn memory() {
    let file = std::env::var("TRIAL_FILE").unwrap();
    let which = std::env::var("TRIAL_WHAT").unwrap_or_default();
    let mut t = Trial::new();
    let mut seen = Vec::new();
    for round in 0..number("TRIALS", 40) {
        match which.as_str() {
            "open" => t.open(std::path::Path::new(&file)),
            "image" => {
                t.act(Act::Image(screenshot(1500 + round as u32, 900), false));
                t.input(Input::Undo);
            }
            "sweep" => {
                t.input(Input::Use(Tool::Brush));
                t.drag(&[[100.0, 300.0], [1100.0, 420.0]]);
                t.input(Input::Use(Tool::Eraser));
                t.input(Input::Parts(true));
                for x in 1..20 {
                    let x = f64::from(x) * 55.0;
                    t.drag(&[[x, 200.0], [x + 20.0, 500.0]]);
                }
                t.input(Input::Use(Tool::Select));
                t.input(Input::All);
                t.input(Input::Delete);
            }
            "travel" => {
                if round == 0 {
                    t.open(std::path::Path::new(&file));
                    t.input(Input::Go(View::Full));
                    (0..60).for_each(|_| t.input(Input::Wheel(1.0)));
                }
                for _ in 0..20 {
                    t.input(Input::Scroll([-600.0, 0.0]));
                }
            }
            _ => {
                for _ in 0..200 {
                    t.frame();
                }
            }
        }
        t.picture();
        if round % 5 == 4 {
            seen.push(footprint().round());
        }
    }
    println!(
        "{which}: {seen:?} MB, {} worlds, {} strokes",
        t.r.world_count(),
        t.r.stroke_count()
    );
}

/// Whatever is in a file: it is refused, or it can be shown, moved and saved again.
#[test]
fn damaged_drawings_do_no_harm() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    t.act(Act::Image(screenshot(60, 40), false));
    text(&mut t, [300.0, 150.0], "Hallo Welt");
    (0..90).for_each(|_| t.input(Input::Wheel(1.0)));
    t.input(Input::UsePressure(true));
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    let picture = t.b.rest().picture(&mut t.r);
    let good = crate::file::encode(&picture.strokes, &picture.at, picture.cam, &picture.doc);
    assert!(crate::file::decode(&good).is_ok());
    let mut d = Dice(number("TRIAL_SEED", 7) * 0x9e37_79b9_7f4a_7c15);
    let (mut read, mut shown) = (0, 0);
    for round in 0..number("TRIALS", 300) {
        let bad = crate::file::damaged(&good, |n| d.next(n));
        let Ok(doc) = crate::file::decode(&bad) else {
            continue;
        };
        read += 1;
        if round % 3 > 0 && read > 40 {
            continue;
        }
        shown += 1;
        let mut t = Trial::new();
        let ranks = doc.doc.clone();
        let rank = |s: &bench_core::Stroke| ranks.rank(s.extra().layer);
        t.r.open_layers(doc.strokes, &doc.at, rank).unwrap();
        t.b.reset(doc.cam, doc.doc, &mut t.r);
        t.picture();
        t.input(Input::Go(View::All));
        t.input(Input::All);
        t.input(Input::Move([600.0, 400.0]));
        t.drag(&[[600.0, 400.0], [700.0, 420.0]]);
        t.picture();
        t.input(Input::Go(View::Full));
        t.picture();
        let p = t.b.rest().picture(&mut t.r);
        crate::file::encode(&p.strokes, &p.at, p.cam, &p.doc);
    }
    assert!(read > 5 && shown > 3, "{read} {shown}");
}
