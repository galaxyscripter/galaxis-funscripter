import { describe, expect, it } from 'vitest'
import { AXES } from './api'
import { pairRows } from './pairs'

describe('pairs', () => {
  const rows = (axes: readonly (typeof AXES)[number][], apart: string[], same = true): string[] => pairRows(axes, apart, () => same).map((r) => `${r.name}${r.chain ? (r.linked ? ' =' : ' /') : ''}`)
  it('share a row', () => expect(rows(AXES, [])).toEqual(['Stroke', 'Roll & sway =', 'Pitch & surge =', 'Twist', 'Vibe', 'Suction']))
  it('come apart by the chain, or when their values differ', () => {
    expect(rows(['stroke', 'roll', 'sway', 'pitch', 'surge'], ['roll'])).toEqual(['Stroke', 'Roll /', 'Sway', 'Pitch & surge ='])
    expect(rows(['roll', 'sway'], [], false)).toEqual(['Roll /', 'Sway'])
  })
  it('a single one of a pair is a row of its own', () => expect(rows(['surge', 'twist'], [])).toEqual(['Surge', 'Twist']))
})
