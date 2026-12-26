# Level of detail, tiles and selection

Measured on 2026-12-21, MacBook Pro M1 Max, macOS 27.2, AC power, no thermal warnings. 3 runs: median of the
medians, worst 95th percentile. M, L, XL = 10,000, 100,000, 1,000,000 strokes of 125 points. The
pass criteria were fixed before measuring, see "Criteria". Nothing was relaxed afterwards.

## Result

| # | Measurement | Result | Criterion | |
|---|---|---|---|---|
| 0 | Baseline | two cells differ by more than 5 % (+5.7 %, -12.3 %) | within 5 %, else new baseline | new numbers are the baseline |
| 1 | Transparent: picture | same as Skia at all three views | check passes | **pass** |
| 1 | Transparent: time | 1.07x to 1.34x; static M 1.53x; zoomed-out L 1.64x | at most 1.5x | **miss** in 2 of 6 cells |
| 2 | Variable width | 0.84x to 1.01x; static L 1.16x | at most 1.1x | **miss** in 1 of 6 cells |
| 3 | Zoomed-out L with level of detail | 7.6 ms (40.3 ms without) | at most 8.3 ms | **pass** |
| 3 | Building a level | CPU at most 4.1 ms; whole frame up to 17 ms longer | adds at most 4 ms to any frame | **miss** |
| 3 | Memory of kept levels | 199 MB for 100 MB of control points | at most 2x | **pass** (hard limit) |
| 4 | append | p95 M 2.2 ms, L 2.6 ms | at most 2 ms, same for both | **miss** at 120 Hz |
| 4 | pan | p95 8.0 ms, 3.3 % of frames miss a tile | at most 8.3 ms, under 5 % | **pass** |
| 4 | pan-jump | sharp after 311 ms, worst 335 ms | 200 ms | **miss** |
| 4 | zoom, while moving | p95 7.7 ms | at most 8.3 ms | **pass** |
| 4 | zoom, after stopping | median 165 ms, worst 445 ms, 20 of 60 stops over the limit | 200 ms | **miss** |
| 4 | invalidate | median 80 ms, worst region 133 ms, no frame above 7.5 ms | 100 ms, no frame above 16.7 ms | **miss** in 1 of 3 regions |
| 5 | lasso, 11 % of L | 1.5 ms, p95 1.8 ms | at most 16.7 ms | **pass** |
| 5 | drag, 1,000 strokes | 1.09x static | at most 1.1x | **pass**, just |
| 5 | drag, 10,000 strokes | 1.39x static (6.2 ms) | at most 1.1x | **miss** |
| 5 | drop, 1,000 strokes | 17.2 ms on top; 295 ms in place | at most 16.7 ms | **miss** |
| 5 | drop, 10,000 strokes | 33 ms on top, in one frame; 710 ms in place | 100 ms, no frame above 16.7 ms | **miss** |
| 8 | XL with split buffers | runs, in buffers of at most 64 MiB | runs | **pass**, but far from fluent |
| 6, 7 | Latency, stabilizer, deep zoom | not measured | | see the end |

Tile cache rows are for 512 px tiles.

## What this means for the engine

1. **Level of detail and tile cache do their job.** On L, zoomed-out falls from 40 to
   7.6 ms, and panning at 4x stays below 8.3 ms in 95 % of the frames. With about 20,000 visible
   strokes, panning takes 3.7 ms with the cache and 45.8 ms without.
2. **Keep the cache on at all times.** It won at every stroke count measured, see "Crossover".
3. **Use 512 px tiles.** 256 px needs 769 ms after a jump. 1024 px is 7 % faster there, but slower
   after a deletion (160 against 80 ms) and holds twice the memory.
4. **200 ms until sharp is not reachable with 4 ms of tiles per frame at 120 Hz.** Unpaced, the
   same work takes 98 ms. With pacing the GPU idles between frames and lowers its clock. Options:
   a larger budget while the camera rests, or accepting about 0.3 s with a scaled picture meanwhile.
   A trial with 6 ms gave 150 ms, but with frames of up to 15.5 ms.
5. **Dropping a selection on top is cheap, dropping it in place is not**, because every tile
   below must be drawn again. For 10,000 strokes, the work has to be spread over several frames.
6. **Levels must be kept, not rebuilt.** Rebuilding at each octave stalls a frame for up to 184 ms.

## 1. Transparent strokes

The coverage pass won: draw 1 writes the largest coverage of the stroke into the target's alpha
channel, draw 2 blends the color with it. It needs no second target. Only strokes with alpha take
this path.

| ms, median | M opaque | M alpha | L opaque | L alpha |
|---|---|---|---|---|
| static | 5.19 | 7.96 (1.53x) | 67.6 | 72.3 (1.07x) |
| pan | 2.09 | 2.31 (1.10x) | 16.2 | 18.1 (1.12x) |
| zoomed-out | 5.30 | 7.11 (1.34x) | 40.3 | 66.1 (1.64x) |

