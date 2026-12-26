//! The microphone and the loudspeaker of a phone, see `aaudio/AAudio.h`. The system takes away the echo and steady
//! noise if both are opened for a conversation.

use super::{PIECE, RATE};
use anyhow::ensure;
use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Ref = *mut c_void;
type Fetch = unsafe extern "C" fn(Ref, *mut c_void, *mut c_void, i32) -> i32;
type End = unsafe extern "C" fn(Ref, *mut c_void, i32);

#[link(name = "aaudio")]
unsafe extern "C" {
    fn AAudio_createStreamBuilder(out: *mut Ref) -> i32;
    fn AAudio_convertResultToText(v: i32) -> *const c_char;
    fn AAudioStreamBuilder_delete(b: Ref) -> i32;
    fn AAudioStreamBuilder_setDirection(b: Ref, v: i32);
    fn AAudioStreamBuilder_setSampleRate(b: Ref, v: i32);
    fn AAudioStreamBuilder_setChannelCount(b: Ref, v: i32);
    fn AAudioStreamBuilder_setFormat(b: Ref, v: i32);
    fn AAudioStreamBuilder_setUsage(b: Ref, v: i32);
    fn AAudioStreamBuilder_setContentType(b: Ref, v: i32);
    fn AAudioStreamBuilder_setInputPreset(b: Ref, v: i32);
    fn AAudioStreamBuilder_setSessionId(b: Ref, v: i32);
    fn AAudioStreamBuilder_setPerformanceMode(b: Ref, v: i32);
    fn AAudioStreamBuilder_openStream(b: Ref, out: *mut Ref) -> i32;
    fn AAudioStream_requestStart(s: Ref) -> i32;
    fn AAudioStream_requestStop(s: Ref) -> i32;
    fn AAudioStream_close(s: Ref) -> i32;
    fn AAudioStream_read(s: Ref, to: *mut c_void, frames: i32, ns: i64) -> i32;
    fn AAudioStreamBuilder_setDataCallback(b: Ref, fetch: Fetch, user: *mut c_void);
    fn AAudioStreamBuilder_setErrorCallback(b: Ref, end: End, user: *mut c_void);
    fn AAudioStream_getSessionId(s: Ref) -> i32;
}

unsafe extern "C" {
    fn setpriority(which: i32, who: u32, priority: i32) -> i32;
}

const OUT: i32 = 0;
const IN: i32 = 1;
/// `AAUDIO_FORMAT_PCM_I16`. The way that phones have for conversations takes nothing else. With floating point numbers
/// it would be the one for music, which fetches a tenth of a second at once.
const SHORTS: i32 = 1;
/// `AAUDIO_USAGE_MEDIA` and `AAUDIO_USAGE_VOICE_COMMUNICATION`.
const LISTENS: i32 = 1;
const TALKS: i32 = 2;
const SPEECH: i32 = 1;
/// `AAUDIO_INPUT_PRESET_VOICE_COMMUNICATION`: without echo and noise.
const CLEAN: i32 = 7;
/// A number by which the system can find the microphone again, for what takes the echo away.
const NUMBERED: i32 = 0;
/// `AAUDIO_PERFORMANCE_MODE_LOW_LATENCY`, for whoever only listens. A conversation has a way of its own, on which the
/// phone takes the echo away.
const SOON: i32 = 12;

/// What the system and we both reach. It fetches the sound on a thread of its own.
#[derive(Default)]
struct Both {
    waits: Mutex<VecDeque<i16>>,
    /// Somebody has plugged something in or pulled it out.
    gone: AtomicBool,
    /// How often there was nothing to fetch in the middle of something.
    #[cfg(test)]
    gaps: std::sync::atomic::AtomicU32,
}

unsafe extern "C" fn fetch(_: Ref, user: *mut c_void, to: *mut c_void, frames: i32) -> i32 {
    // SAFETY: `user` lives as long as the stream, and there is room for so many samples.
    let (both, to) = unsafe {
        let to = std::slice::from_raw_parts_mut(to.cast::<i16>(), frames.max(0) as usize);
        (&*user.cast::<Both>(), to)
    };
    let mut waits = both.waits.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(test)]
    if waits.len() < to.len() {
        both.gaps.fetch_add(1, Ordering::Relaxed);
    }
    to.iter_mut()
        .for_each(|v| *v = waits.pop_front().unwrap_or(0));
    0
}

unsafe extern "C" fn end(_: Ref, user: *mut c_void, _: i32) {
    // SAFETY: `user` lives as long as the stream.
    unsafe { &*user.cast::<Both>() }
        .gone
        .store(true, Ordering::Relaxed);
}

/// The second one is kept until the first one is closed.
struct Stream(Ref, Arc<Both>);

// SAFETY: a stream may be used by one thread after another, and nobody else has this one.
unsafe impl Send for Stream {}

