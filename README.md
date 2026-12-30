[![Denkink. Think in ink. Without edges. On the right, a trip to Lisbon as cards on a canvas: three agents have put them there, and a person has drawn a ring around the pastry.](docs/images/title.webp)](promo/denkink-promo.mp4)

<p align="center">
  <a href="promo/denkink-promo.mp4"><strong>Watch the film · 1 min</strong></a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#your-first-five-minutes">First five minutes</a> ·
  <a href="docs/agents.md">Agents</a> ·
  <a href="#how-it-works">How it works</a>
</p>

# Denkink

**An endless canvas for notes and ideas, on the Mac, Linux, Windows and Android.** Sketch something, zoom into it, and go on thinking inside
of it. Alone, with friends, or with a few agents that sit down at the same table.

The name is German *denken*, to think, and *ink*.

<table>
  <tr>
    <td width="50%"><img src="docs/images/neat.webp" alt="A shaky box, a circle and a line become a tram, a sun and a street, and the street is bent into a hill"></td>
    <td width="50%"><img src="docs/images/zoom.webp" alt="The view dives through the dot at the end of a word into the next word, again and again, up to a billion times closer"></td>
  </tr>
  <tr>
    <td valign="top"><strong>Rough in, neat out.</strong> Rest at the end of a stroke, and it becomes a line, a box or a circle. Then bend it like a wire.</td>
    <td valign="top"><strong>Zoom without a limit.</strong> There is always room inside of a thought, and it stays sharp all the way down.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/think.webp" alt="Somebody has drawn a plane, a tram and the beach. Claude Code asks: and if it rains? It draws an aquarium, a cake and a guitar, and sorts everything by day"></td>
    <td width="50%"><img src="docs/images/together.webp" alt="Two friends join with their faces, straight from device to device, and all three talk and draw on the plan at the same time"></td>
  </tr>
  <tr>
    <td valign="top"><strong>Denk it!</strong> It asks what you have not thought of, draws ways to deal with it, and does what you say.</td>
    <td valign="top"><strong>Together, from device to device.</strong> With voices and faces, without an account.</td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img width="50%" src="docs/images/strokes.webp" alt="The plan is one of thousands of cards, a hundred thousand strokes, which fly together into the sign of the app"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><strong>100,000 strokes, still fluid.</strong> The renderer is our own. It won against <a href="docs/benchmarks/README.md">Skia and Vello</a>.</td>
  </tr>
</table>

<sub>Scenes from the film, which is made by code. They show what the app does, but they are staged: real agents take seconds to
minutes. To see the app itself, watch it [plan Christmas](promo/denkink-christmas.mp4).</sub>

## Think together

