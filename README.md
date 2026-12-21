# stroke-bench

Skia (Ganesh/Metal) against `vello_gpu` on freehand strokes, after the spec
"Stroke rendering benchmark: Skia vs vello_gpu" (2026-12-21).

```sh
./measure.sh                                   # everything, about 45 minutes on an M1 Max
cargo build --release
./target/release/stroke-bench run --help       # single dimensions
./target/release/stroke-bench check            # do all backends draw the same picture?
./target/release/stroke-bench report results/<run>
```

Backends: `skia` (sample count 1, as in the spec and InfiniPaint's default), `skia-msaa4`
(4x MSAA target), `vello`, `null` (harness overhead).

## Fixed before the first full run

The spec's decision rows overlap. They are evaluated in this order: both above 16.7 ms; Vello at
most 8.3 ms or ratio at most 1.2; ratio at most 2 and Vello at most 16.7 ms; everything else.

## Differences from the spec

- `skia-msaa4` is an extra backend. With sample count 1, Ganesh spends most of the frame on the CPU.
- Slow cells measure fewer frames (`--pass-seconds`, `--min-frames`), spread evenly over the camera
  path. The report lists the count. With 6 to 20 frames the 95th percentile is close to the maximum.
- 100,000 strokes in immediate mode ran once, not three times.
- `gpu_ms` stays empty for both. `wait_ms` is the time `finish()` blocks after submission.
- Peak memory comes from `cold`, where each backend has its own process.
- A view over the check's limits, but with at most 0.01 % of pixels off by more than 128, is
  reported as "anti-aliasing only" instead of failing. A missing or shifted stroke exceeds that.
- Not built: `fill` geometry, dataset XL, Skia Graphite (no prebuilt binary), Windows and Linux.

## vello_gpu 0.5.0 draws wrong pixels above 64 MiB of masks

`render.wesl` interpolates the mask column index as `f32`. From 2^24 columns (64 MiB of masks per
scene) neighbouring pixels read the same mask column and strokes turn blocky, without an error. The
crate itself only rejects a scene above 256 MiB. The adapter splits a frame into scenes of at most
32 MiB. That costs nothing measurable: 16, 32 and 60 MiB limits are within about 1 % of each other.

Reproduce: `VELLO_MASK_MIB=128 ./target/release/stroke-bench check --strokes 30000`
