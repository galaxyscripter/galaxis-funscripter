import { useEffect, useRef, useState } from 'react'
import { AXES, type AxisName, type PlayerState, type TuningState } from '../../shared/api'
import { at, FRONT, LOWEST, place, seen, SHAFT, shaftLine, SLEEVE, sleeveWidth, STROKE, tick, type V3 } from '../../shared/sr6'
import { Icon } from './Icon'

const KEY = 'galaxy.visualizer'
const CHANGED = 'galaxy:visualizer'
const read = (): boolean => localStorage.getItem(KEY) === '1'

/** Shown or not, the same in Play and Studio. */
export function useVisualizer(): [boolean, () => void] {
  const [on, setOn] = useState(read)
  useEffect(() => {
    const f = (): void => setOn(read())
    window.addEventListener(CHANGED, f)
    return () => window.removeEventListener(CHANGED, f)
  }, [])
  return [
    on,
    () => {
      localStorage.setItem(KEY, read() ? '0' : '1')
      window.dispatchEvent(new Event(CHANGED))
    }
  ]
}

export function VisualizerButton() {
  const [on, toggle] = useVisualizer()
  return (
    <button className={`control small${on ? ' on' : ''}`} aria-pressed={on} title={on ? 'Hide the visualizer' : 'Show the visualizer'} onClick={toggle}>
      <Icon name="visualizer" size={20} label="Visualizer" />
    </button>
  )
}

type Pose = Record<AxisName, number>
const REST: Pose = { stroke: 50, surge: 50, sway: 50, twist: 50, roll: 50, pitch: 50, vibe: 0, suction: 0 }
/** At 100 %. */
const W = 220
const H = 360
const [LEAST, MOST] = [0.4, 2.5]

interface Look {
  /** Its middle, as a share of the player. */
  x: number
  y: number
  /** Size. */
  k: number
  /** Turned: around, and up and down. */
  a: number
  b: number
  solid: boolean
}
const USUAL: Look = { x: 0.16, y: 0.5, k: 1, ...FRONT, solid: false }
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v))

/** Size, place and how it is turned, kept for Play and Studio each. */
function useLook(place: string): [Look, (c: Partial<Look>) => void] {
  const key = `galaxy.visualizer.${place}`
  const [look, setLook] = useState<Look>(() => {
    try {
      return { ...USUAL, ...(JSON.parse(localStorage.getItem(key) ?? '{}') as Partial<Look>) }
    } catch {
      return USUAL
    }
  })
  return [
    look,
    (c) =>
      setLook((l) => {
        const n = { ...l, ...c }
        n.k = clamp(n.k, LEAST, MOST)
        n.b = clamp(n.b, -1.5, 1.5)
        localStorage.setItem(key, JSON.stringify(n))
        return n
      })
  ]
}

/** The sleeve over the shaft, moving as an SR6 would: the script itself, straight from point to point. No presets, no
 *  smoothing, no limits of the device, so it shows exactly what was made. Paused it stays at the playhead.
 *  Drag it to turn it, its handle to move it, a corner or scroll to resize it. `passive`: clicks go through it. */
