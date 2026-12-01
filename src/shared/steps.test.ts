import { describe, expect, it } from 'vitest'
import type { StudioState, TrackSection } from './api'
import { headline, before, firstOthers, chosen, coveredBy, free, lineTilt, chips, followed, from, lanes, lastPoint, lastSeen, madeState, snap, targets, hud, points, beforeLast } from './steps'

const part = (id: number, kind: string, seen: number[], pins: number[] = []) => ({ id, kind, seen, pins, sure: 1, looks: [], nots: [], stage: 'open', fresh: [] })
const none = Array.from({ length: 6 }, () => ({ parts: [] as number[], strongest: false }))
const gen = { depth: 'fit', pad: 0, sense: 1, lean: true, along: 1, solid: true, other: false, tip: true, top: [], bottom: [], even: 0, detail: 0, settle: 0.8, touch: 1, reach: 1, moving: 0.7, mouth: 0.6, weights: [] as { part: number; w: number }[] }
const s = { id: 1, startMs: 0, endMs: 1000, doubts: [], rests: [], drivers: none, gen, parts: [part(2, 'right', [0, 1000]), part(1, 'head', [0, 500], [100]), part(1002, 'tip', [0, 1000]), part(1001, 'base', [0, 1000]), part(9, 'ignore', [])] } as unknown as TrackSection

describe('parts and lanes', () => {
  it('only what is there has a chip or a lane', () => {
    expect(chips(s).map((p) => p.kind)).toEqual(['head', 'right', 'base', 'tip'])
    expect(lanes([s])).toEqual(['head', 'right', 'base', 'tip'])
    expect(followed(s, [1], 400)).toBe(true)
    expect(followed(s, [1], 700)).toBe(false)
  })
  it('the last point belongs to the lane', () => {
    expect([lastSeen([s], 'head'), lastSeen([s], 'right'), lastSeen([s], 'legs')]).toEqual([500, 1000, -1])
  })
  it('snaps to what is near', () => {
    expect([snap(103, [100, 200], 5), snap(120, [100, 200], 5), snap(198, [200, 197], 5)]).toEqual([100, 120, 197])
    const st = { sections: [s], made: { stroke: { where: [{ from: 40, to: 60 }], old: [], last: 1, confidence: 1 } } } as unknown as StudioState
    expect(targets(st, 'head', { from: 7, to: 8 }).sort((a, b) => a - b)).toEqual([0, 7, 8, 40, 60, 100, 500, 1000])
  })
})

describe('generating', () => {
  it('says what an axis comes from', () => {
    expect(from('stroke', s)).toBe('Base & tip + Right hand + Mouth / head')
    expect(from('twist', s)).toBe('Right hand')
    expect(from('roll', s)).toBe('Shaft')
    expect(from('roll', { ...s, drivers: s.drivers.map(() => ({ parts: [1001, 1], strongest: false })) } as never)).toBe('Shaft + Mouth / head')
    expect(from('roll', { ...s, gen: { ...gen, lean: false } } as never)).toBe('Mouth / head')
    expect(from('stroke', { ...s, gen: { ...gen, depth: 'movement', weights: [{ part: 2, w: 0 }] } } as never)).toBe('Mouth / head')
    expect(from('stroke', { ...s, parts: [] })).toBe('')
  })
  it('tracks base and tip together, and one alone only when both were followed', () => {
    const p = (id: number, kind: string, seen: number[]): object => ({ id, kind, seen, pins: [0], fresh: [], bare: [], looks: [], nots: [], covers: [], away: [], moments: [], looked: true, stage: 'open', sure: 1 })
    const x = (tip: number[]): never => ({ ...s, parts: [p(1001, 'base', [0, 900]), p(1002, 'tip', tip), p(7, 'head', [])] }) as never
    expect(chosen(x([]), [], 1001, 'tip')).toEqual([1001, 1002])
    expect(chosen(x([0, 900]), [], 1001, 'tip')).toEqual([1002])
    expect(chosen(x([0, 900]), ['base', 'head'], 1001, 'both')).toEqual([1001, 1002, 7])
    expect(lineTilt([{ id: 1001, x: 0.4, y: 0.6, w: 0.1, h: 0.1 }, { id: 1002, x: 0.6, y: 0.4, w: 0.1, h: 0.1 }] as never, 1)).toBeCloseTo(Math.PI / 4)
  })
  it('knows what is generated and out of date', () => {
    const st = { made: { stroke: { where: [{ from: 0, to: 1000 }], old: [], last: 900, confidence: 1 }, twist: { where: [{ from: 0, to: 1000 }], old: [1], last: 950, confidence: 1 } } } as unknown as StudioState
    expect(madeState(st, ['stroke'], [s])).toBe('made')
    expect(madeState(st, ['twist'], [s])).toBe('changed')
    expect(madeState(st, ['sway', 'roll'], [s])).toBe('none')
    expect([lastPoint(st), lastPoint(st, ['stroke']), lastPoint(st, ['roll'])]).toEqual([950, 900, -1])
  })
})

