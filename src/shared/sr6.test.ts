import { describe, expect, it } from 'vitest'
import { at as position, tick, centred, follows, place, seen, SLEEVE, type Sr6Pose, shaftLine, SHAFT } from './sr6'

const rest: Sr6Pose = { stroke: 50, surge: 50, sway: 50, twist: 50, roll: 50, pitch: 50 }
const at = (c: Partial<Sr6Pose>, p: [number, number, number] = [0, 0, 100]): number[] => place({ ...rest, ...c }, p).map((v) => Math.round(v))

describe('the SR6', () => {
  it('moves as far and as the real one does', () => {
    expect(at({})).toEqual([0, 0, 100])
    expect(at({ stroke: 100 })).toEqual([0, 0, 160])
    expect(at({ sway: 100 })).toEqual([30, 0, 100])
    expect(at({ surge: 100 })).toEqual([0, -30, 100])
    // Rolling above 50 takes the top the other way than swaying above 50.
    expect(at({ roll: 100 })[0]).toBe(-38)
    // Pitching above 50 takes it the same way as surging above 50.
    expect(at({ pitch: 100 })[1]).toBe(-42)
    expect(at({ twist: 100 }, [40, 0, 0])).toEqual([-20, 35, 0])
  })
  it('turns about its lower end', () => {
    for (const c of [{ roll: 90 }, { pitch: 10 }, { roll: 20, pitch: 80, twist: 70 }]) expect(at(c, [0, 0, 0])).toEqual([0, 0, 0])
  })
  it('keeps its lower end on the shaft, however it leans', () => {
    for (const roll of [0, 20, 50, 80, 100])
      for (const pitch of [0, 35, 50, 90]) {
        const p = { ...rest, roll, pitch, stroke: 30, ...centred(roll, pitch) }
        const [x, y] = place(p, [0, 0, -SLEEVE.down])
        expect(Math.hypot(x, y)).toBeLessThan(1e-6)
      }
    // The top leans right, so its lower end swings left: sway goes the other way, to the right (below 50).
    expect(centred(80, 50).sway).toBeLessThan(45)
    expect(centred(50, 80).surge).toBeGreaterThan(54)
  })
  it('follows what roll and pitch finally are', () => {
    const roll = [0, 50, 1000, 90, 2000, 20]
    const s = follows('sway', roll, [], 0, 2500, 1)
    expect(s.filter((_, i) => !(i % 2))).toEqual([0, 1000, 2000])
    expect(s[1]).toBe(50)
    expect(s[3]).toBeLessThan(50)
    expect(s[5]).toBeGreaterThan(50)
    expect(follows('sway', roll, [], 0, 2500, 0).filter((_, i) => i % 2)).toEqual([50, 50, 50])
    // All along the way, not only at its points.
    for (let t = 0; t <= 2000; t += 100) {
      const v = (p: number[]): number => {
        const k = Math.min(p.length / 2 - 2, Math.floor(t / 1000)) * 2
        return p[k + 1] + ((p[k + 3] - p[k + 1]) * (t - p[k])) / (p[k + 2] - p[k])
      }
      const [x] = place({ ...rest, roll: v(roll), sway: v(s) }, [0, 0, -SLEEVE.down])
      expect(Math.abs(x)).toBeLessThan(0.6)
    }
  })
  it('is seen from the front: left is left and up is up', () => {
    expect(seen([30, 0, 0])[0]).toBeLessThan(seen([-30, 0, 0])[0])
    expect(seen([0, 0, 50])[1]).toBeGreaterThan(seen([0, 0, -50])[1])
    expect(seen([0, 50, 0])[2]).toBeGreaterThan(seen([0, -50, 0])[2])
  })
})

describe('raw positions', () => {
  it('go straight from point to point', () => {
    const p = [1000, 10, 1100, 90, 3000, 90, 3010, 0]
    expect([0, 1000, 1050, 1100, 2000, 3005, 9000].map((t) => position(p, t))).toEqual([10, 10, 50, 90, 90, 45, 0])
    expect(position([], 5)).toBe(50)
  })
})

describe('the clock', () => {
  it('never goes back while playing, stays close, and takes over a seek', () => {
    let s = 0
    for (let i = 1; i < 1000; i++) {
      const n = tick(s, 8, i * 8 + (i % 7 === 0 ? -30 : i % 5 === 0 ? 20 : 0), 1)
      expect(n).toBeGreaterThan(s)
      expect(Math.abs(n - i * 8)).toBeLessThan(15)
      s = n
    }
    expect(tick(s, 8, 90000, 1)).toBe(90000)
    expect(tick(100, 8, 90, 0)).toBe(90)
  })
})

describe('the shaft', () => {
  const p = { stroke: 50, surge: 50, sway: 50, twist: 50, roll: 50, pitch: 50 }
  const tip = (c: object): number[] => shaftLine({ ...p, ...c }).at(-1)!
  it('stands straight, keeps its base and its length', () => {
    const l = shaftLine(p)
    expect(l.every((v) => Math.abs(v[0]) < 1e-9 && Math.abs(v[1]) < 1e-9)).toBe(true)
    for (const c of [{}, { roll: 100 }, { roll: 0, pitch: 100, stroke: 0 }]) {
      const s = shaftLine({ ...p, ...c })
      expect(s[0]).toEqual(l[0])
      const long = s.slice(1).reduce((n, v, i) => n + Math.hypot(v[0] - s[i][0], v[1] - s[i][1], v[2] - s[i][2]), 0)
      expect(Math.abs(long - SHAFT.long)).toBeLessThan(1)
    }
  })
  it('leans with the sleeve, less when it is deep, and not when it only moves sideways', () => {
    const [a, b] = [tip({ roll: 100 })[0], tip({ roll: 0 })[0]]
    expect(Math.abs(a)).toBeGreaterThan(5)
    expect(a * b).toBeLessThan(0)
    expect(Math.abs(tip({ roll: 100, stroke: 0 })[0])).toBeLessThan(Math.abs(tip({ roll: 100, stroke: 100 })[0]))
    expect(tip({ sway: 100, surge: 0 })).toEqual(tip({}))
  })
})
