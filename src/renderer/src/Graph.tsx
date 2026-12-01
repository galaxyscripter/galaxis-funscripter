import { useEffect, useRef, useState } from 'react'
import { AXES, type AxisName, type PlayerState, type ScriptsInfo, type TuningState } from '../../shared/api'
import { AXIS_LABELS, formatTime } from './useDevice'
import { css, useLook } from './useSettings'

const cmd = window.galaxy.player.command
const dev = window.galaxy.device

export interface Curve {
  /** at (video ms), pos, at, pos, … */
  points: number[]
  colour: string
  width?: number
  dash?: number[]
}

interface GraphProps {
  curves: Curve[]
  /** What's visible, ms. */
  from: number
  to: number
  now: number
  height: number
  lo?: number
  hi?: number
  /** The bottom and top lines can be dragged. */
  onRange?: (lo: number, hi: number) => void
  onSeek: (ms: number) => void
  /** Zoom by a factor (<1 = in). */
  onZoom: (factor: number) => void
  label: string
}

/** The text colour of the theme. */
const ink = (a: number): string => `rgb(${css('--ink')} / ${a})`

/** One axis over time, 0–100, with a grid. */
export function Graph({ curves, from, to, now, height, lo, hi, onRange, onSeek, onZoom, label }: GraphProps) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const drag = useRef<'lo' | 'hi' | 'seek' | null>(null)
  const last = useRef(0)
  const [hover, setHover] = useState<{ x: number; y: number } | null>(null)
  const PAD = { l: 26, r: 4, t: 5, b: 15 }
  useLook()
  const paint = (): void => {
    const c = canvas.current
    if (!c || !c.clientWidth) return
    const dpr = window.devicePixelRatio || 1
    const w = c.clientWidth
    if (c.width !== Math.round(w * dpr) || c.height !== Math.round(height * dpr)) {
      c.width = Math.round(w * dpr)
      c.height = Math.round(height * dpr)
    }
    const g = c.getContext('2d')!
    g.setTransform(dpr, 0, 0, dpr, 0, 0)
    g.clearRect(0, 0, w, height)
    const iw = w - PAD.l - PAD.r
    const ih = height - PAD.t - PAD.b
    const x = (ms: number): number => PAD.l + ((ms - from) / (to - from)) * iw
    const y = (p: number): number => PAD.t + ih - (p / 100) * ih
    // Grid.
    g.font = '10px Avenir Next, Nunito Sans, system-ui'
    g.textBaseline = 'middle'
    for (const p of [0, 25, 50, 75, 100]) {
      g.fillStyle = ink(p % 50 ? 0.06 : 0.13)
      g.fillRect(PAD.l, Math.round(y(p)), iw, 1)
      if (p % 50 === 0 || ih > 110) {
        g.fillStyle = ink(0.55)
        g.textAlign = 'right'
        g.fillText(String(p), PAD.l - 5, y(p))
      }
    }
    const span = (to - from) / 1000
    const step = [0.5, 1, 2, 5, 10, 20, 30, 60, 120, 300, 600].find((s) => (s / span) * iw > 52) ?? 1200
    g.textAlign = 'center'
    for (let t = Math.ceil(from / 1000 / step) * step; t <= to / 1000; t += step) {
      const px = Math.round(x(t * 1000))
      g.fillStyle = ink(0.06)
      g.fillRect(px, PAD.t, 1, ih)
      if (px < PAD.l + 14 || px > w - 14) continue
      g.fillStyle = ink(0.5)
      g.fillText(step < 1 ? `${formatTime(t)}${t % 1 ? '.5' : ''}` : formatTime(t), px, height - 6)
    }
    g.save()
    g.beginPath()
    g.rect(PAD.l, 0, iw, height - PAD.b + 2)
    g.clip()
    if (lo !== undefined && hi !== undefined) {
      g.fillStyle = ink(0.05)
      g.fillRect(PAD.l, PAD.t, iw, y(hi) - PAD.t)
      g.fillRect(PAD.l, y(lo), iw, PAD.t + ih - y(lo))
      g.fillStyle = css('--edge')
      for (const v of [lo, hi]) g.fillRect(PAD.l, Math.round(y(v)) - 0.5, iw, onRange ? 1.5 : 1)
    }
    for (const c of curves) {
      const pts = c.points
      if (pts.length < 4) continue
      let a = 0
      let b = pts.length / 2 - 1
      while (a < b) {
        const m = (a + b) >> 1
        if (pts[m * 2] < from) a = m + 1
        else b = m
      }
      g.beginPath()
      let pen = false
      for (let k = Math.max(0, a - 1); k < pts.length / 2; k++) {
        const px = x(pts[k * 2])
        if (pen) g.lineTo(px, y(pts[k * 2 + 1]))
        else g.moveTo(px, y(pts[k * 2 + 1]))
        pen = true
        if (px > w) break
      }
      g.setLineDash(c.dash ?? [])
      g.strokeStyle = c.colour
      g.lineWidth = c.width ?? 1.5
      g.lineJoin = 'round'
      g.stroke()
    }
    g.setLineDash([])
    g.fillStyle = css('--accent')
    if (now >= from && now <= to) g.fillRect(x(now) - 0.75, PAD.t, 1.5, ih)
    g.restore()
  }
  useEffect(paint)
  useEffect(() => {
    const o = new ResizeObserver(() => paintRef.current())
    o.observe(canvas.current!)
    return () => o.disconnect()
  }, [])
  const paintRef = useRef(paint)
  paintRef.current = paint

  const at = (e: React.PointerEvent): { ms: number; pos: number; py: number } => {
    const r = canvas.current!.getBoundingClientRect()
    const ih = height - PAD.t - PAD.b
    const py = e.clientY - r.top
    return {
      ms: from + Math.min(1, Math.max(0, (e.clientX - r.left - PAD.l) / (r.width - PAD.l - PAD.r))) * (to - from),
      pos: Math.round(Math.min(100, Math.max(0, 100 - ((py - PAD.t) / ih) * 100))),
      py
    }
  }
  const near = (py: number): 'lo' | 'hi' | null => {
    if (!onRange || lo === undefined || hi === undefined) return null
    const y = (p: number): number => PAD.t + (height - PAD.t - PAD.b) * (1 - p / 100)
    const [a, b] = [Math.abs(py - y(lo)), Math.abs(py - y(hi))]
    if (Math.min(a, b) > 6) return null
    return a < b || (a === b && py > y(lo)) ? 'lo' : 'hi'
  }
  // Wheel zooms, and the panel behind must not scroll along: React's own wheel listener is passive.
  const zoom = useRef(onZoom)
  zoom.current = onZoom
  useEffect(() => {
    const c = canvas.current!
    const wheel = (e: WheelEvent): void => {
      // Plain scrolling still scrolls the panel; pinch or ⌘/Ctrl zooms.
      if (!e.ctrlKey && !e.metaKey) return
      e.preventDefault()
      zoom.current(Math.exp(e.deltaY * 0.008))
    }
    c.addEventListener('wheel', wheel, { passive: false })
    return () => c.removeEventListener('wheel', wheel)
  }, [])
  return (
    <div className="graph" style={{ height }}>
      <canvas
        ref={canvas}
        aria-label={label}
        role="img"
        style={{ width: '100%', height, cursor: hover && near(hover.y) ? 'ns-resize' : 'pointer' }}
        onPointerDown={(e) => {
          const p = at(e)
          drag.current = near(p.py) ?? 'seek'
          e.currentTarget.setPointerCapture(e.pointerId)
          if (drag.current === 'seek') onSeek(p.ms)
        }}
        onPointerMove={(e) => {
          const p = at(e)
          setHover({ x: e.clientX, y: p.py })
          if (drag.current === 'lo') onRange!(Math.min(p.pos, hi!), hi!)
          else if (drag.current === 'hi') onRange!(lo!, Math.max(p.pos, lo!))
          else if (drag.current === 'seek' && performance.now() - last.current > 80) {
            last.current = performance.now()
            onSeek(p.ms)
          }
        }}
        onPointerUp={() => (drag.current = null)}
        onPointerCancel={() => (drag.current = null)}
        onPointerLeave={() => setHover(null)}
      />
      <span className="graph-zoom">
        <button title="Zoom out" onClick={() => onZoom(1.6)}>
          −
        </button>
        <button title="Zoom in (pinch works too)" onClick={() => onZoom(1 / 1.6)}>
          +
        </button>
      </span>
    </div>
  )
}

