# Backends against each other

MacBookPro18,2 (Apple M1 Max, 24 GPU cores, 32 GB), macOS 27.2.1, git `7564b3b605`. 3 run(s), 2560 × 1600 px, seed 42.

- `skia-msaa4`: skia-safe 0.159.0, Skia milestone 159, Ganesh/Metal
- `vello`: vello_gpu 0.5.0, wgpu 30.0.2/Metal
- `vello-classic`: vello 0.12.1 with larger dynamic buffers, wgpu 30.0.2/Metal
- `capsule`: instanced segment quads, wgpu 30.0.2/Metal
- `null`: 0.1.0

Each cell: median / 95th percentile frame time in ms (median of the runs' medians, worst of the runs' 95th percentiles). Reference: 16.7 ms = 60 Hz, 8.3 ms = 120 Hz. ⚠ = the runs' medians differ by more than 10 %. 

## static

| Strokes | Mode | Visible | skia-msaa4 | vello | vello-classic | capsule | null | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 1000 | 3.76 / 4.07 | 30.4 / 30.9 | 3.85 / 3.90 | 1.29 / 1.35 | 0.00 / 0.00 | all / 98 / all / all / all |
| 1000 | retained | 1000 | 3.51 / 3.85 | 29.8 / 30.3 | 3.46 / 3.61 | 1.00 / 1.07 | 0.00 / 0.00 | all / 98 / all / all / all |
| 10000 | immediate | 10000 | 34.8 / 37.8 | 290 / 294 | 28.7 / 29.2 | 8.89 / 9.07 | 0.00 / 0.00 | 80 / 10 / 104 / all / all |
| 10000 | retained | 10000 | 31.6 / 35.2 | 291 / 297 | 24.2 / 24.7 | 6.09 / 6.21 | 0.00 / 0.00 | 92 / 10 / 122 / all / all |
| 100000 | immediate | 100000 | 488 / 507 | 2882 / 2895 | 226 / 227 | 103 / 104 | 0.00 / 0.00 | 6 / 6 / 12 / 26 / all |
| 100000 | retained | 100000 | 460 / 508 | 2855 / 2897 | 213 / 215 | 78.6 / 80.8 | 0.00 / 0.00 | 6 / 6 / 14 / 38 / all |

## pan

| Strokes | Mode | Visible | skia-msaa4 | vello | vello-classic | capsule | null | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 92–144 | 0.79 / 2.15 | 6.35 / 7.16 | 2.03 / 2.17 | 0.61 / 0.69 | 0.00 / 0.00 | all / 482 / all / all / all |
| 1000 | retained | 92–144 | 0.76 / 2.02 | 6.33 / 7.09 | 1.98 / 2.13 | 0.59 / 0.64 | 0.00 / 0.00 | all / 484 / all / all / all |
| 10000 | immediate | 1085–1420 | 5.07 / 5.52 | 58.2 / 63.2 | 6.72 / 7.26 | 2.78 / 2.94 | 0.00 / 0.00 ⚠ | 364 / 48 / 432 / all / all |
| 10000 | retained | 1083–1416 | 4.78 / 5.20 | 58.2 / 63.1 | 6.37 / 6.86 | 2.40 / 2.53 | 0.00 / 0.00 | 396 / 48 / 458 / all / all |
| 100000 | immediate | 10503–13539 | 48.3 / 52.3 | 533 / 563 | 48.5 / 51.1 | 23.3 / 24.9 | 0.00 / 0.00 | 56 / 20 / 58 / 128 / all |
| 100000 | retained | 10486–13565 | 45.3 / 48.6 | 526 / 554 | 43.7 / 45.6 | 19.4 / 20.4 | 0.00 / 0.00 ⚠ | 60 / 20 / 66 / 158 / all |

## zoom

