/** How an SR6 moves its receiver, from its own measurements (mm, degrees): the stroke is 120 mm, sway
 *  and surge 60, twist 240°, pitch 50°, and roll lifts one side of the 145.5 mm wide receiver 30 mm.
 *  Seen from the front: x to the left, y towards the viewer, z up. It turns about a point near the
 *  sleeve's lower end. */

export interface Sr6Pose {
  stroke: number
  surge: number
  sway: number
  twist: number
  roll: number
  pitch: number
}

export type V3 = [number, number, number]

/** The sleeve, from the point it turns about: downwards, upwards, and its half width. */
export const SLEEVE = { down: 27, up: 184, r: 40 }
export const STROKE = 120
/** How far above the floor the lowest turning point is. */
export const LOWEST = 20

const rad = Math.PI / 180
export const ROLL_MAX = Math.atan(30 / 72.75) / rad
export const PITCH_MAX = 25

const u = (v: number): number => (v - 50) / 50

/** Where a point of the sleeve (from the point it turns about) is, the middle of the stroke being 0. */
export function place(p: Sr6Pose, [x, y, z]: V3): V3 {
  const [t, n, r] = [u(p.twist) * 120 * rad, u(p.pitch) * PITCH_MAX * rad, u(p.roll) * ROLL_MAX * rad]
  // Twist, then pitch (above 50 the top leans back), then roll (above 50 it leans to the right).
  const [x1, y1] = [x * Math.cos(t) - y * Math.sin(t), x * Math.sin(t) + y * Math.cos(t)]
  const [y2, z2] = [y1 * Math.cos(n) - z * Math.sin(n), y1 * Math.sin(n) + z * Math.cos(n)]
  const [x3, z3] = [x1 * Math.cos(r) - z2 * Math.sin(r), x1 * Math.sin(r) + z2 * Math.cos(r)]
  // Sway above 50 goes to the left, surge above 50 back towards the base of the machine.
  return [x3 + u(p.sway) * 30, y2 - u(p.surge) * 30, z3 + u(p.stroke) * (STROKE / 2)]
}

/** The sway and surge at which the sleeve's lower end stays where it is, with the shaft in its middle, however it
 *  leans. `k`: 1 = exactly that. */
export function centred(roll: number, pitch: number, k = 1): { sway: number; surge: number } {
  const [x, y] = place({ stroke: 50, surge: 50, sway: 50, twist: 50, roll, pitch }, [0, 0, -SLEEVE.down])
  const c = (v: number): number => Math.min(100, Math.max(0, v))
  return { sway: c(50 - (x * k * 50) / 30), surge: c(50 + (y * k * 50) / 30) }
}

/** An axis at a moment, from its points (at, pos, …); the middle where there are none. */
export function at(p: number[], t: number): number {
  let [lo, hi] = [0, p.length >> 1]
  while (lo < hi) {
    const m = (lo + hi) >> 1
    if (p[m * 2] <= t) lo = m + 1
    else hi = m
  }
  if (!p.length) return 50
  if (!lo) return p[1]
  if (lo * 2 >= p.length) return p[p.length - 1]
  const [a, b] = [p[lo * 2 - 2], p[lo * 2]]
  return p[lo * 2 - 1] + ((p[lo * 2 + 1] - p[lo * 2 - 1]) * (t - a)) / Math.max(1, b - a)
}

/** Sway or surge for what roll and pitch finally are (adjusted as they may be): a point wherever one of them has one. */
export function follows(axis: 'sway' | 'surge', roll: number[], pitch: number[], from: number, to: number, k: number): number[] {
  const t = new Set<number>()
  for (const p of [roll, pitch]) for (let i = 0; i < p.length; i += 2) if (p[i] >= from && p[i] < to) t.add(p[i])
  const all = [...t].sort((a, b) => a - b).filter((x, i, l) => !i || x - l[i - 1] >= 15)
  return all.flatMap((x) => [x, Math.round(centred(at(roll, x), at(pitch, x), k)[axis] * 10) / 10])
}

/** How it is looked at unless it was turned. */
export const FRONT = { a: 0.5, b: 0.3 }

/** A point as seen from the front, a little from the left and above: right and up, and how near. */
export function seen([x, y, z]: V3, a = FRONT.a, b = FRONT.b): [number, number, number] {
  const [x1, y1] = [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a)]
  const [z2, n] = [z * Math.cos(b) - y1 * Math.sin(b), y1 * Math.cos(b) + z * Math.sin(b)]
  const f = 900 / (900 - n)
  return [-x1 * f, z2 * f, n]
}

/** The time to draw (ms): runs on by itself and leans towards the player's reported time, which comes in steps and
 *  jitters, without ever going back. A jump (seek) is taken over at once. `speed` 0 = paused. */
export function tick(shown: number, passed: number, reported: number, speed: number): number {
  if (speed === 0 || Math.abs(reported - shown) > 200) return reported
  const step = passed * speed
  const off = reported - (shown + step)
  return shown + step + Math.max(-step * 0.5, Math.min(step * 0.5, off * 0.05))
}

/** The shaft, mm: how long, and how thick. */
export const SHAFT = { long: 150, r: 17 }

/** The line through the middle of the shaft, from its base up. It gives way to the sleeve: part of the sleeve's lean goes
 *  into its own, the rest into a slight curve. The deeper the sleeve, the less room there is. Sideways movement of the
 *  sleeve alone doesn't move it. */
export function shaftLine(p: Sr6Pose, n = 16): V3[] {
  const level = { ...p, sway: 50, surge: 50 }
  const [a, b] = [place(level, [0, 0, -SLEEVE.down]), place(level, [0, 0, SLEEVE.up])]
  const l = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2])
  const [x, y] = [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
  const k = 0.3 + 0.25 * Math.min(1, Math.max(0, p.stroke / 100))
  const floor = -STROKE / 2 - LOWEST
  const out: V3[] = []
  let at: V3 = [0, 0, floor]
  for (let i = 0; i <= n; i++) {
    out.push(at)
    // From a little lean at the base to more of it at the top.
    const s = k * (0.35 + (1.1 * i) / n)
    const d: V3 = [x * s, y * s, Math.sqrt(Math.max(0.1, 1 - (x * s) ** 2 - (y * s) ** 2))]
    at = [at[0] + (d[0] * SHAFT.long) / n, at[1] + (d[1] * SHAFT.long) / n, at[2] + (d[2] * SHAFT.long) / n]
  }
  return out
}

/** The sleeve's outside: how wide it is at a height (from the point it turns about). Open and widest below. */
export function sleeveWidth(z: number): number {
  const t = (z + SLEEVE.down) / (SLEEVE.up + SLEEVE.down)
  const waist = 1 - 0.14 * Math.sin(Math.PI * Math.min(1, t * 1.15))
  // The cap is rounded.
  const cap = t > 0.88 ? Math.sqrt(Math.max(0.12, 1 - ((t - 0.88) / 0.12) ** 2)) : 1
  return SLEEVE.r * (1 + 0.08 * Math.max(0, 1 - t / 0.08)) * waist * cap
}
