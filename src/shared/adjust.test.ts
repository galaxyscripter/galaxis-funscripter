import { describe, expect, it } from 'vitest'
import { playable, adjusted, complete, join, setAdjust, shapeAt, shaped, splice, without } from './adjust'
import { AS_TRACKED } from './shape'

const p = (...v: [number, number][]): number[] => v.flat()
const shape = (c: object) => ({ ...AS_TRACKED, ...c })

describe('generated stretches', () => {
  it('replaces only its own stretch', () => {
    const all = p([0, 10], [500, 90], [1000, 10], [1500, 90])
    expect(splice(all, p([400, 1], [600, 2], [1100, 3]), { from: 400, to: 1000 })).toEqual(p([0, 10], [400, 1], [600, 2], [1000, 10], [1500, 90]))
  })
  it('fills gaps without touching what is there', () => {
    const have = [{ from: 0, to: 600 }]
    expect(splice(p([0, 10], [500, 90]), p([200, 1], [800, 2]), { from: 0, to: 1000 }, have)).toEqual(p([0, 10], [500, 90], [800, 2]))
  })
  it('keeps track of where there is something', () => {
    const a = join([{ from: 0, to: 10 }], { from: 10, to: 20 })
    expect(a).toEqual([{ from: 0, to: 20 }])
    expect(without(a, { from: 5, to: 8 })).toEqual([{ from: 0, to: 5 }, { from: 8, to: 20 }])
  })
  it('completes a version with the own script or rest', () => {
    const own = p([100, 1], [1500, 2], [2500, 3])
    expect(complete(p([1000, 50]), [{ from: 1000, to: 2000 }], own, 'script', 3000)).toEqual(p([100, 1], [1000, 50], [2500, 3]))
    expect(complete(p([1000, 80]), [{ from: 1000, to: 2000 }], own, 'rest', 4000)).toEqual(p([400, 50], [800, 50], [1000, 80], [2400, 50], [3801, 50]))
  })
})

describe('adjustments', () => {
  it('belong to a stretch, and a new one makes the old one give way', () => {
    let a = setAdjust([], { from: 0, to: 1000 }, shape({ lo: 20 }))
    a = setAdjust(a, { from: 400, to: 600 }, shape({ lo: 50 }))
    expect(a.map((x) => [x.from, x.to, x.shape.lo])).toEqual([[0, 400, 20], [400, 600, 50], [600, 1000, 20]])
    expect(shapeAt(a, 500).lo).toBe(50)
    a = setAdjust(a, { from: 400, to: 600 }, shape({ lo: 20 }))
    expect(a.length).toBe(1)
    expect(setAdjust(a, { from: 0, to: 5000 }, AS_TRACKED)).toEqual([])
  })
  it('change only their stretch', () => {
    const a = setAdjust([], { from: 1000, to: 2000 }, shape({ hi: 50 }))
    expect(adjusted(p([0, 0], [500, 100], [1200, 0], [1500, 100], [2100, 100]), a)).toEqual(p([0, 0], [500, 100], [1200, 0], [1500, 50], [2100, 100]))
  })
  it('height, flip, timing, smoothing and small movements', () => {
    const w = p([0, 20], [500, 60], [1000, 20])
    expect(shaped(w, shape({ height: 10 }))).toEqual(p([0, 30], [500, 70], [1000, 30]))
    expect(shaped(w, shape({ flip: true }))).toEqual(p([0, 80], [500, 40], [1000, 80]))
    expect(shaped(w, shape({ offset: -100 }))).toEqual(p([0, 20], [400, 60], [900, 20]))
    expect(shaped(p([0, 20], [100, 22], [500, 60], [600, 20]), shape({ micro: 5 }))).toEqual(p([0, 20], [500, 60], [600, 20]))
    const s = shaped(w, shape({ smooth: 400 }))
    expect(s[3]).toBeLessThan(60)
    expect(s[3]).toBeGreaterThan(30)
  })
})

describe('what plays', () => {
  it('is only what was generated, with rest in between', () => {
    const p = [0, 10, 1000, 90, 2000, 10, 9000, 80, 10000, 20]
    const w = [
      { from: 0, to: 2100 },
      { from: 8900, to: 10100 }
    ]
    expect(playable(p, w)).toEqual([0, 10, 1000, 90, 2000, 10, 2500, 50, 8500, 50, 9000, 80, 10000, 20, 10500, 50])
    expect(playable(p, [])).toEqual([])
    // Left over from outside: not played. Next to each other: no rest between.
    expect(playable(p, [{ from: 8900, to: 10100 }])).toEqual([8500, 50, 9000, 80, 10000, 20, 10500, 50])
    expect(playable([0, 10, 900, 90, 1800, 20], [{ from: 0, to: 950 }, { from: 950, to: 1900 }])).toEqual([0, 10, 900, 90, 1800, 20, 2300, 50])
  })
})
