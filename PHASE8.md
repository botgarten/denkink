# Phase 8: Denkink on Android (plan)

Step 1 is done. Steps 2 to 5 are written, and since December 26, 2026 they run on the POCO F8 Pro. What was seen there is
under "On the phone". The trial (step 0) is answered in part. The branch is `android`. What is marked "checked" was read in the source of this project, of Rune (the pinned revision d7902064) or of iroh 1.7.

## What it is

The same canvas in the hand: write and sketch with a finger, later also with a pen, keep drawings on the device, open those from the
Mac, and draw together with others.

**It brings no agents of its own.** Decided by the user. In detail:

| | On Android |
|---|---|
| Call agents, start Claude Code or opencode, the MCP server | not there, and not in the program at all |
| Open a table, "Take over", the settings for agents | not there |
| The table somebody opened on a Mac, its cards, who sits there | seen like any guest sees it |
| Asking these agents, with `@name` or a question | possible, as for any guest today |

The last line is decided by the user, too: it makes no agents, but it may talk to those of others.

**Phone and finger first.** The device there is a POCO F8 Pro, and there is no pen. So the phone is what everything is
built and measured on. Pens and tablets come later. What Rune hands on for them is not thrown away, but nothing is
promised for them as long as nobody has tried it.

The first version also has no microphone and no camera. Both follow, see steps 6 and 7.

## What is there already

| Checked | Finding |
|---|---|
| Rune on Android | It has a host of its own in Kotlin, with keyboard, clipboard, sharing, files, photos, dark mode, insets, foldables and the back gesture. An APK is built without Gradle |
| Pen | Rune hands on pressure, tilt, the eraser end, the button of the pen, hovering, and the points between two frames |
| Own drawing in the window (`compositor`) | Rune's Android host calls it, so our renderer has a place to draw |
| Own shaders | Rune translates WGSL to SPIR-V for Vulkan while the app runs |
| iroh | Knows Android. It needs the Java machine and the app's context once at the start, for DNS |
| Our code | The document, merging, files, tools and the renderer do not depend on the Mac, apart from single places |

## What is in the way

| Checked | What follows |
|---|---|
| **Our input comes through `on_window_event`, and Rune's Android host never calls that** | Input needs a second way in, over `El::on_touch`. Everything after it stays: `Input` is already a type of our own |
| **Rune has no microphone on Android,** and no camera | Own bridges to Android for both |
| Rune does not ask Android to hand on pen points at once (`requestUnbufferedDispatch`) and has no front buffer | The line may follow the pen later than in the best apps. To be measured, then decided |
| Only Vulkan: the way over OpenGL ES seems to be gone from this revision of Rune | Old devices are left out. That should be few with Android 10 and later |
| `log.rs` measures the graphics card with Metal, and the tiles plan their work with that | Rune has times of its own for that on Android, if the device can measure them. The trial shows whether they are good enough |
| `memory()` says 8 GB on everything that is not a Mac | The tiles would take far too much on a phone |
| The Mac's libraries (`objc2`, `rune-objc`, `block2`) are dependencies for every system | They go behind `target_os = "macos"` |
| Agents are named in the board, the controls, the seats and the settings | They are behind a switch, see step 1 |
| Rust comes from Homebrew here, which has no Android part | `rustup` beside it, without changing the one for the Mac |

## How it is built

```
app/            today's app for the Mac: window, menus, keys, trackpad, agents
app/core/       board, document, merging, files, tools, sharing, tests; draws with app/renderer/
app/android/    new: touch and pen, the controls for it, a small Kotlin part
```

- **One core, two shells.** No copy of anything. A stroke, a file and a message are the same on both by construction.
- **Agents are a feature of the core** (`agents`), on for the Mac and off for Android. `crew`, `mcp` and `agents`, about
  2,900 lines, are then not compiled. What draws the table of somebody else stays.
- **The devices are behind small interfaces**, as sound and faces are already: clipboard, share sheet, microphone, camera,
  memory, clock of the graphics card.
- **As little Kotlin as possible:** the context for iroh, permissions, later sound and camera. The rest is Rune's.
- **The smallest version Rune takes is Android 8.** The suggestion below is stricter because of Vulkan.

## How it feels in the hand

