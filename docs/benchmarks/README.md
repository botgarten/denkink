# Benchmarks

Denkink began as a question: how fast can freehand strokes be drawn, and with what? `stroke-bench` compares Skia
(Ganesh/Metal), `vello_gpu`, the classic `vello` and a renderer of our own, `capsule`, which draws one shaded quad for each
segment. The last one won and became the renderer of the app.

| Report | What it answers |
|---|---|
| [backends.md](backends.md) | Which backend is fastest, with 1,000 to 100,000 strokes |
| [backends-with-skia.md](backends-with-skia.md) | The same with Skia at sample count 1, as in the spec |
| [tiles-and-levels.md](tiles-and-levels.md) | What level of detail, a tile cache and selections bring |
| [window-and-latency.md](window-and-latency.md) | Long frames, dropping, the way from the hand to the screen, a million strokes |
| [deep-zoom.md](deep-zoom.md) | Zoom up to 2^100 |
| [infinipaint.md](infinipaint.md) | Denkink beside another app of its kind |

All of them were measured on December 21 and 22, 2026 on a MacBook Pro M1 Max. They describe the renderer of these days.
How it works today is in [renderer.md](../renderer.md).

## Run them

```sh
cargo build --release
target/release/stroke-bench run --help       # single dimensions
target/release/stroke-bench check            # do all backends draw the same picture?
target/release/stroke-bench tiles-check --out /tmp/t   # does the tile cache draw the same picture?
target/release/stroke-bench report results/<run>
```

| Script | Takes | |
|---|---|---|
| `bench/compare.sh` | an hour, 20 minutes without `skia` | All backends |
| `bench/tiles-and-levels.sh` | 40 minutes | Level of detail, tiles, selection, a million strokes |
| `bench/frames.sh` | 7 minutes | Long frames, variable width, import, time until sharp |
| `bench/window.sh` | 4 minutes, opens windows | The app against the same scenarios offscreen |
| `bench/latency.sh` | 12 minutes, opens windows | From a pointer event to the picture |
| `bench/drop.sh` | a minute | Picking up and dropping |
| `bench/sparse.sh` | 6 minutes | A million strokes on a large sheet |

Results go to `results/`, which is not in the repository. `bench/renderer/` and `bench/window/` have the scripts that
sum them up. `width.py` compares variable with constant width, and `cost.py` fits the costs the planner of tiles uses.

Backends: `skia` (sample count 1, as in the spec and InfiniPaint's default), `skia-msaa4` (4x MSAA target), `vello`
(= `vello_gpu`), `vello-classic` (the compute renderer), `capsule`, and `null` for what the harness itself costs.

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
- Not built: `fill` geometry, dataset XL (only in [tiles-and-levels.md](tiles-and-levels.md)), Skia Graphite (no
  prebuilt binary), Windows and Linux.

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
