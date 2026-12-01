import type { Adjustment, AxisShape, Stretch } from './api'
import { AS_TRACKED, cleanShape, grow, isPlain } from './shape'

/** Generated points, put together stretch by stretch, and what is adjusted about them. Pure. Points are flat: at, pos, … */

const pairsOf = (p: number[]): [number, number][] => Array.from({ length: p.length >> 1 }, (_, i) => [p[i * 2], p[i * 2 + 1]])
const inside = (s: Stretch, t: number): boolean => t >= s.from && t < s.to

/** Puts what was generated for a stretch in place. `gaps`: only where there is nothing yet. */
export function splice(all: number[], piece: number[], s: Stretch, gaps: Stretch[] | null = null): number[] {
  const free = (t: number): boolean => !gaps || gaps.every((g) => !inside(g, t))
  const keep = pairsOf(all).filter(([t]) => !inside(s, t) || !free(t))
  const add = pairsOf(piece).filter(([t]) => inside(s, t) && free(t))
  return [...keep, ...add].sort((a, b) => a[0] - b[0]).flat()
}

/** Adds a stretch to a list of them; ones that touch become one. */
export function join(list: Stretch[], s: Stretch): Stretch[] {
  const out: Stretch[] = []
  for (const x of [...list, s].sort((a, b) => a.from - b.from)) {
    const l = out[out.length - 1]
    if (l && x.from <= l.to + 1) l.to = Math.max(l.to, x.to)
    else out.push({ ...x })
  }
  return out
}

/** Takes a stretch out of a list of them. */
export function without(list: Stretch[], s: Stretch): Stretch[] {
  return list
    .flatMap((x) => [
      { from: x.from, to: Math.min(x.to, s.from) },
      { from: Math.max(x.from, s.to), to: x.to }
    ])
    .filter((x) => x.to > x.from)
}

/** What is in force at a moment. */
export function shapeAt(list: Adjustment[], ms: number): AxisShape {
  return list.find((a) => ms >= a.from && ms < a.to)?.shape ?? AS_TRACKED
}

/** A stretch gets a shape of its own; what was set there before makes way. */
export function setAdjust(list: Adjustment[], s: Stretch, shape: AxisShape): Adjustment[] {
  const clean = cleanShape(shape)
  const rest = list.flatMap((a) => without([a], s).map((x) => ({ ...x, shape: a.shape })))
  if (!isPlain(clean)) rest.push({ ...s, shape: clean })
  rest.sort((a, b) => a.from - b.from)
  // Neighbours with the same values are one.
  return rest.reduce<Adjustment[]>((out, a) => {
    const l = out[out.length - 1]
    if (l && a.from - l.to < 1 && JSON.stringify(l.shape) === JSON.stringify(a.shape)) out[out.length - 1] = { ...l, to: a.to }
    else out.push(a)
    return out
  }, [])
}

function calm(p: [number, number][], least: number): [number, number][] {
  if (least <= 0 || p.length < 3) return p
  const out = [p[0]]
  for (const x of p.slice(1, -1)) if (Math.abs(x[1] - out[out.length - 1][1]) >= least) out.push(x)
  out.push(p[p.length - 1])
  return out
}

function smooth(p: [number, number][], window: number): [number, number][] {
  if (window < 2 || p.length < 2) return p
  const at = (t: number): number => {
    if (t <= p[0][0]) return p[0][1]
    let lo = 0
    let hi = p.length - 1
    if (t >= p[hi][0]) return p[hi][1]
    while (hi - lo > 1) {
      const m = (lo + hi) >> 1
      if (p[m][0] <= t) lo = m
      else hi = m
    }
    const [a, b] = [p[lo], p[hi]]
    return a[1] + ((b[1] - a[1]) * (t - a[0])) / Math.max(1, b[0] - a[0])
  }
  return p.map(([t]) => {
    let [sum, w] = [0, 0]
    for (let k = -4; k <= 4; k++) {
      const g = 5 - Math.abs(k)
      sum += g * at(t + (window * k) / 8)
      w += g
    }
    return [t, sum / w]
  })
}

/** One stretch, shaped. */
export function shaped(points: number[], shape: AxisShape): number[] {
  if (isPlain(shape) || points.length < 4) return points
  const p = smooth(calm(pairsOf(points), shape.micro), shape.smooth)
  const g = grow(
    p.map((x) => x[1]),
    shape.intensity / 100
  )
  return p.flatMap(([t], i) => {
    const v = shape.flip ? 100 - g[i] : g[i]
    const h = Math.min(100, Math.max(0, v + shape.height))
    return [Math.max(0, Math.round(t + shape.offset)), Math.round((shape.lo + (h * (shape.hi - shape.lo)) / 100) * 10) / 10]
  })
}

/** Everything, each stretch with its own shape. */
export function adjusted(points: number[], list: Adjustment[]): number[] {
  if (!list.some((a) => !isPlain(a.shape))) return points
  const out: [number, number][] = []
  let run: number[] = []
  let now: AxisShape = AS_TRACKED
  const flush = (): void => {
    out.push(...pairsOf(shaped(run, now)))
    run = []
  }
  for (const [t, v] of pairsOf(points)) {
    const s = shapeAt(list, t)
    if (s !== now) {
      flush()
      now = s
    }
    run.push(t, v)
  }
  flush()
  out.sort((a, b) => a[0] - b[0])
  return out.filter((x, i) => !i || x[0] > out[i - 1][0]).flat()
}

/** For a script version: generated where it was, elsewhere the video's own script or rest. */
export function complete(points: number[], made: Stretch[], own: number[], how: 'script' | 'rest', total: number): number[] {
  const gaps = without([{ from: 0, to: total + 1 }], { from: -1, to: -1 }).flatMap((all) => made.reduce<Stretch[]>((g, m) => without(g, m), [all]))
  let out = points
  for (const g of gaps) {
    if (g.to - g.from < 250) continue
    const fill = how === 'script' ? own : g.to - g.from > 900 ? [g.from + 400, 50, g.to - 200, 50] : []
    out = splice(
      out,
      fill.map((v, i) => (i % 2 ? v : Math.round(v))),
      g
    )
  }
  return out
}

/** What is generated, to be played: nothing from outside the stretches it was generated for. Between them
 *  the axis goes to its rest in half a second and waits there. */
export function playable(points: number[], where: Stretch[], rest = 50): number[] {
  if (!where.length) return []
  const all = pairsOf(points)
  const out: [number, number][] = []
  const list = [...where].sort((a, b) => a.from - b.from)
  list.forEach((w, i) => {
    const own = all.filter(([t]) => inside(w, t))
    if (!own.length) return
    const after = i ? list[i - 1].to : -Infinity
    const [first, last] = [own[0][0], own[own.length - 1][0]]
    if (first > 500 && first - after > 1200) out.push([first - 500, rest])
    out.push(...own)
    const next = list[i + 1]?.from ?? Infinity
    if (next - last > 1200) out.push([last + 500, rest])
  })
  return out.sort((a, b) => a[0] - b[0]).flat()
}
