# Galaxy Player (beta)

A funscript player for the Mac that drives an SR6 (or OSR2) over USB with multi-axis TCode v0.3, and a Studio that tracks motion in
a video and makes multi-axis scripts from it.

**This is a test version.** It was developed and tried with one Mac and one SR6. Expect rough edges, and read the safety part first.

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

You need a Mac with Apple silicon, macOS 13 or newer, and [Homebrew](https://brew.sh).

1. `brew install mpv ffmpeg` (Galaxy Player uses mpv to play and ffmpeg for pictures and tracking; it doesn't contain them)
2. Download the zip from Releases and unpack it. Move Galaxy Player into Applications.
3. It isn't signed with an Apple account, so macOS refuses it the first time: open it once, then System Settings > Privacy & Security >
   Open Anyway.

No device? Device > Connection > Use simulated SR6 tries everything without one.

## Known limits

- Mac only. Video doesn't work on Windows yet.
- The Library tab and the Editor are still to come.
- Tracking needs your help: confirm the parts, correct them where it says it is unsure. Base and tip are the hardest.
- Handy and other devices without TCode aren't supported yet.

## Reporting

Please open an issue. Settings > About > Copy diagnostics gives versions and the last log lines; look through it before you post it, it
contains names of your files. Logs are in `~/Library/Logs/Galaxy Player/`.

## What it keeps, and where

Everything stays on your computer: settings, library, pictures and tracking in `~/Library/Application Support/Galaxy Player/`. If "Save
the tracked data too" is ticked in Studio's Save step, a small file goes into a hidden `.galaxy` folder beside the video. Exported
funscripts are new files beside the video.

## Building it yourself

You need Node 20 or newer and Rust. `bash scripts/setup-mac.sh` installs what is missing.

| Command | What it does |
| --- | --- |
| `npm run dev` | Builds the engine and opens the app with live reload |
| `npm test` | All tests |
| `npm run package` | `dist/Galaxy Player.app` and a zip of it |

`src/main` is the Electron main process, `src/renderer` the interface (React), `src/shared` what both use, `engine/core` the motion, script and
tracking engine in Rust, `engine/node` its bridge to Electron. [DESIGN.md](DESIGN.md) and [MOTION.md](MOTION.md) are the rules of the interface.
