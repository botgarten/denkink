//! The faces of those who draw along. A thread of its own packs what the camera sees and sends it, and reads what
//! comes from others. The window only says whether the camera is on, and shows the pictures.
//!
//! Pictures are small squares in H.264, cut into packets that may be lost. One picture needs the one before, so
//! whoever misses something asks for a whole one. If that happens often, the line is too thin, and pictures get
//! coarser for a while.

use crate::link::{Air, Piece, Sight};
use rune::NativeSurface;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac::{Camera, Packer, Unpacker};
#[cfg(target_os = "macos")]
pub use mac::{Give, Picture};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::{Give, Picture, Raw};
#[cfg(target_os = "android")]
use android::{Packer, Unpacker};

#[cfg(any(target_os = "linux", windows))]
mod pc;
#[cfg(any(target_os = "linux", windows))]
use pc::{Camera, Packer, Unpacker};
#[cfg(any(target_os = "linux", windows))]
pub use pc::{Give, Picture};

#[cfg(not(any(
    target_os = "macos",
    target_os = "android",
    target_os = "linux",
    windows
)))]
mod none;
#[cfg(not(any(
    target_os = "macos",
    target_os = "android",
    target_os = "linux",
    windows
)))]
use none::{Camera, Packer, Unpacker};
#[cfg(not(any(
    target_os = "macos",
    target_os = "android",
    target_os = "linux",
    windows
)))]
pub use none::{Give, Picture};

/// Of a picture that is sent, in pixels: what somebody who was made large has on a sharp screen.
pub const SIDE: usize = 320;
/// Bits and pictures in a second, on a good line and on worse ones.
const RATES: [(u32, u32); 3] = [(400_000, 15), (200_000, 15), (90_000, 8)];
/// If others miss something so often within that time, the line is too thin.
const OFTEN: usize = 6;
const LATELY: Duration = Duration::from_secs(5);
/// After so long without that, it is tried whether it is better again.
const CALM: Duration = Duration::from_secs(15);
/// Whole pictures are large, so they do not come more often than that.
const WHOLE: Duration = Duration::from_millis(400);
const ASK_AGAIN: Duration = Duration::from_millis(300);
/// Without a picture for so long, there is nobody to see any more.
const REST: Duration = Duration::from_secs(3);
/// A camera that shows nothing for so long does not work.
const BLIND: Duration = Duration::from_secs(8);
/// On a phone somebody looks at another app. The camera shows nothing then, and goes on afterwards.
pub static AWAY: AtomicBool = AtomicBool::new(false);
/// The window is drawn anew for pictures at most that often, however many people there are.
const BEAT: Duration = Duration::from_millis(60);
/// So many pictures can be there in part, and so many newer ones may come before a missing one is given up.
const PARTS: usize = 30;
const LATE: u32 = 2;

/// Whether bytes of H.264 hold a picture that can be read without the ones before.
fn whole_in(b: &[u8]) -> bool {
    let mut rest = b;
    while let Some((n, more)) = rest.split_first_chunk() {
        let n = u32::from_be_bytes(*n) as usize;
        match more.first() {
            Some(kind) if kind & 31 == 5 => return true,
            _ => rest = more.get(n..).unwrap_or_default(),
        }
    }
    false
}

/// Where the pictures of one person appear. It is the same one as long as they come from the same place, whatever
/// is on them.
#[derive(Clone)]
pub struct View {
    pub on: NativeSurface,
    /// A surface does not tell what is on it.
    #[cfg(any(test, feature = "trial"))]
    pub last: Arc<Mutex<Option<Picture>>>,
}

impl View {
    pub fn new() -> Self {
        Self {
            on: NativeSurface::new(),
            #[cfg(any(test, feature = "trial"))]
            last: Arc::default(),
        }
    }

    fn show(&self, p: &Picture, n: u64) -> anyhow::Result<()> {
        #[cfg(any(test, feature = "trial"))]
        self.last.lock().unwrap().replace(p.clone());
        p.show(&self.on, n)
    }
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "View({:?})", self.on.id())
    }
}