/** What a graph shows: follows the playhead, zooms around it. */
export function useGraphView(player: PlayerState, start = 12): { from: number; to: number; zoom: (f: number) => void; span: number } {
  const [span, setSpan] = useState(start)
  const total = Math.max(span, player.duration || span)
  const anchor = useRef<number | null>(null)
  // While paused, jumping inside the view must not make it run away under the pointer.
  let from = anchor.current ?? 0
  const t = player.time
  if (player.paused ? t < from || t > from + span : true) from = t - span * 0.35
  from = Math.min(total - span, Math.max(0, from))
  anchor.current = from
  return { from: from * 1000, to: (from + span) * 1000, span, zoom: (f) => {
      anchor.current = null
      setSpan((s) => Math.min(180, Math.max(2, s * f)))
    } }
}

export const seekMs = (ms: number): void => cmd({ kind: 'seek', seconds: Math.max(0, ms / 1000) })

let lastAxis: AxisName = 'stroke'
/** Shows `axis` in the tuning graph: called by the sliders that change it. */
export const showAxis = (axis: AxisName): void => {
  lastAxis = axis
  window.dispatchEvent(new Event('galaxy:graph-axis'))
}

interface Trace {
  written: number[]
  asked: number[]
  sent: number[]
}

/** What the current settings do to an axis: the script as written, what is asked of the device,
 *  and what it really does. After a change the curve from before stays for a moment. */
