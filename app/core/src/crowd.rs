//! Simulated others: they draw, write, move and take back things, so that one can see and measure what several do
//! at one board before there is anybody else.

use crate::board::{Board, Deed};
use crate::brand::PENS;
use backend_capsule::{Drawn, TileRenderer};
use bench_core::{Id, ImageData, Stroke, deep::Place};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

type P = [f64; 2];

const NAMES: [(&str, bool); 6] = [
    ("Mia", false),
    ("scout", true),
    ("skeptic", true),
    ("Ben", false),
    ("orderer", true),
    ("Kim", false),
];
const WORDS: [&str; 6] = [
    "Who pays for it?",
    "Ask ten people first",
    "Too large",
    "Start small",
    "What if not?",
    "Yes!",
];
/// Things that one has on the canvas at most. Then the oldest one goes.
const MOST: usize = 40;
/// Seconds between two rounds of a job.
const PAUSE: f64 = 5.0;

/// Numbers that look random and are the same every time.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    /// From 0 to 1.
    fn part(&mut self) -> f64 {
        self.next(1 << 20) as f64 / f64::from(1 << 20)
    }
}

struct Thing {
    ids: Vec<Id>,
    at: P,
}

struct One {
    who: u16,
    color: [u8; 4],
    /// When the next thing happens, in seconds.
    next: f64,
    /// Where they are at the moment.
    at: P,
    own: Vec<Thing>,
}

pub struct Crowd {
    all: Vec<One>,
    dice: Dice,
    /// Changes per second, of each.
    rate: f64,
    /// Where they work, and how much of it was seen when they came.
    place: Place,
    view: [f64; 4],
    /// Units per point.
    pt: f64,
    /// What they have to do, if it is more than scribbling.
    job: Option<Job>,
}

impl Crowd {
    /// They work where the view is now.
    pub fn new(count: usize, rate: f64, b: &mut Board, r: &TileRenderer, seed: u64) -> Self {
        let half = b.size.map(|v| v / 2.0 / b.cam.zoom);
        let [x, y] = b.cam.center;
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut all = Vec::new();
        for i in 0..count {
            let (name, agent) = NAMES[i % NAMES.len()];
            // Numbers that no real one has.
            let who = b.sit(name, agent, 1000 + i as u64);
            let [red, green, blue] = PENS[[1, 3, 2, 5][i % 4]];
            all.push(One {
                who,
                color: [red, green, blue, 255],
                next: dice.part() / rate,
                at: [
                    x + (dice.part() - 0.5) * half[0],
                    y + (dice.part() - 0.5) * half[1],
                ],
                own: Vec::new(),
            });
        }
        Self {
            all,
            dice,
            rate,
            place: r.place().clone(),
            view: [x - half[0], y - half[1], x + half[0], y + half[1]],
            pt: b.scale / b.cam.zoom,
            job: None,
        }
    }

    /// They bring these pictures, one after the other, and order them once all are there.
    pub fn bring(mut self, pictures: mpsc::Receiver<Picture>) -> Self {
        self.job = Some(Job {
            pictures,
            all: Vec::new(),
            groups: Vec::new(),
            arrived: false,
            round: 0,
            rests: None,
        });
        self
    }

    /// Everything that is due by now, in seconds.
    pub fn step(&mut self, now: f64, b: &mut Board, r: &TileRenderer) {
        for i in 0..self.all.len() {
            // After a rest of the window they do not catch up.
            self.all[i].next = self.all[i].next.max(now - 0.1);
            while self.all[i].next <= now {
                match self.job.take() {
                    Some(mut job) => {
                        self.work(&mut job, i, now, b, r);
                        self.job = Some(job);
                    }
                    None => self.act(i, b),
                }
                self.all[i].next += (0.5 + self.dice.part()) / self.rate;
            }
        }
    }

