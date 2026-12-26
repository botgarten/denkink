# stroke-bench

Skia (Ganesh/Metal) against `vello_gpu` on freehand strokes, after the spec
"Stroke rendering benchmark: Skia vs vello_gpu" (2026-12-21).

```sh
./measure.sh                                   # everything, about an hour on an M1 Max
GPU=skia-msaa4,vello,vello-classic,capsule ./measure.sh   # without the slow `skia`, 20 minutes
cargo build --release
./target/release/stroke-bench run --help       # single dimensions
./target/release/stroke-bench check            # do all backends draw the same picture?
./target/release/stroke-bench report results/<run>
```

Backends: `skia` (sample count 1, as in the spec and InfiniPaint's default), `skia-msaa4`
(4x MSAA target), `vello` (= `vello_gpu`), `vello-classic` (the compute renderer `vello`),
`capsule` (custom, one shaded quad per segment, `crates/backend-capsule`), `null` (harness
overhead).

Results on the M1 Max: `results/20261221T104233Z-*/report.md` (with `skia`) and
`results/20261221T115231Z-*/report.md` (with `vello-classic` and `capsule`). `skia-msaa4` and
`vello` ran in both and show how well the two compare. The report appends `notes.md` from the
results folder, which holds hand-written findings such as platform support.

## Phase 2

Transparent strokes, variable width, level of detail, tile cache, selection and one million strokes,
only for the capsule renderer. Criteria: `PHASE2.md`. Results: `results/phase2-final/report.md`.

```sh
./phase2.sh                                    # everything, about 40 minutes
./target/release/stroke-bench tiles-check --out /tmp/t   # does the tile cache draw the same picture?
```

## Phase 3

Engine fixes, a windowed app, latency, picking up and dropping, and a million strokes on a large sheet.
Criteria: `PHASE3.md`. Results: `results/phase3-final/report.md`.

```sh
./phase3-1.sh                                  # about 5 minutes; phase3-2.sh to phase3-6.sh for the rest
python3 scripts/tsum.py results/phase3-1/tiles     # summary
python3 scripts/causes.py results/phase3-1/tiles   # why frames were long
```

`results/phase3-1` was measured before long runs of segments got their own draw calls again, so its
`lod` numbers are too high.

## Phase 4

Zoom without a limit. Criteria and how it works: `PHASE4.md`. Results: `results/phase4/report.md`.

## Fixed before the first full run

The spec's decision rows overlap. They are evaluated in this order: both above 16.7 ms; Vello at
most 8.3 ms or ratio at most 1.2; ratio at most 2 and Vello at most 16.7 ms; everything else.

## Differences from the spec

- `vello-classic` is not in the spec. `capsule` is its optional custom `wgpu` renderer.
- `skia-msaa4` is an extra backend. With sample count 1, Ganesh spends most of the frame on the CPU.
- Slow cells measure fewer frames (`--pass-seconds`, `--min-frames`), spread evenly over the camera
  path. The report lists the count. With 6 to 20 frames the 95th percentile is close to the maximum.
- 100,000 strokes in immediate mode ran once, not three times.
- `gpu_ms` stays empty for both. `wait_ms` is the time `finish()` blocks after submission.
- Peak memory comes from `cold`, where each backend has its own process.
- A view over the check's limits, but with at most 0.01 % of pixels off by more than 128, is
  reported as "anti-aliasing only" instead of failing. A missing or shifted stroke exceeds that.
- Not built: `fill` geometry, dataset XL (only in phase 2), Skia Graphite (no prebuilt binary), Windows and Linux.

## vello_gpu 0.5.0 draws wrong pixels above 64 MiB of masks

`render.wesl` interpolates the mask column index as `f32`. From 2^24 columns (64 MiB of masks per
scene) neighbouring pixels read the same mask column and strokes turn blocky, without an error. The
crate itself only rejects a scene above 256 MiB. The adapter splits a frame into scenes of at most
32 MiB. That costs nothing measurable: 16, 32 and 60 MiB limits are within about 1 % of each other.

Reproduce: `VELLO_MASK_MIB=128 ./target/release/stroke-bench check --strokes 30000`

## vello 0.12.1 draws wrong pixels above about 4,200 visible strokes

Its dynamic buffers have fixed sizes (2^21 lines, and a round-joined stroke needs about 4 lines
per point). Past that the picture is wrong and `render_to_texture` returns `Ok`.
`vendor/vello_encoding` makes the sizes adjustable; that is its only change. Above 16.7 million
lines (about 33,000 of these strokes) a dispatch exceeds WebGPU's 65,535 workgroups and nothing is
drawn, so the adapter splits the frame into several scenes.

### The app

`app/` holds Denkink (German *denken*, to think, and *ink*), an endless canvas for notes and ideas, built on
[rune](https://github.com/anomalyco/rune). It was called Strokes at first: drawings from then come along, and
their files still end with `.strokes`.

```
app/bundle.sh --install                                    # Denkink.app in ~/Applications, for daily use
cd app && cargo build --release
target/release/denkink --strokes 100000                 # draw, pan with two fingers, pinch to zoom
target/release/denkink --record traces/new.csv          # 20 s from the first press on
target/release/denkink --replay traces/sketching.csv --log out.csv --check
python3 window.py out.csv                                  # frame times and latency
python3 trace.py traces/*.csv                              # what a recording contains
```

Drawings are in `~/Library/Application Support/Denkink`, with a copy for each day on which one changed
in `Backups` (the last 10). Messages of the installed app go to `~/Library/Logs/Denkink.log`.
[PHASE5.md](PHASE5.md) has the plan for the week of real use, [PHASE6.md](PHASE6.md) is about agents at the canvas,
and [PHASE7.md](PHASE7.md) about drawing together with people at other computers, over iroh, and [PHASE9.md](PHASE9.md) about contacts, who come with one tap.

`app/android` is the app for Android phones, on the same core. It runs on one phone so far:
[PHASE8.md](PHASE8.md).

```
sh app/android/build.sh --install                          # needs the NDK, see PHASE8.md, and a phone with USB debugging
```

`./phase3-2.sh` repeats the offscreen measurement (7 minutes), `./phase3-3.sh` the one in the window
(4 minutes, opens windows). `scripts/width.py` compares variable with constant width, and
`scripts/cost.py` fits the planner's cost constants.
