//! Uses the app like a person does, and compares what is on the screen with what should be there.

use crate::board::{Act, Board, Deed, Way};
use crate::crowd::{Crowd, Dice};
use crate::input::{Also, Input, Inside, Tool, View};
use crate::library::Spot;
use crate::search::Kind;
use crate::settings::Nib;
use crate::smooth::Filter;
use backend_capsule::{Drawn, PaperLook, Pattern, TileRenderer};
use bench_core::{Id, ImageData, Stroke, camera::Camera, deep::Place};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "agents"))]
mod agents;
#[cfg(test)]
mod alone;
#[cfg(test)]
mod bent;
#[cfg(test)]
mod fluid;
#[cfg(test)]
mod together;

type P = [f64; 2];
const SIZE: [u32; 2] = [1280, 800];

fn number(name: &str, or: u64) -> u64 {
    let v = std::env::var(name).ok();
    v.and_then(|v| v.parse().ok()).unwrap_or(or)
}

/// So many seconds something may take. A computer that is only emulated needs more: TRIAL_PATIENCE.
fn patience() -> u64 {
    number("TRIAL_PATIENCE", 8)
}

/// Of the window, which some tests make larger.
fn size_of(t: &Trial) -> [u32; 2] {
    t.b.size.map(|v| v as u32)
}

pub struct Trial {
    pub b: Board,
    pub r: TileRenderer,
    pub now: Instant,
    pub said: Vec<String>,
    /// How many ids each participant has given.
    given: Vec<u32>,
    /// See `four_at_one_drawing`.
    books: Option<Books>,
    /// See `nothing_falls_out_of_the_hand`.
    guests: Option<Guests>,
    /// What was changed here, for others who have the same drawing.
    out: Vec<Vec<u8>>,
    /// A session takes them instead.
    online: bool,
    /// Own versions that somebody else has overruled.
    #[cfg(test)]
    mine: Vec<(String, Box<crate::store::Picture>)>,
    /// What is told of the stroke that is being drawn. None: nobody looks.
    words: Option<Vec<(Place, Vec<u8>, Instant)>>,
}

impl Trial {
    pub fn new() -> Self {
        let ms = Duration::from_millis;
        Self::with_time([ms(4), ms(7)], SIZE)
    }

    /// As with a drawing so large that every tile takes a frame of its own.
    fn slow() -> Self {
        Self::with_time([Duration::from_micros(150); 2], SIZE)
    }

    /// As large as a real window.
    fn large() -> Self {
        let ms = Duration::from_millis;
        Self::with_time([ms(4), ms(7)], [2560, 1600])
    }

