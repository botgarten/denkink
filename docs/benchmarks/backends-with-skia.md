# Backends against each other, with Skia as the spec has it

MacBookPro18,2 (Apple M1 Max, 24 GPU cores, 32 GB), macOS 27.2.1, git `73ae86bd6c`. 3 run(s), 2560 × 1600 px, seed 42.

- `skia`: skia-safe 0.159.0, Skia milestone 159, Ganesh/Metal
- `skia-msaa4`: skia-safe 0.159.0, Skia milestone 159, Ganesh/Metal
- `vello`: vello_gpu 0.5.0, wgpu 30.0.2/Metal
- `null`: 0.1.0

Each cell: median / 95th percentile frame time in ms (median of the runs' medians, worst of the runs' 95th percentiles). Reference: 16.7 ms = 60 Hz, 8.3 ms = 120 Hz. ⚠ = the runs' medians differ by more than 10 %. Ratio = vello / skia, below 1 means Vello is faster.

## static

| Strokes | Mode | Visible | skia | skia-msaa4 | vello | null | Ratio median | Ratio p95 | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 1000 | 69.1 / 71.8 | 3.72 / 3.82 | 29.8 / 30.4 | 0.00 / 0.00 | 0.43 | 0.42 | 42 / all / 100 / all |
| 1000 | retained | 1000 | 29.2 / 32.6 | 3.51 / 3.56 | 29.8 / 30.2 | 0.00 / 0.00 | 1.02 | 0.93 | 96 / all / 98 / all |
| 10000 | immediate | 10000 | 775 / 792 | 34.6 / 36.4 | 286 / 291 | 0.00 / 0.00 | 0.37 | 0.37 | 10 / 84 / 10 / all |
| 10000 | retained | 10000 | 791 / 830 | 31.7 / 35.5 | 284 / 292 | 0.00 / 0.00 | 0.36 | 0.35 | 10 / 94 / 10 / all |
| 100000 | immediate | 100000 | 8864 / 8949 | 489 / 505 | 2835 / 2843 | 0.00 / 0.00 | 0.32 | 0.32 | 6 / 6 / 6 / all |
| 100000 | retained | 100000 | 9194 / 9268 | 465 / 483 | 2831 / 2867 | 0.00 / 0.00 | 0.31 | 0.31 | 6 / 6 / 6 / all |

## pan

| Strokes | Mode | Visible | skia | skia-msaa4 | vello | null | Ratio median | Ratio p95 | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 92–143 | 22.7 / 27.1 | 0.78 / 0.83 | 6.36 / 7.11 | 0.00 / 0.00 | 0.28 | 0.26 | 130 / all / 484 / all |
| 1000 | retained | 93–143 | 28.3 / 34.3 | 0.75 / 0.80 | 6.31 / 7.14 | 0.00 / 0.00 | 0.22 | 0.21 | 102 / all / 486 / all |
| 10000 | immediate | 1087–1414 | 306 / 327 | 5.08 / 5.54 | 57.6 / 63.0 | 0.00 / 0.00 | 0.19 | 0.19 | 40 / 580 / 48 / all |
| 10000 | retained | 1087–1414 | 334 / 367 | 4.81 / 8.32 | 57.6 / 63.1 | 0.00 / 0.00 | 0.17 | 0.17 | 40 / all / 48 / all |
| 100000 | immediate | 10543–13560 | 2975 / 3150 | 47.9 / 51.7 | 525 / 559 | 0.00 / 0.00 | 0.18 | 0.18 | 20 / 56 / 20 / all |
| 100000 | retained | 10543–13560 | 3318 / 3508 | 45.4 / 48.7 | 525 / 560 | 0.00 / 0.00 | 0.16 | 0.16 | 20 / 60 / 20 / all |

## zoom

