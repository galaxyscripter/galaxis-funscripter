import { describe, expect, it } from 'vitest'
import { shaped } from './adjust'
import { AS_TRACKED, cleanShape } from './shape'

const of = (p: number[], c: object): number[] => shaped(p, { ...AS_TRACKED, ...c })

describe('shape', () => {
  it('leaves points alone as tracked', () => {
    const p = [0, 10, 100, 90]
    expect(shaped(p, AS_TRACKED)).toBe(p)
  })
  it('puts everything between bottom and top', () => {
    expect(of([0, 0, 10, 100, 20, 50], { lo: 20, hi: 60 })).toEqual([0, 20, 10, 60, 20, 40])
  })
  it('grows strokes around their own middle and never leaves the range', () => {
    expect(of([0, 20, 10, 40, 20, 20], { intensity: 150 })).toEqual([0, 15, 10, 45, 20, 15])
    expect(of([0, 0, 10, 100], { lo: 10, hi: 90, intensity: 300 })).toEqual([0, 10, 10, 90])
    expect(of([0, 0, 10, 100], { intensity: 0 })).toEqual([0, 50, 10, 50])
  })
  it('leaves small wiggles their size', () => {
    const g = of([0, 20, 10, 35, 20, 32, 30, 60, 40, 20], { intensity: 150 })
    expect(g[3] - g[5]).toBeCloseTo(3, 0)
  })
  it('cleans nonsense', () => {
    expect(cleanShape({ lo: 90, hi: 10, intensity: NaN })).toEqual({ ...AS_TRACKED, lo: 10, hi: 90 })
    expect(cleanShape(undefined)).toEqual(AS_TRACKED)
  })
})