export function Visualizer({ place: where, passive, player, tuning }: { place: string; passive: boolean; player: PlayerState; tuning: TuningState | null }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const box = useRef<HTMLDivElement>(null)
  const [look, set] = useLook(where)
  const [, hide] = useVisualizer()
  const live = useRef({ player, tuning, look, clock: { time: 0, at: 0 } })
  if (live.current.player.time !== player.time || live.current.player.paused !== player.paused) live.current.clock = { time: player.time, at: performance.now() }
  Object.assign(live.current, { player, tuning, look })
  const raw = useRef<Map<AxisName, number[]>>(new Map())
  useEffect(() => {
    let on = true
    const get = (): void => void window.galaxy.device.raw().then((r) => on && (raw.current = new Map(r.map((x) => [x.axis, x.points]))))
    get()
    // Scripts come a moment after their video.
    const off = window.galaxy.player.onScripts(get)
    return () => {
      on = false
      off()
    }
  }, [tuning?.revision, player.path])
  useEffect(() => {
    let raf = 0
    let last = performance.now()
    let shown = 0
    let drawn = ''
    const draw = (): void => {
      raf = requestAnimationFrame(draw)
      const { player: p, tuning: t, look: l, clock } = live.current
      const c = canvas.current
      if (!c) return
      const time = clock.time + (p.paused ? 0 : Math.min(0.25, (performance.now() - clock.at) / 1000) * (p.speed ?? 1))
      const now = performance.now()
      shown = tick(shown, now - last, time * 1000, p.paused ? 0 : (p.speed ?? 1))
      last = now
      const ms = shown - (t?.effectiveDelayMs ?? 0)
      const pose = { ...REST }
      if (p.loaded) for (const [a, points] of raw.current) pose[a] = at(points, ms)
      // Nothing changed: nothing to draw.
      const key = JSON.stringify([pose, l, window.devicePixelRatio])
      if (key !== drawn) paint(c, pose, l)
      drawn = key
      c.dataset.ms = String(Math.round(ms * 10) / 10)
      c.dataset.pose = AXES.slice(0, 6).map((a) => Math.round(pose[a] * 10) / 10).join()
    }
    raf = requestAnimationFrame(draw)
    return () => cancelAnimationFrame(raf)
  }, [])
  const drag = useRef<{ what: 'turn' | 'move' | 'size'; x: number; y: number; from: Look; w: number; h: number; far: number } | null>(null)
  const down = (what: 'turn' | 'move' | 'size') => (e: React.PointerEvent): void => {
    e.stopPropagation()
    if (e.button !== 0) return
    const room = box.current!.parentElement!.getBoundingClientRect()
    const r = box.current!.getBoundingClientRect()
    const far = Math.hypot(e.clientX - (r.left + r.width / 2), e.clientY - (r.top + r.height / 2))
    drag.current = { what, x: e.clientX, y: e.clientY, from: look, w: room.width, h: room.height, far }
    e.currentTarget.setPointerCapture(e.pointerId)
  }
  const move = (e: React.PointerEvent): void => {
    e.stopPropagation()
    const d = drag.current
    if (!d) return
    const [dx, dy] = [e.clientX - d.x, e.clientY - d.y]
    if (d.what === 'turn') set({ a: d.from.a - dx * 0.01, b: d.from.b + dy * 0.01 })
    // Its middle stays in the player.
    else if (d.what === 'move') set({ x: clamp(d.from.x + dx / d.w, 0, 1), y: clamp(d.from.y + dy / d.h, 0, 1) })
    else {
      const r = box.current!.getBoundingClientRect()
      set({ k: (d.from.k * Math.hypot(e.clientX - (r.left + r.width / 2), e.clientY - (r.top + r.height / 2))) / Math.max(20, d.far) })
    }
  }
  const up = (e: React.PointerEvent): void => {
    e.stopPropagation()
    drag.current = null
  }
  // Not React's: that one can't keep the page (or Studio's picture) from scrolling as well.
  useEffect(() => {
    const el = box.current!
    const wheel = (e: WheelEvent): void => {
      e.preventDefault()
      e.stopPropagation()
      set({ k: clamp(live.current.look.k * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.002)), LEAST, MOST) })
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [])
  const handlers = (what: 'turn' | 'move' | 'size') => ({ onPointerDown: down(what), onPointerMove: move, onPointerUp: up, onPointerCancel: up })
  const stop = (e: React.SyntheticEvent): void => e.stopPropagation()
  return (
    <div
      ref={box}
      className={`visualizer${passive ? ' passive' : ''}`}
      style={{ width: W * look.k, height: H * look.k, left: `${look.x * 100}%`, top: `${look.y * 100}%` }}
      onPointerDown={stop}
      onClick={stop}
      onDoubleClick={stop}
    >
      <canvas ref={canvas} title="Drag to turn it, scroll to resize it, double-click for the front" {...handlers('turn')} onDoubleClick={(e) => (stop(e), set(FRONT))} />
      {[0, 1, 2, 3].map((c) => (
        <i key={c} className={`vis-corner c${c}`} {...handlers('size')} />
      ))}
      <div className="vis-bar" role="toolbar" aria-label="Visualizer" onPointerDown={stop}>
        <button className="vis-grip" title="Drag to move it" {...handlers('move')}>
          <Icon name="move" size={14} label="Move" />
        </button>
        <button title="Smaller" onClick={() => set({ k: look.k / 1.15 })}>
          −
        </button>
        <button title="Its usual size" onClick={() => set({ k: 1 })}>
          {Math.round(look.k * 100)}%
        </button>
        <button title="Larger" onClick={() => set({ k: look.k * 1.15 })}>
          +
        </button>
        <button title="Seen from the front again" onClick={() => set(FRONT)}>
          Front
        </button>
        <button className={look.solid ? 'on' : ''} aria-pressed={look.solid} title="Easier to see over a bright picture" onClick={() => set({ solid: !look.solid })}>
          Solid
        </button>
        <button title="Hide the visualizer" onClick={hide}>
          <Icon name="close" size={13} label="Hide" />
        </button>
      </div>
    </div>
  )
}

