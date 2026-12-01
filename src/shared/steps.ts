import { BASE_ID, TIP_ID, type PartKind, type PartView, type StudioState, type TrackAxis, type TrackLayout, type TrackPart, type TrackSection } from './api'
import { ADDABLE, drives, KIND_LABELS } from './parts'

/** Studio's lanes, snapping, and what can be generated. Pure. */

/** The parts of a section in menu order, without the helpers. */
export function chips(s: TrackSection): PartView[] {
  const at = (k: PartKind): number => ADDABLE.indexOf(k)
  return s.parts.filter((p) => p.kind !== 'ignore').sort((a, b) => at(a.kind) - at(b.kind) || a.id - b.id)
}

/** One lane per kind of part that is anywhere in the video. */
export function lanes(sections: TrackSection[]): PartKind[] {
  const have = new Set(sections.flatMap((s) => s.parts.map((p) => p.kind)))
  return ADDABLE.filter((k) => k !== 'ignore' && have.has(k))
}

/** Followed at this moment? */
export function followed(s: TrackSection, ids: number[], ms: number): boolean {
  return ids.some((id) => {
    const v = s.parts.find((p) => p.id === id)?.seen ?? []
    for (let i = 0; i + 1 < v.length; i += 2) if (ms >= v[i] - 40 && ms <= v[i + 1] + 40) return true
    return false
  })
}

/** Where a kind of part was followed up to, over the whole video; −1 = nowhere. */
export function lastSeen(sections: TrackSection[], kind: PartKind | undefined): number {
  return Math.max(-1, ...sections.flatMap((s) => s.parts.filter((p) => p.kind === kind).flatMap((p) => (p.seen.length ? [p.seen[p.seen.length - 1]] : []))))
}

/** The last generated point of these axes, ms; −1 = none. */
export function lastPoint(studio: StudioState, axes?: TrackAxis[]): number {
  const all = (axes ?? (Object.keys(studio.made) as TrackAxis[])).map((a) => studio.made[a]?.last ?? -1)
  return Math.max(-1, ...all)
}

/** The nearest of `targets` within `reach`, else the moment itself. */
export function snap(ms: number, targets: number[], reach: number): number {
  let best = ms
  let d = reach
  for (const t of targets)
    if (Math.abs(t - ms) <= d) {
      d = Math.abs(t - ms)
      best = t
    }
  return best
}

/** Everything on the timeline worth snapping to. */
export function targets(studio: StudioState, kind: PartKind | undefined, mark: { from: number; to: number } | null): number[] {
  const out = new Set<number>()
  for (const s of studio.sections) {
    out.add(s.startMs)
    out.add(s.endMs)
    for (const d of s.doubts) out.add(d.from).add(d.to)
    for (const r of s.rests) out.add(r)
    for (const p of s.parts) if (p.kind === kind) for (const t of [...p.pins, ...p.seen]) out.add(t)
  }
  for (const m of Object.values(studio.made)) for (const w of m?.where ?? []) out.add(w.from).add(w.to)
  if (mark) out.add(mark.from).add(mark.to)
  return [...out]
}

/** What can be generated together. */
export const GROUPS: { name: string; axes: TrackAxis[] }[] = [
  { name: 'Stroke', axes: ['stroke'] },
  { name: 'Roll & sway', axes: ['roll', 'sway'] },
  { name: 'Pitch & surge', axes: ['pitch', 'surge'] },
  { name: 'Twist', axes: ['twist'] }
]

