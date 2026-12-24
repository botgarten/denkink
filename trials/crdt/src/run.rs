//! The measurements. Each run is a process of its own and prints one line of JSON.

use crate::data::{self, Dice, Edit, Id, Look, Order, Thing};
use crate::{Replica, file, memory};
use bench_core::{camera::Camera, deep::Place};
use flate2::{Compression, write::ZlibEncoder};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;
use std::time::Instant;

const ME: u32 = 0x5a31_77c4;
const OTHER: u32 = 0x1f90_e2b8;
/// Changes of each kind that are measured one by one.
const EACH: usize = 500;

fn strokes(name: &str, n: usize) -> Vec<Arc<Thing>> {
    let all = match name {
        "hand" => data::by_hand(n),
        _ => data::generated(n),
    };
    all.into_iter().map(Arc::new).collect()
}

struct Out(String);

impl Out {
    fn put(&mut self, name: &str, v: f64) {
        let _ = write!(self.0, ",\"{name}\":{v:.4}");
        eprintln!("  {name}: {v:.3}");
    }

    /// p50, p99 and the longest, in milliseconds.
    fn times(&mut self, name: &str, mut all: Vec<f64>) {
        all.sort_by(f64::total_cmp);
        let at = |q: f64| all[((all.len() - 1) as f64 * q).round() as usize];
        self.put(&format!("{name}_p50"), at(0.5));
        self.put(&format!("{name}_p99"), at(0.99));
        self.put(&format!("{name}_max"), at(1.0));
    }
}

/// More than this is not measured, so that the computer stays usable.
const MOST: usize = 6_000_000_000;

fn stop_if_huge(out: &mut Out, during: &str, changes: usize) {
    if memory::now() > MOST {
        eprintln!("  more than {} GB, stopped", MOST / 1_000_000_000);
        println!("{},\"stopped\":\"{during} {changes}\"}}", out.0);
        std::process::exit(0);
    }
}

fn ms<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let start = Instant::now();
    let v = f();
    (start.elapsed().as_secs_f64() * 1e3, v)
}

const MB: f64 = 1e6;

fn zipped(b: &[u8]) -> f64 {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(3));
    z.write_all(b).unwrap();
    z.finish().unwrap().len() as f64 / MB
}

