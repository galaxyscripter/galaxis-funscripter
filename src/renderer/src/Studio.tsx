import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { BASE_ID, TIP_ID, TRACK_AXES, type PartKind, type PlayerState, type StudioState, type TrackAxis, type TrackBox, type TrackLayout, type TrackPart, type Selection, type TrackSection, type VrState } from '../../shared/api'
import { centre, KIND_LABELS, nameOf, pairs, sectionAt } from '../../shared/parts'
import { isPlain } from '../../shared/shape'
import { before, FACE, moments, dotBits, lineTilt, type Ends, chosen, lanes, lastPoint, lastSeen, snap, targets } from '../../shared/steps'
import { FIT, resized, follow, moved, pictureRect, zoomAt, zoomed, zoomView, type Look as PictureLook, type View } from '../../shared/zoom'
import { Icon } from './Icon'
import type { Quick } from './QuickPass'
import { TrackHud } from './TrackHud'
import { arrowAxis, sceneColour, sceneName, scenes, sameView, stepTo, stops, viewName } from '../../shared/scenes'
import { TimelineTools, ViewMenu } from './StudioTools'
import { VisualizerButton } from './Visualizer'
import { AXIS_LABELS, formatTime } from './useDevice'
import { textOn, viewTint } from '../../shared/look'
import { css, isLight, useLook } from './useSettings'
import { PAIR_ROWS } from '../../shared/pairs'

const api = window.galaxy.studio
const cmd = window.galaxy.player.command
/** Number of the background box while drawing. */
export const BG = -1

export const STUDIO_TABS = ['Sections', 'Track', 'Generate', 'Adjust', 'Save'] as const
export type StudioTab = (typeof STUDIO_TABS)[number]
/** What the header says is being worked on. */
export type Scope = 'section' | 'highlight'

export function useStudio(): StudioState | null {
  const [s, setS] = useState<StudioState | null>(null)
  useEffect(() => {
    void api.state().then((x) => x && setS(x))
    return api.onState(setS)
  }, [])
  return s
}

const EMPTY: TrackLayout = { parts: [], background: null, tracked: false }

/** What's on the video at the playhead, and changing it. */
export interface Draw {
  layout: TrackLayout
  /** The section at the playhead. */
  section: TrackSection | null
  /** Its boxes can be moved now. */
  editable: boolean
  /** While dragging: shown, not kept yet. */
  show: (l: TrackLayout) => void
  /** Keeps what was dragged: pins those parts at this moment (or changes the suggestion). */
  keep: (l: TrackLayout, changed: number[]) => void
  /** Adds parts: at this moment, for the whole section. */
  add: (parts: TrackPart[]) => void
  remove: (ids: number[]) => void
  setBackground: (b: TrackBox | null) => void
  presence: (p: TrackPart, what: 'leaves' | 'comes' | 'throughout') => void
  track: () => void
  active: number | null
  setActive: (id: number | null) => void
  loop: boolean
  setLoop: (v: boolean) => void
  /** A stretch marked on the timeline. Not a section: only what Retrack, Loop and Rest act on. */
  mark: Stretch | null
  setMark: (m: Stretch | null) => void
  tool: 'select' | 'highlight'
  setTool: (t: 'select' | 'highlight') => void
  /** The unsure stretch chosen, with its ends as dragged. */
  doubt: (Stretch & { was: Stretch; why: 'lost' | 'apart' }) | null
  setDoubt: (d: Draw['doubt']) => void
  /** Plays and tracks along from the playhead. */
  startLive: () => void
  pause: () => void
  /** Live tracking was started, and the video waits for it. */
  preparing: boolean
  speed: number
  setSpeed: (v: number) => void
  tab: StudioTab
  setTab: (t: StudioTab) => void
  /** The parts Track acts on: the chosen one, or every one that isn't confirmed. */
  ids: number[]
  /** Ticked kinds; none = the chosen part. Base and tip go together. */
  picked: PartKind[]
  pick: (k: PartKind) => void
  /** Base and tip both, or one again while the other stays. */
  ends: Ends
  setEnds: (e: Ends) => void
  /** The timeline shows the curve from before the adjustments as well. */
  compare: boolean
  /** Every one with the same view is worked on together. */
  all: boolean
  setAll: (v: boolean) => void
  /** The sections that are worked on. */
  group: TrackSection[]
  /** What generating and adjusting act on. */
  ranges: () => Stretch[]
  /** How the picture is zoomed. */
  zoom: PictureLook
  setZoom: (z: PictureLook) => void
  setCompare: (c: boolean) => void
  /** The axis chosen in Adjust. */
  axis: TrackAxis
  setAxis: (a: TrackAxis) => void
  /** What Generate makes: the names of the groups. */
  making: string[]
  setMaking: (l: string[]) => void
  /** Adjust: both axes of a pair change together. */
  linked: boolean
  setLinked: (v: boolean) => void
  scope: Scope
  /** What is being worked on, ms. */
  range: () => Stretch | null
  /** The playhead, ms. */
  now: () => number
  /** The parts being analysed now. */
  analysing: number[]
  analyse: (ids: number[]) => void
  /** What was put away in the element above the timeline. */
  hushed: string[]
  hush: (key: string, off?: boolean) => void
}

export interface Stretch {
  from: number
  to: number
}

const now = (p: PlayerState, at: number): number => p.time + (p.paused ? 0 : Math.min(0.2, (performance.now() - at) / 1000))

const followedAt = (seen: number[], ms: number): boolean => pairs(seen).some(([a, b]) => ms >= a - 60 && ms <= b + 60)

