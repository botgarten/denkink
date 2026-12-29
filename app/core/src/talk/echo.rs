//! Takes out of the microphone what comes from the loudspeaker. macOS and phones do that themselves.
//!
//! What was played is known, and what the room makes of it on its way to the microphone is learned: how loud each tone
//! arrives, and how much later. That is then taken away from what is heard, and what is left over is made quieter where
//! it is mostly echo. While somebody speaks here, nearly nothing is learned, or their voice would be taken for echo.
//!
//! It is a filter in blocks of frequencies (Soo and Pang, 1990) that always knows how wrong it may be, and learns the
//! more the more that is, compared with what else is heard: Enzner and Vary, "Frequency-domain adaptive Kalman filter for
//! acoustic echo control in hands-free telephones" (2006).

use std::f32::consts::PI;

/// Samples in a block, and frequencies.
pub const BLOCK: usize = 512;
const SPAN: usize = 2 * BLOCK;
const TONES: usize = BLOCK + 1;
/// So many tones are judged together.
const BAND: usize = 16;
const BANDS: usize = TONES.div_ceil(BAND);
/// So many blocks an echo can last: 213 ms.
const LONG: usize = 20;

/// A number with two parts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Two {
    r: f32,
    i: f32,
}

impl Two {
    fn times(self, o: Self) -> Self {
        Self {
            r: self.r * o.r - self.i * o.i,
            i: self.r * o.i + self.i * o.r,
        }
    }

    fn plus(self, o: Self) -> Self {
        Self {
            r: self.r + o.r,
            i: self.i + o.i,
        }
    }

    fn minus(self, o: Self) -> Self {
        Self {
            r: self.r - o.r,
            i: self.i - o.i,
        }
    }

    fn mirrored(self) -> Self {
        Self {
            r: self.r,
            i: -self.i,
        }
    }

    fn by(self, v: f32) -> Self {
        Self {
            r: self.r * v,
            i: self.i * v,
        }
    }

    fn power(self) -> f32 {
        self.r * self.r + self.i * self.i
    }
}

type Tones = [Two; TONES];
type Powers = [f32; TONES];

/// Between samples and tones, `SPAN` samples at once.
struct Turn {
    /// A circle in so many steps as half a span has.
    circle: Vec<Two>,
    /// The first half of a circle with twice as many.
    fine: Vec<Two>,
    room: Vec<Two>,
}

impl Turn {
    fn new() -> Self {
        let at = |k: usize, n: usize| {
            let (i, r) = (-2.0 * PI * k as f32 / n as f32).sin_cos();
            Two { r, i }
        };
        Self {
            circle: (0..BLOCK / 2).map(|k| at(k, BLOCK)).collect(),
            fine: (0..=BLOCK).map(|k| at(k, SPAN)).collect(),
            room: vec![Two::default(); BLOCK],
        }
    }

    /// `room` becomes its own tones.
    fn turn(&mut self) {
        let a = &mut self.room;
        let bits = BLOCK.trailing_zeros();
        for i in 0..BLOCK {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                a.swap(i, j);
            }
        }
        let mut half = 1;
        while half < BLOCK {
            let step = BLOCK / (2 * half);
            for part in a.chunks_exact_mut(2 * half) {
                let (low, high) = part.split_at_mut(half);
                for ((l, h), w) in low
                    .iter_mut()
                    .zip(high)
                    .zip(self.circle.iter().step_by(step))
                {
                    let (x, y) = (*l, h.times(*w));
                    (*l, *h) = (x.plus(y), x.minus(y));
                }
            }
            half *= 2;
        }
    }

    /// Two samples are one number with two parts, so half as much has to be computed.
    fn tones(&mut self, of: &[f32; SPAN]) -> Tones {
        for (to, p) in self.room.iter_mut().zip(of.as_chunks::<2>().0) {
            *to = Two { r: p[0], i: p[1] };
        }
        self.turn();
        std::array::from_fn(|k| {
            let (a, b) = (
                self.room[k % BLOCK],
                self.room[(BLOCK - k) % BLOCK].mirrored(),
            );
            let (even, odd) = (a.plus(b).by(0.5), a.minus(b).by(0.5));
            // Times -i.
            even.plus(
                Two {
                    r: odd.i,
                    i: -odd.r,
                }
                .times(self.fine[k]),
            )
        })
    }

    fn samples(&mut self, of: &Tones) -> [f32; SPAN] {
        for k in 0..BLOCK {
            let (a, b) = (of[k], of[BLOCK - k].mirrored());
            let (even, odd) = (
                a.plus(b).by(0.5),
                a.minus(b).by(0.5).times(self.fine[k].mirrored()),
            );
            // Backwards is the same as forwards with the second part mirrored, before and after.
            self.room[k] = even
                .plus(Two {
                    r: -odd.i,
                    i: odd.r,
                })
                .mirrored();
        }
        self.turn();
        let mut out = [0.0; SPAN];
        for (p, v) in out.as_chunks_mut::<2>().0.iter_mut().zip(&self.room) {
            *p = [v.r / BLOCK as f32, -v.i / BLOCK as f32];
        }
        out
    }
}