/// The middle one of three.
fn thrice<T>(mut f: impl FnMut() -> T) -> (f64, T) {
    let mut all: Vec<_> = (0..3).map(|_| ms(&mut f)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.swap_remove(1)
}

pub fn app(name: &str, n: usize) {
    let all = strokes(name, n);
    let mut out = Out(format!(
        "{{\"who\":\"app\",\"strokes\":\"{name}\",\"n\":{n}"
    ));
    let points: usize = all.iter().map(|t| t.stroke.points.len()).sum();
    out.put("points", points as f64 / n as f64);
    out.put(
        "strokes_mb",
        all.iter().map(|t| t.size()).sum::<usize>() as f64 / MB,
    );
    let refs: Vec<_> = all.iter().map(|t| (&t.place, &t.stroke)).collect();
    let cam = Camera {
        center: [0.0; 2],
        zoom: 1.0,
    };
    let (t, b) = thrice(|| file::encode_all(&refs, &Place::root(), cam, &Default::default()));
    out.put("save_ms", t);
    out.put("file_mb", b.len() as f64 / MB);
    let (t, d) = thrice(|| file::decode(&b).unwrap());
    out.put("load_ms", t);
    assert!(d.strokes.iter().zip(&all).all(|(a, b)| a.1.points == b.stroke.points));
    println!("{}}}", out.0);
}

pub fn run<R: Replica>(parts: bool, name: &str, n: usize) {
    let how = if parts { "parts" } else { "whole" };
    eprintln!("{} {how} {name} {n}", R::NAME);
    let all = strokes(name, n);
    let things = all.iter().map(|t| t.size()).sum::<usize>() as f64 / MB;
    let who = R::NAME;
    let mut out = Out(format!(
        "{{\"who\":\"{who}\",\"how\":\"{how}\",\"strokes\":\"{name}\",\"n\":{n}"
    ));
    let mut dice = Dice::new(3);

    // Drawn one after the other, each a change of its own.
    let base = memory::now();
    let mut a = R::new(ME, parts);
    let mut each = Vec::with_capacity(n);
    let start = Instant::now();
    for (i, t) in all.iter().enumerate() {
        let id = Id {
            author: ME,
            n: i as u32,
        };
        let edit = [Edit::Add(id, Order::nth(i as u32), t.clone())];
        each.push(ms(|| a.change(&edit)).0);
    }
    out.put("draw_all_s", start.elapsed().as_secs_f64());
    out.times("draw", each);
    // `each` is gone here. The strokes themselves are the board's, and it has them in any case.
    out.put("drawn_mb", (memory::now() - base) as f64 / MB);

    // The file.
    let (t, long) = thrice(|| a.save(false));
    out.put("save_ms", t);
    out.put("file_mb", long.len() as f64 / MB);
    out.put("file_zip_mb", zipped(&long));
    let (t, short) = thrice(|| a.save(true));
    if !short.is_empty() {
        out.put("save_short_ms", t);
        out.put("file_short_mb", short.len() as f64 / MB);
        out.put("file_short_zip_mb", zipped(&short));
    }
    drop(a);

    // Loading until the board has all strokes.
    let (t, _) = thrice(|| R::load(&long, ME, parts).all().len());
    out.put("load_ms", t);
    let _ = memory::most();
    let before = memory::now();
    let mut a = R::load(&long, ME, parts);
    out.put("load_most_mb", (memory::most() - before) as f64 / MB);
    let there = a.all();
    assert_eq!(there.len(), n);
    assert!(
        there.iter().zip(&all).all(|(a, b)| a.2 == *b),
        "a stroke is different"
    );
    drop(there);
    // The solution of our own holds the strokes that the board uses, the libraries hold them once more.
    let own = if R::NAME == "own" { things } else { 0.0 };
    out.put("loaded_mb", (memory::now() - before) as f64 / MB - own);
    if !short.is_empty() {
        let mut c = R::load(&short, ME, parts);
        assert_eq!(c.all().len(), n);
        let _ = c.version();
    }

    // One change at a time, and the same one at somebody else.
    let two = memory::now();
    let mut b = R::load(&long, OTHER, parts);
    assert_eq!(b.all().len(), n);
    out.put("loaded_read_mb", (memory::now() - two) as f64 / MB - own);
    a.track();
    let two = memory::now();
    let grown = |since: usize| (memory::now() as f64 - since as f64) / MB / 2.0;
    let mut next = n as u32;
    let id = |i: usize| Id {
        author: ME,
        n: i as u32,
    };
    let look = |i: usize| Look {
        width: 4.0,
        color: [i as u8, 90, 200, 255],
        layer: 0,
    };
    for kind in ["add", "color", "move", "remove"] {
        let (mut here, mut there, mut bytes) = (Vec::new(), Vec::new(), 0);
        for i in 0..EACH {
            // Spread over the drawing, and none twice.
            let at = n / EACH * i + dice.below(n / EACH / 4);
            let edit = [match kind {
                "add" => {
                    next += 1;
                    Edit::Add(id(next as usize), Order::nth(next), all[at].clone())
                }
                "color" => Edit::Look(id(at), look(i)),
                "move" => Edit::Shape(id(at), Arc::new(all[at].moved([40.0, -9.0]))),
                _ => Edit::Remove(id(at)),
            }];
            let (t, message) = ms(|| a.change(&edit));
            here.push(t);
            bytes += message.len();
            // Until the board has the stroke.
            let (t, new) = ms(|| {
                let changed = b.receive(&message);
                changed
                    .iter()
                    .map(|id| (*id, b.get(*id)))
                    .collect::<Vec<_>>()
            });
            there.push(t);
            assert_eq!(new.len(), 1, "{kind}: {} strokes", new.len());
            assert_eq!(new[0].1.is_none(), kind == "remove");
            stop_if_huge(&mut out, kind, i + 1);
        }
        out.times(kind, here);
        out.times(&format!("{kind}_there"), there);
        out.put(&format!("{kind}_bytes"), bytes as f64 / EACH as f64);
    }

    out.put("grown_2000_mb", grown(two));

    // Taking back.
    let mut times = Vec::new();
    for _ in 0..90 {
        let (t, message) = ms(|| a.undo());
        let Some(message) = message else { break };
        times.push(t);
        b.receive(&message);
    }
    if !times.is_empty() {
        out.times("undo", times);
    }

    // Many at once.
    let shown: Vec<Id> = a.all().iter().map(|t| t.1).collect();
    let mut way = 0.0;
    let mut many = |a: &mut R, b: &mut R, from: usize, count: usize| {
        way += 25.0;
        let ids = &shown[from..from + count];
        let edits: Vec<_> = ids
            .iter()
            .map(|i| Edit::Shape(*i, Arc::new(a.get(*i).unwrap().moved([way, 3.0]))))
            .collect();
        let (t, message) = ms(|| a.change(&edits));
        let (u, got) = ms(|| {
            let changed = b.receive(&message);
            changed.iter().filter_map(|id| b.get(*id)).count()
        });
        assert_eq!(got, count);
        (t, u, message.len())
    };
    // Moving what is chosen is what makes files and memory grow.
    let (mut here, mut there) = (Vec::new(), Vec::new());
    for i in 0..20 {
        stop_if_huge(&mut out, "move_1000", i);
        let (t, u, _) = many(&mut a, &mut b, 2_000, 1_000);
        here.push(t);
        there.push(u);
    }
    out.times("move_1000", here);
    out.times("move_1000_there", there);
    out.put("grown_moved_mb", grown(two));
    let long = a.save(false);
    out.put("moved_file_mb", long.len() as f64 / MB);
    out.put("moved_file_zip_mb", zipped(&long));
    let short = a.save(true);
    if !short.is_empty() {
        out.put("moved_short_mb", short.len() as f64 / MB);
    }
    let mut c = R::load(&long, ME, parts);
    let shown_there = c.all().len();
    let again = c.save(false);
    out.put("moved_file_again_mb", again.len() as f64 / MB);
    out.put("moved_file_again_zip_mb", zipped(&again));
    assert_eq!(shown_there, shown.len());
    drop(c);
    let count = n / 10;
    let all_three: Vec<_> = (0..3)
        .map(|_| many(&mut a, &mut b, 5_000.min(n / 5), count))
        .collect();
    let middle = |f: fn(&(f64, f64, usize)) -> f64| {
        let mut v: Vec<_> = all_three.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        v[1]
    };
    out.put("move_tenth", middle(|v| v.0));
    out.put("move_tenth_there", middle(|v| v.1));
    out.put("move_tenth_bytes", all_three[0].2 as f64);

    // Two who did 1,000 changes each without hearing of each other.
    let seen = [a.version(), b.version()];
    for (r, author) in [(&mut a, ME), (&mut b, OTHER)] {
        for i in 0..1_000 {
            let at = shown[dice.below(shown.len())];
            let edit = match i % 4 {
                0 | 1 => {
                    next += 1;
                    Edit::Add(Id { author, n: next }, Order::nth(next), all[i].clone())
                }
                2 => Edit::Look(at, look(i)),
                _ => Edit::Shape(at, all[i].clone()),
            };
            r.change(&[edit]);
        }
    }
    let (t, to_b) = ms(|| a.since(&seen[1]));
    let to_a = b.since(&seen[0]);
    out.put("back_send_ms", t);
    out.put("back_bytes", to_b.len() as f64);
    let (t, _) = ms(|| {
        let changed = b.receive(&to_b);
        changed.iter().filter_map(|id| b.get(*id)).count()
    });
    out.put("back_take_ms", t);
    a.receive(&to_a);
    assert!(a.all() == b.all(), "the two drawings are different");
    println!("{}}}", out.0);
}