export function TuningGraph({ tuning, player, scripts }: { tuning: TuningState; player: PlayerState; scripts: ScriptsInfo | null }) {
  const axes = AXES.filter((a) => scripts?.scripts.some((s) => s.axis === a))
  const [, refresh] = useState(0)
  useEffect(() => {
    const on = (): void => refresh((n) => n + 1)
    window.addEventListener('galaxy:graph-axis', on)
    return () => window.removeEventListener('galaxy:graph-axis', on)
  }, [])
  const axis = axes.includes(lastAxis) ? lastAxis : axes[0]
  const v = useGraphView(player)
  const [trace, setTrace] = useState<(Trace & { key: string }) | null>(null)
  const [ghost, setGhost] = useState<number[] | null>(null)
  // A little wider than what's visible, in steps, so playing doesn't ask all the time.
  const step = v.span * 500
  const a = Math.floor(v.from / step) * step - step
  const b = a + v.span * 1000 + 3 * step
  const place = `${axis} ${a} ${b}`
  const shown = useRef<(Trace & { key: string }) | null>(null)
  shown.current = trace
  const delay = tuning.effectiveDelayMs
  useEffect(() => {
    if (!axis) return setTrace(null)
    let live = true
    const t = setTimeout(() => {
      const n = 600
      void dev.compare(axis, a - delay, b - delay, n).then((d) => {
        if (!live) return
        if (!d || !d.sent.length) return setTrace(null)
        const flat = (s: number[]): number[] => s.flatMap((p, i) => [a + ((b - a) * i) / (s.length - 1), p])
        const next = { written: flat(d.written), asked: flat(d.asked), sent: flat(d.sent), key: place }
        const old = shown.current
        // The same stretch, only tuned differently: keep the old curve to compare with.
        if (old && old.key === place && old.sent.some((p, i) => i % 2 && Math.abs(p - next.sent[i]) > 0.7)) setGhost((g) => g ?? old.sent)
        else if (old?.key !== place) setGhost(null)
        setTrace(next)
      })
    }, 40)
    return () => {
      live = false
      clearTimeout(t)
    }
  }, [place, tuning.revision, delay])
  useEffect(() => {
    if (!ghost) return
    const t = setTimeout(() => setGhost(null), 6000)
    return () => clearTimeout(t)
  }, [ghost, tuning.revision])
  const r = axis ? tuning.ranges[AXES.indexOf(axis)] : undefined
  return (
    <div className="tuning-graph" style={{ ['--ax' as string]: axis ? `var(--ax-${axis})` : undefined }}>
      {axis ? (
        <>
          <div className="graph-axes" role="radiogroup" aria-label="Axis in the graph">
            {axes.map((x) => (
              <button key={x} role="radio" aria-checked={x === axis} className={x === axis ? 'on' : ''} onClick={() => showAxis(x)}>
                {AXIS_LABELS[x]}
              </button>
            ))}
          </div>
          <Graph
            label={`${AXIS_LABELS[axis]}: script and result`}
            from={v.from}
            to={v.to}
            now={player.time * 1000}
            height={150}
            lo={r?.min}
            hi={r?.max}
            onSeek={seekMs}
            onZoom={v.zoom}
            curves={
              trace
                ? [
                    { points: trace.written, colour: ink(0.28), width: 1.2 },
                    ...(ghost ? [{ points: ghost, colour: css('--text-quiet'), width: 1.2, dash: [4, 3] }] : []),
                    { points: trace.asked, colour: ink(0.5), width: 1, dash: [2, 3] },
                    { points: trace.sent, colour: css(`--ax-${axis}`), width: 2 }
                  ]
                : []
            }
          />
          <span className="graph-legend">
            <i className="written" /> script <i className="asked" /> asked <i className="sent" /> SR6
            {ghost && (
              <>
                <i className="ghost" /> before
              </>
            )}
          </span>
        </>
      ) : (
        <span className="set-hint">Open a video with a script to see what changes here do to it.</span>
      )}
    </div>
  )
}
