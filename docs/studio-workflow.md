# Studio workflow

Steps bar: **Sections → Track → Generate → Adjust → Edit → Save** (`src/shared/steps.ts`; on `main` Edit is not yet a step: it is
Sections, Track, Generate, Adjust, Save [main]). Step dots show "edited", not ticks [notes].

1. **Sections** [main]: split video at action/camera changes. Section = what happens (named); views A, B, C = camera angles; same view
   returning shares tracking (A1, A2). Sections tab is deliberately left as is (Tim 2026-12-05).
2. **Track** [main]: add parts (head/mouth, hands, stomach, base, tip, ignore box). New part is analysed, suggested moments
   to place it at (box, covered, or off screen), then followed forward and back; amber stretches = unsure, fix box, it re-follows.
   Order: hands and head, stomach, base+tip. Part chips: check = tracked next, amber dot = to do.
3. **Generate** [main]: per axis (stroke, roll/sway, pitch/surge, twist) choose the driver(s); generate; curves draw in.
4. **Adjust** [main]: range, intensity, smoothing, timing per axis or pair; visualizer shows device output without a device.
5. **Edit** [notes]: point-level editing of generated curves (Adjust only changes what the motion layers recorded).
6. **Save** [main]: as a script version of the video or export funscript files beside it.

**Added on studio-r13 [notes]:** per-part 3D shapes (Boxes/Shapes/Both, key S; egg for head with mouth marker, grip band for hand,
sleeve for mouth/vagina on shaft), "To look at" card (reasons: Lost, New look, Too fast, Grew fast, Covered long), pre-pass
("Place the parts" at 5-10 moments; Space = guess right, C = covered/layer change, O = off screen, Esc = done), pass names
Rough/Learn/Track again/Check, 3-5 one-click questions (which one, which in front, is it here), Layers list (key L; right-click
bring forward/back; opacity slider), Mix card in Adjust.

**Removal pass in progress [notes]:** Tim asked to remove views, analyse, layers, overlays, grip, place-by-clicks, dots, outline,
ignore box on another thread. Treat those as unstable until that lands; update this file then.
