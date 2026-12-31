# Linux and Windows

It is the same app as on the Mac, on the same core: canvas, cards, agents, sharing, voices and faces. Only what a system does
itself is there several times. This page says what is different, how to build it, and what has been tested.

## What is different

- **Keys.** ⌘ is Ctrl, ⌥ is Alt, and in the app they are called that. `?` shows all of them.
- **Window.** The buttons of the window lie in our own strip at the top. On Linux they are where the desktop wants them.
- **One window for all.** Whoever opens a drawing, an invitation or a `denkink://` link a second time gets the window that is there.
- **Pens.** How hard a pen is pressed makes a line thicker, on tablets and on screens. That is switched on beside the pens. The other end of the pen erases.
- **Fingers on the screen** draw, and two of them move and zoom, as on the phone.
- **Drawing with the touchpad** (`T`) needs one that says where the fingers are. On Windows that is a precision touchpad. On Linux
  the package allows it with a rule for `udev`. After installing the archive by hand, `install.sh` says how to do that.

| | Linux | Windows |
|---|---|---|
| Needs | glibc 2.31 or later (Debian 11, Ubuntu 20.04, Fedora 32), Vulkan, X11 or Wayland, `curl` | Windows 10, version 1809, or later, DirectX 12, 64 bit |
| Drawings | `~/.local/share/Denkink` | `%APPDATA%\Denkink` |
| Messages | `~/.local/state/Denkink/Denkink.log` | `%LOCALAPPDATA%\Denkink\Denkink.log` |
| Photos of an iPhone (HEIC) | with `libheif` | with the HEIF and HEVC extensions of the Microsoft Store |
| Files are chosen | with the portal of the desktop, or else `zenity` or `kdialog` | with the dialog of Windows |
| Claude Code is looked for | in the usual folders | there, and at last in those of the app of Claude, which brings one |
| The door for agents | a socket beside the drawings | a named pipe that only the same person can open |

## How the parts are made

| Part | On the Mac | On Linux and Windows |
|---|---|---|
| Echo of the loudspeaker | the Mac takes it away | [echo.rs](../app/core/src/talk/echo.rs), our own: a filter that learns the room, and another one for what is left |
| Voices, packed | AudioToolbox | [opus_pc.rs](../app/core/src/talk/opus_pc.rs) with libopus |
| Faces, packed | VideoToolbox | [pc.rs](../app/core/src/face/pc.rs) with OpenH264 |
| Camera | AVFoundation | our own for [Video4Linux](../app/core/src/face/camera_linux.rs), [PipeWire](../app/core/src/face/camera_pipewire.rs) and [Media Foundation](../app/core/src/face/camera_windows.rs) |
| Pens and touchpads | AppKit | our own for [evdev](../app/src/pc/linux.rs) and [raw input](../app/src/pc/windows.rs) |
| Time of the GPU | shared events of Metal | [log.rs](../app/src/log.rs) with timestamps of the GPU |

Sound and pictures are packed the same way everywhere, so all systems can talk with each other.

Some new notebooks have a camera that only works through `libcamera`. If the kernel has no camera that gives ready pictures, Denkink asks
PipeWire, which hands out those of `libcamera`. On Debian and Ubuntu that needs the package `libspa-0.2-libcamera`.

## Building

With Docker, from any computer. The first time takes a while:

```sh
sh app/linux/package.sh     # .deb, .rpm and .tar.gz, for x86_64 and aarch64
sh app/windows/package.sh   # an installer and a .zip
```

Both write into `app/target/download`. On Linux or Windows itself, `cargo build --release` in `app` is enough.

OpenH264 is free software, but H.264 has patents. Cisco pays for those only in the library that it hands out itself, not in one that
is built from source as here. Whoever passes the app on to many people has to look into that.

## Testing

[A workflow](../.github/workflows/linux-windows.yml) runs all tests on a real Windows and on Linux, and measures how fast the app is,
[on Windows](../app/windows/measure.ps1) and [on Linux](../app/linux/measure.py). It takes between one and two hours, because the
computers there have no graphics chip. On Windows the tests of the core run one after the other: what DirectX uses instead of a chip
there (WARP) has broken down in its own compiler while two tests compiled shaders at once. The app itself only ever has one device.

