//! Talking with those who draw along. A thread of its own takes what the microphone hears, writes it down as Opus
//! and sends it, and plays what others say, all of them together. The window only says whether the microphone is
//! on, and shows who speaks.
//!
//! The microphone and the echo in it are the business of the system: it takes away what comes out of the
//! loudspeaker, and steady noise. On Linux and Windows `echo` does it. As long as somebody only listens, their microphone is not opened at all.

mod clean;
#[cfg(any(target_os = "linux", windows))]
mod echo;
#[cfg(any(target_os = "linux", windows))]
pub mod pc;

use crate::link::{Air, Sound};
#[cfg(any(test, not(any(target_os = "linux", windows))))]
use rune::VoiceSpec;
use rune::{AudioOutput, AudioOutputSpec, SampleFormat, Voice, VoiceMic, VoiceSpeaker};
use rune_audio::opus::OpusDecoder;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Samples in a second, and in a piece of a fiftieth of a second.
const RATE: u32 = 48_000;
const PIECE: usize = 960;
/// Bits in a second of speech.
const BITS: u32 = 48_000;
/// So much is always given to the loudspeaker ahead of time, and with what it is about to fetch never more than that.
const AHEAD: usize = 2 * PIECE;
const FULL: usize = 8 * PIECE;
const TICK: Duration = Duration::from_millis(5);
/// Quieter than this, nobody speaks, and nothing is sent. For so many pieces after a word it goes on.
const QUIET: f32 = 0.004;
const HANG: u32 = 25;
/// So long after the last word the loudspeaker is given back, and the microphone after it was turned off.
const REST: Duration = Duration::from_secs(10);
const LET_GO: Duration = Duration::from_secs(30);
/// How loud everybody is made.
const LOUD: f32 = 0.09;
/// How many steps there are to show how loud somebody speaks.
pub const STEPS: u8 = 4;

// --- Speech as bytes ---

// Writes speech down. The Mac and phones have all that is needed for it.
#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "macos")]
#[path = "talk/opus_mac.rs"]
mod opus;
#[cfg(target_os = "android")]
#[path = "talk/opus_android.rs"]
mod opus;

#[cfg(any(target_os = "linux", windows))]
#[path = "talk/opus_pc.rs"]
mod opus;

#[cfg(not(any(
    target_os = "macos",
    target_os = "android",
    target_os = "linux",
    windows
)))]
mod opus {
    pub struct Encoder;

    impl Encoder {
        pub fn new() -> anyhow::Result<Self> {
            anyhow::bail!("speech cannot be sent from here yet")
        }

        pub fn encode(&mut self, _: &[f32; super::PIECE]) -> Option<Vec<u8>> {
            None
        }
    }
}

fn strength(piece: &[f32]) -> f32 {
    (piece.iter().map(|v| v * v).sum::<f32>() / piece.len().max(1) as f32).sqrt()
}

/// As it is shown: from 0 to `STEPS`.
fn step(strength: f32) -> u8 {
    let db = 20.0 * strength.max(1e-6).log10();
    ((db + 52.0) / 8.0).clamp(0.0, STEPS.into()) as u8
}

/// Goes up at once and down slowly, so that it does not flicker.
#[derive(Clone, Copy, Default)]
struct Meter {
    shown: u8,
    since: u8,
}

impl Meter {
    fn hear(&mut self, strength: f32) {
        let now = step(strength);
        self.since += 1;
        if now >= self.shown {
            (self.shown, self.since) = (now, 0);
        } else if self.since >= 5 {
            (self.shown, self.since) = (self.shown - 1, 0);
        }
    }
}

// --- What one of the others says ---

/// How many pieces wait before they are played, at the least and at the most: as many as the line makes necessary.
const FEWEST: usize = 3;
const MOST: usize = 14;
/// So many missing pieces are guessed. After that it is a pause.
const GUESSED: u32 = 3;
/// How long it is remembered how unevenly pieces have come, in pieces.
const KNOWN: usize = 500;
/// If more wait than is needed, one is left out, but only so often.
const RARELY: u32 = 12;

/// Goes on with a voice where a piece of it is missing: its last wave once more and again.
fn go_on(past: &[f32], n: usize) -> Vec<f32> {
    /// Waves of voices are between these, in samples, and so many samples are compared.
    const WAVES: std::ops::RangeInclusive<usize> = 120..=960;
    const COMPARED: usize = 480;
    let end = past.len();
    if end < WAVES.end() + COMPARED {
        return vec![0.0; n];
    }
    let now = &past[end - COMPARED..];
    let alike = |wave: &usize| {
        let before = &past[end - COMPARED - wave..end - wave];
        let (both, own) =
            (now.iter().zip(before)).fold((0.0, 1e-9), |(b, o), (x, y)| (b + x * y, o + y * y));
        both / own.sqrt()
    };
    let wave = WAVES.max_by(|a, b| alike(a).total_cmp(&alike(b)));
    let last = &past[end - wave.unwrap_or(COMPARED)..];
    last.iter().copied().cycle().take(n).collect()
}

