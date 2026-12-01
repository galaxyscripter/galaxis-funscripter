import { useEffect, useRef } from 'react'
import { AXES, type AxisName, type DeviceStatus, type PlayerState, type ScriptsInfo, type TuningState } from '../../shared/api'
import { Icon } from './Icon'
import { AXIS_LABELS } from './useDevice'
import { css } from './useSettings'

const ink = (a: number): string => `rgb(${css('--ink')} / ${a})`

/** Seconds shown before and after the playhead. */
const PAST = 3
const FUTURE = 7
/** Fetched a little wider than shown, so scrolling doesn't wait on the engine. */
const MARGIN = 4
const POINTS_PER_SECOND = 60

interface Props {
  player: PlayerState
  device: DeviceStatus | null
  scripts: ScriptsInfo | null
  tuning: TuningState | null
}

interface Cache {
  /** Video time range (s) the samples cover. */
  from: number
  to: number
  lanes: Map<AxisName, number[]>
  fetchedAt: number
}

/**
 * One lane per scripted axis, scrolling with the video. Each lane draws what the engine
 * asks of that axis (shaping, intensity, preset range, delay: the same pipeline the
 * device gets), with the preset's range shaded and the device's real position as a dot.
 */
export function ScriptView({ player, device, scripts, tuning }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const values = useRef<Map<AxisName, HTMLSpanElement>>(new Map())
  const axes = AXES.filter((a) => scripts?.scripts.some((s) => s.axis === a))

  // Everything the draw loop needs, refreshed every render without restarting the loop.
  const live = useRef({ player, device, tuning, axes, clock: { time: 0, at: 0 } })
  live.current.player = player
  live.current.device = device
  live.current.tuning = tuning
  live.current.axes = axes
  // Local clock: player state arrives ~20×/s; between updates, time runs on.
  const lastTime = useRef(-1)
  if (player.time !== lastTime.current) {
    lastTime.current = player.time
    live.current.clock = { time: player.time, at: performance.now() }
  }

  const cache = useRef<Cache | null>(null)
  // New shaping, preset or delay: draw from fresh samples.
  useEffect(() => {
    cache.current = null
  }, [tuning, scripts])

  useEffect(() => {
    let raf = 0
    let inFlight = false
    const shown: Partial<Record<AxisName, number>> = {}

    const now = (): number => {
      const { player: p, clock } = live.current
      if (p.paused || !p.loaded || p.seeking) return clock.time
      return Math.min(p.duration || Infinity, clock.time + (performance.now() - clock.at) / 1000)
    }

    const fetch = (t: number): void => {
      if (inFlight) return
      const delay = (live.current.tuning?.effectiveDelayMs ?? 0) / 1000
      const from = t - PAST - MARGIN
      const to = t + FUTURE + MARGIN
      const points = Math.round((to - from) * POINTS_PER_SECOND)
      inFlight = true
      // The device at video time v follows script time v − delay.
      void window.galaxy.device
        .preview((from - delay) * 1000, (to - delay) * 1000, points)
        .then((res) => {
          cache.current = { from, to, lanes: new Map(res.map((r) => [r.axis, r.positions])), fetchedAt: performance.now() }
        })
        .finally(() => (inFlight = false))
    }

    const draw = (): void => {
      raf = requestAnimationFrame(draw)
      const c = canvas.current
      if (!c) return
      const t = now()
      const { axes: lanes, device: dev, tuning: tu } = live.current
      const c0 = cache.current
      // Refetch when the view nears the edge of what's cached, and now and then while
      // playing so humanize (which varies over time) stays exact.
      if (!c0 || t - PAST < c0.from + 0.5 || t + FUTURE > c0.to - 0.5 || performance.now() - c0.fetchedAt > 2000) fetch(t)

      const dpr = window.devicePixelRatio || 1
      const w = c.clientWidth
      const h = c.clientHeight
      if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) {
        c.width = Math.round(w * dpr)
        c.height = Math.round(h * dpr)
      }
      const g = c.getContext('2d')!
      g.setTransform(dpr, 0, 0, dpr, 0, 0)
      g.clearRect(0, 0, w, h)
      if (!lanes.length) return

      const laneH = h / lanes.length
      const xAt = (v: number): number => ((v - (t - PAST)) / (PAST + FUTURE)) * w
      const head = xAt(t)

      lanes.forEach((axis, li) => {
        const top = li * laneH + 3
        const lh = laneH - 6
        const yAt = (pos: number): number => top + lh - (pos / 100) * lh

        // Preset range band.
        const r = tu?.ranges[AXES.indexOf(axis)]
        if (r) {
          g.fillStyle = ink(0.06)
          g.fillRect(0, yAt(r.max), w, yAt(r.min) - yAt(r.max))
        }

        // The curve: brighter ahead of the playhead.
        const samples = c0?.lanes.get(axis)
        let atHead: number | null = null
        if (samples && c0) {
          const step = (c0.to - c0.from) / (samples.length - 1)
          const i0 = Math.max(0, Math.floor((t - PAST - c0.from) / step) - 1)
          const i1 = Math.min(samples.length - 1, Math.ceil((t + FUTURE - c0.from) / step) + 1)
          for (const [past, color] of [
            [true, css('--track')],
            [false, css(`--ax-${axis}`)]
          ] as const) {
            g.save()
            g.beginPath()
            g.rect(past ? 0 : head, 0, past ? head : w - head, h)
            g.clip()
            g.beginPath()
            for (let i = i0; i <= i1; i++) {
              const x = xAt(c0.from + i * step)
              const y = yAt(samples[i])
              if (i === i0) g.moveTo(x, y)
              else g.lineTo(x, y)
            }
            g.strokeStyle = color
            g.lineWidth = 1.5
            g.lineJoin = 'round'
            g.stroke()
            g.restore()
          }
          const fi = (t - c0.from) / step
          const a = Math.floor(fi)
          if (a >= 0 && a + 1 < samples.length) atHead = samples[a] + (samples[a + 1] - samples[a]) * (fi - a)
        }

        // Where the device really is (eased a little so 15 updates a second look smooth).
        const connected = !!dev?.device
        const real = connected ? dev!.positions[AXES.indexOf(axis)] : atHead
        if (real !== null && real !== undefined) {
          const prev = shown[axis]
          const v = prev === undefined || Math.abs(prev - real) > 30 ? real : prev + (real - prev) * 0.35
          shown[axis] = v
          g.beginPath()
          g.arc(head, yAt(v), 4, 0, Math.PI * 2)
          g.fillStyle = connected ? css('--text') : css('--text-quiet')
          g.fill()
          const el = values.current.get(axis)
          if (el) el.textContent = String(Math.round(v))
        }

        if (li > 0) {
          g.fillStyle = ink(0.08)
          g.fillRect(0, li * laneH, w, 1)
        }
      })

      // Playhead.
      g.fillStyle = css('--accent')
      g.fillRect(head - 1, 0, 2, h)
    }
    raf = requestAnimationFrame(draw)
    return () => cancelAnimationFrame(raf)
  }, [])

  const seekTo = (e: React.PointerEvent<HTMLCanvasElement>): void => {
    const r = e.currentTarget.getBoundingClientRect()
    const { clock, player: p } = live.current
    if (!p.loaded) return
    const t = clock.time + ((e.clientX - r.left) / r.width) * (PAST + FUTURE) - PAST
    window.galaxy.player.command({ kind: 'seek', seconds: Math.max(0, Math.min(p.duration, t)) })
  }

  if (!axes.length) {
    return (
      <div className="script-view empty">
        <span className="status-quiet">{player.loaded ? 'No script for this video.' : 'Open a video to see its scripts.'}</span>
      </div>
    )
  }

  return (
    <div className="script-view" style={{ height: Math.min(6, axes.length) * 26 + 10 }}>
      <div className="script-labels">
        {axes.map((a) => (
          <div key={a} className="script-label" title={`${AXIS_LABELS[a]}: device position now, 0–100`}>
            <Icon name={`axis-${a}`} size={14} />
            <span className="script-name">{AXIS_LABELS[a]}</span>
            <span
              className="script-value"
              ref={(el) => {
                if (el) values.current.set(a, el)
                else values.current.delete(a)
              }}
            >
              –
            </span>
          </div>
        ))}
      </div>
      <div className="script-canvas-wrap">
        <canvas ref={canvas} className="script-canvas" onPointerDown={seekTo} title="Click to jump there" />
      </div>
    </div>
  )
}
