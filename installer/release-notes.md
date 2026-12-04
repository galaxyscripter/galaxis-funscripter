**First test version, for the Mac.** Please read the safety part before you connect a device.

### Download

| File | |
| --- | --- |
| `Galaxis-Funscripter-0.1.0-beta.1-mac-arm64.pkg` | Installer: shows the safety points and the licence first. "Install for me only" needs no password. |
| `Galaxis-Funscripter-0.1.0-beta.1-mac-arm64.dmg` | Disk image: open it and drag the app onto Applications. |
| `Galaxis-Funscripter-media-sources.zip` | Source of the mpv and FFmpeg inside the app (LGPL), and how they are built. You don't need it to use the app. |

Mac with Apple silicon (M1 or newer), macOS 13 or newer. Nothing else has to be installed.

It isn't signed with an Apple account, so macOS refuses it the first time: System Settings > Privacy & Security > Open Anyway, then open it again.

### Safety

- Set your safe ranges and speeds first: Device > Advanced. Nothing goes past them.
- STOP is in the top bar, and ⌘⇧. works from any program (⌘⇧Esc always works too).
- Keep a hand near the device's power switch, and try a new script with the device empty first.
- No device? Device > Connection > Use simulated SR6.

### What's in it

- Plays 2D and VR videos with up to eight axes over TCode v0.3 (SR6, OSR2), with feel and smoothing presets and fixes per video.
- Studio: track the motion in a video, generate stroke, roll & sway, pitch & surge and twist, adjust and save them. All on your computer.
  Made for POV scenes where the action is on screen (blowjobs, handjobs) for now; other scenes give weaker scripts.

### Known limits

- Mac only for now. The Library tab and the Editor are still to come.
- Tracking needs your help, and base and tip are the hardest parts.
- Handy and other devices without TCode aren't supported yet.
- Tried on one Mac and one SR6 so far.

### Reporting

Open an issue here. Settings > About > Copy diagnostics gives versions and the last log lines; read it before you post it, it contains names of your files.

Free and open source under the [GNU GPL v3](https://github.com/galaxyscripter/galaxis-funscripter/blob/main/LICENSE); the source is in [this repository](https://github.com/galaxyscripter/galaxis-funscripter). Not related to OpenFunscripter, ScriptPlayer, the firm Galaxis or Samsung.