/// From one sound to another one, in a few thousandths of a second.
fn over(from: &[f32], mut to: Vec<f32>) -> Vec<f32> {
    const OVER: usize = 480;
    for (i, (v, f)) in to.iter_mut().zip(from).take(OVER).enumerate() {
        let t = i as f32 / OVER as f32;
        *v = *v * t + f * (1.0 - t);
    }
    to
}

struct Speaker {
    decoder: OpusDecoder,
    /// What was said last, to guess what is missing.
    past: Vec<f32>,
    waiting: BTreeMap<u32, Vec<u8>>,
    /// The next piece. None: it waits until there are enough.
    next: Option<u32>,
    missed: u32,
    /// Counts what is played, pauses as well: that is the clock here.
    now: i64,
    came: i64,
    /// When the last ones came, each measured by when it was said.
    lates: VecDeque<i64>,
    /// How many are gathered before it begins, and how many are to wait.
    want: usize,
    /// Since when none was left out.
    kept: u32,
    /// How loud they usually speak, and what they are multiplied with.
    loud: f32,
    gain: f32,
    /// For how many pieces it has been much quieter than that.
    quiet: u32,
    meter: Meter,
    heard: Instant,
    #[cfg(test)]
    guessed: usize,
}

impl Speaker {
    fn new() -> Option<Self> {
        Some(Self {
            decoder: OpusDecoder::new(RATE, 1).ok()?,
            past: Vec::new(),
            waiting: BTreeMap::new(),
            next: None,
            missed: 0,
            now: 0,
            came: 0,
            lates: VecDeque::new(),
            want: FEWEST,
            kept: 0,
            loud: LOUD,
            gain: 1.0,
            quiet: 0,
            meter: Meter::default(),
            heard: Instant::now(),
            #[cfg(test)]
            guessed: 0,
        })
    }

    fn hear(&mut self, at: u32, speech: Vec<u8>) {
        (self.heard, self.came) = (Instant::now(), self.now);
        // Somebody has begun to count anew.
        let late = self.now - i64::from(at);
        if self.lates.back().is_some_and(|l| (late - l).abs() > 100) {
            self.lates.clear();
            self.stop();
        }
        self.lates.push_back(late);
        if self.lates.len() > KNOWN {
            self.lates.pop_front();
        }
        if at.is_multiple_of(8) {
            self.learn();
        }
        // Too late for this one.
        if self.next.is_some_and(|next| at < next) {
            return;
        }
        self.waiting.insert(at, speech);
        // The loudspeaker has stood still for a while.
        while self.waiting.len() > MOST + 10 {
            let first = self.waiting.pop_first();
            self.next = first.map(|f| f.0 + 1).filter(|_| self.next.is_some());
        }
    }

    /// Almost all of them have to be there in time. Waiting for the very last ones would make everything late.
    fn learn(&mut self) {
        let mut all: Vec<i64> = self.lates.iter().copied().collect();
        all.sort_unstable();
        let most = all[(all.len() * 99 / 100).min(all.len() - 1)] - all[0];
        self.want = (most as usize + 2).clamp(FEWEST, MOST);
    }

    fn stop(&mut self) {
        (self.next, self.missed) = (None, 0);
        self.past.clear();
        self.waiting.clear();
    }

    /// How many pieces after it could have been heard the next one is.
    fn behind(&self, next: u32) -> usize {
        let first = self.lates.iter().min().copied().unwrap_or(0);
        usize::try_from(self.now - i64::from(next) - first).unwrap_or(0)
    }

    fn decode(&mut self, speech: &[u8]) -> Vec<f32> {
        let mut out = Vec::with_capacity(PIECE);
        if self.decoder.decode_packet(speech, &mut out).is_err() {
            out.clear();
        }
        out.resize(PIECE, 0.0);
        out
    }

