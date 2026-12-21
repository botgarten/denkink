# Phase 3: pass criteria

Fixed on 2026-12-21, before any phase 3 measurement. Machine: M1 Max. 3 runs, median of the medians,
worst 95th percentile. M, L = 10,000, 100,000 strokes. XL-sparse = 1,000,000 strokes over 10 x 10
screens (25,600 x 16,000 world units), the density of M. `PHASE2.md` stays as the record of phase 2.

| # | Measurement | Pass criterion |
|---|---|---|
| 1 | Every paced scenario: pan, zoom, append, invalidate on L | p99 at most 8.3 ms, no frame above 16.7 ms |
| 1 | append | at most 4 ms p95, paced at 120 Hz |
| 2 | drop, in place and on top | no frame above 8.3 ms; tiles exact within 400 ms for 1,000 strokes and 1,000 ms for 10,000; afterwards the picture equals a full direct render |
| 3 | Variable width | level of detail on/off and cached/direct checks pass; at most 1.25x constant width at equal mean width |
| 4 | Coverage on targets with alpha | waits until layers are in scope |
| 5 | Level build | first pass of zoomed-out on L within 10 % of the second; kept levels at most 2x the control points, without evicting a coarse level |
| 6 | Time until sharp: pan-jump, zoom stops, invalidate on L | 200 ms median, 300 ms worst, and the long-frame criterion holds |
| 7 | Windowed: paced pan, zoom, append on L | within 10 % of the offscreen numbers, and the long-frame criterion holds |
| 7 | Rune spike | draws into a Rune view at 120 Hz, paced pan on L within 10 % of offscreen; otherwise winit |
| 8 | latency | at most 8.3 ms p95 |
| 8 | live-stroke, empty canvas | at most 0.5 ms p95, not growing with the stroke's length |
| 8 | first-stroke, after 2 s idle | none of its first 10 frames above 8.3 ms |

## Changed scenarios

- Taper: `w0 * (0.4 + 0.6 * sin^2(pi t)) / 0.7`, so the mean width equals `w0`.
- drag: scale `1 + 0.25 * sin(2 pi * frame / 120)`, rotation 1 degree per frame.
- Tile budget: 4 ms per frame while the camera moves or a stroke is drawn, up to 7 ms at rest.

## Order

Items 1, 5 and 6; item 3; item 7, starting with the Rune spike; item 8; item 2. XL-sparse any time
after item 5.

## Changes to the checks

- `check`: up to 10 wrong pixels inside strokes always pass. At 0.5x only 569 pixels of the picture
  count as inside, so the limit of 0.02 % failed with a tenth of a pixel. Found with 2 pixels off by
  at most 19 of 255. The count is printed.
- `tiles-check`: also fails if any stroke gets into a tile at a coarser level than the tile needs, and
  `--limit-mb` makes the renderer drop levels all the time. That found two faults, now fixed: a tile
  that took several frames did not keep its levels, and a frame counted as sharp while the selection
  was still shown at a coarser level.
- `tiles-check` still allows 40 pixels off by more than 8 (1 in 100,000). It is exceeded at 0.37x, by up
  to 10 single edge pixels, with 40,000 strokes or with variable width.

## Item 7: which window

Pan on L, 120 Hz, 2560x1600, three runs in turns (`results/phase3-window-spike`):

| | Rune | winit + wgpu | offscreen |
|---|---|---|---|
| frames missed of 1,800 | 1 | 1 | |
| median ms | 4.1 | 4.2 | 3.4 |
| p95 ms | 6.5 | 6.4 | 5.1 |
| p99 ms | 6.8 | 6.7 | 7.3 |

Both miss the limit of 10 % above offscreen, by the same amount, so the window costs it and not Rune.
Decided on 2026-12-21: the app uses Rune.

- The renderer runs on `rune-gpu` (rune d7902064), which has wgpu's interface, and draws inside Rune's
  pass. A texture shared between two devices also works, but costs 4.9 ms.
- The picture is identical to the one from wgpu, checked by reading it back.
- Two faults left strokes out: a shader function named `quad`, which Metal reserves (only a message
  on the console), and derived binding layouts (no message at all). So the app's checks compare
  pictures.
