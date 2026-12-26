# Denkink

An endless canvas for notes and ideas, on the Mac and on Android. The name is German *denken*, to think, and *ink*.

![A table on the canvas where a person and agents plan Christmas](docs/images/table.jpg)

- **Zoom without a limit.** There is always room inside of a thought. 100,000 strokes stay fluent.
- **Draw together,** from device to device, without a server of ours and without an account. With voices and faces, live down to
  the single letter.
- **Agents at the same table.** Claude Code or opencode write cards, sketch and object, on the canvas and by the same rules as
  people. Denkink has no model of its own and no key.

It is a private project. It runs on macOS and on one Android phone so far.

## Try it

It needs a Mac and Rust. The first build fetches [Rune](https://github.com/anomalyco/rune), which the window is built on.

```sh
sh app/bundle.sh --install         # Denkink.app in ~/Applications
sh app/android/build.sh --install  # on a phone, see docs/android.md for what this needs
```

Or without installing anything, on paper that is only kept in a temporary folder:

```sh
cd app && cargo run --release -- --try
```

Drawings are in `~/Library/Application Support/Denkink`, with daily copies in `Backups`. Messages of the installed app go to
`~/Library/Logs/Denkink.log`.

## How it works

| | |
|---|---|
| [The canvas](docs/canvas.md) | Everything one can do, cards, files |
| [Drawing together](docs/together.md) | Sharing, contacts, coming back, talking, faces |
| [Agents](docs/agents.md) | The table, their tools, who starts them, safety |
| [Android](docs/android.md) | Building, how it feels in the hand, the key for signing |
| [Changes, ids and undo](docs/changes.md) | What a drawing is made of so that several can write to it |
| [The renderer](docs/renderer.md) | Strokes, levels, tiles, deep zoom |
| [Benchmarks](docs/benchmarks/README.md) | Against Skia and Vello, latency, a million strokes |
| [What is open](docs/open.md) | Not tried, not built, ideas |

## What is where

```
app/            the app for the Mac, and a workspace of its own
app/core/       board, document, tools, files, sharing, agents, and most tests
app/android/    the app for Android, on the same core
app/renderer/   builds the renderer's sources against Rune's graphics layer
crates/         the renderer, and the benchmark with its other backends
bench/          scripts that measure
promo/          two films about the app, made by code
trials/crdt/    why there is no finished library for merging
vendor/         vello_encoding with one change, for the benchmark only
```

## Tests

```sh
cargo test --release -p bench-core -p backend-capsule          # the renderer
cd app
cargo test --profile quick -p denkink-core --features agents   # the core, with random use of the whole app
cargo test --profile quick -p denkink -p denkink-android       # both windows
```

`target/release/denkink --help` has what the app can do from a terminal, such as playing back a recorded stroke
(`--replay traces/sketching.csv`) or drawing with made-up others (`--others 3`).
