# Galaxis Funscriptor — design language

Drawn on boards (dark and light, every element in every state).
The values are `galaxy.css`; the boards and the app use that same file, so they can't drift apart. Change the board, then
the file. Motion has its own document (MOTION.md).

## 1. Principles
1. The picture and the script come first; everything else is grey.
2. Colour means something, always the same thing. If it means nothing, it has no colour.
3. One main action per place, in the same spot: pinned at the bottom of its panel.
4. What to do next appears once, never twice.
5. One control for one job, one size in one row, one left edge in one group.
6. Plain words, sentence case, no text that repeats what the control already says.

## 2. Colour
Two appearances, dark and light. No themes and no own accent.

| Role | Dark | Light | Only for |
|---|---|---|---|
| Window | #070707 | #C3C8D0 | behind everything |
| Panel | #121212 | #E9ECF1 | player, panels |
| Card | #1B1B1B | #FFFFFF | a group that belongs together |
| Field | #0B0B0B | #D3D8E0 | fields, the inside of selectors |
| Lane | #0B0B0B | #FBFCFE | lanes and graphs: the lightest in light mode, so curves stand out |
| Control | #282828 | #CFD5DE | buttons, chips |
| Hover | #323232 | #BFC7D3 | pointed at |
| Chosen | #464646 | #A9B4C4 | the chosen one of a selector |
| Pop | #202020 | #FFFFFF | menus, pop-ups, the element above the timeline |
| Text | #FFFFFF | #0B0F16 | reading |
| Quiet | #A6A6A6 | #46505F | labels, hints |
| Off | #626262 | #8F99A8 | switched off |
| **Accent** | #38B6FF | #0068E0 | main button, chosen mode, step and tab, highlight, chosen part, playhead, focus, progress, a driver’s tick, a handle to move something by |
| **Amber**, filled | #F5A524 | #FF9D00 | warnings and what needs action |
| **Amber**, text | #F5A524 | #A35200 |  |
| **Red**, filled | #C9210F | #D61A00 | stop, delete |
| **Red**, text | #FF4B33 | #D61A00 | no script, tracking stopped, not possible |

Text on a filled accent is #04121C (dark) or white (light). Light mode is cool, with more contrast and more saturated colour than dark.

**Scripts** (curves, axis icons, heatmaps, the visualizer’s sleeve; nothing else is green):

| | Stroke | Roll | Sway | Pitch | Surge | Twist | Vibe | Suction |
|---|---|---|---|---|---|---|---|---|
| Dark | #14B8A6 | #2E9E57 | #86DCB4 | #6F9E1C | #A6DC56 | #0F7F78 | #4F7F5C | #9FB8A4 |
| Light | #00877A | #00782F | #009A63 | #4A7500 | #5F9200 | #00504D | #2F6B45 | #4F7F62 |

Before an adjustment a curve is grey; after it, in its colour.

**Behind a script** (lane, graph, heatmap) the lane's colour has a little of the axis's colour: 13 % dark, 11 % light. A pair takes
its first axis's. Lanes of parts and pictures have none.

**Heatmaps** say how intense by height and by colour: height = intensity to the power of 1.7, colour from 16 % to 100 % of the axis’s
colour, and above 62 % of the intensity towards white (dark) or near black (light). Calm is almost nothing, peaks stand out.

**Sections** are saturated: Blowjob #C4008F · Handjob #FF2FB3 · Cowgirl #7A1FFF · Reverse cowgirl #A94DFF · Missionary #FF6FD0 · Doggy #5A12C9 · Footjob #D13DFF · Titjob #8A0FA3 · Grinding #C98BFF · Jerking off #FF9EDE · Cutaway #8F5FC7. Own names take the next
shade not in use. **Views** have their section’s hue with little colour (saturation 26 % dark, 34 % light), one step lighter (dark) or
deeper (light) per letter, so they read as parts of it. Not named = grey. Text on them is white or #120A10, whichever reaches 4.5:1.

