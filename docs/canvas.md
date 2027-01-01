# The canvas

What one can do in the app for computers. `?` in the app shows all keys. On Linux and Windows ⌘ is Ctrl and ⌥ is Alt, see
[linux-windows.md](linux-windows.md). What is different on a phone is in [android.md](android.md).

| What | How it works |
|---|---|
| Show everything, actual size | F and 0. The view flies there, or warps if that is too far, see [renderer.md](renderer.md#the-way-to-a-far-place) |
| Places | K, and ← → fly from one to the next at any time. Kept in the drawing |
| All drawings | G. Small pictures on the paper in use. They are kept in the folder `Previews`, so they are there at once, and one that is older than its drawing is seen until the new one is ready. N changes it here as well. Other names, the trash. Every drawing can be deleted, the open one too, always after a question (Enter deletes, Escape does not). It is saved first, and the latest of the others opens |
| All keys | A quiet word in the lower right corner. A second on it, a click or ? shows all keys and what the mouse and the trackpad do. A click, any key or a quick move closes it |
| Names at once | A new layer or place starts with the cursor in its name, which is marked: typing replaces it, Enter or a press elsewhere keeps it |
| Text | W. Letters are single strokes with round ends, so they are sharp at any zoom. Latin and Cyrillic are our own, and all other scripts come from the fonts of the system, see [letters.md](letters.md) |
| Bent texts | With the hand at the corners and edges of a text, or with a button when it is chosen: on an arc, a wave, in a circle, in a spiral that one can zoom into, or along a line that is chosen with it. They stay texts |
| Emojis | In texts, drawn by the system as small pictures. They move, turn and go with their text |
| Hand | D. Corners and edges of straight shapes move alone, and a rectangle pulled at an edge stays one. Curves give way like a wire. Inside of a shape, on texts and images, on a group of several lines, or with ⇧ it moves the whole thing, on the ends of an arrow it aims anew, and beside everything it moves the canvas |
| Inside of shapes | C colors what is chosen, or whatever lines go around at the pointer: plain, hatched, empty again. It does not matter in how many strokes that was drawn, and an opening up to about a third of its size counts as closed. If no single stroke goes around it, the color is a stroke of its own whose line cannot be seen, below the others. One can see through it, so a box around a text does not hide it. Other colors are in the panel of what is chosen, once there is something inside. The eraser rubs it out where no line is |
| Glowing pen | S. Light around the line that gets weaker, 5 times as wide |
| Soft changes | A drawn line glides into its neat shape (0.34 s), what the hand has pulled swings a little (0.42 s), an arrow glides to what it points at (0.15 s) and stays with it while that is moved. White and dark paper, and patterns, blend (0.24 s), a fill comes from the upper left corner (0.34 s). None of it holds anything up: whatever comes next puts everything into its place at once |
| Looks like the film | `brand.rs` has the logo (a line and the ring of the pen), the name in the app's own letters, and the colors: ink, blue, warm white and night. What is in use is blue. The six pens have the film's colors, a little deeper, so that they can be read on both papers; pens that were left in one of the old colors get the new one in its place, drawings stay as they are. On empty paper the logo draws itself (1.7 s) and goes away with the first stroke, H hides it. The icons come from the same line, which a test compares |
| Images | From files, the clipboard and other apps |
| Shapes | Resting at the end of a stroke makes a line, rectangle, triangle, circle or ellipse |
| Arrows | A. They hold on to what they point at and end just before its line, not at the box around it. How near depends on how wide the arrow is, not on the zoom |
| Marker | M. Lies below ink and above images |
| Any color | The last button beside the six colors, for the pens, arrows, texts, cards and whatever is chosen: a ring with all hues, and in it a field from gray to strong and from dark to bright. Pressed again, it leads back. In the middle of the button is the color in use, if it is none of the six. What is chosen shows every color while the wheel turns, and that is one step to undo. If the ring is touched while the color is nearly black or gray, it becomes a lively one: otherwise nothing would seem to happen. `wheel.rs` is the same on the Mac and on the phone |
| Pipette | In the panel of the brush, I |
| Erasing parts | In the panel of the eraser, with three sizes. A text goes as a whole, and so does a group, but not the arrow beside a word. An image goes if nothing drawn on it was hit |
| Pressure | In the panel of the pen. Without a sensor, as when a finger draws on the trackpad, quick lines get thinner |
| Groups, locking, front and back | For what is chosen |
| Choosing | The line is smoothed like one of the pen and shown as walking dashes, then a tinted frame with round handles. ⇧ adds, ⌥ takes away, arrow keys move by 1 pt, with ⇧ by 10 |
| Menu at the pointer | Right click, or a tap with two fingers on the trackpad: the same menu as `…`. What is pasted from it goes there. Held and moved, the right button moves the canvas |
| Settings of a tool, menu, paper, colors | Close when the pointer has been over the canvas for 1.5 s |
| Layers | L |
| Search | ⌘F, over texts, places and layers, in all drawings. Forgives wrong, missing and swapped letters, accents and capitals, in all scripts. ↑↓ fly from find to find, ↩ stays there, Esc goes back. 5,000 texts take 1 to 11 ms |
| Search in other drawings | A find there is shown as a picture beside the list, and ↩ opens that drawing at it. The name of a drawing narrows it down: "garden invoice". Places and layers count if somebody named them. Another thread reads the files when ⌘F is pressed, and later only those that changed: ten drawings with 20,000 strokes take 57 ms the first time and 0.2 ms after that, a picture mostly 25 to 40 ms |
| Dashed arrows | A once more, or in the panel of the arrow, on both apps. Arrows that are chosen can be changed, too. They hold on to things, bend and are erased like others. In the file they are arrows with pressure, see [dash.rs](../crates/bench-core/src/dash.rs), so older versions show them without gaps |
| Pictures | A button in the bar, or ⇧⌘I. In a narrow window it is only in the menu |
| Deleting without choosing | ⌫ takes away what pen, marker or arrow have just drawn, and pressed again, what they drew before that. With the hand it is what one holds or has held last, a group as a whole. Also in the middle of a stroke or a move. Nothing goes that is out of sight, and undo brings it back |
| Lists with keys alone | In both lists: ↑↓ choose, ⌥↑↓ sort, ↩ name, ⌫ delete, + add. Space hides a layer, ⇧↩ puts what is chosen into it, 1 to 9 fly to a place. ⇧K and ⇧L add without opening the list first. Names are kept as they are typed |
| Dark paper, dots, lines, squares | N, and P for the pattern. Pictures always have white paper |
| PDF and SVG | Export, with words that can be found and copied |
| Smoothing | Strokes are smoothed by their shape, so the line does not lag behind the pointer |
| Trackpad | Can be used as a drawing pad, with a finger |
| Saving | About a second after each change, and at once when another app comes to the front |

At rest the app uses 0.1 to 0.2 % of one core.

## Cards

- **Written like a text.** `W` is the text tool, `W` once more the card tool. A click opens a card, its first line is the title, and
  what follows Return is the text below it. The frame grows with it. `⌘↩` begins the next card below, Escape ends it, and what is
  empty goes away. Cards below one that grows make room, in the same step.
- **Everything on a card can be opened again** with a click of either tool or a double click: cards of agents as well,
  turned ones, and those with an image, whose title is then a caption. A bent frame is straight again after a change.
  Whoever has written a card stays its author.
- **Notes become cards:** a button for chosen texts makes a card of each one, as large as its letters. Arrows stay with it.
- **On a table** they are as large as the others there. Agents see what is being written with title and text, and what is said
  with an `@` on a card reaches them. The `×` below takes a card of the person away, but not a card of somebody else.
- **One look for all cards:** `cards.rs` lays them out for agents and people, and `writing.rs` has everything that is typed.
- **Captions of images** become the title of their card. A trial with 101 images had 99 captions as cards of their own, some far
  away from their image, until the table was full with 200 cards.

## Files

Drawings are in `~/Library/Application Support/Denkink`, with a copy for each day on which one changed in `Backups` (the last
10). They still end with `.strokes`, because the app was called Strokes at first.

Strokes are rounded to 1/1,024 of their width when they are drawn or moved, or less. The file then holds
exactly that, as differences from point to point, compressed. Older files are read as before and become
small when they are saved next.

| Drawing | Version 1 | Version 2 | Write | Read |
|---|---|---|---|---|
| 208 strokes by hand | 240 kB | 46 kB | 1.3 ms | 0.4 ms |
| 9,630 strokes, most of them pasted copies | 28,398 kB | 1,650 kB | 86 ms | 31 ms |
| 20,000 generated strokes, not smoothed | 20,426 kB | 7,785 kB | 242 ms | 49 ms |

| Version | What came with it |
|---|---|
| 2 | Differences from point to point, compressed |
| 3 | Texts, images, shapes, layers and more |
| 4 | Fills and light |
| 5 | An id for everything, see [changes.md](changes.md) |

Every version reads the older ones. An older app refuses a newer file and does not change it.

## What the first use by hand found

The first version of all this froze and showed wrong pictures. `app/core/src/trial/` uses the app at random
since then: it draws, erases, moves, zooms, changes layers and undoes, and compares the window with a
fresh drawing of the same document, and the document with what undo and redo must lead to.

| What was wrong | Why |
|---|---|
| Actual size froze the app, and parts of the picture stayed old or empty | Lines without handles got an endless handle at another depth. The window, or the threads that prepare curves, never came to an end |
| A drawing with something far out never opened | The search grid grew with the distance |
| Lines far out had steps | Depth 0 was the only one with a single world. Now lines are as fine 10^12 screens away |
| Showing a layer took 2.9 s | All strokes were made anew. Now they are used again: 0.02 to 0.05 s |
| Opening took 2.4 s until everything was sharp | Thousands of small uploads. Now it is one: 0.06 s |
| A drawing of 13 MB took 1.5 s to open | Copies of long lines that glow, for the depth below: an edge of half a million points. All cores share them now, and light and what is hidden need not be so exact: 0.5 s on the Mac. Another thread does it, and meanwhile the line of the logo draws itself |
| A lasso had to hold every letter of a text | Now most of them are enough, or a line across |
| Deleted images stayed in memory, 14 MB each | Now they are freed once no undo can bring them back |
| Times of all frames were kept for good | Now only those of the last few thousand |

Times are for a drawing of 9,600 strokes, M1 Max.