    pub fn with_time(time: [Duration; 2], size: [u32; 2]) -> Self {
        // For a build that is slower because it checks everything.
        let time = time.map(|t| t * number("TRIAL_SLOWER", 1) as u32);
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, time, 128 << 20);
        // What nobody looks at is given back while the tests run, and not after a minute.
        r.haste = 200;
        r.init(size[0], size[1]).unwrap();
        r.load(&[]);
        let mut b = Board::new(Camera {
            center: [1280.0, 800.0],
            zoom: 1.0,
        });
        b.size = size.map(f64::from);
        b.scale = 2.0;
        b.filter = Filter::Line;
        let mut t = Self {
            b,
            r,
            now: Instant::now(),
            said: Vec::new(),
            given: Vec::new(),
            books: None,
            guests: None,
            out: Vec::new(),
            online: false,
            #[cfg(test)]
            mine: Vec::new(),
            words: None,
        };
        let me = crate::settings::Settings {
            me: 1,
            ..t.b.settings
        };
        t.b.use_settings(me, &mut t.r);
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
        if !self.online {
            let new = self.b.gather(&self.r);
            self.out.extend(new.map(crate::merge::Parcel::encode));
        }
        if let Some(w) = &mut self.words {
            let place = self.r.place().clone();
            let mut tails = self.b.tell_making(300);
            tails.extend(self.b.tell_hand(300, &self.r));
            let now = self.now;
            w.extend(tails.into_iter().map(|t| (place.clone(), t, now)));
        }
        if let Some(mut g) = self.guests.take() {
            g.disturb(self);
            self.guests = Some(g);
        } else {
            self.b.let_others(&mut self.r);
        }
        self.b.travel(&mut self.r);
        self.b.show_live(&mut self.r).unwrap();
        self.b.scene(&self.r);
        let sharp = self.r.frame(self.b.cam).unwrap().sharp;
        self.r.finish();
        // Or what was seen before would stay for good.
        assert_eq!(self.b.warps(), self.r.warps(), "{:?}", self.said);
        sharp && !self.b.moving()
    }

    pub fn input(&mut self, e: Input) {
        self.said.push(format!("{e:?}"));
        self.b.clock(self.now);
        let undo = matches!(e, Input::Undo);
        self.b.handle(self.now, e, &mut self.r).unwrap();
        self.enter(self.b.doc.me, undo);
        self.frame();
    }

    pub fn act(&mut self, a: Act) {
        let text = format!("{a:?}");
        self.said.push(text.chars().take(80).collect());
        self.b.clock(self.now);
        self.b.act(a, &mut self.r).unwrap();
        self.enter(self.b.doc.me, false);
        self.frame();
    }

    /// `who` has done something. `undo`: they only took back what they did.
    fn enter(&mut self, who: u16, undo: bool) {
        if let Some(mut books) = self.books.take() {
            books.enter(self, who, undo);
            self.books = Some(books);
        }
    }

    /// What is on its way is there now, and the text is done.
    fn settle(&mut self) {
        self.b.land_change(&mut self.r).unwrap();
        self.b.end_typing(&mut self.r).unwrap();
        self.enter(self.b.doc.me, false);
    }

    /// Undo or redo for somebody, who may be at another computer.
    fn take_back(&mut self, who: u16, undo: bool) {
        let what = if undo { "takes back" } else { "does again" };
        self.said.push(format!("{who} {what}"));
        if undo {
            self.b.undo(who, &mut self.r).unwrap();
        } else {
            self.b.redo(who, &mut self.r).unwrap();
        }
        self.enter(who, undo);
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

    /// Lets come what others have asked for, unless it has to wait, and nothing new.
    fn calm(&mut self) {
        let Some(mut g) = self.guests.take() else {
            return;
        };
        g.calm = true;
        self.guests = Some(g);
        (0..200).for_each(|_| {
            if self.b.is_waiting() {
                self.frame();
            }
        });
        if let Some(g) = &mut self.guests {
            g.calm = false;
        }
    }

    fn picture(&mut self) -> Vec<u8> {
        for _ in 0..2000 {
            if self.frame() {
                return self.r.read_pixels().unwrap();
            }
        }
        if let Ok(dir) = std::env::var("TRIAL_OUT") {
            let png = crate::photo::encode(
                &self.r.read_pixels().unwrap(),
                size_of(self)[0],
                size_of(self)[1],
            );
            std::fs::write(format!("{dir}/seen.png"), png.unwrap()).unwrap();
        }
        panic!("never at rest after {:#?}", self.said);
    }

    /// Everything has an id of its own, and none is given a second time.
    fn check_ids(&mut self, p: &crate::store::Picture) {
        let own = p.strokes.iter().map(Drawn::id);
        let own = own.chain(p.doc.marks.iter().map(|m| m.id));
        let own = own.chain(p.doc.layers.iter().map(|l| l.id).filter(|i| i.is_some()));
        let groups = p.strokes.iter().map(|d| d.stroke().extra().group);
        let groups: HashSet<Id> = groups.filter(|g| g.is_some()).collect();
        let mut seen = HashSet::new();
        for id in own.chain(groups) {
            let given = p.doc.people.get(usize::from(id.who)).map(|p| p.count);
            let good = id.is_some() && given.is_some_and(|n| id.n <= n) && seen.insert(id);
            assert!(good, "{id} after {:#?}", self.said);
        }
        let given: Vec<u32> = p.doc.people.iter().map(|p| p.count).collect();
        let fewer = self.given.iter().zip(&given).any(|(old, new)| old > new);
        assert!(
            !fewer && self.given.len() <= given.len(),
            "{:#?}",
            self.said
        );
        self.given = given;
        let shown = self.r.document();
        let lost = |d: &&Drawn| self.b.find_shown(d.id(), &self.r).is_none();
        let lost = shown.iter().find(lost).map(Drawn::id);
        assert!(
            lost.is_none() || self.b.drawing(),
            "{lost:?} {:#?}",
            self.said
        );
        let homeless = |d: &&Drawn| {
            let layer = d.stroke().extra().layer;
            p.doc.layers.iter().all(|l| l.id != layer)
        };
        assert!(
            p.strokes.iter().find(homeless).is_none(),
            "{:#?}",
            self.said
        );
    }

    /// Saved and read again, all is as it was.
    fn check_file(&mut self) {
        let p = self.b.rest().picture(&mut self.r);
        let d = crate::file::decode(&crate::file::encode(&p.strokes, &p.at, p.cam, &p.doc));
        let mut d = d.unwrap();
        d.doc.sit_down(self.b.settings.me);
        assert!(d.doc == p.doc, "{:?} {:?} {:#?}", d.doc, p.doc, self.said);
        let same = |(a, b): (&(Place, Stroke), &Drawn)| a.0 == b.place && a.1 == *b.stroke();
        let all = d.strokes.len() == p.strokes.len() && d.strokes.iter().zip(&p.strokes).all(same);
        assert!(all, "{:#?}", self.said);
    }

    /// What there is, without the order.
    pub fn all(&mut self) -> Vec<String> {
        let one = |d: &backend_capsule::Drawn| {
            let (s, e) = (d.stroke(), d.stroke().extra());
            let i = s.image().map(|i| (i.data.width, i.data.height, i.uv));
            let (n, first) = (s.points.len(), &s.points[0]);
            let last = s.points[n - 1];
            let words = e.text.as_ref().map(|t| {
                let mut hash = std::hash::DefaultHasher::new();
                t.content.hash(&mut hash);
                hash.finish()
            });
            format!(
                "{} {} {:?} {n} {first:?} {last:?} {} {:?} {i:?} {} {} {:?} {} {words:?}",
                d.id(),
                d.key,
                d.place,
                s.width,
                s.color,
                e.group,
                e.layer,
                e.fill,
                e.glow
            )
        };
        let picture = self.b.rest().picture(&mut self.r);
        self.check_ids(&picture);
        picture.strokes.iter().map(one).collect()
    }

    /// The tiles must show what the strokes show when they are all drawn directly, and that is what
    /// a renderer shows that knows nothing of what happened before.
    pub fn check(&mut self) {
        self.b.typed_is_right(&self.r);
        // Drawn directly, dots would be seen through a marker. They have a test of their own.
        let paper = PaperLook {
            pattern: Pattern::None,
            ..self.b.paper()
        };
        self.r.set_paper(paper);
        let seen = self.picture();
        self.b.show_paper(&mut self.r);
        let doc = self.r.document();
        let ms = Duration::from_millis;
        let mut fresh = TileRenderer::new(512, [ms(4); 2], 1 << 20);
        fresh.cached = false;
        fresh.init(size_of(self)[0], size_of(self)[1]).unwrap();
        fresh.set_paper(paper);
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
                    let png = crate::photo::encode(px, size_of(self)[0], size_of(self)[1]).unwrap();
                    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
                }
            }
            let n = (self.said.len()).saturating_sub(number("TRIAL_LAST", 40) as usize);
            panic!("{off} pixels are wrong after {:#?}", &self.said[n..]);
        }
    }
}

/// What is on the screen at the moment, finished or not.
fn now(t: &mut Trial, name: &str) -> Vec<u8> {
    let px = t.r.read_pixels().unwrap();
    if let Ok(dir) = std::env::var("TRIAL_OUT") {
        let png = crate::photo::encode(&px, size_of(t)[0], size_of(t)[1]).unwrap();
        std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
    }
    px
}

fn at(px: &[u8], [x, y]: P) -> [i32; 3] {
    let i = (y as usize * SIZE[0] as usize + x as usize) * 4;
    [0, 1, 2].map(|k| px[i + k].into())
}

/// For looking at it.
#[cfg(test)]
fn save(t: &mut Trial, name: &str) {
    if let Ok(dir) = std::env::var("TRIAL_OUT") {
        let px = t.picture();
        let png = crate::photo::encode(&px, size_of(t)[0], size_of(t)[1]).unwrap();
        std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
    }
}

#[cfg(test)]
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

impl Dice {
    fn place(&mut self) -> P {
        [40 + self.next(1200), 40 + self.next(720)].map(|v| v as f64)
    }
}

/// Moves everything there is, or turns it, and does something else before it has arrived. See `settling`.
fn in_between(t: &mut Trial, d: &mut Dice) {
    t.said.push("-- in between".into());
    t.input(Input::Use(Tool::Select));
    t.input(Input::All);
    let all = t.r.document();
    if all.is_empty() {
        return;
    }
    let one = &all[d.next(all.len() as u64) as usize];
    let map = one.place.to(t.r.place());
    let on = t.b.pixel(map.at(one.stroke().points[0].map(f64::from)));
    t.input(Input::Move(on));
    t.input(Input::Primary(true));
    let by = [0, 1].map(|_| d.next(300) as f64 - 150.0);
    t.input(Input::Move([on[0] + by[0], on[1] + by[1]]));
    // A frame comes with each of them, and one without is as likely.
    t.b.handle(t.now, Input::Primary(false), &mut t.r).unwrap();
    (0..d.next(4)).for_each(|_| {
        t.frame();
    });
    match d.next(9) {
        0 => t.input(Input::Undo),
        1 => t.input(Input::Scroll([30.0, -20.0])),
        2 => t.input(Input::Wheel(3.0 - d.next(7) as f64)),
        3 => t.input(Input::Delete),
        4 => t.input(Input::Cancel),
        5 => t.input(Input::Color(d.next(6) as u8)),
        6 => t.input(Input::Move([on[0] - by[1], on[1] + by[0]])),
        7 => {
            t.input(Input::Use(Tool::Brush));
            t.drag(&[on, [on[0] + 50.0, on[1] + 20.0]]);
        }
        _ => {
            t.frame();
        }
    }
    t.enter(t.b.doc.me, false);
}