    /// The next piece, or silence.
    fn play(&mut self) -> Option<Vec<f32>> {
        self.now += 1;
        let first = self.waiting.keys().next().copied();
        let next = match (self.next, first) {
            (Some(n), _) => n,
            // One word can be shorter than what is gathered.
            (None, Some(first))
                if self.waiting.len() >= self.want
                    || self.behind(first) >= self.want
                    || self.now - self.came > self.want as i64 + 1 =>
            {
                self.kept = 0;
                first
            }
            _ => {
                self.meter.hear(0.0);
                return None;
            }
        };
        self.kept += 1;
        let mut out = match self.waiting.remove(&next) {
            Some(speech) => {
                let mut out = self.decode(&speech);
                self.next = Some(next + 1);
                if std::mem::take(&mut self.missed) > 0 {
                    // From what was guessed to what was said.
                    out = over(&go_on(&self.past, PIECE), out);
                } else if self.kept > RARELY
                    && self.behind(next) > self.want + 1
                    && let Some(after) = self.waiting.remove(&(next + 1))
                {
                    // It comes later than it has to. Sooner from here on, without a gap that one would notice.
                    let after = self.decode(&after);
                    out = over(&out, after);
                    (self.next, self.kept) = (Some(next + 2), 0);
                }
                out
            }
            None if self.missed >= GUESSED => {
                // A pause. Then it gathers some again.
                (self.next, self.missed) = (None, 0);
                if first.is_none() {
                    self.stop();
                }
                vec![0.0; PIECE]
            }
            None => {
                self.missed += 1;
                #[cfg(test)]
                {
                    self.guessed += 1;
                }
                // Later ones are there, so this one is lost. If there is none at all, it is only late: then it is still
                // waited for, and from there on more of them wait.
                if first.is_some() {
                    // It has to know that something is missing.
                    let _ = self.decoder.decode_plc(PIECE, &mut Vec::new());
                    self.next = Some(next + 1);
                }
                let mut out = go_on(&self.past, PIECE);
                // Quieter and quieter.
                let gone = |i: usize| (self.missed as f32 - 1.0) + i as f32 / PIECE as f32;
                let fades = |i: usize| 1.0 - gone(i) / GUESSED as f32;
                (out.iter_mut().enumerate()).for_each(|(i, v)| *v *= fades(i));
                out
            }
        };
        self.past.extend(&out);
        self.past.drain(..self.past.len().saturating_sub(2 * PIECE));
        self.level(&mut out);
        Some(out)
    }

    /// Makes everybody about as loud.
    fn level(&mut self, piece: &mut [f32]) {
        /// After so many quiet pieces it is a pause, and not the end of a word.
        const PAUSE: u32 = 10;
        let now = strength(piece);
        if now > 0.01 {
            self.loud += (now - self.loud) * 0.03;
        }
        self.quiet = if now > self.loud * 0.15 {
            0
        } else {
            self.quiet.saturating_add(1)
        };
        // What is left in a pause is noise. Making that louder helps nobody.
        let most = if self.quiet > PAUSE { 1.0 } else { 4.0 };
        let to = (LOUD / self.loud).clamp(0.5, most);
        let from = self.gain;
        self.gain += (to - from) * if self.quiet == 0 { 0.25 } else { 0.1 };
        let n = piece.len() as f32;
        for (i, v) in piece.iter_mut().enumerate() {
            *v *= from + (self.gain - from) * i as f32 / n;
        }
        self.meter.hear(now * self.gain);
    }
}

/// Where several speak at once, it gets louder, but it never breaks.
fn soften(v: f32) -> f32 {
    const FREE: f32 = 0.7;
    let over = v.abs() - FREE;
    if over <= 0.0 {
        return v;
    }
    let rest = 1.0 - FREE;
    (FREE + rest * (over / rest).tanh()).copysign(v)
}

// --- The microphone and the loudspeaker ---

pub enum Device {
    /// Only the loudspeaker.
    Plays(AudioOutput),
    Both(Voice, VoiceMic, VoiceSpeaker),
    /// Both, where the system does not take one out of the other.
    #[cfg(any(target_os = "linux", windows))]
    Pair(Box<pc::Duplex>),
    /// Those of a phone, and what has to be given back after them.
    #[cfg(target_os = "android")]
    Phone(android::Sound, Box<dyn Send>),
}

/// Opens the loudspeaker, or if that is wanted both.
pub type Open = Box<dyn FnMut(bool) -> anyhow::Result<Device> + Send>;

