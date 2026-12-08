# Shaft from the base: angle + body cues (2026-12-08) [experiment, nothing wired in]

Idea (Tim): tip tracking is worst, so follow the **base** and the shaft **angle**, using legs / stomach (and hands, mouth) when visible.
Harness `tools/angletest/` (Python, outside the engine): `pose_pins.py` runs DWPose whole-body (133 points, ONNX, CPU ~0.3-3 s/frame;
weights `yzd-v/DWPose` on Hugging Face, put beside the script) at every pinned frame; `angle_eval.py` scores. Numbers in `results/`.
Scoring as `model-tests-results.md`: kept pins evenly spaced, hit = within 0.25 of the box's longer side. Angle hit = within 15° of
the angle between Tim's tip and base pins (frames with both). Video 1 = section 15, video 2 = sections 4 + 9 (few pins: noisy).

Cues. Base: hips, belly (hips 0.7 + shoulders 0.3), knees of the nearest person, plus the offset to Tim's base learned at kept pins.
Angle: torso / thigh direction + learned offset; **contacts** = hand or mouth lying on the guessed shaft line, angle = base to farthest one.
Tip = base + angle x length (length interpolated, or scaled by head size / torso / reach to contacts).

| Video 1, kept 10 / 25 / 50 / 100 | Straight line | Best cue |
|---|---|---|
| Base | 27 / 38 / 45 / 43 | knees = line (falls back); hips 16 / 19 / 27 / 36; belly 17 / 18 / 30 / 21 |
| Angle within 15° (median °) | 46 / 66 / 76 / 91 (16 / 10 / 5 / 6) | torso 55 / 62 / 71 / 78; contacts 54 / 62 / 68 / 85 |
| Tip | 10 / 17 / 30 / 39 | line base + contacts angle 14 / 20 / 25 / 36 |

| Video 2, kept 10 / 25 / 50 | Straight line | Best cue |
|---|---|---|
| Base | 16 / 28 / 18 | hips 4 / 11 / 0; knees 12 / 17 / 0 |
| Angle within 15° (median °) | 70 / 83 / 85 (10 / 7 / 4) | **contacts 84 / 89 / 92 (5 / 4 / 2)** |
| Tip | 11 / 13 / 24 | line base + contacts angle 27 / 22 / 34; + reach length 27 / 27 / 32 |

Where tip error comes from (oracle, video 1 at 25 / 50 / 100): true base + true angle, length interpolated = 48 / 63 / 81;
line base + true angle = 28 / 43 / 74; true base + line angle = 12 / 23 / 30. So angle is the biggest loss, then base, and even perfect
base + angle leave 20-50% misses from length (shaft tilting toward the camera). Body-scale length (head, torso) did not help.

## Findings
- **Legs / stomach do not locate the base.** Every body anchor is worse than a straight line on both videos: the base moves against
  the hips, and the nearest person is often the partner.
- **Torso / thighs do not give the angle** beyond 10 kept points on video 1 (+9 there, worse above).
- **Hands / mouth on the shaft line help the angle on video 2** (+7 to +14 points, median error halved) and the tip at 10-25 kept,
  but **not on video 1** (worse at 50-100). Mixed: below the keep rule (better on both videos).
- Tip stays unsolved; length (tilt toward camera) caps it even with perfect base and angle.

## Not done
Not wired into the engine (keep rule not met). The engine already turns a hidden tip toward the hand/mouth over it (`job.rs under`);
the contact cue would extend that to visible tips, gated to scenes where it helps. A tilt (foreshortening) cue for length is the next idea.