[tour.ps1](../app/windows/tour.ps1) uses what others get. It installs a release, draws with a mouse, a pen and fingers that Windows
makes up, writes, copies, saves, lets an agent and a second person in, and removes the app again. After every step it looks at the screen
whether something has changed there, and in the end there is a report with pictures.
[Another workflow](../.github/workflows/windows-tour.yml) runs it, and it runs on any Windows with nothing else installed:

```powershell
powershell -ExecutionPolicy Bypass -File app\windows\tour.ps1 -Version 0.2.0
powershell -ExecutionPolicy Bypass -File app\windows\tour.ps1 -Exe app\target\release\denkink.exe
```

None of these has a graphics chip. [aws.sh](../app/windows/aws.sh) rents a Windows with one of NVIDIA from AWS for the same tour, brings the
report here and gives everything back. It needs an account of one's own that may rent such computers, and has not been tried with a real
one yet:

```sh
app/windows/aws.sh quota                    # whether the account may, and how to ask for it
app/windows/aws.sh run 0.2.1                # or run path/to/setup.exe
```

Without those computers, in containers:

```sh
app/linux/in.sh cargo test --profile quick -p denkink -p denkink-core -p denkink-android --features denkink-core/agents -- --test-threads 2
app/linux/in.sh env ACT='sh linux/tour.sh' sh linux/screen.sh target/shots/end.png 6 /target/quick/denkink --try
app/windows/build-for-wine.sh                                      # prints where the test programs are
app/windows/wine.sh windows/tests.sh /target/wine/.../denkink_core-....exe
app/windows/pc.sh /target/wine/.../denkink_core-....exe trial::together::people_see_each_other
```

- [screen.sh](../app/linux/screen.sh) shows the app on a screen in memory, and [tour.sh](../app/linux/tour.sh) uses it. With
  `WM="weston --backend=x11 --socket=wl" WAYLAND_DISPLAY=wl` it runs on Wayland. [The same](../app/windows/screen.sh) for Windows.
- [sound.sh](../app/linux/sound.sh) is a loudspeaker with a microphone that hears it, and [fake-camera.c](../app/linux/fake-camera.c)
  a camera. [fake-pipewire.sh](../app/linux/fake-pipewire.sh) is one that only PipeWire has.
- **For Windows there is Wine 12.** It has DirectX 12, but its compiler for shaders lacks two things that the one of Microsoft has.
  [build-for-wine.sh](../app/windows/build-for-wine.sh) goes around them in a copy of Rune. What others get is not changed.
- On a Mac with an Apple chip, the emulator of Docker breaks down when two computers connect. [pc.sh](../app/windows/pc.sh) emulates a
  whole PC for that. It is about twenty times slower.

With many tests at once on Linux, the loader of Vulkan has broken down twice in `vkGetDeviceProcAddr`, while other tests opened and
closed devices of their own. That is why there are only two at a time.

Some tests are about real time. `TRIAL_PATIENCE` gives them more of it on a slow computer: how many seconds something may take, 8
otherwise. On the emulated PC, `a_drawing_is_shared_for_good` has only been through one round of it instead of eight, because one takes
seven minutes there.

What Wine does otherwise than Windows, and what is no mistake of the app:

- The newest one takes some letters, such as W and G, for the keys of a player. Wine 10 does not.
- Once a program has asked for a repaint in the way Rune does (`RDW_INTERNALPAINT`), Wine keeps one core busy for good. Thirty lines of
  C with nothing else in them do the same. [build-for-wine.sh](../app/windows/build-for-wine.sh) goes around that too, and then Denkink
  rests.
- Wine has no font called Segoe UI Emoji, so the image for the tests brings another one under that name. And opening a file by a
  double click needs entries that Wine does not look at.
- Submitting a frame waits until the picture is computed. With a graphics chip it does not.

## What was found out

On a real Windows (10.0.26100) without a graphics chip, where the processor computes every picture:

| Times in ms | Processor per frame: middle, slowest of a hundred | Next frame after | Picture finished after |
|---|---|---|---|
| Handwriting that is played back | 0.30, 0.70 | 16.1 | 7.4 |
| Moving over 100,000 strokes | 1.34, 3.58 | 17.1 | 16.9 |
| Zooming over them | 0.57, 3.39 | 19.5 | 18.9 |
| Adding to them | 1.20, 4.16 | 18.4 | 19.3 |

A resting window takes at most 0.02 of 10 seconds of the processor there, and 310 MB. Against the same strokes drawn directly there is no
difference for handwriting, and 8 of a million pixels differ when zoomed out over 100,000 strokes.

The tour through version 0.2.0 on that Windows: 41 steps passed, 2 failed, and 4 could not be tested there (touchpad, camera, sound, a
real Claude Code). What failed has been changed since:

- A picture that is on the clipboard without a PNG, as the key Print Screen puts it there, was not pasted.
- The other end of a pen did not erase. Now the eraser is taken as long as it is pressed, on Linux as well, where that has only been
  tested without a pen.

Built from there, the app has passed all 41 steps that can be tested without installing it.

The first start took 11 seconds there until something was seen, and what was drawn in the meantime was lost in part.

On graphics cards of NVIDIA the canvas of 0.2.0 stays empty, although the buttons are seen. A rented Tesla T4 has shown the same: white
began where the window had been opened, and moved out of there the window showed some of the drawing. Rune puts windows together with what
is behind them on those cards, so that G-SYNC does not make the screen flicker, and the canvas left next to nothing of its alpha. Now it is
made opaque after it is painted (`TileRenderer::cover`). With that the installer has passed all 43 steps that can be tested on the T4,
where 0.2.0 had failed 10. `tour.ps1 -Quick` looks for this in a minute.

The tests there have also shown a mistake that all systems had: a computer too slow for the plan of a frame stopped drawing for good, and
what changed never appeared. Now a visible tile waits for three frames at most until some of it is drawn, and those at the edge get their
turn as well.

The same on Linux, in a container with ten cores of a Mac and without a graphics chip:

| Times in ms | Processor per frame: middle, slowest of a hundred | Next frame after | Picture finished after |
|---|---|---|---|
| Handwriting that is played back | 0.18, 0.29 | 16.7 | 3.4 |
| Moving over 100,000 strokes | 0.66, 2.94 | 31.4 | 16.9 |
| Zooming over them | 0.22, 1.93 | 30.9 | 21.7 |
| Adding to them | 0.23, 1.22 | 17.2 | 9.2 |

A picture that is not finished after 16.7 ms misses its turn there, so moving and zooming have 30 frames per second without a graphics
chip. A resting window takes no measurable time, and 400 MB. The pictures differ from strokes drawn directly just as on Windows.

The packages have been installed and started: the `.deb` on Debian 13, for both kinds of processors, the `.rpm` for aarch64 on Fedora 45,
and the installer in Wine. The `.deb` and the installer have also taken the app away again.

In containers on a Mac with an Apple chip, without a graphics chip. Windows and the second Linux run in the same emulator, so only these
two can be compared:

| Processor per frame, in ms: middle, and the slowest of a hundred | Linux | Linux, emulated | Windows, emulated |
|---|---|---|---|
| Handwriting that is played back, 60 frames per second in all three | 0.18, 0.31 | 0.19, 0.37 | 0.45, 3.9 |
| The same, until the picture is finished | | 6.2 | 5.8 |
| Moving over 100,000 strokes | 0.6, 2.8 | 0.7, 2.2 | 7, 28, nearly all of it waiting for Wine to compute the picture |

| | |
|---|---|
| Linux, against the same strokes drawn directly | no color is more than 2 of 255 away |
| Windows, the same | no difference for handwriting. Zoomed out over 100,000 strokes, 8 of a million pixels, and the same 8 on Linux there |
| Resting window | Linux: no measurable time of the processor. Windows: 0.02 of 10 seconds |
| A picture of the camera: cut, packed, unpacked | 0.7, 0.4 and 0.3 ms |
| Taking the echo away | 6 ms for each second |
| Echo through a real sound server | 26 dB quieter |
| Linux and a Mac together | strokes from the Mac, sound, and 28 pictures a second from Linux |