Most of the cost probably comes from switching pipelines per translucent stroke. With level of detail, zoomed-out on
L takes 8.8 ms against 7.6 ms (1.17x). That number is not directly comparable: there, strokes
thinner than one pixel on screen use the opaque path, and non-overlapping strokes are batched.

## 2. Variable width

| ms, median | M constant | M tapered | L constant | L tapered |
|---|---|---|---|---|
| static | 5.19 | 4.90 (0.94x) | 67.6 | 78.7 (1.16x) |
| pan | 2.09 | 1.81 (0.86x) | 16.2 | 13.6 (0.84x) |
| zoomed-out | 5.30 | 4.87 (0.92x) | 40.3 | 40.8 (1.01x) |

Tapered strokes are not cheaper as such. The spec's formula makes them 30 % thinner on average, so
fewer pixels are covered. At equal area the overhead would be higher than these ratios. Memory: 2
more bytes per point, on 12. The level of detail and the tile cache do not support variable width yet.

## 3. Curves and level of detail

Curves are flattened to 0.25 px. Pictures with and without level of detail agree in every octave
from 1/16x to 4096x. At 1x the mean difference is above the limit, from anti-aliasing only.

| zoomed-out, L | median | p95 | longest frame |
|---|---|---|---|
| without | 40.5 ms | 46.6 ms | 51.8 ms |
| levels kept, first pass | 7.6 ms | 15.1 ms | 23.5 ms |
| levels kept, second pass | 6.6 ms | 9.2 ms | 10.9 ms |
| level rebuilt per octave | 6.6 ms | 9.3 ms | 106.1 ms |

- **Why building misses its limit:** worker threads build the level, and uploading costs the frame
  4.1 ms at most. But until the level is ready (about 40 frames) a finer one is drawn. 15 % of the
  first pass's frames take over 4 ms longer than in the second one.
- **Zooming on L without the tile cache** still peaks at a median of 37 ms between 1x and 2x. There
  a stroke needs nearly all its points. This range belongs to the tile cache.
- **2x memory is not enough for all levels of L.** A second pass has to build most of them again.
- **zoom-in-deep, 64x to 4096x:** median 9.6 ms, longest frame 15.2 ms, no visible build cost.

## 4. Tile cache

Paced at 120 Hz, L. "Sharp" is the time until every visible tile is exact.

| | 256 px | 512 px | 1024 px |
|---|---|---|---|
| append, p95 (M / L) | 2.5 / 2.7 ms | 2.2 / 2.6 ms | 2.8 / 2.4 ms |
| pan, p95 | 6.7 ms | 8.0 ms | 7.5 ms |
| pan, p99 / longest | 10.2 / 27.9 ms | 10.9 / 22.8 ms | 12.4 / 23.1 ms |
| pan, frames with a missing tile | 2.7 % | 3.3 % | 3.7 % |
| pan-jump, sharp (median / worst) | 769 / 853 ms | 311 / 335 ms | 288 / 309 ms |
| zoom, p95 while moving | 7.7 ms | 7.7 ms | 7.4 ms |
| zoom, sharp after a stop (median / worst) | 61 / 1225 ms | 165 / 445 ms | 201 / 626 ms |
| invalidate, sharp (median / worst) | 110 / 183 ms | 80 / 133 ms | 160 / 216 ms |
| GPU memory, full screen at 1x | 28 MB | 44 MB | 84 MB |

The same without pacing, 512 px: append p95 0.48 (M) and 0.53 ms (L), pan p95 3.9 ms, pan-jump
98 ms, invalidate 39 ms. So the append miss comes from the low GPU clock and not from the work.
Rare long frames remain in all paced runs: p99 is 7 to 12 ms, single frames take 20 to 39 ms. Their
cause is not fully known; part of it is CPU work when the raster scale changes.

**Crossover**, pan at 120 Hz, median / p95 in ms:

| visible strokes | cache on | cache off |
|---|---|---|
| 527 | 1.5 / 3.4 | 4.7 / 6.1 |
| 2,105 | 1.6 / 4.3 | 6.4 / 6.7 |
| 5,245 | 1.8 / 5.6 | 10.4 / 11.7 |
| 20,782 | 3.7 / 8.2 | 45.8 / 48.2 |

There is no switch point down to 500 visible strokes. Fewer were not measured.

The cached picture equals direct drawing in 24 compared states, with and without alpha: at most 39
of 4 million pixels differ by more than 8 of 255, the largest difference is 56.

## 5. Selection

| strokes | lasso test | drag, at rest / dragged | drop on top | drop in place |
|---|---|---|---|---|
| 1,000 | 0.4 ms (1.3 % of L) | 1.06 / 1.16 ms | 17.2 ms | 295 ms, longest frame 23 ms |
| 10,000 | 1.5 ms (11 % of L) | 4.44 / 6.16 ms | 32.8 ms | 710 ms, longest frame 44 ms |

