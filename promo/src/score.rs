//! When everything happens, in seconds. The music and the pictures both follow this, so they are
//! always together.

pub const BEAT: f64 = 0.5;
pub const BAR: f64 = 4.0 * BEAT;
pub const STEP: f64 = BEAT / 4.0;
pub const END: f64 = 34.5 * BAR;

pub const fn bar(n: f64) -> f64 {
    n * BAR
}

/// Where the scenes begin.
pub const DOT: f64 = bar(0.0);
pub const BUILD: f64 = bar(4.0);
pub const LOGO: f64 = bar(8.0);
pub const ZOOM: f64 = bar(10.0);
pub const SHAPES: f64 = bar(14.0);
pub const HAND: f64 = bar(17.0);
pub const LINKS: f64 = bar(20.0);
pub const LAYERS: f64 = bar(22.0);
pub const SEARCH: f64 = bar(24.0);
pub const GATHER: f64 = bar(26.0);
pub const SWARM: f64 = bar(28.0);
pub const OUTRO: f64 = bar(32.0);

pub fn kicks() -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..136 {
        let (bar, beat, t) = (b / 4, b % 4, f64::from(b) * BEAT);
        let on = match bar {
            // A heart, before there is any music.
            0..=1 => beat == 0,
            2..=3 => beat == 0 || beat == 2,
            4..=6 => true,
            7 => beat < 2,
            8..=19 => true,
            20..=21 => beat == 0,
            22..=23 => beat == 0 || beat == 2,
            24..=26 => true,
            27 => beat < 2,
            28..=31 => true,
            32 => beat == 0,
            _ => false,
        };
        if on {
            out.push(t);
        }
        // A push into the next bar.
        if on && beat == 3 && matches!(bar, 9 | 11 | 13 | 16 | 19 | 29 | 31) {
            out.push(t + 3.0 * STEP);
        }
    }
    out
}

pub fn snares() -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..136 {
        let (bar, beat, t) = (b / 4, b % 4, f64::from(b) * BEAT);
        if beat % 2 == 1 && matches!(bar, 8..=21 | 24..=25 | 28..=31) {
            out.push(t);
        }
    }
    out
}

/// Faster and faster before a drop: beats, halves, quarters, eighths of a beat.
pub fn rolls() -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for (from, bars) in [(bar(6.0), 2), (bar(26.0), 2)] {
        for b in 0..bars * 4 - 1 {
            let n = match b {
                0..=1 => 1,
                2..=3 => 2,
                4..=5 => 4,
                _ => 8,
            };
            for k in 0..n {
                let t = from + (f64::from(b) + f64::from(k) / f64::from(n)) * BEAT;
                let loud = 0.25 + 0.75 * (t - from) / (f64::from(bars) * BAR);
                out.push((t, loud));
            }
        }
    }
    out
}

/// Something appears or snaps: when, how high (in half tones above A4) and from where, -1 to 1.
pub fn pops() -> Vec<(f64, f64, f64)> {
    let mut out = vec![(DOT + BEAT, -12.0, 0.0)];
    // The little pictures of the build, on the beat, then on halves, then on quarters.
    let scale = [
        -12.0, -7.0, -5.0, -3.0, 0.0, 4.0, 7.0, 9.0, 12.0, 16.0, 19.0, 21.0,
    ];
    for (i, t) in icons().into_iter().enumerate() {
        out.push((t, scale[i % 12], ((i * 7 % 11) as f64 / 5.0 - 1.0) * 0.7));
    }
    // Shapes snap and change.
    for (i, t) in snaps().into_iter().enumerate() {
        out.push((t, [4.0, 7.0, 12.0][i % 3], [-0.6, 0.0, 0.6][i % 3]));
    }
    for i in 0..5 {
        out.push((
            LINKS + f64::from(i) * BEAT,
            f64::from(i) * 3.0 - 5.0,
            f64::from(i) * 0.3 - 0.6,
        ));
    }
    for i in 0..4 {
        out.push((
            LAYERS + f64::from(i) * BEAT / 2.0,
            12.0 - f64::from(i) * 4.0,
            0.0,
        ));
    }
    out
}

pub fn icons() -> Vec<f64> {
    let mut out: Vec<f64> = (0..4).map(|i| BUILD + f64::from(i) * 2.0 * BEAT).collect();
    out.extend((0..8).map(|i| BUILD + 2.0 * BAR + f64::from(i) * BEAT / 2.0));
    out.extend((0..12).map(|i| BUILD + 3.0 * BAR + f64::from(i) * BEAT / 4.0));
    out
}

/// Three rough shapes become neat.
pub fn snaps() -> Vec<f64> {
    (0..3).map(|i| SHAPES + BAR + f64::from(i) * BEAT).collect()
}

/// Letters typed into the search.
pub fn keys() -> Vec<f64> {
    (0..5)
        .map(|i| SEARCH + BEAT + f64::from(i) * STEP)
        .collect()
}

/// Air that moves: from, to, loudness.
pub fn whooshes() -> Vec<(f64, f64, f64)> {
    let mut out = vec![
        (LOGO - 0.6, LOGO + 0.1, 0.9),
        (ZOOM - 0.5, ZOOM + 0.4, 0.8),
        (SHAPES - 0.6, SHAPES + 0.2, 0.8),
        (HAND - 0.4, HAND + 0.2, 0.6),
        (LINKS - 0.4, LINKS + 0.3, 0.6),
        (LAYERS - 0.5, LAYERS + 0.4, 0.7),
        (SEARCH - 0.4, SEARCH + 0.2, 0.6),
        (OUTRO - 0.8, OUTRO + 0.1, 0.9),
    ];
    // One for every world that is passed.
    out.extend((0..8).map(|i| {
        let t = ZOOM + f64::from(i) * 2.0 * BEAT;
        (t, t + 0.6, 0.35)
    }));
    for i in 0..3 {
        let t = SEARCH + BAR + f64::from(i) * BEAT;
        out.push((t - 0.05, t + 0.4, 0.45));
    }
    out
}

/// A pen on paper: from, to.
pub fn scribbles() -> Vec<(f64, f64)> {
    vec![
        (bar(1.0), bar(3.6)),
        (SHAPES + 0.1, SHAPES + BAR - 0.2),
        (OUTRO + 0.2, OUTRO + 1.6),
    ]
}