| Strokes | Mode | Visible | skia-msaa4 | vello | vello-classic | capsule | null | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 11–1000 | 1.54 / 3.75 | 14.4 / 29.9 | 2.51 / 5.05 | 0.88 / 1.26 | 0.00 / 0.00 | 1028 / 228 / 660 / all / all |
| 1000 | retained | 11–1000 | 1.44 / 3.50 | 14.2 / 29.2 | 2.38 / 4.22 | 0.75 / 0.98 | 0.00 / 0.00 | 812 / 236 / all / all / all |
| 10000 | immediate | 154–10000 | 13.2 / 36.4 | 141 / 285 | 13.2 / 37.3 | 4.75 / 8.66 | 0.00 / 0.00 | 230 / 40 / 212 / 566 / all |
| 10000 | retained | 154–10000 | 12.3 / 33.7 | 142 / 286 | 11.3 / 32.4 | 3.63 / 5.98 | 0.00 / 0.00 | 228 / 40 / 234 / 766 / all |
| 100000 | immediate | 1761–100000 | 162 / 475 | 1354 / 2887 | 106 / 233 | 41.3 / 114 | 0.00 / 0.00 | 20 / 20 / 20 / 34 / all |
| 100000 | retained | 1761–100000 | 154 / 459 | 1344 / 2871 | 93.2 / 223 | 33.9 / 90.0 ⚠ | 0.00 / 0.00 ⚠ | 20 / 20 / 20 / 42 / all |

## zoomed-out

| Strokes | Mode | Visible | skia-msaa4 | vello | vello-classic | capsule | null | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1000 | immediate | 1000 | 3.52 / 3.87 | 18.4 / 18.7 | 5.70 / 6.42 | 1.06 / 1.14 | 0.00 / 0.00 | all / 162 / all / all / all |
| 1000 | retained | 1000 | 3.30 / 3.85 | 18.2 / 18.6 | 5.26 / 5.91 | 0.77 / 0.85 | 0.00 / 0.00 | all / 164 / all / all / all |
| 10000 | immediate | 10000 | 33.9 / 37.5 | 177 / 184 | 40.3 / 57.3 | 6.90 / 7.41 | 0.00 / 0.00 | 86 / 16 / 60 / all / all |
| 10000 | retained | 10000 | 30.2 / 36.2 | 177 / 178 | 35.5 / 51.6 | 4.13 / 4.73 | 0.00 / 0.00 | 94 / 16 / 78 / all / all |
| 100000 | immediate | 100000 | 446 / 482 | 1764 / 1771 | 348 / 438 | 62.6 / 67.9 | 0.00 / 0.00 | 6 / 6 / 8 / 48 / all |
| 100000 | retained | 100000 | 421 / 483 | 1742 / 1783 | 333 / 406 | 38.8 / 44.7 | 0.00 / 0.00 | 6 / 6 / 8 / 78 / all |

## append

| Strokes | Mode | Visible | skia-msaa4 | vello | vello-classic | capsule | null | Frames |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1000 | retained | 1001–1004 | 3.51 / 3.60 | 29.8 / 30.4 | 3.47 / 3.57 | 1.02 / 1.09 | 0.00 / 0.00 | 496 / 100 / all / all / all |
| 10000 | retained | 10001–10003 | 32.0 / 36.3 | 290 / 296 | 24.2 / 24.5 | 6.11 / 6.21 | 0.00 / 0.00 | 90 / 10 / 122 / 466 / all |
| 100000 | retained | 100001–100003 | 463 / 505 | 2854 / 2929 | 213 / 217 | 78.5 / 79.9 | 0.00 / 0.00 | 6 / 6 / 14 / 38 / all |

## zoom by scale

100000 strokes, retained, median frame time in ms.