impl Stream {
    fn open(way: i32, talks: bool, trouble: &str) -> anyhow::Result<Self> {
        let both = Arc::new(Both::default());
        let user = Arc::as_ptr(&both).cast_mut().cast();
        let mut b = null_mut();
        let mut s = null_mut();
        // SAFETY: the builder is given back, and the stream belongs to this.
        unsafe {
            let done = AAudio_createStreamBuilder(&mut b);
            ensure!(done == 0, "{trouble}: {}", why(done));
            AAudioStreamBuilder_setDirection(b, way);
            AAudioStreamBuilder_setSampleRate(b, RATE as i32);
            AAudioStreamBuilder_setChannelCount(b, 1);
            AAudioStreamBuilder_setFormat(b, SHORTS);
            if way == IN {
                AAudioStreamBuilder_setInputPreset(b, CLEAN);
                AAudioStreamBuilder_setSessionId(b, NUMBERED);
            } else {
                AAudioStreamBuilder_setUsage(b, if talks { TALKS } else { LISTENS });
                AAudioStreamBuilder_setContentType(b, SPEECH);
                AAudioStreamBuilder_setDataCallback(b, fetch, user);
                if !talks {
                    AAudioStreamBuilder_setPerformanceMode(b, SOON);
                }
            }
            AAudioStreamBuilder_setErrorCallback(b, end, user);
            let done = AAudioStreamBuilder_openStream(b, &mut s);
            AAudioStreamBuilder_delete(b);
            ensure!(done == 0 && !s.is_null(), "{trouble}: {}", why(done));
            let s = Self(s, both);
            let done = AAudioStream_requestStart(s.0);
            ensure!(done == 0, "{trouble}: {}", why(done));
            Ok(s)
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: it belongs to whoever has this, and is not used any more.
        unsafe {
            AAudioStream_requestStop(self.0);
            AAudioStream_close(self.0);
        }
    }
}

fn why(v: i32) -> String {
    // SAFETY: it is a constant text for each number.
    let text = unsafe { CStr::from_ptr(AAudio_convertResultToText(v)) };
    text.to_string_lossy().into_owned()
}

pub struct Sound {
    speaker: Stream,
    mic: Option<Stream>,
    heard: Vec<f32>,
}

/// Opens the loudspeaker, or if that is wanted both. It has to be called on the thread that uses it.
pub fn open(mic: bool) -> anyhow::Result<Sound> {
    // As important as sound is: otherwise there are gaps while the app draws.
    // SAFETY: only the priority of this thread. If it is not allowed, it stays as it was.
    unsafe { setpriority(0, 0, -16) };
    let hears = match mic {
        true => Some(Stream::open(IN, true, "the microphone cannot be used")?),
        false => None,
    };
    let speaker = Stream::open(OUT, mic, "the loudspeaker cannot be used")?;
    Ok(Sound {
        speaker,
        mic: hears,
        heard: Vec::new(),
    })
}

impl Sound {
    /// What the system calls the microphone, for what takes away the echo.
    pub fn number(&self) -> Option<i32> {
        let mic = self.mic.as_ref()?;
        // SAFETY: the stream is open.
        Some(unsafe { AAudioStream_getSessionId(mic.0) }).filter(|n| *n > 0)
    }

    pub fn hears(&self) -> bool {
        self.mic.is_some()
    }

    pub fn is_gone(&self) -> bool {
        let gone = |s: &Stream| s.1.gone.load(Ordering::Relaxed);
        gone(&self.speaker) || self.mic.as_ref().is_some_and(gone)
    }

    /// How many samples are not fetched yet.
    pub fn waits(&self) -> usize {
        let waits = &self.speaker.1.waits;
        waits.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn play(&mut self, piece: &[f32]) {
        let waits = &self.speaker.1.waits;
        waits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(piece.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16));
    }

    pub fn hear(&mut self) -> Option<[f32; PIECE]> {
        let mic = self.mic.as_ref()?;
        while self.heard.len() < PIECE {
            let mut some = [0i16; PIECE];
            // SAFETY: there is room for as many samples as it says, and it does not wait.
            let n = unsafe { AAudioStream_read(mic.0, some.as_mut_ptr().cast(), PIECE as i32, 0) };
            if n < 0 {
                mic.1.gone.store(true, Ordering::Relaxed);
            }
            if n <= 0 {
                return None;
            }
            let some = &some[..n as usize];
            self.heard
                .extend(some.iter().map(|v| f32::from(*v) / 32768.0));
        }
        let rest = self.heard.split_off(PIECE);
        std::mem::replace(&mut self.heard, rest).try_into().ok()
    }

    pub fn clear(&mut self) {
        while self.hear().is_some() {}
        self.heard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Store, TICK};
    use super::*;
    use std::time::{Duration, Instant};

    unsafe extern "C" {
        fn AAudioStream_getFramesPerBurst(s: Ref) -> i32;
        fn AAudioStream_getPerformanceMode(s: Ref) -> i32;
    }

    /// Plays silence, as a conversation does it.
    #[test]
    #[ignore = "it needs a loudspeaker"]
    fn the_loudspeaker_does_not_stumble() {
        crate::media::hear_the_system();
        for talks in [false, true] {
            let mut s = Sound {
                speaker: Stream::open(OUT, talks, "no loudspeaker").unwrap(),
                mic: None,
                heard: Vec::new(),
            };
            let (start, mut given, mut rounds) = (Instant::now(), 0, 0);
            let mut store = Store::new(start);
            let gaps = |s: &Sound| s.speaker.1.gaps.load(Ordering::Relaxed);
            let mut first = 0;
            while start.elapsed() < Duration::from_secs(5) {
                let now = Instant::now();
                while store.needs(s.waits(), now) {
                    s.play(&[0.0; PIECE]);
                    given += PIECE;
                }
                rounds += 1;
                // Now and then there is more to do.
                std::thread::sleep(if rounds % 9 == 0 { 3 * TICK } else { TICK });
                // Until it has fetched a few times nobody knows how much that is.
                if start.elapsed() < Duration::from_millis(2500) {
                    first = gaps(&s);
                }
            }
            let late = gaps(&s) - first;
            // SAFETY: the stream is open.
            let (mode, burst) = unsafe {
                let s = s.speaker.0;
                (
                    AAudioStream_getPerformanceMode(s),
                    AAudioStream_getFramesPerBurst(s),
                )
            };
            println!(
                "talks {talks}: mode {mode} burst {burst}, {first} gaps at first, {late} later, given {given}"
            );
            assert!(!s.is_gone() && late == 0 && given > 220_000);
        }
    }
}
