import { describe, expect, it } from 'vitest'
import type { TrackPart } from './api'
import { automatic, centre, nameOf, newPart, sectionAt, sources, stick, toggled } from './parts'

const make = (...kinds: TrackPart['kind'][]): TrackPart[] => kinds.reduce<TrackPart[]>((l, k) => [...l, newPart(k, l)], [])

describe('parts', () => {
  it('numbers and names them', () => {
    const p = make('head', 'custom', 'custom')
    expect(p.map((x) => x.id)).toEqual([1, 2, 3])
    expect(p.map((x) => nameOf(x, p))).toEqual(['Mouth / head', 'Custom 1', 'Custom 2'])
    expect(newPart('left', [p[0], p[2]]).id).toBe(2)
  })

  it('an axis is driven by any parts, the shaft among them', () => {
    const p = [newPart('head', []), ...make('left')].map((x, i) => ({ ...x, id: i + 1 }))
    const all = [...p, newPart('base', p), newPart('tip', p)]
    expect(sources('roll', all).map((s) => s.name)).toEqual(['Shaft', 'Mouth / head', 'Left hand'])
    expect(sources('twist', all).map((s) => s.name)).toEqual(['Mouth / head', 'Left hand'])
    expect(sources('roll', p).map((s) => s.id)).toEqual([1, 2])
    let d = toggled({ parts: [], strongest: false }, 1001)
    d = toggled(d, 1)
    expect(d.parts).toEqual([1001, 1])
    expect(toggled(toggled(d, 1001), 1)).toEqual({ parts: [], strongest: false })
    expect(toggled({ parts: [1, 2], strongest: true }, 2)).toEqual({ parts: [1], strongest: false })
    expect([automatic('roll', all, true), automatic('roll', all, false), automatic('twist', all, true), automatic('stroke', all, true), automatic('stroke', [], true)]).toEqual(['the shaft', 'head', 'hands', 'all parts', 'nothing yet'])
  })

  it('tip and base boxes sit on their points', () => {
    const [b, t] = stick({ x: 0.4, y: 0.8 }, { x: 0.6, y: 0.3 }, 16 / 9)
    expect(centre(b).x).toBeCloseTo(0.4)
    expect(centre(t).y).toBeCloseTo(0.3)
    expect(b.w * (16 / 9)).toBeCloseTo(b.h)
  })

  it('finds the section at a moment', () => {
    const s = (id: number, startMs: number, endMs: number) => ({ id, startMs, endMs }) as never
    const l = [s(1, 0, 1000), s(2, 1000, 3000)]
    expect(sectionAt(l, 999.5)!.id).toBe(2)
    expect(sectionAt(l, 5000)!.id).toBe(2)
    expect(sectionAt([], 5)).toBeNull()
  })
})
