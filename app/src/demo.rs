//! A film of the app, made by the app: the real canvas, used the way a person and agents use it, only without waiting
//! for them. What happens is in `plot`, what Rune shows over the canvas is painted in `over`.
//!
//! `DEMO_OUT=folder cargo test --release demo -- --ignored` writes `picture.mp4` and `events.txt` there, with
//! `DEMO_STILLS=3,12.5` only pictures of these seconds. `DEMO_FOOD` is the folder with the photos.

mod over;
mod plot;

use crate::board::{Act, Board, Call};
use crate::font::Layout;
use crate::input::{Input, Tool};
use crate::trial::Trial;
use backend_capsule::TileRenderer;
use over::Picture;
use rune_json::Value;
use std::collections::HashMap;
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

type P = [f64; 2];
const SIZE: [u32; 2] = [1920, 1080];
const FPS: f64 = 60.0;
/// What Rune shows is this much larger than in a window without a sharp screen.
const POINTS: f64 = 1.5;

/// Slow, quick, slow.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[derive(Clone, Copy, PartialEq)]
enum Hand {
    None,
    Pen([u8; 3], f64),
    Arrow,
    Text,
}

/// What an agent does, and when.
struct Deed {
    at: f64,
    agent: &'static str,
    tool: &'static str,
    /// `$name` stands for the id of something.
    says: String,
    /// The name that the id of what comes out of it gets.
    name: &'static str,
}

/// The view on its way from one to another: from when to when, and the middle and the zoom of both.
struct Flight {
    from: f64,
    to: f64,
    a: (P, f64),
    b: (P, f64),
}

/// A picture of the canvas, and all that is painted over it. That is done beside the next one.
struct Shot {
    picture: Picture,
    scene: crate::board::Scene,
    now: f64,
    dusk: f64,
    hand: Hand,
    /// Where the pointer of the person is, and how large everything is seen.
    at: P,
    zoom: f64,
    captions: Vec<(f64, f64, &'static str)>,
    end: Option<f64>,
}

impl Shot {
    fn paint(mut self) -> Vec<u8> {
        let mut p = std::mem::replace(
            &mut self.picture,
            Picture {
                rgba: Vec::new(),
                size: [0; 2],
            },
        );
        let off = self
            .end
            .map_or(0.0, |e| ((self.now - e) / 0.9).clamp(0.0, 1.0));
        if off < 1.0 {
            p.others(&self.scene, POINTS, self.dusk);
            self.pointer(&mut p);
            for &(from, to, words) in &self.captions {
                let there = ((self.now - from) / 0.3)
                    .min((to - self.now) / 0.3)
                    .clamp(0.0, 1.0);
                if there > 0.0 {
                    p.caption(words, ease(there), self.dusk);
                }
            }
        }
        if let Some(e) = self.end {
            plot::last(&mut p, off, self.now - e);
        }
        p.rgba
    }