#[cfg(test)]
fn anything(t: &mut Trial, d: &mut Dice) {
    if t.b.many == 1 && d.next(4) == 0 {
        return in_between(t, d);
    }
    let (a, b, c) = (d.place(), d.place(), d.place());
    match d.next(74) {
        72..=73 => {
            // Somebody who thinks along is told to do something with texts.
            use crate::board::{Order, TextShape, TextWay};
            if t.b.look.typing {
                t.act(Act::EndTyping);
            }
            let Some(things) = t.b.things_in_view(&mut t.r).filter(|t| !t.is_empty()) else {
                return;
            };
            let mut orders = Vec::new();
            for _ in 0..=d.next(3) {
                let [i, k] = [0, 1].map(|_| d.next(things.len() as u64) as usize);
                let mut words = things[i].words.split_whitespace().map(String::from);
                orders.push(match d.next(5) {
                    0 | 1 => {
                        let way = match d.next(7) {
                            0 => TextWay::Shape(TextShape::Arc),
                            1 => TextWay::Shape(TextShape::Circle),
                            2 => TextWay::Shape(TextShape::Spiral),
                            3 => TextWay::Shape(TextShape::Plain),
                            4 => TextWay::Path(vec![[0.0, 0.0], [50.0, 30.0], [100.0, 0.0]]),
                            _ => TextWay::Along(k),
                        };
                        Order::Bend(vec![i, k], way)
                    }
                    2 | 3 => {
                        let word = words.nth(d.next(3) as usize).unwrap_or("nichts".into());
                        Order::Paint(vec![i], [d.next(255) as u8, 30, 90], vec![word])
                    }
                    _ => Order::Words(vec![i], format!("Anders: {}", things[i].words)),
                });
            }
            let size = t.b.size;
            let room = [0.0, 0.0, size[0], size[1]];
            t.said.push(format!("{orders:?}"));
            t.b.obey(&things, &orders, room, [200, 30, 90, 255], &mut t.r)
                .unwrap();
            t.enter(t.b.doc.me, false);
            t.frame();
        }
        70..=71 => {
            // Two clicks on a letter, with any tool.
            let all = t.r.document();
            let letters = all.iter().filter(|d| d.stroke().extra().text.is_some());
            let letters: Vec<&Drawn> = letters.collect();
            if letters.is_empty() {
                return;
            }
            let one = letters[d.next(letters.len() as u64) as usize];
            let map = one.place.to(t.r.place());
            let on = t.b.pixel(map.at(one.stroke().points[0].map(f64::from)));
            if !on.iter().all(|v| (0.0..1500.0).contains(v)) {
                return;
            }
            let tools = [Tool::Hand, Tool::Select, Tool::Arrow, Tool::Brush];
            t.input(Input::Use(tools[d.next(4) as usize]));
            t.tap(on);
            t.drag(&[on, on]);
            if !t.b.look.typing {
                return;
            }
            match d.next(6) {
                0 => typed(t, "zweimal"),
                1 => {}
                // A part of it is marked and gets a color.
                n => {
                    t.now += Duration::from_secs(1);
                    if n < 4 {
                        t.drag(&[on, a]);
                    } else {
                        t.drag(&[on, on]);
                        t.drag(&[on, on]);
                    }
                    t.input(Input::Color(d.next(5) as u8));
                    if let Some(now) = t.b.typed_text().filter(|_| n == 3) {
                        let more = format!("vor {now} nach");
                        typed(t, &more);
                    }
                    if t.b.look.typing {
                        t.b.typed_is_right(&t.r);
                    }
                }
            }
        }
        66..=67 => {
            // A text gets a form, or another one.
            if d.next(2) == 0 {
                let say = [
                    "Привет, друзья",
                    "שלום עולם abc",
                    "漢字かな交じり文",
                    "ein Satz\nund noch einer",
                ];
                text(t, a, say[d.next(4) as usize]);
            }
            t.input(Input::Use(Tool::Select));
            if d.next(3) == 0 {
                t.input(Input::All);
            }
            let all = crate::board::FORMS;
            t.act(Act::Bend(all[d.next(all.len() as u64) as usize].3));
        }
        68..=69 => {
            // Somebody bends one with the hand.
            let all = t.r.document();
            let letters = all.iter().filter(|d| d.stroke().extra().text.is_some());
            let letters: Vec<&Drawn> = letters.collect();
            if letters.is_empty() {
                return;
            }
            let one = letters[d.next(letters.len() as u64) as usize];
            let map = one.place.to(t.r.place());
            let on = t.b.pixel(map.at(one.stroke().points[0].map(f64::from)));
            if !on.iter().all(|v| (0.0..1500.0).contains(v)) {
                return;
            }
            t.input(Input::Use(Tool::Hand));
            t.input(Input::Move(on));
            t.frame();
            let knobs = t.b.knobs_seen();
            if knobs.is_empty() {
                return;
            }
            let from = knobs[d.next(knobs.len() as u64) as usize];
            t.input(Input::Move(from));
            t.input(Input::Primary(true));
            let by = [0, 1].map(|i| from[i] + (b[i] - from[i]) * 0.2);
            t.input(Input::Move(by));
            t.frame();
            match d.next(5) {
                0 => t.input(Input::Cancel),
                1 => t.input(Input::Use(Tool::Brush)),
                2 => t.input(Input::Undo),
                _ => {}
            }
            t.input(Input::Primary(false));
        }
        62 => t.act(match d.next(3) {
            0 => Act::CloseTable,
            _ => Act::OpenTable,
        }),
        63..=64 => {
            // The table is taken by its name or at its edge, if there is one.
            let Some(area) = t.b.table_on_screen(&t.r) else {
                return;
            };
            let mut all: Vec<[f32; 4]> = crate::board::handles(area).iter().map(|h| h.1).collect();
            all.extend(t.b.table_tab(&t.r).map(|t| t.area));
            let Some([x, y, w, h]) = all.get(d.next(9) as usize) else {
                return;
            };
            let from = [x + w / 2.0, y + h / 2.0].map(|v| f64::from(v) * 2.0);
            let alone = d.next(3) == 0;
            t.input(Input::Also(if alone { Also::Remove } else { Also::No }));
            t.input(Input::Move(from));
            t.input(Input::Primary(true));
            t.input(Input::Move(b));
            match d.next(4) {
                0 => t.input(Input::Cancel),
                1 => t.input(Input::Use(Tool::Hand)),
                _ => {}
            }
            t.input(Input::Primary(false));
            t.input(Input::Also(Also::No));
        }
        65 => {
            t.input(Input::Use(Tool::Ask));
            t.tap(a);
            let say = ["@scout wo?", "", "Hallo\n@all"][d.next(3) as usize];
            t.act(Act::Type(say.into(), 0, say.len()));
            if d.next(2) == 0 {
                t.tap(b);
            }
            t.act(Act::EndTyping);
        }
        0..=3 => {
            t.input(Input::Nib(Nib::ALL[d.next(6).saturating_sub(3) as usize]));
            t.drag(&[a, b, c]);
        }
        4 => {
            t.input(Input::Move(a));
            let (w, h) = (100 + d.next(1500), 80 + d.next(900));
            t.act(Act::Image(screenshot(w as u32, h as u32), true));
        }
        5 => text(t, a, "Hallo Welt\nzweite Zeile"),
        58..=60 => {
            // A card, or whatever is there.
            t.input(Input::Use(Tool::Card));
            t.tap(a);
            for _ in 0..d.next(4) {
                let say = ["Idee", "Idee\nmit Text 🎄", "", "\n\nnur Text", "a\nb\nc"];
                let say = say[d.next(5) as usize];
                t.act(Act::Type(say.into(), 0, say.len()));
                match d.next(6) {
                    0 => t.act(Act::NextCard),
                    1 => t.input(Input::Color(d.next(6) as u8)),
                    2 => t.tap(b),
                    _ => {}
                }
            }
            if d.next(3) > 0 {
                t.act(Act::EndTyping);
            }
        }
        61 => {
            t.input(Input::All);
            t.act(Act::IntoCards);
        }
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
                if d.next(4) == 0 {
                    // As if it was found from another drawing.
                    let spot = match &e.kind {
                        Kind::Place(i) => Spot::Place(*i),
                        Kind::Layer(id) => Spot::Layer(*id),
                        Kind::Text(keys, _) => {
                            let d = keys.iter().find_map(|&k| t.r.drawn(k));
                            let text = |d: Drawn| {
                                let at = d.stroke().extra().text.as_ref()?.at;
                                Some(Spot::Text(d.place.clone(), at))
                            };
                            d.and_then(text).unwrap_or(Spot::Whole)
                        }
                        Kind::Far(..) => Spot::Whole,
                    };
                    t.b.visit(&e.name, &spot, &mut t.r).unwrap();
                }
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
            t.input(Input::Dashed(d.next(2) == 0));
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
        43..=46 => {
            // Around something, often as a neat shape.
            t.input(Input::Nib(Nib::ALL[d.next(6).saturating_sub(3) as usize]));
            t.input(Input::Move(a));
            t.input(Input::Primary(true));
            for p in [[b[0], a[1]], b, [a[0], b[1]], a] {
                let from = t.b.pointer();
                for k in 1..=6 {
                    let part = f64::from(k) / 6.0;
                    let at = [0, 1].map(|i| from[i] + (p[i] - from[i]) * part);
                    t.input(Input::Move(at));
                }
            }
            if d.next(3) > 0 {
                t.now += Duration::from_secs(1);
            }
            (0..d.next(50)).for_each(|_| {
                t.frame();
            });
            t.input(Input::Primary(false));
        }
        47..=50 => {
            t.input(Input::Move(a));
            t.input(match d.next(6) {
                0 => Input::Fill(Inside::Nothing),
                1 => Input::Fill(Inside::Color),
                2 => Input::Fill(Inside::Hatching),
                3 => Input::FillColor(d.next(6) as u8),
                _ => Input::Fill(Inside::Next),
            });
        }
        51 => t.act(Act::Dark(d.next(2) == 0)),
        52 => {
            let i = d.next(t.b.doc.layers.len() as u64) as usize;
            let id = t.b.doc.layers[i].id;
            t.act(match d.next(3) {
                0 => Act::NameLayer(id, "Skizzen".into()),
                _ => Act::IntoLayer(id),
            });
        }
        53 => t.input(Input::Lock(d.next(3) == 0)),
        54 => t.input([Input::Group(false), Input::Cut][d.next(2) as usize]),
        55 => {
            // Quickly one after the other, and then not.
            (0..d.next(4)).for_each(|_| t.input(Input::Nudge([1.0, 0.0])));
            t.now += Duration::from_secs(2);
            t.input(Input::Nudge([0.0, 10.0]));
        }
        56 => t.act(Act::NameMark(d.next(4) as usize, "Garten".into())),
        _ => t.act(Act::Pattern(
            [Pattern::None, Pattern::Dots, Pattern::Squares][d.next(3) as usize],
        )),
    }
}