type P3 = [number, number, number]
type Ring = P3[]
const TURN = Array.from({ length: 49 }, (_, i) => (i / 48) * 2 * Math.PI)
/** Over a picture it is always the dark version. See design/vis.mjs, which the boards are drawn with. */
const C = { teal: '#2fd6c3', hi: '#b9fff5', glow: '#14b8a6', shaft: '#c9a99a', shaftHi: '#f3ded4', back: '#04100e', twist: '#ffffff', ring: '#a6a6a6', body: '#0f6f66', deep: '#06302c', shine: '#b9fff5' }
const rgba = (h: string, a: number): string => `${h}${Math.round(a * 255).toString(16).padStart(2, '0')}`
const HOLOGRAM: [number, string][] = [[0, rgba(C.teal, 0.5)], [0.22, rgba(C.teal, 0.16)], [0.5, rgba(C.teal, 0.07)], [0.78, rgba(C.teal, 0.16)], [1, rgba(C.teal, 0.5)]]
const SOLID: [number, string][] = [[0, C.deep], [0.3, C.body], [0.42, rgba(C.shine, 0.75)], [0.6, C.body], [1, C.deep]]
const SKIN: [number, string][] = [[0, rgba(C.shaft, 0.75)], [0.4, C.shaftHi], [1, rgba(C.shaft, 0.7)]]
const gap = (a: P3, b: P3): number => Math.hypot(a[0] - b[0], a[1] - b[1])