/** Which parts of a section an axis comes from, in words. Empty = nothing to make it from. */
export function from(axis: TrackAxis, s: TrackSection): string {
  const i = ['stroke', 'surge', 'sway', 'twist', 'roll', 'pitch'].indexOf(axis)
  const have = s.parts.filter((p) => p.seen.length && drives(p as unknown as TrackPart) && (axis !== 'stroke' || (s.gen?.weights.find((w) => w.part === p.id)?.w ?? 1) > 0))
  const chosen = s.drivers[i]?.parts ?? []
  let use = chosen.length ? have.filter((p) => chosen.includes(p.id)) : have
  if (!chosen.length) {
    const like = axis === 'twist' ? ['left', 'right'] : axis === 'roll' || axis === 'pitch' ? ['head'] : null
    const only = like ? have.filter((p) => like.includes(p.kind)) : []
    if (only.length) use = only
  }
  const ends = [BASE_ID, TIP_ID].every((id) => s.parts.find((p) => p.id === id)?.seen.length)
  const names = use.map((p) => KIND_LABELS[p.kind])
  const shaft = chosen.includes(BASE_ID) || chosen.includes(TIP_ID)
  const belly = s.parts.some((p) => p.kind === 'belly' && p.seen.length)
  if (ends && axis !== 'twist') {
    // The shaft was chosen, alone or with others.
    if (shaft) return ['Shaft', ...names].join(' + ')
    // Roll is how the shaft leans, and sway goes along; pitch how short it looks, and surge.
    const auto = axis === 'roll' || axis === 'sway' ? s.gen?.lean !== false : axis !== 'stroke' && s.gen?.solid !== false
    if (!chosen.length && auto) return belly && (axis === 'roll' || axis === 'sway') ? 'Shaft + stomach' : axis === 'stroke' ? '' : 'Shaft'
    if (axis === 'stroke' && !have.length) return 'Shaft'
  }
  const line = axis === 'stroke' && s.gen?.depth !== 'movement' && ends
  return [...(line && use.length ? ['Base & tip'] : []), ...names].join(' + ')
}

export type MadeState = 'none' | 'made' | 'changed'

/** Whether axes are generated in these sections, and still up to date. */
export function madeState(studio: StudioState, axes: TrackAxis[], sections: TrackSection[]): MadeState {
  let [some, old] = [false, false]
  for (const a of axes)
    for (const s of sections) {
      const m = studio.made[a]
      if (!m?.where.some((w) => w.from < s.endMs - 1 && w.to > s.startMs + 1)) continue
      some = true
      old ||= m.old.includes(s.id)
    }
  return old ? 'changed' : some ? 'made' : 'none'
}

/** Base and tip are one thing to the person: a chip, a tick, a confirmation. */
/** Which way the line from base to tip points in the picture, radians, 0 = up; none when they are too close. */
export function lineTilt(parts: TrackPart[], aspect: number): number | null {
  const [b, t] = [BASE_ID, TIP_ID].map((id) => parts.find((p) => p.id === id && !p.gone))
  if (!b || !t) return null
  const [x, y] = [(t.x + t.w / 2 - b.x - b.w / 2) * aspect, t.y + t.h / 2 - b.y - b.h / 2]
  return Math.hypot(x, y) < 0.5 * Math.min(t.w * aspect, t.h) ? null : Math.atan2(x, -y)
}

export const together = (k: PartKind): PartKind => (k === 'tip' ? 'base' : k)

/** The parts Track acts on: those of the ticked kinds, or with none the chosen part. */
export function chosen(s: TrackSection, picked: PartKind[], active: number | null, ends: Ends = 'both'): number[] {
  return kinds(s, picked, active).filter((id) => {
    const p = s.parts.find((x) => x.id === id)!
    // One end alone only where both were followed before: it goes by the other, which stays.
    return (p.kind !== 'base' && p.kind !== 'tip') || ends === 'both' || !bothSeen(s) || p.kind === ends
  })
}

/** Which of base and tip is tracked again. */
export type Ends = 'both' | 'base' | 'tip'

export const bothSeen = (s: TrackSection): boolean => (['base', 'tip'] as const).every((k) => s.parts.some((p) => p.kind === k && p.seen.length > 0))

function kinds(s: TrackSection, picked: PartKind[], active: number | null): number[] {
  const all = s.parts.filter((p) => p.kind !== 'ignore')
  const ticked = all.filter((p) => picked.includes(together(p.kind)))
  if (ticked.length) return ticked.map((p) => p.id)
  const on = all.find((p) => p.id === active)
  return on ? all.filter((p) => (on.kind === 'base' || on.kind === 'tip' ? together(p.kind) === 'base' : p.id === on.id)).map((p) => p.id) : []
}

