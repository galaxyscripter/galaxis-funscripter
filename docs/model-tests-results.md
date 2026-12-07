# Ready-made model tests: results (2026-12-08)

Setup: [model-tests-plan.md](model-tests-plan.md). Harness `tools/modeltest/` (Python, outside the engine, nothing wired in). Raw numbers in `tools/modeltest/results/`.
Score = share of hidden points whose guessed centre is within 0.25 of the box's longer side. Kept points are evenly spaced per part. **"line" = a straight line between the kept points** (do-nothing guess, same sample), so read each model against its own "line".
Section 2:39-8:59 (801 points) plus abigail-mac (small: few points). Today's tracker figures are from the earlier thread (its own protocol, not rerun here). All run in the cloud on CPU, no training.

| Part, kept | Today | Line | MediaPipe | SAM 2 tiny | CoTracker3 | YOLO11 pose |
|---|---|---|---|---|---|---|
| Left hand, 25 | 60 | 31 / 23 | **77** | 56 (n36) | 68 (n73) | 46 |
| Left hand, 50 | 70 | 36 / 47 | **83** | | 91 (n34) | 49 |
| Left hand, 100 | 79 | 48 / 54 | 84 | | 100 (n13) | 51 |
| Left hand, ~3/4 | 92 | 68 | 84 (89 with line fallback) | | | 49 |
| Right hand, 25 | 56 | 54 / 37 | 79 | 70 (n10) | **89** (n19) | 37 |
| Right hand, 50 | 84 | 75 / 67 | 86 | | 100 (n6) | 59 |
| Head, 25 | 95 | 80 / 83 | | | 98 (n48) | 92 |
| Head, 50 / 100 | 96 / 99 | 86 / 93 | | | 100 / 100 | 92 / 96 |
| Tip, 25 | 15-24 | 5 / 23 | | 38 (n21) | 33 (n43) | |
| Tip, 50 | 32-43 | 50 | | | 44 (n18) | |
| Base, 25 | 32 | 45 / 52 | | 9 (n11, mask lost 45%) | 35 (n23) | |
| Base, 50 | 49 | 43 | | | 57 (n7) | |

"Line" cells with two numbers are SAM-sample / CoTracker-sample. n = hidden points scored (small n means noisy; gaps under ~3 points are noise, and the data itself is ~90% accurate). SAM 2 and CoTracker3 ran on 3 and 6 random stretches per part, at every 4th frame (coarser on long gaps).
Abigail-mac (tiny samples): MediaPipe right hand 100% (n26, line 38); CoTracker3 right hand 86% (n7), tip 33% / 50% / 62% (n12 / 6 / 8; line 25 / 17 / 62), base 25% (n4).

## Findings
- **Hands: big win.** MediaPipe Hands (no prompts needed, Apache 2.0) beats today at 25, 50 and 100 kept points (left 77/83/84 vs 60/70/79); with plenty of points today's tracker is still better (92 vs 84-89). CoTracker3 does even better, but its weights are CC-BY-NC-4.0 (non-commercial): research/measuring only unless Tim keeps this personal.
- **Head:** no gain; already 95-99. YOLO is worse (92-96).
- **Tip:** SAM 2 and CoTracker3 land at 33-44% with 25-50 points, a modest gain over today's 15-43, and no better than a straight line at 50. Tip stays the hard part.
- **Base:** neither model beats a straight line. SAM 2 loses the mask. Not worth pursuing.
- **YOLO (last, as asked):** the ready-made one only knows people (nose, wrists): head 92-96, hands 37-59. Not kept. Ultralytics is AGPL anyway.
- **Unsure signal (forward vs backward CoTracker disagreement, AUC, 0.5 = chance):** left hand 0.80, base 0.76 (25 kept), tip 0.51 at 25 but 0.80 at 50, right 0.71 (n=2 bad). Usable for hands and base, unreliable for tip at 25. Samples are small.
- **Speed (CPU, 4 cores):** MediaPipe ~20 ms/frame; CoTracker3 ~0.4 s per tracked frame (reduced size); SAM 2 tiny ~3 s per frame. SAM 2 is too slow without a GPU.

## Not done
Combinations with our own Rust shaft tracker (SAM 2 outline + shaft tracker, CoTracker3 for base/tip alongside it) need the tracker built from Tim's Mac branches; only the model sides were measured, so combos are untested. Today's tracker was not rerun in this protocol (compare with the "line" column for context). Abigail-mac data is the copy saved before Tim's clean-up of inaccurate parts.

## Suggested next (Tim decides)
1. Keep MediaPipe Hands as an off-by-default hand helper: guess + unsure source, check in the real engine on both videos.
2. If a point tracker is wanted, test a permissively licensed one (TAPIR/BootsTAPIR) in the same harness before building anything.
3. Skip SAM 2 and YOLO for now.
