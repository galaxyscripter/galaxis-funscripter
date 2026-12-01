import { BASE_ID, TIP_ID, type GenOptions, type StudioState, type TrackAxis, type TrackDriver, type TrackPart, type TrackSection } from './api'

/** Scenes (what is done) and the camera views in them. A view is what gets tracked and generated. Pure. */

export interface Scene {
  id: number
  action: string
  from: number
  to: number
  /** Its place in the video, from 0. */
  at: number
  sections: TrackSection[]
}

export function scenes(sections: TrackSection[]): Scene[] {
  const out: Scene[] = []
  for (const s of sections) {
    const l = out[out.length - 1]
    if (l && l.id === s.scene) {
      l.to = s.endMs
      l.sections.push(s)
    } else out.push({ id: s.scene, action: s.action, from: s.startMs, to: s.endMs, at: out.length, sections: [s] })
  }
  return out
}

export const sceneOf = (sections: TrackSection[], id: number | undefined): Scene | null => scenes(sections).find((x) => x.sections.some((s) => s.id === id)) ?? null

/** A to Z. Beyond that only in videos with more from before: AA, AB… */
export const letter = (camera: number): string => (camera >= 26 ? String.fromCharCode(64 + Math.floor(camera / 26)) : '') + String.fromCharCode(65 + (Math.max(0, camera) % 26))
export const VIEWS = 26
/** The letters in use, in order, and the next free one (null: none left). */
export const letters = (sections: TrackSection[]): number[] => [...new Set(sections.map((s) => s.camera))].sort((a, b) => a - b)
export const freeLetter = (sections: TrackSection[]): number | null => Array.from({ length: VIEWS }, (_, c) => c).find((c) => !sections.some((s) => s.camera === c)) ?? null

/** "A1", "B1", "A2": the letter says which view, the number how often it was there before in the video. */
export function viewName(sections: TrackSection[], s: TrackSection): string {
  return `${letter(s.camera)}${sections.filter((x) => x.camera === s.camera && x.startMs <= s.startMs).length}`
}

/** Every one with the same view in the video, itself included. */
export const sameView = (sections: TrackSection[], s: TrackSection): TrackSection[] => sections.filter((x) => x.camera === s.camera)

export const sceneName = (x: Scene): string => x.action || 'Not named'

/** What is done in a scene, to choose from. */
export const ACTIONS = ['Blowjob', 'Handjob', 'Cowgirl', 'Reverse cowgirl', 'Missionary', 'Doggy', 'Footjob', 'Titjob', 'Grinding', 'Jerking off', 'Cutaway']

/** Saturated, so sections stand out; their views are tints of them (look.ts). */
export const SECTION_COLOURS: Record<string, string> = { Blowjob: '#c4008f', Handjob: '#ff2fb3', Cowgirl: '#7a1fff', 'Reverse cowgirl': '#a94dff', Missionary: '#ff6fd0', Doggy: '#5a12c9', Footjob: '#d13dff', Titjob: '#8a0fa3', Grinding: '#c98bff', 'Jerking off': '#ff9ede', Cutaway: '#8f5fc7' }
/** '' when it has no name. An own name takes the next shade not in use. */
export function sceneColour(x: Scene, all: Scene[] = [x]): string {
  if (!x.action) return ''
  if (SECTION_COLOURS[x.action]) return SECTION_COLOURS[x.action]
  const shades = Object.values(SECTION_COLOURS)
  const free = shades.filter((c) => !all.some((y) => SECTION_COLOURS[y.action] === c))
  const own = [...new Set(all.map((y) => y.action).filter((a) => a && !SECTION_COLOURS[a]))]
  const list = free.length ? free : shades
  return list[Math.max(0, own.indexOf(x.action)) % list.length]
}

/** The moments the arrows go through: the chosen part's points in the whole scene while tracking, otherwise
 *  the generated points in this view (or the highlight). */
export function stops(sections: TrackSection[], s: TrackSection | null, part: TrackPart['id'] | null, tracking: boolean, points: number[], mark: { from: number; to: number } | null): number[] {
  if (!s) return []
  if (tracking) {
    const kind = s.parts.find((p) => p.id === part)?.kind
    const all = (sceneOf(sections, s.id)?.sections ?? [s]).flatMap((x) => x.parts.filter((p) => p.kind === kind).flatMap((p) => p.pins))
    return [...new Set(all)].sort((a, b) => a - b)
  }
  const [from, to] = mark ? [mark.from, mark.to] : [s.startMs, s.endMs]
  return points.filter((t, i) => i % 2 === 0 && t >= from && t < to)
}

/** The one before or after a moment; being on one counts as being past it. */
export function stepTo(list: number[], now: number, dir: 1 | -1, near: number): number | null {
  if (dir > 0) return list.find((t) => t > now + near) ?? null
  return [...list].reverse().find((t) => t < now - near) ?? null
}

/** The axis the arrows follow outside tracking. */
export const arrowAxis = (tab: string, axis: TrackAxis, studio: StudioState): TrackAxis => (tab === 'Adjust' ? axis : studio.made.stroke ? 'stroke' : ((Object.keys(studio.made)[0] as TrackAxis) ?? 'stroke'))

/** The part of another section that is the same one: base and tip by their numbers, others by kind and place in line. */
export function counterpart(id: number, from: TrackSection, to: TrackSection): number | null {
  if (id === BASE_ID || id === TIP_ID) return to.parts.some((p) => p.id === id) ? id : null
  const kind = from.parts.find((p) => p.id === id)?.kind
  const place = from.parts.filter((p) => p.kind === kind).findIndex((p) => p.id === id)
  return kind ? (to.parts.filter((p) => p.kind === kind)[place]?.id ?? null) : null
}

const there = (ids: number[], from: TrackSection, to: TrackSection): number[] => ids.map((id) => counterpart(id, from, to)).filter((id) => id !== null)

/** What drives each axis, for a section that shares it. */
export const driversFor = (d: TrackDriver[], from: TrackSection, to: TrackSection): TrackDriver[] => d.map((x) => ({ ...x, parts: there(x.parts, from, to) }))

/** How it is made, for a section that shares it. Its highest and lowest moment are its own. */
export const genFor = (g: GenOptions, from: TrackSection, to: TrackSection): GenOptions => ({ ...g, top: to.gen.top, bottom: to.gen.bottom, weights: g.weights.flatMap((w) => there([w.part], from, to).map((part) => ({ part, w: w.w }))) })
