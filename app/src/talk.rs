//! Talking with those who draw along. A thread of its own takes what the microphone hears, writes it down as Opus
//! and sends it, and plays what others say, all of them together. The window only says whether the microphone is
//! on, and shows who speaks.
//!
//! The microphone and the echo in it are the business of the system: it takes away what comes out of the
//! loudspeaker, and steady noise. As long as somebody only listens, their microphone is not opened at all.

use crate::link::{Air, Sound};
use rune::{AudioOutput, AudioOutputSpec, SampleFormat, Voice, VoiceMic, VoiceSpeaker, VoiceSpec};
use rune_audio::opus::OpusDecoder;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Samples in a second, and in a piece of a fiftieth of a second.
const RATE: u32 = 48_000;
const PIECE: usize = 960;
/// So much is given to the loudspeaker ahead of time.
const AHEAD: usize = 2 * PIECE;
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

/// Writes speech down. The system has all that is needed for it.
#[cfg(target_os = "macos")]
mod opus {
    use super::{PIECE, RATE};
    use anyhow::ensure;
    use std::ffi::c_void;
    use std::ptr::null_mut;

    /// `AudioStreamBasicDescription`.
    #[repr(C)]
    #[derive(Default)]
    struct Format {
        rate: f64,
        id: u32,
        flags: u32,
        bytes_per_packet: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels: u32,
        bits: u32,
        reserved: u32,
    }

    /// `AudioBuffer`.
    #[repr(C)]
    struct Buffer {
        channels: u32,
        bytes: u32,
        data: *mut c_void,
    }

    /// `AudioBufferList` with one of them.
    #[repr(C)]
    struct List {
        count: u32,
        one: Buffer,
    }

    /// `AudioStreamPacketDescription`.
    #[repr(C)]
    #[derive(Default)]
    struct Packet {
        start: i64,
        frames: u32,
        bytes: u32,
    }

    type Converter = *mut c_void;
    type Give =
        unsafe extern "C" fn(Converter, *mut u32, *mut List, *mut *mut Packet, *mut c_void) -> i32;

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioConverterNew(from: *const Format, to: *const Format, out: *mut Converter) -> i32;
        fn AudioConverterDispose(c: Converter) -> i32;
        fn AudioConverterSetProperty(c: Converter, id: u32, size: u32, v: *const c_void) -> i32;
        fn AudioConverterFillComplexBuffer(
            c: Converter,
            give: Give,
            user: *mut c_void,
            packets: *mut u32,
            out: *mut List,
            about: *mut Packet,
        ) -> i32;
    }

    const PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const OPUS: u32 = u32::from_be_bytes(*b"opus");
    /// `kAudioConverterEncodeBitRate`.
    const BIT_RATE: u32 = u32::from_be_bytes(*b"brat");
    /// Floating point numbers without gaps.
    const FLOATS: u32 = 1 | 8;
    /// What `give` says when there is nothing more at the moment.
    const LATER: i32 = 1;

    pub struct Encoder(Converter);

    // SAFETY: a converter may be used by one thread after another, and nobody else has this one.
    unsafe impl Send for Encoder {}

    impl Encoder {
        pub fn new() -> anyhow::Result<Self> {
            let from = Format {
                rate: RATE.into(),
                id: PCM,
                flags: FLOATS,
                bytes_per_packet: 4,
                frames_per_packet: 1,
                bytes_per_frame: 4,
                channels: 1,
                bits: 32,
                reserved: 0,
            };
            let to = Format {
                rate: RATE.into(),
                id: OPUS,
                frames_per_packet: PIECE as u32,
                channels: 1,
                ..Format::default()
            };
            let mut c = null_mut();
            // SAFETY: both formats live during the call, as in AudioConverter.h.
            let done = unsafe { AudioConverterNew(&from, &to, &mut c) };
            ensure!(done == 0 && !c.is_null(), "speech cannot be sent ({done})");
            let rate = 32_000u32;
            // Without that it takes what the system finds right.
            // SAFETY: the property is one u32.
            unsafe { AudioConverterSetProperty(c, BIT_RATE, 4, (&raw const rate).cast()) };
            Ok(Self(c))
        }

        /// None: it wants to hear more first.
        pub fn encode(&mut self, piece: &[f32; PIECE]) -> Option<Vec<u8>> {
            /// Gives the piece once.
            unsafe extern "C" fn give(
                _: Converter,
                count: *mut u32,
                out: *mut List,
                _: *mut *mut Packet,
                user: *mut c_void,
            ) -> i32 {
                // SAFETY: `user` is what `encode` has passed, which waits until the converter is done, and the
                // converter gives pointers to a count and to a list with one buffer.
                unsafe {
                    let left = &mut *user.cast::<Option<*const f32>>();
                    let Some(piece) = left.take() else {
                        *count = 0;
                        return LATER;
                    };
                    *count = PIECE as u32;
                    (*out).one = Buffer {
                        channels: 1,
                        bytes: (PIECE * 4) as u32,
                        data: piece.cast_mut().cast(),
                    };
                }
                0
            }
            let mut out = vec![0u8; 1500];
            let mut list = List {
                count: 1,
                one: Buffer {
                    channels: 1,
                    bytes: out.len() as u32,
                    data: out.as_mut_ptr().cast(),
                },
            };
            let (mut packets, mut about) = (1u32, Packet::default());
            let mut left = Some(piece.as_ptr());
            // SAFETY: all of them live until it returns, `out` has as many bytes as the list says, and the
            // converter only reads from the piece.
            let done = unsafe {
                AudioConverterFillComplexBuffer(
                    self.0,
                    give,
                    (&raw mut left).cast(),
                    &mut packets,
                    &mut list,
                    &mut about,
                )
            };
            if packets == 0 || !matches!(done, 0 | LATER) {
                return None;
            }
            out.truncate((about.bytes as usize).min(out.len()));
            Some(out)
        }
    }

    impl Drop for Encoder {
        fn drop(&mut self) {
            // SAFETY: it was made by `AudioConverterNew` and is not used any more.
            unsafe { AudioConverterDispose(self.0) };
        }
    }
}

