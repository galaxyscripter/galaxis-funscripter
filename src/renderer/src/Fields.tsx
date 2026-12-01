import { BY_LABEL } from '../../shared/help'
import { Info } from './Info'
import { useEffect, useRef, useState } from 'react'
import { Icon } from './Icon'

interface NumberFieldProps {
  value: number | null
  onCommit: (v: number | null) => void
  label: string
  /** Shown greyed when value is null (e.g. the global value an override would replace). */
  placeholder?: string
  min?: number
  max?: number
  /** Arrow keys step by this (Shift: ×5). */
  step?: number
  allowNegative?: boolean
  /** Empty input commits null (clears an override). */
  allowEmpty?: boolean
  disabled?: boolean
  className?: string
}

/** Small number box: type and press Enter (or leave), or nudge with ↑/↓. */
export function NumberField({
  value,
  onCommit,
  label,
  placeholder,
  min = -Infinity,
  max = Infinity,
  step = 1,
  allowNegative = false,
  allowEmpty = false,
  disabled,
  className = ''
}: NumberFieldProps) {
  const [text, setText] = useState(value === null ? '' : String(Math.round(value)))
  const editing = useRef(false)
  useEffect(() => {
    if (!editing.current) setText(value === null ? '' : String(Math.round(value)))
  }, [value])

  const clamp = (v: number): number => Math.min(max, Math.max(min, v))
  const commit = (raw: string): void => {
    editing.current = false
    if (raw.trim() === '' || raw === '-') {
      if (allowEmpty) onCommit(null)
      else setText(value === null ? '' : String(Math.round(value)))
      return
    }
    const n = Number(raw)
    if (!Number.isFinite(n)) {
      setText(value === null ? '' : String(Math.round(value)))
      return
    }
    const v = clamp(n)
    setText(String(Math.round(v)))
    onCommit(v)
  }

  return (
    <input
      className={`field number ${className}`}
      inputMode="numeric"
      value={text}
      placeholder={placeholder}
      aria-label={label}
      disabled={disabled}
      onFocus={(e) => {
        editing.current = true
        e.target.select()
      }}
      onChange={(e) => setText(e.target.value.replace(allowNegative ? /[^\d-]/g : /\D/g, ''))}
      onBlur={() => commit(text)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') (e.target as HTMLInputElement).blur()
        if (e.key === 'Escape') {
          editing.current = false
          setText(value === null ? '' : String(Math.round(value)))
          ;(e.target as HTMLInputElement).blur()
        }
        if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
          e.preventDefault()
          const base = text === '' ? Number(placeholder) || 0 : Number(text) || 0
          const next = clamp(base + (e.shiftKey ? step * 5 : step) * (e.key === 'ArrowUp' ? 1 : -1))
          setText(String(next))
          onCommit(next)
        }
      }}
    />
  )
}

/** Square tick box from the Video Adjustments design. */
export function Check({
  checked,
  onChange,
  label,
  disabled
}: {
  checked: boolean
  onChange: (v: boolean) => void
  label: string
  disabled?: boolean
}) {
  return (
    <button
      className={`check${checked ? ' on' : ''}`}
      role="checkbox"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      {checked && <Icon name="check" size={16} />}
    </button>
  )
}

/** On/off switch with its label (and a quiet note). */
export function Switch({
  checked,
  onChange,
  label,
  note,
  disabled,
  bare
}: {
  checked: boolean
  onChange: (v: boolean) => void
  label: string
  note?: string
  disabled?: boolean
  /** Only the switch; the label is for screen readers. */
  bare?: boolean
}) {
  const about = bare ? undefined : BY_LABEL[label]
  const button = (
    <button
      className={`switch${checked ? ' on' : ''}`}
      role="switch"
      aria-checked={checked}
      aria-label={bare ? label : undefined}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-track">
        <span />
      </span>
      {!bare && <span>{label}</span>}
      {!bare && note && <span className="set-hint">{note}</span>}
    </button>
  )
  return about ? (
    <span className="switch-line">
      {button}
      <Info id={about} />
    </span>
  ) : (
    button
  )
}
