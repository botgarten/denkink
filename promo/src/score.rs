//! When everything happens, in seconds. The music and the pictures both follow this, so they are
//! always together.

pub const BEAT: f64 = 0.5;
pub const BAR: f64 = 4.0 * BEAT;
pub const STEP: f64 = BEAT / 4.0;
pub const BARS: usize = 28;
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
pub const MESS: f64 = bar(19.0);
pub const ALL: f64 = bar(22.0);
pub const OUTRO: f64 = bar(25.0);

/// The bulb goes on.
pub const LIGHT: f64 = DOT + 8.0 * BEAT;
/// What is asked: "Where?", "When?", "What first?"
pub const ASKED: [f64; 3] = [ALONE + BEAT, ALONE + 2.0 * BEAT, ALONE + 3.0 * BEAT];
/// The three of them turn on their lights.
pub const COME: [f64; 3] = [CALL, CALL + BEAT, CALL + 2.0 * BEAT];
/// What is said to them, a letter on every half step, and when it is sent.
pub const SAID: &str = "@all plan a week in Lisbon ☀️";
pub const TYPED: f64 = CALL + 3.5 * BEAT;
pub const KEY: f64 = STEP / 2.0;
pub const SENT: f64 = CALL + 2.0 * BAR;
/// The cards are put down.
pub const CARDS: [f64; 6] = [
    WORK,
    WORK + BEAT,
    WORK + 2.0 * BEAT,
    WORK + 3.0 * BEAT,
    WORK + 3.5 * BEAT,
    WORK + 4.0 * BEAT,
];
/// The skeptic strikes, and the date changes.
pub const DOUBT: f64 = WORK + 5.0 * BEAT;
pub const TURN: f64 = WORK + 8.0 * BEAT;
/// The way through all cards: from, and when each of the five is reached.
pub const ROUTE: f64 = WORK + 9.0 * BEAT;
pub const REACHED: [f64; 5] = [
    ROUTE,
    ROUTE + BEAT,
    ROUTE + 2.0 * BEAT,
    ROUTE + 3.0 * BEAT,
    ROUTE + 4.0 * BEAT,
];
/// Everything is thrown about, twice, and each time it is put in order at once.
pub const THROWN: [f64; 2] = [MESS + BEAT, MESS + 6.0 * BEAT];
pub const TIDY: [f64; 2] = [MESS + 5.0 * BEAT, MESS + 8.0 * BEAT];
/// The last joke: the icon is pushed, and put right.
pub const PUSHED: f64 = OUTRO + 7.0 * BEAT;
pub const RIGHTED: f64 = OUTRO + 9.0 * BEAT;

pub fn kicks() -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..BARS * 4 {
        let (bar, beat, t) = (b / 4, b % 4, b as f64 * BEAT);
        let on = match bar {
            // A heart, before there is any music.
            0 => beat == 0,
            1 => beat == 0 || beat == 2,
            2 => beat < 3,
            3..=9 => true,
            // Alone, there is only the heart.
            10..=11 => beat == 0,
            12..=13 => beat == 0 || beat == 2,
            14 => beat < 2,
            15..=18 => true,
            // Nothing holds together any more, until somebody puts it in order.
            19 => beat < 2,
            20 => beat == 1 || beat == 2,
            21 => beat == 0 || beat == 2,
            22..=24 => true,
            25 => beat == 0,
            _ => false,
        };
        if on {
            out.push(t);
        }
        // A push into the next bar.
        if on && beat == 3 && matches!(bar, 4 | 6 | 8 | 9 | 16 | 18 | 23 | 24) {
            out.push(t + 3.0 * STEP);
        }
    }
    out
}

pub fn snares() -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..BARS * 4 {
        let (bar, beat, t) = (b / 4, b % 4, b as f64 * BEAT);
        if beat % 2 == 1 && matches!(bar, 3..=9 | 15..=18 | 22..=24) {
            out.push(t);
        }
    }
    // Everything falls into its place.
    out.extend(TIDY);
    out
}

