import { describe, expect, it, vi } from 'vitest'

vi.stubGlobal('window', { galaxy: { device: {}, player: {}, settings: {}, platform: 'darwin' }, addEventListener: () => {} })
const { suggestOffset } = await import('./ScriptPanel')

describe('tap to sync', () => {
  // Stroke: bottom every 800 ms, starting at 400.
  const step = 10
  const written = Array.from({ length: 1500 }, (_, i) => 50 + 50 * Math.cos((2 * Math.PI * (i * step)) / 800))
  it('finds a constant offset', () => {
    const taps = [1, 2, 3, 4, 5, 6, 7, 8].map((k) => 400 + k * 800 - 120 + (k % 2 ? 12 : -10))
    expect(Math.abs(suggestOffset(taps, written, 0, step)! + 120)).toBeLessThanOrEqual(20)
  })
  it('says nothing for random taps or too few', () => {
    expect(suggestOffset([100, 900], written, 0, step)).toBeNull()
    expect(suggestOffset([100, 1010, 1777, 2790, 3300, 4100, 5230, 5600], written, 0, step)).toBeNull()
  })
})
