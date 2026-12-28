//! When everything happens, in seconds. The music and the pictures both follow this, so they are
//! always together.

pub const BEAT: f64 = 0.5;
pub const BAR: f64 = 4.0 * BEAT;
pub const STEP: f64 = BEAT / 4.0;
pub const BARS: usize = 29;
pub const END: f64 = BARS as f64 * BAR;

pub const fn bar(n: f64) -> f64 {
    n * BAR
}

/// Where the scenes begin. Up to `ALONE` they are cut on the beat, from there on it is one single shot.
pub const DOT: f64 = bar(0.0);
pub const LOGO: f64 = bar(3.0);
pub const SHAPES: f64 = bar(5.0);
pub const ZOOM: f64 = bar(7.0);
pub const ALONE: f64 = bar(10.0);
pub const CALL: f64 = bar(12.0);
pub const WORK: f64 = bar(15.0);
pub const SHARE: f64 = bar(20.0);
pub const ALL: f64 = bar(23.0);
pub const OUTRO: f64 = bar(26.0);

/// The bulb goes on.
pub const LIGHT: f64 = DOT + 8.0 * BEAT;
/// What is asked: "Where?", "When?", "What first?"
pub const ASKED: [f64; 3] = [ALONE + BEAT, ALONE + 2.0 * BEAT, ALONE + 3.0 * BEAT];

/// "Denk it!" is there, and is pressed. Then somebody asks what one plans.
pub const PRESS: f64 = CALL + 2.0 * BEAT;
pub const PLANNING: (f64, f64) = (PRESS + 0.95, 0.75);
/// The answer, a letter on every half step, and when it is sent.
pub const SAID: &str = "A week in Lisbon ☀️";
pub const TYPED: f64 = CALL + 6.0 * BEAT;
pub const KEY: f64 = STEP / 2.0;
pub const SENT: f64 = CALL + 9.0 * BEAT;

/// Three drawings by the person: from, and how long each takes.
pub const DOODLES: [f64; 3] = [WORK + 0.1, WORK + 1.5 * BEAT, WORK + 3.0 * BEAT];
pub const DOODLE: f64 = 0.585;
/// The question, and that the person likes it.
pub const ASK: f64 = WORK + 6.0 * BEAT;
pub const AGREE: f64 = WORK + 9.0 * BEAT;
/// Three ways to deal with it.
pub const WAYS: [f64; 3] = [WORK + 10.0 * BEAT, WORK + 10.75 * BEAT, WORK + 11.5 * BEAT];
pub const WAY: f64 = 0.325;
/// What it shall do, and that it is done.
pub const ORDER: &str = "Sort it by day.";
pub const ORDERED: f64 = WORK + 13.0 * BEAT;
pub const DONE: f64 = WORK + 15.0 * BEAT;
pub const SORT: f64 = WORK + 16.0 * BEAT;

/// Who is there: the person, then two friends. Then all of them talk and draw.
pub const JOIN: [f64; 3] = [SHARE, SHARE + BEAT, SHARE + 2.0 * BEAT];
pub const DEVICES: f64 = SHARE + 4.0 * BEAT;
pub const TALK: f64 = SHARE + 8.0 * BEAT;
/// Who speaks: 0 the person, 1 and 2 the friends. From, and how long.
pub const SPOKEN: [(usize, f64, f64); 5] = [
    (1, TALK, 0.55),
    (2, TALK + 1.25 * BEAT, 0.45),
    (0, TALK + 2.25 * BEAT, 0.4),
    (2, TALK + 2.75 * BEAT, 0.5),
    (1, TALK + 3.0 * BEAT, 0.5),
];

/// The last joke: the icon is pushed, and put right.
pub const PUSHED: f64 = OUTRO + 7.0 * BEAT;
pub const RIGHTED: f64 = OUTRO + 9.0 * BEAT;

