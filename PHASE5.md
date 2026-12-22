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
| Saves on its own | function exists, when it runs is to be checked | about a second after each change, daily copies |
| Eraser | yes, whole objects | no, only choose and delete |
| Copy and paste | yes | no |
| Export as PNG or SVG | yes | no |
| Pen pressure | yes | the engine has it, the app does not read it from a pen |
| Text, shapes, images | yes | no |
| Bookmarks, to find places again | yes | no |
| Layers | yes | no, left out of version 1 on purpose |
| Drawing together | yes | no |
| Platforms | Linux, macOS, Windows, Android, web | macOS |
