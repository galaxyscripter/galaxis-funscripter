import { useRef, type PointerEvent as ReactPointerEvent } from 'react'

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v))

function valueAt(track: HTMLElement, clientX: number, min: number, max: number, step: number): number {
  const r = track.getBoundingClientRect()
  const raw = min + ((clientX - r.left) / r.width) * (max - min)
  return clamp(Math.round(raw / step) * step, min, max)
}

interface RangeProps {
  low: number
  high: number
  min?: number
  max?: number
  step?: number
  label: string
  onChange: (low: number, high: number) => void
  /** Live device position (0–100), drawn as a small marker. */
  marker?: number | null
  /** When set, pressing the track away from the handles drives this instead (test mode). */
  onTrackDrag?: ((value: number | null) => void) | null
  disabled?: boolean
}

/** Dual-handle range slider: thin line, two dots, filled between them (from the Device panel design). */
export function RangeSlider({ low, high, min = 0, max = 100, step = 1, label, onChange, marker, onTrackDrag, disabled }: RangeProps) {
  const track = useRef<HTMLDivElement>(null)
  const drag = useRef<'low' | 'high' | 'test' | null>(null)
  const pct = (v: number): string => `${((v - min) / (max - min)) * 100}%`

  const down = (e: ReactPointerEvent<HTMLDivElement>): void => {
    if (disabled || !track.current) return
    const v = valueAt(track.current, e.clientX, min, max, step)
    const r = track.current.getBoundingClientRect()
    const px = (val: number): number => r.left + ((val - min) / (max - min)) * r.width
    const nearLow = Math.abs(e.clientX - px(low))
    const nearHigh = Math.abs(e.clientX - px(high))
    const onHandle = Math.min(nearLow, nearHigh) <= 10
    if (onTrackDrag && !onHandle) {
      drag.current = 'test'
      onTrackDrag(v)
    } else {
      // The closer handle moves; when both sit together, the direction of travel decides.
      drag.current = nearLow < nearHigh || (nearLow === nearHigh && v < low) ? 'low' : 'high'
      move(e.clientX)
    }
    e.currentTarget.setPointerCapture(e.pointerId)
  }

  const move = (clientX: number): void => {
    if (!track.current || !drag.current) return
    const v = valueAt(track.current, clientX, min, max, step)
    if (drag.current === 'test') onTrackDrag?.(v)
    else if (drag.current === 'low') onChange(Math.min(v, high), high)
    else onChange(low, Math.max(v, low))
  }

  const key = (which: 'low' | 'high') => (e: React.KeyboardEvent) => {
    const d = (e.shiftKey ? 10 : 1) * step
    const delta = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? d : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -d : 0
    if (!delta) return
    e.preventDefault()
    e.stopPropagation()
    if (which === 'low') onChange(clamp(low + delta, min, high), high)
    else onChange(low, clamp(high + delta, low, max))
  }

  return (
    <div
      className={`slider range${disabled ? ' disabled' : ''}${onTrackDrag ? ' testing' : ''}`}
      ref={track}
      onPointerDown={down}
      onPointerMove={(e) => drag.current && move(e.clientX)}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
    >
      <div className="slider-line" />
      <div className="slider-fill" style={{ left: pct(low), width: `calc(${pct(high)} - ${pct(low)})` }} />
      {marker != null && <div className="slider-marker" style={{ left: pct(clamp(marker, min, max)) }} />}
      <div
        className="slider-thumb"
        style={{ left: pct(low) }}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={`${label} minimum`}
        aria-valuemin={min}
        aria-valuemax={high}
        aria-valuenow={low}
        onKeyDown={key('low')}
      />
      <div
        className="slider-thumb"
        style={{ left: pct(high) }}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={`${label} maximum`}
        aria-valuemin={low}
        aria-valuemax={max}
        aria-valuenow={high}
        onKeyDown={key('high')}
      />
    </div>
  )
}

interface SingleProps {
  value: number
  min: number
  max: number
  step?: number
  label: string
  onChange: (v: number) => void
  onCommit?: (v: number) => void
  className?: string
}

/** Single-handle slider in the same style. */
export function Slider({ value, min, max, step = 1, label, onChange, onCommit, className }: SingleProps) {
  const track = useRef<HTMLDivElement>(null)
  const dragging = useRef(false)
  const last = useRef(value)
  const pct = `${((clamp(value, min, max) - min) / (max - min)) * 100}%`
  const set = (clientX: number): void => {
    if (!track.current) return
    last.current = valueAt(track.current, clientX, min, max, step)
    onChange(last.current)
  }
  return (
    <div
      className={`slider single ${className ?? ''}`}
      ref={track}
      onPointerDown={(e) => {
        dragging.current = true
        e.currentTarget.setPointerCapture(e.pointerId)
        set(e.clientX)
      }}
      onPointerMove={(e) => dragging.current && set(e.clientX)}
      onPointerUp={() => {
        dragging.current = false
        onCommit?.(last.current)
      }}
      onPointerCancel={() => (dragging.current = false)}
    >
      <div className="slider-line" />
      <div className="slider-fill" style={{ left: 0, width: pct }} />
      <div
        className="slider-thumb"
        style={{ left: pct }}
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        onKeyDown={(e) => {
          const d = (e.shiftKey ? 10 : 1) * step
          const delta = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? d : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -d : 0
          if (!delta) return
          e.preventDefault()
          e.stopPropagation()
          const v = clamp(value + delta, min, max)
          onChange(v)
          onCommit?.(v)
        }}
      />
    </div>
  )
}