#[cfg(test)]
fn typed(t: &mut Trial, text: &str) {
    t.act(Act::Type(text.into(), text.len(), text.len()));
}

/// Of the only card with this title: its frame, and how high it is.
#[cfg(test)]
fn card_with(t: &mut Trial, title: &str) -> (Drawn, f64) {
    let all = t.r.document();
    let says = |d: &&Drawn| {
        let text = d.stroke().extra().text.as_ref();
        text.is_some_and(|t| *t.content == *title)
    };
    let group = all.iter().find(says).expect(title).stroke().extra().group;
    let frame = |d: &&Drawn| d.stroke().extra().group == group && d.stroke().extra().card.is_some();
    let frame = all.iter().find(frame).expect("a card").clone();
    let b = t.r.bounds(&[frame.key]).unwrap();
    (frame, b[3] - b[1])
}

/// Keeps books on who made what as it is, without knowing how the board does that.
struct Books {
    /// For each part of each stroke, what it was and by whom. None: it was not there.
    parts: HashMap<(Id, usize), Vec<(u16, Option<u64>)>>,
    now: HashMap<Id, [u64; 3]>,
}

impl Books {
    fn new(t: &mut Trial) -> Self {
        let mut books = Self {
            parts: HashMap::new(),
            now: HashMap::new(),
        };
        books.enter(t, u16::MAX, false);
        books
    }

