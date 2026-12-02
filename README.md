<img src="build/icon.png" width="128" alt="">

# Galaxis Funscripter (beta)

A funscript player for the Mac that drives an SR6 (or OSR2) over USB with multi-axis TCode v0.3, and a Studio that tracks motion in
a video and makes multi-axis scripts from it.

**This is a free test version; its source isn't published.** Later versions may be free or paid.

**Read this first:** It was developed and tried with one Mac and one SR6. Expect rough edges, and read the safety part first.

Not related to OpenFunscripter, ScriptPlayer, the firm Galaxis or Samsung.

## What it does

- Plays 2D and VR videos (VR is flattened; drag to look around), with stroke, surge, sway, twist, roll, pitch, vibe and suction.
- Feel presets, smoothing presets, per-video fixes and script versions. Your own script files are never changed.
- A library with search, filters and heatmaps.
- **Studio:** split a video into sections and views, put boxes on the parts that move, track them, generate stroke, roll & sway,
  pitch & surge and twist, adjust them, and save them as a script version or as funscript files. It all runs on your computer: no AI
  models, no account, nothing is uploaded.

## Safety

The device follows the program, and the program has bugs. Keep a hand near the power switch.

- Set your safe ranges and speeds first: Device > Advanced. Nothing goes past them.
- STOP is in the top bar, and ⌘⇧. works from any program. ⌘⇧Esc always works too.
- Try a new script with the device empty first.
- Nothing moves until you press play. Pausing eases the device to its centre (or holds it: Settings > Playback).

You use it at your own risk; there is no warranty of any kind.

## Install

You need a Mac with Apple silicon and macOS 13 or newer. Nothing else has to be installed.

Download one of the two from Releases; the app is the same:

- **The installer (`.pkg`)** shows the safety points and the beta agreement first. "Install for me only" needs no password.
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

Free to use for yourself; please don't pass it on, point others here instead. The whole agreement is in [LICENSE](LICENSE), other
people's software in [THIRD_PARTY.md](THIRD_PARTY.md).