Selecting 50 % of L takes 6.3 ms, so the lasso can stay on the frame loop. It uses up to 8 threads
and a cell grid over the polygon; testing every edge took about 290 ms for 15 %.

## 8. One million strokes

Every buffer holds at most 64 MiB, and the device asks only for WebGPU's default limits.

| XL | median | |
|---|---|---|
| zoomed-out, plain renderer | 965 ms | uses the adapter's own, larger limits |
| zoomed-out, level of detail | 154 ms, second pass 117 ms | the level is ready after 534 frames; from then on 67 ms |
| zoom around 1x, level of detail | 505 ms, second pass 714 ms | longest frame 1.2 s |
| append with tile cache | 1.6 ms, p95 5.4 ms | longest frame 82 ms |
| pan with tile cache, 4x | 11.1 ms, p95 20.3 ms | 98 % of frames miss a tile |
| pan-jump with tile cache, 1x | sharp after 1.7 s | |

XL works, but only appending is fluent. Two limits show:

- Uploading a level is capped at 0.8 ms per frame, so that no frame gets long. For XL that takes
  hundreds of frames, during which finer and slower levels are drawn. Building the coarse levels on
  import would avoid it.
- With ten times the strokes per area, 4 ms per frame is not enough to fill the tiles in time.

## Not measured

- **6, latency and stabilizer:** measured later, see [window-and-latency.md](window-and-latency.md).
- **7, deep zoom:** measured later, see [deep-zoom.md](deep-zoom.md).
- **8, other platforms** (Chrome, Windows, Linux, Android): deferred by the spec.
- **9, Vello diagnosis:** optional, only needed before publishing the numbers of [backends.md](backends.md).

## How to read the numbers

- Frame time runs from the start of rendering until the GPU has finished. There is no window and no
  vsync; "120 Hz" means that a frame starts every 8.33 ms.
- Code was tuned in trial runs until this measurement and not changed during it. Items 1 to 5 and 8
  use the same build. Item 0 and the choice between the candidates of item 1 are from an
  earlier shader.
- Exceptions to 3 runs: zoomed-out without level of detail on L, and XL with level of detail, ran once.
- After light load the GPU needs 0.1 to 0.2 s to reach full clock. Until then a 1 ms frame takes up
  to 2.7 ms. This will also affect the first strokes after a pause in the real app.
- Repeat with `bench/tiles-and-levels.sh`. Summaries come from `bench/renderer/`.

## Criteria

S, M, L = 1,000, 10,000, 100,000 strokes. "The comparison" is [backends.md](backends.md).

| # | Measurement | Pass criterion |
|---|---|---|
| 0 | Baseline rerun after the shader change | within 5 % of the capsule numbers of the comparison, otherwise the new numbers become the baseline |
| 1 | Transparent strokes | `check --alpha` passes; at most 1.5x the opaque frame time |
| 2 | Variable width | check passes; at most 1.1x the constant-width frame time |
| 3 | Flattening and level of detail | zoomed-out on L at most 8.3 ms median; building a level adds at most 4 ms to any frame; kept levels at most 2x the memory of the control points |
| 4 | Tile cache: append | at most 2 ms p95, the same for M and L |
| 4 | Tile cache: pan, L, 4x | at most 8.3 ms p95; missing tiles in under 5 % of frames |
| 4 | Tile cache: pan-jump, L, 1x | every visible tile sharp within 200 ms |
| 4 | Tile cache: zoom, L | at most 8.3 ms p95; sharp within 200 ms after it stops |
| 4 | Tile cache: invalidate, L, 1x, 1,000 strokes | at most 100 ms in total, no frame above 16.7 ms |
| 5 | lasso, 10 % of L | at most 16.7 ms |
| 5 | drag | within 10 % of `static` at the same count |
| 5 | drop | 1,000 strokes at most 16.7 ms; 10,000 at most 100 ms, no frame above 16.7 ms |
| 6 | latency | at most 8.3 ms p95 |
| 6 | live-stroke, empty canvas | at most 0.5 ms p95, not growing with the stroke's length |
| 7 | depth-check | identical pixels at depth 0, 2^50 and 2^100 |
| 7 | zoom-deep | p95 within 10 % over the run; camera math at most 0.05 ms per frame |
| 8 | Dataset XL | runs with split buffers |

Tile rendering is limited to 4 ms per frame, the cache to 512 MB of GPU memory.

### Decided before measuring item 4

- The judged runs are paced at 120 Hz: a frame starts every 8.33 ms, as on a real display. "Within
  200 ms" is wall time and only means something with pacing. Unpaced runs are reported next to them.
- "Sharp" means: every visible tile was rendered at exactly the current zoom with all strokes.
- "Missing" means: a visible tile at the current zoom is not ready, so the user sees an older,
  scaled tile or nothing.
- A frame's 4 ms for tiles are estimated beforehand from segments and covered pixels, corrected by
  the measured time of earlier frames.
