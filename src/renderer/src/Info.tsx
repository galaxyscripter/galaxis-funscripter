import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { HELP, type HelpId } from '../../shared/help'
import { Icon } from './Icon'
import { useLeaving } from './Motion'

export const InfoContext = createContext(true)

/** A small ⓘ that explains the adjustment beside it. */
export function Info({ id }: { id: HelpId }) {
  const on = useContext(InfoContext)
  const [open, setOpen] = useState(false)
  const btn = useRef<HTMLButtonElement>(null)
  if (!on) return null
  return (
    <>
      <button
        ref={btn}
        type="button"
        className="info-button"
        aria-label={`About ${HELP[id].title}`}
        aria-expanded={open}
        onClick={(e) => {
          e.preventDefault()
          e.stopPropagation()
          setOpen((v) => !v)
        }}
      >
        <Icon name="info" size={14} />
      </button>
      {open && <Card id={id} at={btn.current!} onClose={() => setOpen(false)} />}
    </>
  )
}

function Card({ id, at, onClose }: { id: HelpId; at: HTMLElement; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState({ left: -999, top: -999 })
  const h = HELP[id]
  useLeaving(ref)
  useLayoutEffect(() => {
    const a = at.getBoundingClientRect()
    const r = ref.current!.getBoundingClientRect()
    const left = Math.max(10, Math.min(innerWidth - r.width - 10, a.left - r.width / 2))
    const below = a.bottom + 8
    setPos({ left, top: below + r.height < innerHeight - 10 ? below : Math.max(10, a.top - r.height - 8) })
  }, [at])
  useEffect(() => {
    const down = (e: PointerEvent): void => {
      if (!ref.current?.contains(e.target as Node) && !at.contains(e.target as Node)) onClose()
    }
    const key = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    window.addEventListener('pointerdown', down)
    window.addEventListener('keydown', key, true)
    window.addEventListener('blur', onClose)
    return () => {
      window.removeEventListener('pointerdown', down)
      window.removeEventListener('keydown', key, true)
      window.removeEventListener('blur', onClose)
    }
  }, [at, onClose])
  return createPortal(
    <div ref={ref} className="info-card" role="dialog" aria-label={h.title} style={pos} onClick={(e) => e.stopPropagation()}>
      <strong>{h.title}</strong>
      <p>{h.what}</p>
      {h.more && (
        <p>
          <b>Higher:</b> {h.more}
          <br />
          <b>Lower:</b> {h.less}
        </p>
      )}
      {h.example && (
        <p>
          <b>Example:</b> {h.example}
        </p>
      )}
      {h.also && <small>Also affected by: {h.also}</small>}
    </div>,
    document.body
  )
}