| Zoom | skia-msaa4 | vello | vello-classic | capsule |
|---|---:|---:|---:|---:|
| 1/16–1/8× | 421 | 1739 | 317 | 40.4 |
| 1/8–1/4× | 420 | 1818 | 221 | 60.2 |
| 1/4–1/2× | 436 | 2014 | 186 | 80.6 |
| 1/2–1× | 437 | 2400 | 192 | 90.0 |
| 1–2× | 453 | 2871 | 213 | 47.7 |
| 2–4× | 155 | 1344 | 93.2 | 26.9 |
| 4–8× | 49.7 | 554 | 46.0 | 16.2 |
| 8–16× | 25.4 | 246 | 28.1 | 12.5 |
| 16–32× | 15.5 | 123 | 25.1 | 11.0 |
| 32–64× | 12.2 | 71.9 | 26.7 | 10.3 |

## Where the time goes

Medians in ms: CPU encode / CPU submit / waiting for the GPU. Scenes = most scenes one frame had to be split into.

| Scenario | Strokes | Mode | Backend | Encode | Submit | Wait | Scenes | p99 | Max |
|---|---:|---|---|---:|---:|---:|---:|---:|---:|
| append | 1000 | retained | capsule | 0.03 | 0.02 | 0.96 | 1 | 1.13 | 1.28 |
| append | 1000 | retained | skia-msaa4 | 0.47 | 1.63 | 1.41 | 1 | 4.42 | 4.90 |
| append | 1000 | retained | vello | 27.2 | 0.61 | 1.99 | 1 | 31.3 | 31.4 |
| append | 1000 | retained | vello-classic | 0.08 | 0.39 | 3.01 | 1 | 3.68 | 7.54 |
| append | 10000 | retained | capsule | 0.04 | 0.02 | 6.04 | 1 | 6.30 | 12.8 |
| append | 10000 | retained | skia-msaa4 | 4.75 | 17.2 | 10.2 | 1 | 38.8 | 38.8 |
| append | 10000 | retained | vello | 281 | 6.99 | 3.51 | 2 | 296 | 296 |
| append | 10000 | retained | vello-classic | 0.80 | 2.11 | 21.3 | 1 | 25.1 | 33.5 |
| append | 100000 | retained | capsule | 0.13 | 0.04 | 78.4 | 1 | 93.2 | 93.2 |
| append | 100000 | retained | skia-msaa4 | 55.6 | 288 | 120 | 1 | 505 | 505 |
| append | 100000 | retained | vello | 2785 | 62.9 | 5.72 | 13 | 2929 | 2929 |
| append | 100000 | retained | vello-classic | 9.32 | 18.7 | 185 | 4 | 217 | 217 |
| pan | 1000 | immediate | capsule | 0.07 | 0.02 | 0.52 | 1 | 0.73 | 0.78 |
| pan | 1000 | immediate | skia-msaa4 | 0.07 | 0.21 | 0.50 | 1 | 2.62 | 6.48 |
| pan | 1000 | immediate | vello | 4.68 | 0.36 | 1.31 | 1 | 7.34 | 7.40 |
| pan | 1000 | immediate | vello-classic | 0.07 | 0.22 | 1.74 | 1 | 2.30 | 6.44 |
| pan | 1000 | retained | capsule | 0.02 | 0.03 | 0.54 | 1 | 0.71 | 1.88 |
| pan | 1000 | retained | skia-msaa4 | 0.05 | 0.21 | 0.50 | 1 | 3.30 | 6.57 |
| pan | 1000 | retained | vello | 4.68 | 0.35 | 1.30 | 1 | 7.26 | 7.54 |
| pan | 1000 | retained | vello-classic | 0.02 | 0.22 | 1.74 | 1 | 2.21 | 3.83 |
| pan | 10000 | immediate | capsule | 0.48 | 0.02 | 2.27 | 1 | 3.01 | 9.28 |
| pan | 10000 | immediate | skia-msaa4 | 0.78 | 2.06 | 2.24 | 1 | 5.57 | 5.62 |
| pan | 10000 | immediate | vello | 49.7 | 3.44 | 4.89 | 1 | 63.8 | 63.8 |
| pan | 10000 | immediate | vello-classic | 0.73 | 0.45 | 5.55 | 1 | 7.40 | 7.82 |
| pan | 10000 | retained | capsule | 0.03 | 0.11 | 2.26 | 1 | 2.62 | 7.43 |
| pan | 10000 | retained | skia-msaa4 | 0.46 | 2.09 | 2.23 | 1 | 5.34 | 5.68 |
| pan | 10000 | retained | vello | 49.8 | 3.46 | 4.72 | 1 | 63.8 | 63.8 |
| pan | 10000 | retained | vello-classic | 0.28 | 0.48 | 5.62 | 1 | 6.99 | 8.24 |
| pan | 100000 | immediate | capsule | 4.32 | 0.06 | 18.9 | 1 | 26.9 | 29.2 |
| pan | 100000 | immediate | skia-msaa4 | 8.92 | 21.6 | 17.8 | 1 | 57.1 | 57.1 |
| pan | 100000 | immediate | vello | 497 | 32.6 | 2.52 | 5 | 565 | 565 |
| pan | 100000 | immediate | vello-classic | 8.28 | 2.71 | 37.5 | 1 | 54.2 | 54.2 |
| pan | 100000 | retained | capsule | 0.10 | 0.87 | 18.4 | 1 | 27.4 | 37.4 |
| pan | 100000 | retained | skia-msaa4 | 4.83 | 22.5 | 17.9 | 1 | 49.2 | 49.2 |
| pan | 100000 | retained | vello | 489 | 32.3 | 2.50 | 5 | 560 | 560 |
| pan | 100000 | retained | vello-classic | 3.43 | 2.69 | 37.5 | 1 | 49.6 | 49.6 |
| static | 1000 | immediate | capsule | 0.28 | 0.02 | 0.99 | 1 | 1.45 | 3.09 |
| static | 1000 | immediate | skia-msaa4 | 0.69 | 1.68 | 1.39 | 1 | 4.81 | 5.43 |
| static | 1000 | immediate | vello | 27.7 | 0.71 | 2.03 | 1 | 33.5 | 33.5 |
| static | 1000 | immediate | vello-classic | 0.52 | 0.36 | 2.96 | 1 | 3.97 | 4.06 |
| static | 1000 | retained | capsule | 0.02 | 0.02 | 0.95 | 1 | 1.12 | 1.24 |
| static | 1000 | retained | skia-msaa4 | 0.47 | 1.63 | 1.41 | 1 | 4.73 | 5.19 |
| static | 1000 | retained | vello | 27.2 | 0.61 | 1.89 | 1 | 30.4 | 30.4 |
| static | 1000 | retained | vello-classic | 0.07 | 0.38 | 2.99 | 1 | 3.78 | 5.43 |
| static | 10000 | immediate | capsule | 2.36 | 0.06 | 6.46 | 1 | 9.18 | 18.2 |
| static | 10000 | immediate | skia-msaa4 | 7.17 | 17.3 | 10.4 | 1 | 45.4 | 45.4 |
| static | 10000 | immediate | vello | 281 | 6.80 | 3.48 | 2 | 294 | 294 |
| static | 10000 | immediate | vello-classic | 5.28 | 2.13 | 21.3 | 1 | 29.4 | 31.0 |
| static | 10000 | retained | capsule | 0.03 | 0.02 | 6.03 | 1 | 6.51 | 13.7 |
| static | 10000 | retained | skia-msaa4 | 4.74 | 17.1 | 9.71 | 1 | 36.2 | 36.2 |
| static | 10000 | retained | vello | 280 | 7.06 | 3.46 | 2 | 297 | 297 |
| static | 10000 | retained | vello-classic | 0.79 | 2.11 | 21.3 | 1 | 24.8 | 25.2 |
| static | 100000 | immediate | capsule | 21.0 | 0.09 | 82.1 | 1 | 109 | 109 |
| static | 100000 | immediate | skia-msaa4 | 74.0 | 284 | 118 | 1 | 507 | 507 |
| static | 100000 | immediate | vello | 2816 | 65.3 | 4.50 | 13 | 2895 | 2895 |
| static | 100000 | immediate | vello-classic | 55.5 | 17.8 | 152 | 4 | 227 | 227 |
| static | 100000 | retained | capsule | 0.13 | 0.04 | 78.4 | 1 | 82.9 | 82.9 |
| static | 100000 | retained | skia-msaa4 | 48.8 | 289 | 120 | 1 | 508 | 508 |
| static | 100000 | retained | vello | 2783 | 62.8 | 5.63 | 13 | 2897 | 2897 |
| static | 100000 | retained | vello-classic | 9.32 | 18.6 | 185 | 4 | 215 | 215 |
| zoom | 1000 | immediate | capsule | 0.14 | 0.02 | 0.71 | 1 | 1.29 | 3.72 |
| zoom | 1000 | immediate | skia-msaa4 | 0.24 | 0.61 | 0.67 | 1 | 5.01 | 5.95 |
| zoom | 1000 | immediate | vello | 12.1 | 0.17 | 1.19 | 1 | 31.4 | 33.8 |
| zoom | 1000 | immediate | vello-classic | 0.20 | 0.27 | 2.06 | 1 | 7.71 | 9.31 |
| zoom | 1000 | retained | capsule | 0.02 | 0.02 | 0.70 | 1 | 1.01 | 3.41 |
| zoom | 1000 | retained | skia-msaa4 | 0.16 | 0.60 | 0.68 | 1 | 5.21 | 6.02 |
| zoom | 1000 | retained | vello | 12.0 | 0.20 | 1.13 | 1 | 30.5 | 30.8 |
| zoom | 1000 | retained | vello-classic | 0.05 | 0.28 | 2.06 | 1 | 4.97 | 6.42 |
| zoom | 10000 | immediate | capsule | 1.12 | 0.04 | 3.64 | 1 | 9.03 | 17.0 |
| zoom | 10000 | immediate | skia-msaa4 | 2.59 | 6.34 | 4.27 | 1 | 39.3 | 41.9 |
| zoom | 10000 | immediate | vello | 129 | 1.61 | 3.04 | 2 | 292 | 292 |
| zoom | 10000 | immediate | vello-classic | 2.16 | 1.01 | 10.0 | 1 | 49.3 | 51.5 |
| zoom | 10000 | retained | capsule | 0.03 | 0.03 | 3.50 | 1 | 6.20 | 11.6 |
| zoom | 10000 | retained | skia-msaa4 | 1.60 | 6.44 | 4.23 | 1 | 35.3 | 37.9 |
| zoom | 10000 | retained | vello | 129 | 1.64 | 3.52 | 2 | 293 | 293 |
| zoom | 10000 | retained | vello-classic | 0.57 | 1.03 | 9.78 | 1 | 38.5 | 47.1 |
| zoom | 100000 | immediate | capsule | 8.28 | 0.08 | 33.1 | 1 | 118 | 118 |
| zoom | 100000 | immediate | skia-msaa4 | 28.1 | 81.7 | 51.2 | 1 | 490 | 490 |
| zoom | 100000 | immediate | vello | 1291 | 17.2 | 4.55 | 13 | 2893 | 2893 |
| zoom | 100000 | immediate | vello-classic | 22.7 | 7.34 | 75.1 | 4 | 389 | 389 |
| zoom | 100000 | retained | capsule | 0.11 | 0.18 | 31.7 | 1 | 95.8 | 95.8 |
| zoom | 100000 | retained | skia-msaa4 | 17.0 | 84.6 | 49.8 | 1 | 464 | 464 |
| zoom | 100000 | retained | vello | 1281 | 17.0 | 4.99 | 13 | 2889 | 2889 |
| zoom | 100000 | retained | vello-classic | 6.00 | 7.18 | 79.9 | 4 | 323 | 323 |
| zoomed-out | 1000 | immediate | capsule | 0.28 | 0.02 | 0.75 | 1 | 1.23 | 5.50 |
| zoomed-out | 1000 | immediate | skia-msaa4 | 0.68 | 1.67 | 1.17 | 1 | 4.59 | 4.95 |
| zoomed-out | 1000 | immediate | vello | 17.2 | 0.08 | 1.12 | 1 | 21.6 | 22.0 |
| zoomed-out | 1000 | immediate | vello-classic | 0.52 | 0.39 | 4.79 | 1 | 8.32 | 9.84 |
| zoomed-out | 1000 | retained | capsule | 0.02 | 0.02 | 0.73 | 1 | 1.03 | 4.60 |
| zoomed-out | 1000 | retained | skia-msaa4 | 0.47 | 1.64 | 1.18 | 1 | 4.48 | 4.74 |
| zoomed-out | 1000 | retained | vello | 17.0 | 0.11 | 1.05 | 1 | 18.8 | 19.0 |
| zoomed-out | 1000 | retained | vello-classic | 0.08 | 0.39 | 4.79 | 1 | 6.31 | 7.03 |
| zoomed-out | 10000 | immediate | capsule | 2.35 | 0.06 | 4.49 | 1 | 7.70 | 16.4 |
| zoomed-out | 10000 | immediate | skia-msaa4 | 7.19 | 17.5 | 9.12 | 1 | 42.0 | 42.0 |
| zoomed-out | 10000 | immediate | vello | 173 | 0.59 | 3.34 | 1 | 184 | 184 |
| zoomed-out | 10000 | immediate | vello-classic | 5.29 | 2.33 | 32.6 | 1 | 61.8 | 61.8 |
| zoomed-out | 10000 | retained | capsule | 0.03 | 0.02 | 4.08 | 1 | 4.89 | 15.4 |
| zoomed-out | 10000 | retained | skia-msaa4 | 4.76 | 17.2 | 8.21 | 1 | 37.9 | 37.9 |
| zoomed-out | 10000 | retained | vello | 173 | 0.62 | 3.43 | 1 | 178 | 178 |
| zoomed-out | 10000 | retained | vello-classic | 0.81 | 2.25 | 32.4 | 1 | 55.0 | 55.0 |
| zoomed-out | 100000 | immediate | capsule | 20.7 | 0.08 | 41.7 | 1 | 68.5 | 68.5 |
| zoomed-out | 100000 | immediate | skia-msaa4 | 75.0 | 288 | 82.4 | 1 | 482 | 482 |
| zoomed-out | 100000 | immediate | vello | 1735 | 6.34 | 23.8 | 1 | 1771 | 1771 |
| zoomed-out | 100000 | immediate | vello-classic | 55.4 | 19.6 | 274 | 4 | 438 | 438 |
| zoomed-out | 100000 | retained | capsule | 0.11 | 0.02 | 38.6 | 1 | 45.3 | 45.3 |
| zoomed-out | 100000 | retained | skia-msaa4 | 50.1 | 286 | 83.7 | 1 | 483 | 483 |
| zoomed-out | 100000 | retained | vello | 1711 | 6.44 | 22.4 | 1 | 1783 | 1783 |
| zoomed-out | 100000 | retained | vello-classic | 10.0 | 19.6 | 304 | 4 | 406 | 406 |

