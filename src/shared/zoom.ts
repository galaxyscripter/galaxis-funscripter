/** Visible part of a timeline, in ms. */
export interface View {
  from: number
  to: number
}

const MIN_SPAN = 4000

/** Zooms around `at` by `factor` (<1 = in), staying inside 0…total. */
export function zoomView(v: View, total: number, at: number, factor: number): View {
  const span = Math.min(total, Math.max(Math.min(MIN_SPAN, total), (v.to - v.from) * factor))
  const share = v.to > v.from ? (Math.min(v.to, Math.max(v.from, at)) - v.from) / (v.to - v.from) : 0.5
  const from = Math.min(total - span, Math.max(0, at - span * share))
  return { from, to: from + span }
}

/** Scrolls so that `at` is visible; unchanged when it already is. */
export function follow(v: View, total: number, at: number): View {
  if (at >= v.from && at <= v.to) return v
  const span = v.to - v.from
  const from = Math.min(total - span, Math.max(0, at - span * 0.15))
  return { from, to: from + span }
}

/** Where the picture sits inside a box of `w`×`h` (letterboxed), as fractions of it. */
export function pictureRect(w: number, h: number, aspect: number | null): { x: number; y: number; w: number; h: number } {
  if (!aspect || !w || !h) return { x: 0, y: 0, w: 1, h: 1 }
  const box = w / h
  if (box > aspect) {
    const k = aspect / box
    return { x: (1 - k) / 2, y: 0, w: k, h: 1 }
  }
  const k = box / aspect
  return { x: 0, y: (1 - k) / 2, w: 1, h: k }
}

/** How the picture is shown: `k` times as large, moved by `x`, `y` (shares of the enlarged picture). */
export interface Look {
  k: number
  x: number
  y: number
}

export const FIT: Look = { k: 1, x: 0, y: 0 }
export const NEAREST = 8
export const FURTHEST = 0.4

type Frame = { x: number; y: number; w: number; h: number }

/** Where the picture is then, within the area it fits into at 1×. */
export function zoomed(fit: Frame, l: Look): Frame {
  const [w, h] = [fit.w * l.k, fit.h * l.k]
  return { x: 0.5 - w / 2 + l.x * w, y: 0.5 - h / 2 + l.y * h, w, h }
}

/** Never so far aside that the picture is lost: a good part of it stays in view. */
function kept(l: Look): Look {
  const most = 0.5 + 0.35 / l.k
  const c = (v: number): number => Math.min(most, Math.max(-most, v))
  return { k: l.k, x: c(l.x), y: c(l.y) }
}

/** Zooms by `factor` so that the spot at `at` (shares of the area) stays under the pointer. */
export function zoomAt(fit: Frame, l: Look, factor: number, at: { x: number; y: number }): Look {
  const k = Math.min(NEAREST, Math.max(FURTHEST, l.k * factor))
  if (Math.abs(k - 1) < 0.03 && Math.abs(l.k - 1) > 1e-6 && Math.abs(Math.log(factor)) < 0.06) return kept({ ...l, k: 1 })
  const was = zoomed(fit, l)
  const [u, v] = [(at.x - was.x) / was.w, (at.y - was.y) / was.h]
  const [w, h] = [fit.w * k, fit.h * k]
  return kept({ k, x: (at.x - u * w - 0.5 + w / 2) / w, y: (at.y - v * h - 0.5 + h / 2) / h })
}

/** Moves it by a share of the area. */
export const moved = (fit: Frame, l: Look, dx: number, dy: number): Look => kept({ k: l.k, x: l.x + dx / (fit.w * l.k), y: l.y + dy / (fit.h * l.k) })

/** A box resized by a corner held at `p`, about its own middle, however it is tilted (radians). Sizes are
 *  shares of the picture; `aspect` = its width / height. */
export function resized(b: { x: number; y: number; w: number; h: number }, p: { x: number; y: number }, rot: number, aspect: number, keep = false): { x: number; y: number; w: number; h: number } {
  const c = { x: b.x + b.w / 2, y: b.y + b.h / 2 }
  const [dx, dy] = [(p.x - c.x) * aspect, p.y - c.y]
  const u = Math.abs(dx * Math.cos(rot) + dy * Math.sin(rot)) / aspect
  const v = Math.abs(-dx * Math.sin(rot) + dy * Math.cos(rot))
  let [w, h] = [Math.min(2, Math.max(0.02, 2 * u)), Math.min(2, Math.max(0.03, 2 * v))]
  if (keep) {
    const k = Math.max(w / b.w, h / b.h)
    ;[w, h] = [b.w * k, b.h * k]
  }
  return { x: c.x - w / 2, y: c.y - h / 2, w, h }
}
