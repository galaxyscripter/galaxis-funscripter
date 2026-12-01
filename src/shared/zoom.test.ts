import { describe, expect, it } from 'vitest'
import { FIT, resized, follow, moved, pictureRect, zoomAt, zoomed, zoomView } from './zoom'

describe('timeline zoom', () => {
  it('keeps the point under the playhead and stays inside the video', () => {
    const v = zoomView({ from: 0, to: 100_000 }, 100_000, 25_000, 0.5)
    expect(v).toEqual({ from: 12_500, to: 62_500 })
    expect(zoomView(v, 100_000, 99_000, 4)).toEqual({ from: 0, to: 100_000 })
    const deep = zoomView({ from: 0, to: 5000 }, 100_000, 2000, 0.01)
    expect(deep.to - deep.from).toBe(4000)
  })
  it('follows the playhead', () => {
    expect(follow({ from: 0, to: 10_000 }, 60_000, 5000)).toEqual({ from: 0, to: 10_000 })
    expect(follow({ from: 0, to: 10_000 }, 60_000, 20_000)).toEqual({ from: 18_500, to: 28_500 })
    expect(follow({ from: 0, to: 10_000 }, 60_000, 60_000).to).toBe(60_000)
  })
  it('finds the picture inside its letterbox', () => {
    expect(pictureRect(1600, 900, 16 / 9)).toEqual({ x: 0, y: 0, w: 1, h: 1 })
    const tall = pictureRect(1000, 1000, 2)
    expect([tall.y, tall.h]).toEqual([0.25, 0.5])
    expect(pictureRect(2000, 500, 2).x).toBeCloseTo(0.25)
  })
})

describe('zooming the picture', () => {
  const fit = pictureRect(1000, 1000, 2)
  it('keeps the spot under the pointer', () => {
    const at = { x: 0.7, y: 0.4 }
    let l = FIT
    const spot = (): number[] => ((r) => [(at.x - r.x) / r.w, (at.y - r.y) / r.h])(zoomed(fit, l))
    const before = spot()
    l = zoomAt(fit, l, 2.5, at)
    expect(l.k).toBe(2.5)
    spot().forEach((v, i) => expect(v).toBeCloseTo(before[i]))
    expect(zoomed(fit, FIT)).toEqual(fit)
  })
  it('has ends, and never loses the picture', () => {
    expect(zoomAt(fit, FIT, 100, { x: 0.5, y: 0.5 }).k).toBe(8)
    expect(zoomAt(fit, FIT, 0.01, { x: 0.5, y: 0.5 }).k).toBe(0.4)
    const r = zoomed(fit, moved(fit, { k: 3, x: 0, y: 0 }, 50, 0))
    expect(r.x).toBeLessThan(1)
    expect(zoomed(fit, moved(fit, FIT, 0.1, 0)).x).toBeCloseTo(0.1)
  })
})

describe('resizing a box', () => {
  const b = { x: 0.4, y: 0.3, w: 0.2, h: 0.2 }
  const mid = (r: typeof b): number[] => [r.x + r.w / 2, r.y + r.h / 2]
  it('is about its middle, and the corner is where the pointer is', () => {
    for (const rot of [0, 0.6, -1.2]) {
      const p = { x: 0.66, y: 0.62 }
      const r = resized(b, p, rot, 16 / 9)
      mid(r).forEach((v, i) => expect(v).toBeCloseTo(mid(b)[i]))
      // Its four corners, tilted: one of them lies under the pointer.
      const near = [-1, 1].flatMap((i) =>
        [-1, 1].map((j) => {
          const [u, v] = [((i * r.w) / 2) * (16 / 9), (j * r.h) / 2]
          const [x, y] = [u * Math.cos(rot) - v * Math.sin(rot), u * Math.sin(rot) + v * Math.cos(rot)]
          return Math.hypot(mid(r)[0] + x / (16 / 9) - p.x, mid(r)[1] + y - p.y)
        })
      )
      expect(Math.min(...near)).toBeLessThan(1e-6)
    }
  })
  it('keeps its shape if asked, and never vanishes', () => {
    const r = resized(b, { x: 0.8, y: 0.45 }, 0, 1, true)
    expect(r.w / r.h).toBeCloseTo(b.w / b.h)
    expect(resized(b, { x: 0.5, y: 0.4 }, 0, 1).w).toBeGreaterThan(0.01)
  })
})