export function useDraw(studio: StudioState | null, player: PlayerState, on: boolean): Draw {
  const [tab, setTab] = useState<StudioTab>('Track')
  const [picked, setPicked] = useState<PartKind[]>([])
  const pick = (k: PartKind): void => setPicked((old) => (old.includes(k) ? old.filter((x) => x !== k) : [...old, k]))
  const [ends, setEnds] = useState<Ends>('both')
  const [zoom, setZoom_] = useState<PictureLook>(FIT)
  const setZoom = (z: PictureLook): void => {
    setZoom_(z)
    cmd({ kind: 'zoom', ...z })
  }
  // Only in Studio, and not into another video.
  useEffect(() => {
    setZoom(FIT)
  }, [on, studio?.video])
  const [compare, setCompare] = useState(true)
  const [all, setAll] = useState(false)
  const [axis, setAxis] = useState<TrackAxis>('stroke')
  const [making, setMaking] = useState<string[]>(['Stroke'])
  const [linked, setLinked] = useState(true)
  const [preparing, setPreparing] = useState(false)
  const [looking, setLooking] = useState<{ ids: number[]; at: number } | null>(null)
  const [hushed, setHushed] = useState<string[]>([])
  const hush = (key: string, off?: boolean): void => setHushed((l) => (off ? l.filter((k) => k !== key) : [...l.filter((k) => k !== key), key]))
  const working = studio?.phase === 'tracking' || studio?.phase === 'cuts'
  useEffect(() => {
    if (!looking || working) return
    // It takes a moment until it begins.
    const t = setTimeout(() => setLooking(null), Math.max(250, looking.at + 700 - performance.now()))
    return () => clearTimeout(t)
  }, [looking, working])
  const [real, setReal] = useState<TrackLayout>(EMPTY)
  const [held, setHeld] = useState<{ l: TrackLayout; t: number } | null>(null)
  const [active, setActive] = useState<number | null>(1)
  const [loop, setLoop] = useState(false)
  const [mark, setMark] = useState<Stretch | null>(null)
  const [tool, setTool_] = useState<'select' | 'highlight'>('select')
  // The highlight is a selection: what there is of it is what is worked on, and the pointer lets go of it.
  const scope: Scope = mark ? 'highlight' : 'section'
  const setTool = (t: 'select' | 'highlight'): void => {
    setTool_(t)
    if (t === 'select') setMark(null)
  }
  const [doubt, setDoubt] = useState<Draw['doubt']>(null)
  const [speed, setSpeed_] = useState(1)
  const setSpeed = (v: number): void => {
    setSpeed_(v)
    cmd({ kind: 'speed', speed: v })
  }
  const section = studio ? sectionAt(studio.sections, player.time * 1000) : null
  const live = useRef({ p: player, at: 0 })
  if (live.current.p.time !== player.time || live.current.p.paused !== player.paused) live.current = { p: player, at: performance.now() }
  // Where everything is, following playback.
  useEffect(() => {
    if (!on) return
    let stop = false
    let t: number
    const step = async (): Promise<void> => {
      const { p, at } = live.current
      const l = await api.layoutAt(now(p, at) * 1000)
      if (stop) return
      setReal((old) => (JSON.stringify(old) === JSON.stringify(l) ? old : l))
      t = window.setTimeout(() => void step(), p.paused ? 80 : 33)
    }
    void step()
    return () => {
      stop = true
      clearTimeout(t)
    }
  }, [on, studio?.video])
  // What was just dragged stays until the engine has it, or the moment has passed.
  useEffect(() => {
    if (held && Math.abs(held.t - player.time) > 0.02) setHeld(null)
  }, [player.time, held])
  useEffect(() => setLoop(false), [studio?.video])
  useEffect(() => {
    if (!on || !loop || mark || !section || player.paused) return
    const s = looped.current
    if (!s) return
    if (player.time * 1000 >= s.endMs - 60 || player.time * 1000 < s.startMs - 500) cmd({ kind: 'seek', seconds: s.startMs / 1000 + 0.02 })
  }, [on, loop, player.time, player.paused])
  /** The section being looped: the one at the playhead when it was turned on or clicked. */
  const looped = useRef<TrackSection | null>(null)
  useEffect(() => {
    if (!loop) looped.current = null
    else if (player.paused || !looped.current) looped.current = section
    else looped.current = studio?.sections.find((s) => s.id === looped.current!.id) ?? section
  }, [loop, section?.id, section?.startMs, section?.endMs, player.paused])

  useEffect(() => {
    lastPick.current = ''
    setActive(null)
    setHushed([])
    setLooking(null)
    setMark(null)
    setDoubt(null)
  }, [studio?.video])
  // Normal speed again outside Studio, and nothing goes on tracking unseen.
  useEffect(() => {
    if (on) return
    cmd({ kind: 'speed', speed: 1 })
    setSpeed_(1)
    api.liveEnd()
  }, [on])
  // Looping the highlight.
  useEffect(() => {
    if (!on || !loop || !mark || player.paused) return
    const t = player.time * 1000
    if (t >= mark.to - 40 || t < mark.from - 400) cmd({ kind: 'seek', seconds: mark.from / 1000 + 0.01 })
  }, [on, loop, mark, player.time, player.paused])
  // Live: the tracker keeps a little ahead of the playhead; if it can't, the video waits for it.
  const waiting = useRef(false)
  const wasLive = useRef(false)
  useEffect(() => {
    const isLive = !!studio?.live
    const t = player.time * 1000
    if (!isLive) {
      if (preparing && performance.now() - liveSince.current > 4000) setPreparing(false)
      if (wasLive.current) {
        waiting.current = false
        setPreparing(false)
        // The section's end: stop there. Not before the video has caught up, if it was waiting.
        if (!player.paused) cmd({ kind: 'pause' })
      }
      wasLive.current = false
      return
    }
    wasLive.current = true
    api.liveTo(t)
    const ahead = studio!.liveAt - t
    const s = studio!.sections.find((x) => x.status === 'tracking')
    const end = !!s && studio!.liveAt >= s.endMs - 200
    if (preparing) {
      // Nothing plays before there is something to show.
      if (ahead > 1000 * Math.max(0.5, speed * 0.6) || end) {
        setPreparing(false)
        cmd({ kind: 'play' })
        liveSince.current = performance.now()
      }
    } else if (!player.paused && ahead < 150 && s && t < s.endMs - 200) {
      waiting.current = true
      cmd({ kind: 'pause' })
    } else if (player.paused && waiting.current && (ahead > 700 || end)) {
      waiting.current = false
      liveSince.current = performance.now()
      cmd({ kind: 'play' })
    } else if (player.paused && !waiting.current && performance.now() - liveSince.current > 900) api.liveEnd()
  }, [studio, player.time, player.paused, preparing])
  const liveSince = useRef(0)

  // What is chosen is part of the history. Not the playhead: a section counts as chosen once it is stopped in.
  const picked_: Selection = { section: section?.id ?? null, part: active, mark }
  const lastPick = useRef<string>('')
  const applied = useRef(0)
  useEffect(() => {
    if (!on || !studio || !section || !player.paused || studio.live || preparing) return
    const key = JSON.stringify(picked_)
    if (key === lastPick.current) return
    const was = lastPick.current ? (JSON.parse(lastPick.current) as Selection) : null
    const t = setTimeout(() => {
      lastPick.current = key
      if (!was) return api.select(picked_, '')
      const part = section.parts.find((p) => p.id === active)
      const label =
        JSON.stringify(was.mark) !== JSON.stringify(mark)
          ? mark
            ? 'Highlighted'
            : 'Deselected the highlight'
          : was.section !== section.id
            ? `Chose ${viewName(studio.sections, section)}`
            : part
              ? `Chose ${part.kind === 'base' || part.kind === 'tip' ? 'base & tip' : KIND_LABELS[part.kind].split(' / ')[0].toLowerCase()}`
              : active === null
                ? 'Deselected the part'
                : 'Chose the background box'
      api.select(picked_, label)
    }, 300)
    return () => clearTimeout(t)
  }, [on, section?.id, active, mark, player.paused, studio?.live, preparing])
  // A step gone back to brings back what was chosen then.
  const chosenN = studio?.chosen?.n ?? 0
  useEffect(() => {
    const c = studio?.chosen
    if (!c || c.n === applied.current) return
    applied.current = c.n
    const s = studio!.sections.find((x) => x.id === c.what.section)
    lastPick.current = JSON.stringify(c.what)
    setActive(c.what.part)
    setMark(c.what.mark)
    setTool_(c.what.mark ? 'highlight' : 'select')
    // Only when it is in another section does the playhead go there.
    const t = player.time * 1000
    if (s && !(t >= s.startMs - 1 && t < s.endMs)) cmd({ kind: 'seek', seconds: s.startMs / 1000 + 0.02 })
  }, [chosenN])
  const layout = held?.l ?? real
  const editable = !!section && section.status !== 'tracking' && player.loaded
  const at = (): number => player.time * 1000
  const hold = (l: TrackLayout): void => {
    setHeld({ l, t: player.time })
    setTimeout(() => setHeld(null), 350)
  }
  const keep = (l: TrackLayout, changed: number[]): void => {
    if (!section) return
    if (changed.includes(BG)) api.setBackground(section.id, l.background)
    const parts = l.parts.filter((p) => changed.includes(p.id))
    if (parts.length) {
      api.pin(at(), parts, null)
      // Nothing is followed again until it is asked for.
    }
    hold(l)
  }
  const add = (parts: TrackPart[]): void => {
    if (!section) return
    api.pin(at(), parts, null)
    hold({ ...layout, parts: [...layout.parts, ...parts] })
  }
  const remove = (ids: number[]): void => {
    if (!section) return
    const rest = layout.parts.filter((p) => !ids.includes(p.id))
    for (const id of ids) api.removePart(section.id, id)
    hold({ ...layout, parts: rest })
  }
  const setBackground = (background: TrackBox | null): void => {
    if (!section) return
    api.setBackground(section.id, background)
    hold({ ...layout, background })
  }
  const presence = (p: TrackPart, what: 'leaves' | 'comes' | 'throughout'): void => {
    if (!section) return
    api.setPresence(section.id, { ...p, gone: false }, at(), what)
  }
  // Whatever is chosen must be in this section: the same kind of part, else the first.
  const kinds = useRef<PartKind | null>(null)
  const mineNow = section?.parts.find((p) => p.id === active)
  if (mineNow) kinds.current = mineNow.kind
  useEffect(() => {
    if (!section || active === BG || section.parts.some((p) => p.id === active)) return
    const next = section.parts.find((p) => p.kind === kinds.current) ?? section.parts.find((p) => p.kind !== 'ignore')
    if (next) setActive(next.id)
  }, [section?.id, section?.parts.map((p) => p.id).join()])
  const ids = section ? chosen(section, picked, active, ends) : []
  const group = !section || !studio ? [] : all && !mark ? sameView(studio.sections, section) : [section]
  const ranges = (): Stretch[] => (mark ? [mark] : group.map((s) => ({ from: s.startMs, to: s.endMs })))
  const range = (): Stretch | null => mark ?? (section && { from: section.startMs, to: section.endMs })
  /** A new part is analysed and placed first. */
  const blocked = (): boolean => ((b) => b.look.length + b.place.length > 0)(before(section!, ids))
  /** Only this step's parts. */
  const track = (): void => {
    if (!section || !ids.length || blocked()) return
    if (scope === 'highlight') {
      if (mark) api.retrack(mark.from, mark.to, ids)
      return
    }
    const want = section.parts.filter((p) => ids.includes(p.id)).map((p) => p.kind)
    for (const s of group) {
      const mine = s.parts.filter((p) => want.includes(p.kind) && p.pins.length).map((p) => p.id)
      const b = before(s, mine)
      if (mine.length && !b.look.length && !b.place.length) api.trackParts(s.id, mine)
    }
  }
  const startLive = (): void => {
    if (!section || blocked() || studio?.live || preparing || !ids.length) return
    setLoop(false)
    // A highlight is tracked from where it starts.
    const start = mark ? Math.max(section.startMs, mark.from) : at()
    if (mark) cmd({ kind: 'seek', seconds: start / 1000 })
    waiting.current = false
    wasLive.current = false
    liveSince.current = performance.now()
    cmd({ kind: 'pause' })
    cmd({ kind: 'speed', speed })
    // A point placed just here: the stretch up to it first, from both sides, so it leads there.
    for (const p of section.parts) {
      if (!ids.includes(p.id)) continue
      const here = p.fresh.find((f) => Math.abs(f - start) < 60)
      const before = p.pins.filter((x) => x < start - 100).pop()
      if (here !== undefined && before !== undefined && followedAt(p.seen, before)) api.retrack(before, here + 1200 / (studio?.fps || 30), [p.id])
    }
    // Where they are now is where it starts from.
    api.live(start, ids)
    setPreparing(true)
  }
  const pause = (): void => {
    waiting.current = false
    setPreparing(false)
    cmd({ kind: 'pause' })
    api.liveEnd()
  }
  return {
    layout,
    section,
    editable,
    show: (l) => setHeld({ l, t: player.time }),
    keep,
    add,
    remove,
    setBackground,
    presence,
    track,
    active,
    setActive,
    loop,
    setLoop,
    mark,
    setMark,
    tool,
    setTool,
    doubt,
    setDoubt,
    startLive,
    pause,
    preparing,
    speed,
    setSpeed,
    tab,
    setTab,
    ids,
    picked,
    pick,
    ends,
    setEnds,
    compare,
    all: group.length > 1,
    setAll,
    group,
    ranges,
    zoom,
    setZoom,
    setCompare,
    axis,
    setAxis,
    making,
    setMaking,
    linked,
    setLinked,
    scope,
    range,
    now: at,
    analysing: looking?.ids ?? [],
    analyse: (l) => {
      if (!section || !l.length) return
      cmd({ kind: 'pause' })
      setLooking({ ids: l, at: performance.now() })
      api.lookThrough(section.id, l)
    },
    hushed,
    hush
  }
}

