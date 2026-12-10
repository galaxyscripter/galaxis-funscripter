# Generate tab plan (2026-12-10, to approve)

Mockups: canvas page **gen** "Generate tab: controls (to approve)", boards G1-G3 dark + light
(https://claude.ai/artifact/4wbEkYwFHD8TF23Cpw14uj). Code checked: `claude/studio-models` on Tim's Mac (cc14ae8).

## Split of jobs (keep the two steps)
- **Generate** = how tracking becomes motion: which part drives each axis, how depth is read, what happens when a part is lost.
  Changes re-generate (0.5 s after the last change). Engine: `Gen` in `engine/core/src/track/result.rs`, `GenOptions` in `api.ts`.
- **Adjust** = shape of the output, instant, per stretch: range, intensity, smoothing, invert, offset... `AxisShape` in `api.ts`.
- Scope at the top of both: **Only A1 / All of view A / Whole video** (default: all of the view). A section with its own
  settings says so and has **Same as view A** to drop them.

## Generate tab (G1, G2)
Basic = always shown. Advanced = under **More** in each card. *New* = engine has no knob yet.

**Stroke card**
| Control | Type | Default | Level | Engine |
|---|---|---|---|---|
| From: Whoever leads (auto) / Hands / Mouth / Hips | select | auto | basic | `parts`, `strongest`, `lead` |
| Depth: Exact / Fit / Movement | segmented | Fit | basic | `depth` |
| Steadiness (calms model jitter before scripting) | slider Off-Strong | Medium | basic | *new* |
| Deepest is here / Shallowest is here | 2 buttons at playhead | not set | basic | `top`, `bottom` |
| Mouth over hands | slider 0-100 % | 60 % | adv | `mouth` |
| Range from what touches the shaft | slider | 100 % | adv | `touch` |
| Other parts add to the range | slider | 100 % | adv | `reach` |
| Only as much as they move | slider | 70 % | adv | `moving` |
| Even out strokes | slider | 0 % | adv | `even` |
| Keep the shape between turns | slider | 0 % | adv | `detail` |
| Sensitivity | slider 0.5-2× | 1× | adv | `sense` |
| Padding around the parts | slider 0-2 | 0 | adv | `pad` |
| Face or hand lost: Hold / Fill in / Pause | segmented | Fill in | adv | `bridge` + *new* hold/pause |
| Carry the tip on a fixed shaft | switch | on | adv | `carry` |
| Tip counts most | switch | on | adv | `tip` |
| Use audio for timing | switch | off | adv | existing option |

**Multi-axis card** (switch in the header turns all extra axes off)
| Control | Type | Default | Level | Engine |
|---|---|---|---|---|
| Amount | slider 0-200 % | 100 % | basic | existing "Multi-axis intensity" |
| Roll from: Shaft lean / Head tilt / Off | select | Shaft lean | basic | `lean`; head tilt *new* |
| Pitch from: Head nod / Shaft tilt / Off | select | Head nod | basic | `solid`; source pick *new* |
| Twist from: Her hand turning / Off | select | hand | basic | `solid` (hand twist deg) |
| Sway and surge follow the base | switch | on | basic | `along` > 0 |
| Straighten towards the base | slider | 80 % | adv | `settle` |
| Pitch the other way | switch | off | adv | `other` |
| How far sway goes along | slider | 100 % | adv | `along` |

Why these sources: the head often drives pitch/roll (fusion decision 2026-12-08); with models leading, Face Landmarker gives
head tilt/nod directly, so it becomes a pickable source.

## Adjust tab additions (G3)
Keep what is there (Range two-handle, Intensity, Smoothing, Invert basic; Height, Skip tiny moves, Timing under More). Add:
| Control | Type | Default | Level | Engine |
|---|---|---|---|---|
| Speed limit (red marks on the curve where it clips; "3 places over") | slider 100-600 /s | device's limit | adv | *new*, per axis |
| Points: Every frame / Turns / Fewest | segmented | Turns | adv | `generate::simplify` exists, not wired |
Smoothing default for model-led sections: 40 ms stroke, 80 ms other axes (models jitter more than the tracker).

## Generate still works with model tracking? (code check)
Yes in principle: `lead::apply` (plan.rs) writes the models' head/hand boxes back into the same `Raw` boxes, in pixels, that
`build` reads, so Generate uses them with no change. Risks to check on Abigail Mac's video:
1. Face Landmarker box is shaped differently from a hand-drawn head box (ratio 1.6-2.6), so mouth depth may sit higher/lower:
   Fit hides it, Exact shows it. Deepest/Shallowest buttons fix it.
2. Model jitter goes straight into the stroke: hence Steadiness.
3. Stroke needs Base and Tip boxes (`axis_of`); sections tracked with models only and no base/tip give no stroke.

## Build order (Sonnet)
0. Run Generate on Abigail Mac's video, look at the curve, note risks 1-3.
1. Regroup existing controls into Stroke / Multi-axis cards with More folds, scope row, auto re-generate.
2. Steadiness (smooth model boxes before scripting) + lost-part Hold/Fill in/Pause.
3. Axis source selects (head tilt for roll, head nod for pitch).
4. Adjust: speed limit per axis with clip marks; Points via `simplify` (preview + save).
