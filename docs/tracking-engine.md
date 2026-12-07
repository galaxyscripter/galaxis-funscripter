# Tracking engine

Code: `engine/core/src/track/` (Rust, plain CV, no AI, same on Mac/Windows). `mod.rs`: cuts → sections → follow boxes (forward and
back, minus camera motion) → signals → script points. Nothing there touches the device. [main]

## Modules [main]
`plan` pure data: sections between markers, parts, pins (where a part is at one moment) · `job` one video's background job + cache
(`.galaxy/<video>.track.gz` beside the video) · `follower` the contract for following one part (swap implementations per part kind) ·
`dots` per-part dots each followed alone; a covered dot is placed from visible ones and resumed when it looks right again ·
`cover` nine patches per box; one that stops looking like itself is hidden, memory frozen while hidden · `flow`/`align` camera motion ·
`moments` suggested moments · `signal` → `result` points + confidence per axis · `pose`, `fit`, `net`, `blend`, `steady`, `solid`, `region`, `frames`.

## Axis rules (Tim) [notes]
Stroke comes from hands/mouth/pelvis with dynamic shares (not summed). Direction = the "leader": whichever part moves along the shaft
most (hands lead if mouth rests on tip). Range = stretch mouth+hands cover together. Shaft is the orientation reference for handjobs.
Sway/surge compensate pitch/roll only when the partner drives, not when he drives.

## Data layers [notes]
0 sections · 1 observations · 2 3D scene · 3 interactions · 4 motion features · 5 generated · 6 edits. Adjust only changes what 3-4 recorded.

## Rework on branches (not in this repo) [notes]
- `tracking-overhaul` / `studio-r13`: `track/rig.rs` virtual scene (shaft cylinder fixed length per section, head egg, hand plate/grip band),
  per-frame state bits, `features.rs`, `inspect.rs` (API `sceneAt(ms)`, `toLook(sectionId)`, `suggest`), `review.rs`. SAVED_VERSION stays 2
  (new fields optional). Flags Gen.carry/bridge/lead default ON, unmeasured.
- Plan "fewer corrections" (steps 0-9; 8 sound DROPPED, 9 library analysis backburner): section whole video, looks for all parts, re-find by
  looks + unsure reasons, camera zoom/rotation from background (background box removed), pre-pass, multi-pass + questions, layers
  (`layersAt/setLayers/removeLayers/layerChanges`), 3D hands/shaft/head. Decision: build features first, tune accuracy at the end.
  Measured (head, keep 8, 80 pts): 18 bad boxes; bad = box grows 1.2-1.5x, sticks to background/body, q high; blind spot = confident wrong follow.
  "Unlike looks" check built but off (`GALAXY_LIKE_AT` 0). Hands: twist deg (0 = knuckles to camera), grip 0-1.
- `contact-tracking` (built 2026-12-07, 3 commits on studio-r13 52fb602, not merged): `track/contact.rs`, `Depth::Contact` per section.
  Stroke from what touches the shaft (hands/mouth), none touching = hold; range from travel / part size through feel curve; zone = clicks >
  base/tip boxes > guessed (PCA, base = lower end). Gen: exaggerate .5, least .25, ceiling 450 %/s, keep .6, idle hold. UI: "Stroke follows:
  The shaft | What touches it", Shaft zone card (Z), Touching Auto/Yes/No (N). For blowjob/handjob; riding keeps the shaft method.
  Open: depth loss OK?, SR6 feel, no "is anything touching?" question yet, unmeasured on real scenes.

**Project rule:** keep a tracking change only if measurements on Tim's own points say so (`npm run track:baseline`, needs his video dir).
