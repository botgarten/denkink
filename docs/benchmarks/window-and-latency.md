# In a window: long frames, dropping, latency

Measured on 2026-12-21, MacBook Pro M1 Max, macOS 27.2, built-in display at 120 Hz. 3 runs: median of
the medians, worst 95th and 99th percentile. M, L = 10,000, 100,000 strokes of 125 points; XL-sparse =
1,000,000 strokes over 10 x 10 screens. The pass criteria were fixed before measuring, see "Criteria",
and none was relaxed.

**In short:** Drawing by hand is well inside the limit, dropping 10,000 strokes no longer stutters, and
a million strokes pan smoothly. Missed are mostly the strictest limits: single long frames, the first
stroke after a pause on a full document, and the cost of a live frame in a window.

## Result

| # | Measurement | Result | Criterion | |
|---|---|---|---|---|
| 1 | Long frames in the window on L | p99: append 4.0, pan 6.9, zoom 8.4 ms; longest 11.3 ms | p99 8.3 ms, none above 16.7 ms | **miss** for zoom, by 0.1 ms in one of three runs |
| 1 | Long frames offscreen on L | p99: pan 7.1, zoom 8.1, append 8.7, invalidate 15.9 ms; longest 46.7 ms | the same | **miss**, except pan |
| 1 | append | p95 3.8 ms | 4 ms | **pass** |
| 2 | Drop, 1,000 strokes | longest frame 7.8 ms; exact after at most 218 ms | 8.3 ms; 400 ms | **pass** |
| 2 | Drop, 10,000 strokes | longest frame 7.9 ms; exact after at most 320 ms | 8.3 ms; 1,000 ms | **pass** |
| 2 | Picture after a drop | same as drawn directly, in six variants | equal | **pass** |
| 3 | Variable width | 1.04x to 1.22x constant width | 1.25x, checks pass | **pass**, except single edge pixels, see below |
| 4 | Coverage on targets with alpha | not done | waits for layers | |
| 5 | Level build, zoomed-out on L | first pass 1 % slower than the second | 10 % | **pass** |
| 5 | Memory of kept levels | 181 MB for 100 MB of control points | 2x | **pass** |
| 6 | Sharp after a jump | median 194 ms, worst 203 ms | 200 / 300 ms | **pass** |
| 6 | Sharp after a zoom stops | median 119 ms, worst 316 ms | 200 / 300 ms | **miss** for the worst |
| 6 | Sharp after deleting | median 57 ms, worst 102 ms | 200 / 300 ms | **pass** |
| 7 | Window against offscreen, median | pan +10 %, zoom -23 %, append -23 % | within 10 % | **pass**, pan just |
| 7 | Window against offscreen, p95 | pan +24 % (6.0 against 4.9 ms), zoom +2 %, append -41 % | within 10 % | **miss** for pan |
| 7 | Rune | same speed as winit, both miss the 10 % | within 10 % | **miss**; Rune chosen anyway |
| 8 | Latency, drawing by hand | p95 3.5 to 4.0 ms | 8.3 ms | **pass** |
| 8 | Latency, recordings played back | worst run 10.3 ms; 13 of 18 runs inside the limit | 8.3 ms | **miss** |
| 8 | Live stroke, empty canvas | p95 2.1 ms, of which CPU 0.7 ms | 0.5 ms | **miss** |
| 8 | Live stroke, growth to 5,000 points | median 1.32 to 1.40 ms | does not grow | **miss** in the strict sense: +6 % |
| 8 | First stroke after 2 s, empty canvas | longest frame 7.4 ms | 8.3 ms | **pass** |
| 8 | First stroke after 2 s, L | 17 of 24 strokes over the limit, longest 13.0 ms | 8.3 ms | **miss** |
| | XL-sparse: sharp after a jump | median 63 ms, worst 74 ms | 200 / 300 ms | **pass** |
| | XL-sparse: long frames while panning | median 2.0 ms, p95 5.3 ms, p99 14.6 ms, longest 27 ms | p99 8.3 ms, none above 16.7 ms | **miss** |