/// Faster and faster before a drop: beats, halves, quarters, eighths of a beat.
pub fn rolls() -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for (from, beats) in [(LOGO - 4.0 * BEAT, 4), (WORK - 4.0 * BEAT, 4)] {
        // Silence just before.
        for b in 0..beats - 1 {
            let n = [2, 4, 8][b as usize];
            for k in 0..n {
                let t = from + (f64::from(b) + f64::from(k) / f64::from(n)) * BEAT;
                let loud = 0.25 + 0.75 * (t - from) / (f64::from(beats) * BEAT);
                out.push((t, loud));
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
    for (i, t) in CARDS.into_iter().enumerate() {
        out.push((
            t,
            [0.0, 4.0, 7.0, 9.0, 12.0, 16.0][i],
            i as f64 * 0.3 - 0.75,
        ));
    }
    out.extend([(TURN, 7.0, 0.3), (TURN + STEP, 12.0, 0.3)]);
    for (i, t) in REACHED.into_iter().enumerate() {
        out.push((
            t,
            [0.0, 4.0, 7.0, 11.0, 16.0][i],
            [-0.5, 0.0, 0.4, 0.2, -0.3][i],
        ));
    }
    out
}

/// Letters that are typed.
pub fn keys() -> Vec<f64> {
    (0..SAID.chars().filter(|c| *c != '\u{fe0f}').count())
        .map(|i| TYPED + i as f64 * KEY)
        .chain([SENT])
        .collect()
}

/// Each of the three is one note of a chord, and has its own side.
pub const NOTES: [f64; 3] = [4.0, 7.0, 12.0];
pub const SIDES: [f64; 3] = [-0.6, 0.6, 0.35];

/// When one of them is heard: who, when, how loud, and how many half tones it is off.
pub fn voices() -> Vec<(usize, f64, f64, f64)> {
    let mut out: Vec<_> = (0..3).map(|i| (i, COME[i], 1.0, 0.0)).collect();
    // They have understood.
    out.extend((0..3).map(|i| (i, SENT + 0.16 + 0.05 * i as f64, 0.8, 0.0)));
    // Thrown about, they do not fit together any more. In order, they do.
    for t in THROWN {
        out.extend([
            (0, t + 0.12, 0.5, -1.0),
            (1, t + 0.3, 0.5, 1.0),
            (2, t + 0.45, 0.5, -3.0),
        ]);
    }
    for t in TIDY {
        out.extend((0..3).map(|i| (i, t, 1.0, 0.0)));
    }
    // One note is missing until the icon is straight again.
    out.extend([(0, PUSHED + 0.02, 0.7, 0.0), (1, PUSHED + 0.02, 0.7, 0.0)]);
    out.extend([(2, RIGHTED + 0.04, 1.6, 0.0)]);
    out
}

/// Air that moves: from, to, loudness.
pub fn whooshes() -> Vec<(f64, f64, f64)> {
    let mut out = vec![
        (LOGO - 0.6, LOGO + 0.1, 0.9),
        (SHAPES - 0.3, SHAPES + 0.2, 0.6),
        (SENT, SENT + 1.1, 0.7),
        (WORK - 0.1, WORK + 0.6, 0.9),
        (TURN - 0.15, TURN + 0.25, 0.7),
        (THROWN[0], THROWN[0] + 0.9, 1.0),
        (THROWN[1], THROWN[1] + 0.6, 1.0),
        (TIDY[0] - 0.12, TIDY[0] + 0.3, 0.8),
        (TIDY[1] - 0.12, TIDY[1] + 0.3, 0.8),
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
    out.extend(CARDS.map(|t| (t - 0.15, t + 0.2, 0.35)));
    out
}

/// A pen on paper: from, to.
pub fn scribbles() -> Vec<(f64, f64)> {
    vec![
        (DOT + 1.0, LIGHT),
        (LIGHT + 0.1, LIGHT + 0.85),
        (SHAPES + 0.05, SHAPES + BAR / 2.0),
        (ALONE + 4.0 * BEAT, ALONE + 4.0 * BEAT + 1.1),
        (THROWN[0] + 0.62, THROWN[0] + 1.47),
        (THROWN[1] + 0.32, THROWN[1] + 0.82),
        (OUTRO + 0.9, OUTRO + 2.5),
    ]
}
