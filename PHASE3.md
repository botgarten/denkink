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
