//! Takes noise out of what the microphone hears: fans, keys, the street. The systems do some of that as well. This one
//! knows voices: RNNoise, a small network that was trained with them, computed here on the device.

use super::{PIECE, strength};
use nnnoiseless::DenoiseState;

/// So many samples it takes at once, and so many later they come out.
const PART: usize = DenoiseState::FRAME_SIZE;
/// So much of the noise stays while nobody speaks, and while somebody does. A voice covers noise, and nothing that is
/// computed is as good as the voice itself.
const PAUSE: f32 = 0.1;
const VOICE: f32 = 0.35;
/// Noise that is as quiet as the first one is left alone, and with it the voice. From the second one on it is noise.
const SILENT: f32 = 0.0006;
const NOISY: f32 = 0.003;

pub struct Clean {
    state: Box<DenoiseState<'static>>,
    before: [f32; PART],
    /// How loud it is while nobody speaks.
    noise: f32,
    /// How much of what was heard is in what comes out: all of it is 1.
    left: f32,
}

impl Clean {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            before: [0.0; PART],
            noise: 0.0,
            left: 1.0,
        }
    }

    pub fn clean(&mut self, piece: &mut [f32; PIECE]) {
        /// It counts in whole numbers of 16 bits.
        const WHOLE: f32 = 32768.0;
        for part in piece.as_chunks_mut::<PART>().0 {
            let loud = strength(part);
            let heard = part.map(|v| v * WHOLE);
            let mut out = [0.0; PART];
            // How likely it is that somebody speaks.
            let voice = self.state.process_frame(&mut out, &heard);
            if voice < 0.2 {
                // Breath and quiet letters are louder than the noise, but never for long.
                self.noise += (loud - self.noise) * if loud < self.noise { 0.2 } else { 0.02 };
            }
            let noisy = (self.noise.max(1e-6) / SILENT).ln() / (NOISY / SILENT).ln();
            let most = PAUSE + (VOICE - PAUSE) * voice;
            let to = 1.0 - (1.0 - most) * noisy.clamp(0.0, 1.0);
            // Words begin at once, and end slowly.
            let from = self.left;
            self.left += (to - from) * if to > from { 0.5 } else { 0.1 };
            for (i, v) in part.iter_mut().enumerate() {
                let left = from + (self.left - from) * i as f32 / PART as f32;
                *v = (out[i] + (self.before[i] - out[i]) * left) / WHOLE;
            }
            self.before = heard;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// As of a fan: more of the low tones.
    fn fan(n: usize, loud: f32) -> Vec<f32> {
        let (mut dice, mut low) = (1u32, 0.0);
        let one = |_| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low += (((dice >> 8) as f32 / (1 << 23) as f32 - 1.0) - low) * 0.05;
            low
        };
        let all: Vec<f32> = (0..n).map(one).collect();
        let by = loud / strength(&all);
        all.iter().map(|v| v * by).collect()
    }

    fn run(all: &[f32]) -> Vec<f32> {
        let mut c = Clean::new();
        let mut out = Vec::new();
        for p in all.as_chunks::<PIECE>().0 {
            let mut p = *p;
            c.clean(&mut p);
            out.extend(p);
        }
        out
    }

    #[test]
    fn a_fan_gets_quiet() {
        for loud in [0.005, 0.02, 0.1] {
            let all = fan(6 * 48_000, loud);
            let end = 4 * 48_000;
            let share = strength(&run(&all)[end..]) / strength(&all[end..]);
            assert!(share > 0.05 && share < 0.25, "{loud}: {share}");
        }
    }

    #[test]
    fn where_it_is_quiet_nothing_is_changed() {
        // Somebody speaks for a second and is silent for one, and there is only as much noise as in a quiet room.
        let room = fan(8 * 48_000, 0.0003);
        let voice = |i: usize| {
            let t = i as f32 / 48_000.0;
            let on = if t % 2.0 < 1.0 { 0.1 } else { 0.0 };
            (1..12)
                .map(|k| (t * 140.0 * k as f32 * std::f32::consts::TAU).sin() / k as f32)
                .sum::<f32>()
                * on
        };
        let all: Vec<f32> = room.iter().enumerate().map(|(i, r)| r + voice(i)).collect();
        let out = run(&all);
        let wrong: Vec<f32> = out[PART..]
            .iter()
            .zip(&all)
            .skip(96_000)
            .map(|(o, a)| o - a)
            .collect();
        let share = strength(&wrong) / strength(&all);
        assert!(share < 0.02, "{share}");
    }

    /// With somebody who really speaks. SPEECH_IN and NOISE_IN: samples as f32, 48,000 in a second. Writes what comes
    /// out beside the noise.
    #[test]
    #[ignore = "it needs somebody who speaks"]
    fn noise_goes_and_speech_stays() {
        let read = |key: &str| -> Option<Vec<f32>> {
            let b = std::fs::read(std::env::var(key).ok()?).ok()?;
            let all = b.as_chunks::<4>().0;
            Some(all.iter().map(|c| f32::from_le_bytes(*c)).collect())
        };
        let (Some(speech), Some(noise)) = (read("SPEECH_IN"), read("NOISE_IN")) else {
            return;
        };
        let db = |v: f32| 20.0 * v.max(1e-9).log10();
        let both: Vec<f32> = speech.iter().zip(&noise).map(|(s, n)| s + n).collect();
        // Of the voice, how much is something else: only where somebody speaks.
        let wrong = |out: &[f32], late: usize| {
            let (mut own, mut other) = (0.0f64, 0.0f64);
            for (o, s) in out[late..].chunks(PIECE).zip(speech.chunks(PIECE)) {
                if s.len() < PIECE || strength(s) < 0.02 || o.len() < PIECE {
                    continue;
                }
                own += s.iter().map(|v| f64::from(v * v)).sum::<f64>();
                other += (o.iter().zip(s))
                    .map(|(o, s)| f64::from((o - s) * (o - s)))
                    .sum::<f64>();
            }
            db((own / other.max(1e-12)).sqrt() as f32)
        };
        // How loud the pauses are.
        let pauses = |out: &[f32], late: usize| {
            let all: Vec<f32> = (out[late..].chunks(PIECE).zip(speech.chunks(PIECE)))
                .skip(50)
                .filter(|(o, s)| o.len() == PIECE && strength(s) < 0.0005)
                .map(|(o, _)| strength(o).powi(2))
                .collect();
            db((all.iter().sum::<f32>() / all.len().max(1) as f32).sqrt())
        };
        println!(
            "as it is: pauses {:.0} dB, voice over the rest {:.1} dB",
            pauses(&both, 0),
            wrong(&both, 0)
        );
        let start = Instant::now();
        let out = run(&both);
        let took = start.elapsed().as_secs_f32() * 1000.0 / (both.len() / PIECE) as f32;
        let alone = run(&speech);
        println!(
            "cleaned: pauses {:.0} dB, voice over the rest {:.1} dB; without noise {:.1} dB; {took:.2} ms each",
            pauses(&out, PART),
            wrong(&out, PART),
            wrong(&alone, PART)
        );
        let save = |name: &str, all: &[f32]| {
            let bytes: Vec<u8> = all.iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(
                format!("{}.{name}", std::env::var("NOISE_IN").unwrap()),
                bytes,
            )
            .unwrap();
        };
        save("before", &both);
        save("after", &out);
    }
}
