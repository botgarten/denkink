# Phase 5: a week of real use, and InfiniPaint

Fixed before the week and before InfiniPaint was started.

## The week

| # | What | Criterion |
|---|---|---|
| 1 | Drawings lost or damaged | none |
| 2 | Crashes and hangs | none. `~/Library/Logs/Strokes.log` and macOS's crash reports tell |
| 3 | Used without being asked to | on at least 5 of 7 days |
| 4 | Moments that felt slow | each one noted: what was done, roughly how full the drawing was |
| 5 | Things that were missed | each one noted when it happens, not collected at the end |

What is missed on two days or more comes before anything from the table below.

## The same five tasks in both apps

About 20 minutes, same trackpad or mouse. For each task: which one was better, and why.

1. Write three lines of notes by hand.
2. Sketch an idea with boxes, arrows and labels.
3. Zoom far into one corner, draw something there, and find the way back.
4. Move, enlarge and recolor a part of the sketch.
5. Quit, start again and go on.

Measured from outside, both with an empty and with a similar drawing: time to start, memory, and CPU
use while resting. Frame times and latency are not compared: only our app can log them.

## What InfiniPaint 0.6.3 has

From its readme, manual and source, not yet from use.

| | InfiniPaint | Strokes |
|---|---|---|
| Endless canvas and zoom | yes | yes |
| Undo, choosing, moving, turning, scaling | yes | yes |
| Trackpad as a drawing pad | not mentioned | yes |
| Saves on its own | no, asks when quitting | about a second after each change, daily copies |
| Eraser | yes, whole objects | yes, whole strokes (added after this comparison) |
| Copy and paste | yes | yes, also between drawings (added after this comparison) |
| Export as PNG or SVG | yes | PNG, and a picture on the clipboard (added after this comparison) |
| Pen pressure | yes | the engine has it, the app does not read it from a pen |
| Text, shapes, images | yes | no |
| Bookmarks, to find places again | yes | no |
| Layers | yes | no, left out of version 1 on purpose |
| Drawing together | yes | no |
| Platforms | Linux, macOS, Windows, Android, web | macOS |

## Results from outside

M1 Max. Both apps start with an empty canvas. The start has three rounds, in turns. "With a drawing" is
the small sketch from the tasks below, three times 8 s at rest.

| | InfiniPaint 0.6.3 | Strokes |
|---|---|---|
| Until the window is there | 445 to 491 ms | 310 to 338 ms, 602 ms the first time |
| CPU use at rest, empty, of one core | 22 % | 0.1 to 0.2 % |
| CPU use at rest, with a drawing | 27 % | 0 to 0.4 % |
| Memory, empty | 218 to 231 MB | 582 MB |
| Memory, with a drawing | 282 MB | 644 MB |

Up to 512 MB of ours is the tile cache.

## Size of the files

Strokes are rounded to 1/1,024 of their width when they are drawn or moved, or less. The file then holds
exactly that, as differences from point to point, compressed. Older files are read as before and become
small when they are saved next.

| Drawing | Version 1 | Version 2 | Write | Read |
|---|---|---|---|---|
| 208 strokes by hand | 240 kB | 46 kB | 1.3 ms | 0.4 ms |
| 9,630 strokes, most of them pasted copies | 28,398 kB | 1,650 kB | 86 ms | 31 ms |
| 20,000 generated strokes, not smoothed | 20,426 kB | 7,785 kB | 242 ms | 49 ms |

## The five tasks, by a program

Done once by Claude, which moved the pointer. It jumps from corner to corner and has no hand, so this
shows what works, not how it feels. The tasks by hand are still to be done.

| Task | InfiniPaint | Strokes |
|---|---|---|
| 1 Notes | the zigzag of a word became almost a flat line | every peak is there |
| 2 Sketch | corners cut off, boxes and arrow hard to recognize | corners and arrow as drawn |
| 3 Zoom in, draw, back | works, back at exactly the same view | the same |
| 4 Move, enlarge, recolor | works, any color. Colors are behind one more click | works, six colors, shown at once |
| 5 Quit and go on | asks whether to save. Starts empty, the file has to be opened | no question, starts with the same drawing and view |

The input of 1 and 2 was the same in both. InfiniPaint has a setting for its smoothing (Tablet, smoothing
sampling time), which was left as it comes. With slower movement by hand the difference may be smaller.