**Not allowed:** accent on sliders, switches, checks, icons or status dots; white filled buttons; green, purple or pink for
controls; amber for a choice; red for emphasis.

## 3. Type
| Role | Font | Size / line | For |
|---|---|---|---|
| Big | Kode Mono Bold, capitals | 20 / 26 | pop-ups, library |
| Title | Kode Mono Bold | 15 / 20 | panels; app name and STOP in capitals |
| Body | Avenir Next Regular | 13 / 18 | everything you read or press |
| Small | Avenir Next Regular | 12 / 16 | labels, hints, small controls |
| Graph | Avenir Next Regular | 10 / 12 | graphs, view names, badges |

No bold except titles. Nunito Sans where there is no Avenir Next. Numbers that change are tabular. Ellipsis instead of wrap
in one-line places, with the whole text as tooltip.

## 4. Space, corners, heights
4 label and control, parts of one control · 10 between controls · 14 rows and the inside of cards · 20 groups · 28 edges of
a panel, also left and right of everything between a panel's head and its pinned foot, also while scrolling.
Corners: 4 controls · 8 cards, menus, pictures · 12 player, panels, pop-ups. Round: switches, knobs, dots.
Heights: 24 small · 32 standard · 40 main, and buttons beside it. Segmented: 24 inside 4.
A panel under the player has no corner on that side. Nothing sticks out of its panel.

## 4b. Depth
Barely there: noticed only if it were missing. No borders on cards, panels, menus or chosen things; an edge is only for focus, a field
being typed in, an open select and the chosen section.
- **Cut in** (`--sh-well`): fields, selectors, lanes, the scroll bar, a pressed button.
- **On top** (`--sh-control`): buttons, chips, parts. **Raised** (`--sh-raised`): main and red buttons, what is chosen.
- **Cards** (`--sh-card`), **panels** (`--sh-panel`), **floating** (`--shadow`): softer and larger the higher they lie.
- **Bars** (`--sh-bar`): a shadow under the lowest bar, the second one where there is one.
- **Paper** (`--paper`): a fine grain with a few fibres on every grey: panels, cards, controls, fields, selectors, lanes. Weaker in
  dark mode. Never on the accent, amber, red, sections, views, scripts or the picture.
- **Text on colour** has a 1 px shadow under it: dark under white text, light under dark text. Nothing else has text shadows.

## 5. Alignment
- One left edge per group. Headings, rows, chips and cards of a panel start at the same x.
- A label and its ⓘ are 6 apart, always. ⓘ is centred on the label's line.
- A row's items share one centre line; what ends a row ends at the panel's right edge.
- A menu's heading starts where its items' text starts.
- Text beside a button is centred on the button; padding round a floating element is 14 on all sides.
- The timeline's lanes, ruler and scroll bar share left and right edge, to the pixel.

## 6. Icons
One weight: 1.75 on 24, round ends. 20 in 32 (bars, timeline tools, panel heads) · 16 in 24 (rows) · 16 beside text, 6
apart · 14 chevrons · 12 in chips and checks. Text colour, never their own; only axis icons take their axis's colour. An
icon means one thing everywhere: wave = generate, sleeve over shaft = visualizer, sliders = this panel, warning triangle =
check it, ⓘ = explanation, cross = not chosen, × = close.

## 7. Elements
Every one has rest, hover, pressed, focus and off; a busy one says what it is doing.

