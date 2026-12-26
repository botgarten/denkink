# Deep zoom

Measured on 2026-12-22, MacBook Pro M1 Max, 120 Hz, offscreen, 2560 x 1600. The criteria were fixed
before measuring, see "Criteria", and none was relaxed. Other programs were running (load average 4 to 5).

**In short:** Zoom to 2^100x works and draws the same picture at every depth. The even frame time that the
spec asks for is missed, and so are both limits set here for a change of worlds.

| # | Measurement | Result | Criterion | |
|---|---|---|---|---|
| 1 | Same strokes at 1x, 2^50x, 2^100x | 0 pixels differ, in four views each | identical | **pass** |
| 2 | p95 per 10 doublings, zoom to 2^100x | up to 23 to 28 % off the median in each of 3 runs; 15 % for the median of the runs (5.1 to 6.5 ms) | 10 % | **miss** |
| 2 | Camera math | p95 0.003 ms; longest 0.06 to 1.6 ms per run | 0.05 ms per frame | **miss** for single frames |
| 3 | Picture before and after a change of worlds | largest difference 106 of 255; 34 of 104 views have pixels above 64, 2,349 pixels in all | 64 | **miss** |
| 3 | Frame with a change of worlds | 16 of 30 over the limit, longest 19.0 ms | 8.3 ms | **miss** |
| 4 | Up to 256x: tests, Skia comparison, six tile checks | all pass; before, four tile checks failed on single edge pixels | as before | **pass** |

- **Frame time.** The median of the runs rises from 5.1 to about 6.5 ms. One run falls instead, so it is open
  whether depth costs time or other load did it. Single frames took up to 32 ms at any depth.
- **Change of worlds.** Edges move by less than half a pixel. Known parts: the curve tolerance of 0.25 px on
  either side, and the compact point format, whose steps are coarser for very long strokes.
- **Speed at ordinary zoom** against `a20d7b5`, median of 3 alternating runs on 100,000 strokes: drawing
  directly, zoomed out 6.66 against 6.68 ms, zooming 17.7 against 16.9 ms (+4 %); tiles, pan p95 5.1
  against 4.7 ms (runs overlap); sharp after a zoom, median 114 against 116 ms, worst 334 against 307 ms.

## First visit of a world

| Strokes | Direction | Change | Sharp after |
|---|---|---:|---:|
| 10,000 | in | 4 ms | 46 ms |
| 10,000 | out, beyond 1/64x | 21 ms | 70 ms |
| 100,000 | in | 10 ms | 73 ms |
| 100,000 | out, beyond 1/64x | **203 ms** | 282 ms |

Later visits take 0.002 ms. The 203 ms are one visible stutter.

## Two old faults found on the way

- Metal compiles shaders with fast math and reordered the sum that keeps positions precise. Neighbouring
  segments then disagreed about pixels between them, which left holes inside wide strokes at 256x. An XOR
  with a uniform that is always 0 keeps the order. Holes in the crossing check: 4,388 before, 1 after both
  fixes. That last one is not explained.
- Distances were interpolated over the quad of a segment, which was off by about 0.35 px in a stroke
  32,768 px wide. They now come from the pixel's position.

## Limits

- A stroke can be moved only at the depth where it was drawn. Deleting works from any depth.
- A moved stroke ends up on top at other depths that were already visited.
- Very wide strokes that are translucent or vary in width are not replaced by their edge, so they are less exact.
- Worlds are never freed. Memory over many visited worlds was not measured.
- While a stroke is being drawn, the zoom stays between 1/64x and 4,096x of the current world.
- The app's own test zooms past 2^300x. It has not been tried by hand in a window yet.

## Reproduce

```sh
./target/release/stroke-bench deep --runs 3 --out results/deep-zoom
./target/release/stroke-bench deep-check
```

`deep-check` exits with 1 because of the change of worlds.

## Criteria

| # | Measurement | Criterion | From |
|---|---|---|---|
| 1 | depth-check: dataset S at depth 1x, 2^50 and 2^100, camera following | all three pictures identical, byte for byte | spec |
| 2 | zoom-deep: from 1x to 2^100x, a new group of 1,000 strokes every 10 doublings | p95 frame time stays within 10 % over the run | spec |
| 2 | the same: camera math | at most 0.05 ms of CPU per frame | spec |
| 3 | Crossing: the same view just before and just after a change of worlds | no pixel differs by more than 64 of 255 | added |
| 3 | Frame in which the world changes, zoom-deep | at most 8.3 ms | added |
| 4 | Everything up to 256x | tests and picture checks as before | added |

- "Within 10 %" compares the p95 of each stretch of 10 doublings with the median of all of them.
- "Camera math" is every call of `travel` that stays in its world. A call that changes the world also
  copies strokes, and is judged by its frame.
- zoom-deep takes 60 frames per doubling, at 120 Hz.
