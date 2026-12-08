# Library scoring: auto signals vs Tim's action scripts (2026-12-08)

Catalogue: project files `library/library-catalogue.{csv,md}` (358 sets; 133 shortlisted action sets with video).
Clips: 2 x 60 s per shortlisted video (busiest script windows), 480p 15 fps, cut on Tim's drive (`_galaxis_catalogue/clips`).
240 clips / 124 videos scored. Harness: `tools/libscore/` (extract.py per clip, score.py), raw `scores.json`.

**What is measured.** No clicks, no prompts: each model gives a 1-D signal per frame and we compare its shape and timing
with the script (both detrended over 2 s, scale ignored). Score = best |correlation| within +/-0.5 s lag.
"Null" = the same signal shifted 20 s (chance level). Turning-point F1 was also computed but sits near chance for all signals, so it is not used.

| Signal | clips with signal | mean corr | null | clips >= 0.5 |
|---|---|---|---|---|
| Centre-of-frame optical flow (minus camera motion) | 242 | **0.42** | 0.09 | **39%** |
| MediaPipe hands, mean y | 189 | 0.21 | 0.07 | 10% |
| MediaPipe pose nose y | 227 | 0.22 | 0.07 | 10% |
| MediaPipe pose hips y | 227 | 0.16 | 0.07 | 3% |
| MediaPipe pose wrists y | 227 | 0.14-0.16 | 0.08 | 2% |
| Whole-frame flow | 242 | 0.18 | 0.07 | 3% |

- Centre flow quartiles 0.25 / 0.41 / 0.60; 12% of clips >= 0.7 (best: Cleo HJ POV 0.93).
- Its sign is consistent: 82% of clips correlate negatively (motion down in picture = script going down/deeper), so one fixed direction works for most.
- Trackability is a property of the video: the two windows of a video agree (r = 0.62).
- Hands-tagged clips (14): centre flow 0.36, hands 0.29. MediaPipe hand beats centre flow on only 11% of clips where a hand is found.
- Head/hips/wrists from pose don't follow the script: the stroke is usually not the body landmark that moves.

**Takeaway.** Generic, unprompted signals only follow ~40% of clips well. A cheap centre-flow signal is the best automatic
guess and a good "pre-pass" (rough stroke + which videos are easy); MediaPipe stays a hand helper (where it beat today's tracker with
kept points, see model-tests-results.md), not a stroke source on its own. Not tested here: CoTracker3/SAM 2 (need prompts, too slow on CPU
for 240 clips), our own Rust tracker, secondary axes.

**Next options.** (1) Use the 240 clips + scripts as a fixed benchmark for any engine change. (2) Flow inside a box (shaft/hand box from
the tracker or MediaPipe) instead of frame centre. (3) Train a small model on flow -> script (the data is now here) if Tim wants learning.
