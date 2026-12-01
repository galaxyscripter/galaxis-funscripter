import { describe, expect, it } from 'vitest'
import type { TrackSection } from './api'
import { freeLetter, letter, letters, sameView, sceneOf, scenes, stepTo, stops, viewName, counterpart, driversFor, genFor } from './scenes'

const sec = (id: number, scene: number, camera: number, a: number, b: number, pins: number[] = []): TrackSection => ({ id, scene, camera, action: scene === 1 ? 'Blowjob' : '', label: '', startMs: a, endMs: b, parts: [{ id: 2, kind: 'head', pins }] }) as unknown as TrackSection
const all = [sec(1, 1, 0, 0, 100, [10, 50]), sec(2, 1, 1, 100, 200, [150]), sec(3, 1, 0, 200, 300, [220]), sec(4, 4, 0, 300, 400, [320])]

describe('scenes and views', () => {
  it('puts neighbours together and counts each view', () => {
    expect(scenes(all).map((x) => [x.action, x.from, x.to, x.sections.length])).toEqual([
      ['Blowjob', 0, 300, 3],
      ['', 300, 400, 1]
    ])
    expect(all.map((s) => viewName(all, s))).toEqual(['A1', 'B1', 'A2', 'A3'])
    expect(sameView(all, all[2]).map((s) => s.id)).toEqual([1, 3, 4])
    expect([letter(0), letter(25), letter(26), letter(53)]).toEqual(['A', 'Z', 'AA', 'BB'])
    expect([letters(all), freeLetter(all)]).toEqual([[0, 1], 2])
    expect(freeLetter(Array.from({ length: 26 }, (_, c) => sec(c, 1, c, 0, 1)))).toBeNull()
    expect(sceneOf(all, 99)).toBeNull()
  })
  it('the arrows go through the part’s points in the scene, or the points of the view', () => {
    const t = stops(all, all[0], 2, true, [], null)
    expect(t).toEqual([10, 50, 150, 220])
    const g = stops(all, all[1], 2, false, [90, 1, 120, 2, 180, 3, 210, 4], null)
    expect(g).toEqual([120, 180])
    expect(stops(all, all[1], 2, false, [90, 1, 120, 2, 180, 3], { from: 80, to: 130 })).toEqual([90, 120])
    expect([stepTo(t, 50, 1, 2), stepTo(t, 50, -1, 2), stepTo(t, 220, 1, 2), stepTo(t, 5, -1, 2)]).toEqual([150, 10, null, null])
    expect(stops(all, null, 2, true, [], null)).toEqual([])
  })
})

describe('sharing between the same views', () => {
  const part = (id: number, kind: string): object => ({ id, kind })
  const gen = { top: [1, 100], bottom: [], weights: [{ part: 3, w: 2 }, { part: 4, w: 1 }], sense: 2 }
  const a = { id: 1, gen, parts: [part(1001, 'base'), part(1002, 'tip'), part(3, 'left'), part(4, 'head')] } as never
  const b = { id: 2, gen: { ...gen, top: [], sense: 1 }, parts: [part(7, 'left'), part(1001, 'base')] } as never
  it('finds the same part, whatever its number there', () => {
    expect([3, 1001, 1002, 4].map((id) => counterpart(id, a, b))).toEqual([7, 1001, null, null])
    expect(driversFor([{ parts: [3, 4, 1001], strongest: true }], a, b)).toEqual([{ parts: [7, 1001], strongest: true }])
  })
  it('keeps the highest and lowest moment to itself', () => {
    expect(genFor(gen as never, a, b)).toEqual({ top: [], bottom: [], weights: [{ part: 7, w: 2 }], sense: 2 })
  })
})
