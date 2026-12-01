import { useEffect, useRef, useState } from 'react'
import type { StudioState, TrackSection } from '../../shared/api'
import { ACTIONS, freeLetter, letter, letters, sceneColour, sceneOf, scenes } from '../../shared/scenes'
import { Info } from './Info'
import { Icon } from './Icon'
import { Popover } from './LibraryPanel'
import type { Draw } from './Studio'
import { viewColour } from './ViewBadge'
import { useLeaving } from './Motion'

const api = window.galaxy.studio

/** Left of the timeline: what the pointer does, and what is done to the view at the playhead. */
export function TimelineTools({ studio, draw, magnet, onMagnet, cuts }: { studio: StudioState; draw: Draw; magnet: boolean; onMagnet: () => void; cuts: number[] }) {
  const [more, setMore] = useState(false)
  const s = draw.section
  const k = s ? studio.sections.indexOf(s) : -1
  const busy = studio.phase === 'tracking' || studio.phase === 'cuts'
  const close = (): void => setMore(false)
  const item = (label: string, run: () => void, off = false, on = false) => (
    <button className={`menu-item${on ? ' selected' : ''}`} disabled={off} onClick={() => (run(), close())}>
      <span>{label}</span>
    </button>
  )
  return (
    <div className="tl-tools" role="toolbar" aria-label="Timeline tools" aria-orientation="vertical">
      <button className={draw.tool === 'select' ? 'on' : ''} aria-pressed={draw.tool === 'select'} title="Select (V)" onClick={() => draw.setTool('select')}>
        <Icon name="cursor" size={20} label="Select" />
      </button>
      <button className={draw.tool === 'highlight' ? 'on' : ''} aria-pressed={draw.tool === 'highlight'} title="Highlight: drag across the timeline (H)" onClick={() => draw.setTool('highlight')}>
        <Icon name="highlight" size={20} label="Highlight" />
      </button>
      <button disabled={busy} title="Split: a new view starts at the playhead (K)" onClick={() => api.addMarker(draw.now())}>
        <Icon name="split" size={20} label="Split" />
      </button>
      <button disabled={busy || k <= 0} title="Join this view with the one before" onClick={() => s && api.removeMarker(s.id)}>
        <Icon name="join" size={20} label="Join" />
      </button>
      <button className={draw.loop ? 'lit' : ''} aria-pressed={draw.loop} title={draw.mark ? 'Play the highlight over and over' : 'Play this view over and over'} onClick={() => draw.setLoop(!draw.loop)}>
        <Icon name="loop" size={20} label="Loop" />
      </button>
      <button className={magnet ? 'lit' : ''} aria-pressed={magnet} title="Snapping (hold ⌥ to let go)" onClick={onMagnet}>
        <Icon name="magnet" size={20} label="Snapping" />
      </button>
      <div className="pop-anchor">
        <button aria-expanded={more} title="More" onClick={() => setMore((v) => !v)}>
          <Icon name="more" size={20} label="More" />
        </button>
        {more && (
          <Popover onClose={close}>
            {!studio.scanned ? item('Find the cuts', () => api.findCuts(), busy) : item(`Split at ${cuts.length} cut${cuts.length === 1 ? '' : 's'} found`, () => api.useCuts(), busy || !cuts.length)}
            {s && item('A new section starts here', () => api.scene(s.id, 'new'), busy || sceneOf(studio.sections, s.id)?.sections[0].id === s.id)}
            {s && item('Section: part of the one before', () => api.scene(s.id, 'join'), busy || (sceneOf(studio.sections, s.id)?.at ?? 0) === 0)}
            {s && item(`Stroke upside down here${s.flip ? ' (on)' : ''}`, () => api.flip(s.id), false, s.flip)}
            {s && (s.rests.length > 0 || s.status === 'rest') && item('No rests here', () => (s.status === 'rest' && api.setRest(s.id, false), s.rests.length && api.rest(s.startMs, s.endMs, false)), busy)}
            {s && item('Clear this view’s tracking', () => api.clear(s.id), busy)}
            <Discard onDone={close} />
          </Popover>
        )}
      </div>
    </div>
  )
}

function Discard({ onDone }: { onDone: () => void }) {
  const [sure, setSure] = useState(false)
  return (
    <button className="menu-item" onClick={() => (sure ? (api.discard(), onDone()) : setSure(true))} onBlur={() => setSure(false)}>
      <span>{sure ? 'Click again: discard everything tracked' : 'Discard all tracking…'}</span>
    </button>
  )
}

/** Names: what is done in the section, which view this is and what it shows. */
export function ViewMenu({ studio, s, at, onClose, below }: { studio: StudioState; s: TrackSection; at: { x: number; y: number }; onClose: () => void; below?: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  useLeaving(ref)
  useEffect(() => {
    const down = (e: PointerEvent): void => {
      if (!ref.current?.contains(e.target as Node)) onClose()
    }
    const key = (e: KeyboardEvent): void => {
      // With the list of names open, Escape closes that first.
      if (e.key === 'Escape' && !ref.current?.querySelector('[aria-expanded=true]')) (e.stopPropagation(), onClose())
    }
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('keydown', key, true)
    }
  }, [onClose])
  return (
    <div className="view-menu" ref={ref} role="dialog" aria-label="Section and view" style={{ left: Math.max(8, Math.min(at.x, window.innerWidth - 348)), ...(below ? { top: at.y + 14 } : { bottom: window.innerHeight - at.y + 8 }) }}>
      <Names studio={studio} s={s} />
    </div>
  )
}

