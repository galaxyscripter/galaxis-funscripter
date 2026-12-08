# Stroke from distance to the base (2026-12-08) [experiment, nothing wired in]

Idea (Tim): track only the **base**. Stroke = how far hands / mouth / head are from the base over time; no shaft, no tip.
Harness `tools/basedist/` (Python; `mp.py` = MediaPipe Hands at pinned frames, `run.py` = scoring, numbers in `results.json`).
Truth = Tim's tip pins: `L = |tip - base|` at every tip-pin frame where a base pin lies within 5 s (base interpolated between its pins).
Signal = `|contact - base|` at the same frames. Video 1 = section 15 (124 frames), video 2 = sections 4+9 (91 frames).
**Truth is thin:** tip pins have a median gap of 32 frames (about 1 s, longer than a stroke), base and tip are almost never pinned on the same frame.
So this scores sample-level agreement (rank correlation `sp` over all frames, `within` = correlation inside runs of pins <= 2 s apart), not per-frame timing or turning-point timing. Timing could not be measured with these points.

| Signal (true base) | Video 1 sp / within | Video 2 sp / within |
|---|---|---|
| Left/right hand (Tim's pins) | +0.19 / +0.26 (left) | -0.28 / -0.14 (right) |
| Head/mouth (Tim's pins) | +0.42 / +0.18 | -0.71 / -0.59 (n=8) |
| MediaPipe hand nearest the base | **+0.43 / +0.34** | -0.21 / +0.06 |
| MediaPipe hand nearest Tim's hand pin (oracle pick) | +0.41 / +0.54 | n too small |
| Mean of hands + mouth | +0.43 / +0.31 | -0.27 / -0.16 |
| Contact method proxy (hand travel along its PCA axis, no base) | +0.47 / +0.31 (left) | -0.36 / -0.17 |
| Shaft baseline: tip+base line through 25 / 50 kept pins | +0.31 / +0.58 ; within +0.13 / +0.18 | +0.51 / +0.54 ; within +0.38 / +0.35 |

**Base noise (left hand, video 1):** true base +0.19, base noise 1 / 2 / 4 / 8% of picture height +0.18 / +0.18 / +0.25 / +0.28, line through 10 / 25 / 50 kept base pins +0.33 / +0.14 / +0.06, **fixed base point (no tracking at all) +0.36**.

## Findings
- **Base noise is not what breaks it.** Jitter up to 8% of the picture changes nothing, and a fixed base point is as good as the true moving base. Where the base is only a straight line from few pins it gets worse (50 kept: +0.06), but the true base is no better than none. The signal's value comes from the contact's own motion, which is the contact method.
- **The distance signal itself is weak.** On video 1 the best is +0.43 (rank, MediaPipe hand nearest the base), about the contact proxy (+0.47) and no better than the shaft line with 50 kept points (+0.58). On video 2 it is flat or reversed: the contact is often at the shaft's end or covered, so distance to base does not follow the visible tip-to-base length.
- Hands and mouth sometimes sit near the base and sometimes at the tip, so "nearest contact" jumps (nearest of hands+mouth +0.15 vs mean +0.43); picking which contact drives the stroke is the hard part, as in the contact work.
- Keep rule (better than today on both videos): **not met.** Nothing wired in.

## Caveats
Small samples (N 8-124; video 2 hands/head hardly pinned). Head/mouth centre = Tim's head box (mouth = 0.25 head heights lower). The truth L is the visible length, which tilt toward the camera shortens. Per-frame timing needs a denser truth (tip and base pinned together over a few strokes); 20-30 s of that would settle it.
