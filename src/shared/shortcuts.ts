/** Keyboard shortcuts: one list, used by the page, the menu and Settings → Shortcuts. */

export type ActionId =
  | 'toggle' | 'back' | 'forward' | 'volumeUp' | 'volumeDown' | 'mute' | 'fullscreen'
  | 'lengthDown' | 'lengthUp' | 'depthDown' | 'depthUp' | 'smoothDown' | 'smoothUp' | 'edge' | 'motionPause' | 'liveReset'
  | 'scriptPanel' | 'scriptView' | 'fillGaps' | 'vrReset' | 'tapSync' | 'marker' | 'toolSelect' | 'toolHighlight' | 'quickPass'

export const DEFAULT_KEYS: Record<ActionId, string> = {
  toggle: 'Space',
  back: 'ArrowLeft',
  forward: 'ArrowRight',
  volumeUp: 'ArrowUp',
  volumeDown: 'ArrowDown',
  mute: 'm',
  fullscreen: 'f',
  lengthDown: '[',
  lengthUp: ']',
  depthDown: ';',
  depthUp: "'",
  smoothDown: '-',
  smoothUp: '=',
  edge: 'e',
  motionPause: 'p',
  liveReset: 'Backspace',
  scriptPanel: 'a',
  scriptView: 't',
  fillGaps: 'Mod+g',
  vrReset: 'r',
  tapSync: 'y',
  marker: 'k',
  toolSelect: 'v',
  toolHighlight: 'h',
  quickPass: 'q'
}

export const SHORTCUT_GROUPS: { title: string; rows: { label: string; keys: ActionId[] }[]; fixed?: { label: string; text: string }[] }[] = [
  {
    title: 'Playback',
    rows: [
      { label: 'Play / pause', keys: ['toggle'] },
      { label: 'Back / forward', keys: ['back', 'forward'] },
      { label: 'Volume', keys: ['volumeUp', 'volumeDown'] },
      { label: 'Mute', keys: ['mute'] },
      { label: 'Fullscreen', keys: ['fullscreen'] }
    ]
  },
  {
    title: 'Presets',
    rows: [],
    fixed: [
      { label: 'Feel presets', text: '1 – 0' },
      { label: 'Smoothing presets', text: '⇧1 – ⇧0' }
    ]
  },
  {
    title: 'Live adjust',
    rows: [
      { label: 'Stroke length', keys: ['lengthDown', 'lengthUp'] },
      { label: 'Depth', keys: ['depthDown', 'depthUp'] },
      { label: 'Smoothness', keys: ['smoothDown', 'smoothUp'] },
      { label: 'Edge (hold)', keys: ['edge'] },
      { label: 'Pause motion', keys: ['motionPause'] },
      { label: 'Reset live changes', keys: ['liveReset'] }
    ]
  },
  {
    title: 'Panels and safety',
    rows: [
      { label: 'Script panel', keys: ['scriptPanel'] },
      { label: 'Script view', keys: ['scriptView'] },
      { label: 'Fill gaps', keys: ['fillGaps'] },
      { label: 'Reset VR view', keys: ['vrReset'] },
      { label: 'Tap to sync', keys: ['tapSync'] },
      { label: 'Studio: marker', keys: ['marker'] },
      { label: 'Studio: select / highlight tool', keys: ['toolSelect', 'toolHighlight'] },
      { label: 'Studio: place by clicks', keys: ['quickPass'] }
    ]
  }
]

export interface KeyLike {
  key: string
  code: string
  metaKey: boolean
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
}

/** Canonical name of a key press: "Space", "a", "Shift+1", "Mod+g". Empty for a modifier alone. */
export function keyId(e: KeyLike): string {
  if (['Shift', 'Control', 'Alt', 'Meta', 'CapsLock', 'Dead'].includes(e.key)) return ''
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(e.code)
  const base = e.key === ' ' ? 'Space' : digit ? digit[1] : e.key.length === 1 ? e.key.toLowerCase() : e.key
  // For symbols the key itself already says whether Shift was held ("[" and "{").
  const shift = e.shiftKey && (!!digit || base.length > 1 || /[a-z]/.test(base))
  return `${e.metaKey || e.ctrlKey ? 'Mod+' : ''}${e.altKey ? 'Alt+' : ''}${shift ? 'Shift+' : ''}${base}`
}

export function keysFor(custom: Record<string, string>): Record<ActionId, string> {
  const out = { ...DEFAULT_KEYS }
  for (const id of Object.keys(out) as ActionId[]) if (custom[id]) out[id] = custom[id]
  return out
}

/** Keys that can't be given to an action. */
export function reserved(id: string): string | null {
  if (/^(Shift\+)?\d$/.test(id)) return 'Number keys switch presets'
  if (id === 'Escape' || id === 'Tab' || id === 'Enter') return 'That key is used by the app itself'
  if (/^Mod\+(Shift\+)?[a-fh-z=\-+0-9,]$/.test(id) && id !== 'Mod+g') return 'That combination belongs to the menus'
  return null
}

/** The action already using `id`, if any. */
export function clash(id: string, forAction: ActionId, custom: Record<string, string>): ActionId | null {
  const keys = keysFor(custom)
  return (Object.keys(keys) as ActionId[]).find((a) => a !== forAction && keys[a] === id) ?? null
}

export function actionLabel(id: ActionId): string {
  for (const g of SHORTCUT_GROUPS) for (const r of g.rows) if (r.keys.includes(id)) return r.label
  return id
}

export function pretty(id: string, mac: boolean): string {
  return id
    .replace('Mod+', mac ? '⌘' : 'Ctrl+')
    .replace('Alt+', mac ? '⌥' : 'Alt+')
    .replace('Shift+', mac ? '⇧' : 'Shift+')
    .replace('ArrowLeft', '←')
    .replace('ArrowRight', '→')
    .replace('ArrowUp', '↑')
    .replace('ArrowDown', '↓')
    .replace('Backspace', '⌫')
    .replace(/([^+⌘⌥⇧]+)$/, (m) => m.toUpperCase())
}
