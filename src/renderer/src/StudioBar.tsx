import { useRef, useState } from 'react'
import { TRACK_AXES, type StudioState, type TrackAxis } from '../../shared/api'
import { Check, Switch } from './Fields'
import { Info } from './Info'
import { AXIS_LABELS } from './useDevice'
import { Icon } from './Icon'
import { Popover } from './LibraryPanel'
import { LANE_ORDER, STUDIO_TABS, type Draw } from './Studio'
import { Glide, useUnroll } from './Motion'

const api = window.galaxy.studio

/** The steps of the work. The Editor is still to come. */
const STEPS = [...STUDIO_TABS.slice(0, 4), 'Editor', ...STUDIO_TABS.slice(4)] as const

/** Under the top bar in Studio: the steps, what goes to the device, undo, redo and the history. */
export function StudioBar({ studio, draw }: { studio: StudioState; draw: Draw }) {
  const bar = useRef<HTMLDivElement>(null)
  useUnroll(bar)
  const [menu, setMenu] = useState(false)
  const busy = studio.phase === 'tracking' || studio.phase === 'cuts'
  return (
    <div className="studio-bar" ref={bar}>
      <div className="glides" role="tablist" aria-label="Steps">
        <Glide />
        {STEPS.map((t, i) => {
          const at = STEPS.indexOf(draw.tab)
          const done = i < at && t !== 'Editor'
          return (
            <button key={t} role="tab" aria-selected={draw.tab === t} className={draw.tab === t ? 'on' : done ? 'done' : ''} disabled={t === 'Editor'} title={t === 'Editor' ? 'In development' : undefined} onClick={() => t !== 'Editor' && draw.setTab(t)}>
              <i>{done ? <Icon name="check" size={10} /> : i + 1}</i> {t}
            </button>
          )
        })}
      </div>
      <SendTo studio={studio} />
      <i className="bar-rule" />
      <button className="icon-button" title="Undo (⌘Z)" disabled={busy || studio.historyAt <= 0} onClick={() => api.goHistory(studio.historyAt - 1)}>
        <Icon name="undo" size={20} label="Undo" />
      </button>
      <button className="icon-button" title="Redo (⇧⌘Z)" disabled={busy || studio.historyAt >= studio.history.length - 1} onClick={() => api.goHistory(studio.historyAt + 1)}>
        <Icon name="redo" size={20} label="Redo" />
      </button>
      <div className="pop-anchor">
        <button className={`button${menu ? ' active' : ''}`} aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
          <Icon name="history" size={16} /> History
        </button>
        {menu && (
          <Popover wide onClose={() => setMenu(false)}>
            <div className="history" role="list">
              {studio.history.length === 0 && <span className="set-hint">Changes show up here.</span>}
              {studio.history.map((h, i) => (
                <button key={i} role="listitem" className={`${i === studio.historyAt ? 'on' : i > studio.historyAt ? 'undone' : ''}${h.selection ? ' choice' : ''}`} disabled={busy} onClick={() => api.goHistory(i)}>
                  <i />
                  <span>{h.label}</span>
                  <small>{new Date(h.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}</small>
                </button>
              ))}
            </div>
            <span className="set-hint">Click a step to go back to it. Kept until you open another video.</span>
          </Popover>
        )}
      </div>
    </div>
  )
}

/** Sends what was generated to the device, from any step. */
function SendTo({ studio }: { studio: StudioState }) {
  const [open, setOpen] = useState(false)
  const made = LANE_ORDER.filter((a) => studio.made[a]?.where.length)
  const on = (a: TrackAxis): boolean => !studio.muted.includes(a)
  const heard = made.filter(on)
  const sends = studio.output === 'tracking' && made.length > 0
  // ⌥ click leaves only that one, and again all of them.
  const click = (a: TrackAxis, only: boolean): void => {
    if (only) api.setMuted(heard.length === 1 && heard[0] === a ? [] : TRACK_AXES.filter((x) => x !== a))
    else api.setMuted(on(a) ? [...studio.muted, a] : studio.muted.filter((x) => x !== a))
  }
  const count = !made.length ? 'Nothing yet' : heard.length === made.length ? `${made.length} ax${made.length === 1 ? 'is' : 'es'}` : `${heard.length} of ${made.length} axes`
  return (
    <>
      <Switch checked={sends} disabled={!made.length} label="Send to device" onChange={(v) => api.setOutput(v ? 'tracking' : 'off')} />
      <Info id="studioOutput" />
      <div className="pop-anchor axes-through">
        <button className="version-button" aria-expanded={open} disabled={!made.length} title={made.length ? 'Axes sent to the device' : 'Generate something first'} onClick={() => setOpen((v) => !v)}>
          <span className="ellipsis">{count}</span>
          <Icon name="chevron-down" size={14} />
        </button>
        {open && made.length > 0 && (
          <Popover onClose={() => setOpen(false)}>
            <span className="menu-label">Axes sent to the SR6</span>
            {made.map((a) => (
              <div key={a} className="menu-item axis-item" role="menuitemcheckbox" aria-checked={on(a)} title="⌥ click: only this one" onClick={(e) => click(a, e.altKey)}>
                <span onClick={(e) => e.stopPropagation()}>
                  <Check checked={on(a)} label={AXIS_LABELS[a]} onChange={() => click(a, false)} />
                </span>
                <Icon name={`axis-${a}`} size={16} />
                <span>{AXIS_LABELS[a]}</span>
              </div>
            ))}
            <hr className="menu-rule" />
            <button className="menu-item" disabled={heard.length === made.length} onClick={() => api.setMuted([])}>
              <span>All of them</span>
            </button>
          </Popover>
        )}
      </div>
    </>
  )
}
