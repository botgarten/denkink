# Changes, ids and undo

Several write to one drawing: a person, agents, other people. This is what a drawing is made of so that nobody takes anything out
of somebody else's hand.

## Everything has an id

- **Strokes, groups, layers and places have an id:** a participant of the drawing and a number that counts up. It never
  changes, and it is not given again after an undo or a deletion either. `key` is only the place in the order now, and what
  the renderer calls a stroke.
- **A drawing knows its participants** by a random number, which the app chooses at its first start and keeps in `settings`.
- **What stays the same stroke:** one with another color, shape, layer or place, the first piece of one that was cut, and the
  letters of a text that is typed anew. Copies and all other pieces are new.
- **Older files** get their ids when they are read, each time the same ones. They become version 5 when something is changed
  and saved. Versions before this one cannot read them after that.
- **Version 6** is only for drawings with texts that are bent, or in scripts that are not our own. See [letters.md](letters.md).
- `trial.rs` looks after every step whether all ids are there, single and never given twice, whether undo and redo bring back
  the same ones, and whether they are the same after saving and reading.

The ids make files at most 0.33 % larger, and they are the same after every saving and reading.

## One way for all changes

- **Every change is a step of one participant.** A tool shows what it does as it likes, puts the result into the drawing
  with `Board::put` and ends with `Board::note`. Layers, places and the paper go through `Board::change_doc`. What is only
  seen differently, such as a hidden layer, is no change. See [change.rs](../app/core/src/change.rs).
- **A stroke has four parts:** whether it is there, where it belongs (order, layer, group, lock), its look and its
  shape. Each has a stamp that says who set it and when. So one can color what another moves, and each takes back only
  their own part.
- **Undo leaves out what somebody else has changed since.** If nothing of a step is left, it is the turn of the one
  before. A stroke that somebody else has changed does not go with the undo of its author. The letters of a text, and the
  pieces of a stroke that was cut, are only taken back together. A layer stays if there is something on it, and a group
  if an arrow of somebody else holds on to it.

A step that changes all of 20,000 strokes at once takes 1 to 8 ms longer than without this. Frames take as long as before.

## Others on the board

- **What others change is a `Deed`:** add, remove, shift, color, undo or redo, for strokes that are named by their id.
  It comes between two frames through `Board::let_others`, for at most 1.2 ms of each. See
  [others.rs](../app/core/src/board/others.rs).
- **What is in the hand is left alone:** what you drag, bend, erase or type, and arrows that follow it. A change of it waits
  until you let go, and so does what its author does to the same thing after that. Everything else comes at once, also
  while you press. Changes of layers wait until nothing is held.
- **What is chosen stays chosen,** also if somebody changes it or moves layers.
- **The renderer has a way of its own for this,** `TileRenderer::take_in`. It ends no selection and no live stroke. A picture
  that is only shown once it is complete is waited for, because it would never be complete otherwise.
- **What is seen of others:** a pointer with the name, which goes away after 6 seconds at rest; a frame in the color of
  the author around what is new; a row of seats in the upper right corner, round for people and with corners for agents, with
  a sign where they are; and at the edge of the window how much is new there. A press on a seat or on such a number flies
  there. `O` hides all of it.
- **An arrow finds its box again** when that goes back with an undo, also if somebody else has changed the arrow since.
- **Simulated others:** `denkink --others 3 --rate 0.5`. Your drawings are not touched then, and no file can be opened with it.
  With `--pictures FOLDER` they bring the images in there, write below what they are, and order them by the folders inside of it.
  After a rest they scatter them and begin again.

With 20,000 strokes in view, 2560x1600 pixels and three others with ten changes per second each, CPU p99 is at most 4.5 ms and GPU
p99 at most 3.8 ms. From the event to the screen it takes 24.6 ms at the median alone and 24.9 with them. The 95th percentile
is 30 and 32 ms alone, and 32 and 37 with them.

When many tiles take long and others never rest, tiles far from the middle are late, because the nearest ones always come first.

## How copies become the same

No library, which was tried before in [trials/crdt](../trials/crdt/README.md). Each stroke has four parts: whether it is there, its
place in the order, its look, and its shape. Each part has a stamp: a counter that goes on with everything one hears,
and who made it. The later stamp counts, and with equal counters the higher number. So two people can color and move
the same stroke at once, and both stay. A text or a card is one unit in this: whoever writes in it says how all of it is.

What the rules cannot see is put right by the one who shares alone: letters of a card that is gone, arrows that point at
nothing, strokes of a deleted layer.

Images go once, by the hash of their file, on a way of their own, so that no stroke waits for a photo.

## How it is tested

`app/core/src/trial/` uses the app at random: it draws, erases, moves, zooms, changes layers and undoes, alone, with others and over
cut lines.

- After every step all ids have to be there, single and never given twice. Undo and redo have to bring back the same ones.
- The window is compared with a fresh drawing of the same document, and the document with what undo must lead to.
- `four_at_one_drawing`: four with all tools, who mostly change the same few strokes. The test keeps books of its own on who made
  what. No undo may take back something of another.
- `nothing_falls_out_of_the_hand`: two others change what is there while one uses all tools. In every frame the hand is compared
  before and after.
- `nothing_flickers_while_others_work` looks at every single frame.
- Three copies with random changes, late messages, cut lines and undo have the same drawing in the end.

Thirteen mistakes built in on purpose were all found.
