import { useEffect, useRef } from 'react'
import { keyId, keysFor, type ActionId } from '../../shared/shortcuts'

export type Actions = Partial<Record<ActionId, (e: KeyboardEvent) => void>> & {
  /** Feel preset on a number key, 1–10. */
  feel?: (slot: number) => void
  smoothing?: (slot: number) => void
  escape?: () => void
  /** A held action's key came up (or the window lost focus). */
  release?: (id: ActionId) => void
}

/** Runs shortcuts from one table. They never fire while typing in a field. */
export function useKeyboard(custom: Record<string, string>, actions: Actions, enabled: boolean): void {
  const live = useRef({ custom, actions, enabled })
  live.current = { custom, actions, enabled }
  useEffect(() => {
    /** Held keys: what to release. */
    const held = new Map<string, ActionId>()
    const down = (e: KeyboardEvent): void => {
      const { custom: c, actions: a, enabled: on } = live.current
      const t = e.target as HTMLElement
      if (!on || t.closest?.('input, textarea, select, [contenteditable]')) return
      const id = keyId(e)
      if (!id) return
      if (id === 'Escape') {
        a.escape?.()
        return
      }
      const digit = /^(Shift\+)?(\d)$/.exec(id)
      if (digit) {
        const slot = digit[2] === '0' ? 10 : Number(digit[2])
        if (digit[1]) a.smoothing?.(slot)
        else a.feel?.(slot)
        e.preventDefault()
        return
      }
      const keys = keysFor(c)
      let action = (Object.keys(keys) as ActionId[]).find((k) => keys[k] === id)
      // Shift + a seek key = three times as far.
      if (!action && id.startsWith('Shift+')) {
        const plain = id.slice(6)
        action = (['back', 'forward'] as ActionId[]).find((k) => keys[k] === plain)
      }
      if (!action || !a[action]) return
      // A focused control keeps the keys it uses itself.
      if (t.closest?.('[role=slider]') && /^(Shift\+)?Arrow/.test(id)) return
      if (id === 'Space' && t.closest?.('button, [role=slider]')) return
      e.preventDefault()
      if (action === 'edge' || action === 'tapSync') {
        if (e.repeat || held.has(e.code)) return
        held.set(e.code, action)
      }
      a[action]!(e)
    }
    const up = (e: KeyboardEvent): void => {
      const action = held.get(e.code)
      if (!action) return
      held.delete(e.code)
      live.current.actions.release?.(action)
    }
    const blur = (): void => {
      for (const a of held.values()) live.current.actions.release?.(a)
      held.clear()
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', blur)
    return () => {
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', blur)
      blur()
    }
  }, [])
}
