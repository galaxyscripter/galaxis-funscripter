import type { AxisShape } from './api'

/** Top, bottom and intensity of a tracked axis: plain arithmetic, used for the script and the graph alike. */
export const AS_TRACKED: AxisShape = { lo: 0, hi: 100, intensity: 100, height: 0, smooth: 0, micro: 0, offset: 0, flip: false }

export function cleanShape(s: Partial<AxisShape> | undefined): AxisShape {
  const n = (v: unknown, lo: number, hi: number, d: number): number => (typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d)
  const a = n(s?.lo, 0, 100, 0)
  const b = n(s?.hi, 0, 100, 100)
  return { lo: Math.min(a, b), hi: Math.max(a, b), intensity: n(s?.intensity, 0, 300, 100), height: n(s?.height, -50, 50, 0), smooth: n(s?.smooth, 0, 1200, 0), micro: n(s?.micro, 0, 40, 0), offset: n(s?.offset, -1000, 1000, 0), flip: !!s?.flip }
}

export const isPlain = (s: AxisShape): boolean => s.lo === 0 && s.hi === 100 && s.intensity === 100 && !s.height && !s.smooth && !s.micro && !s.offset && !s.flip

/** Movements smaller than this aren't strokes and never grow (as in the engine's gain.rs). */
const SMALL = 5

function turns(p: number[]): number[] {
  const n = p.length
  const out = [0]
  let [lo, hi, dir] = [0, 0, 0]
  const push = (i: number): void => {
    if (i !== out[out.length - 1]) out.push(i)
  }
  for (let i = 1; i < n; i++) {
    if (p[i] >= p[hi]) hi = i
    if (p[i] <= p[lo]) lo = i
    if (dir >= 0 && p[hi] - p[i] >= SMALL) {
      push(hi)
      dir = -1
      lo = hi = i
    } else if (dir <= 0 && p[i] - p[lo] >= SMALL) {
      push(lo)
      dir = 1
      lo = hi = i
    }
  }
  if (dir) push(dir > 0 ? hi : lo)
  push(n - 1)
  return out
}

/** Every stroke's length times `k`, around its own middle: both ends move by the same amount. */
export function grow(p: number[], k: number): number[] {
  if (p.length < 2 || k === 1) return p.slice()
  const t = turns(p)
  const m = t.length
  const at = (j: number): number => p[t[j]]
  const mid = t.map((_, j) => ((j ? at(j - 1) : at(1)) + 2 * at(j) + (j + 1 < m ? at(j + 1) : at(j - 1))) / 4)
  // Room: both ends of a stroke stop together where the first one meets the edge.
  const room = t.map((_, j) => {
    const d = at(j) - mid[j]
    if (k <= 1) return k
    if (Math.abs(d) < SMALL / 2) return 1
    return Math.min(k, Math.max(1, (d > 0 ? 100 - mid[j] : mid[j]) / Math.abs(d)))
  })
  const end = t.map((_, j) => {
    const f = Math.min(room[j], room[j - 1] ?? room[j], room[j + 1] ?? room[j])
    return Math.min(100, Math.max(0, mid[j] + (at(j) - mid[j]) * f))
  })
  const out: number[] = []
  for (let j = 0; j + 1 < m; j++) {
    const [a, b] = [at(j), at(j + 1)]
    const r = Math.abs(b - a) > 1e-9 ? (end[j + 1] - end[j]) / (b - a) : 1
    const small = Math.min(1, Math.max(0, r))
    let hull = a
    for (let i = t[j]; i < t[j + 1]; i++) {
      hull = b >= a ? Math.max(hull, p[i]) : Math.min(hull, p[i])
      out.push(Math.min(100, Math.max(0, end[j] + (hull - a) * r + (p[i] - hull) * small)))
    }
  }
  out.push(end[m - 1])
  return out
}
