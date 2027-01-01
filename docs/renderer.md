# The renderer

`crates/bench-core` has strokes, curves and coordinates, `crates/backend-capsule` draws them. The app builds the same sources
against Rune's graphics layer instead of `wgpu`, see `app/renderer/`. How fast it is and how that was measured is in
[benchmarks](benchmarks/README.md).

- **A stroke is a row of capsules:** one quad with a small shader for each segment, instanced. Width can vary along it. A
  translucent stroke writes its largest coverage first and is then blended once, so it does not cover itself.
- **Levels of detail:** curves are flattened to 0.25 px for each octave of zoom, on worker threads.
  Levels are kept, because building them again stalls frames.
- **Tiles:** 512 px each, rendered in portions that fit into a frame: 4 ms while something moves, up to 7 ms at rest. How long
  a tile will take is estimated from its lines and the pixels they cover, corrected by what earlier frames took.
- **Dropping** never shows half of it: the visible picture is copied once and stays, the strokes go into the document in
  portions of 2 ms, and everything changes in one frame.
- **What others change** goes through `TileRenderer::take_in`, which ends no selection and no live stroke. There are 16
  places for strokes that others are drawing, and six for what they hold in their hand.

## Zoom without a limit

- Every 10 doublings there is a new level of worlds, cells of 16,384 units with coordinates of their own.
  Where a world lies is a whole number of any size, so there is no deepest one.
- A world shows its own strokes and copies of the others near it. Finer strokes are copied one level up;
  two levels up they are smaller than anything visible. Coarser ones are cut to the surroundings.
- A stroke that is very wide in a world is replaced there by narrow strokes along its edge and wide ones
  inside. So the shader never computes with large distances.
- A world that nobody looks at hears of changes only when it is entered, and then only of how they ended. Strokes that come soon can be made
  ready before (`make_ready`): until `replace` brings them, they are like some that were deleted.
- The world changes at 256x going in and at 1/8x (1/64x at the top) going out.
- All of depth 1x to 256x is one world, as before.

Limits: a stroke can be moved only at the depth where it was drawn, deleting works from any depth. Worlds are never freed. While
a stroke is being drawn, the zoom stays between 1/64x and 4,096x of the current world.

## Memory

Tiles take only what they need:

- Paper without anything on it takes no memory.
- Memory comes in blocks of 16 MB when tiles need it, and goes back once nobody has looked at them for a while: 10 seconds
  for other zooms, a minute for places beside the view, five minutes for some coarser zooms that stand in when one zooms out,
  and since December 26 also for views that one has rested on. Tiles that were only passed by go first. A window that
  rests does that as well.
- The most is a 64th of the memory of the computer, but enough for three times the view, and never more than 512 MB.

| Window of 1280 x 800 points, memory | 512 MB from the start | Now |
|---|---:|---:|
| Empty | 609 MB | 99 MB |
| 1,000 strokes | 618 MB | 130 MB |
| 100,000 strokes, close together | 1,290 MB | 695 MB |

With 100,000 strokes, three runs each in turns: panning takes 3.4 ms for a frame at the median and 6.4 to 7.5 ms at the 99th
percentile before and after, zooming 2.1 to 2.5 ms and 8.3 to 8.6 ms. After zooming the picture is sharp after 93 ms before
and 95 ms after. With 128 MB, as a Mac with 8 GB would have, frames take as long, and it is sharp after 122 ms. That was
measured on the same M1 Max, not on a small Mac. While one zooms a lot in such a drawing, tiles still take up to the most.

## Never a hole in the picture

Each frame of flights between eight places, and of zooming by hand 16,000 times closer and back, was compared with what should
have been there. It is wrong in 2.5 % of the pixels at the most, in single frames. Before there were sketches, it was up to all
of the window: white for 0.2 s, and white corners while zooming out.

- **Where there is no tile, a sketch is seen.** The whole view is drawn at once, 4, 8 or 16 times smaller, whatever takes
  less than 2 ms. It is blurred for a moment, and tiles come above it. As long as the view rests it is not drawn again.
- **Light that is the same everywhere is an area.** The compact format of coarse lines ends at 130 million units, and the
  light of what was drawn far above is wider. So it got lost, and the color of everything below changed from one depth to
  the next. From 512 times the reach of a world on, light differs by less than one step of 255 in there, and is one color.

64 views, from the eight places to 16,000 times closer, look as before.

## The way to a far place