## Loading in retained mode

Memory growth is the largest of the runs: later runs reuse memory the first one freed, so they show almost none.

| Strokes | Backend | load() ms | Memory growth MB |
|---:|---|---:|---:|
| 1000 | capsule | 1.15 | 1.56 |
| 1000 | skia-msaa4 | 1.40 | 0.00 |
| 1000 | vello | 4.39 | 7.98 |
| 1000 | vello-classic | 5.54 | 1.84 |
| 10000 | capsule | 2.51 | 15.1 |
| 10000 | skia-msaa4 | 11.1 | 0.02 |
| 10000 | vello | 19.8 | 72.7 |
| 10000 | vello-classic | 15.3 | 17.0 |
| 100000 | capsule | 26.9 | 305 |
| 100000 | skia-msaa4 | 29.1 | 143 |
| 100000 | vello | 93.4 | 810 |
| 100000 | vello-classic | 130 | 214 |

## cold

Process start to first finished frame, `static`. Medians in ms, worst launch in brackets. Peak memory after 3 frames; the footprint includes GPU allocations.

| Strokes | Mode | Backend | Launches | Total | of which dataset | init() | load() | First frame | Peak footprint MB | Peak RSS MB |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 10000 | retained | capsule | 10 | 122 (123) | 62.3 | 11.4 | 3.78 | 37.5 | 515 | 67.6 |
| 10000 | retained | skia-msaa4 | 10 | 210 (218) | 62.3 | 43.7 | 3.10 | 95.1 | 419 | 133 |
| 10000 | retained | vello | 10 | 408 (414) | 62.3 | 19.0 | 8.46 | 311 | 515 | 356 |
| 10000 | retained | vello-classic | 10 | 161 (165) | 62.1 | 24.7 | 12.7 | 54.2 | 801 | 116 |
| 100000 | retained | capsule | 2 | 952 (953) | 627 | 11.9 | 34.2 | 268 | 1075 | 451 |
| 100000 | retained | skia-msaa4 | 2 | 1596 (1600) | 626 | 44.2 | 31.1 | 884 | 1787 | 1158 |
| 100000 | retained | vello | 2 | 3644 (3648) | 627 | 19.4 | 85.4 | 2902 | 1400 | 1198 |
| 100000 | retained | vello-classic | 2 | 1055 (1056) | 624 | 25.2 | 130 | 264 | 2464 | 634 |