| Strokes | Mode | Visible | skia | skia-msaa4 | vello | null | Ratio median | Ratio p95 | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 11–1000 | 12.0 / 76.2 | 1.52 / 3.69 | 14.1 / 29.2 | 0.00 / 0.00 | 1.18 | 0.38 | 86 / all / 236 / all |
| 1000 | retained | 11–1000 | 13.5 / 86.4 | 1.44 / 3.47 | 14.0 / 29.2 | 0.00 / 0.00 | 1.03 | 0.34 | 76 / all / 232 / all |
| 10000 | immediate | 154–10000 | 155 / 786 | 13.2 / 36.3 | 140 / 280 | 0.00 / 0.00 | 0.90 | 0.36 | 40 / 206 / 40 / all |
| 10000 | retained | 154–10000 | 155 / 799 | 12.2 / 34.1 | 140 / 285 | 0.00 / 0.00 | 0.90 | 0.36 | 40 / 210 / 40 / all |
| 100000 | immediate | 1761–100000 | 1642 / 8936 | 166 / 493 | 1333 / 2842 | 0.00 / 0.00 | 0.81 | 0.32 | 20 / 20 / 20 / all |
| 100000 | retained | 1761–100000 | 1641 / 9212 | 154 / 475 | 1327 / 2834 | 0.00 / 0.00 ⚠ | 0.81 | 0.31 | 20 / 20 / 20 / all |

## zoomed-out

| Strokes | Mode | Visible | skia | skia-msaa4 | vello | null | Ratio median | Ratio p95 | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 1000 | 7.72 / 8.00 | 3.52 / 3.67 | 18.1 / 18.9 | 0.00 / 0.00 | 2.35 | 2.37 | all / all / 164 / all |
| 1000 | retained | 1000 | 7.47 / 7.82 | 3.29 / 3.35 | 18.1 / 18.6 | 0.00 / 0.00 | 2.42 | 2.38 | all / all / 166 / all |
| 10000 | immediate | 10000 | 74.3 / 77.3 | 33.5 / 37.8 | 175 / 184 | 0.00 / 0.00 | 2.35 | 2.39 | 40 / 88 / 16 / all |
| 10000 | retained | 10000 | 71.9 / 75.2 | 30.0 / 34.8 | 174 / 180 | 0.00 / 0.00 | 2.42 | 2.40 | 42 / 98 / 16 / all |
| 100000 | immediate | 100000 | 953 / 985 | 457 / 492 | 1735 / 1752 | 0.00 / 0.00 | 1.82 | 1.78 | 6 / 6 / 6 / all |
| 100000 | retained | 100000 | 920 / 970 | 426 / 468 | 1730 / 1743 | 0.00 / 0.00 | 1.88 | 1.80 | 6 / 6 / 6 / all |

## append

| Strokes | Mode | Visible | skia | skia-msaa4 | vello | null | Ratio median | Ratio p95 | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | retained | 1001–1003 | 29.6 / 33.1 | 3.51 / 3.58 | 29.8 / 30.3 | 0.00 / 0.00 | 1.01 | 0.91 | 98 / all / 100 / all |
| 10000 | retained | 10001–10003 | 785 / 826 | 31.6 / 34.7 | 285 / 286 | 0.00 / 0.00 | 0.36 | 0.35 | 10 / 96 / 10 / all |
| 100000 | retained | 100001–100003 | 9186 / 9339 | 468 / 505 | 2831 / 2851 | 0.00 / 0.00 | 0.31 | 0.31 | 6 / 6 / 6 / all |

## zoom by scale

100000 strokes, retained, median frame time in ms.

| Zoom | skia | skia-msaa4 | vello |
|---|---:|---:|---:|
| 1/16–1/8× | 932 | 432 | 1734 |
| 1/8–1/4× | 928 | 431 | 1814 |
| 1/4–1/2× | 1575 | 438 | 2008 |
| 1/2–1× | 2318 | 439 | 2392 |
| 1–2× | 9212 | 467 | 2829 |
| 2–4× | 7716 | 157 | 1328 |
| 4–8× | 3523 | 50.0 | 553 |
| 8–16× | 2088 | 24.6 | 246 |
| 16–32× | 1370 | 15.4 | 121 |
| 32–64× | 1171 | 12.1 | 71.9 |

## Where the time goes

Medians in ms: CPU encode / CPU submit / waiting for the GPU. Scenes = most scenes one frame had to be split into.

