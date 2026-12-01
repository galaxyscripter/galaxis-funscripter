import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { PANEL_DEFAULT, PANEL_MIN, widest, type PanelKind } from '../../shared/layout'
import { Icon } from './Icon'
import { useSlide } from './Motion'

const KEY = 'galaxy.widths'

/** Panel widths as last dragged, per panel. */
export function useWidths(): [Record<PanelKind, number>, (k: PanelKind, w: number) => void] {
  const [w, setW] = useState<Record<PanelKind, number>>(() => {
    try {
      return { ...PANEL_DEFAULT, ...(JSON.parse(localStorage.getItem(KEY) ?? '{}') as object) }
    } catch {
      return PANEL_DEFAULT
    }
  })
  return [
    w,
    (k, v) =>
      setW((old) => {
        const next = { ...old, [k]: Math.round(v) }
        localStorage.setItem(KEY, JSON.stringify(next))
        return next
      })
  ]
}

/** Width of an element, kept up to date. */
export function useWidthOf(ref: RefObject<HTMLElement | null>): number {
  const [w, setW] = useState(() => window.innerWidth)
  useEffect(() => {
    const el = ref.current!
    const o = new ResizeObserver(() => setW(el.clientWidth))
    o.observe(el)
    setW(el.clientWidth)
    return () => o.disconnect()
  }, [ref])
  return w
}

/** A panel beside the player; its inner edge drags. Double-click the edge for the usual width. */
export function Side({
  side,
  kind,
  width,
  total,
  other,
  onWidth,
  full,
  stage,
  onCaret,
  children
}: {
  side: 'left' | 'right'
  kind: PanelKind
  width: number
  total: number
  /** Width of the panel on the other side (0 = none). */
  other: number
  onWidth: (w: number) => void
  /** Takes all the room; the player floats over it. */
  full?: boolean
  stage?: RefObject<HTMLElement | null>
  /** The caret on the edge. */
  onCaret?: () => void
  children: ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  const drag = useRef<{ x: number; w: number } | null>(null)
  useSlide(ref, side, (el) => stage?.current && cutOut(el, stage.current, full ? 8 : 12))
  useHole(ref, stage, true, full ? 8 : 12)
  const set = (w: number): void => onWidth(Math.max(PANEL_MIN[kind], Math.min(widest(total, other), w)))
  return (
    <div ref={ref} className={`side ${side}${full ? ' full' : ''}`} style={full ? undefined : { width }}>
      {children}
      {!full && (
        <div
          className="side-edge"
          role="separator"
          aria-orientation="vertical"
          aria-label="Panel width"
          aria-valuenow={width}
          tabIndex={0}
          title="Drag to resize · double-click for the usual width"
          onPointerDown={(e) => {
            if ((e.target as HTMLElement).closest('button')) return
            e.currentTarget.setPointerCapture(e.pointerId)
            drag.current = { x: e.clientX, w: width }
            document.body.classList.add('resizing')
          }}
          onPointerMove={(e) => {
            if (drag.current) set(drag.current.w + (e.clientX - drag.current.x) * (side === 'left' ? 1 : -1))
          }}
          onLostPointerCapture={() => {
            drag.current = null
            document.body.classList.remove('resizing')
          }}
          onDoubleClick={(e) => !(e.target as HTMLElement).closest('button') && set(PANEL_DEFAULT[kind])}
          onKeyDown={(e) => {
            const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
            if (!d) return
            e.preventDefault()
            e.stopPropagation()
            set(width + d * (side === 'left' ? 1 : -1) * (e.shiftKey ? 60 : 20))
          }}
        >
          {onCaret && (
            <button className="side-caret" title="Close the library (⌘L)" onClick={onCaret}>
              <Icon name="chevron-left" size={16} label="Close the library" />
            </button>
          )}
        </div>
      )}
    </div>
  )
}

/** The video is a native view under the page, and the side pages lie under the player's: each is
 *  cut out where the player is, so it shows through and clicks go to it. */
export function useHole(ref: RefObject<HTMLDivElement | null>, stage: RefObject<HTMLElement | null> | undefined, on: boolean, radius: number, square = false): void {
  // Before the first frame is drawn: otherwise the panel shows through the picture for a moment.
  useLayoutEffect(() => {
    const el = ref.current
    if (!el || !on) return
    let frame = 0
    let last = ''
    const loop = (): void => {
      frame = requestAnimationFrame(loop)
      if (stage?.current) last = cutOut(el, stage.current, radius, square, last)
    }
    loop()
    return () => {
      cancelAnimationFrame(frame)
      el.style.clipPath = ''
    }
  }, [ref, stage, on, radius, square])
}

/** Leaves out of `el` what the player covers. Returns the shape, so the same one isn't set twice. */
function cutOut(el: HTMLElement, stage: HTMLElement, k: number, square = false, last = ''): string {
  const s = stage.getBoundingClientRect()
  const r = el.getBoundingClientRect()
  if (!r.width) return last
  const [x, y, w, h] = [s.left - r.left, s.top - r.top, s.width, s.height]
  const round = `M${x + k} ${y}h${w - 2 * k}a${k} ${k} 0 0 1 ${k} ${k}v${h - 2 * k}a${k} ${k} 0 0 1 ${-k} ${k}h${2 * k - w}a${k} ${k} 0 0 1 ${-k} ${-k}v${2 * k - h}a${k} ${k} 0 0 1 ${k} ${-k}z`
  const hole = square ? `M${x + k} ${y}h${w - 2 * k}a${k} ${k} 0 0 1 ${k} ${k}v${h - k}h${-w}v${k - h}a${k} ${k} 0 0 1 ${k} ${-k}z` : round
  const path = `path(evenodd, "M0 0H${r.width}V${r.height}H0z${hole}")`
  if (path !== last) el.style.clipPath = path
  return path
}