pub struct Echo {
    turn: Turn,
    /// What was played, the latest first, and its last samples.
    played: Vec<Tones>,
    first: usize,
    before: [f32; BLOCK],
    /// What the room does with it.
    room: Vec<Tones>,
    /// Which part of that is cut to its length next.
    cut: usize,
    /// How far off that may be.
    doubt: Vec<Powers>,
    /// How loud everything else is that is heard.
    other: Powers,
    /// How loud each tone was played lately, and how much of all that comes back.
    loud: Powers,
    comes: f32,
    /// How loud it was with and without the echo that was expected, while something was played. If it does not get
    /// quieter, there is none, and then what was heard is right as it is.
    judged: [[f32; 2]; BANDS],
    /// For the second step: half of what was left before and of the echo, and half of what comes out.
    window: [f32; SPAN],
    kept: [[f32; BLOCK]; 2],
    out: [f32; BLOCK],
    gain: Powers,
    rest: Powers,
}

impl Echo {
    pub fn new() -> Self {
        let none = [Two::default(); TONES];
        Self {
            turn: Turn::new(),
            played: vec![none; LONG],
            first: 0,
            before: [0.0; BLOCK],
            room: vec![none; LONG],
            cut: 0,
            doubt: vec![[1.0; TONES]; LONG],
            other: [0.0; TONES],
            loud: [0.0; TONES],
            comes: 0.0,
            window: std::array::from_fn(|i| (PI * (i as f32 + 0.5) / SPAN as f32).sin()),
            judged: [[0.0; 2]; BANDS],
            kept: [[0.0; BLOCK]; 2],
            out: [0.0; BLOCK],
            gain: [1.0; TONES],
            rest: [0.0; TONES],
        }
    }

    /// What was played is not at the same place any more. The room stays the same, but it has to be learned anew.
    pub fn forget(&mut self) {
        let turn = std::mem::replace(&mut self.turn, Turn::new());
        *self = Self {
            turn,
            ..Self::new()
        };
    }

    /// `heard` by the microphone while `played` came out of the loudspeaker, or a little later. What comes back is one
    /// block older.
    pub fn take(&mut self, heard: &[f32; BLOCK], played: &[f32; BLOCK]) -> [f32; BLOCK] {
        let mut span = [0.0; SPAN];
        span[..BLOCK].copy_from_slice(&self.before);
        span[BLOCK..].copy_from_slice(played);
        self.before = *played;
        self.first = (self.first + LONG - 1) % LONG;
        self.played[self.first] = self.turn.tones(&span);
        // What the echo should be.
        let mut guess = [Two::default(); TONES];
        for (i, room) in self.room.iter().enumerate() {
            let played = &self.played[(self.first + i) % LONG];
            for ((g, p), r) in guess.iter_mut().zip(played).zip(room) {
                g.r += p.r * r.r - p.i * r.i;
                g.i += p.r * r.i + p.i * r.r;
            }
        }
        let echo = self.turn.samples(&guess);
        let left: [f32; BLOCK] = std::array::from_fn(|i| heard[i] - echo[BLOCK + i]);
        let energy = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
        let (was, is) = (energy(heard), energy(&left));
        // It has got worse by far: something is different now. Nobody may hear that.
        if is > 4.0 * was + 1e-3 {
            self.forget();
            self.before = *played;
            return self.soften(heard, &[0.0; BLOCK], &[0.0; TONES]);
        }
        let tones_of = |turn: &mut Turn, s: &[f32]| {
            let mut span = [0.0; SPAN];
            span[BLOCK..].copy_from_slice(s);
            turn.tones(&span)
        };
        let wrong = tones_of(&mut self.turn, &left);
        let may = self.learn(&wrong);
        // Nobody has to be made quieter where there is no echo at all, however little is known. How loud it is altogether
        // says something about tones that are not known yet.
        let (mut all, mut back) = (1e-6, 0.0);
        for ((l, p), g) in self
            .loud
            .iter_mut()
            .zip(&self.played[self.first])
            .zip(&guess)
        {
            *l = p.power().max(*l * 0.7);
            all += *l;
            back += g.power();
        }
        self.comes += (back / all - self.comes) * (all / 1e3).min(0.05);
        let rest: Powers = std::array::from_fn(|k| {
            may[k].min(0.5 * guess[k].power() + 0.6 * self.comes * self.loud[k])
        });
        let echo = std::array::from_fn(|i| echo[BLOCK + i]);
        let expected = tones_of(&mut self.turn, &echo);
        if energy(played) > 1e-4 {
            let bands = wrong.chunks(BAND).zip(expected.chunks(BAND));
            for (j, (w, e)) in self.judged.iter_mut().zip(bands) {
                let with: f32 = w.iter().zip(e).map(|(w, e)| w.plus(*e).power()).sum();
                let without: f32 = w.iter().map(|t| t.power()).sum();
                j[0] += (with - j[0]) * 0.03;
                j[1] += (without - j[1]) * 0.03;
            }
        }
        self.soften(&left, &echo, &rest)
    }

