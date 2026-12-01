import { useEffect, useRef, useState } from 'react'
import { Icon } from './Icon'

export interface TrayItem {
  key: string
  name: string
  active: boolean
  onClick: () => void
}

/** Named presets on the video's right edge. Tucked away it is only a small caret; the tray
 *  slides out when the pointer reaches it, and for a moment when a key switches preset. */
export function PresetTray({ feel, smoothing, always }: { feel: TrayItem[]; smoothing: TrayItem[]; always: boolean }) {
  const [shown, setShown] = useState(false)
  const active = [...feel, ...smoothing].filter((x) => x.active).map((x) => x.key).join('|')
  const last = useRef<string | null>(null)
  useEffect(() => {
    // Not on the first render, when the presets merely arrive.
    const switched = last.current !== null && last.current !== active
    last.current = active
    if (!switched) return
    setShown(true)
    const t = setTimeout(() => setShown(false), 1600)
    return () => clearTimeout(t)
  }, [active])
  const row = (x: TrayItem, cls: string) => (
    <button
      key={x.key}
      className={`${cls}${x.active ? ' active' : ''}`}
      aria-pressed={x.active}
      title={`${x.name} (${x.key})`}
      onClick={(e) => {
        x.onClick()
        e.currentTarget.blur()
      }}
    >
      <span className="tray-name">{x.name}</span>
      {cls === 'tray-preset' && <span className="tray-key">{x.key}</span>}
    </button>
  )
  const [hover, setHover] = useState(false)
  const out = always || shown || hover
  return (
    <div
      className={`preset-dock${out ? ' open' : ''}`}
      onPointerEnter={() => setHover(true)}
      onPointerLeave={() => setHover(false)}
      onPointerDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
    <button className="preset-caret" aria-label="Presets" aria-expanded={out} tabIndex={out ? -1 : 0} onClick={() => setHover(true)} onFocus={(e) => e.target.matches(':focus-visible') && setHover(true)}>
      <Icon name="chevron-down" size={16} />
    </button>
    <div className="preset-tray" role="group" aria-label="Presets" inert={!out}>
      <div className="tray-line">
        <span className="tray-title">Feel</span>
        {feel.map((x) => row(x, 'tray-preset'))}
      </div>
      {smoothing.length > 0 && (
        <div className="tray-line">
          <span className="tray-title">Smoothing</span>
          {smoothing.map((x) => row(x, 'tray-preset'))}
        </div>
      )}
    </div>
    </div>
  )
}