    fn act(&mut self, i: usize, b: &mut Board) {
        let d = &mut self.dice;
        let one = &mut self.all[i];
        let own = one.own.len() as u64;
        let deed = match d.next(20) {
            _ if one.own.len() >= MOST => Deed::Remove(one.own.remove(0).ids),
            0..=2 if own > 0 => {
                let thing = &mut one.own[d.next(own) as usize];
                let by = [d.part() - 0.5, d.part() - 0.5].map(|v| v * 120.0 * self.pt);
                thing.at = [0, 1].map(|k| thing.at[k] + by[k]);
                one.at = thing.at;
                Deed::Shift(thing.ids.clone(), by, self.place.clone())
            }
            3 if own > 0 => {
                let thing = &one.own[d.next(own) as usize];
                one.at = thing.at;
                let [r, g, bl] = PENS[d.next(6) as usize];
                Deed::Color(thing.ids.clone(), [r, g, bl, 255])
            }
            4 if own > 4 => {
                let gone = one.own.remove(d.next(own) as usize);
                one.at = gone.at;
                Deed::Remove(gone.ids)
            }
            5 => Deed::Undo,
            6 => Deed::Redo,
            n => {
                // Mostly near what they did last, but not beyond where they work.
                for k in 0..2 {
                    let (lo, hi) = (self.view[k], self.view[k + 2]);
                    let to = one.at[k] + (d.part() - 0.5) * (hi - lo) * 0.5;
                    let room = (hi - lo) * 0.08;
                    one.at[k] = to.clamp(lo + room, hi - room * 3.0);
                }
                let new = if n < 12 {
                    let word = WORDS[d.next(WORDS.len() as u64) as usize];
                    b.written(
                        one.who,
                        &self.place,
                        one.at,
                        22.0 * self.pt,
                        word,
                        one.color,
                    )
                } else {
                    vec![scribble(d, one, &self.place, self.pt, b)]
                };
                one.own.push(Thing {
                    ids: new.iter().map(Drawn::id).collect(),
                    at: one.at,
                });
                Deed::Add(new)
            }
        };
        let (dx, dy) = (self.view[2] - self.view[0], self.view[3] - self.view[1]);
        b.point(one.who, &self.place, one.at, dx.max(dy));
        b.ask(one.who, deed);
    }
}

/// An image, what it is called, and what it belongs to.
pub struct Picture {
    pub name: String,
    pub group: String,
    pub data: Arc<ImageData>,
}

struct Job {
    pictures: mpsc::Receiver<Picture>,
    all: Vec<Placed>,
    /// Their names, and whether the heading is there.
    groups: Vec<(String, bool)>,
    /// All pictures are on the canvas.
    arrived: bool,
    /// They order them, scatter them, order them again and so on, with a rest in between until this time.
    round: usize,
    rests: Option<f64>,
}

struct Placed {
    /// The image, and the letters below it.
    ids: Vec<Id>,
    group: usize,
    ordered: bool,
}

/// Reads all images in a folder. Those in folders inside of it belong together.
pub fn pictures_in(folder: &Path) -> anyhow::Result<mpsc::Receiver<Picture>> {
    let list = |f: &Path| -> std::io::Result<Vec<PathBuf>> {
        let all: std::io::Result<Vec<_>> = std::fs::read_dir(f)?.map(|e| Ok(e?.path())).collect();
        let mut all = all?;
        all.sort();
        Ok(all)
    };
    let mut files = Vec::new();
    for p in list(folder)? {
        if p.is_dir() {
            files.extend(list(&p)?.into_iter().filter(|p| crate::photo::is_image(p)));
        } else if crate::photo::is_image(&p) {
            files.push(p);
        }
    }
    anyhow::ensure!(!files.is_empty(), "no images in {}", folder.display());
    let (tell, pictures) = mpsc::channel();
    std::thread::spawn(move || {
        let name = |p: Option<&std::ffi::OsStr>| {
            let name = p.unwrap_or_default().to_string_lossy().replace('_', " ");
            name.chars().take(26).collect::<String>().trim().to_string()
        };
        for f in files {
            let data = std::fs::read(&f).map_err(anyhow::Error::from);
            let picture = data.and_then(crate::photo::read).map(|data| Picture {
                name: name(f.file_stem()),
                group: name(f.parent().and_then(Path::file_name)),
                data,
            });
            match picture {
                Ok(p) => {
                    if tell.send(p).is_err() {
                        return;
                    }
                }
                Err(e) => eprintln!("no image: {}: {e:#}", f.display()),
            }
        }
    });
    Ok(pictures)
}