// ── On the video ────────────────────────────────────────────────────────────

/** The parts over the picture: drag to move, corners to resize, drag elsewhere to draw the chosen one anew. */
export function StudioOverlay({ studio, draw, quick, player, vr }: { studio: StudioState; draw: Draw; quick: Quick; player: PlayerState; vr: VrState | null }) {
  const ref = useRef<HTMLDivElement>(null)
  const [dragging, setDragging] = useState(false)
  const [size, setSize] = useState({ w: 0, h: 0 })
  useLayoutEffect(() => {
    const el = ref.current!
    const o = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }))
    o.observe(el)
    setSize({ w: el.clientWidth, h: el.clientHeight })
    return () => o.disconnect()
  }, [])
  const vrOn = !!vr?.active && vr.path === player.path
  const fit = pictureRect(size.w, size.h, vrOn ? null : player.width && player.height ? player.width / player.height : null)
  const pic = vrOn ? fit : zoomed(fit, draw.zoom)
  // Pinch or ⌘/Ctrl scroll zooms at the pointer, two fingers move the picture. (In VR that looks around.)
  const now_ = useRef({ fit, zoom: draw.zoom, set: draw.setZoom, vrOn })
  now_.current = { fit, zoom: draw.zoom, set: draw.setZoom, vrOn }
  useEffect(() => {
    const el = ref.current!.parentElement!
    const wheel = (e: WheelEvent): void => {
      const n = now_.current
      const b = ref.current?.getBoundingClientRect()
      if (n.vrOn || !b || !player.loaded || (e.target as HTMLElement).closest('.side, .popover')) return
      e.preventDefault()
      e.stopPropagation()
      const next = e.ctrlKey || e.metaKey ? zoomAt(n.fit, n.zoom, Math.exp(-e.deltaY * (e.ctrlKey ? 0.012 : 0.004)), { x: (e.clientX - b.left) / b.width, y: (e.clientY - b.top) / b.height }) : moved(n.fit, n.zoom, -e.deltaX / b.width, -e.deltaY / b.height)
      now_.current.zoom = next
      n.set(next)
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [player.loaded])
  // The middle button moves the picture as well.
  const pan = useRef<{ x: number; y: number } | null>(null)
  const aspect = (pic.w * size.w) / Math.max(1, pic.h * size.h)
  const { layout, section } = draw
  // Nothing to show on rest, or where nobody has put anything while others are being tracked.
  const hidden = !section || section.status === 'rest' || draw.tab === 'Sections'
  // While generating and adjusting the boxes are only looked at.
  const placing = draw.editable && !hidden && draw.tab === 'Track'
  const parts = hidden ? [] : layout.parts.filter((p) => !p.gone)
  const base = parts.find((p) => p.id === BASE_ID)
  const tip = parts.find((p) => p.id === TIP_ID)
  // A confirmed part stays where it is, unless it is the one chosen.
  const stage = (id: number) => section?.parts.find((x) => x.id === id)?.stage
  const mine = (p: TrackPart): boolean => p.id === draw.active || p.kind === 'ignore' || stage(p.id) !== 'confirmed'
  const drag = useRef<{ id: number; dot?: number; line?: number; turn?: boolean; corner: number | null; sx: number; sy: number; start: TrackBox; from: TrackLayout; moved: boolean; last: TrackLayout } | null>(null)

  // Base and tip lie along their line, also while one is dragged.
  const tilt = lineTilt(layout.parts, aspect)
  const tied = (p: TrackPart): boolean => p.kind === 'base' || p.kind === 'tip'

  const at = (e: React.PointerEvent): { x: number; y: number } => {
    const r = ref.current!.getBoundingClientRect()
    return { x: ((e.clientX - r.left) / r.width - pic.x) / pic.w, y: ((e.clientY - r.top) / r.height - pic.y) / pic.h }
  }

  const down = (e: React.PointerEvent): void => {
    if (e.button === 1 && !vrOn) {
      e.preventDefault()
      pan.current = { x: e.clientX, y: e.clientY }
      ref.current!.setPointerCapture(e.pointerId)
      return
    }
    if (!placing || e.button !== 0 || (e.target as HTMLElement).closest('button')) return
    // ⌥ drag looks around in a VR video; leave that to the video area.
    if (vrOn && e.altKey) return
    e.stopPropagation()
    const p = at(e)
    if (quick.on) {
      quick.click(p.x, p.y, e.shiftKey)
      return
    }
    const t = (e.target as HTMLElement).closest<HTMLElement>('[data-part]')
    const corner = (e.target as HTMLElement).dataset['corner']
    const d = e.target as HTMLElement
    const dot = d.dataset['dot']
    const edge = d.dataset['edge']
    const id = t ? Number(t.dataset['part']) : (draw.active ?? 0)
    const box = id === BG ? layout.background : parts.find((x) => x.id === id)
    if (!box) return
    if (id !== BG && !mine(box as TrackPart)) return
    if (t) draw.setActive(id)
    drag.current = { id, dot: dot === undefined ? undefined : Number(dot), line: edge === undefined ? undefined : Number(edge), turn: d.dataset['turn'] !== undefined, corner: t ? (corner === undefined ? null : Number(corner)) : -1, sx: p.x, sy: p.y, start: { ...box }, from: layout, moved: false, last: layout }
    ref.current!.setPointerCapture(e.pointerId)
  }
  const move = (e: React.PointerEvent): void => {
    if (pan.current) {
      draw.setZoom(moved(fit, draw.zoom, (e.clientX - pan.current.x) / size.w, (e.clientY - pan.current.y) / size.h))
      pan.current = { x: e.clientX, y: e.clientY }
      return
    }
    const d = drag.current
    if (!d) return
    const p = at(e)
    if (!d.moved) {
      if (Math.hypot((p.x - d.sx) * size.w, (p.y - d.sy) * size.h) < 4) return
      d.moved = true
      setDragging(true)
      if (!player.paused) cmd({ kind: 'pause' })
    }
    const clamp = (v: number): number => Math.min(1, Math.max(0, v))
    // A box may lie past the edges, with its middle up to half a picture away. Not the background.
    const out = d.id === BG ? 0 : 0.5
    const reach = (v: number): number => Math.min(1 + out, Math.max(-out, v))
    const s = d.start
    let b: TrackBox
    const me = d.from.parts.find((x) => x.id === d.id)
    if (me && (d.turn || d.dot !== undefined || d.line !== undefined)) {
      // In pixels around the middle of the box, turned back.
      const c = centre(me)
      const [dx, dy] = [(p.x - c.x) * aspect, p.y - c.y]
      const rot = me.rot ?? 0
      const next = { ...me }
      if (d.turn) next.rot = Math.abs(Math.atan2(dx, -dy)) < 0.06 ? 0 : Math.atan2(dx, -dy)
      else if (d.line !== undefined) {
        const [u, v] = [(dx * Math.cos(rot) + dy * Math.sin(rot)) / aspect, -dx * Math.sin(rot) + dy * Math.cos(rot)]
        next.outline = (me.outline ?? []).map((q, i) => (i >> 1 === d.line ? (i % 2 ? clamp(v / me.h + 0.5) : clamp(u / me.w + 0.5)) : q))
      } else {
        const [u, v] = [(dx * Math.cos(rot) + dy * Math.sin(rot)) / aspect, -dx * Math.sin(rot) + dy * Math.cos(rot)]
        next.dots = (me.dots ?? []).map((q, i) => (i >> 1 === d.dot ? (i % 2 ? clamp(v / me.h + 0.5) : clamp(u / me.w + 0.5)) : q))
      }
      d.last = { ...d.from, parts: d.from.parts.map((x) => (x.id === d.id ? next : x)) }
      draw.show(d.last)
      return
    }
    if (d.corner === null) {
      b = { w: s.w, h: s.h, x: d.id === BG ? Math.min(1 - s.w, Math.max(0, s.x + p.x - d.sx)) : reach(s.x + s.w / 2 + p.x - d.sx) - s.w / 2, y: d.id === BG ? Math.min(1 - s.h, Math.max(0, s.y + p.y - d.sy)) : reach(s.y + s.h / 2 + p.y - d.sy) - s.h / 2 }
    } else if (d.corner >= 0) {
      // About its middle, along its own sides however it is tilted. ⇧ keeps its shape.
      const rot = me ? (tied(me) && tilt !== null ? tilt : (me.rot ?? 0)) : 0
      b = resized(s, { x: p.x, y: p.y }, rot, aspect, e.shiftKey)
      if (d.id === BG) b = { x: Math.max(0, b.x), y: Math.max(0, b.y), w: Math.min(1 - Math.max(0, b.x), b.w), h: Math.min(1 - Math.max(0, b.y), b.h) }
    } else {
      // Drawing keeps where the drag began.
      const fixed = { x: reach(d.sx), y: reach(d.sy) }
      const q = { x: reach(p.x), y: reach(p.y) }
      b = { x: Math.min(fixed.x, q.x), y: Math.min(fixed.y, q.y), w: Math.max(0.03, Math.abs(q.x - fixed.x)), h: Math.max(0.04, Math.abs(q.y - fixed.y)) }
    }
    d.last = d.id === BG ? { ...d.from, background: b } : { ...d.from, parts: d.from.parts.map((x) => (x.id === d.id ? { ...x, ...b } : x)) }
    draw.show(d.last)
  }
  const up = (): void => {
    pan.current = null
    const d = drag.current
    drag.current = null
    setDragging(false)
    if (d?.moved) draw.keep(d.last, [d.id])
    else if (d && d.dot !== undefined) {
      // A dot of a partly covered part is clicked when it can't be seen, and again when it can.
      const me = layout.parts.find((x) => x.id === d.id)
      if (me?.partly) draw.keep({ ...layout, parts: layout.parts.map((x) => (x.id === d.id ? { ...me, hid: (me.hid ?? 0) ^ (1 << d.dot!) } : x)) }, [d.id])
    }
    // A click never plays or pauses here: the picture is for the boxes. Space does.
  }

  const px = (b: TrackBox): React.CSSProperties => ({
    left: `${(pic.x + b.x * pic.w) * 100}%`,
    top: `${(pic.y + b.y * pic.h) * 100}%`,
    width: `${b.w * pic.w * 100}%`,
    height: `${b.h * pic.h * 100}%`
  })
  const pt = (b: TrackBox): [number, number] => {
    const c = centre(b)
    return [(pic.x + c.x * pic.w) * size.w, (pic.y + c.y * pic.h) * size.h]
  }
  // The other end of the shaft stays easier to see than the rest.
  const now_active = parts.find((p) => p.id === draw.active)
  const near = (p: TrackPart): boolean => !!now_active && tied(now_active) && tied(p)
  const doubt = section?.doubts.find((d) => player.time * 1000 >= d.from && player.time * 1000 <= d.to)
  const onPin = section?.pins.some((ms) => Math.abs(ms - player.time * 1000) < 60)
  return (
    <div
      ref={ref}
      className={`studio-overlay${now_active && draw.tab === 'Track' ? ' one' : ''}${placing ? ' drawing' : hidden || draw.tab === 'Track' ? '' : ' quiet'}${doubt ? ' doubt' : ''}${quick.on ? ' quick' : ''}`}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => ((drag.current = null), setDragging(false))}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {base && tip && (
        <svg className={`studio-line${now_active && !tied(now_active) ? ' far' : ''}`} aria-hidden>
          <line x1={pt(base)[0]} y1={pt(base)[1]} x2={pt(tip)[0]} y2={pt(tip)[1]} />
        </svg>
      )}
      {parts
        .map((p) => (
          <div
            key={p.id}
            className={`studio-box${p.kind === 'ignore' ? ' ignore' : ''}${mine(p) ? '' : ' other'}${p.covered ? ' covered' : ''}${draw.tab === 'Track' && draw.active === p.id ? ' active' : near(p) ? ' near' : ''}${layout.covered?.includes(p.id) ? ' covered' : ''}`}
            data-part={p.id}
            style={{ ...px(p), ...((tied(p) && tilt !== null ? tilt : p.rot) ? { transform: `rotate(${tied(p) && tilt !== null ? tilt : p.rot}rad)` } : {}) } as React.CSSProperties}
          >
            <span className="studio-tag">{nameOf(p, layout.parts)}
              {layout.covered?.includes(p.id) && ' · covered'}
            </span>
            {(p.outline?.length ?? 0) >= 6 && (
              <svg className="box-outline" viewBox="0 0 1 1" preserveAspectRatio="none" aria-hidden>
                <polygon points={pairs(p.outline!).map((q) => q.join(',')).join(' ')} vectorEffect="non-scaling-stroke" />
              </svg>
            )}
            {placing && draw.active === p.id && pairs(p.outline ?? []).map(([u, v], i) => <i key={`o${i}`} className="box-edge" data-edge={i} style={{ left: `${u * 100}%`, top: `${v * 100}%` }} />)}
            {pairs(p.dots ?? []).map(([u, v], i) => (
              <i key={`d${i}`} className={`box-dot${p.partly && ((p.hid ?? 0) >> i) & 1 ? ' off' : ((b) => b !== null && !((b >> i) & 1))(dotBits(layout, p.id)) ? ' hidden' : ''}`} data-dot={i} title={p.face ? FACE[i]?.name : undefined} style={{ left: `${u * 100}%`, top: `${v * 100}%` }} />
            ))}
            {placing && mine(p) && draw.active === p.id && p.kind !== 'ignore' && !(tied(p) && tilt !== null) && <i className="box-turn" data-turn="" title="Drag to tilt" />}
            {placing && mine(p) && [0, 1, 2, 3].map((c) => <i key={c} data-corner={c} className={`corner c${c}`} />)}
          </div>
        ))}
      {!hidden && layout.background && (
        <div className={`studio-box bg${draw.active === BG ? ' active' : ''}`} data-part={BG} style={px(layout.background)}>
          <span className="studio-tag">Background</span>
          {placing && [0, 1, 2, 3].map((c) => <i key={c} data-corner={c} className={`corner c${c}`} />)}
        </div>
      )}
      {!vrOn && player.loaded && (
        <div className="picture-zoom" onPointerDown={(e) => e.stopPropagation()}>
          <button title="Smaller: what is past the edges can be reached" onClick={() => draw.setZoom(zoomAt(fit, draw.zoom, 1 / 1.25, { x: 0.5, y: 0.5 }))}>
            −
          </button>
          <button className="num" title="Fit the picture (pinch or ⌘ scroll zooms, two fingers move it)" onClick={() => draw.setZoom(FIT)}>
            {Math.round(draw.zoom.k * 100)}%
          </button>
          <button title="Larger" onClick={() => draw.setZoom(zoomAt(fit, draw.zoom, 1.25, { x: 0.5, y: 0.5 }))}>
            +
          </button>
        </div>
      )}
      {draw.zoom.k < 0.999 || draw.zoom.x || draw.zoom.y ? <div className="picture-edge" style={px({ x: 0, y: 0, w: 1, h: 1 })} /> : null}
      <TrackHud studio={studio} draw={draw} quick={quick} player={player} room={size} aside={dragging} />
      {!quick.on && section && draw.tab === 'Track' && draw.editable && !hidden && (!parts.length && !section.parts.length || vrOn) && (
        <div className="studio-tip">
          {!section.parts.length && 'Add a part on the right'}
          {vrOn && `${section.parts.length ? 'Hold' : ' · hold'} ⌥ to look around`}
        </div>
      )}
    </div>
  )
}

