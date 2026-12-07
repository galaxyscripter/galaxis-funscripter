# Plan: test ready-made tracking models [PLAN ONLY, awaiting Tim's approval]

**Flag:** this goes against the earlier "no AI in the tracker" decision. So: experiments only, off by default, harness lives in `tools/modeltest/` (Python, outside the engine). Nothing ships unless it measures better than today's tracker. No training anywhere.

## Candidates (all pretrained, no training)
| Model | Use | Licence (verify in step 0) |
|---|---|---|
| SAM 2.1 tiny / small | follow an outline (mask) of head, hands, shaft from a few prompt points; box = mask bounds | Apache 2.0 (code + weights) |
| CoTracker3 | follow points (base, tip, head centre) through occlusion | code/weights likely CC-BY-NC (non-commercial): if so, research-only, cannot ship |
| MediaPipe Hands | 21 hand landmarks per frame, no prompts | Apache 2.0; hands only (no head/base/tip) |
| YOLO | last, only after all above; needs a licence check (Ultralytics is AGPL) | later |

## Scoring (same as "Make tracking match my points", so numbers compare directly)
Section 2:39 to 8:59 (801 points), then the abigail-mac video if on the Mac. Per part (head, base, tip, hands), hide points, track from the kept ones, count hidden points landing within a quarter box. Kept fractions: ~3/4, 100, 50, 25 points per part. Baseline to beat: 81% at ~3/4, 77% at 100, 56% at 25 (68% at 50); tip and base weak, head 99%. Also record: flagged "unsure" vs truly bad, seconds per video-minute.
How each model uses the kept points: SAM 2 gets them as prompts (box or point) and propagates forward and back between neighbours; CoTracker3 gets them as query points; MediaPipe needs none (nearest landmark to the part).
Ground truth (Tim, 2026-12-08): inaccurate parts were removed from abigail-mac; the two videos are ~90% accurate overall and Tim's points ~95-100%. So the scored hit rate has a ceiling near that: report each result also as a share of that ceiling, and treat gaps under ~3 points as noise.
Keep rule: a model is kept per part only if it beats today's tracker by at least 3 points at the same kept count, on both videos if both run.

## Runs (order)
0. **Setup + data (Mac, ~15 min):** copy the 6-minute cut plus its `.galaxy/<video>.track.gz` points to the cloud (device staging, a few hundred MB), or run on the Mac. Cloud needs `pip install torch (CPU)`, `sam2`, `cotracker`, `mediapipe`; weights are small downloads: SAM 2.1 tiny/small ~150-180 MB, CoTracker3 ~100 MB, MediaPipe ~10 MB. Check licences and that the proxy allows the downloads.
1. **Scorer reproduces the baseline** (cloud, ~10 min): same numbers as today, else stop.
2. **MediaPipe Hands** (cloud CPU, ~15 min): hands only.
3. **SAM 2 tiny, then small** (cloud CPU ok at 10 fps frames, est. 30-90 min per model per part set; Mac GPU/MPS est. 5-10x faster): all parts, 4 kept counts.
4. **CoTracker3** (cloud CPU est. 1-2 h; Mac MPS est. 15-30 min): base, tip, head.
5. **Combos** (cloud, ~30 min each, reuse saved outputs): (a) SAM 2 outline + our shaft tracker, (b) CoTracker3 for base/tip + ours for the rest, (c) disagreement between models and ours as the "unsure" signal: does it flag the bad boxes better than today's 1 in 18, with few false flags.
6. **YOLO** only after 2-5 are reported.
Run times are guesses until step 1 runs; I will report real ones.

## Needs Mac or GPU
Nothing hard-requires them. Cloud (4 CPU cores, no GPU) can do every step, slowly. The Mac (MPS) is only faster, and the abigail-mac video is only on the Mac, so that run needs the file copied to the cloud or run there. I will not use Remote Control on the Mac (it draws on Tim's plan).

## Output
One table per model and combo against the baseline, written to this file's follow-up `docs/model-tests-results.md` (short), plus a recommendation. Integration (a `follower` implementation, runtime choice such as ONNX, shipping size) is a separate decision after results.