**Pen and finger**

- One finger draws. A finger hides what it draws, so small things are drawn by zooming in, which is what this canvas is
  good at. A ring around the finger was tried on the phone, and is gone again: it looked like something that lags behind.
- Later, with a pen: as soon as one was used, the pen draws and a finger moves the paper.
- Two fingers move and zoom, always. If the second finger comes just after the first, what the first began is taken back.
- A finger has no pressure worth the name. Width follows the speed instead, if that turns out to look good.
- With a pen: while it is down, touches of the hand count for nothing. Pressure, the eraser end and the button work.
- Tap with two fingers: undo. With three: redo. Hold: what is under it is chosen.

**Controls**

- The same calm as on the Mac: a bar with few tools, everything else only when it is needed. On a phone it is at the
  lower edge, within reach of the thumb, and the panels are sheets from below. On a tablet, later, it is as on the Mac.
- Nothing may be smaller than 48 dp. What is only a key on the Mac today needs a place, or is left out on purpose. A list
  of all keys (`keys.rs`) is gone through for that.
- A keyboard and a mouse at a tablet work as on the Mac, as far as Rune hands them on.

**Files**

- Drawings lie in the app's own folder and save themselves, also when the app goes to the background. Android may end an
  app there at any time without a word, so that is the moment that counts.
- `.strokes` files open from other apps and go out over the share sheet, as do PDF, SVG and pictures.
- There is no sync between the devices. A drawing goes over as a file, or by sharing it live.

**Together**

- A link `denkink://join/…` opens the app and asks, as on the Mac. The rule stays: whoever shares lets others in.
- A phone can also be the one who shares, but only as long as the app is in front. If it goes to the background, the line
  breaks for the others, they draw on, and get the rest when it is back. That is the behavior of today.

## Talking and faces on the phone

The line and all that is done with sound and pictures is the one of the Mac, see PHASE7. Only the devices are others:

| | On the phone |
|---|---|
| Loudspeaker, microphone | AAudio, in [android.rs](app/core/src/talk/android.rs). The system fetches the sound itself |
| Speech to bytes | The Opus of Android, from version 10 on. It takes about half a millisecond for a piece of 20 ms |
| Echo and noise | Taken away by the system, which has to know that people talk: [Sounds.kt](app/android/java/local/denkink/Sounds.kt) |
| Where the sound comes out | A headset if there is one, else the loudspeaker. Nobody holds a phone to the ear on which they draw |
| Camera | The one on the side of the screen, turned so that people are upright: [Eye.kt](app/android/java/local/denkink/Eye.kt) |
| H.264 | The chip of the phone, in both directions: [android.rs](app/core/src/face/android.rs). 2 ms to write a picture, 4 ms to read one |

- As soon as somebody else is in, a microphone and a camera are below the upper right corner, both off. Below them are the
  others once anybody can be heard or seen. A press makes a face large. While one writes all that is hidden, and goes on.
- The system asks once for each of them. Who says no is told where that can be changed.
- Whoever looks at another app is not filmed in the meantime, and the camera goes on when they are back. Android does not
  let an app in the background hear anything either. For that it would need a service with a note that stays.
- The chip in the POCO keeps back one picture of a Mac unless it is told that they come in their sequence. Other phones
  may do that as well, so a picture may come out later than it went in.

Tried on the POCO itself, without the app: the tests for speech, lost pieces, pictures and damaged pictures, and a film
of the Mac read there and one of the POCO read on the Mac. Tried in the window for looking at it: the buttons and the
layout.

The first conversations, between the POCO and the Mac: the pictures were good, and what the POCO said came out of the
Mac in pieces. In one conversation both sides wrote down, for each piece of 20 ms, how loud it was and what became of it.
The microphone and the filters of the phone were good, and all pieces came. The fault was at the end:

- **A loudspeaker got less than it fetched.** While its microphone is open, the Mac fetches 4,096 samples at once, every
  85 ms, and only 1,920 were ready. The rest was silence: 22,500 of 48,000 samples a second were played. The POCO did
  the same on its side, where it fetched 80 ms at once on the way for music. Now the store grows with the time since the
  last time something was fetched (`Store` in [talk.rs](app/core/src/talk.rs)), so nobody has to know how much that is.
  A test does it with 240 to 4,096 samples at once.