    /// Its place, its look and its shape.
    fn read(t: &mut Trial) -> HashMap<Id, [u64; 3]> {
        let all = t.b.rest().picture(&mut t.r).strokes;
        let one = |d: &Drawn| {
            let (s, e) = (d.stroke(), d.stroke().extra());
            let sum = |text: String| {
                let mut sum = std::hash::DefaultHasher::new();
                text.hash(&mut sum);
                sum.finish()
            };
            let order = (
                d.key & crate::change::PLACE_BITS,
                e.layer,
                e.group,
                e.locked,
            );
            let line = (&s.points, s.width, &s.pressure, s.curve, &s.handles);
            let kind = (&d.place, &e.image, &e.text, e.arrow);
            [
                sum(format!("{order:?}")),
                sum(format!("{:?}", (s.color, e.fill, e.glow))),
                sum(format!("{line:?} {kind:?}")),
            ]
        };
        all.iter().map(|d| (d.id(), one(d))).collect()
    }

    /// `who` has done something. `undo`: they only took back what they did.
    fn enter(&mut self, t: &mut Trial, who: u16, undo: bool) {
        let now = Self::read(t);
        let arrows: HashSet<Id> = {
            let all = t.b.rest().picture(&mut t.r).strokes;
            let arrows = all.iter().filter(|d| d.stroke().extra().arrow.is_some());
            arrows.map(Drawn::id).collect()
        };
        let lowest: HashSet<Id> = {
            let p = t.b.rest().picture(&mut t.r);
            let low = p.doc.layers[0].id;
            let low = p.strokes.iter().filter(|d| d.stroke().extra().layer == low);
            low.map(Drawn::id).collect()
        };
        let ids: HashSet<Id> = self.now.keys().chain(now.keys()).copied().collect();
        for (id, part) in ids.iter().flat_map(|&i| [0, 1, 2].map(|p| (i, p))) {
            let [old, new] = [&self.now, &now].map(|all| all.get(&id).map(|v| v[part]));
            if old == new {
                continue;
            }
            let list = self
                .parts
                .entry((id, part))
                .or_insert_with(|| vec![(u16::MAX, None)]);
            if !undo {
                list.push((who, new));
                continue;
            }
            let of = list.clone();
            while let Some(last) = list.last().filter(|l| l.1 != new) {
                let own = last.0 == who;
                // Its layer is gone, so it came back to the lowest one. Or an arrow follows what went back.
                let follows = part == 2 && now.get(&id).is_some_and(|_| arrows.contains(&id));
                if !own && (part == 0 && lowest.contains(&id) || follows) {
                    list.push((who, new));
                    break;
                }
                // Somebody has changed it, and then back to exactly what they had made of it.
                let as_left = |l: &(u16, Option<u64>)| l.0 == who && l.1 == last.1;
                if !own && let Some(i) = list.iter().rposition(as_left) {
                    list.truncate(i + 1);
                    continue;
                }
                assert!(
                    own,
                    "{who} took back part {part} of {id}: {of:?} is {new:?} {:#?}",
                    t.said
                );
                list.pop();
            }
        }
        self.now = now;
    }
}

/// Changes what is there already, so that several often change the same.
#[cfg(test)]
fn something_there(t: &mut Trial, d: &mut Dice) {
    let mut all = t.r.document();
    all.retain(|d| !d.stroke().extra().locked);
    if all.is_empty() {
        return;
    }
    // Mostly one of the few last ones.
    let i = d.next(all.len().min(4) as u64) as usize;
    let keys = crate::select::with_group(all[all.len() - 1 - i].key, &mut t.r);
    t.input(Input::Use(Tool::Select));
    t.b.select.set(keys, &t.r);
    t.said.push(format!("chosen {i}"));
    let layer = t.b.doc.layers[d.next(t.b.doc.layers.len() as u64) as usize].id;
    match d.next(12) {
        0..=2 => t.input(Input::Color(d.next(6) as u8)),
        3..=5 => t.input(Input::Nudge([d.next(9) as f64 - 4.0, 5.0])),
        6 => t.input(Input::Width(d.next(2) == 0)),
        7 => t.input(Input::Front(d.next(2) == 0)),
        8 => t.act(Act::IntoLayer(layer)),
        9 => t.input(Input::Group(d.next(2) == 0)),
        10 => t.input(Input::Fill(Inside::Next)),
        _ => t.input(Input::Delete),
    }
}

/// As many frames as fit into so many seconds.
fn wait(t: &mut Trial, seconds: f64) {
    (0..(seconds * 125.0) as usize).for_each(|_| {
        t.frame();
    });
}

/// Somebody else writes something, and everything has come to rest since.
fn writes(t: &mut Trial, who: u16, at: P, em: f64) -> Vec<Id> {
    let place = t.r.place().clone();
    let new = t.b.written(who, &place, at, em, "Nein!", [200, 0, 0, 255]);
    let ids = new.iter().map(Drawn::id).collect();
    t.b.ask(who, Deed::Add(new));
    wait(t, 0.1);
    ids
}

/// Others that change what is there while somebody works, best what they have in their hand.
struct Guests {
    who: Vec<u16>,
    dice: Dice,
    /// Whose change is on its way, and whether it is an undo.
    asked: Option<(u16, bool)>,
    /// How many changes came, how many of them during a press or while typing, and how many had to wait.
    came: [usize; 3],
    waited: bool,
    /// Nothing new for the moment.
    calm: bool,
}

impl Guests {
    fn new(t: &mut Trial, seed: u64) -> Self {
        let mut sit = |n: u64| t.b.sit(&format!("guest {n}"), n == 3, n);
        Self {
            who: vec![sit(2), sit(3)],
            dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            asked: None,
            came: [0; 3],
            waited: false,
            calm: false,
        }
    }

    fn disturb(&mut self, t: &mut Trial) {
        // What has landed with this frame.
        t.enter(t.b.doc.me, false);
        if self.asked.is_none() && !self.calm && self.dice.next(4) == 0 {
            self.ask(t);
        }
        let Some((who, undo)) = self.asked else {
            return;
        };
        let (hand, chosen) = (t.b.hand(&t.r), t.b.chosen(&t.r));
        let busy = t.b.drawing();
        t.b.let_others(&mut t.r);
        assert_eq!(t.b.hand(&t.r), hand, "{:#?}", t.said);
        let there: HashSet<Id> = t.r.document().iter().map(Drawn::id).collect();
        let left: Vec<Id> = chosen.into_iter().filter(|i| there.contains(i)).collect();
        assert_eq!(t.b.chosen(&t.r), left, "{:#?}", t.said);
        if t.b.is_waiting() {
            self.waited = true;
            return;
        }
        t.enter(who, undo);
        self.asked = None;
        self.came[0] += 1;
        self.came[1] += usize::from(busy);
        self.came[2] += usize::from(std::mem::take(&mut self.waited));
    }