A flight shows the real way. Between views that are more than two depths apart there is none that numbers could hold, and
nobody can follow one in which what is seen doubles more than twelve times within 0.38 s. So there it warps, for 0.62 s:

- The renderer keeps a picture of what is seen (`TileRenderer::warp`), and the view is at its end at once. So that gets
  sharp while it is still hidden.
- `warp.wgsl` shows what a real way would: the deeper view lies small in the middle of the other one. On the way in, it grows
  out of a round opening there, faster and faster, while what was seen rushes past on all sides. On the way out, what was
  seen becomes a point in the middle, and the other view closes around it, quickly at first, and then it floats.
- The streaks are what has been drawn. Fine lines rush by, outwards or into the middle, so empty paper moves as well.
- While it goes fast, both are computed at half the size, on a phone at a third. What that costs is missing for tiles.
- It begins with exactly what was seen and ends with exactly what comes. Whoever does anything but move the pointer ends it.
- If the system is set to reduce motion, the list of places has a switch, "Fly between places". It is on at first. Turned off,
  the views only give way to each other, for 0.24 s, also where one would fly.

| Time for a frame | Median | In the middle |
|---|---:|---:|
| M1 Max, 3456 x 2160 | 3 to 4 ms | 3 to 6 ms |
| POCO F8 Pro, 1156 x 2510 | 5 ms | 4 to 7 ms, single ones up to 11 ms |

## Light from far above

Jumping between places of a drawing with 134 glowing strokes had become slow: frames of up to 80 ms on the way, and
the picture was complete only up to 0.75 s after the arrival. The memory was not the reason. Deep in a drawing, the light
of a stroke that was drawn far above is up to a billion times as wide as the window, and had up to 16,289 lines, each of
which covered every pixel. Besides, that was not in the estimate of what a tile costs, so frames got too full.

- The lines of light may be beside the real ones by 1.5 % of its radius. That leaves some dozens of them.
- Each of them counts in the estimate with what it covers.

| Eight places one after the other, 3456 x 2160 pixels | Before | Now |
|---|---:|---:|
| Sharp after the arrival, first visit | 0.03 to 0.75 s | 0.03 to 0.25 s |
| Sharp after the arrival, second visit | 0.03 to 0.75 s | at once |
| Longest frame, second visit | 10 to 75 ms | 7 to 20 ms |
| Frames over 8.3 ms, second visit, all places | 80 | 8 |

The pictures of the eight places differ from those before by more than 2 of 255 in 2 % of the pixels at the most, and by
more than 5 in 0.003 %. Entering a depth for the first time still takes up to 75 ms once, for the copies of its strokes.

## Fill and light

Speed before and after, 480 frames of zooming and panning, M1 Max:

| | CPU p50 / p99 before | after | GPU and CPU p99 before | after |
|---|---|---|---|---|
| 20,000 strokes, zoom | 0.29 / 2.44 ms | 0.28 / 2.56 ms | 7.75 ms | 7.71 ms |
| 20,000 strokes, pan | 0.30 / 1.60 ms | 0.30 / 1.75 ms | 7.27 ms | 6.14 ms |
| 100,000 strokes, zoom | 1.07 / 3.09 ms | 1.08 / 3.07 ms | 8.84 ms | 8.73 ms |
| 100,000 strokes, pan | 1.12 / 3.18 ms | 1.16 / 3.15 ms | 9.10 ms | 8.55 ms |
| 20,000 strokes, zoom, squares on dark paper | | 0.31 / 2.59 ms | | 7.65 ms |

At rest the app uses 0.1 to 0.2 % of one core, as before.

Shapes and light, 3,000 filled shapes and 3,000 glowing lines, zoomed and panned, against the same ones
without either: p50 0.32 and 0.32 ms, p99 3.3 and 1.9 ms per frame, CPU and GPU. Without them, nothing in
the table above has changed beyond what differs from run to run.

## Faults worth remembering

- Metal compiles shaders with fast math and reordered the sum that keeps positions precise. An XOR with a uniform that is
  always 0 keeps the order.
- A shader function named `quad`, which Metal reserves, and derived binding layouts left strokes out, with next to no message. So
  checks compare pictures.
- macOS takes memory away from the GPU that nothing has used for about a second. The renderer reads 4 bytes of every large
  buffer several times per second, for up to 10 s after the last frame.
- Curves swing out beyond their points. The boxes used for culling have to include that.