/// Bars in which everything plays.
pub const fn is_full(bar: usize) -> bool {
    matches!(bar, 3..=9 | 15..=19 | 23..=25)
}

pub fn kicks() -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..BARS * 4 {
        let (bar, beat, t) = (b / 4, b % 4, b as f64 * BEAT);
        let on = match bar {
            // A heart, before there is any music.
            0 => beat == 0,
            1 => beat == 0 || beat == 2,
            2 => beat < 3,
            // Alone, there is only the heart.
            10..=11 => beat == 0,
            12..=13 => beat == 0 || beat == 2,
            14 => beat < 2,
            // Among friends it is calm, until it goes on.
            20 => beat == 0,
            21 => beat == 0 || beat == 2,
            22 => beat < 3,
            26 => beat == 0,
            _ => is_full(bar),
        };
        if on {
            out.push(t);
        }
        // A push into the next bar.
        if on && beat == 3 && matches!(bar, 4 | 6 | 8 | 9 | 16 | 18 | 24 | 25) {
            out.push(t + 3.0 * STEP);
        }
    }
    out
}

pub fn snares() -> Vec<f64> {
    (0..BARS * 4)
        .filter(|b| b % 2 == 1 && is_full(b / 4))
        .map(|b| b as f64 * BEAT)
        // Everything falls into its place.
        .chain([PRESS, SORT])
        .collect()
}

/// Faster and faster before a drop: beats, halves, quarters, eighths of a beat.
pub fn rolls() -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for (from, beats, all) in [
        (LOGO - 4.0 * BEAT, 4, 1.0),
        (WORK - 4.0 * BEAT, 4, 1.0),
        (ALL - 4.0 * BEAT, 4, 0.55),
    ] {
        // Silence just before.
        for b in 0..beats - 1 {
            let n = [2, 4, 8][b as usize];
            for k in 0..n {
                let t = from + (f64::from(b) + f64::from(k) / f64::from(n)) * BEAT;
                let loud = 0.25 + 0.75 * (t - from) / (f64::from(beats) * BEAT);
                out.push((t, loud * all));
            }
        }
    }
    out
}

/// Something appears or snaps: when, how high (in half tones above A4) and from where, -1 to 1.
pub fn pops() -> Vec<(f64, f64, f64)> {
    let mut out = vec![(DOT + BEAT, -12.0, 0.0), (LIGHT, 12.0, 0.0)];
    // The street, the sun, the tram, and that all of it gets neat.
    for i in 0..3 {
        let at = SHAPES + BAR / 2.0 + f64::from(i) * STEP;
        out.push((
            at,
            [4.0, 7.0, 12.0][i as usize],
            [-0.4, 0.5, 0.0][i as usize],
        ));
    }
    out.push((SHAPES + BAR, 0.0, 0.3));
    out.push((SHAPES + BAR + BEAT, -5.0, -0.4));
    for (i, t) in ASKED.into_iter().enumerate() {
        out.push((t, [-8.0, -5.0, -10.0][i], [-0.7, 0.7, -0.1][i]));
    }
    out.extend([
        (CALL, -3.0, 0.0),
        (PRESS, 9.0, 0.0),
        (PRESS + STEP, 16.0, 0.1),
    ]);
    for (i, t) in DOODLES.into_iter().enumerate() {
        out.push((t, [0.0, 4.0, 7.0][i], i as f64 * 0.5 - 0.5));
    }
    out.extend([(AGREE, 7.0, 0.5), (AGREE + STEP, 12.0, 0.5)]);
    for (i, t) in WAYS.into_iter().enumerate() {
        out.push((t, [9.0, 12.0, 16.0][i], i as f64 * 0.5 - 0.5));
    }
    // One after the other, from Monday to Saturday.
    for i in 0..6 {
        let n = [0.0, 4.0, 7.0, 9.0, 12.0, 16.0][i];
        out.push((SORT + i as f64 * STEP / 2.0, n, i as f64 * 0.3 - 0.75));
    }
    out
}

