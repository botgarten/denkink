//! The microphone and the loudspeaker of Linux and Windows, both at once: they are two devices that know nothing of each
//! other, and what one of them plays is taken out of what the other one hears.

use super::echo::{BLOCK, Echo};
use super::{PIECE, RATE};
use rune::{AudioInputConfig, AudioInputState, AudioInputStream, AudioOutput};
use std::collections::VecDeque;
use std::time::Duration;

/// What is heard now was played so much ago at most. The filter finds out how much exactly, but only up to its length.
const AGO: usize = RATE as usize / 100;
/// If the two clocks are further apart than that, it starts anew. A clock that runs a little faster takes minutes for it.
const APART: usize = RATE as usize / 25;
/// So much of what was played is kept.
const KEPT: usize = 2 * RATE as usize;

pub struct Duplex {
    mic: AudioInputStream,
    out: AudioOutput,
    lines: Lines,
}

/// Which part of what was played belongs to which part of what was heard.
struct Lines {
    echo: Echo,
    /// What was given to the loudspeaker, and how much there was before it.
    given: VecDeque<f32>,
    gone: u64,
    /// So far what was played is taken out already. None: nothing was heard yet.
    at: Option<u64>,
    /// How far the clocks are apart, as a slow mean.
    off: f64,
    heard: VecDeque<f32>,
    clean: VecDeque<f32>,
}

impl Lines {
    fn new() -> Self {
        Self {
            echo: Echo::new(),
            given: VecDeque::new(),
            gone: 0,
            at: None,
            off: 0.0,
            heard: VecDeque::new(),
            clean: VecDeque::new(),
        }
    }

    fn play(&mut self, piece: &[f32]) {
        self.given.extend(piece);
        let much = self.given.len().saturating_sub(KEPT);
        self.given.drain(..much);
        self.gone += much as u64;
    }

    /// `played`: so much of what was given has come out by now, or is about to.
    fn hear(&mut self, new: &[f32], played: u64) {
        self.heard.extend(new);
        // What has just come from the microphone is the latest there is.
        let should = played as f64 - self.heard.len() as f64;
        let should = should - AGO as f64;
        if let Some(at) = self.at {
            self.off += (should - at as f64 - self.off) * 0.02;
        }
        if self.at.is_none() || self.off.abs() > APART as f64 {
            if self.at.is_some() {
                self.echo.forget();
            }
            // Before the beginning nothing was played.
            self.at = Some((should.max(0.0)) as u64);
            self.off = 0.0;
        }
        while self.heard.len() >= BLOCK {
            let from = self.at.expect("it was set");
            let mut was = [0.0; BLOCK];
            for (i, v) in was.iter_mut().enumerate() {
                let k = (from + i as u64).checked_sub(self.gone);
                *v = k
                    .and_then(|k| self.given.get(k as usize))
                    .copied()
                    .unwrap_or(0.0);
            }
            let mut now = [0.0; BLOCK];
            now.iter_mut()
                .zip(self.heard.drain(..BLOCK))
                .for_each(|(n, h)| *n = h);
            self.clean.extend(self.echo.take(&now, &was));
            self.at = Some(from + BLOCK as u64);
        }
        // Nobody has asked for it for long.
        let much = self.clean.len().saturating_sub(RATE as usize / 2);
        self.clean.drain(..much);
    }
}

impl Duplex {
    pub fn open() -> anyhow::Result<Self> {
        let out = super::loudspeaker()?;
        let how = AudioInputConfig::new(RATE, 1).buffer_duration(Duration::from_millis(500));
        let mic = AudioInputStream::open(how).map_err(|e| anyhow::anyhow!("{}", why(&e)))?;
        Ok(Self::of(mic, out))
    }

    pub fn of(mic: AudioInputStream, out: AudioOutput) -> Self {
        Self {
            mic,
            out,
            lines: Lines::new(),
        }
    }

    pub fn waits(&self) -> usize {
        self.out.position().queued_frames() as usize
    }

    pub fn play(&mut self, piece: &[f32]) {
        // If there is no room, it is not played, and nobody hears it.
        if self.out.push_f32(piece).is_ok() {
            self.lines.play(piece);
        }
    }

    pub fn hear(&mut self) -> Option<[f32; PIECE]> {
        let mut new = [0.0; 4 * PIECE];
        loop {
            let n = self.mic.try_read_samples(&mut new);
            if n == 0 {
                break;
            }
            let given = self.lines.gone + self.lines.given.len() as u64;
            let played = given.saturating_sub(self.waits() as u64);
            self.lines.hear(&new[..n], played);
        }
        if self.lines.clean.len() < PIECE {
            return None;
        }
        let mut piece = [0.0; PIECE];
        piece
            .iter_mut()
            .zip(self.lines.clean.drain(..PIECE))
            .for_each(|(p, v)| *p = v);
        Some(piece)
    }