    fn ask(&mut self, t: &mut Trial) {
        let d = &mut self.dice;
        let who = self.who[d.next(2) as usize];
        let held = t.b.held_ids(&t.r);
        let all = t.r.document();
        let mut ids: Vec<Id> = Vec::new();
        if !held.is_empty() && d.next(2) == 0 {
            ids.push(held[d.next(held.len() as u64) as usize]);
        } else if !all.is_empty() {
            let one = &all[all.len() - 1 - d.next(all.len().min(6) as u64) as usize];
            let keys = crate::select::with_group(one.key, &mut t.r);
            ids.extend(keys.iter().filter_map(|&k| t.r.drawn(k)).map(|d| d.id()));
        }
        let place = t.r.place().clone();
        let pt = t.b.scale / t.b.cam.zoom;
        let at = d.place().map(|v| (v - 600.0) / t.b.cam.zoom);
        let at = [0, 1].map(|i| t.b.cam.center[i] + at[i]);
        let color = [d.next(200) as u8, 90, 160, 255];
        let deed = match d.next(9) {
            0..=2 => Deed::Shift(ids, at.map(|v| (v % 40.0) * pt * 0.5), place),
            3 => Deed::Color(ids, color),
            4 => Deed::Remove(ids),
            5 | 6 => Deed::Undo,
            7 => Deed::Redo,
            _ => Deed::Add(t.b.written(who, &place, at, 20.0 * pt, "Nein!", color)),
        };
        let what = match &deed {
            Deed::Shift(i, by, _) => format!("moves {i:?} by {by:?}"),
            Deed::Color(i, _) => format!("colors {i:?}"),
            Deed::Remove(i) => format!("removes {i:?}"),
            Deed::Add(_) | Deed::Change(..) => "writes".into(),
            Deed::Undo => "takes back".into(),
            Deed::Redo => "does again".into(),
        };
        t.said.push(format!("   {who} {what}"));
        self.asked = Some((who, matches!(deed, Deed::Undo)));
        t.b.ask(who, deed);
    }
}

#[cfg(test)]
fn differ(t: &Trial, a: &[String], b: &[String], what: &str) {
    let gone: Vec<_> = a.iter().filter(|s| !b.contains(s)).take(5).collect();
    let new: Vec<_> = b.iter().filter(|s| !a.contains(s)).take(5).collect();
    if !gone.is_empty() || !new.is_empty() {
        let did = t.said.iter().filter(|s| *s != "Undo" && *s != "Redo");
        let did: Vec<_> = did.filter(|s| !s.starts_with("Move")).collect();
        panic!("{what}: missing {gone:#?} new {new:#?} after {did:#?}");
    }
}

/// Several computers with the same drawing. The first one has it from the beginning, and what the others change goes
/// through it, late, and not at all while a line is cut.
#[cfg(test)]
struct Together {
    all: Vec<Trial>,
    /// On the way from and to the first one. None: cut.
    lines: Vec<Option<[std::collections::VecDeque<Vec<u8>>; 2]>>,
    /// Images that were sent.
    images: usize,
    /// Words about strokes that are being drawn, for whom and from whom. They may be lost or overtake each other.
    words: Vec<(usize, u64, Place, Vec<u8>, Instant)>,
    dice: Dice,
    /// So many times one was seen, and something in the hand of somebody else.
    grown: usize,
    held: usize,
    /// The hands that were full at somebody, and those of them that are not any more.
    full: Vec<(usize, u16, u32)>,
    emptied: HashSet<(usize, u16, u32)>,
}

#[cfg(test)]
impl Together {
    fn new(mut first: Trial, count: usize) -> Self {
        first.b.share(&mut first.r).unwrap();
        let mut all = vec![first];
        for i in 1..count {
            let parcels = {
                let b = &mut all[0].b;
                b.shared.as_mut().unwrap().merge.since(&b.doc, &[])
            };
            let messages: Vec<Vec<u8>> = parcels.into_iter().map(|p| p.encode()).collect();
            let number = 1 + i as u64;
            let (m, doc) = crate::merge::Merge::join(number, &messages).unwrap();
            let mut t = Trial::new();
            t.b.settings.me = number;
            let strokes = m.strokes(&doc).into_iter();
            let strokes = strokes.map(|d| (d.place.clone(), d.stroke().clone()));
            let rank = |s: &Stroke| doc.rank(s.extra().layer);
            t.r.open_layers(strokes.collect(), &Place::root(), rank)
                .unwrap();
            t.b.reset(all[0].b.cam, doc.clone(), &mut t.r);
            t.b.joined(m, &mut t.r);
            t.given.clear();
            all.push(t);
        }
        let lines = (1..count).map(|_| Some(Default::default())).collect();
        let mut g = Self {
            all,
            lines,
            images: 0,
            words: Vec::new(),
            dice: Dice(number("TRIAL_SEED", 1) * 77 + 1),
            grown: 0,
            held: 0,
            full: Vec::new(),
            emptied: HashSet::new(),
        };
        (1..count).for_each(|i| g.bring(i, 0));
        g.settle();
        g.look();
        g
    }

    /// From here on everybody sees how the others draw.
    fn look(&mut self) {
        let numbers: Vec<u64> = self.all.iter().map(|t| t.b.number()).collect();
        for t in &mut self.all {
            t.words = Some(Vec::new());
            let own = t.b.number();
            for n in numbers.iter().filter(|n| **n != own) {
                t.b.sit_as("Somebody", false, *n, None);
            }
        }
    }

    /// A hand that was empty again is never filled by a late word.
    fn look_at_hands(&mut self) {
        let mut full = Vec::new();
        for (i, t) in self.all.iter().enumerate() {
            full.extend(t.b.full_hands().into_iter().map(|(who, n)| (i, who, n)));
        }
        let gone = self.full.iter().filter(|h| !full.contains(h));
        self.emptied.extend(gone.copied());
        // Unless they still hold it, and what had come was a change from before.
        let holds = |&(i, who, n): &(usize, u16, u32)| {
            let number = self.all[i].b.seated().find(|s| s.0 == who).map(|s| s.1);
            let theirs = self.all.iter().find(|t| Some(t.b.number()) == number);
            theirs.and_then(|t| t.b.own_hand()) == Some(n)
        };
        let again = full.iter().find(|h| self.emptied.contains(h) && !holds(h));
        assert_eq!(again, None, "a hand is full again");
        self.full = full;
    }

