import { useState } from 'react'
import type { AxisName } from '../../shared/api'
import { pairRows, type PairRow } from '../../shared/pairs'
import { Icon } from './Icon'

/** Axes in pairs. `can`: whether one row could be both at all. `join`: what the second one takes over from the first when the chain is closed. `place` keeps its own chains. */
export function usePairs(place: string, axes: readonly AxisName[], same: (a: AxisName, b: AxisName) => boolean, join: (from: AxisName, to: AxisName) => void, can: (a: AxisName, b: AxisName) => boolean = () => true): (PairRow & { button: React.ReactNode })[] {
  const key = `galaxy.apart.${place}`
  const [apart, setApart] = useState<string[]>(() => (localStorage.getItem(key) ?? '').split(',').filter(Boolean))
  const put = (l: string[]): void => {
    localStorage.setItem(key, l.join())
    setApart(l)
  }
  return pairRows(axes, apart, same).map((r) => ({
    ...r,
    button: r.chain && can(r.pair![0], r.pair![1]) ? (
      <button
        className="icon-button small chain"
        aria-pressed={r.linked}
        title={r.linked ? 'Set them one by one' : 'One setting for both (the first one’s)'}
        onClick={() => {
          const [a, b] = r.pair!
          if (r.linked) return put([...apart, a])
          put(apart.filter((x) => x !== a))
          if (!same(a, b)) join(a, b)
        }}
      >
        <Icon name="chain" size={14} label={r.linked ? 'Set them one by one' : 'One setting for both'} />
      </button>
    ) : null
  }))
}
