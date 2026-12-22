# Phase 4: deep zoom

Fixed before measuring.

| # | Measurement | Criterion | From |
|---|---|---|---|
| 1 | depth-check: dataset S at depth 1x, 2^50 and 2^100, camera following | all three pictures identical, byte for byte | spec, phase 2 item 7 |
| 2 | zoom-deep: from 1x to 2^100x, a new group of 1,000 strokes every 10 doublings | p95 frame time stays within 10 % over the run | spec, phase 2 item 7 |
| 2 | the same: camera math | at most 0.05 ms of CPU per frame | spec, phase 2 item 7 |
| 3 | Crossing: the same view just before and just after a change of worlds | no pixel differs by more than 64 of 255 | added |
| 3 | Frame in which the world changes, zoom-deep | at most 8.3 ms | added |
| 4 | Everything up to 256x | tests and picture checks as before | added |

- "Within 10 %" compares the p95 of each stretch of 10 doublings with the median of all of them.
- "Camera math" is every call of `travel` that stays in its world. A call that changes the world also
  copies strokes, and is judged by its frame.
- zoom-deep takes 60 frames per doubling, at 120 Hz.

## How it works

- Every 10 doublings there is a new level of worlds, cells of 16,384 units with coordinates of their own.
  Where a world lies is a whole number of any size, so there is no deepest one.
- A world shows its own strokes and copies of the others near it. Finer strokes are copied one level up;
  two levels up they are smaller than anything visible. Coarser ones are cut to the surroundings.
- A stroke that is very wide in a world is replaced there by narrow strokes along its edge and wide ones
  inside. So the shader never computes with large distances.
- The world changes at 256x going in and at 1/8x (1/64x at the top) going out.
- All of depth 1x to 256x is one world, as before.