- **The POCO uses the way for conversations now**, which only takes whole numbers, and fetches 40 ms at once there.
- **The radio of the phone sleeps between packets.** Half of 200 packets were back within 8 ms, but every tenth took
  more than 90 ms, and one 272 ms. Now the phone is asked to stay awake while somebody talks, and both sides learn from
  the last ten seconds how unevenly pieces come, and wait for almost all of them.

With silence, both loudspeakers get enough now: the one of the Mac plays 48,004 samples a second with its microphone
open, and on the POCO nothing is missing after the beginning. In the next conversation between the two, the sound was
good.

### Noise

The systems take away echo and some of the noise. What is left goes through one more filter before it is sent, on the
Mac and on the phone: [clean.rs](app/core/src/talk/clean.rs) with RNNoise, a small network that knows voices, in Rust
(`nnnoiseless`, BSD-3-Clause: whoever gets the app has to get its license as well). It computes on the device.

A filter also changes the voice, so it does as little as it can:

- It listens how loud it is while nobody speaks. In a quiet room nothing is changed.
- In a pause a tenth of the noise stays, and a third while somebody speaks, because a voice covers noise.
- Whoever speaks quietly is made louder, up to four times, but not the noise in their pauses any more.
- Speech has 48 kbit/s instead of 32.

Measured with a voice of the computer and made-up noise. "Voice" is how far it is above all that differs from it:

| | Pauses before | Pauses after | Voice before | Voice after |
|---|---|---|---|---|
| Fan | -38 dB | -51 dB | 20.9 dB | 18.6 dB |
| Street | -40 dB | -53 dB | 23.3 dB | 19.5 dB |
| Keys | -39 dB | -44 dB | 22.9 dB | 20.0 dB |
| Loud fan | -26 dB | -40 dB | 8.8 dB | 11.5 dB |

So a little noise costs a little of the voice, and with much noise the voice gets better. Real rooms have not been
tried yet. Two devices in the same room hear each other directly, and no filter for echo helps against that.

## Steps

Each step ends with something that can be tried, and none begins before the one before it holds.

| | Step | Done when |
|---|---|---|
| 0 | **Trial.** Rune's example, then our renderer with a real drawing, then a line over iroh to the Mac. Thrown away afterwards | the five questions below are answered with numbers |
| 1 | **Core and shells apart, agents behind a switch.** Only on the Mac, nothing new to see | all tests pass with agents, and those that need none also without. The Mac app is as fast as before and draws the same pixels |
| 2 | **Drawing.** Finger, two fingers, undo, saving | a page of notes can be written on the device, and it is there after Android has ended the app |
| 3 | **Controls** for the phone: colors, widths, choosing, text with the keyboard, layers, gallery, dark paper | every tool of the Mac is there or on the list of what was left out |
| 4 | **Files and pictures** in and out | a drawing goes from the Mac to the device and back, and all of it is the same |
| 5 | **Together:** come in, share, see others live, the table of somebody else, asking its agents | three draw together, the Mac, a second window of it and the phone, over Wi-Fi and over the mobile network |
| 6 | **Talking** | one hears and is heard without an echo |
| 7 | **Faces** | as on the Mac, or left out if the battery says no |
| 8 | **Giving it to others** | see the decisions below |

Step 1 needs no download and no device, so it came first. The trial was to come before steps 2 to 5. There was no phone at
hand, so they were written first, against the core that the Mac app uses. If the renderer fails on the
phone, that is where the work goes on, and the controls stay as they are.

### Step 1: core and shell

| | Before | After |
|---|---|---|
| Tests of the app, with agents | 242 | the same 242, and 2 new ones |
| Tests of the core alone, without agents | | 172 |
| Program | 74.0 MB | 75.4 MB |
| Zoom, 20,000 strokes, start to GPU done, p95 | 6.4 and 6.6 ms | 6.5 and 6.7 ms |
| Pan | 4.1 and 4.2 ms | 4.0 and 4.1 ms |
| Drawing on | 2.6 and 2.5 ms | 2.7 and 2.6 ms |
| Last picture against the strokes drawn directly | | the same numbers for old and new |