impl PartialEq for View {
    fn eq(&self, other: &Self) -> bool {
        self.on.id() == other.on.id()
    }
}

/// How to open the camera. It is on until what it gives is dropped. That can take a moment, so nobody waits for it.
pub type Open = Arc<dyn Fn(Give) -> anyhow::Result<Box<dyn Send>> + Send + Sync>;

/// The one of this computer. On a phone the app around this has it.
#[cfg(not(target_os = "android"))]
pub fn camera() -> Open {
    Arc::new(|give| Ok(Box::new(Camera::open(give)?)))
}

// --- What comes ---

struct Parts {
    whole: bool,
    all: Vec<Option<Vec<u8>>>,
}

impl Parts {
    fn is_there(&self) -> bool {
        self.all.iter().all(Option::is_some)
    }

    fn bytes(self) -> Vec<u8> {
        self.all.into_iter().flatten().flatten().collect()
    }
}

/// The pictures of one person, in their sequence.
struct Viewer {
    parts: BTreeMap<u32, Parts>,
    /// The next one. None: only a whole one helps.
    next: Option<u32>,
    unpacker: Unpacker,
    asked: Option<Instant>,
    heard: Instant,
    shown: u64,
    view: View,
}

impl Viewer {
    fn new() -> Self {
        Self {
            parts: BTreeMap::new(),
            next: None,
            unpacker: Unpacker::default(),
            asked: None,
            heard: Instant::now(),
            shown: 0,
            view: View::new(),
        }
    }

    fn hear(&mut self, p: Piece) {
        let (i, of) = (usize::from(p.part), usize::from(p.of));
        // Somebody who has come again counts anew.
        let anew = |n: u32| p.whole && n.saturating_sub(p.at) > 100;
        if self.next.is_some_and(anew) {
            self.next = None;
            self.parts.clear();
        }
        if i >= of || self.next.is_some_and(|n| p.at < n) {
            return;
        }
        let parts = self.parts.entry(p.at).or_insert_with(|| Parts {
            whole: p.whole,
            all: vec![None; of],
        });
        if parts.all.len() == of && parts.whole == p.whole {
            parts.all[i] = Some(p.data);
        }
        while self.parts.len() > PARTS {
            self.parts.pop_first();
        }
        self.show();
    }

    /// Reads all that can be read.
    fn show(&mut self) {
        loop {
            let ready = |(n, p): &(&u32, &Parts)| {
                p.is_there() && (p.whole || self.next == Some(**n)) && Some(**n) >= self.next
            };
            let Some(n) = self.parts.iter().find(ready).map(|p| *p.0) else {
                break;
            };
            let newer = self.parts.split_off(&(n + 1));
            let old = std::mem::replace(&mut self.parts, newer);
            let last = old.into_iter().next_back().map(|p| p.1.bytes());
            let done = self.unpacker.unpack(&last.unwrap_or_default());
            let done = done.and_then(|p| match p {
                Some(p) => self.view.show(&p, self.shown + 1).map(|()| 1),
                None => Ok(0),
            });
            self.next = match done {
                Ok(more) => {
                    (self.shown, self.heard) = (self.shown + more, Instant::now());
                    Some(n + 1)
                }
                Err(e) => {
                    eprintln!("a picture of somebody: {e:#}");
                    None
                }
            };
        }
        let last = self.parts.last_key_value().map(|p| *p.0);
        if let (Some(n), Some(last)) = (self.next, last)
            && last > n + LATE
        {
            self.next = None;
        }
    }

    /// Whether the other one has to hear that something is missing. Not on each packet.
    fn asks(&mut self) -> bool {
        let waits = |t: Instant| t.elapsed() < ASK_AGAIN;
        let last = self.parts.last_key_value().map_or(0, |p| *p.0);
        // A whole one is on its way already.
        let comes = (self.parts.iter()).any(|(n, p)| p.whole && n + LATE >= last);
        if self.next.is_some() || comes || self.asked.is_some_and(waits) {
            return false;
        }
        self.asked = Some(Instant::now());
        true
    }
}