export const WHY = {
  lost: 'Unsure: a box looks unlike where you placed it, and there is no clear rhythm',
  apart: 'Unsure: followed from both sides, a box ends up in two different places'
}

export const inSpan = (m: Stretch): string => `${formatTime(m.from / 1000)} – ${formatTime(m.to / 1000)} · ${((m.to - m.from) / 1000).toFixed(1)} s`

/** Suggested cuts that aren't markers yet. */
export const freeCuts = (studio: StudioState): number[] => studio.cuts.filter((c) => !studio.sections.some((s) => Math.abs(s.startMs - c) < 400))


// ── The editor's timeline ───────────────────────────────────────────────────

/** The sections strip. */
const SCENES = 22
const STRIP = 52
/** The tools beside it are this high. */
const LOWEST = 7 * 32
/** As in every list of axes: pairs beside each other. */
export const LANE_ORDER: readonly TrackAxis[] = ['stroke', 'roll', 'sway', 'pitch', 'surge', 'twist']
const HEIGHT_KEY = 'galaxy.studioHeight'

/** Sections, points, highlight and axis lanes, with the editor's own controls. */
export function StudioDock({ studio, draw, player }: { studio: StudioState; draw: Draw; player: PlayerState }) {
  const total = Math.max(1, player.duration * 1000)
  const [view, setView] = useState<View>({ from: 0, to: total })
  type Lines = Partial<Record<TrackAxis, number[]>>
  const [curves, setCurves] = useState<{ script: Lines; tracked: Lines; raw: Lines }>({ script: {}, tracked: {}, raw: {} })
  /** The lane shown large. */
  const [big, setBig] = useState<TrackAxis | null>(null)
  const [height, setHeight_] = useState(() => Math.max(LOWEST, Number(localStorage.getItem(HEIGHT_KEY)) || 258))
  const setHeight = (h: number): void => {
    const v = Math.round(Math.min(520, Math.max(LOWEST, h)))
    setHeight_(v)
    localStorage.setItem(HEIGHT_KEY, String(v))
  }
  const parting = draw.tab === 'Track' || draw.tab === 'Sections'
  const LANES = lanes(studio.sections)
  const kind = draw.section?.parts.find((p) => p.id === draw.active)?.kind
  const [magnet, setMagnet] = useState(() => localStorage.getItem('galaxy.snap') !== 'off')
  const adjusting = draw.tab === 'Adjust'
  /** Adjusting shows only the axis or pair it is about. */
  const SHOWN: readonly TrackAxis[] = adjusting ? (PAIR_ROWS.find((p) => p.axes.includes(draw.axis))?.axes.filter((a): a is TrackAxis => (TRACK_AXES as readonly string[]).includes(a)) ?? [draw.axis]) : LANE_ORDER
  const rest = height - STRIP
  const unit = rest / (SHOWN.length + (big && !adjusting ? 5 : 0))
  const laneOf = (a: TrackAxis): number => (a === big && !adjusting ? unit * 6 : unit)
  const canvas = useRef<HTMLCanvasElement>(null)
  const area = useRef<HTMLDivElement>(null)
  const now = player.time * 1000
  useEffect(() => setView({ from: 0, to: total }), [total, player.path])
  useEffect(() => void api.curves().then(setCurves), [studio.curves, studio.video, studio.scripted.join()])
  useEffect(() => setView((v) => follow(v, total, now)), [now, total])
  const pct = (ms: number): number => ((ms - view.from) / (view.to - view.from)) * 100
  const msAt = (clientX: number): number => {
    const r = area.current!.getBoundingClientRect()
    return view.from + Math.min(1, Math.max(0, (clientX - r.left) / r.width)) * (view.to - view.from)
  }

  /** The moment under the pointer, drawn to what is near it. ⌥ lets go. */
  const snapped = (e: { clientX: number; altKey: boolean }, also: number[] = [], not: number[] = []): number => {
    const ms = msAt(e.clientX)
    if (!magnet || e.altKey) return ms
    const w = area.current!.clientWidth
    const all = [...targets(studio, kind, draw.mark), now, ...also].filter((t) => !not.some((n) => Math.abs(n - t) < 1))
    return snap(ms, all, ((view.to - view.from) / w) * 7)
  }

  const reveal = useRef(1)
  /** What was generated last: that is what is drawn in. */
  const made = useRef({ from: 0, to: 0 })
  const paint = useCallback(() => {
    const c = canvas.current
    if (!c || !c.clientWidth) return
    const dpr = window.devicePixelRatio || 1
    const w = c.clientWidth
    c.width = Math.round(w * dpr)
    c.height = Math.round(height * dpr)
    const g = c.getContext('2d')!
    g.setTransform(dpr, 0, 0, dpr, 0, 0)
    const x = (ms: number): number => ((ms - view.from) / (view.to - view.from)) * w
    const [top0, tall] = [SCENES + 2, 20]
    const all = scenes(studio.sections)
    const ink = (a: number): string => `rgb(${css('--ink')} / ${a})`
    const label = (text: string, a: number, b: number, y: number, size: number, on: string): void => {
      const left = Math.max(a, 0) + 7
      const room = Math.min(b, w) - left - 4
      if (room < 12) return
      g.save()
      g.beginPath()
      g.rect(left, 0, room, STRIP)
      g.clip()
      g.fillStyle = on ? textOn(on) : css('--text-quiet')
      g.font = `${size}px Avenir Next, Nunito Sans, system-ui`
      g.textBaseline = 'middle'
      g.fillText(text, left, y)
      g.restore()
    }
    for (const one of all) {
      const [a, b] = [x(one.from), x(one.to)]
      if (b < 0 || a > w) continue
      const c = sceneColour(one, all)
      g.fillStyle = c || css('--control')
      g.beginPath()
      g.roundRect(a + 0.5, 0.5, Math.max(1, b - a - 1), 19, 4)
      g.fill()
      if (one.sections.some((s) => s.id === draw.section?.id)) {
        g.strokeStyle = css('--accent')
        g.lineWidth = 1.5
        g.stroke()
      }
      label(sceneName(one), a, b, 10, 12, c)
    }
    studio.sections.forEach((s) => {
      const [a, b] = [x(s.startMs), x(s.endMs)]
      if (b < 0 || a > w) return
      const own = all.find((o) => o.sections.some((q) => q.id === s.id))
      const c = own ? sceneColour(own, all) : ''
      const tint = c ? viewTint(c, s.camera, isLight()) : ''
      g.fillStyle = tint || css('--control')
      g.beginPath()
      g.roundRect(a + 0.5, top0, Math.max(1, b - a - 1), tall, 3)
      g.fill()
      const left = Math.max(a, 0)
      // Followed so far: a line under it.
      for (const [p, q] of pairs(s.seen)) {
        if (s.status === 'rest') break
        g.fillStyle = s.status === 'tracking' && !studio.live ? css('--accent') : ink(0.55)
        g.globalAlpha = s.stale ? 0.5 : 1
        g.fillRect(Math.max(x(p), a + 1), top0 + tall - 2, Math.max(1, Math.min(x(q), b - 1) - Math.max(x(p), a + 1)), 2)
        g.globalAlpha = 1
      }
      for (const [p, q] of pairs(s.rests)) {
        g.fillStyle = css('--off')
        g.fillRect(x(p), top0 + tall - 2, Math.max(2, x(q) - x(p)), 2)
      }
      if (s.status === 'needs') {
        g.fillStyle = css('--amber-fill')
        g.fillRect(a + 1, top0 + tall - 2, Math.max(1, b - a - 2), 2)
      }
      if (b - left > 22) label(`${viewName(studio.sections, s)}${s.label ? ` ${s.label}` : ''}`, a, b, top0 + tall / 2, 10, tint)
      if (s.id === draw.section?.id) {
        g.strokeStyle = css('--accent')
        g.lineWidth = 1.5
        g.strokeRect(a + 1, top0 + 0.75, Math.max(2, b - a - 2), tall - 1.5)
      }
    })
    g.setLineDash([2, 2])
    g.strokeStyle = ink(0.7)
    g.lineWidth = 1
    for (const c of freeCuts(studio)) {
      g.beginPath()
      g.moveTo(x(c), top0)
      g.lineTo(x(c), top0 + tall)
      g.stroke()
    }
    g.setLineDash([])
    if (parting) {
      const tall_ = (height - STRIP) / Math.max(1, LANES.length)
      LANES.forEach((k, i) => {
        const top = STRIP + i * tall_ + 2
        const h = Math.min(tall_ - 4, 46)
        const on = k === kind
        g.fillStyle = css('--lane')
        g.beginPath()
        g.roundRect(0, top, w, tall_ - 4, 3)
        g.fill()
        const c = css(on ? '--accent' : '--track')
        for (const s of studio.sections) {
          for (const p of s.parts.filter((q) => q.kind === k)) {
            const mid = top + (tall_ - 4) / 2
            for (const [from, to] of pairs(p.seen)) {
              const [a, b] = [x(from), x(to)]
              if (b < 0 || a > w) continue
              g.globalAlpha = on && p.stage !== 'confirmed' ? 0.8 : 1
              g.fillStyle = p.stage === 'check' ? css('--amber-fill') : c
              g.beginPath()
              g.roundRect(a + 0.5, mid - h * 0.22, Math.max(2, b - a - 1), h * 0.44, 3)
              g.fill()
              g.globalAlpha = 1
              if (p.stage === 'confirmed' && b - a > 16) {
                g.strokeStyle = on ? css('--on-accent') : css('--text')
                g.lineWidth = 1.6
                g.beginPath()
                g.moveTo(b - 14, mid)
                g.lineTo(b - 12, mid + 2.5)
                g.lineTo(b - 7.5, mid - 3)
                g.stroke()
              }
            }
            for (const ms of p.pins) {
              const px = x(ms)
              if (px < -4 || px > w + 4) continue
              // Amber: placed since it was last followed.
              g.fillStyle = p.fresh.some((f) => Math.abs(f - ms) < 5) ? css('--amber-fill') : '#fff'
              g.strokeStyle = 'rgb(0 0 0 / 0.45)'
              g.lineWidth = 1
              g.beginPath()
              g.moveTo(px, mid - 4.5)
              g.lineTo(px + 4, mid)
              g.lineTo(px, mid + 4.5)
              g.lineTo(px - 4, mid)
              g.closePath()
              g.fill()
              g.stroke()
            }
          }
        }
      })
      return
    }
    const drawn = reveal.current
    SHOWN.forEach((axis, i) => {
      const top = STRIP + SHOWN.slice(0, i).reduce((n, a) => n + laneOf(a), 0) + 1.5
      const h = laneOf(axis) - 4
      g.fillStyle = `color-mix(in srgb, ${css(`--ax-${axis}`)} ${css('--tint')}, ${css('--lane')})`
      g.beginPath()
      g.roundRect(0, top, w, h + 1, 3)
      g.fill()
      if (h > 60) {
        for (const p of [25, 50, 75]) {
          g.fillStyle = ink(p === 50 ? 0.14 : 0.07)
          g.fillRect(0, top + h - (p / 100) * h, w, 1)
        }
      }
      const line = (pts: number[], colour: string, coming = false): void => {
        if (pts.length < 4) return
        let lo = 0
        let hi = pts.length / 2 - 1
        while (lo < hi) {
          const m = (lo + hi) >> 1
          if (pts[m * 2] < view.from) lo = m + 1
          else hi = m
        }
        g.beginPath()
        let pen = false
        for (let k = Math.max(0, lo - 1); k < pts.length / 2; k++) {
          const px = x(pts[k * 2])
          const py = top + h - (pts[k * 2 + 1] / 100) * h + 0.5
          if (pen) g.lineTo(px, py)
          else g.moveTo(px, py)
          pen = true
          if (px > w) break
        }
        g.strokeStyle = colour
        // Newly generated: from left to right, with a soft edge.
        if (coming && drawn < 1) {
          const [a, b] = [Math.max(0, x(made.current.from)), Math.min(w, x(made.current.to))]
          const edge = g.createLinearGradient(a, 0, Math.max(a + 1, b), 0)
          const at = drawn * 1.12
          edge.addColorStop(Math.min(1, Math.max(0, at - 0.12)), colour)
          edge.addColorStop(Math.min(1, at), 'transparent')
          g.strokeStyle = edge
        }
        g.lineWidth = 1.2
        g.lineJoin = 'round'
        g.stroke()
      }
      const t = curves.tracked[axis]
      const own = curves.script[axis]
      const raw = curves.raw[axis]
      const changed = raw && (studio.adjust[axis] ?? []).some((a) => !isPlain(a.shape))
      if (adjusting) {
        if (own) line(own, ink(0.18))
        if (raw && draw.compare && changed && studio.adjustOn) line(raw, css('--text-quiet'))
        if (t) line(t, css(`--ax-${axis}`), true)
        return
      }
      if (h > 60 && changed) line(raw, ink(0.3))
      if (own) line(own, ink(0.5))
      if (t) line(t, css(`--ax-${axis}`), true)
    })
  }, [view, studio.sections, studio.cuts, studio.live, studio.adjust, curves, height, big, draw.section?.id, parting, adjusting, draw.compare, kind, LANES.join(), SHOWN.join(), useLook()])
  useEffect(() => {
    paint()
    const o = new ResizeObserver(paint)
    o.observe(canvas.current!)
    return () => o.disconnect()
  }, [paint])

  // What was just generated is drawn in once the new curves are here.
  const asked = useRef<typeof curves | null>(null)
  const paint_ = useRef(paint)
  paint_.current = paint
  if (studio.generating && !asked.current) {
    asked.current = curves
    const all = draw.ranges()
    made.current = { from: Math.min(...all.map((r) => r.from)), to: Math.max(...all.map((r) => r.to)) }
  }
  useEffect(() => {
    if (!asked.current || studio.generating || asked.current === curves) return
    asked.current = null
    const long = document.documentElement.classList.contains('still') ? 0 : 800
    const t0 = performance.now()
    let raf = 0
    const step = (): void => {
      const x = long ? Math.min(1, (performance.now() - t0) / long) : 1
      // Slow, quick, slow.
      reveal.current = x < 0.5 ? 8 * x ** 4 : 1 - (-2 * x + 2) ** 4 / 2
      paint_.current()
      if (x < 1) raf = requestAnimationFrame(step)
    }
    step()
    return () => {
      cancelAnimationFrame(raf)
      reveal.current = 1
    }
  }, [curves, studio.generating])

  const [scrub, setScrub] = useState(false)
  const start = useRef<number | null>(null)
  const last = useRef(0)
  const seek = (e: React.PointerEvent, force = false): void => {
    if (!force && performance.now() - last.current < 80) return
    last.current = performance.now()
    if (studio.live) api.liveEnd()
    cmd({ kind: 'seek', seconds: snapped(e, [], [now]) / 1000 })
  }
  // Pinch or ⌘/Ctrl scroll zooms, sideways scroll moves along.
  const viewRef = useRef({ total })
  viewRef.current = { total }
  useEffect(() => {
    const el = area.current!
    const wheel = (e: WheelEvent): void => {
      e.preventDefault()
      const all = viewRef.current.total
      const r = el.getBoundingClientRect()
      setView((v) => {
        const s = v.to - v.from
        if (!e.ctrlKey && !e.metaKey && Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
          const from = Math.min(all - s, Math.max(0, v.from + (e.deltaX / r.width) * s))
          return { from, to: from + s }
        }
        return zoomView(v, all, v.from + ((e.clientX - r.left) / r.width) * s, Math.exp(e.deltaY * (e.ctrlKey ? 0.01 : 0.004)))
      })
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [])

  const all_ = scenes(studio.sections)
  const named = useRef<{ x: number; section: boolean } | null>(null)
  const head = pct(now)
  const playing = player.loaded && !player.paused
  const [naming, setNaming] = useState<{ id: number; x: number; y: number } | null>(null)
  const closeNaming = useCallback(() => setNaming(null), [])
  const [moving, setMoving] = useState<{ id: number; ms: number; moved: boolean } | null>(null)
  const markers = studio.sections
    .slice(1)
    .map((s) => ({ s, t: moving?.id === s.id ? moving.ms : s.startMs }))
    .filter((m) => pct(m.t) >= -0.5 && pct(m.t) <= 100.5)
  const s = draw.section
  const frame = 1000 / (studio.fps || 30)
  const go = (ms: number): void => {
    if (studio.live) draw.pause()
    cmd({ kind: 'seek', seconds: Math.max(0, ms) / 1000 })
  }

  const naming_ = naming && studio.sections.find((x) => x.id === naming.id)
  const axis_ = arrowAxis(draw.tab, draw.axis, studio)
  const list = stops(studio.sections, s, draw.active, parting, curves.tracked[axis_] ?? [], draw.mark)
  const [prev, next] = [stepTo(list, now, -1, frame * 0.6), stepTo(list, now, 1, frame * 0.6)]
  const last_ = parting ? lastSeen(studio.sections, kind) - (kind ? frame : 0) : lastPoint(studio, draw.tab === 'Adjust' ? [draw.axis] : undefined)

  return (
    <div className="controls studio-dock">
      <div
        className="dock-grip"
        role="separator"
        aria-orientation="horizontal"
        aria-label="Timeline height"
        title="Drag to change the timeline’s height"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId)
          start.current = e.clientY + height
        }}
        onPointerMove={(e) => start.current !== null && e.buttons && setHeight(start.current - e.clientY)}
        onPointerUp={() => (start.current = null)}
      >
        <i />
      </div>
      <div className="lanes" style={{ height }}>
        <TimelineTools studio={studio} draw={draw} magnet={magnet} onMagnet={() => setMagnet((v) => (localStorage.setItem('galaxy.snap', v ? 'off' : 'on'), !v))} cuts={freeCuts(studio)} />
        <div className="lane-labels">
          <span style={{ height: SCENES - 2 }}>Sections</span>
          <span style={{ height: STRIP - SCENES + 2, paddingBottom: 4 }}>Views</span>
          {parting
            ? LANES.map((k) => {
                const here = draw.section?.parts.find((p) => p.kind === k)
                return (
                  <button key={k} className={k === kind ? 'on' : ''} style={{ height: rest / Math.max(1, LANES.length) }} disabled={!here} title={here ? KIND_LABELS[k] : 'Not in this section'} onClick={() => here && draw.setActive(here.id)}>
                    {KIND_LABELS[k].split(' / ')[0].replace(/^His s/, 'S').replace(/^His l/, 'L')}
                  </button>
                )
              })
            : SHOWN.map((a) => (
                <button key={a} style={{ height: laneOf(a) }} disabled={adjusting} aria-pressed={big === a} title={big === a ? 'Show small again' : 'Show large'} onClick={() => setBig((b) => (b === a ? null : a))}>
                  {AXIS_LABELS[a]}
                </button>
              ))}
        </div>
        <div
          ref={area}
          className={`lane-area${draw.tool === 'highlight' ? ' marking' : ''}`}
          onDoubleClick={(e) => {
            // On the names: what this section and view are.
            if (e.clientY - e.currentTarget.getBoundingClientRect().top > STRIP) return
            const ms = msAt(e.clientX)
            const on = studio.sections.find((x) => ms >= x.startMs && ms < x.endMs)
            if (on) setNaming({ id: on.id, x: e.clientX - 20, y: e.currentTarget.getBoundingClientRect().top })
          }}
          onPointerDown={(e) => {
            if (e.button !== 0) return
            const r = e.currentTarget.getBoundingClientRect()
            // A suggested marker becomes one when clicked.
            if (e.clientY - r.top < STRIP && draw.tool === 'select') {
              const near = freeCuts(studio).find((c) => Math.abs((pct(c) / 100) * r.width - (e.clientX - r.left)) < 4)
              if (near !== undefined) return api.addMarker(near)
            }
            e.currentTarget.setPointerCapture(e.pointerId)
            if (draw.tool === 'highlight') {
              start.current = snapped(e)
              return
            }
            // A click on a name goes to where it starts; a drag scrubs.
            if (e.clientY - r.top < STRIP && draw.tool === 'select') {
              named.current = { x: e.clientX, section: e.clientY - r.top < SCENES }
              return
            }
            setScrub(true)
            seek(e, true)
          }}
          onPointerMove={(e) => {
            if (named.current && e.buttons && Math.abs(e.clientX - named.current.x) > 3) {
              named.current = null
              setScrub(true)
            }
            if (draw.tool === 'highlight' && start.current !== null) {
              const [a, b] = [start.current, snapped(e)]
              if (Math.abs(b - a) > 200) draw.setMark({ from: Math.min(a, b), to: Math.max(a, b) })
            } else if (scrub) seek(e)
          }}
          onPointerUp={(e) => {
            if (named.current) {
              const on = sectionAt(studio.sections, msAt(e.clientX))
              const to = named.current.section && on ? (all_.find((x) => x.sections.some((q) => q.id === on.id))?.from ?? on.startMs) : on?.startMs
              named.current = null
              if (to !== undefined) go(to + frame / 2)
              return
            }
            // A click with the highlight tool still goes there.
            if (draw.tool === 'highlight' && start.current !== null && Math.abs(msAt(e.clientX) - start.current) < 200) seek(e, true)
            // The boxes shown belong to the playhead: it goes where the highlight is.
            else if (draw.tool === 'highlight' && start.current !== null && draw.mark && (now < draw.mark.from || now >= draw.mark.to)) go(draw.mark.from + frame / 2)
            start.current = null
            if (scrub) seek(e, true)
            setScrub(false)
          }}
        >
          <canvas key={parting ? 'parts' : adjusting ? SHOWN.join() : 'axes'} ref={canvas} style={{ width: '100%', height }} />
          {studio.sections.flatMap((x) =>
            x.doubts.map((d) => {
              const on = draw.doubt && Math.abs(draw.doubt.was.from - d.from) < 5
              const r = on ? draw.doubt! : d
              if (pct(r.to) < 0 || pct(r.from) > 100) return null
              return (
                <Band
                  key={`${x.id} ${d.from}`}
                  kind={`amber${on ? ' on' : ''}`}
                  title="Unsure: click to choose, drag its ends to change what gets retracked"
                  left={pct(r.from)}
                  right={pct(r.to)}
                  handles={!!on}
                  msAt={(e) => snapped(e)}
                  onClick={(ms) => {
                    draw.setDoubt({ from: d.from, to: d.to, was: { from: d.from, to: d.to }, why: d.why })
                    go(ms)
                  }}
                  onEnds={(which, ms) => {
                    const c = draw.doubt!
                    const v = Math.min(x.endMs, Math.max(x.startMs, ms))
                    draw.setDoubt(which === 'from' ? { ...c, from: Math.min(v, c.to - 300) } : { ...c, to: Math.max(v, c.from + 300) })
                  }}
                />
              )
            })
          )}
          {draw.mark && pct(draw.mark.to) >= 0 && pct(draw.mark.from) <= 100 && (
            <Band
              kind="mark"
              title="Highlight: drag its ends"
              left={pct(draw.mark.from)}
              right={pct(draw.mark.to)}
              handles
              msAt={(e) => snapped(e, [], draw.mark ? [draw.mark.from, draw.mark.to] : [])}
              onClick={null}
              onEnds={(which, ms) => {
                const m = draw.mark!
                draw.setMark(which === 'from' ? { ...m, from: Math.min(ms, m.to - 300) } : { ...m, to: Math.max(ms, m.from + 300) })
              }}
            />
          )}
          {markers.map(({ s: x, t }) => (
            <div
              key={x.id}
              className={`marker${moving?.id === x.id ? ' moving' : ''}`}
              style={{ left: `${pct(t)}%`, height: STRIP }}
              title={`${formatTime(t / 1000)}: drag to move, double-click to remove`}
              onPointerDown={(e) => {
                e.stopPropagation()
                e.currentTarget.setPointerCapture(e.pointerId)
                setMoving({ id: x.id, ms: x.startMs, moved: false })
              }}
              onPointerMove={(e) => {
                if (moving?.id !== x.id) return
                const ms = snapped(e, [], [x.startMs])
                if (moving.moved || Math.abs(pct(ms) - pct(x.startMs)) > 0.3) setMoving({ id: x.id, ms, moved: true })
              }}
              onPointerUp={() => {
                if (moving?.moved) api.moveMarker(x.id, moving.ms)
                setMoving(null)
              }}
              onDoubleClick={() => api.removeMarker(x.id)}
            >
              <i />
            </div>
          ))}
          {parting && studio.sections.flatMap((x) => [...new Set(x.parts.filter((q) => q.kind === kind).flatMap((q) => q.pins))].map((p) => <PinMark key={`${x.id} ${p}`} ms={p} left={pct(p)} on={Math.abs(p - now) < frame} msAt={(e) => snapped(e, [], [p])} onGo={(to = p) => go(to)} />))}
          {parting && studio.sections.flatMap((x) => moments(x, draw.ids).map((m) => pct(m.ms) >= 0 && pct(m.ms) <= 100 && <i key={`m${m.ms}`} className={`moment-mark${m.done ? ' done' : ''}`} style={{ left: `${pct(m.ms)}%` }} title="A moment worth placing the parts at" />))}
          {head >= 0 && head <= 100 && <div className="timeline-head" style={{ left: `${head}%` }} />}
        </div>
      </div>
      <ZoomBar view={view} total={total} onView={setView} />
      {naming_ && <ViewMenu studio={studio} s={naming_} at={naming!} onClose={closeNaming} />}
      <div className="control-row editor">
        <div className="transport">
          <button className="control small" title="Start of the section" disabled={!s} onClick={() => s && go(s.startMs + 20)}>
            <Icon name="skip-previous" size={20} label="Start of section" />
          </button>
          <button className="control small" title="Back one frame (←)" onClick={() => go(now - frame)}>
            <Icon name="frame-back" size={20} label="Back one frame" />
          </button>
          <button className="control play" title={playing ? 'Pause' : 'Play'} onClick={() => (studio.live ? draw.pause() : cmd({ kind: 'toggle' }))}>
            <Icon name={playing ? 'pause' : 'play'} size={24} label={playing ? 'Pause' : 'Play'} />
          </button>
          <button className="control small" title="On one frame (→)" onClick={() => go(now + frame)}>
            <Icon name="frame-on" size={20} label="On one frame" />
          </button>
          <button className="control small" title="End of the section" disabled={!s} onClick={() => s && go(s.endMs - frame)}>
            <Icon name="skip-next" size={20} label="End of section" />
          </button>
          <label className="select speed">
            <select value={String(draw.speed)} aria-label="Speed" onChange={(e) => draw.setSpeed(Number(e.target.value))}>
              {[0.1, 0.25, 0.5, 0.75, 1, 1.5, 2, 4].map((v) => (
                <option key={v} value={v}>
                  {v}×
                </option>
              ))}
            </select>
            <Icon name="chevron-down" size={13} />
          </label>
          <span className="control-time">
            {formatTime(player.time)}
            <small>.{String(Math.floor((player.time % 1) * 100)).padStart(2, '0')}</small> / {formatTime(player.duration)}
          </span>
        </div>
        <div className="control-group">
          <button className="button compact jump" title="Go to the start of the highlight" disabled={!draw.mark} onClick={() => draw.mark && go(draw.mark.from)}>
            <Icon name="jump-mark" size={16} /> <span className="wide-only">Highlight</span>
          </button>
          <div className="point-steps" role="group" aria-label="Points">
            <button title={parting ? 'The part’s point before' : 'The generated point before'} disabled={prev === null} onClick={() => prev !== null && go(prev)}>
              <Icon name="chevron-left" size={16} label="Point before" />
            </button>
            <button className="name" title={`${list.length} point${list.length === 1 ? '' : 's'}. Click: the last one tracked or made`} disabled={last_ < 0} onClick={() => go(last_)}>
              {parting ? (kind ? KIND_LABELS[kind].split(' / ')[0] : 'Part') : AXIS_LABELS[axis_]}
            </button>
            <button title={parting ? 'The part’s next point' : 'The next generated point'} disabled={next === null} onClick={() => next !== null && go(next)}>
              <Icon name="chevron-right" size={16} label="Next point" />
            </button>
          </div>
        </div>
        <div className="control-group right">
          <VisualizerButton />
        </div>
      </div>
    </div>
  )
}