    /// The words of all come to all others, or not.
    fn whisper(&mut self) {
        self.look_at_hands();
        for i in 0..self.all.len() {
            let number = self.all[i].b.number();
            let words = self.all[i].words.as_mut().map(std::mem::take);
            let now = self.all[i].now;
            let mut words = words.unwrap_or_default();
            words.retain(|w| now - w.2 < Duration::from_millis(200));
            for (place, w, _) in words {
                for to in (0..self.all.len()).filter(|k| *k != i) {
                    if self.dice.next(3) > 0 {
                        let now = self.all[to].now;
                        self.words.push((to, number, place.clone(), w.clone(), now));
                    }
                }
            }
        }
        while !self.words.is_empty() && self.dice.next(40) > 0 {
            let first = self.dice.next(self.words.len().min(3) as u64) as usize;
            let (to, from, place, w, sent) = self.words.remove(first);
            // No word is on its way for longer than that.
            if self.all[to].now - sent > Duration::from_millis(400) {
                continue;
            }
            let Trial { b, r, .. } = &mut self.all[to];
            let who = b.seated().find(|s| s.1 == from).map(|s| s.0).unwrap();
            let tail = crate::board::growing::Tail::read(&mut crate::merge::Reader(&w));
            let ids = |b: &Board| b.growing().iter().map(|g| g.0).collect::<Vec<_>>();
            let before = ids(b);
            match tail.unwrap().unwrap() {
                crate::board::growing::Tail::Held(h) => b.holds(who, &place, h, r),
                t => b.grows(who, &place, t),
            }
            // Late words bring nothing back that is done.
            let new = ids(b).into_iter().filter(|i| !before.contains(i));
            let r = &self.all[to].r;
            let b = &self.all[to].b;
            new.for_each(|i| assert!(b.find_shown(i, r).is_none(), "{i} again"));
        }
        self.grown += self.all.iter().map(|t| t.b.growing().len()).sum::<usize>();
        let held = self.all.iter().map(|t| t.b.in_other_hands().len());
        self.held += held.sum::<usize>();
        self.look_at_hands();
    }

    /// What was changed at one of them goes on its way.
    fn send(&mut self) {
        self.whisper();
        for i in 0..self.all.len() {
            for m in std::mem::take(&mut self.all[i].out) {
                match i {
                    0 => self.spread(&m, usize::MAX),
                    _ => {
                        if let Some(l) = &mut self.lines[i - 1] {
                            l[1].push_back(m);
                        }
                    }
                }
            }
        }
    }

    fn spread(&mut self, m: &[u8], but: usize) {
        for (k, l) in self.lines.iter_mut().enumerate() {
            if let Some(l) = l.as_mut().filter(|_| k + 1 != but) {
                l[0].push_back(m.to_vec());
            }
        }
    }

    /// The next message on one line. False if there is none.
    fn deliver(&mut self, line: usize, up: bool) -> bool {
        let Some(l) = &mut self.lines[line] else {
            return false;
        };
        let Some(m) = l[usize::from(up)].pop_front() else {
            return false;
        };
        let to = if up { 0 } else { line + 1 };
        let b = &mut self.all[to].b;
        let s = b.shared.as_mut().unwrap();
        s.merge.take(&mut b.doc, &m).unwrap();
        if up {
            self.spread(&m, line + 1);
        }
        self.bring(to, if up { line + 1 } else { 0 });
        true
    }

    /// Images are asked for by their names.
    fn bring(&mut self, to: usize, from: usize) {
        let merge = |t: &Trial| {
            let s = t.b.shared.as_ref().unwrap();
            s.merge.lacking().copied().collect::<Vec<_>>()
        };
        for name in merge(&self.all[to]) {
            if let Some(i) = self.all[from].b.shared_image(&name) {
                let own = crate::photo::read(i.file.clone()).unwrap();
                let s = self.all[to].b.shared.as_mut().unwrap();
                assert!(s.merge.bring(name, &own));
                self.images += 1;
            }
        }
    }

    fn cut(&mut self, line: usize) {
        self.lines[line] = None;
    }

    /// Both say what they have seen, and get the rest.
    fn mend(&mut self, line: usize) {
        if self.lines[line].is_some() {
            return;
        }
        let mut line_new: [std::collections::VecDeque<Vec<u8>>; 2] = Default::default();
        for (k, [from, to]) in [[0, line + 1], [line + 1, 0]].into_iter().enumerate() {
            let version = self.all[to].b.shared.as_ref().unwrap().merge.version();
            let b = &mut self.all[from].b;
            let new = b.shared.as_mut().unwrap().merge.since(&b.doc, &version);
            line_new[k].extend(new.into_iter().map(|p| p.encode()));
        }
        self.lines[line] = Some(line_new);
    }

    /// Everybody has let go of everything, and all messages have come.
    fn settle(&mut self) {
        for t in &mut self.all {
            t.settle();
        }
        (0..self.lines.len()).for_each(|l| self.mend(l));
        for round in 0..400 {
            self.all.iter_mut().for_each(|t| {
                t.frame();
            });
            self.send();
            let mut some = false;
            for l in 0..self.lines.len() {
                while self.deliver(l, true) || self.deliver(l, false) {
                    some = true;
                }
            }
            let waits = |t: &Trial| t.b.shared.as_ref().unwrap().is_busy() || t.b.is_waiting();
            if !some && !self.all.iter().any(waits) && round > 2 {
                return;
            }
        }
        let said: Vec<_> = self.all.iter().map(|t| &t.said).collect();
        panic!("never at rest after {said:#?}");
    }

    /// All see the same.
    fn check(&mut self, seed: u64) {
        let all: Vec<[Vec<String>; 2]> = self.all.iter_mut().map(same_everywhere).collect();
        for (i, one) in all.iter().enumerate().skip(1) {
            for k in 0..2 {
                if one[k] == all[0][k] {
                    continue;
                }
                let differ = one[k].iter().zip(&all[0][k]).filter(|(a, b)| a != b);
                let differ: Vec<_> = differ.take(4).collect();
                let missing: Vec<_> = (all[0][k].iter())
                    .filter(|s| !one[k].contains(s))
                    .take(4)
                    .collect();
                let said = |t: &Trial| {
                    let said = t.said.iter().filter(|s| !s.starts_with("Move"));
                    said.cloned().collect::<Vec<_>>().join(" ")
                };
                let of = |t: &Trial| {
                    let m = &t.b.shared.as_ref().unwrap().merge;
                    m.groups().map(|g| m.say(g)).collect::<Vec<_>>().join("\n")
                };
                if std::env::var("SAY").is_ok() {
                    println!("{}\n---\n{}", of(&self.all[0]), of(&self.all[i]));
                }
                panic!(
                    "seed {seed}, number {i}, {} and {}: {differ:#?} missing {missing:#?}\n{}\n{}",
                    all[0][k].len(),
                    one[k].len(),
                    said(&self.all[0]),
                    said(&self.all[i])
                );
            }
        }
    }
}

