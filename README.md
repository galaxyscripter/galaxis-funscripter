<img src="build/icon.png" width="128" alt="">

# Galaxis Funscripter (beta)

A funscript player for the Mac that drives an SR6 (or OSR2) over USB with multi-axis TCode v0.3, and a Studio that tracks motion in
a video and makes multi-axis scripts from it.

**Free and open source**, under the [GNU GPL v3](LICENSE). Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

**Read this first:** It was developed and tried with one Mac and one SR6. Expect rough edges, and read the safety part first.

Not related to OpenFunscripter, ScriptPlayer, the firm Galaxis or Samsung.

## What it does

- Plays 2D and VR videos (VR is flattened; drag to look around) with up to eight axes: stroke, surge, sway, twist, roll, pitch, vibe
  and suction.
- Feel presets, smoothing presets, per-video fixes and script versions. Your own script files are never changed.
- **Studio** makes multi-axis scripts from the video itself: you mark where the parts are, it follows them, and generates the axes.
  It all runs on your computer: no AI models, no account, nothing is uploaded.

**What Studio is made for today:** POV scenes where the action happens on screen, such as blowjobs and handjobs, where mouth, hands
and shaft can be seen. Scenes where the contact is out of the picture, seen from far away or from the side, give weaker scripts for now.
More kinds of scenes are planned.

The pictures below are from the app's design. The app follows them closely; the Editor step is still to come, and the Library tab too.

## Play

![Play: the video's page with its script, timing, smoothing and versions](docs/screens/play.png)

Open a video (or drop it on the window). Scripts beside it are found by name: `video.funscript` for stroke and
`.surge .sway .twist .roll .pitch .vib .suction` for the other axes, or one combined file. The page on the right holds everything about
this video: its script and versions, timing, smoothing, and filling gaps.

![The library beside the player: folders, search, filters and a heatmap on every video](docs/screens/library.png)

The library sits beside the player: add your folders, then search, filter and sort, with a small heatmap on every video. A
full-screen library is in development.

![The device card: connection, feel presets, smoothing and safety limits](docs/screens/device.png)

The device card connects the SR6 and holds the presets (keys 1 to 0 for feel, ⇧1 to ⇧0 for smoothing) and the safety limits under
Advanced.

## Studio: making a script, step by step

The steps are in the bar at the top: **Sections → Track → Generate → Adjust → Save**.

### 1 · Sections

![Sections: the video split into sections and camera views](docs/screens/1-sections.png)

Split the video where the action or the camera changes. A section is what happens (named by you); each section has views, A, B, C, one
per camera angle. The same view can come back later in the video and shares its tracking (A1, A2…).

### 2 · Track

![Track: adding a part](docs/screens/2-new-part.png)

Add the parts that move: mouth or head, hands, stomach, and base and tip of the shaft. A new part is analysed first.

![Track: placing the part at the moments it suggests](docs/screens/2-place-moments.png)

It then suggests moments worth placing the part at. Put its box right there, or say it is covered or off screen.

![Track: following the parts, with an unsure stretch](docs/screens/2-track.png)

Then it follows the parts through the view. Where it is unsure, a stretch turns amber: look at it, correct the box where it went
wrong, and it follows again from there. Best order: hands and head, then the stomach, then base and tip.

![Track: tracking along while the video plays](docs/screens/2-tracking-along.png)

### 3 · Generate

![Generate: one card per axis or pair, with what drives it](docs/screens/3-generate.png)

Choose for each axis what drives it (the shaft, the mouth, a hand…) and generate. Stroke, roll & sway, pitch & surge and twist are made
from the tracked parts; sway and surge follow from roll and pitch so the sleeve stays on the shaft.

### 4 · Adjust

![Adjust: range, intensity, smoothing and timing per axis](docs/screens/4-adjust.png)

Set range, intensity, smoothing and timing per axis, or per pair.

![Adjust: roll and sway together](docs/screens/4-adjust-pairs.png)

![The visualizer: what the device would do](docs/screens/4-visualizer.png)

The visualizer shows what the device would do, without a device.

### 5 · Save

![Save: as a script version, or as funscript files](docs/screens/5-save.png)

Save it as a script version of the video, ready to play, or export funscript files beside the video.

## Safety

The device follows the program, and the program has bugs. Keep a hand near the power switch.

- Set your safe ranges and speeds first: Device > Advanced. Nothing goes past them.
- STOP is in the top bar, and ⌘⇧. works from any program. ⌘⇧Esc always works too.
- Try a new script with the device empty first.
- Nothing moves until you press play. Pausing eases the device to its centre (or holds it: Settings > Playback).

You use it at your own risk; there is no warranty of any kind.

## Install

You need a Mac with Apple silicon and macOS 13 or newer. Nothing else has to be installed.

Download one of the two from [Releases](https://github.com/galaxyscripter/galaxis-funscripter/releases); the app is the same:

- **The installer (`.pkg`)** shows the safety points and the licence first. "Install for me only" needs no password.
- **The disk image (`.dmg`)**: open it and drag the app onto Applications.

Neither is signed with an Apple account, so macOS refuses it the first time: System Settings > Privacy & Security > Open Anyway, then open it
again.

No device? Device > Connection > Use simulated SR6 tries everything without one.

## Known limits

- Mac only. Video doesn't work on Windows yet.
- The Library tab and the Editor are still to come.
- Tracking needs your help: confirm the parts, correct them where it says it is unsure. Base and tip are the hardest.
- Handy and other devices without TCode aren't supported yet.

## Reporting

Please open an issue. Settings > About > Copy diagnostics gives versions and the last log lines; look through it before you post it, it
contains names of your files. Logs are in `~/Library/Logs/Galaxis Funscripter/`.

## What it keeps, and where

Everything stays on your computer: settings, library, pictures and tracking in `~/Library/Application Support/Galaxis Funscripter/`. If "Save
the tracked data too" is ticked in Studio's Save step, a small file goes into a hidden `.galaxy` folder beside the video. Exported
funscripts are new files beside the video.

## Licence

Galaxis Funscripter is free software: you can use, study, share and change it under the terms of the GNU General Public License,
version 3 or (at your option) any later version. The full text is in [LICENSE](LICENSE). It comes without any warranty.

Other people's software inside the app keeps its own licence: see [THIRD_PARTY.md](THIRD_PARTY.md).

To build it yourself, see [BUILDING.md](BUILDING.md).