/** A stretch on the timeline whose ends drag. */
function Band({ kind, title, left, right, handles, msAt, onClick, onEnds }: { kind: string; title: string; left: number; right: number; handles: boolean; msAt: (e: { clientX: number; altKey: boolean }) => number; onClick: ((ms: number) => void) | null; onEnds: (which: 'from' | 'to', ms: number) => void }) {
  const a = Math.max(-1, left)
  const b = Math.min(101, right)
  const end = (which: 'from' | 'to') => (
    <i
      className={`band-end ${which}`}
      onPointerDown={(e) => {
        e.stopPropagation()
        e.currentTarget.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && onEnds(which, msAt(e))}
    />
  )
  return (
    <div className={`band ${kind}`} style={{ left: `${a}%`, width: `${Math.max(0.2, b - a)}%` }}>
      {onClick && (
        <button
          className="band-strip"
          title={title}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.currentTarget.blur()
            onClick(msAt(e))
          }}
        />
      )}
      {handles && end('from')}
      {handles && end('to')}
    </div>
  )
}

/** A point on the timeline: click goes there, dragging moves it, ⌫ removes it. */
function PinMark({ ms, left, on, msAt, onGo }: { ms: number; left: number; on: boolean; msAt: (e: { clientX: number; altKey: boolean }) => number; onGo: (to?: number) => void }) {
  const [drag, setDrag] = useState<{ x: number; ms: number; moved: boolean } | null>(null)
  if (left < -1 || left > 101) return null
  return (
    <button
      className={`pin-mark${on ? ' on' : ''}${drag?.moved ? ' moving' : ''}`}
      style={drag?.moved ? { left: `calc(${left}% + ${drag.x}px)` } : { left: `${left}%` }}
      title={`Point at ${formatTime(ms / 1000)} · click to go, drag to move, ⌫ to remove`}
      onPointerDown={(e) => {
        e.stopPropagation()
        e.currentTarget.setPointerCapture(e.pointerId)
        setDrag({ x: 0, ms, moved: false })
        origin.x = e.clientX
      }}
      onPointerMove={(e) => {
        if (!drag) return
        const x = e.clientX - origin.x
        if (drag.moved || Math.abs(x) > 3) setDrag({ x, ms: msAt(e), moved: true })
      }}
      onPointerUp={() => {
        if (drag?.moved) {
          api.movePin(ms, drag.ms)
          onGo(drag.ms)
        } else onGo()
        setDrag(null)
      }}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={(e) => {
        if (e.key === 'Backspace' || e.key === 'Delete') {
          e.preventDefault()
          e.stopPropagation()
          api.unpin(ms)
        } else if (e.key === 'Enter') onGo()
      }}
    />
  )
}
const origin = { x: 0 }