// --- What goes ---

/// How much the line can take.
struct Line {
    rate: usize,
    missed: Vec<Instant>,
    since: Instant,
}

impl Line {
    /// Somebody misses something at `now`. True: there is another rate from here on.
    fn missed(&mut self, now: Instant) -> bool {
        self.missed.retain(|t| now - *t < LATELY);
        self.missed.push(now);
        self.since = now;
        let worse = self.missed.len() >= OFTEN && self.rate + 1 < RATES.len();
        if worse {
            self.missed.clear();
            self.rate += 1;
        }
        worse
    }

    fn is_better(&mut self, now: Instant) -> bool {
        let better = self.rate > 0 && now - self.since > CALM;
        if better {
            (self.rate, self.since) = (self.rate - 1, now);
        }
        better
    }
}

enum Word {
    Sight(Sight),
    Turn(bool),
    /// With how often it was turned on before.
    Opened(u32, anyhow::Result<Box<dyn Send>>),
    Seen(u32, Picture),
    End,
}

/// What the window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faces {
    pub own: Option<View>,
    /// By the numbers of the others.
    pub others: HashMap<u64, View>,
}

#[derive(Default)]
struct Shared {
    faces: Faces,
    changed: bool,
    trouble: Option<String>,
}

/// It ends when this is dropped.
pub struct Look {
    words: Sender<Word>,
    shared: Arc<Mutex<Shared>>,
    on: bool,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Look {
    /// `number`: of the one here. `wake` is called when there is something else to show, and for pictures.
    pub fn new(number: u64, air: Air, open: Open, wake: rune::Waker) -> Self {
        let (words, inbox) = channel();
        let eye = words.clone();
        air.watch(move |s| {
            let _ = eye.send(Word::Sight(s));
        });
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut looks = Looks {
            number,
            air,
            open,
            wake,
            words: words.clone(),
            shared: shared.clone(),
            on: false,
            turn: 0,
            busy: Arc::default(),
            camera: None,
            packer: None,
            at: 0,
            last: Instant::now(),
            whole: None,
            wanted: false,
            line: Line {
                rate: 0,
                missed: Vec::new(),
                since: Instant::now(),
            },
            own: None,
            viewers: HashMap::new(),
            fresh: false,
            woke: Instant::now(),
        };
        let run = move || looks.run(&inbox);
        let thread = std::thread::Builder::new().name("faces".into()).spawn(run);
        Self {
            words,
            shared,
            on: false,
            thread: thread.ok(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn turn(&mut self, on: bool) {
        self.on = on;
        let _ = self.words.send(Word::Turn(on));
    }

    pub fn faces(&self) -> Faces {
        let mut s = self.shared.lock().expect("faces");
        s.changed = false;
        s.faces.clone()
    }

    pub fn has_news(&self) -> bool {
        let s = self.shared.lock().expect("faces");
        s.changed || s.trouble.is_some()
    }

    /// Why it does not work. The camera is off then.
    pub fn trouble(&mut self) -> Option<String> {
        let trouble = self.shared.lock().expect("faces").trouble.take();
        if trouble.is_some() {
            self.on = false;
        }
        trouble
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        let _ = self.words.send(Word::End);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What the thread has.
struct Looks {
    number: u64,
    air: Air,
    open: Open,
    wake: rune::Waker,
    words: Sender<Word>,
    shared: Arc<Mutex<Shared>>,
    on: bool,
    /// Counts how often it was turned on or off: what comes from an earlier time is thrown away.
    turn: u32,
    /// A picture of the camera waits here. Others are left out until it is done.
    busy: Arc<AtomicBool>,
    camera: Option<Box<dyn Send>>,
    packer: Option<Packer>,
    at: u32,
    /// When the last picture came from the camera, and when the last whole one went out.
    last: Instant,
    whole: Option<Instant>,
    wanted: bool,
    line: Line,
    own: Option<View>,
    viewers: HashMap<u64, Viewer>,
    /// There is a picture the window has not heard of, and when it heard of one.
    fresh: bool,
    woke: Instant,
}

/// To stop it takes a moment.
fn put_away(camera: Option<Box<dyn Send>>) {
    if let Some(c) = camera {
        std::thread::spawn(move || drop(c));
    }
}

impl Looks {
    fn run(&mut self, inbox: &Receiver<Word>) {
        loop {
            let wait = match self.fresh {
                true => BEAT.saturating_sub(self.woke.elapsed()),
                false => Duration::from_millis(100),
            };
            let word = match self.on || self.fresh || !self.viewers.is_empty() {
                true => inbox.recv_timeout(wait),
                false => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match word {
                Ok(Word::End) | Err(RecvTimeoutError::Disconnected) => {
                    // The window can wait for that: afterwards the camera is really off.
                    self.camera = None;
                    return;
                }
                Ok(Word::Turn(on)) => self.turn(on),
                Ok(Word::Opened(turn, camera)) => match camera {
                    Ok(c) if turn == self.turn => self.camera = Some(c),
                    Ok(c) => put_away(Some(c)),
                    Err(e) if turn == self.turn => self.fail(&format!("{e:#}")),
                    Err(_) => {}
                },
                Ok(Word::Seen(turn, p)) => {
                    if self.on && turn == self.turn {
                        self.busy.store(false, Ordering::Release);
                        if let Err(e) = self.send(&p) {
                            self.fail(&format!("{e:#}"));
                        }
                    }
                }
                Ok(Word::Sight(Sight::Want(who))) if who == self.number && self.on => {
                    self.wanted = true;
                    if self.line.missed(Instant::now()) {
                        self.limit();
                    }
                }
                Ok(Word::Sight(Sight::Piece(p))) if p.from != self.number => {
                    let who = p.from;
                    let viewer = self.viewers.entry(who).or_insert_with(Viewer::new);
                    let before = viewer.shown;
                    viewer.hear(p);
                    self.fresh |= viewer.shown > before;
                    if viewer.asks() {
                        self.air.want(who);
                    }
                }
                Ok(Word::Sight(_)) | Err(RecvTimeoutError::Timeout) => {}
            }
            self.viewers.retain(|_, v| v.heard.elapsed() < REST);
            if AWAY.load(Ordering::Relaxed) {
                self.last = Instant::now();
            }
            if self.on && self.last.elapsed() > BLIND {
                self.fail("the camera shows nothing");
            }
            self.tell();
            if self.fresh && self.woke.elapsed() >= BEAT {
                (self.fresh, self.woke) = (false, Instant::now());
                (self.wake)();
            }
        }
    }

    fn turn(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        (self.on, self.turn, self.last) = (on, self.turn + 1, Instant::now());
        (self.own, self.packer) = (None, None);
        put_away(self.camera.take());
        if !on {
            return;
        }
        let (words, turn, open) = (self.words.clone(), self.turn, self.open.clone());
        self.busy = Arc::default();
        let (done, busy) = (words.clone(), self.busy.clone());
        let give: Give = Arc::new(move |p| {
            if !busy.swap(true, Ordering::AcqRel) {
                let _ = words.send(Word::Seen(turn, p));
            }
        });
        std::thread::spawn(move || {
            let _ = done.send(Word::Opened(turn, open(give)));
        });
    }

    fn fail(&mut self, why: &str) {
        self.turn(false);
        self.shared.lock().expect("faces").trouble = Some(why.into());
        (self.wake)();
    }

    fn limit(&self) {
        let (bits, rate) = RATES[self.line.rate];
        if let Some(p) = &self.packer {
            p.limit(bits, rate);
        }
    }

    fn send(&mut self, p: &Picture) -> anyhow::Result<()> {
        let now = Instant::now();
        let (bits, rate) = RATES[self.line.rate];
        // The camera gives twice as many as are sent.
        let first = self.packer.is_none();
        if !first && now - self.last < Duration::from_millis(900 / u64::from(rate)) {
            return Ok(());
        }
        self.last = now;
        if self.line.is_better(now) {
            self.limit();
        }
        if first {
            (self.packer, self.wanted, self.whole) = (Some(Packer::new(bits, rate)?), true, None);
        }
        let packer = self.packer.as_mut().expect("it was made");
        let whole = self.wanted && self.whole.is_none_or(|t| now - t > WHOLE);
        let (small, bytes) = packer.pack(p, whole)?;
        let own = self.own.get_or_insert_with(|| {
            let view = View::new();
            // As in a mirror. The others see it as it is.
            view.on.set_mirrored(true);
            view
        });
        self.at += 1;
        own.show(&small, self.at.into())?;
        self.fresh = true;
        let Some(bytes) = bytes else { return Ok(()) };
        let whole = whole_in(&bytes);
        if whole {
            (self.whole, self.wanted) = (Some(now), false);
        }
        let all = bytes.chunks(Piece::MOST);
        let Ok(of) = u8::try_from(all.len()) else {
            return Ok(());
        };
        let pieces = all.enumerate().map(|(i, data)| Piece {
            from: self.number,
            at: self.at,
            whole,
            part: i as u8,
            of,
            data: data.to_vec(),
        });
        self.air.show(&pieces.collect::<Vec<_>>());
        Ok(())
    }

    fn tell(&self) {
        let seen = self.viewers.iter().filter(|v| v.1.shown > 0);
        let now = Faces {
            own: self.own.clone(),
            others: seen.map(|(n, v)| (*n, v.view.clone())).collect(),
        };
        let mut shared = self.shared.lock().expect("faces");
        if now != shared.faces {
            (shared.faces, shared.changed) = (now, true);
            drop(shared);
            (self.wake)();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// Brightness, blue and red.
    pub type Dye = [u8; 3];
    pub const DYES: [Dye; 4] = [
        [90, 200, 110],
        [120, 90, 190],
        [160, 60, 90],
        [70, 150, 170],
    ];

    fn near(a: Dye, b: Dye) -> bool {
        (0..3).all(|i| a[i].abs_diff(b[i]) < 14)
    }

    /// What a camera sees: a color, and in the middle something that moves.
    fn sight(dye: Dye, at: usize) -> Picture {
        Picture::drawn([640, 480], |x, y| {
            let inside = x.abs_diff(290 + at * 4 % 60) < 20 && y.abs_diff(240) < 20;
            if inside { [230, 128, 128] } else { dye }
        })
    }

    /// A computer whose camera sees a color.
    #[derive(Default)]
    pub struct Eye {
        /// So many cameras are on, and so many were opened.
        pub on: Arc<AtomicU32>,
        pub opened: Arc<AtomicU32>,
    }

    struct Runs(Arc<AtomicU32>, Arc<AtomicBool>);

    impl Drop for Runs {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
            self.1.store(true, Ordering::Relaxed);
        }
    }

    impl Eye {
        pub fn new(dye: Dye) -> (Self, Open) {
            let eye = Self::default();
            let (on, opened) = (eye.on.clone(), eye.opened.clone());
            let open = move |give: Give| {
                on.fetch_add(1, Ordering::Relaxed);
                opened.fetch_add(1, Ordering::Relaxed);
                let ends = Arc::new(AtomicBool::new(false));
                let runs = Runs(on.clone(), ends.clone());
                std::thread::spawn(move || {
                    let mut at = 0;
                    while !ends.load(Ordering::Relaxed) {
                        give(sight(dye, at));
                        at += 1;
                        std::thread::sleep(Duration::from_millis(33));
                    }
                });
                Ok(Box::new(runs) as Box<dyn Send>)
            };
            (eye, Arc::new(open))
        }
    }

    impl View {
        /// Whether that is what one sees, up to the edge.
        pub fn shows(&self, dye: Dye) -> bool {
            let last = self.last.lock().unwrap();
            let Some(p) = &*last else { return false };
            let (corner, size) = p.look(20, 20);
            assert_eq!(size, [SIDE; 2]);
            near(corner, dye) && near(p.look(SIDE - 20, SIDE - 20).0, dye)
        }
    }

    fn pieces(at: u32, b: &[u8]) -> Vec<Piece> {
        let all = b.chunks(Piece::MOST);
        let of = all.len() as u8;
        let piece = |(i, data): (usize, &[u8])| Piece {
            from: 7,
            at,
            whole: whole_in(b),
            part: i as u8,
            of,
            data: data.to_vec(),
        };
        all.enumerate().map(piece).collect()
    }

    /// Pictures one after the other, the first and those in `whole` whole.
    fn film(n: u32, whole: &[u32]) -> Vec<Vec<Piece>> {
        let mut p = Packer::new(RATES[0].0, RATES[0].1).unwrap();
        let one = |at: u32| {
            let sees = sight(DYES[0], at as usize);
            let b = p.pack(&sees, at == 0 || whole.contains(&at)).unwrap().1;
            pieces(at + 1, &b.expect("bytes"))
        };
        (0..n).map(one).collect()
    }

    #[test]
    fn a_picture_is_cut_and_arrives() {
        let mut p = Packer::new(RATES[0].0, RATES[0].1).unwrap();
        let mut u = Unpacker::default();
        // Left and right of the middle there is something nobody has to see.
        let wide = |at: usize| {
            Picture::drawn([640, 480], |x, y| match (x, y) {
                (0..70 | 570..640, _) => [20, 128, 128],
                (_, 0..240) => DYES[0],
                _ if x < 320 + at => DYES[1],
                _ => DYES[2],
            })
        };
        let mut sizes = Vec::new();
        for i in 0..20 {
            let (small, b) = p.pack(&wide(i), i == 0 || i == 12).unwrap();
            let b = b.expect("bytes");
            assert_eq!(whole_in(&b), i == 0 || i == 12, "{i}");
            sizes.push(b.len());
            let got = u.unpack(&b).unwrap().expect("at once");
            for p in [&small, &got] {
                for (at, dye) in [
                    ([10, 60], 0),
                    ([300, 60], 0),
                    ([10, 300], 1),
                    ([300, 300], 2),
                ] {
                    let (is, size) = p.look(at[0], at[1]);
                    assert_eq!(size, [SIDE; 2]);
                    assert!(near(is, DYES[dye]), "{i} {at:?}: {is:?}");
                }
            }
        }
        println!("{sizes:?}");
        // At 15 in a second, less than 400 kbit.
        assert!(sizes[1..12].iter().sum::<usize>() < 11 * 3300);
        // Without the first one nothing can be read, and what is damaged does no harm.
        let later = p.pack(&wide(30), false).unwrap().1.unwrap();
        assert!(Unpacker::default().unpack(&later).is_err());
        let whole = p.pack(&wide(30), true).unwrap().1.unwrap();
        let mut dice = 12345u32;
        for _ in 0..300 {
            let mut b = whole.clone();
            for _ in 0..3 {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (dice >> 8) as usize % b.len();
                b[at] = dice as u8;
            }
            b.truncate(b.len() - (dice >> 20) as usize % 40);
            let _ = u.unpack(&b);
        }
        for b in [&[][..], &[0; 4], &[0xff; 9], &[0, 0, 0, 1, 0x65]] {
            assert!(Unpacker::default().unpack(b).is_err());
        }
        assert!(u.unpack(&whole).is_ok());
    }

    #[test]
    fn lost_and_mixed_pieces_are_noticed() {
        let film = film(30, &[20]);
        // Backwards within a picture, and two pictures in the wrong sequence: all of them appear.
        let mut v = Viewer::new();
        let mut mixed = film.clone();
        mixed.iter_mut().for_each(|p| p.reverse());
        mixed.swap(5, 6);
        mixed.concat().into_iter().for_each(|p| v.hear(p));
        assert_eq!(v.shown, 30);
        assert!(!v.asks() && v.view.shows(DYES[0]));
        // Twice does not matter.
        film.concat().into_iter().for_each(|p| v.hear(p));
        assert_eq!(v.shown, 30);
        // One is missing. Nothing wrong is shown, somebody hears of it once, and the next whole one helps.
        let mut v = Viewer::new();
        for (i, p) in film.iter().enumerate() {
            if i == 9 {
                continue;
            }
            p.iter().cloned().for_each(|p| v.hear(p));
            let shown = match i {
                0..9 => i as u64 + 1,
                9..20 => 9,
                _ => i as u64 - 10,
            };
            assert_eq!(v.shown, shown, "{i}");
            assert_eq!(v.asks(), i == 12, "{i}");
        }
        assert!(v.view.shows(DYES[0]));
        // Whoever comes later needs a whole one as well.
        let mut v = Viewer::new();
        film[4].iter().cloned().for_each(|p| v.hear(p));
        assert!(v.shown == 0 && v.asks());
        // Nonsense does no harm, also if there is much of it.
        for at in 0..2000 {
            let piece = Piece {
                from: 7,
                at: at * 77_777,
                whole: at % 3 == 0,
                part: (at % 5) as u8,
                of: (at % 7) as u8,
                data: vec![at as u8; at as usize % 900],
            };
            v.hear(piece);
            assert!(v.parts.len() <= PARTS);
        }
    }

    /// For two systems: one writes a film into the file FILM_OUT, and the other one reads it from FILM_IN.
    #[test]
    #[ignore = "it needs a file of another system"]
    fn a_film_of_another_system_can_be_read() {
        if let Ok(to) = std::env::var("FILM_OUT") {
            let all = film(40, &[25]).concat();
            let mut b = Vec::new();
            for p in all {
                b.extend(p.at.to_be_bytes());
                b.extend([u8::from(p.whole), p.part, p.of]);
                b.extend((p.data.len() as u32).to_be_bytes());
                b.extend(p.data);
            }
            std::fs::write(to, b).unwrap();
        }
        let Ok(from) = std::env::var("FILM_IN") else {
            return;
        };
        let (b, mut v, mut rest) = (std::fs::read(from).unwrap(), Viewer::new(), 0);
        let start = Instant::now();
        while rest < b.len() {
            let n = |i: usize| u32::from_be_bytes(b[rest + i..][..4].try_into().unwrap());
            let (at, size) = (n(0), n(7) as usize);
            v.hear(Piece {
                from: 7,
                at,
                whole: b[rest + 4] == 1,
                part: b[rest + 5],
                of: b[rest + 6],
                data: b[rest + 11..][..size].to_vec(),
            });
            rest += 11 + size;
        }
        println!("{} pictures in {:?}", v.shown, start.elapsed());
        assert!(v.shown == 40 && v.view.shows(DYES[0]));
    }

    #[test]
    fn a_thin_line_gets_less_for_a_while() {
        let start = Instant::now();
        let mut line = Line {
            rate: 0,
            missed: Vec::new(),
            since: start,
        };
        let after = |ms: u64| start + Duration::from_millis(ms);
        // Now and then something gets lost everywhere.
        assert!(!(0..20).any(|i| line.missed(after(i * 2000))));
        assert_eq!(
            (0..40)
                .filter(|i| line.missed(after(50_000 + i * 300)))
                .count(),
            2
        );
        assert_eq!(line.rate, 2);
        assert!(!line.is_better(after(70_000)));
        assert!(line.is_better(after(80_000)) && !line.is_better(after(81_000)));
        assert!(line.is_better(after(96_000)) && !line.is_better(after(200_000)));
        assert_eq!(line.rate, 0);
    }
}
