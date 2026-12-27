# Denkink on Android

The same canvas in the hand: write and sketch with a finger, keep drawings on the device, open those from the Mac, and
draw together with others. It runs on one phone so far, a POCO F8 Pro (Android 17, Adreno, 1156 x 2510 at 120 Hz),
without a pen. It needs Android 10, 64 bit and Vulkan 1.1.

```sh
sh app/android/build.sh --install     # needs a phone with USB debugging
```

What the script needs, and where it looks for it, is at its top: the NDK (r30), a platform and build tools, a Kotlin compiler, Java
17 or later, and a Rust that knows `aarch64-linux-android`. Gradle is not used. `cargo run --release -p denkink-android --example
phone` opens the same window on the Mac.

## No agents of its own

| | On Android |
|---|---|
| Call agents, start Claude Code or opencode, the MCP server | not there, and not in the program at all |
| Open a table, "Take over", the settings for agents | not there |
| The table somebody opened on a Mac, its cards, who sits there | seen like any guest sees it |
| Asking these agents, with `@name` or a question | possible, as for any guest today |
| "Denk it!" | not there. What it says at somebody else is seen, and one can agree with it, see [together.md](together.md#one-thinks-along-for-all) |

## How it is built

```
app/            the app for the Mac: window, menus, keys, trackpad, agents
app/core/       board, document, merging, files, tools, sharing, tests; draws with app/renderer/
app/android/    touch, the controls for it, a small Kotlin part
```

- **One core, two shells.** A stroke, a file and a message are the same on both by construction.
- **Agents are a feature of the core** (`agents`), on for the Mac and off for Android. `crew`, `mcp` and `agents` are then not
  compiled. What draws the table of somebody else stays.
- **As little Kotlin as possible:** the context for iroh, permissions, echo, the camera, and the photo that another app takes ([Shots.kt](../app/android/java/app/denkink/Shots.kt)). The rest is Rune's.
- Rune's Android host never calls `on_window_event`, so input comes through `El::on_touch`.

## How it feels in the hand

- One finger draws. A finger hides what it draws, so small things are drawn by zooming in, which is what this canvas is good at.
- Two fingers move and zoom, always. If the second finger comes just after the first, what the first began is taken back.
- Tap with two fingers: undo. With three: redo.
- A line whose end the finger holds for half a second becomes a neat line, rectangle, triangle or circle, and the phone gives a
  short tick. The finger may tremble by 5 pt meanwhile. Lines are as smooth as on the Mac.
- ⋯, Paste takes whatever was copied last, here or in another app: pictures, text, an invitation. Android tells the person that
  Denkink looks at the clipboard, so it only does so then. Some browsers copy only the address of a picture; then Denkink says so.
- Between the two bars above are two arrows as soon as there are two places: one to the next, one to the place before, round and
  round. Between them is which one it is, "3/8", and its name is shown for a moment. The list is below ⋯, Places. A swipe with
  three fingers does the same, but some phones take that for themselves: the POCO makes a picture of the screen.
- While a drawing opens, the line of the logo draws itself and goes back. The drawing is read by a thread of its own, with a
  renderer that shares the finished shaders of the first one: to make them again takes 0.5 to 1 s on the POCO. A drawing of
  13 MB with 14 photos and long lines that glow is there after about 0.65 s, and took 2.7 s before.
- The bar with the tools is at the lower edge, within reach of the thumb, and panels are sheets from below. Nothing is smaller
  than 48 dp. On a phone that lies, the tools are at the left edge and everything else at the right one.
- Drawings save themselves, also when the app goes to the background: Android may end an app there at any time without a word.
- Drawings and photos come in from the app's own dialog, from "open with" and from "share" of other apps. Drawings, PNG and PDF go
  out over the share sheet. There is no sync between devices: a drawing goes over as a file, or by sharing it live.
- The wheel for any color is beside the six colors, as on the Mac, and as wide as a thumb needs it. While one types there is no room
  for it: a text gets such a color before, or when it is chosen.
- The last button of the tools brings a picture: from the photos of the phone, or a new one that the camera app of the phone takes. That one
  is made upright and at most 2048 px long, and nothing goes along that the camera has noted, such as where it was taken. It
  does not get into the photos of the phone. On a phone that lies and has little room, both are only below ⋯.
- A question to agents has a field at the tools. A tap on the canvas tells where the question belongs.
- A phone can also be the one who shares, as long as the app is in front.

**What the Mac can do and the phone cannot:** a look at a find in another drawing before going there, an inside with another color
than the line, SVG, and handing over the table. Hotkeys, cut, the rings of the pointer and hiding the controls are left out on
purpose.

## Talking and faces

The line and all that is done with sound and pictures is the one of the Mac, see
[together.md](together.md#talking). Only the devices are others:

| | On the phone |
|---|---|
| Loudspeaker, microphone | AAudio, in [android.rs](../app/core/src/talk/android.rs). The system fetches the sound itself |
| Speech to bytes | The Opus of Android, from version 10 on. It takes about half a millisecond for a piece of 20 ms |
| Echo and noise | Taken away by the system, which has to know that people talk: [Sounds.kt](../app/android/java/app/denkink/Sounds.kt) |
| Where the sound comes out | A headset if there is one, else the loudspeaker. Nobody holds a phone to the ear on which they draw |
| Camera | The one on the side of the screen, turned so that people are upright: [Eye.kt](../app/android/java/app/denkink/Eye.kt) |
| H.264 | The chip of the phone, in both directions: [android.rs](../app/core/src/face/android.rs). 2 ms to write a picture, 4 ms to read one |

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

What the first conversations taught:

- **While its microphone is open, a Mac fetches 4,096 samples at once,** and only 1,920 were ready. The rest was silence, so
  speech was in pieces.
- **The POCO uses the way for conversations,** which only takes whole numbers, and fetches 40 ms at once there.
- **The radio of the phone sleeps between packets.** Half of 200 packets were back within 8 ms, but every tenth took
  more than 90 ms, and one 272 ms. Now the phone is asked to stay awake while somebody talks, and both sides learn from
  the last ten seconds how unevenly pieces come, and wait for almost all of them.

## How it is tested

- Tests press the real controls with made-up touches, without a graphics card. One lets two phones share a drawing, over
  iroh on this computer.
- Random fingers, buttons and ends of the app: 6 times 6,000 steps, no line left over, none lost. When saving was turned off
  on purpose, the first version of this test did not notice. It does now.
- All 7 shaders become SPIR-V that the NDK's own checker takes for Vulkan 1.1. That says they are valid, not that a driver
  draws the right pixels.
- Everything that can be pressed is at least 48 dp large and inside the safe area.
- The tests of the core and the renderer also run on the phone itself, on its own graphics chip and as fine as its glass
  (`PHONE_SCALE=3`).

About 115 MB, 33 to 34 °C, and next to nothing to do while nothing changes. When the app starts, the driver says two or three times
that it "failed to link shaders". Our renderer alone does not cause that, and nothing is missing in the picture.

## Its name, and what is in it

Android knows the app as `app.denkink`. Until December 2026 it was `local.denkink`, and with another name it is another app that
cannot get at the drawings of the first. `build.sh --with-move` builds two apps for a phone that still has that one: `Denkink.apk`
can take them over, and `Denkink-old.apk` takes the place of the old app and hands them over, only to an app with the same key.
It copies, and deletes nothing. Neither is for others.

⋯, Licenses shows who made what is in the app. [licenses.py](../app/licenses.py) collects that from the packages at every build,
and stops if one of them has no license. On the Mac it is in the window about the app.

## The key for signing

Android only installs an update that is signed with the same key as the app that is there. If the key were lost, no
update could be installed any more, and with the app its identity and its drawings would go.

`app/android/key.sh` makes one of our own. The person it belongs to runs it, chooses its password and keeps both outside
of the Mac as well. The password is in the keychain, and `app/android/sign.sh` gets it from there. Neither is in the
project.

`build.sh --from-test-key` lets the old key for testing vouch for the new one, which Android accepts from version 9 on. Phones that
once had an app with the test key need that once. Apps for others should not have it.
