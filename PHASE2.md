# Phase 2: pass criteria

Fixed on 2026-12-21, before any phase 2 measurement. Machine: M1 Max. 3 runs, median of the medians,
worst 95th percentile. S, M, L = 1,000, 10,000, 100,000 strokes.

| # | Measurement | Pass criterion |
|---|---|---|
| 0 | Baseline rerun after the shader change | within 5 % of the phase 1 capsule numbers, otherwise the new numbers become the baseline |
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

## Decided before measuring item 4

- The judged runs are paced at 120 Hz: a frame starts every 8.33 ms, as on a real display. "Within
  200 ms" is wall time and only means something with pacing. Unpaced runs are reported next to them.
- "Sharp" means: every visible tile was rendered at exactly the current zoom with all strokes.
- "Missing" means: a visible tile at the current zoom is not ready, so the user sees an older,
  scaled tile or nothing.
- A frame's 4 ms for tiles are estimated beforehand from segments and covered pixels, corrected by
  the measured time of earlier frames.
