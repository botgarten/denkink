# The film

`denkink-promo.mp4`, 56 seconds. Every picture and every sound is made by the code in here: no clips, no
samples, no other fonts.

    cargo run --release            # target/denkink-promo.mp4 in full quality, about 1.5 minutes
    ./compact.sh                   # denkink-promo.mp4, small enough for the repository

It needs macOS (the system draws the emojis) and ffmpeg.

| File | What it does |
|---|---|
| `src/score.rs` | When everything happens. The music and the pictures both follow it |
| `src/music.rs` | A small synthesizer: drums, bass, chords, a tune, and the sounds of what is seen |
| `src/film.rs` | The scenes that are cut on the beat, and the end |
| `src/world.rs` | From 0:20 to 0:50 one single shot: four lights, six cards and 100,000 strokes on one canvas |
| `src/draw.rs` | Lines, letters and ways to move them |
| `src/gpu.rs` | Up to 28 exposures for each picture, so what moves is blurred like in a camera |

One idea goes through all of it: a week in Lisbon. It has questions, the agents answer them, and the person
makes a mess of that. Blue is only for the person, and each agent has a color and a note of its own. In the
last joke one note of the chord is missing until the icon is straight again.

The letters, the neat shapes and the emoji come from the same code as in the app (`font.rs`, `shapes.rs`,
`photo.rs`). The scenes are staged: they show what the app does, but they are not recordings of it. Agents
take seconds to minutes for what they do here in a beat, and they need Claude Code. `scout` and `skeptic`
are there from the start, `designer` is a role that one adds.

For looking at details: `cargo run --release -- still 28.4 40.3` and `-- sheet 20 38 35`. `check.sh` has
the numbers of the music. `cargo test` also follows every light
and card through the single shot, so that nothing jumps.