| Scenario | Strokes | Mode | Backend | Encode | Submit | Wait | Scenes | p99 | Max |
|---|---:|---|---|---:|---:|---:|---:|---:|---:|
| append | 1000 | retained | skia | 20.2 | 3.48 | 5.80 | 1 | 35.9 | 35.9 |
| append | 1000 | retained | skia-msaa4 | 0.47 | 1.63 | 1.40 | 1 | 3.69 | 3.92 |
| append | 1000 | retained | vello | 27.2 | 0.61 | 1.99 | 1 | 30.8 | 32.0 |
| append | 10000 | retained | skia | 667 | 43.2 | 75.8 | 1 | 826 | 826 |
| append | 10000 | retained | skia-msaa4 | 4.75 | 16.9 | 9.89 | 1 | 37.0 | 37.0 |
| append | 10000 | retained | vello | 276 | 5.72 | 2.81 | 2 | 286 | 286 |
| append | 100000 | retained | skia | 7280 | 452 | 1425 | 1 | 9339 | 9339 |
| append | 100000 | retained | skia-msaa4 | 55.8 | 291 | 122 | 1 | 505 | 505 |
| append | 100000 | retained | vello | 2762 | 64.0 | 5.41 | 13 | 2851 | 2851 |
| pan | 1000 | immediate | skia | 18.6 | 0.25 | 3.75 | 1 | 28.1 | 28.2 |
| pan | 1000 | immediate | skia-msaa4 | 0.07 | 0.21 | 0.50 | 1 | 0.87 | 0.92 |
| pan | 1000 | immediate | vello | 4.67 | 0.35 | 1.28 | 1 | 7.40 | 8.35 |
| pan | 1000 | retained | skia | 22.2 | 0.26 | 5.91 | 1 | 35.3 | 35.7 |
| pan | 1000 | retained | skia-msaa4 | 0.05 | 0.21 | 0.49 | 1 | 0.86 | 0.97 |
| pan | 1000 | retained | vello | 4.66 | 0.35 | 1.30 | 1 | 7.27 | 7.79 |
| pan | 10000 | immediate | skia | 246 | 1.91 | 57.0 | 1 | 333 | 333 |
| pan | 10000 | immediate | skia-msaa4 | 0.79 | 2.06 | 2.24 | 1 | 5.63 | 6.13 |
| pan | 10000 | immediate | vello | 49.1 | 3.39 | 4.97 | 1 | 69.3 | 69.3 |
| pan | 10000 | retained | skia | 275 | 2.13 | 58.8 | 1 | 374 | 374 |
| pan | 10000 | retained | skia-msaa4 | 0.47 | 2.13 | 2.24 | 1 | 8.57 | 8.92 |
| pan | 10000 | retained | vello | 49.1 | 3.44 | 4.92 | 1 | 63.4 | 63.4 |
| pan | 100000 | immediate | skia | 2452 | 18.4 | 504 | 1 | 3168 | 3168 |
| pan | 100000 | immediate | skia-msaa4 | 8.99 | 20.9 | 17.9 | 1 | 51.9 | 51.9 |
| pan | 100000 | immediate | vello | 489 | 32.3 | 3.51 | 5 | 564 | 564 |
| pan | 100000 | retained | skia | 2774 | 21.5 | 515 | 1 | 3521 | 3521 |
| pan | 100000 | retained | skia-msaa4 | 4.87 | 22.5 | 18.0 | 1 | 49.8 | 49.8 |
| pan | 100000 | retained | vello | 488 | 32.1 | 2.41 | 5 | 565 | 565 |
| static | 1000 | immediate | skia | 58.1 | 3.49 | 7.49 | 1 | 73.4 | 73.4 |
| static | 1000 | immediate | skia-msaa4 | 0.68 | 1.65 | 1.39 | 1 | 4.72 | 5.22 |
| static | 1000 | immediate | vello | 27.2 | 0.62 | 1.96 | 1 | 32.1 | 33.2 |
| static | 1000 | retained | skia | 20.1 | 3.45 | 5.50 | 1 | 34.0 | 34.0 |
| static | 1000 | retained | skia-msaa4 | 0.47 | 1.62 | 1.41 | 1 | 3.59 | 3.66 |
| static | 1000 | retained | vello | 27.1 | 0.61 | 1.97 | 1 | 31.1 | 31.4 |
| static | 10000 | immediate | skia | 655 | 42.5 | 77.9 | 1 | 792 | 792 |
| static | 10000 | immediate | skia-msaa4 | 7.29 | 17.2 | 9.98 | 1 | 39.1 | 39.1 |
| static | 10000 | immediate | vello | 276 | 5.73 | 2.56 | 2 | 291 | 291 |
| static | 10000 | retained | skia | 671 | 43.4 | 76.6 | 1 | 830 | 830 |
| static | 10000 | retained | skia-msaa4 | 4.76 | 17.0 | 9.87 | 1 | 38.8 | 38.8 |
| static | 10000 | retained | vello | 276 | 5.77 | 2.31 | 2 | 292 | 292 |
| static | 100000 | immediate | skia | 6993 | 442 | 1428 | 1 | 8949 | 8949 |
| static | 100000 | immediate | skia-msaa4 | 74.8 | 292 | 122 | 1 | 505 | 505 |
| static | 100000 | immediate | vello | 2766 | 63.6 | 5.70 | 13 | 2843 | 2843 |
| static | 100000 | retained | skia | 7273 | 450 | 1448 | 1 | 9268 | 9268 |
| static | 100000 | retained | skia-msaa4 | 50.7 | 293 | 122 | 1 | 483 | 483 |
| static | 100000 | retained | vello | 2762 | 63.4 | 5.32 | 13 | 2867 | 2867 |
| zoom | 1000 | immediate | skia | 7.28 | 0.68 | 2.32 | 1 | 83.6 | 83.6 |
| zoom | 1000 | immediate | skia-msaa4 | 0.24 | 0.61 | 0.67 | 1 | 3.74 | 4.03 |
| zoom | 1000 | immediate | vello | 12.0 | 0.18 | 1.17 | 1 | 30.5 | 34.2 |
| zoom | 1000 | retained | skia | 8.90 | 1.08 | 2.57 | 1 | 91.6 | 91.6 |
| zoom | 1000 | retained | skia-msaa4 | 0.16 | 0.60 | 0.68 | 1 | 3.53 | 12.4 |
| zoom | 1000 | retained | vello | 12.0 | 0.19 | 1.13 | 1 | 30.2 | 30.5 |
| zoom | 10000 | immediate | skia | 94.9 | 6.34 | 47.0 | 1 | 873 | 873 |
| zoom | 10000 | immediate | skia-msaa4 | 2.64 | 6.32 | 4.19 | 1 | 37.9 | 42.1 |
| zoom | 10000 | immediate | vello | 127 | 1.63 | 3.26 | 2 | 290 | 290 |
| zoom | 10000 | retained | skia | 94.4 | 6.88 | 46.0 | 1 | 933 | 933 |
| zoom | 10000 | retained | skia-msaa4 | 1.60 | 6.40 | 4.18 | 1 | 36.2 | 39.5 |
| zoom | 10000 | retained | vello | 127 | 1.61 | 3.39 | 2 | 291 | 291 |
| zoom | 100000 | immediate | skia | 891 | 68.5 | 463 | 1 | 9080 | 9080 |
| zoom | 100000 | immediate | skia-msaa4 | 28.6 | 82.4 | 52.6 | 1 | 498 | 498 |
| zoom | 100000 | immediate | vello | 1269 | 17.0 | 5.36 | 13 | 2858 | 2858 |
| zoom | 100000 | retained | skia | 899 | 75.7 | 463 | 1 | 9387 | 9387 |
| zoom | 100000 | retained | skia-msaa4 | 17.1 | 84.4 | 51.5 | 1 | 481 | 481 |
| zoom | 100000 | retained | vello | 1266 | 17.0 | 5.75 | 13 | 2842 | 2842 |
| zoomed-out | 1000 | immediate | skia | 0.67 | 5.32 | 1.73 | 1 | 8.46 | 8.90 |
| zoomed-out | 1000 | immediate | skia-msaa4 | 0.68 | 1.66 | 1.17 | 1 | 4.07 | 4.81 |
| zoomed-out | 1000 | immediate | vello | 16.9 | 0.08 | 1.13 | 1 | 24.8 | 25.9 |
| zoomed-out | 1000 | retained | skia | 0.45 | 5.30 | 1.72 | 1 | 8.34 | 13.0 |
| zoomed-out | 1000 | retained | skia-msaa4 | 0.47 | 1.64 | 1.18 | 1 | 3.42 | 3.52 |
| zoomed-out | 1000 | retained | vello | 16.9 | 0.11 | 1.07 | 1 | 21.6 | 22.4 |
| zoomed-out | 10000 | immediate | skia | 7.03 | 54.0 | 13.1 | 1 | 77.8 | 77.8 |
| zoomed-out | 10000 | immediate | skia-msaa4 | 7.33 | 17.4 | 8.65 | 1 | 38.7 | 38.7 |
| zoomed-out | 10000 | immediate | vello | 171 | 0.65 | 3.59 | 1 | 184 | 184 |
| zoomed-out | 10000 | retained | skia | 4.99 | 53.9 | 12.8 | 1 | 76.4 | 76.4 |
| zoomed-out | 10000 | retained | skia-msaa4 | 4.78 | 17.0 | 7.87 | 1 | 36.7 | 36.7 |
| zoomed-out | 10000 | retained | vello | 170 | 0.61 | 3.44 | 1 | 180 | 180 |
| zoomed-out | 100000 | immediate | skia | 76.1 | 749 | 135 | 1 | 985 | 985 |
| zoomed-out | 100000 | immediate | skia-msaa4 | 77.5 | 295 | 87.3 | 1 | 492 | 492 |
| zoomed-out | 100000 | immediate | vello | 1708 | 5.36 | 22.6 | 1 | 1752 | 1752 |
| zoomed-out | 100000 | retained | skia | 51.6 | 749 | 119 | 1 | 970 | 970 |
| zoomed-out | 100000 | retained | skia-msaa4 | 50.7 | 291 | 86.9 | 1 | 468 | 468 |
| zoomed-out | 100000 | retained | vello | 1702 | 4.46 | 22.2 | 1 | 1743 | 1743 |

