# The film

`denkink-promo.mp4`, 69 seconds. Every picture and every sound is made by the code in here: no clips, no
samples, no other fonts.

    cargo run --release            # target/denkink-promo.mp4 in full quality, about 2.5 minutes
    ./compact.sh                   # denkink-promo.mp4, small enough for the repository

It needs macOS (the system draws the emojis) and ffmpeg.

| File | What it does |
|---|---|
| `src/score.rs` | When everything happens. The music and the pictures both follow it |
| `src/music.rs` | A small synthesizer: drums, bass, chords, a tune, and the sounds of what is seen |
| `src/film.rs` | The twelve scenes |
| `src/draw.rs` | Lines, letters and ways to move them |
| `src/gpu.rs` | Up to 28 exposures for each picture, so what moves is blurred like in a camera |
| `ui/` | The search window, photographed in the app |

The letters, the neat shapes, the bending and the arrows come from the same code as in the app
(`font.rs`, `shapes.rs`, `pull.rs`). The scenes are staged: they show what the app does, but they are not
recordings of it, except for the search window.

For looking at details: `cargo run --release -- still 18.3 57.4` and `-- sheet 16 28 35`. `check.sh` has
the numbers of the music.