describe('covering', () => {
  it('names the hands and head over a part', () => {
    const p = (id: number, kind: string, x: number): never => ({ id, kind, x, y: 0.4, w: 0.1, h: 0.1 }) as never
    const tip = p(1002, 'tip', 0.4)
    expect(coveredBy(tip, [tip, p(1, 'right', 0.42), p(2, 'left', 0.7), p(3, 'belly', 0.4)]).map((q) => q.id)).toEqual([1])
  })
  it('puts a new dot where there is room', () => {
    expect(free([])).toEqual([0.5, 0.5])
    const at = free([[0.5, 0.5]])
    expect(Math.hypot(at[0] - 0.5, at[1] - 0.5)).toBeGreaterThan(0.3)
  })
})

describe('a new part', () => {
  const p = (c: object): object => ({ id: 7, kind: 'head', seen: [], pins: [0], fresh: [], bare: [], looks: [], nots: [], covers: [], away: [], moments: [], looked: false, stage: 'open', sure: 1, ...c })
  const s = (...l: object[]): never => ({ parts: l }) as never
  it('is analysed, then placed, then tracked', () => {
    expect(before(s(p({})), [7])).toEqual({ look: [7], place: [] })
    expect(before(s(p({ looked: true, moments: [100, 900], pins: [0, 110] })), [7])).toEqual({ look: [], place: [900] })
    expect(before(s(p({ looked: true, moments: [100], pins: [0, 100] })), [7])).toEqual({ look: [], place: [] })
    // Tracked before all this, or another part.
    expect(before(s(p({ seen: [0, 900] })), [7])).toEqual({ look: [], place: [] })
    expect(before(s(p({})), [8])).toEqual({ look: [], place: [] })
  })
})

describe('the order', () => {
  it('asks for hands and head before base and tip', () => {
    const p = (id: number, kind: string, seen: number[] = []): object => ({ id, kind, seen })
    const s = { parts: [p(1, 'head', [0, 9]), p(2, 'right'), p(1001, 'base'), p(1002, 'tip'), p(5, 'belly')] } as never
    expect(firstOthers(s, [1001, 1002])).toEqual(['right'])
    expect(firstOthers(s, [2])).toEqual([])
    expect(firstOthers(s, [2, 1001, 1002])).toEqual([])
  })
})

describe('the element above the timeline', () => {
  const p = (c: object): never => ({ id: 7, kind: 'head', seen: [], pins: [0], fresh: [], bare: [], looks: [], nots: [], covers: [], away: [], moments: [], looked: false, stage: 'open', sure: 1, ...c }) as never
  const s = (...l: object[]): never => ({ parts: l, startMs: 0, endMs: 5000 }) as never
  const no = { placing: false, analysing: false, busy: false, stopped: false, chosen: false, unsure: false }
  it('is about one thing, in this order', () => {
    const all = { placing: true, analysing: true, busy: true, stopped: true, chosen: true, unsure: true }
    const x = s(p({}))
    expect(hud(x, [7], all)).toBe('place')
    expect(hud(x, [7], { ...all, placing: false })).toBe('analysing')
    expect(hud(x, [7], { ...all, placing: false, analysing: false })).toBe(null)
    expect(hud(x, [7], { ...no, stopped: true, unsure: true })).toBe('stopped')
    expect(hud(x, [7], { ...no, unsure: true })).toBe('new')
    expect(hud(s(p({ looked: true, moments: [900] })), [7], { ...no, unsure: true })).toBe('moments')
    expect(hud(s(p({ looked: true, moments: [900], pins: [0, 900] })), [7], no)).toBe(null)
    expect(hud(s(p({ looked: true, seen: [0, 900] })), [7], { ...no, unsure: true })).toBe('unsure')
    expect(hud(s(p({ looked: true, seen: [0, 900] })), [7], no)).toBe(null)
    // Another part is new: that doesn't hold up one that was tracked.
    expect(hud(s(p({ looked: true, seen: [0, 900] }), p({ id: 8 })), [7], no)).toBe(null)
  })
  it('lists points and moments together, by what they are', () => {
    expect(points(p({ pins: [0, 1000, 2000, 3000], covers: [1000], away: [2000], moments: [3010, 4000], nots: [500] })).map((x) => `${x.ms} ${x.kind}`)).toEqual(['0 own', '500 not', '1000 covered', '2000 away', '3000 found', '4000 open'])
  })
})

describe('history', () => {
  it('undoing a change passes over what was only chosen since', () => {
    const h = [{}, {}, { selection: true }, {}, { selection: true }, { selection: true }]
    expect([beforeLast(h, 5), beforeLast(h, 3), beforeLast(h, 2), beforeLast(h, 1), beforeLast(h, 0)]).toEqual([2, 2, 0, 0, 0])
  })
})

describe('status', () => {
  it('says the most pressing thing, or how many there are', () => {
    const a = { tone: 'amber', text: 'a' } as const
    const stop = { tone: 'stop', text: 'Tracking stopped' } as const
    expect(headline([])).toBeNull()
    expect(headline([a])).toBe(a)
    expect(headline([a, a, a])?.text).toBe('3 things to look at')
    expect(headline([a, stop])).toBe(stop)
  })
})