## Loading in retained mode

Memory growth is the largest of the runs: later runs reuse memory the first one freed, so they show almost none.

| Strokes | Backend | load() ms | Memory growth MB |
|---:|---|---:|---:|
| 1000 | skia | 1.42 | 0.02 |
| 1000 | skia-msaa4 | 1.36 | 1.36 |
| 1000 | vello | 2.69 | 0.46 |
| 10000 | skia | 10.2 | 0.00 |
| 10000 | skia-msaa4 | 7.46 | 14.0 |
| 10000 | vello | 12.4 | 5.82 |
| 100000 | skia | 28.7 | 142 |
| 100000 | skia-msaa4 | 26.5 | 143 |
| 100000 | vello | 55.8 | 812 |

## cold

Process start to first finished frame, `static`. Medians in ms, worst launch in brackets. Peak memory after 3 frames; the footprint includes GPU allocations.

| Strokes | Mode | Backend | Launches | Total | of which dataset | init() | load() | First frame | Peak footprint MB | Peak RSS MB |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 10000 | retained | skia | 10 | 921 (938) | 61.9 | 43.9 | 3.14 | 806 | 1217 | 524 |
| 10000 | retained | skia-msaa4 | 10 | 210 (222) | 61.9 | 44.1 | 3.10 | 93.7 | 419 | 133 |
| 10000 | retained | vello | 10 | 403 (420) | 61.2 | 18.9 | 8.38 | 306 | 515 | 356 |
| 100000 | retained | skia | 2 | 10142 (10147) | 617 | 44.3 | 31.1 | 9430 | 10751 | 5005 |
| 100000 | retained | skia-msaa4 | 2 | 1575 (1591) | 612 | 33.5 | 30.8 | 888 | 1788 | 1158 |
| 100000 | retained | vello | 2 | 3611 (3618) | 618 | 19.5 | 86.2 | 2874 | 1403 | 1200 |

## Decision

Worse 95th percentile of `pan` and `zoom`, 100,000 strokes, retained:

| Backend | ms | Times over 16.7 ms |
|---|---:|---:|
| skia | 9212 | 552 |
| skia-msaa4 | 475 | 28.4 |
| vello | 2834 | 170 |

Vello / Skia ratio 0.31. **Both above 16.7 ms: neither renderer carries this scene alone. Tile caching is needed either way; choose by `append`, `cold` and build complexity.**
