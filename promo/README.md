# The film

`denkink-promo.mp4`, 58 seconds. Every picture and every sound is made by the code in here: no clips, no
samples, no other fonts.

    cargo run --release            # target/denkink-promo.mp4 in full quality, about 1.5 minutes
    ./compact.sh                   # denkink-promo.mp4, small enough for the repository

It needs macOS (the system draws the emojis) and ffmpeg.

The picture at the top of the main README and the five loops below it are made here as well, by `./readme.sh`. It also needs
`cwebp` and `img2webp`, which come with `brew install webp`.

| File | What it does |
|---|---|
| `src/score.rs` | When everything happens. The music and the pictures both follow it |
| `src/music.rs` | A small synthesizer: drums, bass, chords, a tune, and the sounds of what is seen |
| `src/film.rs` | The scenes that are cut on the beat, and the end |
| `src/world.rs` | From 0:20 to 0:52 one single shot: "Denk it!", a plan, two friends and 100,000 strokes on one canvas |
| `src/sketch.rs` | The small drawings, and the faces |
| `src/cards.rs` | The cards in the picture at the top of the main README |
| `src/title.rs` | The picture at the top of the main README |
| `src/draw.rs` | Lines, letters and ways to move them |
| `src/gpu.rs` | Up to 28 exposures for each picture, so what moves is blurred like in a camera |

One idea goes through all of it: a week in Lisbon. One is alone with it and presses "Denk it!". Somebody asks what one has
forgotten, draws ways to deal with it, and sorts all of it by day. Two friends join, straight from device to device, and all of them talk and
draw at the same time. Blue is only for the person. Whoever thinks along and the friends have a color and a note of their own. In the last joke
one note of the chord is missing until the icon is straight again.

The letters, the neat shapes and the emoji come from the same code as in the app (`font.rs`, `shapes.rs`,
`photo.rs`). The scenes are staged: they show what the app does, but they are not recordings of it. What "Denk it!" does here in
a beat takes seconds, and it needs Claude Code or opencode. The friends and their voices are made up, and drawn.

For looking at details: `cargo run --release -- still 28.4 40.3` and `-- sheet 20 38 35`. `check.sh` has
the numbers of the music. `-- jumps` follows every light
and drawing through the single shot, so that nothing is suddenly somewhere else.

## The Christmas demo

`denkink-christmas.mp4`, 67 seconds, is a film of the app itself: the real canvas, used through the same tools and inputs that agents and a person use. What the
agents say is scripted, and waiting is cut out. Names, pointers and seats are painted over it as the app shows them. The
plot is in `../app/src/demo/plot.rs`, the music in `src/carol.rs`, the photos in `food/`.

```bash
mkdir -p target/demo
(cd ../app && DEMO_OUT=$PWD/../promo/target/demo DEMO_FOOD=$PWD/../promo/food cargo test --profile quick demo::demo -- --ignored)
cargo run --release -- carol target/demo/events.txt target/demo/carol.wav
ffmpeg -i target/demo/picture.mp4 -i target/demo/carol.wav -crf 19 -c:a aac -b:a 256k denkink-christmas.mp4
```

With `DEMO_STILLS=12.5,30` it takes only pictures of these seconds.