/// Those of this computer. On a phone it is `android::open`.
pub fn device(mic: bool) -> anyhow::Result<Device> {
    #[cfg(any(target_os = "linux", windows))]
    if mic {
        return Ok(Device::Pair(Box::new(pc::Duplex::open()?)));
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    if mic {
        let (voice, mic, speaker) = Voice::open(VoiceSpec::new(RATE, 1))?;
        voice.start();
        return Ok(Device::Both(voice, mic, speaker));
    }
    Ok(Device::Plays(loudspeaker()?))
}

fn loudspeaker() -> anyhow::Result<AudioOutput> {
    let spec = AudioOutputSpec::new(SampleFormat::F32, RATE, 1)
        .buffer_duration(Duration::from_millis(200))
        .target_latency(Duration::from_millis(20))
        .app_name("Denkink");
    let out = AudioOutput::open(spec)?;
    out.play();
    Ok(out)
}

impl Device {
    /// How many samples are not played yet.
    fn waits(&self) -> usize {
        match self {
            Self::Plays(o) => o.position().queued_frames() as usize,
            Self::Both(_, _, s) => s.queued_frames(),
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(d) => d.waits(),
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.waits(),
        }
    }

    fn play(&mut self, piece: &[f32]) {
        // If there is no room it is too late for this piece anyway.
        match self {
            Self::Plays(o) => drop(o.push_f32(piece)),
            Self::Both(_, _, s) => drop(s.push(piece)),
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(d) => d.play(piece),
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.play(piece),
        }
    }

    /// The microphone is open, whether it is on or not.
    fn hears(&self) -> bool {
        match self {
            Self::Plays(_) => false,
            Self::Both(..) => true,
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(_) => true,
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.hears(),
        }
    }

    /// The next piece from the microphone, if all of it is there.
    fn hear(&mut self) -> Option<[f32; PIECE]> {
        let mut piece = [0.0; PIECE];
        match self {
            Self::Both(_, mic, _) if mic.available_frames() >= PIECE => {
                mic.read(&mut piece);
                Some(piece)
            }
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(d) => d.hear(),
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.hear(),
            _ => None,
        }
    }

    /// What it has heard until now does not count.
    fn turn(&mut self, on: bool) {
        match self {
            Self::Plays(_) => {}
            Self::Both(voice, mic, _) => {
                voice.set_muted(!on);
                mic.clear();
            }
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(d) => d.clear(),
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.clear(),
        }
    }

    /// Somebody has plugged something in or pulled it out, and it has to be opened again.
    fn is_gone(&self) -> bool {
        match self {
            #[cfg(target_os = "android")]
            Self::Phone(s, _) => s.is_gone(),
            _ => false,
        }
    }

    fn trouble(&self) -> Option<String> {
        match self {
            Self::Both(v, ..) => match v.state() {
                rune::VoiceState::Failed(e) => Some(e),
                _ => None,
            },
            #[cfg(any(target_os = "linux", windows))]
            Self::Pair(d) => d.trouble(),
            _ => None,
        }
    }
}

/// How much has to wait for the loudspeaker. Some fetch 10 ms at once, others 85 ms, and nobody says so before. It
/// fetches as much as it has played since the last time, so the store grows with the time until it does.
struct Store {
    waits: usize,
    fetched: Instant,
}

impl Store {
    fn new(now: Instant) -> Self {
        Self {
            waits: 0,
            fetched: now,
        }
    }

    /// `waits`: how much waits now. Says whether one more piece is needed. If so, it is given right after that.
    fn needs(&mut self, waits: usize, now: Instant) -> bool {
        if waits < self.waits {
            self.fetched = now;
        }
        let played = (now - self.fetched).as_secs_f32() * RATE as f32;
        let needs = waits < (AHEAD + played as usize).min(FULL);
        self.waits = waits + if needs { PIECE } else { 0 };
        needs
    }
}

// --- The conversation ---

/// What the window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// The microphone here is on.
    pub on: bool,
    /// How loud one speaks here, up to `STEPS`.
    pub own: u8,
    /// And the others who speak at the moment, by their numbers.
    pub others: HashMap<u64, u8>,
}

enum Word {
    Sound(Sound),
    Mic(bool),
    End,
}

#[derive(Default)]
struct Shared {
    heard: Heard,
    changed: bool,
    trouble: Option<String>,
}

