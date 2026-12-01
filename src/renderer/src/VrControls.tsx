import { useEffect, useRef, useState } from 'react'
import type { VrFormat, VrProjection, VrState, VrStereo, VrView } from '../../shared/api'
import { Icon } from './Icon'
import { Popover, Segmented } from './LibraryPanel'
import { Slider } from './Slider'

const vr = window.galaxy.player

export const FOV_MIN = 40
export const FOV_MAX = 140

/** VR layout and view of the current video. */
export function useVr(): VrState | null {
  const [s, setS] = useState<VrState | null>(null)
  useEffect(() => {
    void vr.vr().then(setS)
    return vr.onVr(setS)
  }, [])
  return s
}

function describe(f: VrFormat | null): string {
  if (!f) return 'a normal video'
  const p = f.projection === 'fisheye' ? `fisheye ${f.lensFov}°` : `${f.projection}°`
  const s = f.stereo === 'sbs' ? 'side by side' : f.stereo === 'tb' ? 'top and bottom' : 'single picture'
  return `${p}, ${s}`
}

/** Control-bar button + popover: how to show this video, and the view. */
export function VrButton({ state, disabled }: { state: VrState | null; disabled: boolean }) {
  const [open, setOpen] = useState(false)
  const active = !!state?.active
  const f = state?.format ?? null
  const pick = (projection: VrProjection | '2d'): void => {
    if (projection === '2d') return vr.setVrFormat(null)
    const base = f ?? state?.detected
    vr.setVrFormat({
      projection,
      stereo: base?.stereo ?? 'sbs',
      lensFov: projection === 'fisheye' ? (base?.projection === 'fisheye' ? base.lensFov : 190) : projection === '360' ? 360 : 180
    })
  }
  const stereo = (s: VrStereo): void => {
    if (f) vr.setVrFormat({ ...f, stereo: s })
  }
  return (
    <div className="menu-anchor up">
      <button
        className={`control small${open ? ' on' : ''}`}
        title={active ? `VR view: ${describe(f)}` : 'VR view'}
        aria-pressed={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
      >
        <Icon name="vr" size={24} label="VR view" />
        {active && <span className="control-dot" />}
      </button>
      {open && state && (
        <Popover wide onClose={() => setOpen(false)}>
          <span className="menu-label">Show as</span>
          <Segmented<VrProjection | '2d'>
            value={f?.projection ?? '2d'}
            options={[
              ['2d', '2D'],
              ['180', '180°'],
              ['360', '360°'],
              ['fisheye', 'Fisheye']
            ]}
            onChange={pick}
          />
          {f && (
            <>
              <span className="menu-label">Picture</span>
              <Segmented<VrStereo>
                value={f.stereo}
                options={[
                  ['sbs', 'Side by side'],
                  ['tb', 'Top / bottom'],
                  ['mono', 'Single']
                ]}
                onChange={stereo}
              />
              {f.projection === 'fisheye' && (
                <>
                  <span className="menu-label">Lens</span>
                  <Segmented<string>
                    value={String(f.lensFov)}
                    options={[
                      ['180', '180°'],
                      ['190', '190°'],
                      ['200', '200°'],
                      ['220', '220°']
                    ]}
                    onChange={(v) => vr.setVrFormat({ ...f, lensFov: Number(v) })}
                  />
                </>
              )}
              <span className="menu-label">Field of view</span>
              <div className="setting-row compact">
                <Slider label="Field of view" value={state.view.fov} min={FOV_MIN} max={FOV_MAX} onChange={(v) => vr.setVrView({ fov: v })} />
                <span className="axis-value">{Math.round(state.view.fov)}°</span>
              </div>
              <div className="field-row">
                <button className="button" onClick={() => vr.resetVrView()}>
                  <Icon name="recenter" size={16} />
                  Reset view
                </button>
              </div>
            </>
          )}
          <p className="hint">
            {state.overridden ? (
              <>
                Set by you for this video. Automatic would show it as {describe(state.detected)}.{' '}
                <button className="link" onClick={() => vr.setVrFormat(undefined)}>
                  Use automatic
                </button>
              </>
            ) : (
              <>Automatic: {describe(state.detected)}, from the file name and picture size.</>
            )}
            {f && ' Drag the video to look around, scroll to zoom, R to reset. Remembered for this video.'}
          </p>
        </Popover>
      )}
    </div>
  )
}

/** Drag to look around and scroll to zoom on the video area. Returns props for the element
 *  and whether the last press was a drag (so it doesn't also toggle play). */
export function useVrLook(state: VrState | null): {
  handlers: React.HTMLAttributes<HTMLDivElement>
  wasDrag: () => boolean
} {
  const view = useRef<VrView | null>(null)
  const drag = useRef<{ x: number; y: number; start: VrView; moved: boolean } | null>(null)
  const dragged = useRef(false)
  const pending = useRef<Partial<VrView> | null>(null)
  const frame = useRef(0)
  if (state?.active && !drag.current) view.current = state.view
  const active = !!state?.active

  // One update per frame at most, however fast the mouse moves.
  const send = (v: Partial<VrView>): void => {
    pending.current = { ...pending.current, ...v }
    view.current = { ...view.current!, ...v }
    if (frame.current) return
    frame.current = requestAnimationFrame(() => {
      frame.current = 0
      if (pending.current) vr.setVrView(pending.current)
      pending.current = null
    })
  }

  const handlers: React.HTMLAttributes<HTMLDivElement> = active
    ? {
        onPointerDown: (e) => {
          if (e.button !== 0 || (e.target as HTMLElement).closest('button, .toast, .preset-dock')) return
          drag.current = { x: e.clientX, y: e.clientY, start: view.current!, moved: false }
          dragged.current = false
          e.currentTarget.setPointerCapture(e.pointerId)
        },
        onPointerMove: (e) => {
          const d = drag.current
          if (!d) return
          const dx = e.clientX - d.x
          const dy = e.clientY - d.y
          if (!d.moved && Math.hypot(dx, dy) < 4) return
          d.moved = true
          dragged.current = true
          e.currentTarget.classList.add('looking')
          const r = e.currentTarget.getBoundingClientRect()
          // Grab and pull: the point under the cursor stays under the cursor.
          const hfov = d.start.fov
          const vfov = hfov * (r.height / r.width)
          send({ yaw: d.start.yaw - (dx / r.width) * hfov, pitch: d.start.pitch + (dy / r.height) * vfov })
        },
        onPointerUp: (e) => {
          drag.current = null
          e.currentTarget.classList.remove('looking')
        },
        onPointerCancel: (e) => {
          drag.current = null
          e.currentTarget.classList.remove('looking')
        },
        onWheel: (e) => {
          const fov = Math.min(FOV_MAX, Math.max(FOV_MIN, (view.current?.fov ?? 100) * Math.exp(e.deltaY * 0.0015)))
          send({ fov })
        }
      }
    : {}
  return { handlers, wasDrag: () => dragged.current }
}
