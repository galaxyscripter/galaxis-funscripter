/** Place by clicks: one part placed at moment after moment, with a click each. Pure. Times in ms. */

/** The first frame of a moment, ms. */
export const onFrame = (ms: number, fps: number): number => (Math.round((ms / 1000) * fps) * 1000) / fps

/** Half a second is the most that counts as the same moment, however far apart the stops are. */
const reach = (step: number): number => Math.min(step * 0.4, 500)

/** Where a point already is close enough to a stop, the stop isn't needed. */
const near = (t: number, pins: number[], step: number): number | undefined => pins.filter((p) => Math.abs(p - t) < reach(step)).sort((a, b) => b - a)[0]

/** The next moment to place at after `from`; null = the end is reached. Moments that have a point are passed over. */
export function nextStop(from: number, step: number, pins: number[], end: number, fps: number): number | null {
  if (step <= 0) return null
  let t = onFrame(from + step, fps)
  for (let p = near(t, pins, step); p !== undefined; p = near(t, pins, step)) t = onFrame(Math.max(p, t - reach(step)) + step, fps)
  // Its last frame is the end's own.
  return t < end - 1000 / fps / 2 ? t : null
}

/** Where a pass begins: here, unless there is a point already. */
export function firstStop(at: number, step: number, pins: number[], end: number, fps: number): number | null {
  const t = onFrame(at, fps)
  return t < end && near(t, pins, step) === undefined ? t : nextStop(at, step, pins, end, fps)
}

/** How many are left, `from` included. */
export function stopsLeft(from: number, step: number, pins: number[], end: number, fps: number): number {
  let n = 1
  for (let t = nextStop(from, step, pins, end, fps); t !== null && n < 5000; t = nextStop(t, step, pins, end, fps)) n++
  return n
}