#[cfg(not(target_os = "macos"))]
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

/// The fewest and the most pieces that wait before they are played, for lines on which they come unevenly.
const FEWEST: usize = 3;
const MOST: usize = 9;
/// So many missing pieces are guessed. After that it is a pause.
const GUESSED: u32 = 3;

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

struct Speaker {
    decoder: OpusDecoder,
    /// What was said last, to guess what is missing.
    past: Vec<f32>,
    waiting: BTreeMap<u32, Vec<u8>>,
    /// The next piece. None: it waits until there are enough.
    next: Option<u32>,
    missed: u32,
    /// How many are gathered before it begins.
    want: usize,
    /// The fewest that were waiting lately, and for how long that was counted. If that stays high, it all comes later
    /// than it has to.
    least: usize,
    counted: u32,
    /// How loud they usually speak, and what they are multiplied with.
    loud: f32,
    gain: f32,
    meter: Meter,
    heard: Instant,
}

impl Speaker {
    fn new() -> Option<Self> {
        Some(Self {
            decoder: OpusDecoder::new(RATE, 1).ok()?,
            past: Vec::new(),
            waiting: BTreeMap::new(),
            next: None,
            missed: 0,
            want: FEWEST,
            least: usize::MAX,
            counted: 0,
            loud: LOUD,
            gain: 1.0,
            meter: Meter::default(),
            heard: Instant::now(),
        })
    }

    fn hear(&mut self, at: u32, speech: Vec<u8>) {
        self.heard = Instant::now();
        if let Some(next) = self.next {
            // Too late, or somebody who has begun to count anew.
            if at < next {
                if next - at < 100 {
                    return;
                }
                self.stop();
            }
        }
        self.waiting.insert(at, speech);
        // The loudspeaker has stood still for a while.
        while self.waiting.len() > MOST + 6 {
            let first = self.waiting.pop_first();
            self.next = first.map(|f| f.0 + 1).filter(|_| self.next.is_some());
        }
    }

    fn stop(&mut self) {
        (self.next, self.missed) = (None, 0);
        self.past.clear();
        (self.least, self.counted) = (usize::MAX, 0);
        self.waiting.clear();
    }

