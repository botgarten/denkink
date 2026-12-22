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
| Export as PNG or SVG | yes | PNG, PDF, SVG, and a picture on the clipboard (added after this comparison) |
| Pen pressure | yes | yes, from a pen or the trackpad (added) |
| Text, shapes, images | yes | yes (added) |
| Bookmarks, to find places again | yes | yes (added) |
| Layers | yes | yes (added) |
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

## What was added after that

| What | How it works |
|---|---|
| Show everything, actual size | F and 0. The view flies there, except across more than two depths |
| Places | K, and ← → fly from one to the next at any time. Kept in the drawing |
| All drawings | G. Small pictures, other names, the trash |
| Text | W. Letters are single strokes with round ends, so they are sharp at any zoom. Latin, Greek in part, Cyrillic |
| Emojis | In texts, drawn by the system as small pictures. They move, turn and go with their text |
| Hand | D. Corners and edges of straight shapes move alone, and a rectangle pulled at an edge stays one. Curves give way like a wire. Inside of a shape, on texts and images, or with ⇧ it moves the whole thing, on the ends of an arrow it aims anew, and beside everything it moves the canvas |
| Images | From files, the clipboard and other apps |
| Shapes | Resting at the end of a stroke makes a line, rectangle, triangle, circle or ellipse |
| Arrows | A. They hold on to what they point at |
| Marker | M. Lies below ink and above images |
| Any color, pipette | In the panel of the brush, I |
| Erasing parts | In the panel of the eraser, with three sizes. A text goes as a whole. An image goes if nothing drawn on it was hit |
| Pressure | In the panel of the pen. Without a sensor, as when a finger draws on the trackpad, quick lines get thinner |
| Groups, locking, front and back | For what is chosen |
| Choosing | The line is smoothed like one of the pen and shown as walking dashes, then a tinted frame with round handles. ⇧ adds, ⌥ takes away, arrow keys move by 1 pt, with ⇧ by 10 |
| Settings of a tool, menu, paper, colors | Close when the pointer has been over the canvas for 1.5 s |
| Layers | L |
| Search | ⌘F, over texts, places and layers. Forgives wrong, missing and swapped letters, accents and capitals. ↑↓ fly from find to find, ↩ stays there, Esc goes back. 5,000 texts take 1 to 11 ms |
| Lists with keys alone | In both lists: ↑↓ choose, ⌥↑↓ sort, ↩ name, ⌫ delete, + add. Space hides a layer, ⇧↩ puts what is chosen into it, 1 to 9 fly to a place. ⇧K and ⇧L add without opening the list first. Names are kept as they are typed |
| Dark paper, dots, lines, squares | N, and P for the pattern. Pictures always have white paper |
| PDF and SVG | Export |

The file is version 3 now. Versions 1 and 2 can still be read.

Speed before and after, 480 frames of zooming and panning, M1 Max:

| | CPU p50 / p99 before | after | GPU and CPU p99 before | after |
|---|---|---|---|---|
| 20,000 strokes, zoom | 0.29 / 2.44 ms | 0.28 / 2.56 ms | 7.75 ms | 7.71 ms |
| 20,000 strokes, pan | 0.30 / 1.60 ms | 0.30 / 1.75 ms | 7.27 ms | 6.14 ms |
| 100,000 strokes, zoom | 1.07 / 3.09 ms | 1.08 / 3.07 ms | 8.84 ms | 8.73 ms |
| 100,000 strokes, pan | 1.12 / 3.18 ms | 1.16 / 3.15 ms | 9.10 ms | 8.55 ms |
| 20,000 strokes, zoom, squares on dark paper | | 0.31 / 2.59 ms | | 7.65 ms |

At rest the app uses 0.1 to 0.2 % of one core, as before.

### What the first use by hand found

The first version of all this froze and showed wrong pictures. `app/src/trial.rs` uses the app at random
since then: it draws, erases, moves, zooms, changes layers and undoes, and compares the window with a
fresh drawing of the same document, and the document with what undo and redo must lead to.

| What was wrong | Why |
|---|---|
| Actual size froze the app, and parts of the picture stayed old or empty | Lines without handles got an endless handle at another depth. The window, or the threads that prepare curves, never came to an end |
| A drawing with something far out never opened | The search grid grew with the distance |
| Lines far out had steps | Depth 0 was the only one with a single world. Now lines are as fine 10^12 screens away |
| Showing a layer took 2.9 s | All strokes were made anew. Now they are used again: 0.02 to 0.05 s |
| Opening took 2.4 s until everything was sharp | Thousands of small uploads. Now it is one: 0.06 s |
| A lasso had to hold every letter of a text | Now most of them are enough, or a line across |
| Deleted images stayed in memory, 14 MB each | Now they are freed once no undo can bring them back |
| Times of all frames were kept for good | Now only those of the last few thousand |

Times are for a drawing of 9,600 strokes, M1 Max.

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