function paint(c: HTMLCanvasElement, p: Pose, look: Look): void {
  const dpr = window.devicePixelRatio || 1
  const [w, h] = [Math.round(W * look.k * dpr), Math.round(H * look.k * dpr)]
  if (c.width !== w || c.height !== h) {
    c.width = w
    c.height = h
  }
  const g = c.getContext('2d')!
  g.setTransform(dpr * look.k, 0, 0, dpr * look.k, 0, 0)
  g.clearRect(0, 0, W, H)
  g.lineJoin = 'round'
  g.lineCap = 'round'
  // Exactly as an SR6 moves, and as large: so much of a pixel is a millimetre.
  const MM = 0.94
  const { down, up } = SLEEVE
  const solid = look.solid
  const on = (v: V3): P3 => {
    const q = seen([v[0], v[1], v[2] - (up - down) / 2 + 6], look.a, look.b)
    return [W / 2 + q[0] * MM, H / 2 - q[1] * MM, q[2]]
  }
  const spot = (x: number, y: number, z: number): P3 => on(place(p, [x, z, y]))
  const ring = (y: number, r = sleeveWidth(y)): Ring => TURN.map((t) => spot(Math.cos(t) * r, y, Math.sin(t) * r))
  const trace = (loops: P3[][]): void => {
    g.beginPath()
    for (const l of loops) {
      l.forEach((q, i) => (i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])))
      g.closePath()
    }
  }
  /** Filled with a colour, or with a gradient from its left edge to its right one. */
  const fill = (loops: P3[][], paint_: string | [number, string][], alpha = 1): void => {
    if (!loops.some((l) => l.length > 2)) return
    trace(loops)
    if (typeof paint_ === 'string') g.fillStyle = paint_
    else {
      const x = loops.flatMap((l) => l.map((q) => q[0]))
      const s = g.createLinearGradient(Math.min(...x), 0, Math.max(...x), 0)
      for (const [at_, colour] of paint_) s.addColorStop(at_, colour)
      g.fillStyle = s
    }
    g.globalAlpha = alpha
    g.fill()
  }
  const line = (pts: P3[], colour: string, alpha: number, width: number): void => {
    g.beginPath()
    pts.forEach((q, i) => (i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])))
    g.strokeStyle = colour
    g.globalAlpha = alpha
    g.lineWidth = width
    g.stroke()
  }
  // What stays where it is: the base, with a shadow under it.
  const floor = -STROKE / 2 - LOWEST
  const base = (r: number): Ring => TURN.map((t) => on([Math.cos(t) * r, Math.sin(t) * r, floor]))
  const under = on([0, 0, floor])
  const shade = g.createRadialGradient(0, 0, 0, 0, 0, 58)
  shade.addColorStop(0, '#0000008c')
  shade.addColorStop(1, '#00000000')
  g.save()
  g.translate(under[0], under[1])
  g.scale(1, 18 / 58)
  g.fillStyle = shade
  g.globalAlpha = 1
  g.fillRect(-58, -58, 116, 116)
  g.restore()
  line(base(30), C.ring, 0.6, 1)
  line(base(22), C.ring, 0.25, 0.8)
  // The shaft, a cylinder with a round top that leans and bends with the sleeve.
  const mid = shaftLine(p, 72)
  const n = mid.length - 1
  const r3 = mid.map((m, i): V3[] => {
    const [a, b] = [mid[Math.max(0, i - 1)], mid[Math.min(n, i + 1)]]
    const l = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2])
    const d: V3 = [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l]
    // The round top: the last bit narrows like half a ball.
    const left = ((n - i) / n) * SHAFT.long
    const r = left < SHAFT.r ? Math.sqrt(Math.max(0, SHAFT.r ** 2 - (SHAFT.r - left) ** 2)) : SHAFT.r
    const u: V3 = [d[2], 0, -d[0]]
    const v: V3 = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]]
    return TURN.map((t): V3 => [m[0] + (u[0] * Math.cos(t) + v[0] * Math.sin(t)) * r, m[1] + (u[1] * Math.cos(t) + v[1] * Math.sin(t)) * r, m[2] + (u[2] * Math.cos(t) + v[2] * Math.sin(t)) * r])
  })
  const rings = r3.map((q) => q.map(on))
  // How far past the opening a point is, along the sleeve.
  const [e0, e1] = [place(p, [0, 0, -down]), place(p, [0, 0, up])]
  const long = Math.hypot(e1[0] - e0[0], e1[1] - e0[1], e1[2] - e0[2])
  const axis: V3 = [(e1[0] - e0[0]) / long, (e1[1] - e0[1]) / long, (e1[2] - e0[2]) / long]
  const into = (m: V3): number => (m[0] - e0[0]) * axis[0] + (m[1] - e0[1]) * axis[1] + (m[2] - e0[2]) * axis[2]
  // Along every line down the shaft's side: where it goes through the opening (or a plane below it).
  const meet = (off: number): Ring | null => {
    const out = TURN.map((_, a): V3 | null => {
      const z = r3.map((q) => into(q[a]) + off)
      if (z[0] >= 0) return r3[0][a]
      for (let k = 0; k < n; k++) {
        if (z[k] < 0 && z[k + 1] >= 0) {
          const f = z[k] / (z[k] - z[k + 1])
          return r3[k][a].map((q, i) => q + (r3[k + 1][a][i] - q) * f) as V3
        }
      }
      return null
    })
    return out.some((x) => !x) ? null : out.map((x) => on(x!))
  }
  const cut = meet(0)
  const outside = cut ? rings.filter((_, k) => r3[k].every((q) => into(q) < 0)) : into(mid[n]) < 0 ? rings : []
  const inside = cut ? rings.filter((_, k) => r3[k].every((q) => into(q) >= 0)) : into(mid[0]) >= 0 ? rings : []
  const STEPS = 48
  const levels = Array.from({ length: STEPS + 1 }, (_, i) => -down + (i * (up + down)) / STEPS)
  const shell = levels.map((y) => ring(y))
  // Does the opening look at us? Otherwise its front edge lies over the shaft.
  const [o0, o1] = [on(e0), on([e0[0] - axis[0] * 10, e0[1] - axis[1] * 10, e0[2] - axis[2] * 10])]
  const sees = o1[2] > o0[2]
  const [nx, ny] = [-(o1[1] - o0[1]), o1[0] - o0[0]]
  /** A ring's edge towards us or away from us, between the two points where the outline turns round it. */
  const half = (r: Ring, front: boolean): P3[] => {
    const m = r.slice(0, -1)
    const f = m.map((v) => v[0] * nx + v[1] * ny)
    const [a, b] = [f.indexOf(Math.max(...f)), f.indexOf(Math.min(...f))]
    const walk = (x: number, y: number): P3[] => {
      const l = [m[x]]
      for (let k = x; k !== y; ) l.push(m[(k = (k + 1) % m.length)])
      return l
    }
    const [one, two] = [walk(a, b), walk(b, a).reverse()]
    const mean = (l: P3[]): number => l.reduce((s, z) => s + z[2], 0) / l.length
    return mean(one) > mean(two) === front ? one : two
  }
  /** That edge, from the end nearest to `a` on. */
  const from = (e: P3[], a: P3): P3[] => (e.length && gap(e[0], a) > gap(e[e.length - 1], a) ? e.slice().reverse() : e)
  const LEFT: P3 = [-1e4, 0, 0]
  const rim = ring(-down)
  const lip = ring(-down, 25)
  const hole = ring(-down, Math.max(13, SHAFT.r + 1.5))
  const edge = (front: boolean, width: number): void => {
    line(half(rim, front), C.teal, front ? 1 : 0.55, width)
    if (solid && !sees) return
    if (!sees && front) return line(half(hole, true), C.hi, 0.4, 0.9)
    line(half(lip, front), C.hi, front ? 0.8 : 0.35, 1)
    line(half(hole, front), C.hi, front ? 0.95 : 0.4, 1.2)
  }
  /** A piece of the shaft with round ends: `lo` and `hi` are the rings it ends with. */
  const piece = (list: Ring[], lo: Ring | null, hi: Ring | null): P3[] => {
    const [l, r] = outline(list.length > 1 ? list : [lo ?? list[0], hi ?? list[0]])
    return [...l, ...(hi ? from(half(hi, true), l[l.length - 1]) : []), ...r.slice().reverse(), ...(lo ? from(half(lo, true), r[0]) : [])]
  }
  const foot = on([0, 0, floor - 10])[2] > on([0, 0, floor])[2]
  const shaft = (): void => {
    if (!outside.length) return
    const d = piece(outside, rings[0], cut)
    fill([d], C.back, 0.5)
    fill([d], SKIN)
    if (foot) fill([rings[0]], C.shaft, 0.9)
    const [l, r] = outline(outside)
    line(l, C.shaftHi, 0.55, 1)
    line(r, C.shaftHi, 0.55, 1)
    line(from(half(rings[0], true), r[0]), C.shaftHi, 0.45, 1)
    if (!cut) return
    // The sleeve's shadow, round as well, softer further down.
    for (const o of [6, 11, 17]) {
      const q = meet(o)
      if (q) fill([[...from(half(cut, true), LEFT), ...from(half(q, true), LEFT).slice().reverse()]], '#000000', 0.14)
    }
    line(from(half(cut, true), LEFT), C.hi, sees ? 0.35 : 0.8, 1.1)
  }
  const [left, right] = outline(shell)
  /** The whole skin in one piece, round below: no seam where the front edge begins. */
  const skin = [...left.slice(1), ...from(half(shell[STEPS], false), left[left.length - 1]), ...right.slice(1).reverse(), ...from(half(rim, true), right[0])]
  const body = (): void => {
    fill(sees ? [skin] : [[...left, ...right.slice().reverse()], shell[0], shell[STEPS]], C.back, solid ? 0.92 : 0.5)
    if (solid) {
      fill([skin], SOLID)
      fill([shell[STEPS]], C.body)
      return
    }
    edge(false, 1.2)
    // Inside: behind the sleeve's wall, so it takes its colour, and the canal opens round it.
    if (inside.length) {
      const d = piece(inside, cut ?? inside[0], null)
      fill([d], SKIN, 0.5)
      fill([d], C.teal, 0.22)
      outline(inside).forEach((x) => line(x, C.shaftHi, 0.3, 0.8))
      if (cut) line(half(cut, false), C.hi, 0.35, 0.8)
    }
    fill([skin], HOLOGRAM)
    shell.forEach((r, i) => i % 2 === 0 && i && line(r, C.teal, i % 8 ? 0.1 : 0.3, i % 8 ? 0.5 : 0.8))
    const deep = into(mid[n])
    const canal = levels
      .filter((y) => y < up * 0.86)
      .map((y) => {
        const t = y + down
        return ring(y, 13 + 5.5 * (t < deep - 8 ? 1 : t < deep + 14 ? 1 - (t - deep + 8) / 22 : 0))
      })
    outline(canal).forEach((l) => line(l, C.hi, 0.42, 0.9))
    canal.forEach((r, i) => i % 5 === 0 && i && line(r, C.hi, 0.16, 0.6))
  }
  if (!sees) shaft()
  body()
  if (sees) {
    fill([rim], solid ? C.body : C.teal, solid ? 1 : 0.16)
    fill([lip], C.deep, solid ? 1 : 0.5)
    fill([hole], '#000000', 0.6)
    edge(false, 1.2)
    edge(true, 1.4)
    shaft()
  }
  g.shadowColor = C.glow
  g.shadowBlur = 8 * look.k * dpr
  for (const x of [left, right, shell[STEPS]]) line(x, C.teal, 0.95, 1.4)
  if (!sees) edge(true, 1.8)
  g.shadowBlur = 0
  // A bright line down its side shows the twist; behind, it is faint.
  const side = levels.map((y) => spot(0, y, sleeveWidth(y)))
  const near = side[STEPS >> 1][2] > spot(0, levels[STEPS >> 1], 0)[2] - 8
  line(side, C.twist, near ? 0.95 : 0.2, 1.8)
  g.globalAlpha = 1
}

/** Both edges of a row of rings as they are seen: the points furthest to each side of the line through their middles. */
function outline(rings: P3[][]): [P3[], P3[]] {
  const mid = rings.map((r): [number, number] => [r.reduce((s, q) => s + q[0], 0) / r.length, r.reduce((s, q) => s + q[1], 0) / r.length])
  const [a, b]: [P3[], P3[]] = [[], []]
  rings.forEach((r, i) => {
    const [p, q] = [mid[Math.max(0, i - 1)], mid[Math.min(rings.length - 1, i + 1)]]
    const [nx, ny] = [-(q[1] - p[1]), q[0] - p[0]]
    const far = r.map((v) => v[0] * nx + v[1] * ny)
    a.push(r[far.indexOf(Math.max(...far))])
    b.push(r[far.indexOf(Math.min(...far))])
  })
  return [a, b]
}