    /// Says how much echo may be left in what is `wrong`.
    fn learn(&mut self, wrong: &Tones) -> Powers {
        /// How much of a room stays the same from one block to the next.
        const STAYS: f32 = 0.9985;
        const CHANGES: f32 = 1.0 - STAYS * STAYS;
        let mut may = [0.0; TONES];
        for (i, doubt) in self.doubt.iter().enumerate() {
            let played = &self.played[(self.first + i) % LONG];
            for ((m, d), p) in may.iter_mut().zip(doubt).zip(played) {
                *m += d * p.power();
            }
        }
        for (o, w) in self.other.iter_mut().zip(wrong) {
            let now = w.power();
            // A voice is there at once and goes slowly.
            *o += (now - *o) * if now > *o { 0.7 } else { 0.3 };
        }
        // Half of each span is empty, so it counts twice.
        let by: Powers = std::array::from_fn(|k| 1.0 / (may[k] + 2.0 * self.other[k] + 1e-6));
        for (i, (room, doubt)) in self.room.iter_mut().zip(&mut self.doubt).enumerate() {
            let played = &self.played[(self.first + i) % LONG];
            for k in 0..TONES {
                let (p, d) = (played[k], doubt[k]);
                let step = d * by[k];
                room[k] = room[k].plus(p.mirrored().times(wrong[k]).by(step));
                let left = (1.0 - 0.5 * step * p.power()) * d;
                doubt[k] = STAYS * STAYS * left + CHANGES * (room[k].power() + 1e-6);
            }
        }
        // Each part is one block long. Whatever else gets in there is taken out, from two parts at a time.
        for i in [0, self.cut] {
            let mut part = self.turn.samples(&self.room[i]);
            part[BLOCK..].fill(0.0);
            self.room[i] = self.turn.tones(&part);
        }
        self.cut = self.cut % (LONG - 1) + 1;
        may.map(|m| 0.5 * m)
    }

