# Trial: 100,000 strokes in a CRDT library

Dec 24, 2026. The question: a finished library for merging, or something of our own? Nothing of this trial is in the
app, but what it recommends was built, see [changes.md](../../docs/changes.md).

It reads files with the code of the app, which has moved on since then. So it only compiles beside the app of that day, at the
commit "Try CRDT libraries with 100,000 strokes against ids and stamps of our own".

**Recommendation: no library. Ids and stamps of our own, as in `src/own.rs`.** It takes a ninth of the memory of
the leanest library, files stay as they are, and each one can undo only their own changes. If it should be a
library after all, then yrs. The price is that mistakes in merging are ours: see "What speaks against it".

```sh
./measure.sh 100000 results 1     # about 9 minutes, most of it automerge
python3 table.py results          # all numbers, the middle of the rounds
target/release/crdt-trial check 1 500 own     # does everybody end up with the same drawing?
```

## What was compared

| | |
|---|---|
| Strokes by hand | The recordings in `app/traces`, smoothed as the app does it, each one turned, scaled and bent differently. 361 points on average |
| Generated strokes | Those of the benchmark, 125 points. Hard to compress |
| In the libraries | A map from the id of a stroke to its data. *whole*: one piece of bytes. *parts*: order, look and shape on their own, so that one can color what another moves. The points are packed as in our file, never one entry per point |
| Our own | `src/own.rs`: every stroke has an id and four parts (order, look, shape, gone), each with a stamp of when and by whom. The latest counts. What somebody has not seen is found by the stamps, the list of changes is only for the undo |
| Versions | loro 1.21.2, yrs 0.28.2, automerge 0.10.0 (see below), M1 Max |

The files of the app were version 4 then. Since version 5 they hold ids themselves.

Every number is from a process of its own. Strokes by hand: middle of three rounds, automerge one round.
Generated strokes: one round. Memory is what was allocated, counted.

## Results, 100,000 strokes by hand

| | App today | Our own | yrs whole | yrs parts | Loro whole | Loro parts | Automerge whole | Automerge parts |
|---|---|---|---|---|---|---|---|---|
| Memory beside the strokes, after loading | | **11 MB** | 114 MB | 237 MB | 281 MB | 146 MB | 95 MB | 103 MB |
| File as it comes | 38.6 MB | 38.8 MB | 78.8 MB | 80.6 MB | 111.9 MB | 125.3 MB | 37.8 MB | 37.9 MB |
| File, compressed once more | | 38.6 MB | 39.2 MB | 39.3 MB | 88.3 MB | 94.2 MB | 37.7 MB | 37.7 MB |
| File without history, compressed | | 38.6 MB | the same | the same | 44.6 MB | 49.3 MB | not possible | not possible |
| Load until the board has all strokes | 421 ms | 453 ms | 420 ms | 565 ms | 524 ms | 1,180 ms | 787 ms | 2,548 ms |
| Save, without compressing once more | 1,484 ms | 1,496 ms | 19 ms | 31 ms | 35 ms | 40 ms | 4,524 ms | 4,595 ms |
| Move one stroke, p99 | | 0.007 ms | 0.020 ms | 0.011 ms | 0.021 ms | 0.028 ms | 0.57 ms | 0.83 ms |
| The same arrives at somebody else, p99 | | 0.009 ms | 0.012 ms | 0.012 ms | 0.015 ms | 0.033 ms | **23 ms** | **18 ms** |
| Longest change that arrived (the first after loading) | | 0.02 ms | 0.05 ms | 0.05 ms | **285 ms** | **314 ms** | 24 ms | 28 ms |
| Move 10,000 strokes at once | | 20 ms | 52 ms | 31 ms | 65 ms | 59 ms | 355 ms | 334 ms |
| Undo one change, p50 | | under 0.001 ms | 0.002 ms | 0.004 ms | **130 ms** | **29 ms** | has none | has none |
| A new color on its way | | 29 bytes | 834 bytes | 41 bytes | 905 bytes | 97 bytes | 907 bytes | 110 bytes |

The strokes themselves are 306 MB in memory, and the app has them in any case. The libraries keep a packed copy.

A frame has 8.3 ms. Everything but Automerge is far below that for single changes. 10,000 strokes at once are too
much for one frame with all of them and have to be spread.

Saving is quick in yrs and Loro because the points stay packed, but they leave out the compression that
takes most of our time. In an earlier round the app and our own took 970 ms, both alike: compare saving within
a row, not with other days. Generated strokes give the same picture, see `python3 table.py results`.

After moving 1,000 strokes 20 times, compressed: our own 38.8 MB, Automerge 38.4 to 38.5 MB, yrs 47 MB as long as
the undo knows the old ones and 39 MB after opening again, Loro 97 to 103 MB, because it keeps everything.

## Who does what an undo for each needs

`crdt-trial check` lets four change the same strokes at random, with messages that come late or not at all, and with
quitting in between. All end up with the same drawing: our own in 1,500 of 1,500 rounds, each library in 120 of 120.

| | Our own | yrs whole | yrs parts | Loro whole | Loro parts | Automerge parts |
|---|---|---|---|---|---|---|
| One colors, another moves at the same time: both stay | yes | no | yes | no | yes | yes |
| Deleted stays deleted if somebody colors it at the same time | yes | no | yes | no | yes | yes |
| My undo leaves the later color of somebody else | yes | yes | **no** | yes | yes | no undo |
| Undoing that deletion brings back the stroke with the new color | yes | yes | **stroke missing** | yes | old color | no undo |

These are single cases with one way of using each library, not a verdict on them.

## What speaks against our own

- **Mistakes in merging are ours.** Five came up with the check while it was written: an undo of adding that did
  nothing after a deletion; parts that arrived before their stroke and were missing in the file, and then in what is
  passed on; a clock that ran behind after loading; a color that changed along with a shape. Three
  of them only show after quitting or with lost messages, so nobody would find them by trying it out.
- **No history.** Loro and Automerge can show every earlier state. A replay of a drawing would need something of its own.
- **Two in the same text:** the later one counts, for the whole text. Libraries merge letter by letter.
- **What is deleted stays as a remainder** until all have seen it. The rule for when to forget is still missing.

## What should go into the app

1. Four parts for each stroke, each with its own stamp, from step 1 on. A stamp for the whole stroke would lose a color
   when somebody else moves the stroke.
2. The check with late and lost messages belongs into `trial.rs` before the first real drawing has ids.
3. The board talks to it through one narrow interface, like `Replica` in `src/main.rs`. A library can still go
   behind it, as the ids stay the same.

## Notes on the libraries

- **Automerge 0.11 to 0.13 take gigabytes.** After loading 100,000 strokes, two documents needed more than 6 GB after 102
  changes (whole) and 537 (parts) (`results/automerge-0.13`), and 1,000 changes among 5,000 entries 1 GB, by the system's count as well. With
  0.7 and 0.10 it was 0.4 MB. So 0.10 was measured. In 0.13, too, a received change took about 15 ms.
- **yrs needs a new number for each participant every time a drawing is opened.** With the old one, drawings became
  different ones after lost messages. That was a mistake here, not one of yrs.
- **Loro** unpacks the document at the first change after loading. That could be done while loading.
- Added to a program: Loro 102 crates and 5.5 MB, Automerge 0.13 44 and 2.9 MB, yrs 34 and 0.5 MB. All have the MIT license.

## Not measured

Groups, texts, images, layers and places, a real network, more than four people, drawings kept over weeks, and
memory with several depths. The strokes are made from 72 recorded ones, not from real drawings.
