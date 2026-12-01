import { describe, expect, it } from 'vitest'
import { scriptStats } from './stats'

describe('script statistics', () => {
  const beat = Array.from({ length: 121 }, (_, i) => [i * 500, i % 2 ? 80 : 20]).flat()
  it('counts strokes, pace, length and speed', () => {
    const s = scriptStats(beat, 60_000, 500)!
    expect([s.strokes, Math.round(s.pace), Math.round(s.length), Math.round(s.speed), s.over, s.motion]).toEqual([60, 60, 60, 120, 0, 1])
  })
  it('small wiggles are not strokes, pauses are not motion', () => {
    const noisy = beat.flatMap((_, i) => (i % 2 ? [] : [beat[i], beat[i + 1], beat[i] + 250, 50 + (i % 4 ? 2 : -2)]))
    // The last half stroke ends the video: one turn more.
    expect(Math.abs(scriptStats(noisy, 60_000, 500)!.strokes - 60)).toBeLessThanOrEqual(1)
    const paused = [...beat, 120_000, 50]
    expect(scriptStats(paused, 120_000, 500)!.motion).toBeCloseTo(0.5, 2)
    expect(scriptStats(beat, 60_000, 100)!.over).toBe(1)
    expect(scriptStats([], 1000, 500)).toBeNull()
  })
})