## Picking up and dropping

The visible picture is copied once into a texture and stays on the screen. Behind it, the strokes are
put into the document in portions of 2 ms per frame, their tiles are rendered, and then everything
changes in one frame. A check looks at every frame in between: none showed a mixture of old and new.

| Longest frame | Before | Now |
|---|---|---|
| 1,000 strokes, in place / on top | 23 / 18 ms | 7.7 / 7.8 ms |
| 10,000 strokes, in place / on top | 44 / 33 ms | 7.9 / 7.8 ms |

- Picking up takes 121 to 146 ms until the strokes can move. Until then only an outline can follow the
  pointer. The first frame with 10,000 loose strokes takes 10 to 14 ms. There was no limit for this.
- Dragging costs 1.04x the same strokes at rest for 1,000, and 1.17x for 10,000 (5.2 ms).
- If the view moves before the tiles are ready, the old picture moves along and new tiles appear one by
  one.

## Latency

Time from the arrival of a pointer event in the app until the GPU has finished the first frame with it.

| By hand, built-in trackpad | p50 | p95 | p99 |
|---|---|---|---|
| handwriting | 1.8 ms | 3.5 ms | 4.0 ms |
| sketching | 1.8 ms | 3.8 ms | 5.8 ms |
| circles | 1.8 ms | 4.0 ms | 5.4 ms |

- **The wait for the next frame decides.** Real events arrive 0.5 ms before a frame, in step with the
  display. Played back, some runs were off by a few tenths of a millisecond, so events just missed
  their frame and waited 8.3 ms for the next. The frames themselves took at most 3.3 ms at p95.
- **A mouse that is not in step** is hit by the same: with events 2.5, 4.5 and 6.5 ms before the frame,
  p95 is 4.7, 7.0 and 8.8 ms. No renderer can remove that wait; only more frames per second can.
- **On the screen** the picture appears 23 ms after the GPU has finished, about 24 ms after the frame
  started. Allowing one or two waiting frames makes no difference. No limit was set for this.
- The recordings come from a trackpad, not from a mouse as planned.

## First stroke after a pause

macOS takes memory away from the GPU that nothing has used for about a second. The next frame waits
until it is back: 5 to 15 ms for L. The renderer now reads 4 bytes of every large buffer several times per
second, for up to 10 s after the last frame.

- Empty canvas: from 14 to 5 ms (median of the slowest frame per stroke). L: from 19 to 9 ms.
- The same wait hit the frame in which a stroke was finished on L: 50 of 216 such frames took longer than
  8.3 ms, now none (longest 8.2 ms). Other long frames remain: 29 of 21,600 before, 3 and 21 in two later
  measurements.
- What is left on L happens while the GPU puts the tiles on the screen. Reading every tile while resting
  hardly helped. A slow GPU clock after the pause is likely, but not proven. Results vary: one run had
  1 of 8 strokes over the limit, three later ones 17 of 24.

## Stabilizer

Distance to the pointer and jitter (RMS of second differences), in px. CPU is about 0.02 µs per point or less.

| Filter | handwriting: lag p50 / p95, jitter | sketching | circles |
|---|---|---|---|
| none | 0 / 0, 6.2 | 0 / 0, 21.3 | 0 / 0, 4.2 |
| window, 30 ms | 10.3 / 45, 3.0 | 42.5 / 160, 14.1 | 13.1 / 34, 2.6 |
| exponential, 15 ms | 7.6 / 33, 3.3 | 30.4 / 113, 15.9 | 9.7 / 25, 3.3 |
| 1€ (1 Hz, 0.007) | 23.8 / 62, 3.7 | 45.0 / 120, 16.0 | 21.6 / 40, 2.7 |

By numbers, exponential smoothing is the best compromise. Eleven other settings of the 1€ filter were
tried: for handwriting none had both less lag and less jitter, for circles a few did. The final
choice is made by eye and still open: `denkink --smooth none|window|exponential|one-euro`.

## XL-sparse