/** The points whose looks are used: tracked or confirmed, and not covered or deleted. */
export const lookPoints = (p: PartView): number[] => p.pins.filter((t) => !p.bare.includes(t) && (p.stage === 'confirmed' || !p.fresh.includes(t)))

/** Which dots of a part can be seen, as bits; null = not known there. */
export function dotBits(l: TrackLayout, id: number): number | null {
  const d = l.dotsSeen ?? []
  for (let i = 0; i + 1 < d.length; i += 2) if (d[i] === id) return d[i + 1]
  return null
}

/** Where a new dot goes: the spot in the middle of the box furthest from those there are. */
export function free(dots: number[][]): [number, number] {
  let best: [number, number] = [0.5, 0.5]
  let most = -1
  for (const y of [0.5, 0.35, 0.65, 0.2, 0.8])
    for (const x of [0.5, 0.35, 0.65, 0.2, 0.8]) {
      const d = Math.min(9, ...dots.map(([u, v]) => Math.hypot(u - x, v - y)))
      if (d > most + 1e-9) [most, best] = [d, [x, y]]
    }
  return best
}

const FRONT: PartKind[] = ['left', 'right', 'head']

/** What is in front of a part: the hands and head over its middle. */
export function coveredBy(p: TrackPart, parts: TrackPart[]): TrackPart[] {
  const [x, y] = [p.x + p.w / 2, p.y + p.h / 2]
  return parts.filter((q) => q.id !== p.id && !q.gone && FRONT.includes(q.kind) && x > q.x - p.w / 4 && x < q.x + q.w + p.w / 4 && y > q.y - p.h / 4 && y < q.y + q.h + p.h / 4)
}

/** The covered points that are remembered: tracked or confirmed, like looks. */
export const coverPoints = (p: PartView): number[] => p.covers.filter((t) => p.stage === 'confirmed' || !p.fresh.includes(t))

/** The moments these parts are worth placing at, and whether they were placed there. */
export function moments(s: TrackSection, ids: number[]): { ms: number; parts: number[]; done: boolean }[] {
  const want = s.parts.filter((p) => ids.includes(p.id))
  const all = [...new Set(want.flatMap((p) => p.moments ?? []))].sort((a, b) => a - b)
  return all.map((ms) => {
    const here = want.filter((p) => p.moments.includes(ms))
    return { ms, parts: here.map((p) => p.id), done: here.every((p) => p.pins.some((t) => Math.abs(t - ms) < 60)) }
  })
}

/** What has to be done before these parts can be tracked: a new part is analysed first, and placed at the moments that were found. */
export function before(s: TrackSection, ids: number[]): { look: number[]; place: number[] } {
  const fresh = s.parts.filter((p) => ids.includes(p.id) && !p.seen.length)
  const look = fresh.filter((p) => !p.looked).map((p) => p.id)
  const place = moments(
    s,
    fresh.filter((p) => p.looked).map((p) => p.id)
  )
    .filter((m) => !m.done)
    .map((m) => m.ms)
  return { look, place }
}

/** The named points of a face, in the order of its first five dots. */
export const FACE: { name: string; at: [number, number] }[] = [
  { name: 'Left eye', at: [0.33, 0.4] },
  { name: 'Right eye', at: [0.67, 0.4] },
  { name: 'Nose', at: [0.5, 0.56] },
  { name: 'Mouth, left corner', at: [0.38, 0.74] },
  { name: 'Mouth, right corner', at: [0.62, 0.74] }
]

/** An outline to begin with: an oval. */
export const oval = (n = 10): number[] => Array.from({ length: n }, (_, i) => [0.5 + 0.46 * Math.sin((i / n) * 2 * Math.PI), 0.5 - 0.46 * Math.cos((i / n) * 2 * Math.PI)]).flat()

