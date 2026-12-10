# Generate + Adjust plan (Tim's structure, 2026-12-10, to approve)

Mockups (out of date: base boards still show views, which are gone; popouts/overlays to redo): canvas page **gen** (https://claude.ai/artifact/4wbEkYwFHD8TF23Cpw14uj), boards G1-G4 dark + light.
Code checked: `claude/studio-models` on Tim's Mac (cc14ae8). Every explanation (card, section, control) sits behind an ⓘ.

## Jobs
- **Generate** = as accurate to the tracking as possible. Use it once tracking is good. No feel controls here.
- **Adjust** = feel and style (intensity, range, speed), and fixing what accuracy leaves (e.g. not enough intensity). Per stretch.
- Nothing is final until **Save**. Note for the Editor step: decide how live layers (Stroke adjustment, Adjust) treat hand edits.

## Generate
Scope: whole section, or one part of it (Highlight range on the timeline), per axis.
Timeline: each axis has its own block row under Sections (no views any more), split like section blocks; **generated = green (axis colour),
not generated = grey**. Click a block + Generate makes just that piece.

Glitch guard (trial, shown ONLY as highlights on the timeline lanes, no overlay cards; Tim decides after testing): jump filter (impossible one-frame
leap that comes back), size check (box grows/shrinks > ~40 % for a few frames), flicker merge (in/out < 0.3 s), skip
low-confidence model frames. Removed frames are filled by blending the part's movement before and after.

Driver missing in a frame: blend that part's movement before and after across the gap (not a setting).

**Stroke card** (switch = generate this axis)
- **From**: one or more parts. More than one shows a **Priority** fold (accordion inside the card, not a popup): sliders that
  always sum to 100 % (head 50→90 = hands 10).
- **Range**: Exact (default) / Movement. Movement re-centres on the shaft (base, stomach) so it does not drift.

**Multi-axis card**: one card holding its global settings at the top and three sub-cards below (Pitch & Surge, Roll & Sway,
Twist). Sub-cards are flat folds, not raised cards (DESIGN rule: no card in a card).
- **Scale**: degrees of angle that count as full travel (default ±30°). Applies to roll and pitch, and to sway/surge when linked.
- **Center base**: when roll/pitch happen, sway/surge keep the Fleshlight's base centred. Centre = where the shaft, base and
  stomach are.

**Pitch & Surge card** — pitch = angle of the driving part to the shaft.
From · Range Exact/Movement · Invert pitch · Invert surge · **Link** (unlinked: surge gets its own From, Invert, Range).

**Roll & Sway card** — roll = angle of the driving part to the shaft.
From · Range Exact/Movement · Invert roll · Invert sway · **Link** (same as above).

**Twist card**: From · Range · Invert twist · **Smoothing** (twist tracking is noisy; higher = more even, lower = closer to tracker).

Removed (Tim): deepest/shallowest, mouth over hands, touch/reach/moving, even out, detail, sensitivity, face/hand lost (tracker's
job), carry tip, tip counts most, roll/pitch/twist-from selects (the driver decides), sway+surge follow base, along, Fit, Steadiness.

## Adjust
Same card style per axis: Stroke, Pitch & Surge, Roll & Sway, Twist. No switches. Axes not generated: grey and folded.
Each axis (each of the four axes in a linked pair has its own values):
- **Intensity**: strokes longer/shorter around their own middle.
- **Range** lo-hi + **speed threshold** (fold inside the card): points outside the range are scaled in; but where the move is at or below the
  threshold speed, the points are moved (shifted), not shrunk, so small moves near the edge keep their size.
- **Even out** (was Smoothing): evens speed/size across strokes in a stretch without moving where they are on the shaft
  (slow drift up or down is kept).
- **Round turns** + fold with the threshold for what counts as a turn.
- **Speed limit**: lowers the distance between two points, shrinking both ends evenly toward their middle; never moves timing.
- **Skip tiny moves** (More): removes points that barely change the curve (whether the point is there or not hardly shows).
  Same maths as the automatic point reduction on save, but a visible amount you set.
- **Timing** offset (More).

Multi-axis global in Adjust: **Stroke adjustment** — lowers stroke height the more the combined roll+pitch angle leaves centre
(less fall-out). One setting, subtle, default ~20 %. Updates live as things change.

**Order** (first → last): Even out → Intensity → Range (+threshold) → Stroke adjustment (needs final roll/pitch) → Round turns
→ Speed limit → Skip tiny moves → Timing → point reduction on save (automatic; only drops points whose removal changes the
curve by less than ~1 %, so feel is kept).

## Does Generate work with model tracking? (code check)
`lead::apply` writes model head/hand boxes into the same `Raw` boxes (pixels) that `build` reads, so yes. To check on Abigail
Mac's video: face box shape vs hand-drawn head box, model jitter, no stroke where base/tip are missing.

## Build order (Sonnet)
0. Run Generate on Abigail Mac's video. 1. Generate cards + axis block rows + per-piece generate. 2. Multi-driver priority popout +
gap blending. 3. Multi-axis globals (scale, center base), link/unlink. 4. Glitch guard with marks. 5. Adjust cards and the order
above (new: range threshold, even out, round turns, speed limit, tiny moves by speed, stroke adjustment, auto point reduction).