/// Letters that are typed.
pub fn keys() -> Vec<f64> {
    let typed = |words: &str, from: f64, sent: f64| {
        let n = words.chars().filter(|c| *c != '\u{fe0f}').count();
        (0..n)
            .map(move |i| from + i as f64 * KEY)
            .chain([sent])
            .collect::<Vec<_>>()
    };
    let mut out = typed(SAID, TYPED, SENT);
    out.extend(typed(ORDER, ORDERED, DONE));
    out
}

/// Whoever thinks along and the two friends are each one note of a chord, and have their own side.
pub const NOTES: [f64; 3] = [12.0, 4.0, 7.0];
pub const SIDES: [f64; 3] = [0.1, -0.6, 0.6];

/// When one of them is heard: who, when, how loud, and how many half tones it is off.
pub fn voices() -> Vec<(usize, f64, f64, f64)> {
    let mut out = vec![
        (0, PRESS + 0.02, 1.0, 0.0),
        // It has an idea.
        (0, SENT + 0.16, 0.8, 0.0),
        (0, ASK, 1.0, -5.0),
        (0, ASK + STEP, 0.8, 0.0),
        (1, JOIN[1], 1.0, 0.0),
        (2, JOIN[2], 1.0, 0.0),
    ];
    // Everything is in its place.
    out.extend((0..3).map(|i| (i, SORT, 0.9, 0.0)));
    // One note is missing until the icon is straight again.
    out.extend([(1, PUSHED + 0.02, 0.7, 0.0), (2, PUSHED + 0.02, 0.7, 0.0)]);
    out.extend([(0, RIGHTED + 0.04, 1.6, 0.0)]);
    out
}

/// Air that moves: from, to, loudness.
pub fn whooshes() -> Vec<(f64, f64, f64)> {
    let mut out = vec![
        (LOGO - 0.6, LOGO + 0.1, 0.9),
        (SHAPES - 0.3, SHAPES + 0.2, 0.6),
        (PRESS - 0.1, PRESS + 0.7, 0.9),
        (SENT, SENT + 1.1, 0.7),
        (WORK - 0.1, WORK + 0.6, 0.9),
        (DONE, DONE + 0.6, 0.6),
        (SORT - 0.2, SORT + 0.5, 1.0),
        (JOIN[0], JOIN[0] + 0.6, 0.5),
        (JOIN[1] - 0.2, JOIN[1] + 0.3, 0.6),
        (JOIN[2] - 0.2, JOIN[2] + 0.3, 0.6),
        (ALL, ALL + 2.4, 0.8),
        (ALL + 3.4, ALL + 4.8, 0.9),
        (OUTRO - 0.6, OUTRO + 0.1, 0.8),
        (PUSHED - 0.2, PUSHED + 0.25, 0.4),
        (RIGHTED - 0.2, RIGHTED + 0.2, 0.4),
    ];
    // One for every world that is passed.
    out.extend((0..6).map(|i| {
        let t = ZOOM + f64::from(i) * 2.0 * BEAT + 0.45;
        (t, t + 0.6, 0.4)
    }));
    out
}

/// A pen on paper: from, to.
pub fn scribbles() -> Vec<(f64, f64)> {
    let mut out = vec![
        (DOT + 1.0, LIGHT),
        (LIGHT + 0.1, LIGHT + 0.85),
        (SHAPES + 0.05, SHAPES + BAR / 2.0),
        (ALONE + 4.0 * BEAT, ALONE + 4.0 * BEAT + 1.1),
        (PLANNING.0, PLANNING.0 + PLANNING.1),
        (ASK, ASK + 0.9),
        (TALK, TALK + 1.6),
        (OUTRO + 0.9, OUTRO + 2.5),
    ];
    out.extend(DOODLES.map(|t| (t, t + DOODLE)));
    out.extend(WAYS.map(|t| (t, t + WAY)));
    out
}
