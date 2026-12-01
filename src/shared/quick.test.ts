import { describe, expect, it } from 'vitest'
import { firstStop, nextStop, onFrame, stopsLeft } from './quick'

const FPS = 24000 / 1001
const all = (pins: number[], end = 10000, step = 500): number[] => {
  const out: number[] = []
  for (let t = firstStop(0, step, pins, end, FPS); t !== null; t = nextStop(t, step, pins, end, FPS)) out.push(t)
  return out
}

describe('quick pass', () => {
  it('stops on frames, half a second apart, up to the end', () => {
    const s = all([])
    expect(s.length).toBe(20)
    for (const t of s) expect(Math.abs((t / 1000) * FPS - Math.round((t / 1000) * FPS))).toBeLessThan(1e-6)
    s.slice(1).forEach((t, i) => expect(Math.abs(t - s[i] - 500)).toBeLessThan(22))
    expect(s[s.length - 1]).toBeLessThan(10000)
    expect(stopsLeft(0, 500, [], 10000, FPS)).toBe(20)
  })
  it('passes over moments that have a point, and goes on from it', () => {
    const p = onFrame(1600, FPS)
    const s = all([0, p])
    expect(s.every((t) => Math.abs(t - p) >= 200 && t > 100)).toBe(true)
    expect(s.some((t) => Math.abs(t - p - 500) < 25)).toBe(true)
  })
  it('always gets further, however the points lie', () => {
    for (const step of [250, 500, 1000, 5000]) {
      const pins = Array.from({ length: 80 }, (_, i) => onFrame(i * 37 + ((i * 53) % 90), FPS))
      const s = all(pins, 10000, step)
      s.slice(1).forEach((t, i) => expect(t).toBeGreaterThan(s[i]))
      expect(s.length).toBeGreaterThan(step > 1000 ? 0 : 3)
    }
    expect(all(Array.from({ length: 400 }, (_, i) => i * 41.7))).toEqual([])
    expect(nextStop(9990, 500, [], 10000, FPS)).toBeNull()
  })
})