    /// The next piece, or silence.
    fn play(&mut self) -> Option<Vec<f32>> {
        let first = *self.waiting.keys().next().unwrap_or(&0);
        let mut next = match self.next {
            Some(n) => n,
            // One word can be shorter than what is gathered.
            None if self.waiting.len() >= self.want
                || !self.waiting.is_empty() && self.heard.elapsed().as_millis() > 80 =>
            {
                first
            }
            None => {
                self.meter.hear(0.0);
                return None;
            }
        };
        self.least = self.least.min(self.waiting.len());
        self.counted += 1;
        if self.counted >= 50 {
            if self.least > self.want {
                // Sooner from here on, without a gap that one would notice.
                for _ in 0..(self.least - self.want).div_ceil(2) {
                    self.waiting.remove(&next);
                    next += 1;
                }
            } else if self.least > 1 {
                self.want = (self.want - 1).max(FEWEST);
            }
            (self.least, self.counted) = (usize::MAX, 0);
        }
        let mut out = Vec::with_capacity(PIECE);
        match self.waiting.remove(&next) {
            Some(speech) => {
                if self.decoder.decode_packet(&speech, &mut out).is_err() {
                    out.clear();
                }
                if std::mem::take(&mut self.missed) > 0 {
                    // From what was guessed to what was said.
                    const OVER: usize = 240;
                    let guess = go_on(&self.past, OVER);
                    for (i, (v, g)) in out.iter_mut().zip(guess).enumerate() {
                        let t = i as f32 / OVER as f32;
                        *v = *v * t + g * (1.0 - t);
                    }
                }
                self.next = Some(next + 1);
            }
            None if self.missed >= GUESSED => {
                // A pause. If more is there already, it goes on with that.
                self.missed = 0;
                self.next = self.waiting.keys().next().copied();
                if self.next.is_none() {
                    self.stop();
                }
            }
            None => {
                self.missed += 1;
                // It has to know that something is missing.
                let _ = self.decoder.decode_plc(PIECE, &mut out);
                out = go_on(&self.past, PIECE);
                // Quieter and quieter.
                let gone = |i: usize| (self.missed as f32 - 1.0) + i as f32 / PIECE as f32;
                let fades = |i: usize| 1.0 - gone(i) / GUESSED as f32;
                (out.iter_mut().enumerate()).for_each(|(i, v)| *v *= fades(i));
                self.next = Some(next + 1);
                if self.missed == 1 && self.waiting.is_empty() && self.meter.shown > 0 {
                    self.want = (self.want + 1).min(MOST);
                }
            }
        }
        out.resize(PIECE, 0.0);
        self.past.extend(&out);
        self.past.drain(..self.past.len().saturating_sub(2 * PIECE));
        self.level(&mut out);
        Some(out)
    }

    /// Makes everybody about as loud.
    fn level(&mut self, piece: &mut [f32]) {
        let now = strength(piece);
        if now > 0.01 {
            self.loud += (now - self.loud) * 0.03;
        }
        let to = (LOUD / self.loud).clamp(0.5, 4.0);
        let from = self.gain;
        self.gain += (to - from) * 0.1;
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
}

/// Opens the loudspeaker, or if that is wanted both.
pub type Open = Box<dyn FnMut(bool) -> anyhow::Result<Device> + Send>;

/// Those of this computer.
pub fn device(mic: bool) -> anyhow::Result<Device> {
    if mic {
        let (voice, mic, speaker) = Voice::open(VoiceSpec::new(RATE, 1))?;
        voice.start();
        return Ok(Device::Both(voice, mic, speaker));
    }
    let spec = AudioOutputSpec::new(SampleFormat::F32, RATE, 1)
        .buffer_duration(Duration::from_millis(200))
        .target_latency(Duration::from_millis(20));
    let out = AudioOutput::open(spec)?;
    out.play();
    Ok(Device::Plays(out))
}

impl Device {
    /// How many samples are not played yet.
    fn waits(&self) -> usize {
        match self {
            Self::Plays(o) => o.position().queued_frames() as usize,
            Self::Both(_, _, s) => s.queued_frames(),
        }
    }

    fn play(&mut self, piece: &[f32]) {
        // If there is no room it is too late for this piece anyway.
        match self {
            Self::Plays(o) => drop(o.push_f32(piece)),
            Self::Both(_, _, s) => drop(s.push(piece)),
        }
    }

    fn trouble(&self) -> Option<String> {
        match self {
            Self::Both(v, ..) => match v.state() {
                rune::VoiceState::Failed(e) => Some(e),
                _ => None,
            },
            Self::Plays(_) => None,
        }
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
            device: None,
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
    device: Option<Device>,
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
        if on && self.encoder.is_none() {
            match opus::Encoder::new() {
                Ok(e) => self.encoder = Some(e),
                Err(e) => return self.fail(&format!("{e:#}")),
            }
        }
        if let Some(Device::Both(voice, mic, _)) = &mut self.device {
            voice.set_muted(!on);
            mic.clear();
            return;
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
        let needed = match &self.device {
            Some(Device::Both(..)) => self.on || self.off_since.elapsed() < LET_GO,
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
        let Some(Device::Both(_, mic, _)) = &mut self.device else {
            return;
        };
        while mic.available_frames() >= PIECE {
            let mut piece = [0.0; PIECE];
            mic.read(&mut piece);
            if !self.on {
                continue;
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
        while device.waits() < AHEAD {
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