## Decision

Worse 95th percentile of `pan` and `zoom`, 100,000 strokes, retained:

| Backend | ms | Times over 16.7 ms |
|---|---:|---:|
| skia-msaa4 | 459 | 27.5 |
| vello | 2871 | 172 |
| vello-classic | 223 | 13.3 |
| capsule | 90.0 | 5.39 |

## Where the capsule renderer runs

It needs a GPU with Metal, Vulkan, DirectX 12 or WebGPU. It has only been run on the M1 Max of this report. For the other platforms, only the shader translation was checked, with the compilers of `rune` (`rune-wgsl`) and `wgpu` (naga 30.0.2).

| Platform | API in rune | Checked |
|---|---|---|
| macOS | Metal | Ran through `wgpu`. rune's output compiles with Apple's compiler. |
| iOS | Metal | rune's output compiles with Apple's compiler for iOS. Not run. |
| Linux | Vulkan | rune's SPIR-V passes `spirv-val` for Vulkan 1.1. Not run. |
| Android | Vulkan | Same SPIR-V as Linux. Not run. |
| Windows | DirectX 12 | rune's HLSL passes glslang's HLSL front end. Not compiled with Microsoft's compiler, not run. |
| Browser | WebGPU | Validates without optional capabilities. Not run. |

It does not run on:

- Android devices without usable Vulkan. rune uses only Vulkan there. OpenGL ES would not be a safe fallback either: it allows GPUs without storage buffers in the vertex shader, which this renderer needs.
- Browsers without WebGPU. rune has removed its WebGL2 renderer.
- PCs without DirectX 12 or Vulkan.

These need a separate fallback, such as a simple CPU renderer.

Limits to plan for:

- **Speed:** the times in this report hold for the M1 Max only. Phone GPUs are much weaker, so simplified strokes for small zoom levels and tile caching matter more there. No phone was measured.
- **Memory:** the points of 100,000 strokes take 100 MB. WebGPU's default limit of 128 MiB per storage buffer is reached at about 134,000 strokes of this length. Beyond that the points must be split over several buffers.

The shader was changed after this measurement: rune's Metal translator does not know `unpack4x8unorm`, so the color is now unpacked by hand. The correctness check still passes with the same differences. The times were not measured again.