    fn pointer(&self, p: &mut Picture) {
        let [x, y] = self.at;
        let (ink, paper) = if self.dusk > 0.5 {
            ([235; 3], [20; 3])
        } else {
            ([20, 24, 38], [255; 3])
        };
        match self.hand {
            Hand::None => {}
            Hand::Pen(c, wide) => {
                let r = (wide / 2.0 * self.zoom).max(5.0) + 4.0;
                let b = [x - r, y - r, 2.0 * r, 2.0 * r];
                p.edge(b, r, 5.0, paper, 0.9);
                p.edge(b, r, 2.5, c, 1.0);
            }
            Hand::Arrow => p.arrow([x, y], 1.9, ink, paper, 1.0),
            Hand::Text => {
                for (wide, c) in [(6.0, paper), (2.6, ink)] {
                    p.line(&[[x, y - 17.0], [x, y + 17.0]], wide, c, 1.0);
                    for end in [y - 17.0, y + 17.0] {
                        p.line(&[[x - 5.0, end], [x + 5.0, end]], wide, c, 1.0);
                    }
                }
            }
        }
    }
}

/// Paints what comes, in order, and hands it to ffmpeg.
struct Camera {
    to: SyncSender<Shot>,
    done: JoinHandle<()>,
}

impl Camera {
    fn new(file: std::path::PathBuf) -> Self {
        let (to, shots) = sync_channel::<Shot>(8);
        let done = std::thread::spawn(move || {
            let mut c = Command::new("ffmpeg");
            c.args(["-y", "-hide_banner", "-loglevel", "error"])
                .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
                .args(["-s", &format!("{}x{}", SIZE[0], SIZE[1])])
                .args(["-r", &FPS.to_string(), "-i", "-"])
                .args([
                    "-vf",
                    "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                ])
                .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "12"])
                .args(["-color_primaries", "bt709", "-color_trc", "bt709"])
                .args(["-colorspace", "bt709", "-color_range", "tv"])
                .arg(file)
                .stdin(Stdio::piped());
            let mut c = c.spawn().expect("ffmpeg");
            let mut to = c.stdin.take().expect("a way in");
            loop {
                // A few at once, on as many threads.
                let Ok(first) = shots.recv() else { break };
                let all: Vec<Shot> = std::iter::once(first)
                    .chain(shots.try_iter().take(5))
                    .collect();
                let all: Vec<Vec<u8>> = std::thread::scope(|s| {
                    let all: Vec<_> = all
                        .into_iter()
                        .map(|shot| s.spawn(|| shot.paint()))
                        .collect();
                    all.into_iter()
                        .map(|a| a.join().expect("a picture"))
                        .collect()
                });
                all.iter()
                    .for_each(|p| to.write_all(p).expect("ffmpeg takes it"));
            }
            drop(to);
            assert!(c.wait().expect("ffmpeg").success());
        });
        Self { to, done }
    }
}

struct Film {
    t: Trial,
    /// Seconds and pictures since the start.
    now: f64,
    count: u64,
    flight: Flight,
    hand: Hand,
    /// Where the pointer of the person is on the canvas.
    at: P,
    deeds: Vec<Deed>,
    ids: HashMap<String, String>,
    /// From, to, words.
    captions: Vec<(f64, f64, &'static str)>,
    end: Option<f64>,
    /// What was said first, and stays.
    first: Option<bench_core::Id>,
    /// For the music.
    events: Vec<(f64, &'static str)>,
    out: std::path::PathBuf,
    stills: Vec<f64>,
    camera: Option<Camera>,
}

impl Film {
    fn new() -> Self {
        let out: std::path::PathBuf = std::env::var_os("DEMO_OUT").expect("DEMO_OUT").into();
        let stills = std::env::var("DEMO_STILLS").unwrap_or_default();
        let stills: Vec<f64> = stills.split(',').filter_map(|s| s.parse().ok()).collect();
        let ms = Duration::from_millis;
        let mut t = Trial::with_time([ms(8), ms(8)], SIZE);
        t.b.scale = 1.0;
        let camera = stills
            .is_empty()
            .then(|| Camera::new(out.join("picture.mp4")));
        let home = ([960.0, 540.0], 1.0);
        Self {
            t,
            now: 0.0,
            count: 0,
            flight: Flight {
                from: 0.0,
                to: 0.0,
                a: home,
                b: home,
            },
            hand: Hand::None,
            at: [0.0; 2],
            deeds: Vec::new(),
            ids: HashMap::new(),
            captions: Vec::new(),
            end: None,
            first: None,
            events: Vec::new(),
            out,
            stills,
            camera,
        }
    }

    fn event(&mut self, what: &'static str) {
        self.events.push((self.now, what));
    }

    fn view(&self) -> (P, f64) {
        let f = &self.flight;
        let part = if f.to > f.from {
            ease((self.now - f.from) / (f.to - f.from))
        } else {
            1.0
        };
        let (za, zb) = (f.a.1, f.b.1);
        let zoom = za * (zb / za).powf(part);
        // Something at rest in both views goes straight.
        let part = if (zb - za).abs() < 1e-6 {
            part
        } else {
            (1.0 / za - 1.0 / zoom) / (1.0 / za - 1.0 / zb)
        };
        (
            [0, 1].map(|i| f.a.0[i] + (f.b.0[i] - f.a.0[i]) * part),
            zoom,
        )
    }

    /// From now on, for so many seconds, the view goes there.
    fn fly(&mut self, middle: P, zoom: f64, long: f64) {
        self.flight = Flight {
            from: self.now,
            to: self.now + long,
            a: self.view(),
            b: (middle, zoom),
        };
    }

    fn pixel(&self, p: P) -> P {
        let (c, z) = self.view();
        [0, 1].map(|i| (p[i] - c[i]) * z + f64::from(SIZE[i]) / 2.0)
    }

    fn input(&mut self, e: Input) {
        self.t.b.clock(self.t.now);
        self.t.b.handle(self.t.now, e, &mut self.t.r).unwrap();
    }

    fn act(&mut self, a: Act) {
        self.t.b.clock(self.t.now);
        self.t.b.act(a, &mut self.t.r).unwrap();
    }

    fn asks(
        b: &mut Board,
        r: &mut TileRenderer,
        agent: &str,
        tool: &str,
        says: &str,
    ) -> Option<Value> {
        let says = rune_json::parse_owned(says).unwrap_or_else(|e| panic!("{tool}: {e:?} {says}"));
        let c: Call = crate::agents::read(tool, &says).unwrap_or_else(|e| panic!("{tool}: {e}"));
        let a = b
            .call(agent, &c, r)
            .unwrap_or_else(|e| panic!("{agent} {tool}: {e}"));
        a.map(|a| a.json)
    }

    fn frame(&mut self) {
        self.count += 1;
        self.now = self.count as f64 / FPS;
        self.t.now += Duration::from_secs_f64(1.0 / FPS);
        let (center, zoom) = self.view();
        (self.t.b.cam.center, self.t.b.cam.zoom) = (center, zoom);
        self.t.b.tick(self.t.now, &mut self.t.r);
        // One after the other, as they come in through the socket.
        if let Some(i) = self.deeds.iter().position(|d| d.at <= self.now) {
            let d = &self.deeds[i];
            let mut says = d.says.clone();
            let mut names: Vec<(&String, &String)> = self.ids.iter().collect();
            names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
            for (name, id) in names {
                says = says.replace(&format!("${name}"), id);
            }
            if let Some(v) = Self::asks(&mut self.t.b, &mut self.t.r, d.agent, d.tool, &says) {
                let d = self.deeds.remove(i);
                if let Some(id) = v.get("id").and_then(Value::as_str) {
                    self.ids.insert(d.name.into(), id.into());
                }
                self.event(d.tool);
            }
        }
        self.t.b.let_others(&mut self.t.r);
        self.t.b.travel(&mut self.t.r);
        self.t.b.show_live(&mut self.t.r).unwrap();
        let scene = self.t.b.scene(&self.t.r);
        let still = self.stills.iter().any(|s| (s - self.now).abs() < 0.5 / FPS);
        for _ in 0..60 {
            let sharp = self.t.r.frame(self.t.b.cam).unwrap().sharp;
            self.t.r.finish();
            if sharp || (self.camera.is_none() && !still) {
                break;
            }
        }
        if self.camera.is_none() && !still {
            return;
        }
        let shot = Shot {
            picture: Picture {
                rgba: self.t.r.read_pixels().unwrap(),
                size: SIZE.map(|v| v as usize),
            },
            scene,
            now: self.now,
            dusk: f64::from(self.t.b.look.dusk),
            hand: self.hand,
            at: self.pixel(self.at),
            zoom,
            captions: self.captions.clone(),
            end: self.end,
        };
        if let Some(c) = &self.camera {
            c.to.send(shot).expect("the camera runs");
        } else {
            let png = crate::photo::encode(&shot.paint(), SIZE[0], SIZE[1]).unwrap();
            std::fs::write(self.out.join(format!("still-{:05.1}.png", self.now)), png).unwrap();
        }
    }

    fn until(&mut self, when: f64) {
        if self.now > when + 0.05 {
            println!("{:.2} s late at {when}", self.now - when);
        }
        while self.now + 0.5 / FPS < when {
            self.frame();
        }
    }

    /// The pointer goes there in so many seconds.
    fn go(&mut self, to: P, long: f64) {
        let from = self.at;
        let n = (long * FPS).round().max(1.0) as usize;
        for i in 1..=n {
            let t = ease(i as f64 / n as f64);
            self.at = [0, 1].map(|k| from[k] + (to[k] - from[k]) * t);
            self.input(Input::Move(self.pixel(self.at)));
            self.frame();
        }
    }

    /// Draws a line through these points in so many seconds.
    fn draw(&mut self, way: &[P], long: f64) {
        let far = |w: &[P]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let all: f64 = way.windows(2).map(far).sum();
        self.at = way[0];
        self.input(Input::Move(self.pixel(self.at)));
        self.input(Input::Primary(true));
        self.event("draw");
        let n = (long * FPS).round().max(1.0) as usize;
        let (mut i, mut done) = (0, 0.0);
        for k in 1..=n {
            let to = all * k as f64 / n as f64;
            while i + 1 < way.len() {
                let l = far(&way[i..i + 2]);
                if done + l > to + 1e-9 {
                    let t = (to - done) / l;
                    self.at = [0, 1].map(|j| way[i][j] + (way[i + 1][j] - way[i][j]) * t);
                    break;
                }
                (done, i) = (done + l, i + 1);
                self.at = way[i];
                self.input(Input::Move(self.pixel(self.at)));
            }
            self.input(Input::Move(self.pixel(self.at)));
            if k < n {
                self.frame();
            }
        }
        self.input(Input::Primary(false));
        self.event("lift");
        self.frame();
    }

    /// Writes by hand: the letters of the app, as somebody writes them.
    fn write(&mut self, words: &str, at: P, em: f64, long: f64) {
        let lines = Layout::new(words, 0.0).lines;
        let ways: Vec<Vec<P>> = lines.iter().map(over::way).collect();
        let put = |p: &P| {
            let (x, y) = (p[0] * em, p[1] * em);
            let up = 2.6 * (x / em * 1.7).sin() + 0.05 * -x.min(260.0) * 0.6;
            [
                at[0] + x - 0.16 * y + (y * 0.09).sin() * em * 0.02,
                at[1] + y + up * em / 70.0,
            ]
        };
        let far = |w: &[P]| {
            w.windows(2)
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum::<f64>()
                + 0.45
        };
        let all: f64 = ways.iter().map(|w| far(w)).sum();
        let start = self.now;
        let mut done = 0.0;
        for w in &ways {
            done += far(w);
            let w: Vec<P> = w.iter().map(put).collect();
            let end = start + long * done / all;
            let hop = 0.2 * (end - self.now);
            self.go(w[0], hop);
            self.draw(&w, end - self.now);
        }
    }

    fn typing(&mut self, begun: &str, more: &str, long: f64) {
        let start = self.now;
        let letters: Vec<(usize, char)> = more.char_indices().collect();
        for (k, (i, c)) in letters.iter().enumerate() {
            self.until(start + long * (k + 1) as f64 / letters.len() as f64);
            let s = format!("{begun}{}", &more[..i + c.len_utf8()]);
            self.act(Act::Type(s.clone(), s.len(), s.len()));
            self.event("key");
        }
    }

    fn click(&mut self) {
        self.input(Input::Primary(true));
        self.frame();
        self.input(Input::Primary(false));
        self.frame();
    }

    /// Writes a text there, and is done with it.
    fn say(&mut self, words: &str, at: P, size: u8, long: f64) {
        self.input(Input::Use(Tool::Text));
        self.input(Input::Size(size));
        self.hand = Hand::Text;
        self.go(at, 0.35);
        self.click();
        // As on a Mac, it is gone while somebody types.
        self.hand = Hand::None;
        self.typing("", words, long);
        self.act(Act::EndTyping);
        self.event("sent");
    }

    /// Takes away what was said to agents, all but the first.
    fn close_words(&mut self) {
        let words = self.t.b.scene(&self.t.r).words;
        for w in words {
            if Some(w.group) != self.first {
                self.act(Act::CloseWord(w.group));
            }
        }
    }

    /// Takes hold of something and lets it go elsewhere.
    fn push(&mut self, from: P, by: P, long: f64) {
        self.go(from, 0.22);
        self.input(Input::Primary(true));
        self.frame();
        self.event("grab");
        self.go([from[0] + by[0], from[1] + by[1]], long);
        self.input(Input::Primary(false));
        self.event("drop");
        self.frame();
    }

    fn later(
        &mut self,
        at: f64,
        agent: &'static str,
        tool: &'static str,
        name: &'static str,
        says: impl Into<String>,
    ) {
        self.deeds.push(Deed {
            at,
            agent,
            tool,
            name,
            says: says.into(),
        });
        self.deeds.sort_by(|a, b| a.at.total_cmp(&b.at));
    }

    /// What `scout` sees at the table now, for whoever writes the plot, and the names for what is new.
    fn look(&mut self) -> Value {
        loop {
            if let Some(v) = Self::asks(&mut self.t.b, &mut self.t.r, "scout", "table_look", "{}") {
                return v;
            }
            self.frame();
        }
    }

    /// The id of the card with this title, or of the first thing for which `is` holds.
    fn know(&mut self, name: &str, list: &str, is: impl Fn(&Value) -> bool) {
        let v = self.look();
        let all = v.get(list).and_then(Value::as_array).unwrap_or_default();
        let one = all
            .iter()
            .find(|v| is(v))
            .unwrap_or_else(|| panic!("no {name} in {v}"));
        let id = one.get("id").and_then(Value::as_str).expect("an id");
        self.ids.insert(name.into(), id.into());
    }

    /// The middle of something, by its name.
    fn middle(&mut self, name: &str) -> P {
        let id = self
            .ids
            .get(name)
            .unwrap_or_else(|| panic!("no {name}"))
            .clone();
        let (who, n) = id.split_once('.').unwrap();
        let id = bench_core::Id {
            who: who.parse().unwrap(),
            n: n.parse().unwrap(),
        };
        let d = self
            .t
            .b
            .find_shown(id, &self.t.r)
            .unwrap_or_else(|| panic!("{name} is gone"));
        let b = self.t.r.bounds(&[d.key]).unwrap();
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
    }

    fn done(mut self) {
        let lines = self.events.iter().map(|(t, e)| format!("{t:.3} {e}\n"));
        std::fs::write(self.out.join("events.txt"), lines.collect::<String>()).unwrap();
        println!("{:.1} s", self.now);
        if let Some(Camera { to, done }) = self.camera.take() {
            drop(to);
            done.join().unwrap();
        }
    }
}

#[test]
#[ignore = "makes a film"]
fn demo() {
    let mut f = Film::new();
    plot::play(&mut f);
    f.done();
}
