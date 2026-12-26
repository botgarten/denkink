# Denkink beside InfiniPaint

InfiniPaint 0.6.3 is the app that is closest to Denkink. December 22, 2026, M1 Max. The table of
features is from its readme, manual and source, not from use. What Denkink has got since then is marked.

| | InfiniPaint | Denkink |
|---|---|---|
| Endless canvas and zoom | yes | yes |
| Undo, choosing, moving, turning, scaling | yes | yes |
| Trackpad as a drawing pad | not mentioned | yes |
| Saves on its own | no, asks when quitting | about a second after each change, daily copies |
| Eraser | yes, whole objects | yes, whole strokes (added after this comparison) |
| Copy and paste | yes | yes, also between drawings (added after this comparison) |
| Export as PNG or SVG | yes | PNG, PDF, SVG, and a picture on the clipboard (added after this comparison) |
| Pen pressure | yes | yes, from a pen or the trackpad (added) |
| Text, shapes, images | yes | yes (added) |
| Bookmarks, to find places again | yes | yes (added) |
| Layers | yes | yes (added) |
| Drawing together | yes | yes (added) |
| Platforms | Linux, macOS, Windows, Android, web | macOS, Android (added) |

## From outside

M1 Max. Both apps start with an empty canvas. The start has three rounds, in turns. "With a drawing" is
the small sketch from the tasks below, three times 8 s at rest.

| | InfiniPaint 0.6.3 | Denkink |
|---|---|---|
| Until the window is there | 445 to 491 ms | 310 to 338 ms, 602 ms the first time |
| CPU use at rest, empty, of one core | 22 % | 0.1 to 0.2 % |
| CPU use at rest, with a drawing | 27 % | 0 to 0.4 % |
| Memory, empty | 218 to 231 MB | 582 MB |
| Memory, with a drawing | 282 MB | 644 MB |

Frame times and latency are not compared: only our app can log them. Most of the memory of Denkink was the tile cache, which
was there as a whole from the start. It takes 99 MB with an empty drawing now, see [renderer.md](../renderer.md#memory).

## Five tasks, by a program

Done once by Claude, which moved the pointer. It jumps from corner to corner and has no hand, so this
shows what works, not how it feels. The tasks by hand are still to be done.

| Task | InfiniPaint | Denkink |
|---|---|---|
| 1 Notes | the zigzag of a word became almost a flat line | every peak is there |
| 2 Sketch | corners cut off, boxes and arrow hard to recognize | corners and arrow as drawn |
| 3 Zoom in, draw, back | works, back at exactly the same view | the same |
| 4 Move, enlarge, recolor | works, any color. Colors are behind one more click | works, six colors, shown at once |
| 5 Quit and go on | asks whether to save. Starts empty, the file has to be opened | no question, starts with the same drawing and view |

The input of 1 and 2 was the same in both. InfiniPaint has a setting for its smoothing (Tablet, smoothing
sampling time), which was left as it comes. With slower movement by hand the difference may be smaller.