/** The section's name, the view's letter, and what it shows. */
export function Names({ studio, s }: { studio: StudioState; s: TrackSection }) {
  const next = freeLetter(studio.sections)
  return (
    <div className="names">
      <div className="set-row">
        <div className="set-label">
          <span>
            Section <Info id="section" />
          </span>
        </div>
        <Choose key={`a${s.scene}`} studio={studio} s={s} />
      </div>
      <div className="set-row">
        <div className="set-label">
          <span>
            View <Info id="view" />
          </span>
        </div>
        <div className="chips-wrap">
          {letters(studio.sections).map((c) => (
            <button key={c} className={`chip${s.camera === c ? ' on' : ''}`} aria-pressed={s.camera === c} title={`This is view ${letter(c)}`} onClick={() => api.scene(s.id, 'camera', String(c))}>
              <i className="part-dot" style={{ background: viewColour(studio.sections, s, c) || 'var(--off)' }} /> {letter(c)}
            </button>
          ))}
          <button className="chip" disabled={next === null} title={next === null ? 'All 26 letters are in use' : `A view of its own: ${letter(next)}`} onClick={() => next !== null && api.scene(s.id, 'camera', String(next))}>
            <Icon name="plus" size={12} /> View
          </button>
        </div>
      </div>
      <div className="set-row">
        <div className="set-label">
          <span>
            What view {letter(s.camera)} shows <Info id="shows" />
          </span>
        </div>
        <Name key={`l${s.id} ${s.camera}`} label={`What view ${letter(s.camera)} shows`} placeholder="For example: Hands" value={s.label} onSave={(v) => api.scene(s.id, 'label', v)} />
      </div>
    </div>
  )
}

/** A name to type or to choose. Typing narrows the list. */
function Choose({ studio, s }: { studio: StudioState; s: TrackSection }) {
  const [text, setText] = useState<string | null>(null)
  const [at, setAt] = useState(-1)
  const input = useRef<HTMLInputElement>(null)
  const all = scenes(studio.sections)
  const own = [...new Set(all.map((x) => x.action).filter((a) => a && !ACTIONS.includes(a)))]
  const typed = text?.trim().toLowerCase() ?? ''
  const list = [...own, ...ACTIONS].filter((a) => !typed || text === s.action || a.toLowerCase().includes(typed))
  const open = text !== null
  // Leaving the field saves; put() did that already, or meant not to.
  const left = useRef(false)
  const put = (name: string): void => {
    left.current = true
    setText(null)
    setAt(-1)
    if (name !== s.action) api.scene(s.id, 'action', name)
    input.current?.blur()
  }
  const colour = (a: string): string => sceneColour({ ...all[0], action: a }, all.some((x) => x.action === a) ? all : [...all, { ...all[0], action: a }]) || 'var(--off)'
  return (
    <div className="pop-anchor choose">
      <input
        ref={input}
        className="field"
        role="combobox"
        aria-label="Section: what happens"
        aria-expanded={open}
        placeholder="Not named"
        maxLength={40}
        value={text ?? s.action}
        onFocus={(e) => {
          left.current = false
          setText(s.action)
          e.currentTarget.select()
        }}
        onChange={(e) => (setText(e.target.value), setAt(-1))}
        onBlur={() => !left.current && text !== null && put(text.trim())}
        onKeyDown={(e) => {
          e.stopPropagation()
          if (e.key === 'Enter') put(at >= 0 ? list[at] : (text ?? '').trim())
          else if (e.key === 'Escape') {
            // As it was: leaving must not save.
            e.nativeEvent.stopPropagation()
            put(s.action)
          } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault()
            setAt((k) => (list.length ? (k + (e.key === 'ArrowDown' ? 1 : list.length)) % list.length : -1))
          }
        }}
      />
      <Icon name="chevron-down" size={14} />
      {open && (
        // Pressing in the list must not leave the field first.
        <div className="popover choose-list" role="listbox" onPointerDown={(e) => (e.preventDefault(), e.stopPropagation())} onMouseDown={(e) => e.preventDefault()}>
          <span className="menu-label">Type your own, or choose</span>
          {s.action && typed === s.action.toLowerCase() && (
            <button className="menu-item" onClick={() => put('')}>
              <i className="part-dot" style={{ background: 'var(--off)' }} /> <span>Not named</span>
            </button>
          )}
          {list.map((a, i) => (
            <button key={a} role="option" aria-selected={a === s.action} className={`menu-item${i === at ? ' hover' : ''}`} onClick={() => put(a)}>
              <i className="part-dot" style={{ background: colour(a) }} /> <span>{a}</span>
              {a === s.action && <Icon name="check" size={14} />}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

function Name({ label, placeholder, value, onSave }: { label: string; placeholder: string; value: string; onSave: (v: string) => void }) {
  const [text, setText] = useState(value)
  useEffect(() => setText(value), [value])
  const save = (): void => {
    if (text.trim() !== value) onSave(text.trim())
  }
  return <input className="field" aria-label={label} placeholder={placeholder} maxLength={40} value={text} onChange={(e) => setText(e.target.value)} onBlur={save} onKeyDown={(e) => (e.stopPropagation(), e.key === 'Enter' && e.currentTarget.blur())} />
}