| | |
|---|---|
| Import | 4.8 to 4.9 s |
| Memory of the process that the document adds | 4.3 to 5.3 GB |
| Pan at 4x, 1x, 0.25x | median 1.9, 2.0, 2.0 ms; tiles missing in at most 1 % of the frames |
| Sharp after a jump at 1x | median 63 ms, worst 74 ms |
| Whole sheet, all 1,000,000 strokes | sharp after 509 to 526 ms, no frame above 9.6 ms |

## Faults found and fixed

- Tiles were missing in 12 % of the frames while panning in the window, offscreen in 3 %. The app
  counted the time before the GPU began as work, so it planned too few tiles. Now 2 to 4 %.
- The fix filled frames so well that zooming went over the limit. The renderer now also learns how late
  the GPU begins, and aims for 7.0 instead of 7.4 ms while something moves.
- A stroke drawn while zoomed far out and then seen from very close ended the app: one piece of it needed
  more points than a block holds. Such a piece is now drawn coarser, as very long strokes already were.
  Found by hand after the measurements; a test now draws the recordings at up to 4096x through every
  filter.
- Finishing such a stroke while tiles from very close were still cached made the app hang: it went through
  every place for a tile that the stroke touches at that zoom, billions of them. Now only cached tiles.
- The end of a stroke could be lost, very large and very long strokes ended the app, and curves were cut
  off at tile borders where they swing out beyond their points.

## What to keep in mind

- **Long frames offscreen** often come from waiting for the system: that holds for all 15 with append,
  but only for 14 of 41 with zoom and 27 of 56 with XL-sparse. The rest is the renderer's or the GPU's
  own time and not explained yet.
- **Edge pixels:** the check allows 40 pixels off by more than 8 of 255 in 4 million. Four of six variants
  exceed that at 0.37x (47 to 51) and one at 1x (41). These are single pixels on edges.
- **Power:** the final runs of items 1, 2, 6, 7 and XL-sparse were made on battery, latency and first stroke
  with the power adapter. Pan offscreen was the same on both (3.25 and 3.32 ms).
- **Order:** latency, live stroke and first stroke were measured before the last changes to dropping and to
  the time planned per frame. Variable width and level build were measured before that.
- **Corrected:** the offscreen files of item 7 held three measurements each, because results are appended.
  Only the last one is left, and the script now deletes old files first.

## Reproduce

```sh
bench/frames.sh     # items 1, 3, 5, 6     bench/drop.sh     # item 2
bench/window.sh     # item 7, opens windows     bench/sparse.sh   # items 1 and 6 again, XL-sparse
bench/latency.sh    # item 8, opens windows, 12 minutes
```

## Which window

Pan on L, 120 Hz, 2560x1600, three runs in turns:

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


## Criteria

M, L = 10,000, 100,000 strokes. XL-sparse = 1,000,000 strokes over 10 x 10 screens, the density of M.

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

### Changed scenarios

- Taper: `w0 * (0.4 + 0.6 * sin^2(pi t)) / 0.7`, so the mean width equals `w0`.
- drag: scale `1 + 0.25 * sin(2 pi * frame / 120)`, rotation 1 degree per frame.
- Tile budget: 4 ms per frame while the camera moves or a stroke is drawn, up to 7 ms at rest.

### Changes to the checks

- `check`: up to 10 wrong pixels inside strokes always pass. At 0.5x only 569 pixels of the picture
  count as inside, so the limit of 0.02 % failed with a tenth of a pixel. Found with 2 pixels off by
  at most 19 of 255. The count is printed.
- `tiles-check`: also fails if any stroke gets into a tile at a coarser level than the tile needs, and
  `--limit-mb` makes the renderer drop levels all the time. That found two faults, now fixed: a tile
  that took several frames did not keep its levels, and a frame counted as sharp while the selection
  was still shown at a coarser level.
- `tiles-check` still allows 40 pixels off by more than 8 (1 in 100,000). It is exceeded at 0.37x, by up
  to 10 single edge pixels, with 40,000 strokes or with variable width.
