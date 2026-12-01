import { describe, expect, it } from 'vitest'
import { fit, PLAYER_MIN, widest } from './layout'

describe('panel widths', () => {
  it('both as wanted when there is room', () => {
    expect(fit(1800, { want: 480, min: 260 }, { want: 600, min: 440 })).toEqual({ left: 480, right: 600 })
  })
  it('keeps the player usable: left gives way, then right', () => {
    const f = fit(1440, { want: 480, min: 260 }, { want: 700, min: 440 })
    expect(1440 - 24 - f.left - f.right + 48).toBeGreaterThanOrEqual(PLAYER_MIN)
    expect(f.right).toBe(700)
    const g = fit(1200, { want: 480, min: 260 }, { want: 700, min: 440 })
    expect(g.left).toBe(260)
    expect(1200 - 24 - g.left - g.right + 48).toBe(PLAYER_MIN)
  })
  it('never narrower than the panel needs', () => {
    expect(fit(900, { want: 480, min: 260 }, { want: 700, min: 440 })).toEqual({ left: 260, right: 440 })
    expect(fit(900, null, null)).toEqual({ left: 0, right: 0 })
  })
  it('a drag stops at the player', () => {
    expect(1440 - 24 - widest(1440, 500) - 500 + 48).toBe(PLAYER_MIN)
  })
})