impl Crowd {
    /// The next thing that `i` does for the job.
    fn work(&mut self, job: &mut Job, i: usize, now: f64, b: &mut Board, r: &TileRenderer) {
        let [x, y, right, bottom] = self.view;
        let (wide, high) = (right - x, bottom - y);
        // Images are as large as they will be in their rows.
        let (cell, line) = (wide * 0.16, high * 0.235);
        let small = 10.0 * self.pt;
        let d = &mut self.dice;
        let one = &mut self.all[i];
        let deed = if !job.arrived {
            let p = match job.pictures.try_recv() {
                Ok(p) => p,
                // Slower than they are.
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    job.arrived = true;
                    return;
                }
            };
            let px = [p.data.width, p.data.height].map(f64::from);
            let by = (cell * 0.9 / px[0]).min((line - 5.0 * small) / px[1]);
            let half = px.map(|v| v * by / 2.0);
            one.at = [
                x + wide * (0.12 + 0.76 * d.part()),
                y + high * (0.14 + 0.56 * d.part()),
            ];
            let image = b.pictured(one.who, &self.place, one.at, half, p.data);
            let below = [one.at[0] - half[0], one.at[1] + half[1] + 1.5 * small];
            let gray = [110, 116, 138, 255];
            let mut new = vec![image];
            new.extend(b.written(one.who, &self.place, below, small, &p.name, gray));
            let known = job.groups.iter().position(|g| g.0 == p.group);
            let group = known.unwrap_or_else(|| {
                job.groups.push((p.group, false));
                job.groups.len() - 1
            });
            job.all.push(Placed {
                ids: new.iter().map(Drawn::id).collect(),
                group,
                ordered: false,
            });
            Deed::Add(new)
        } else {
            let Some(n) = job.all.iter().position(|p| !p.ordered) else {
                if now > *job.rests.get_or_insert(now + PAUSE) {
                    (job.round, job.rests) = (job.round + 1, None);
                    job.all.iter_mut().for_each(|p| p.ordered = false);
                }
                return;
            };
            let group = job.all[n].group;
            let top = y + high * 0.07 + line * group as f64;
            if !job.groups[group].1 {
                job.groups[group].1 = true;
                one.at = [x + wide * 0.03, top + 2.0 * small];
                let em = 2.0 * small;
                let name = &job.groups[group].0;
                Deed::Add(b.written(one.who, &self.place, one.at, em, name, one.color))
            } else {
                let before = job.all[..n].iter().filter(|p| p.group == group).count();
                let p = &mut job.all[n];
                p.ordered = true;
                // Somebody may have moved it or taken it away in the meantime.
                let Some(is) = b.box_at(&p.ids, &self.place, r) else {
                    return;
                };
                let row = [x + wide * 0.17 + cell * before as f64, top];
                let anywhere = [
                    x + wide * (0.17 + 0.64 * d.part()),
                    y + high * (0.05 + 0.6 * d.part()),
                ];
                let to = if job.round.is_multiple_of(2) {
                    row
                } else {
                    anywhere
                };
                one.at = to;
                Deed::Shift(
                    p.ids.clone(),
                    [to[0] - is[0], to[1] - is[1]],
                    self.place.clone(),
                )
            }
        };
        b.point(one.who, &self.place, one.at, wide.max(high));
        b.ask(one.who, deed);
    }
}

/// A line like one of a hand.
fn scribble(d: &mut Dice, one: &One, place: &Place, pt: f64, b: &mut Board) -> Drawn {
    let count = 12 + d.next(40);
    let (mut angle, mut p) = (d.part() * 6.3, one.at);
    let bend = (d.part() - 0.5) * 0.5;
    let points = (0..count).map(|_| {
        let now = p.map(|v| v as f32);
        angle += bend + (d.part() - 0.5) * 0.6;
        p = [p[0] + angle.cos() * 7.0 * pt, p[1] + angle.sin() * 7.0 * pt];
        now
    });
    let mut s = Stroke {
        points: points.collect(),
        width: (4.0 * pt) as f32,
        color: one.color,
        pressure: Vec::new(),
        curve: true,
        handles: Vec::new(),
        id: b.id_for(one.who),
        extra: None,
    };
    s.tidy();
    Drawn::new(place.clone(), s)
}