/** The visible part of the timeline, with an end to drag on each side. */
function ZoomBar({ view, total, onView }: { view: View; total: number; onView: (v: View) => void }) {
  const bar = useRef<HTMLDivElement>(null)
  const drag = useRef<{ what: 'from' | 'to' | 'all'; x: number; v: View } | null>(null)
  const least = Math.min(1500, total)
  const down = (what: 'from' | 'to' | 'all') => (e: React.PointerEvent) => {
    e.stopPropagation()
    e.currentTarget.setPointerCapture(e.pointerId)
    drag.current = { what, x: e.clientX, v: view }
  }
  const move = (e: React.PointerEvent): void => {
    const d = drag.current
    if (!d || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const by = ((e.clientX - d.x) / bar.current!.clientWidth) * total
    if (d.what === 'from') onView({ from: Math.max(0, Math.min(d.v.to - least, d.v.from + by)), to: d.v.to })
    else if (d.what === 'to') onView({ from: d.v.from, to: Math.min(total, Math.max(d.v.from + least, d.v.to + by)) })
    else {
      const s = d.v.to - d.v.from
      const from = Math.max(0, Math.min(total - s, d.v.from + by))
      onView({ from, to: from + s })
    }
  }
  const l = (view.from / total) * 100
  const w = ((view.to - view.from) / total) * 100
  return (
    <div className="zoom-bar" ref={bar} title="Drag the ends to zoom, the middle to move; double-click to see everything" onDoubleClick={() => onView({ from: 0, to: total })}>
      <div className="zoom-view" style={{ left: `${l}%`, width: `max(26px, ${w}%)` }} onPointerDown={down('all')} onPointerMove={move}>
        <i className="from" role="slider" aria-label="Start of the visible part" aria-valuenow={Math.round(l)} onPointerDown={down('from')} onPointerMove={move} />
        <i className="to" role="slider" aria-label="End of the visible part" aria-valuenow={Math.round(l + w)} onPointerDown={down('to')} onPointerMove={move} />
      </div>
    </div>
  )
}