/** What should be followed before base and tip, because they lean on it: hands and head that aren't yet. */
export function firstOthers(s: TrackSection, ids: number[]): PartKind[] {
  const line = s.parts.some((p) => ids.includes(p.id) && (p.kind === 'base' || p.kind === 'tip'))
  if (!line) return []
  return s.parts.filter((p) => ['head', 'left', 'right'].includes(p.kind) && !p.seen.length && !ids.includes(p.id)).map((p) => p.kind)
}

/** Whether sway or surge goes along with roll or pitch in a section: automatically, or because the shaft alone drives it. */
export function goesAlong(s: TrackSection, axis: 'sway' | 'surge'): boolean {
  const d = s.drivers[axis === 'sway' ? 2 : 1]?.parts ?? []
  const shaft = d.length > 0 && d.every((p) => p === BASE_ID || p === TIP_ID)
  const ends = [BASE_ID, TIP_ID].every((id) => s.parts.find((p) => p.id === id)?.seen.length)
  return ends && (shaft || (!d.length && (axis === 'sway' ? s.gen.lean : s.gen.solid)))
}

/** What a moment of a part is: placed by hand, found by analysing (placed or still to place), covered, off screen, something else. */
export type PointKind = 'own' | 'found' | 'open' | 'covered' | 'away' | 'not'

/** Every point of a part in one list, with the moments analysing found. */
export function points(v: PartView): { ms: number; kind: PointKind }[] {
  const near = (l: number[], t: number): boolean => l.some((x) => Math.abs(x - t) < 60)
  const pins = v.pins.map((ms) => ({ ms, kind: near(v.away, ms) ? ('away' as const) : near(v.covers, ms) ? ('covered' as const) : near(v.moments, ms) ? ('found' as const) : ('own' as const) }))
  const open = v.moments.filter((m) => !near(v.pins, m)).map((ms) => ({ ms, kind: 'open' as const }))
  return [...pins, ...open, ...v.nots.map((ms) => ({ ms, kind: 'not' as const }))].sort((a, b) => a.ms - b.ms)
}

/** What the element above the timeline is about. One thing at a time. */
export type HudKind = 'place' | 'analysing' | 'stopped' | 'new' | 'moments' | 'unsure' | null

export interface HudInput {
  placing: boolean
  analysing: boolean
  /** Something is being tracked, or the video waits for it. */
  busy: boolean
  /** Tracking stopped, and it wasn't put away. */
  stopped: boolean
  /** An unsure stretch was chosen, or there are some that weren't put away. */
  chosen: boolean
  unsure: boolean
}

export function hud(s: TrackSection, ids: number[], i: HudInput): HudKind {
  if (i.placing) return 'place'
  if (i.analysing) return 'analysing'
  if (i.busy) return null
  if (i.stopped) return 'stopped'
  // Chosen on the timeline: that is what is wanted now.
  if (i.chosen) return 'unsure'
  const todo = before(s, ids)
  if (todo.look.length) return 'new'
  if (moments(s, ids).some((m) => !m.done)) return 'moments'
  return i.unsure ? 'unsure' : null
}

/** How far these parts were followed in a section, ms. */
export const followedTo = (s: TrackSection, ids: number[]): number => Math.min(s.endMs, Math.max(s.startMs, ...s.parts.filter((p) => !ids.length || ids.includes(p.id)).flatMap((p) => (p.seen.length ? [p.seen[p.seen.length - 1]] : []))))

/** The step before the last change: what undoing one change means, whatever was chosen since. */
export function beforeLast(history: { selection?: boolean }[], at: number): number {
  let i = at
  while (i > 0 && history[i]?.selection) i--
  return Math.max(0, i - 1)
}

/** Something the person could look at or do. */
export interface Todo {
  tone: 'stop' | 'amber'
  text: string
}

/** The one line above the pinned buttons: what stopped tracking first, else the only thing there is, else how many. */
export function headline(list: Todo[]): Todo | null {
  const stop = list.find((x) => x.tone === 'stop')
  if (stop) return stop
  if (list.length < 2) return list[0] ?? null
  return { tone: 'amber', text: `${list.length} things to look at` }
}
