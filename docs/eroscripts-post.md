<!--
Draft post for EroScripts. Everything between these marks is a note for you and won't show if you leave it out.
1. The pictures load from the public repository on GitHub; EroScripts copies them when you post.
2. When the beta is out, add a download line at the top: https://github.com/galaxyscripter/galaxis-funscripter-beta/releases
3. The picture at the top (docs/hero.png) is only online once it is pushed to the public repository; until then, upload it into the post
   yourself and keep the line it makes instead of the first image line.
-->

# Coming soon: Galaxis Funscripter, a multi-axis player and a studio for making multi-axis scripts

![Galaxis Funscripter: a multi-axis funscript player, and a studio that makes multi-axis scripts](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/hero.png)

**A free beta for the Mac (Apple silicon) is coming soon.** Follow it on **[GitHub](https://github.com/galaxyscripter/galaxis-funscripter-beta)** to hear when it's out.

## Why I made it

It started with my own experience of the players that are out there. They play scripts, but using them never felt designed: settings
scattered around, little control over how the device actually feels, and making or extending scripts was a separate and tedious job.

I have a background in computer science and interactive design, so I wanted to build the program I was missing: one where the details
are thought through, and where the workflow, from playing a script to making a multi-axis one, feels like one designed whole.

## What it's trying to be

- **A player for multi-axis funscripts.** All eight TCode axes, with a script per axis or one combined file.
- **Better playback.** Smoothing, gap filling and live adjustments, so a rough or partial script still feels good.
- **Feel presets.** Ten of them on the number keys: switch how the device moves while it plays, and it blends over half a second.
- **Tuning per video.** Every video keeps its own timing, intensity and smoothing, saved as a version of its script. Your script files
  are never changed.
- **A designed workflow for making multi-axis scripts.** Less tedious than adding axes by hand, and possible for people who have never
  scripted.

### How the layers work

**When you play,** what reaches the device goes through four layers, each above the one before:

1. **Your device's safety limits:** range, speed and acceleration. Nothing goes past them.
2. **The video's own fixes:** timing, intensity and smoothing for this video, saved with it.
3. **The presets:** a feel preset (keys 1 to 0) and a smoothing preset (⇧1 to ⇧0).
4. **Live changes:** stroke length, depth and smoothness on the keyboard while it plays, gone when you reset them.

**When you make a script** in Studio, it's built up the same way:

1. **Sections and views:** the video is split where the action or the camera changes.
2. **Body parts:** you put boxes on what moves (mouth or head, hands, stomach, base and tip of the shaft) at a few moments, and Studio
   follows them through the video. Where it's unsure, it says so, and you correct it there.
3. **Axes from the parts:** stroke comes from where the mouth or hand is along the shaft, roll and pitch from how the shaft leans,
   twist from how the head turns. Sway and surge follow from roll and pitch, so the sleeve stays on the shaft.
4. **Adjustments:** range, intensity, smoothing and timing per axis, or per pair.
5. **Save:** as a version of the video's script, or as funscript files beside the video.

All of it runs on your computer. No AI models, no account, nothing is uploaded.

## What will be in the beta

**Playing**

- 2D and VR videos (VR is flattened to a normal view; drag to look around)
- Up to eight axes over USB with TCode v0.3: SR6 and OSR2
- Separate script files per axis, or combined scripts
- 10 feel presets and 10 smoothing presets, with blending between them
- Live adjustments while playing: stroke length, depth, smoothness, edge (hold), pause motion
- Per video: script versions, timing offset and tap to sync, intensity per axis, smoothing, filling gaps in axes
- A heatmap timeline, a script view, and a visualizer of what the device does
- A library panel with search, filters and a small heatmap on every video
- Resume where you left off

**Safety**

- Safe range, speed cap and acceleration limit per axis, enforced by the engine, not just the screen
- STOP in the top bar, and ⌘⇧. works from any program
- Nothing moves until you press play; pause, seek and the end of a video ease the device instead of snapping
- A watchdog stops the device if the video or the app stalls, and unplugging the USB is handled
- A simulated SR6, to try everything without a device

**Studio**

- Sections and camera views, with the same view sharing its tracking where it comes back
- Body parts tracked with points you place, moments it suggests, and "place by clicks" for quick corrections
- Parts that are covered or off screen are handled
- Generates stroke, roll & sway, pitch & surge and twist, with a choice of what drives each axis
- Adjust per axis or pair, and see it on the visualizer
- Undo and history, and the tracking can be saved beside the video

**Made for on-screen POV, for now.** Studio works best on POV scenes where the action is on screen, like blowjobs and handjobs, where the
mouth, hands and shaft can be seen. Contact out of the picture, or scenes from far away or the side, give weaker scripts for now.

## The main features

### Library (in development)

![Library](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/library.png)

The library is where you'll organise, tag and sort your videos and scripts. In this beta it's a simple sidebar: add your folders, and
search, filter and sort what's in them, with a small heatmap on every video. A full-screen library is in development, where the more
detailed organisation will go.

### Play

![Play](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/play.png)

**Presets for every mood.** Ten feel presets sit on the number keys, so you can change the intensity on the fly: more movement when
you want it, or hold back and edge. Ten smoothing presets (⇧1 to ⇧0) change how soft or sharp the motion is. Switching blends over half
a second, so the device never jumps.

**Tuning per video, to suit your style.** Funscripts are written in many different styles, so the player lets you adjust each video to
your liking: take out jerkiness with smoothing, change the intensity and the range per axis, shift the timing, or fill gaps where an
axis has none. It's saved with that video as a version of its script, so the original file is never touched.

![Device](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/device.png)

The device card holds the connection, the presets and the safety limits. Its graph shows the script, what you asked for, and what the
SR6 will actually do.

### Studio

![How Studio makes a script](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/studio-workflow.png)

- **Sections:** split the video by the action, then each section into camera views. Each view gets its own tracking run.
- **Track:** follow the body parts (mouth or head, hands, stomach, base and tip) in each section and view. You place a part at a few
  moments, and it follows it from there; where it's unsure, you correct it there.
- **References across the video:** the engine doesn't treat every view on its own. A camera view that comes back later uses what was
  learnt the first time: how each part looks from every point you placed, including when it was covered or off screen. So tracking
  gets more accurate, and you place fewer points as you go.
- **Generate:** scripts are generated from the tracking data: how the parts move, where they touch and overlap the shaft, how the shaft
  leans, how the head turns. You choose what drives each axis. **This isn't AI:** it's measured motion and geometry.
- **Adjust:** fine-tune each axis or pair: range, intensity, smoothing, ignoring small moves, and timing.
- **Editor (in development):** for the finer movements and details, and for the stretches motion tracking can't work out, such as
  contact out of the picture. You'll edit points by hand, on top of what was tracked.
- **Save:** give your script set a name, and save it as a version of the video or export it as funscript files.

![Track](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/2-track.png)

![Generate](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/3-generate.png)

![Adjust](https://raw.githubusercontent.com/galaxyscripter/galaxis-funscripter-beta/main/docs/screens/4-adjust-pairs.png)

*The screens are from the design. The app follows them closely; the Editor step and the full-screen Library are still to come.*

## In development

- **Library and organisation:** a full-screen library to organise, tag and sort
- **Editor tab:** finer movements and details by hand, and the stretches tracking can't reach
- **Support for the Handy**
- **Windows and Intel Macs**
- **Linux:** further down the line, as I don't have a Linux computer to test on

## Free now, free and Pro later

**The beta will be free.** Later versions will come as a **free** and a **Pro** version. I haven't decided yet what goes where; most
likely the free version will be a simple player, with a taste of the other features.

The beta will be closed source and for your own use: please don't pass it on, link here instead. The [beta
agreement](https://github.com/galaxyscripter/galaxis-funscripter-beta/blob/main/LICENSE) has the details.

## When it comes: please read before you connect a device

It's a test version, and it controls a machine that touches you.

- Set your safe ranges and speeds first: Device > Advanced.
- Keep a hand near the power switch, and try new scripts with the device empty first.
- STOP is in the top bar, and ⌘⇧. works from any program.

## Feedback

Questions and ideas are very welcome here. Once the beta is out, reports can go here or as an [issue on GitHub](https://github.com/galaxyscripter/galaxis-funscripter-beta/issues).

It will run on Macs with Apple silicon (M1 or newer) and macOS 13 or newer, with nothing else to install.
