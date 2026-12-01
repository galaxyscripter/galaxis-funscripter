import { createContext, useContext, useEffect, useState } from 'react'
import type { Settings, SettingsPatch, UiSettings } from '../../shared/api'
import { keysFor, pretty, type ActionId } from '../../shared/shortcuts'

export const SettingsContext = createContext<Settings | null>(null)
export const useSettings = (): Settings | null => useContext(SettingsContext)
export const patchSettings = (c: SettingsPatch): void => window.galaxy.settings.set(c)
export const isMac = window.galaxy.platform === 'darwin'

/** "Space", "⌘G": the key an action is on, for tooltips. */
export function useKeyLabel(): (id: ActionId) => string {
  const s = useSettings()
  const keys = keysFor(s?.shortcuts ?? {})
  return (id) => pretty(keys[id], isMac)
}

export function useLoadSettings(): Settings | null {
  const [s, setS] = useState<Settings | null>(null)
  useEffect(() => {
    void window.galaxy.settings.get().then(setS)
    return window.galaxy.settings.onChange(setS)
  }, [])
  useEffect(() => {
    if (!s) return
    const look = (): void => applyLook(s.ui)
    look()
    dark?.addEventListener('change', look)
    less?.addEventListener('change', look)
    return () => {
      dark?.removeEventListener('change', look)
      less?.removeEventListener('change', look)
    }
  }, [s])
  return s
}

const dark = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : null

const less = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null

/** Appearance settings become CSS variables and classes on the page. */
function applyLook(ui: UiSettings): void {
  const root = document.documentElement
  root.classList.toggle('light', ui.look === 'light' || (ui.look === 'system' && dark?.matches === false))
  root.style.setProperty('--float-alpha', String(1 - Math.min(60, Math.max(0, ui.transparency)) / 100))
  root.classList.toggle('still', ui.reduceMotion || less?.matches === true)
  colours.clear()
  // What is drawn rather than styled follows.
  window.dispatchEvent(new Event('galaxy-look'))
}

/** A colour of the appearance, for what is drawn on a canvas. */
export function css(name: string): string {
  const known = colours.get(name)
  if (known) return known
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim() || '#fff'
  colours.set(name, v)
  return v
}
// Read once per appearance: canvases ask for them many times a second.
const colours = new Map<string, string>()
export const isLight = (): boolean => document.documentElement.classList.contains('light')

/** Changes whenever the appearance does, so canvases paint again. */
export function useLook(): number {
  const [n, set] = useState(0)
  useEffect(() => {
    const on = (): void => set((x) => x + 1)
    window.addEventListener('galaxy-look', on)
    return () => window.removeEventListener('galaxy-look', on)
  }, [])
  return n
}