/// A drawing without anything that is only of one computer: the strokes, bottom first, then the rest.
#[cfg(test)]
fn same_everywhere(t: &mut Trial) -> [Vec<String>; 2] {
    let p = t.b.rest().picture(&mut t.r);
    let id = |i: Id| match i.is_none() {
        true => String::new(),
        false => format!("{}.{}", p.doc.people[usize::from(i.who)].number, i.n),
    };
    let one = |d: &Drawn| {
        let (s, e) = (d.stroke(), d.stroke().extra());
        let mut sum = std::hash::DefaultHasher::new();
        let image = e.image.as_ref().map(|i| (&i.data.file, i.uv));
        // In a file, there is no zero below zero.
        let points: Vec<_> = s.points.iter().map(|p| p.map(|v| v + 0.0)).collect();
        let line = (points, s.width, &s.pressure, s.curve, &s.handles, &d.place);
        format!("{line:?} {image:?} {:?}", e.text).hash(&mut sum);
        let arrow = e.arrow.map(|a| (id(a.from), id(a.to)));
        let card = e.card.as_ref().map(|c| (&c.author, &c.source, id(c.on)));
        format!(
            "{} layer {} group {} {} {:?} {:?} {} {arrow:?} {card:?} {:x} {:?}",
            id(s.id),
            id(e.layer),
            id(e.group),
            e.locked,
            s.color,
            e.fill,
            e.glow,
            sum.finish(),
            e.text.as_ref().map(|t| &t.content)
        )
    };
    let layers = p
        .doc
        .layers
        .iter()
        .map(|l| format!("{} {}", id(l.id), l.name));
    let marks = p.doc.marks.iter();
    let marks = marks.map(|m| format!("{} {} {:?} {:?}", id(m.id), m.name, m.at, m.cam));
    let mut rest: Vec<String> = layers.chain(marks).collect();
    rest.push(format!("{:?}", p.doc.pattern));
    [p.strokes.iter().map(one).collect(), rest]
}

/// Two or more computers that are connected through the network of this one.
#[cfg(test)]
struct Meeting {
    all: Vec<(Trial, crate::session::Session)>,
    start: Instant,
}

#[cfg(test)]
impl Meeting {
    fn new(mut first: Trial, name: &str) -> Self {
        use crate::link::Reach;
        first.b.share(&mut first.r).unwrap();
        first.online = true;
        let number = first.b.number();
        let s = crate::session::Session::host(Reach::Here, None, None, name, number, || {});
        Self {
            all: vec![(first, s)],
            start: Instant::now(),
        }
    }

    fn come(&mut self, name: &str, number: u64) {
        self.until("an invitation", |m| m.all[0].1.seen().invitation.is_some());
        let text = self.all[0].1.seen().invitation.unwrap();
        let to = crate::link::Invitation::find(&text).unwrap().unwrap();
        let mut t = Trial::new();
        t.b.settings.me = number;
        t.online = true;
        let s =
            crate::session::Session::join(crate::link::Reach::Here, to, None, name, number, || {});
        self.all.push((t, s));
    }

    /// One frame of all windows.
    fn frame(&mut self) {
        use crate::session::Event;
        for (t, s) in &mut self.all {
            t.now = Instant::now();
            t.b.clock(t.now);
            for e in s.step(
                "Plan",
                self.start.elapsed().as_secs_f64(),
                &mut t.b,
                &mut t.r,
            ) {
                match e {
                    Event::Met(..) | Event::Left(_) => {}
                    Event::Came(name) => t.said.push(format!("{name} is here")),
                    Event::Known(key, name, _) => t.said.push(format!("knows {name} {key:?}")),
                    Event::Back(r) => t.said.push(crate::people::together(&r)),
                    Event::Overruled(with, p) => t.mine.push((with, p)),
                    Event::Opened(d) => {
                        let rank = |s: &Stroke| d.doc.rank(s.extra().layer);
                        t.r.open_layers(d.strokes, &d.at, rank).unwrap();
                        t.b.as_number = Some(d.number);
                        t.b.reset(d.cam, d.doc.clone(), &mut t.r);
                        t.b.joined(d.merge, &mut t.r);
                        t.given.clear();
                        s.opened(&mut t.b);
                    }
                    Event::Over(why) => t.said.push(format!("over {why:?}")),
                    Event::Failed(e) => panic!("{e}"),
                    Event::Asks => t.said.push("somebody asks".into()),
                    Event::Mute(why) => t.said.push(format!("mute: {why}")),
                    Event::Hidden(why) => t.said.push(format!("hidden: {why}")),
                    Event::Table(name) => t.said.push(format!("table of {name}")),
                    Event::Keeps(name) => t.said.push(format!("{name} keeps it")),
                    Event::Handed(all) => {
                        for h in &all {
                            t.b.hire(&h.who.name);
                            t.b.take_place(h);
                        }
                        t.said.push(format!("got {}", all.len()));
                    }
                }
            }
            t.b.tick(t.now, &mut t.r);
            t.b.let_others(&mut t.r);
            t.b.show_live(&mut t.r).unwrap();
            t.b.scene(&t.r);
            t.r.frame(t.b.cam).unwrap();
            t.r.finish();
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    /// Frames until something is so.
    fn until(&mut self, what: &str, is: impl Fn(&mut Self) -> bool) {
        let start = Instant::now();
        while !is(self) {
            self.frame();
            if start.elapsed().as_secs() >= patience() {
                for (t, s) in &mut self.all {
                    let shared = t.b.shared.as_ref();
                    let busy = shared.map(|s| (s.is_busy(), s.merge.lacking().count()));
                    let n = t.r.document().len();
                    println!("{n} strokes, busy and lacking {busy:?}, {:?}", s.seen());
                }
                panic!("no {what}");
            }
        }
    }

    fn let_in(&mut self, name: &str) {
        self.until("question", |m| {
            m.all[0].1.seen().asking.iter().any(|a| a.1 == name)
        });
        let guest = self.all[0].1.seen().asking[0].0;
        let (t, s) = &mut self.all[0];
        s.let_in(guest, true, "Plan", &mut t.b, &mut t.r);
        self.until("drawing", |m| {
            let all = m.all.iter().skip(1);
            all.map(|a| a.1.seen().state)
                .all(|s| s == crate::session::State::Joined)
        });
    }

    fn same(&mut self) -> bool {
        let busy = |t: &Trial| t.b.shared.as_ref().is_some_and(|s| s.is_busy());
        if self.all.iter().any(|a| busy(&a.0)) {
            return false;
        }
        let all: Vec<_> = self
            .all
            .iter_mut()
            .map(|a| same_everywhere(&mut a.0))
            .collect();
        all.iter().all(|a| *a == all[0])
    }
}

/// A few bytes of it are others, missing or there twice.
#[cfg(test)]
fn damage(m: &mut Vec<u8>, below: &mut impl FnMut(usize) -> usize) {
    for _ in 0..=below(4) {
        let at = below(m.len());
        match below(4) {
            0 => m.truncate(at.max(1)),
            1 => m[at] ^= 1 << below(8),
            2 => m[at] = below(256) as u8,
            _ => {
                let end = (at + 9).min(m.len());
                m[at..end].fill(255);
            }
        }
    }
}