- **Without a server of ours, without an account.** Share the drawing with a link or a QR code, and the devices talk to each other,
  over [iroh](https://www.iroh.computer).
- **Live, down to the single letter.** You see lines while they are drawn, and texts while they are written.
- **With voices and faces.** Talk while you draw, with your face in your seat on the canvas.
- **It comes back.** A drawing that was shared once is shared again as soon as both have it open. If the line breaks, draw on.

[Everything about drawing together](docs/together.md)

## Denk it!

Press it on empty paper on a computer, and say what you are planning. Or just start to draw.

- **It asks** one thing at a time that you have probably not thought of. Agree, and a few ways to deal with it are drawn beside it.
- **It does what you say:** "Sort everything", "Compare the two", "Find three grills under 200 €". One undo takes it back.
- **You choose who sees it.** Claude Code or opencode on your computer gets a picture of what the window shows, and passes it on to its model.
  It searches the web only if you ask. Choose "Nobody", and no picture is sent.

[How thinking along works](docs/agents.md#thinking-along-before-there-is-a-table)

## Think with agents

Press `J` for a table, call somebody with `+`, and talk to them where you think, on the canvas:

> `@scout` where could we go in October?
>
> `@designer` from now on, make everything green that I draw
>
> `@all` what did we forget?

- **They are members, not a button.** They write real cards. Everybody may change them, and each one says who wrote it.
- **You decide.** You let them in, you lock what must stay, and one button takes back what they did. They see the table and
  nothing else of your drawing.
- **Bring your own.** Denkink starts Claude Code or opencode, if one of them is installed on your computer. Any other program that speaks
  MCP can knock. Denkink has no model of its own and no key.

[Rules, tools and safety](docs/agents.md)

## Try it

It is a personal project, for Macs with an Apple chip, for computers with Linux or Windows, and for phones with Android 10 or later. It has
been tried on one phone so far. On Linux and Windows it is new and has hardly been tried on real computers yet.

**On a Mac** with [Homebrew](https://brew.sh) and macOS 14 or later:

```sh
brew install --cask botgarten/tap/denkink
```

**Or download it,** for the Mac, Linux, Windows or the phone, [from the releases](https://github.com/botgarten/denkink/releases/latest).
Apple has not checked the app (it is not notarized): Homebrew lets it start right away, and after a download macOS asks once whether you really want
to open it. The page of the release says how.

**On Linux,** there is a `.deb` for Debian and Ubuntu, a `.rpm` for Fedora, and a `.tar.gz` for others, for x86_64 and aarch64. It needs Vulkan.

**On Windows** 10 or 11 with 64 bit, there is an installer, and a `.zip` that needs none. The installer is not signed, so Windows may warn before
it starts. [This page](docs/linux-windows.md) says what both systems need, and how to build the packages.

To build it from source needs Rust, on a Mac, Linux or Windows. The first build fetches [Rune](https://github.com/anomalyco/rune), which the window is built on.

**Have a look,** without installing anything, on paper that is only kept in a temporary folder:

```sh
cd app && cargo run --release -- --try
```

**Keep it** on a Mac, as Denkink.app in `~/Applications`:

```sh
sh app/bundle.sh --install
```

**On a phone,** see [Android](docs/android.md) for what this needs:

```sh
sh app/android/build.sh --install
```

<details>
<summary>Where your drawings are</summary>

They are in `~/Library/Application Support/Denkink`, with daily copies in `Backups`. Messages of the installed app go to
`~/Library/Logs/Denkink.log`. On Linux they are in `~/.local/share/Denkink`, and on Windows in `%APPDATA%\Denkink`.

</details>

## Your first five minutes

| Do this | And see |
|---|---|
| Draw a box, and rest at its end | It becomes neat |
| `D`, and pull at a line | It bends |
| Zoom into the box, and write inside with `W` | There is room, however small it was |
| `W` once more, and click | A card. Its first line is the title |
| `F` | Everything at once |
| `N` | Dark paper |
| `J`, then `+` | A table, and who could sit down at it |
| `⇧J` | An invitation for somebody else |
| `⌘F` | Search in all drawings, also with typos |
| `?` | All other keys |

## How it works

| | |
|---|---|
| [The canvas](docs/canvas.md) | Everything one can do, cards, files |
| [Drawing together](docs/together.md) | Sharing, contacts, coming back, talking, faces |
| [Agents](docs/agents.md) | The table, their tools, who starts them, safety |
| [Android](docs/android.md) | Building, how it feels in the hand, the key for signing |
| [Linux and Windows](docs/linux-windows.md) | What is different, building, testing |
| [Changes, ids and undo](docs/changes.md) | What a drawing is made of so that several can write to it |
| [The renderer](docs/renderer.md) | Strokes, levels, tiles, deep zoom |
| [Benchmarks](docs/benchmarks/README.md) | Against Skia and Vello, latency, a million strokes |
| [The films](promo/README.md) | How every picture and every sound of them is made by code |
| [What is open](docs/open.md) | Not tried, not built, ideas |

## Work on it

<details>
<summary>What is where</summary>

```
app/            the app for computers, and a workspace of its own
app/linux/      building, testing and packing for Linux
app/windows/    the same for Windows
app/core/       board, document, tools, files, sharing, agents, and most tests
app/android/    the app for Android, on the same core
app/renderer/   builds the renderer's sources against Rune's graphics layer
crates/         the renderer, and the benchmark with its other backends
bench/          scripts that measure
promo/          two films about the app and the pictures up here, made by code
site/           the website, denkink.app
trials/crdt/    why there is no finished library for merging
vendor/         vello_encoding with one change, for the benchmark only
```

</details>

<details>
<summary>Tests</summary>

```sh
cargo test --release -p bench-core -p backend-capsule          # the renderer
cd app
cargo test --profile quick -p denkink-core --features agents   # the core, with random use of the whole app
cargo test --profile quick -p denkink -p denkink-android       # both windows
```

`target/release/denkink --help` has what the app can do from a terminal, such as playing back a recorded stroke
(`--replay traces/sketching.csv`) or drawing with made-up others (`--others 3`).

</details>

## License

Copyright © 2026 deemkeen (botgarten). Denkink is free software under the [GNU Affero General Public License, version 3](LICENSE). Use it, change
it and pass it on, also for money. Whoever passes it on, changed or not, or lets others use a changed one over a network, has to
offer them its source under the same license, and leaves the notices about who made it in place.

**The name and the logo are not part of that.** As section 7 of the license allows, no rights to the name Denkink, its logo and
its icon are given. A fork is welcome, under a name and an icon of its own. It may say that it is based on Denkink.

What comes from others keeps its own license: [`vendor/vello_encoding`](vendor/vello_encoding) (Apache-2.0 or MIT) and the
[photos in the Christmas film](promo/food/README.md) (CC0). The licenses of all libraries come with both apps:
in the window about Denkink on the Mac, and below ⋯, Licenses on a phone.
