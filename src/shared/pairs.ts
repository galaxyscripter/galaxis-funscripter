import type { AxisName } from './api'

/** Axes that belong together share a row, until the chain between them is opened. Pure. */

export const PAIR_ROWS: { name: string; axes: AxisName[] }[] = [
  { name: 'Stroke', axes: ['stroke'] },
  { name: 'Roll & sway', axes: ['roll', 'sway'] },
  { name: 'Pitch & surge', axes: ['pitch', 'surge'] },
  { name: 'Twist', axes: ['twist'] },
  { name: 'Vibe', axes: ['vibe'] },
  { name: 'Suction', axes: ['suction'] }
]

const cap = (a: string): string => a[0].toUpperCase() + a.slice(1)

export interface PairRow {
  name: string
  axes: AxisName[]
  /** The pair it belongs to, and whether this row has its chain. */
  pair: AxisName[] | null
  chain: boolean
  linked: boolean
}

/** The rows to show. A pair whose values differ is always shown apart: one row couldn't tell them both. */
export function pairRows(axes: readonly AxisName[], apart: string[], same: (a: AxisName, b: AxisName) => boolean): PairRow[] {
  return PAIR_ROWS.flatMap(({ name, axes: all }): PairRow[] => {
    const here = all.filter((a) => axes.includes(a))
    if (!here.length) return []
    if (here.length === 1) return [{ name: cap(here[0]), axes: here, pair: null, chain: false, linked: false }]
    if (!apart.includes(here[0]) && same(here[0], here[1])) return [{ name, axes: here, pair: here, chain: true, linked: true }]
    return here.map((a, i) => ({ name: cap(a), axes: [a], pair: here, chain: i === 0, linked: false }))
  })
}