- All code was compared before and after: apart from paths, who may see what, and what is listed here, nothing changed.
- `Board::calls` says whether agents can be called. It is off in a core without the feature `agents`. Then no table opens,
  and nobody can ask for the one of somebody else. As it belongs to the board and not to the program, a test can let
  somebody without agents sit beside somebody with them.
- Without `agents`, `crew`, `mcp` and `agents` are not compiled. What stays are the names of the two programs in the
  settings, so that a file of settings reads the same everywhere.
- `trial.rs` had 8,328 lines. It is now the person who uses the board, and three files of tests: alone, together, agents.
- The Mac's libraries belong to the core only on a Mac. Whether the core builds for Android is not known before the NDK
  is there.
- Left in the Mac's window until step 2 shows what Android needs of it: how much memory the tiles may take, the clock of
  the graphics card, and what happens between an event and the board.

### Steps 2 to 5: the app

`app/android` is a window of its own on the same core. `app/android/build.sh` makes the APK without Gradle, and with
`--install` puts it on a phone that is connected and has USB debugging on. `--example phone` opens the same window on the Mac.

| Step | There | Not there |
|---|---|---|
| 2 Drawing | One finger draws, two move and zoom, a tap with two takes back, with three brings back. A second finger that comes late takes back what the first began. Saved when the app is left | Pen. Width by speed is there as a button, but nobody has felt it yet |
| 3 Controls | Bar at the lower edge with the tools, colors and widths. Choosing with everything that can be done to it, text above the keyboard, cards, arrows, layers, places, search in all drawings, all drawings with pictures, paper, dark paper. The way back closes what is open before it leaves the app | see `What the Mac can do and the phone cannot` |
| 4 Files | Drawings and photos come in from the app's own dialog, from "open with" and from "share" of other apps. Drawings, PNG and PDF go out over the share sheet. Emojis are drawn by Android's own font | SVG |
| 5 Together | Share, invite over the share sheet, come in by link or from the clipboard, let in, see others and their strokes live, the table of somebody else, asking its agents by pressing their names | Handing over the table |

**What the Mac can do and the phone cannot, for now:** a look at a find in another drawing before going there, and an inside
with another color than the line. The hotkeys, cut, the rings of the pointer and hiding the controls are left out on purpose.
A table of its own is left out because the phone has no agents.

**How it was tested** before there was a phone:

- 20 tests press the real controls with made-up touches, without a graphics card. One lets two phones share a drawing, over
  iroh on this computer.
- Random fingers, buttons and ends of the app: 6 times 6,000 steps, no line left over, none lost. When saving was turned off
  on purpose, the first version of this test did not notice. It does now.
- All 7 shaders become SPIR-V that the NDK's own checker takes for Vulkan 1.1. That says they are valid, not that a driver
  draws the right pixels.
- Everything that can be pressed is at least 48 dp large and inside the safe area.

### On the phone

A POCO F8 Pro (Android 17, Adreno, 1156 × 2510 at 120 Hz), connected over Wi-Fi. Xiaomi lets nobody install or touch
anything from the computer, so a person does both.

- The renderer draws the right thing at first sight, also the pen that glows. Drawing is smooth, says who uses it. About
  115 MB, 33 to 34 °C, and next to nothing to do while nothing changes.
- The tests also run there, on its own graphics chip and as fine as its glass (`PHONE_SCALE=3`), without the app: 21 of 22,
  all but the one that needs the NDK.
- Together with the Mac: come in by link, lines both ways, a text, something of the Mac moved by the phone. After a minute
  in flight mode it came back by itself, with what was drawn in between.

What was wrong, and is not any more:

- On dark paper the screen flashed when something chosen was moved. The picture that is kept meanwhile had white where
  nothing is drawn. The Mac had the same mistake.
- The time and the buttons of the system could not be read on dark paper.
- The keyboard hid what was typed at the lower edge. The view goes aside now while one types, and comes back.
- What can be done with something chosen was in the way when it was moved. It folds now, on the Mac as well, until that is
  tapped or the tool is pressed again.
- Whoever watched somebody turn something further than half round saw it whirl back.
- On a phone that lies, the bars took the little height there is. The tools are at the left edge then, everything else at
  the right one, each below the other, and what belongs to a tool opens beside it. While one types, all of that goes, and
  the colors and the end of the text are at the sides.