    /// What it has heard until now does not count. The room stays as it was.
    pub fn clear(&mut self) {
        self.lines.clean.clear();
    }

    pub fn trouble(&self) -> Option<String> {
        match self.mic.state() {
            AudioInputState::DeviceLost(e) => Some(format!("the microphone is gone: {e}")),
            _ => None,
        }
    }
}

fn why(e: &rune::AudioInputError) -> String {
    use rune::AudioInputError as Is;
    match e {
        Is::PermissionDenied(_) if cfg!(windows) => {
            "Windows does not allow it: Settings, Privacy & security, Microphone".into()
        }
        Is::DeviceNotFound(_) => "there is no microphone".into(),
        e => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::strength;

    /// Two devices that fetch and give in their own time, with a room in between. What comes out of the loudspeaker is
    /// not in what others hear, also when a clock runs faster and when the sound was away for a moment.
    #[test]
    fn what_is_played_is_found_in_what_is_heard() {
        const LATE: usize = 1900;
        for (fetch, bring, faster) in [(480, 480, 0.0), (1024, 960, 0.0), (480, 1323, 0.00004)] {
            let mut l = Lines::new();
            let mut dice = 5u32;
            let (mut slow, mut on) = (0.0f32, 0.0);
            let mut voice = |i: usize| {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i % 9600 == 0 {
                    on = if dice >> 30 == 0 { 0.0 } else { 0.3 };
                }
                slow += (((dice >> 8) as f32 / (1 << 23) as f32 - 1.0) - slow) * 0.3;
                slow * on
            };
            let (mut given, mut played) = (Vec::<f32>::new(), 0usize);
            let (mut brought, mut out, mut raw) = (0usize, Vec::new(), Vec::new());
            for ms in (0..12_000).step_by(5) {
                let now = ms * 48;
                while played + fetch <= now {
                    played += fetch;
                }
                while given.len() < played + fetch + 2 * PIECE {
                    let piece: Vec<f32> = (0..PIECE).map(|i| voice(given.len() + i)).collect();
                    l.play(&piece);
                    given.extend(piece);
                }
                let there = (now as f64 * (1.0 + faster)) as usize;
                while brought + bring <= there {
                    let at = |i: usize| {
                        let i = i as f64 / (1.0 + faster);
                        let (i, part) = (i as usize, i.fract() as f32);
                        let one = |k: usize| 0.5 * given[k] + 0.2 * given[k.saturating_sub(700)];
                        let two = |k: usize| one(k) * (1.0 - part) + one(k + 1) * part;
                        i.checked_sub(LATE).map_or(0.0, two)
                    };
                    let new: Vec<f32> = (brought..brought + bring).map(at).collect();
                    raw.extend(&new);
                    l.hear(&new, played as u64);
                    brought += bring;
                }
                out.extend(l.clean.drain(..));
            }
            let end = |v: &[f32]| strength(&v[v.len() - 3 * 48_000..]);
            let gone = 20.0 * (end(&raw) / end(&out).max(1e-9)).log10();
            println!("{fetch} {bring} {faster}: {gone:.0} dB");
            assert!(
                gone > if faster == 0.0 { 22.0 } else { 15.0 },
                "{fetch} {bring}: {gone}"
            );
        }
    }

    /// Needs a sound server whose microphone hears what the loudspeaker plays, see `linux/sound.sh`.
    #[test]
    #[ignore = "it needs a loudspeaker and a microphone"]
    fn the_loudspeaker_does_not_come_back() {
        let mut d = Duplex::open().unwrap();
        let mut store = crate::talk::Store::new(std::time::Instant::now());
        let from = std::time::Instant::now();
        let (mut dice, mut slow, mut said) = (7u32, 0.0f32, 0usize);
        let (mut heard, mut raw) = (Vec::new(), Vec::new());
        while from.elapsed() < Duration::from_secs(12) {
            while store.needs(d.waits(), std::time::Instant::now()) {
                let piece: Vec<f32> = (0..PIECE)
                    .map(|_| {
                        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        said += 1;
                        slow += (((dice >> 8) as f32 / (1 << 23) as f32 - 1.0) - slow) * 0.3;
                        if said / 14_400 % 4 == 3 {
                            0.0
                        } else {
                            slow * 0.4
                        }
                    })
                    .collect();
                raw.extend(&piece);
                d.play(&piece);
            }
            while let Some(p) = d.hear() {
                heard.extend(p);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(d.trouble().is_none(), "{:?}", d.trouble());
        let count = heard.len() as f64 / f64::from(RATE);
        assert!(count > 10.0, "only {count} s were heard");
        let end = |v: &[f32]| strength(&v[v.len() - 4 * RATE as usize..]);
        let gone = 20.0 * (end(&raw) / end(&heard).max(1e-9)).log10();
        println!("{count:.1} s heard, the echo is {gone:.0} dB quieter");
        assert!(gone > 20.0, "{gone}");
    }
}