    /// Makes those tones quieter that are mostly echo, of which there is `rest` in `left`.
    fn soften(&mut self, left: &[f32; BLOCK], echo: &[f32; BLOCK], rest: &Powers) -> [f32; BLOCK] {
        const LEAST: f32 = 0.02;
        let [mut tones, expected] = [0, 1].map(|i| {
            let new = [left, echo][i];
            let mut span = [0.0; SPAN];
            span[..BLOCK].copy_from_slice(&self.kept[i]);
            span[BLOCK..].copy_from_slice(new);
            self.kept[i] = *new;
            span.iter_mut().zip(&self.window).for_each(|(s, w)| *s *= w);
            self.turn.tones(&span)
        });
        for k in 0..TONES {
            let [with, without] = self.judged[k / BAND];
            // As soon as it helps a little, it is believed.
            let sure = if with > 0.0 {
                (5.0 * (1.0 - without / with)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            tones[k] = tones[k].plus(expected[k].by(1.0 - sure));
            // An echo ends slowly.
            self.rest[k] = (rest[k] * sure * sure).max(self.rest[k] * 0.6);
        }
        let raw: Powers = std::array::from_fn(|k| {
            let all = tones[k].power() + 1e-9;
            (1.0 - 2.0 * self.rest[k] / all).max(LEAST)
        });
        for k in 0..TONES {
            // Single tones that come and go sound like bells, so those beside it count as well.
            let (a, b) = (k.saturating_sub(2), (k + 3).min(TONES));
            let mean = raw[a..b].iter().sum::<f32>() / (b - a) as f32;
            let to = mean.min(raw[k].max(LEAST) * 4.0);
            self.gain[k] += (to - self.gain[k]) * if to > self.gain[k] { 0.6 } else { 0.8 };
            tones[k] = tones[k].by(self.gain[k]);
        }
        let new = self.turn.samples(&tones);
        let out = std::array::from_fn(|i| self.out[i] + new[i] * self.window[i]);
        self.out = std::array::from_fn(|i| new[BLOCK + i] * self.window[BLOCK + i]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dice(u32);

    impl Dice {
        /// From -1 to 1.
        fn roll(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / (1 << 23) as f32 - 1.0
        }
    }

    /// Something like speech: syllables of a voice with its overtones and some hiss, and pauses.
    fn speech(seed: u32, n: usize, pitch: f32, loud: f32) -> Vec<f32> {
        let mut d = Dice(seed);
        let (mut t, mut low, mut out) = (0.0f32, 0.0, Vec::with_capacity(n));
        let (mut left, mut on, mut hz, mut long) = (0, 0.0, pitch, 1);
        for _ in 0..n {
            if left == 0 {
                long = 4800 + ((d.roll() + 1.0) * 4000.0) as usize;
                left = long;
                on = if d.roll() > -0.5 {
                    0.5 + 0.5 * d.roll().abs()
                } else {
                    0.0
                };
                hz = pitch * (1.0 + 0.3 * d.roll());
            }
            left -= 1;
            t = (t + hz / 48_000.0).fract();
            let voice: f32 = (1..24)
                .map(|k| (t * k as f32 * 2.0 * PI).sin() / (k as f32).powf(0.8))
                .sum();
            low += (d.roll() - low) * 0.4;
            let shape = (PI * left as f32 / long as f32).sin();
            out.push((voice * 0.3 + low * 0.4) * on * shape * loud);
        }
        out
    }

    /// A room: it takes `late` samples, and then there are walls.
    fn room(seed: u32, late: usize, loud: f32) -> Vec<f32> {
        let mut d = Dice(seed);
        let mut all = vec![0.0; late + 6000];
        all[late] = loud;
        for i in 1..6000 {
            if i % 7 == 0 {
                all[late + i] = d.roll() * loud * 0.35 * (-(i as f32) / 1500.0).exp();
            }
        }
        all
    }

    fn through(room: &[f32], s: &[f32]) -> Vec<f32> {
        let walls: Vec<(usize, f32)> = room
            .iter()
            .copied()
            .enumerate()
            .filter(|w| w.1 != 0.0)
            .collect();
        let at = |i: usize| {
            walls
                .iter()
                .filter(|w| w.0 <= i)
                .map(|w| w.1 * s[i - w.0])
                .sum()
        };
        (0..s.len()).map(at).collect()
    }

    fn run(e: &mut Echo, heard: &[f32], played: &[f32]) -> Vec<f32> {
        let all = heard
            .as_chunks::<BLOCK>()
            .0
            .iter()
            .zip(played.as_chunks::<BLOCK>().0);
        all.flat_map(|(h, p)| e.take(h, p)).collect()
    }

    fn db(a: &[f32], b: &[f32]) -> f32 {
        let e = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>().max(1e-12);
        10.0 * (e(a) / e(b)).log10()
    }

    const SECOND: usize = 48_000;

    #[test]
    fn tones_and_samples_are_the_same_thing() {
        let mut t = Turn::new();
        let mut d = Dice(3);
        let s: [f32; SPAN] = std::array::from_fn(|_| d.roll());
        let tones = t.tones(&s);
        for k in [0, 1, 5, 200, BLOCK - 1, BLOCK] {
            let mut is = Two::default();
            for (i, v) in s.iter().enumerate() {
                let (y, x) = (-2.0 * PI * ((k * i) % SPAN) as f32 / SPAN as f32).sin_cos();
                is = is.plus(Two { r: x * v, i: y * v });
            }
            assert!(
                is.minus(tones[k]).power() < 1e-4,
                "{k}: {is:?} {:?}",
                tones[k]
            );
        }
        let back = t.samples(&tones);
        assert!(s.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn the_loudspeaker_is_not_heard() {
        for (seed, late, loud) in [(1, 600, 0.6), (2, 2400, 0.3), (3, 4000, 0.9)] {
            let far = speech(seed, 10 * SECOND, 120.0, 0.2);
            let mut d = Dice(9);
            let echo = through(&room(seed, late, loud), &far);
            let heard: Vec<f32> = echo.iter().map(|v| v + d.roll() * 0.0003).collect();
            let out = run(&mut Echo::new(), &heard, &far);
            let gone = |a: usize, b: usize| {
                db(&heard[a * SECOND..b * SECOND], &out[a * SECOND..b * SECOND])
            };
            println!(
                "{late} late: {:.0} dB after 2 s, {:.0} dB after 6 s",
                gone(2, 4),
                gone(6, 9)
            );
            assert!(gone(2, 4) > 18.0 && gone(6, 9) > 20.0);
        }
    }

    #[test]
    fn whoever_speaks_here_is_heard_all_the_time() {
        let n = 14 * SECOND;
        let (far, near) = (speech(4, n, 120.0, 0.2), speech(5, n, 210.0, 0.12));
        let echo = through(&room(4, 1500, 0.4), &far);
        // From the seventh second on both speak.
        let near: Vec<f32> = near
            .iter()
            .enumerate()
            .map(|(i, v)| if i < 7 * SECOND { 0.0 } else { *v })
            .collect();
        let heard: Vec<f32> = echo.iter().zip(&near).map(|(a, b)| a + b).collect();
        let out = run(&mut Echo::new(), &heard, &far);
        // It comes one block later.
        let (a, b) = (8 * SECOND, 13 * SECOND);
        let (own, out) = (&near[a..b], &out[a + BLOCK..b + BLOCK]);
        let both: f32 = own.iter().zip(out).map(|(a, b)| a * b).sum();
        let alike = both
            / (own.iter().map(|v| v * v).sum::<f32>() * out.iter().map(|v| v * v).sum::<f32>())
                .sqrt();
        println!(
            "alike {alike:.3}, {:.1} dB, before {:.1} dB",
            db(out, own),
            db(&heard[a..b], own)
        );
        assert!(alike > 0.9, "{alike}");
        assert!(db(out, own).abs() < 3.5);
    }

    #[test]
    fn without_an_echo_nothing_changes() {
        // Somebody has headphones on, or nobody else speaks.
        let near = speech(6, 16 * SECOND, 180.0, 0.15);
        for (far, least) in [
            (vec![0.0; near.len()], 60.0),
            (speech(7, near.len(), 110.0, 0.2), 8.0),
        ] {
            let out = run(&mut Echo::new(), &near, &far);
            let off = |a: usize, b: usize| {
                let (a, b) = (a * SECOND, b * SECOND);
                let off: Vec<f32> = near[a..b]
                    .iter()
                    .zip(&out[a + BLOCK..])
                    .map(|(a, b)| a - b)
                    .collect();
                db(&near[a..b], &off)
            };
            println!(
                "{:.1} dB below it after 1 s, {:.1} dB after 10 s",
                off(1, 5),
                off(10, 15)
            );
            // It takes a moment until it is sure that there is no echo.
            assert!(off(10, 15) > least);
        }
    }

    #[test]
    fn another_room_is_learned_again() {
        let far = speech(8, 16 * SECOND, 120.0, 0.2);
        let (one, two) = (
            through(&room(8, 900, 0.5), &far),
            through(&room(9, 1900, 0.7), &far),
        );
        let heard: Vec<f32> = (0..far.len())
            .map(|i| if i < 7 * SECOND { one[i] } else { two[i] })
            .collect();
        let out = run(&mut Echo::new(), &heard, &far);
        let end = 12 * SECOND..15 * SECOND;
        let gone = db(&heard[end.clone()], &out[end]);
        println!("{gone:.0} dB");
        assert!(gone > 18.0, "{gone}");
        // It never gets louder than what was heard.
        for (h, o) in heard.chunks(SECOND / 2).zip(out.chunks(SECOND / 2)) {
            assert!(db(o, h) < 3.0 || db(o, &[0.001; SECOND / 2]) < 0.0);
        }
    }

    #[test]
    #[ignore = "prints how long a second takes"]
    fn it_is_quick() {
        let far = speech(1, 10 * SECOND, 120.0, 0.2);
        let from = std::time::Instant::now();
        run(&mut Echo::new(), &far, &far);
        println!(
            "{:.2} ms for a second",
            from.elapsed().as_secs_f64() * 100.0
        );
    }
}