**Buttons** — Main (accent, 40, one per place, pinned) · Standard (32) · Beside a main one (40) · Small (24) · Needs action
(amber) · Delete, STOP (red) · Refuses (red text) · Link (12, underlined) · Split: a choice that belongs to a button is
joined to it, opens upwards at the bottom of a panel. A step that isn't there yet (Editor) is off. Off = panel grey with grey text, and the status says why.
**Icon buttons** — 32 or 24, hover = grey square, chosen = chosen grey. Switched off = off grey, without a square.
**Mode** (Library, Play, Studio) — chosen one filled accent. **Steps** — number in a circle: accent = here, tick = done.
**Tabs** — accent line of 2 under the chosen one.
**Segmented** — one of 2 to 5. **Chips** — several, or a filter. **Select** — one of many. **Choose or type** — a select you
can write in. **Menu of several** — checks, stays open. **Switch** — on or off, at once. **Check** — part of what a button
will do.
**Drivers** — a chip with accent tick (drives) or grey cross (doesn't). **Parts** — chip, chosen = soft accent; check = tracked next; amber dot = something to do.
**Slider** — label and ⓘ left, value right, bar below. Grey line, light knob. Changed values may have Reset after the label.
**Range** — two knobs. **Number** — 64 wide, centred. **Stepper** — − value +. **Field** — accent edge while typing, red
edge when it isn't possible.
**Points and their buttons** — Add a point here, then Place by clicks with its ⓘ last.
**Card** — groups controls that belong together: a part, an axis, what is saved. Never a card in a card.
**Tile** — one number with its name. **Facts** — name left, value right, 4 apart.
**Status** — the one line above the pinned buttons, for everything at once: the most pressing thing, or how many there are. Icon amber
or red only when something is needed. With nothing behind it, plain text; else a 32 high button with a chevron that opens a menu
upwards: one row per view or per thing, each with at most one small button (Go to A2, Track again, Analyse again, Confirm).
**Above the timeline** — what to do in the picture next: place by clicks, analysing, stopped, new part, moments, unsure.
Never repeats a button of the panel.
**Progress** — 4 high, accent, 10 below its row. **Toast** — what happened, with Undo where there is one; 4 s.
**Menu** — 32 a row, 4 round it; rules between groups; red for delete, last. **ⓘ** — title, one or two sentences, 260 wide.
**History** — full dot = change, hollow = something chosen. **Badge** — 16 high, 10. **View** — letter and number in its tint.
**Points container** — cut in, four across, at least 2 rows and at most 4, then it scrolls inside. **Points** — white dot = yours · hollow = found, still to place · amber = new since tracked, or covered · grey = off screen ·
red = not this.
**Empty** — icon, one line, one button. **Loading** — card-shaped shimmer where the thing will be.
**Scroll bar** — 8 wide, grey, inside the panel's padding.

## 8. Timeline
Tools left (20 in 32) · rows: sections 20, views 20, then lanes · playhead accent · highlight soft accent with accent edges ·
unsure amber, 6 high on the views row · points 8, turned 45°. Track: the chosen part's bar accent, others grey. Generate and
Adjust: curves in their axis's colour; Adjust shows only the chosen axes, with the curve from before in grey.
Click a section or a view: its start. Click a lane: that place. Drag: scrub. Double-click a name: rename.

## 9. On the picture
Always light on dark, in both appearances. Parts: white edge (55 %), name on black; the chosen one accent with corner
handles and dots. Covered = dotted. Ignore = dashed, hatched. Unsure = amber. Dot seen = white, hidden = dashed. In Sections
no boxes; in Generate, Adjust, Editor and Save all at 35 %, not movable.

## 9b. Visualizer
Sleeve: the stroke's teal, hologram (thin rings, brighter edges, a soft glow) or Solid. Shaft: neutral skin grey, round top, leans and
bends with the sleeve. The shaft goes in through the opening: the sleeve's
front edge lies over it, inside it takes the sleeve's colour and the canal widens round it; in Solid it disappears inside. Twist line: white, on the light canvas near black. Over a picture always the dark version; the light one only over
a light editing canvas. Frame corners and bar appear while it is pointed at. What is grabbed to move
something (the handle) is accent.

## 10. Panels
Head: title, one line of facts, 28 round it. Middle scrolls, 28 left and right. Foot: pinned, status then buttons, 28 round it,
a line above it. No preview graphs in a panel when the timeline shows the same. Pop-ups keep one size for all their tabs.

## 11. Words
Say what it does, not how. Verbs on buttons ("Track from here"), nouns on labels ("Smoothing window"). Numbers with a space
and a unit ("80 %", "40 ms"). Nothing = "Off". No exclamation marks.
