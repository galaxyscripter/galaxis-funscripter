# Galaxis Funscriptor — motion language

The values are `motion.css`; the boards and the app
use that same file. What things look like is DESIGN.md.

## 1. Principles
1. Motion says one of three things: where something came from, what was chosen, or that work is going on. Else nothing moves.
2. Elegant: it starts lightly and comes to rest slowly. It never keeps anyone waiting: the next click works at once.
3. Small: menus 8 px, pop-ups 16, pages 20, panels 40. Growth is at most 3 %, except a new point (10 %) and a tick.
4. Arriving moves and fades in. Leaving only fades, shorter. What stays on screen and changes place glides.
5. No bounce, overshoot, blur or parallax. Only opacity, translate, scale, mask (results), grid rows (unfolding) and the two edges of
   the chosen piece are animated.

## 2. Curves and times
| Curve | cubic-bezier | For |
|---|---|---|
| `--ease` arrive | .16, 1, .3, 1 | menus, pop-ups, panels, pages, points, ticks |
| `--glide` | .6, 0, .1, 1 | from one place to another: chosen piece, lines, switches, unfolding, drawing in |
| `--soft` | .3, 0, .3, 1 | colours, fades |
| `--leave` | .5, 0, .8, .4 | fading away |

| Time | | For |
|---|---|---|
| `--out` | 140 ms | everything that leaves |
| `--fast` | 160 ms | hover, colours |
| `--menu` | 240 ms | menus, status, ⓘ, presets |
| `--norm` | 320 ms | gliding, switches, pop-ups, toast, ticks, new points, fades of a place |
| `--slow` | 460 ms | panels, the device card, groups of a page, unfolding |
| `--long` | 800 ms | a result drawn in, a found control letting go |
| steady | 250 ms linear | progress, from one report to the next |

Loops: turning 900 ms linear · pulse 1.6 s · shimmer 1.6 s; only for waiting, and only once it takes longer than 300 ms.
The cover over the picture is the exception: there at once whenever the player moves or changes its size (a side panel, another tab, a
dragged edge), with the shimmer; the video plays on and is put in its new place underneath, once; then the cover fades, menu.

## 3. Never animated
The picture and everything that places it · boxes, dots and points on it · the playhead and the timeline's zoom and scroll · anything
being dragged · sliders and the curves that follow them · numbers · STOP beyond its press · a warning or stop appearing (there at once) ·
the visualizer (it draws what the device gets, by the clock).

## 4. What moves
**Answer** — hover and colours fast, soft. Pressed at once and 2 % smaller, eases back in norm. Tick and cross grow in, norm.
**Choose** — the chosen piece of a segmented selector or of the mode glides, norm; the line of tabs and steps likewise. The edge in front
takes 0.92 of the time, the one behind 1.12, so it stretches a little on its way. Chips, parts, tools and points only change colour.
**Open** — menus unroll from their button: 8 px and 3 % of their height, menu (upwards ones from below). ⓘ after 400 ms of pointing or at
once with a click. Pop-ups 16 px up and 1.5 % growth, norm, their shade fades. Device card 40 px from the right, slow. Toast like
a pop-up, stays 4 s. Esc or a click beside it: fades, out.
**Panels** — the player's edge glides over the panel or off it, slow, gliding; the panel lies still underneath. Closing is opening
backwards. The picture grows and shrinks along.
**Play and Studio** — the second bar rolls out or in, the dock grows or shrinks, the side panels slide; all slow, gliding, the cards
between follow.
**Change of page** — tabs and steps: the groups of the new page come 20 px from the side it lies on, slow, each 30 ms after the one
above, at most 150 ms in all; the old page is gone at once. Head and pinned buttons stay; in Studio the timeline's lanes fade, norm.
Library, Play, Studio: fade, norm.
**Unfold** — axis cards: height and opacity slow, gliding, the chevron turns along. No other height is animated.
**Above the timeline** — stays in its place; its content fades, norm. While a box is dragged it is at 35 %, fast. Dragged itself: at once.
**Status** — fades, norm; a warning is there at once.
**Points** — a new one grows from 90 %, norm. Removed: fades, out, the others move up at once.
**Generate** — new curves are drawn in from left to right with a soft edge, long, all axes together. Adjusting: curves follow at once.
**Found** — what "Go to A2" leads to is edged in the accent and lets go over long, once.
**Device** — the dot pulses while connecting. Connected, lost: at once.
**Fullscreen** — the controls fade in, fast, when the pointer moves, and out, slow, after 3 s. Presets unroll, menu; after a preset key for 1.5 s.
**Library** — pictures fade in when loaded, norm. Cards don't move on hover. Sorting, filtering and resizing: at once.

## 5. Reduce motion
From Settings > Appearance or the system. Nothing slides, grows, turns, pulses or is drawn; things fade in 120. Loops stand still.

## 6. In the app
`html.still` sets `--move: 0`; every distance is multiplied by it. Closing things stay mounted 140 ms with `.gone`, which takes no
clicks. Nothing may depend on an animation ending. Motion on the device has its own rules (presets 0.5 s, nudges 0.3 s) and isn't part of this.