/// It ends when this is dropped.
pub struct Talk {
    words: Sender<Word>,
    shared: Arc<Mutex<Shared>>,
    on: bool,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Talk {
    /// `number`: of the one here. `wake` is called when there is something else to show.
    pub fn new(number: u64, air: Air, open: Open, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (words, inbox) = channel();
        let ear = words.clone();
        air.listen(move |s| {
            let _ = ear.send(Word::Sound(s));
        });
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut talks = Talks {
            number,
            air,
            open,
            wake,
            shared: shared.clone(),
            on: false,
            off_since: Instant::now(),
            encoder: None,
            clean: None,
            device: None,
            store: Store::new(Instant::now()),
            broken: None,
            speakers: HashMap::new(),
            at: 0,
            hang: 0,
            before: Vec::new(),
            own: Meter::default(),
            told: Instant::now(),
        };
        let run = move || talks.run(&inbox);
        let thread = std::thread::Builder::new().name("talk".into()).spawn(run);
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
        let _ = self.words.send(Word::Mic(on));
    }

    pub fn heard(&self) -> Heard {
        let mut s = self.shared.lock().expect("a conversation");
        s.changed = false;
        s.heard.clone()
    }

    pub fn has_news(&self) -> bool {
        let s = self.shared.lock().expect("a conversation");
        s.changed || s.trouble.is_some()
    }

    /// Why it does not work. The microphone is off then.
    pub fn trouble(&mut self) -> Option<String> {
        let trouble = self.shared.lock().expect("a conversation").trouble.take();
        if trouble.is_some() {
            self.on = false;
        }
        trouble
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        let _ = self.words.send(Word::End);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What the thread has.
struct Talks {
    number: u64,
    air: Air,
    open: Open,
    wake: Arc<dyn Fn() + Send + Sync>,
    shared: Arc<Mutex<Shared>>,
    on: bool,
    off_since: Instant,
    encoder: Option<opus::Encoder>,
    clean: Option<clean::Clean>,
    device: Option<Device>,
    store: Store,
    /// When the loudspeaker could not be opened. It is tried again a little later.
    broken: Option<Instant>,
    speakers: HashMap<u64, Speaker>,
    /// Pieces are counted on in pauses as well.
    at: u32,
    hang: u32,
    /// The last two that were too quiet, because words begin quietly.
    before: Vec<Sound>,
    own: Meter,
    told: Instant,
}

impl Talks {
    fn run(&mut self, inbox: &Receiver<Word>) {
        loop {
            // Nothing to do until somebody says something.
            let mut word = match self.device {
                None => inbox.recv().ok(),
                Some(_) => inbox.recv_timeout(TICK).ok(),
            };
            while let Some(w) = word {
                match w {
                    Word::End => return,
                    Word::Mic(on) => self.turn(on),
                    Word::Sound(s) if s.from != self.number => {
                        if !self.speakers.contains_key(&s.from)
                            && let Some(new) = Speaker::new()
                        {
                            self.speakers.insert(s.from, new);
                        }
                        if let Some(who) = self.speakers.get_mut(&s.from) {
                            who.hear(s.at, s.speech);
                        }
                    }
                    Word::Sound(_) => {}
                }
                word = inbox.try_recv().ok();
            }
            self.keep_device();
            self.listen();
            self.play();
            self.tell();
        }
    }

    fn turn(&mut self, on: bool) {
        self.on = on;
        self.off_since = Instant::now();
        (self.hang, self.own) = (0, Meter::default());
        self.before.clear();
        // Those who speak in tests are tones, and that is no voice.
        self.clean = (on && !cfg!(test)).then(clean::Clean::new);
        if on && self.encoder.is_none() {
            match opus::Encoder::new() {
                Ok(e) => self.encoder = Some(e),
                Err(e) => return self.fail(&format!("{e:#}")),
            }
        }
        if let Some(d) = self.device.as_mut().filter(|d| d.hears()) {
            return d.turn(on);
        }
        if !on {
            return;
        }
        // The one that only plays goes first: there is one way to the loudspeaker.
        self.device = None;
        match (self.open)(true) {
            Ok(d) => self.device = Some(d),
            Err(e) => self.fail(&format!("{e:#}")),
        }
    }

    fn fail(&mut self, why: &str) {
        self.on = false;
        self.device = None;
        self.shared.lock().expect("a conversation").trouble = Some(why.into());
        (self.wake)();
    }

    /// Opens the loudspeaker once somebody says something, and gives everything back when it is not needed.
    fn keep_device(&mut self) {
        self.speakers.retain(|_, s| s.heard.elapsed() < REST);
        if let Some(e) = self.device.as_ref().and_then(Device::trouble) {
            return self.fail(&e);
        }
        if let Some(old) = self.device.take_if(|d| d.is_gone()) {
            let hears = old.hears();
            // The old one goes first: there is one way to the loudspeaker.
            drop(old);
            if hears && self.on {
                match (self.open)(true) {
                    Ok(d) => self.device = Some(d),
                    Err(e) => return self.fail(&format!("{e:#}")),
                }
            }
        }
        let needed = match &self.device {
            Some(d) if d.hears() => self.on || self.off_since.elapsed() < LET_GO,
            _ => !self.speakers.is_empty(),
        };
        if !needed {
            self.device = None;
        }
        let waits = (self.broken).is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        if self.device.is_none() && !self.speakers.is_empty() && !waits {
            match (self.open)(false) {
                Ok(d) => (self.device, self.broken) = (Some(d), None),
                Err(e) => {
                    eprintln!("no loudspeaker: {e:#}");
                    self.broken = Some(Instant::now());
                }
            }
        }
        if self.device.is_none() {
            self.speakers.clear();
        }
    }

    /// What the microphone hears goes to the others.
    fn listen(&mut self) {
        while let Some(mut piece) = self.device.as_mut().and_then(Device::hear) {
            if !self.on {
                continue;
            }
            if let Some(c) = &mut self.clean {
                c.clean(&mut piece);
            }
            self.at = self.at.wrapping_add(1);
            let now = strength(&piece);
            self.own.hear(now);
            // It has to hear the pauses as well.
            let speech = self.encoder.as_mut().and_then(|e| e.encode(&piece));
            let Some(speech) = speech else { continue };
            let sound = Sound {
                from: self.number,
                at: self.at,
                speech,
            };
            self.hang = if now > QUIET {
                HANG
            } else {
                self.hang.saturating_sub(1)
            };
            if self.hang == 0 {
                self.before.push(sound);
                if self.before.len() > 2 {
                    self.before.remove(0);
                }
                continue;
            }
            for s in self.before.drain(..) {
                self.air.say(&s);
            }
            self.air.say(&sound);
        }
    }

    /// All others at once.
    fn play(&mut self) {
        let Some(device) = &mut self.device else {
            return;
        };
        let now = Instant::now();
        while self.store.needs(device.waits(), now) {
            let mut all = [0.0; PIECE];
            for piece in self.speakers.values_mut().filter_map(Speaker::play) {
                all.iter_mut().zip(piece).for_each(|(a, b)| *a += b);
            }
            device.play(&all.map(soften));
        }
    }

    /// The window hears of it a few times a second at most, and only if it looks different.
    fn tell(&mut self) {
        let now = Heard {
            on: self.on,
            own: if self.on { self.own.shown } else { 0 },
            others: (self.speakers.iter())
                .map(|(n, s)| (*n, s.meter.shown))
                .filter(|s| s.1 > 0)
                .collect(),
        };
        let mut shared = self.shared.lock().expect("a conversation");
        if now == shared.heard || self.told.elapsed() < Duration::from_millis(80) {
            // With nothing open there is no next time.
            if self.device.is_some() || now == shared.heard {
                return;
            }
        }
        (shared.heard, shared.changed) = (now, true);
        drop(shared);
        self.told = Instant::now();
        (self.wake)();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rune::FakeVoice;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn tone(hz: f32, loud: f32, from: usize, n: usize) -> Vec<f32> {
        let turn = std::f32::consts::TAU * hz / RATE as f32;
        // Whole seconds are whole waves.
        let one = |i: usize| loud * (turn * ((from + i) % RATE as usize) as f32).sin();
        (0..n).map(one).collect()
    }

    /// How much of a tone is in there.
    pub fn share(all: &[f32], hz: f32) -> f32 {
        let turn = std::f32::consts::TAU * hz / RATE as f32;
        let (mut a, mut b) = (0.0, 0.0);
        for (i, v) in all.iter().enumerate() {
            let x = turn * (i % RATE as usize) as f32;
            a += v * x.cos();
            b += v * x.sin();
        }
        2.0 * (a * a + b * b).sqrt() / all.len().max(1) as f32
    }

    /// A computer that hears a tone in its microphone, and what comes out of its loudspeaker.
    pub struct Head {
        pub out: Arc<Mutex<Vec<f32>>>,
        /// How loud the tone is, in thousandths.
        pub loud: Arc<std::sync::atomic::AtomicU32>,
        pub fake: FakeVoice,
        ends: Arc<AtomicBool>,
    }

    impl Head {
        pub fn new(hz: f32) -> (Self, Open) {
            let fake = FakeVoice::new();
            let head = Self {
                out: Arc::default(),
                loud: Arc::new(200.into()),
                fake: fake.clone(),
                ends: Arc::default(),
            };
            let (out, loud, ends) = (head.out.clone(), head.loud.clone(), head.ends.clone());
            let f = fake.clone();
            std::thread::spawn(move || {
                let (start, mut done) = (Instant::now(), 0);
                while !ends.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(5));
                    let now = (start.elapsed().as_secs_f64() * f64::from(RATE)) as usize;
                    let loud = loud.load(Ordering::Relaxed) as f32 / 1000.0;
                    f.push_mic(&tone(hz, loud, done, now - done));
                    let mut played = vec![0.0; now - done];
                    f.drain_speaker(&mut played);
                    out.lock().unwrap().extend(played);
                    done = now;
                }
            });
            let open = move |mic: bool| {
                let spec = VoiceSpec::new(RATE, 1).muted(!mic);
                let (voice, mic, speaker) = Voice::open_fake(spec, &fake)?;
                voice.start();
                Ok(Device::Both(voice, mic, speaker))
            };
            (head, Box::new(open))
        }

        /// How much of a tone was played in the last third of a second.
        pub fn hears(&self, hz: f32) -> f32 {
            let out = self.out.lock().unwrap();
            share(&out[out.len().saturating_sub(16_000)..], hz)
        }
    }

    impl Drop for Head {
        fn drop(&mut self) {
            self.ends.store(true, Ordering::Relaxed);
        }
    }

    fn pieces(hz: f32, loud: f32, n: usize) -> Vec<Vec<u8>> {
        let mut e = opus::Encoder::new().unwrap();
        let one = |i: usize| {
            let piece = tone(hz, loud, i * PIECE, PIECE);
            e.encode(&piece.try_into().unwrap())
        };
        (0..n).filter_map(one).collect()
    }

    #[test]
    fn speech_survives_being_written_down() {
        let all = pieces(440.0, 0.2, 100);
        assert!(all.len() >= 98, "{}", all.len());
        let bytes: usize = all.iter().map(Vec::len).sum();
        assert!(bytes / all.len() < 140, "{bytes}");
        let mut d = OpusDecoder::new(RATE, 1).unwrap();
        let mut out = Vec::new();
        for p in &all {
            assert_eq!(d.decode_packet(p, &mut out).unwrap(), PIECE);
        }
        let end = &out[out.len() - 24_000..];
        assert!((share(end, 440.0) - 0.2).abs() < 0.03);
        assert!((strength(end) - 0.141).abs() < 0.02);
    }

    /// With somebody who really speaks. SPEECH_IN: samples as f32, 48,000 in a second. Writes what comes out, and the
    /// packets, beside it.
    #[test]
    #[ignore = "it needs somebody who speaks"]
    fn real_speech_survives() {
        let Ok(from) = std::env::var("SPEECH_IN") else {
            return;
        };
        let b = std::fs::read(&from).unwrap();
        let mut packets = Vec::new();
        if from.ends_with("packets") {
            // Those of another system.
            let mut rest = &b[..];
            while let Some((n, more)) = rest.split_first_chunk() {
                let (one, more) = more.split_at(u32::from_le_bytes(*n) as usize);
                packets.push(one.to_vec());
                rest = more;
            }
        } else {
            let sample = |c: &[u8]| f32::from_le_bytes(c.try_into().unwrap());
            let all: Vec<f32> = b.chunks_exact(4).map(sample).collect();
            let mut e = opus::Encoder::new().unwrap();
            for c in all.chunks_exact(PIECE) {
                packets.extend(e.encode(c.try_into().unwrap()));
            }
        }
        let (mut d, mut out, mut kinds) = (
            OpusDecoder::new(RATE, 1).unwrap(),
            Vec::new(),
            BTreeMap::new(),
        );
        let (mut raw, mut bad) = (Vec::new(), 0);
        for p in &packets {
            *kinds.entry(p[0] >> 3).or_insert(0) += 1;
            let before = out.len();
            if d.decode_packet(p, &mut out).is_err() {
                bad += 1;
            }
            out.resize(before + PIECE, 0.0);
            raw.extend((p.len() as u32).to_le_bytes());
            raw.extend(p);
        }
        println!("{} packets, kinds {kinds:?}, {bad} bad", packets.len());
        let bytes: Vec<u8> = out.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(format!("{from}.out"), bytes).unwrap();
        std::fs::write(format!("{from}.packets"), raw).unwrap();
    }

    /// Plays silence, and sees whether the loudspeaker gets as much as it can play. DENKINK_MIC=1: with the microphone
    /// open and mute, which is another way to the loudspeaker.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "it needs a loudspeaker"]
    fn the_loudspeaker_gets_enough() {
        let mic = std::env::var("DENKINK_MIC").is_ok();
        let mut d = device(mic).unwrap();
        d.turn(false);
        // The first time, the system asks whether this may use the microphone.
        let asked = Instant::now();
        while let Device::Both(voice, ..) = &d
            && voice.state() != rune::VoiceState::Running
        {
            assert!(asked.elapsed().as_secs() < 30, "{:?}", voice.state());
            std::thread::sleep(TICK);
        }
        let mut store = Store::new(Instant::now());
        let (start, mut given, mut half, mut most) = (Instant::now(), 0, None, 0);
        while start.elapsed() < Duration::from_secs(6) {
            let now = Instant::now();
            while store.needs(d.waits(), now) {
                d.play(&[0.0; PIECE]);
                given += PIECE;
            }
            // Until then it begins.
            if now - start > Duration::from_secs(2) {
                half.get_or_insert((now, given));
                most = most.max(d.waits());
            }
            std::thread::sleep(TICK);
        }
        let (then, before) = half.unwrap();
        let rate = (given - before) as f32 / then.elapsed().as_secs_f32();
        println!("microphone {mic}: {rate:.0} samples a second, {most} waited at the most");
        assert!(rate > RATE as f32 * 0.97, "{rate}");
    }

    #[test]
    fn the_noise_in_a_pause_is_not_made_louder() {
        let mut s = Speaker::new().unwrap();
        let mut say = |loud: f32, n: usize| {
            let mut out = 0.0;
            for i in 0..n {
                let mut p = tone(300.0, loud, i * PIECE, PIECE);
                s.level(&mut p);
                out = strength(&p) / strength(&tone(300.0, loud, i * PIECE, PIECE));
            }
            out
        };
        // Somebody speaks quietly, and is made louder.
        assert!(say(0.03, 300) > 3.0);
        // The end of a word and a short stop are as they were.
        assert!(say(0.002, 8) > 3.0);
        assert!(say(0.03, 50) > 3.0);
        // A pause gets quiet, and the next word is as loud as the last one again after a tenth of a second.
        assert!(say(0.002, 60) < 1.1);
        assert!(say(0.03, 6) > 2.6);
    }

    /// Counts what is missing after the first half second, and says how much waited at the most.
    fn fetches(at_once: usize) -> (usize, usize) {
        let start = Instant::now();
        let mut store = Store::new(start);
        let (mut waits, mut missing, mut most, mut fetched) = (0usize, 0, 0, 0);
        let (mut ms, mut round) = (0, 0);
        while ms < 10_000 {
            // Whoever fetches is on time, and we look now and then, sometimes late.
            while fetched * at_once * 1000 <= ms * RATE as usize {
                if ms > 500 {
                    missing += at_once.saturating_sub(waits);
                }
                waits = waits.saturating_sub(at_once);
                fetched += 1;
            }
            while store.needs(waits, start + Duration::from_millis(ms as u64)) {
                waits += PIECE;
            }
            most = most.max(waits);
            round += 1;
            ms += if round % 9 == 0 { 15 } else { 5 };
        }
        (missing, most)
    }

    #[test]
    fn a_loudspeaker_that_fetches_much_at_once_gets_it() {
        // 4,096 is what a Mac did, with 1,920 ready: more than half of what was said was missing.
        for at_once in [240, 512, 962, 1024, 1924, 2048, 4096] {
            let (missing, most) = fetches(at_once);
            assert_eq!(missing, 0, "{at_once} at once");
            assert!(most <= at_once + AHEAD + 2 * PIECE, "{at_once}: {most}");
        }
    }

    #[test]
    fn a_bad_line_is_not_heard_much() {
        let all = pieces(440.0, 0.2, 400);
        let mut s = Speaker::new().unwrap();
        let mut out = Vec::new();
        let mut queue: Vec<(usize, u32)> = Vec::new();
        for (i, _) in all.iter().enumerate() {
            // Every 20th is lost, and the others come up to two pieces later, not in their sequence.
            if i % 20 != 7 {
                queue.push((i + (i * 7) % 3, i as u32));
            }
            let (now, later) = queue.iter().partition::<Vec<_>, _>(|q| q.0 <= i);
            queue = later;
            for (_, at) in now {
                s.hear(at, all[at as usize].clone());
            }
            out.extend(s.play().unwrap_or_else(|| vec![0.0; PIECE]));
            assert!(s.waiting.len() <= MOST, "{}", s.waiting.len());
        }
        let end = &out[96_000..];
        // It was made quieter: 0.141 is louder than others are.
        assert!((strength(end) - LOUD).abs() < 0.02, "{}", strength(end));
        let gaps = end.chunks(PIECE).filter(|c| strength(c) < 0.6 * LOUD);
        assert_eq!(gaps.count(), 0);
    }

    /// A phone at home: most pieces come at once, but its radio sleeps now and then, and what came in the meantime
    /// comes together, up to a quarter of a second later. And the loudspeaker takes two pieces at a time.
    #[test]
    fn a_radio_that_sleeps_is_not_heard() {
        const N: usize = 1500;
        let all = pieces(440.0, 0.2, N);
        let n = all.len();
        let mut s = Speaker::new().unwrap();
        let (mut out, mut dice, mut awake) = (Vec::new(), 7u32, 0.0f32);
        let mut roll = || {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (dice >> 8) as f32 / (1 << 24) as f32
        };
        // When each of them comes, in pieces.
        let mut comes = Vec::new();
        for i in 0..n {
            let now = i as f32 + 0.2;
            if now >= awake && roll() < 0.1 {
                awake = now + 2.0 + 10.0 * roll() * roll();
            }
            comes.push(now.max(awake));
        }
        let (mut next, mut early) = (0, 0);
        for tick in 0..n / 2 {
            if tick == 125 {
                early = s.guessed;
            }
            while next < n && comes[next] <= 2.0 * tick as f32 {
                s.hear(next as u32, all[next].clone());
                next += 1;
            }
            for _ in 0..2 {
                out.extend(s.play().unwrap_or_else(|| vec![0.0; PIECE]));
            }
        }
        // It may take five seconds until it knows the line.
        let end = &out[250 * PIECE..];
        let gaps = end
            .chunks(PIECE / 2)
            .filter(|c| strength(c) < 0.5 * LOUD)
            .count();
        let late = (n - s.next.unwrap_or(0) as usize) as f32 * 20.0;
        let (guessed, count) = (s.guessed - early, end.len() / PIECE);
        println!("{guessed} guessed of {count}, {gaps} halves silent, {late} ms behind");
        assert!(guessed * 50 < count && gaps <= 2, "{guessed} {gaps}");
        assert!(late <= 340.0, "{late}");
    }

    #[test]
    fn what_comes_all_at_once_is_not_late_for_ever() {
        let all = pieces(440.0, 0.2, 600);
        let mut s = Speaker::new().unwrap();
        // The line stood still for a fifth of a second.
        for i in 0..10u32 {
            s.hear(i, all[i as usize].clone());
        }
        for i in 10..590u32 {
            s.hear(i, all[i as usize].clone());
            s.play().unwrap();
        }
        assert!(s.waiting.len() <= FEWEST + 1, "{}", s.waiting.len());
        // Somebody who comes again counts anew.
        for i in 0..6 {
            s.hear(i, all[i as usize].clone());
        }
        assert!(s.play().is_some() && s.next == Some(1));
        // A pause ends it, and the next word is heard from its beginning.
        while s.play().is_some() {}
        assert!(s.next.is_none() && s.meter.shown < STEPS);
        for i in 200..205 {
            s.hear(i, all[i as usize].clone());
        }
        s.play().unwrap();
        assert_eq!(s.next, Some(201));
    }

    #[test]
    fn many_at_once_do_not_break_the_sound() {
        for v in [-9.0, -1.0, -0.8, 0.0, 0.5, 0.7, 0.71, 1.5, 30.0] {
            let s = soften(v);
            assert!(s.abs() <= 1.0 && (v.abs() > 0.7 || s == v), "{v} {s}");
        }
        assert!(soften(0.9) > soften(0.8));
        assert_eq!((step(0.0), step(0.004), step(0.5)), (0, 0, STEPS));
    }
}
