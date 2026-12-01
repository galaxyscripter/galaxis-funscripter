import { describe, expect, it } from 'vitest'
import { AXES, type AxisLimits, type AxisName } from '../shared/api'
import * as m from './model'

/** Device position an old preset gave for a script position. */
const before = (l: AxisLimits, p: number): number => l.min + ((l.invert ? 100 - p : p) / 100) * (l.max - l.min)
/** What the new layers give (the engine's maths, without soft limits or nudges). */
const after = (d: ReturnType<typeof m.migrateDevice>, slot: number, a: AxisName, p: number): number => {
  const dev = d.profile.axes[a]
  const f = m.feelForEngine(d.feel[slot]!, a)
  const q = dev.invert !== f.invert ? 100 - p : p
  const y = f.lo + ((50 + (q - 50) * f.gain) / 100) * (f.hi - f.lo)
  return dev.min + (y / 100) * (dev.max - dev.min)
}

describe('migration', () => {
  const axes = (o: Partial<Record<AxisName, Partial<AxisLimits>>>) => o
  const old: m.OldDevice = {
    port: '/dev/cu.x',
    delayMs: 40,
    profiles: [
      { id: 'a', name: 'Default', axes: axes({ stroke: { min: 10, max: 90, speedCap: 500, invert: false } }) },
      { id: 'b', name: 'Mini', axes: axes({ stroke: { min: 40, max: 60, speedCap: 200, invert: false }, twist: { min: 5, max: 95, speedCap: 300, invert: true } }) },
      { id: 'c', name: 'Low', axes: axes({ stroke: { min: 0, max: 50, speedCap: 900, invert: true } }) }
    ],
    slots: ['b', null, 'a', null],
    activeProfile: 'b',
    motion: { curve: 'smooth', smoothing: 40, easing: 20, micro: 2, humanize: 30, accel: 5000 }
  }
  const d = m.migrateDevice(old)

  it('old presets move the device exactly as before', () => {
    const where: [number, number][] = [[1, 0], [0, 2], [2, 4]]
    for (const [oldIndex, slot] of where) {
      for (const a of AXES) {
        const l = { ...m.defaultLimits(a), ...(old.profiles![oldIndex].axes?.[a] ?? {}) }
        for (const p of [0, 25, 50, 100]) expect(after(d, slot, a, p)).toBeCloseTo(before(l, p), 6)
        const cap = Math.min(d.profile.axes[a].speedCap, d.feel[slot]!.axes[a].speed ?? Infinity)
        expect(cap).toBe(l.speedCap)
      }
    }
  })
  it('keeps keys, the active preset, port and delay', () => {
    expect(d.feel[0]!.name).toBe('Mini')
    expect(d.feel[2]!.name).toBe('Default')
    expect(d.feel[4]!.name).toBe('Low')
    expect(d.activeFeel).toBe(0)
    expect([d.port, d.delayMs, d.profile.accel]).toEqual(['/dev/cu.x', 40, 5000])
    expect(d.connectOnLaunch).toBe(false)
  })
  it('keeps the old motion settings as a smoothing preset', () => {
    expect(d.activeSmoothing).toBe(4)
    expect(d.smoothing[4]).toMatchObject({ name: 'Mine', curve: 'smooth', windowMs: 100, turnMs: 30, micro: 2, humanDepth: 3 })
    expect(m.migrateDevice({}).activeSmoothing).toBe(0)
  })
  it('survives a second load, and junk', () => {
    expect(m.cleanDevice(JSON.parse(JSON.stringify(d)))).toEqual(d)
    const j = m.cleanDevice({ feel: [null, { name: '', axes: { stroke: { lo: 90, hi: -3 } } } as never], activeFeel: 7, profile: { accel: NaN } as never })
    expect(j.activeFeel).toBe(1)
    expect(j.feel[1]!.axes.stroke).toEqual({ lo: 0, hi: 90 })
    expect(j.profile.accel).toBe(0)
  })
  it('turns old overrides into fixes with the same effect', () => {
    const f = m.migrateOverrides({ delayMs: -80, intensity: { stroke: 140, twist: 100 }, smoothing: 20, humanize: false }, 40)
    expect(f.offsetMs).toBe(-120)
    expect(f.axes).toEqual({ stroke: { sensitivity: 140 } })
    expect(f.smoothing).toEqual({ windowMs: 50, humanDepth: 0 })
  })
})

describe('script fixes', () => {
  it('drops what is at its default', () => {
    expect(m.cleanFixes({ offsetMs: 0, axes: { stroke: { sensitivity: 100, min: 0, max: 100, invert: false, off: false } }, gapS: 10 })).toEqual({})
    expect(m.cleanFixes({ offsetMs: NaN, axes: { roll: { min: 90, max: 10 } } })).toEqual({ axes: { roll: { min: 10, max: 90 } } })
  })
  it('picks a source that exists', () => {
    const none = { file: false, tracked: false }
    expect(m.sourceOf({}, 'twist', none)).toBe('off')
    expect(m.sourceOf({}, 'twist', { file: true, tracked: true })).toBe('file')
    expect(m.sourceOf({ axes: { twist: { source: 'tracked' } } }, 'twist', { file: true, tracked: false })).toBe('file')
    expect(m.sourceOf({ axes: { twist: { source: 'tracked' } } }, 'twist', { file: true, tracked: true })).toBe('tracked')
    expect(m.sourceOf({ axes: { twist: { off: true } } }, 'twist', { file: true, tracked: true })).toBe('off')
    expect(m.sourceOf({ fill: { twist: { on: true, intensity: 50, smoothing: 0 } } }, 'twist', none)).toBe('generated')
  })
  it('follows a renamed, moved or copied file, and not a different one', () => {
    const all: m.FixEntry[] = [{ path: '/a/One.mp4', size: 1000, durationMs: 60000, fixes: { offsetMs: 5 } }]
    expect(m.findEntry(all, { path: '/a/One.mp4', size: 1000, durationMs: 0 })).toBe(all[0])
    expect(m.findEntry(all, { path: '/b/Renamed.mp4', size: 1000, durationMs: 60010 })).toBe(all[0])
    expect(m.findEntry(all, { path: '/b/Other.mp4', size: 1000, durationMs: 90000 })).toBeNull()
    expect(m.findEntry(all, { path: '/a/One.mp4', size: 2222, durationMs: 60100 })).toBe(all[0])
    expect(m.findEntry(all, { path: '/a/One.mp4', size: 2222, durationMs: 91000 })).toBeNull()
  })
  it('lets the video win over the smoothing preset only where it is set', () => {
    const silky = m.starterSmoothing()[1]
    const v = m.effectiveSmoothing(silky, { smoothing: { windowMs: 0, perAxis: { twist: 200 } } })
    expect(v.windowMs).toBe(0)
    expect(v.turnMs).toBe(60)
    expect(m.windowsForEngine(v)[AXES.indexOf('twist')]).toBe(200)
  })
})

describe('live nudges', () => {
  it('step and stop at their ends', () => {
    let l = m.LIVE_NONE
    for (let i = 0; i < 30; i++) l = m.nudged(l, 'length', -1)
    expect(l.length).toBe(20)
    expect(m.nudged(l, 'depth', 1).depth).toBe(5)
    expect(m.liveForEngine({ ...m.LIVE_NONE, edge: true }).length).toBeLessThan(0.5)
  })
  it('bake into a preset', () => {
    const p = m.bakeLive(m.feel('X', { stroke: [20, 80] }), { ...m.LIVE_NONE, length: 50, depth: 10 })
    expect(p.axes.stroke).toEqual({ lo: 45, hi: 75 })
  })
})