- A card offered sizes for its letters, and a question colors and sizes. Neither has them.
- A question to agents was written on the canvas, below the keyboard or over everything. It has a field at the tools now,
  which goes to the keyboard with it and grows up to five lines. A tap on the canvas tells where the question belongs;
  without one it finds a place where nothing is yet. It is only on the canvas once it is sent, in smaller letters than on
  the Mac.
- Copying the invitation closes the panel, and a few words say for a moment that it was copied. On the phone the panel
  makes room for the system's sheet.

Still open: numbers for frames and for the way from finger to line, the mobile network, both drawing while the line is cut,
emojis, files and photos of other apps, and the share sheet. When the app starts, the driver says two or three times that it
"failed to link shaders". Our renderer alone does not cause that, and nothing is missing in the picture.

### The five questions of the trial

1. Does our renderer run on the Vulkan of the device, with the right pixels? The same check as in the bench decides.
2. Does it hold 120 frames a second while drawing and zooming, with 20,000 strokes in view? If not: 60, or fewer pixels?
3. How long from the finger to the line? Counted from a slow-motion video, beside another app for notes on the same phone.
4. How much memory do the tiles need, and how warm does the device get within ten minutes?
5. Does a line over iroh come up, on Wi-Fi and on the mobile network?

If 1 fails, everything stops there until it is clear why. If 3 is bad, the way over a front buffer is looked at before
step 2, because it changes how the live stroke is drawn.

### How it is tested

- The random tests with copies, files and undo belong to the core. They go on running on the Mac, and once per step on
  the device as well.
- New: random fingers. Second fingers that come late, a palm at the edge, a call in the middle of a stroke. No stroke
  may be left over, and none may get lost.
- New: the app is ended by Android at random moments. At most the stroke in the hand is gone.
- A file from Android opened on the Mac and the other way round, compared stroke by stroke.
- The emulator is good for controls and files. Its Vulkan goes over Metal, so it says nothing about speed. For 2 to 4
  above the phone is needed.

## What has to be loaded

About 1.7 GB. The user agreed to the first four, and they are there. The emulator was not loaded:

| What | From | Size |
|---|---|---|
| NDK r30 | Google | 975 MB |
| Android 16 platform and build tools | Google | about 145 MB |
| `rustup`, Rust and its Android part | rust-lang.org | a few hundred MB, not looked up |
| Kotlin compiler | JetBrains, over the installed `sdkman` | about 100 MB, not looked up |
| Emulator, only if wanted | Google | 417 MB, and a system image on top |

The command line tools, `adb`, and Java 21 are there already. For Android 14 there is a platform as well, but the store wants 16.

## Risks

| Risk | What is done about it |
|---|---|
| Graphics drivers of phones differ and have mistakes | Trial first. The phone there first. Before others get it, a second one with another graphics chip |
| Rune on Android is young, and the project takes no pull requests | Pinned revision. What is missing goes into a small part of our own or is reported there |
| The Mac app suffers from the taking apart | Step 1 alone, with all tests, pixel checks and measurements before and after |
| Two apps drift apart | One core, and no feature that is only half there |
| Battery | Nothing is drawn when nothing changes, as on the Mac. It is measured in the trial |

## Decisions

Suggested here, and taken if nobody objects:

- Android 10 and later, 64 bit, Vulkan 1.1.
- No microphone in the first version, faces last.

Decided by the user: no agents of its own, those of others can be asked, phone and finger first.

Open, for the user: **How do others get it?** Only by cable for now, as a file, or over the Play Store. The store wants new apps to be
   made for Android 16 since 31 August 2026. Outside of it Google wants to know who makes an app: since 30 September
   2026 in four countries, elsewhere from 2027. Installing by cable stays free of that. This can wait until step 8.

Sources for that: [target level](https://support.google.com/googleplay/android-developer/answer/11926878),
[who makes an app](https://developer.android.com/developer-verification/guides),
[iroh on Android](https://docs.rs/n0-dns-resolver),
[the emulator's Vulkan](https://developer.android.com/studio/run/emulator-troubleshooting).
