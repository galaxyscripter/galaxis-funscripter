import { BASE_ID, TIP_ID, type PartKind, type TrackAxis, type TrackDriver, type TrackPart, type TrackSection } from './api'

/** Studio: parts, their names, and what drives an axis. Pure, so it can be tested. */

export const KIND_LABELS: Record<PartKind, string> = {
  head: 'Mouth / head',
  left: 'Left hand',
  right: 'Right hand',
  hips: 'Hips / vagina',
  chest: 'Chest / breasts',
  custom: 'Custom',
  ignore: 'Ignore',
  base: 'Base',
  tip: 'Tip',
  belly: 'His stomach',
  legs: 'His legs'
}

/** Kinds that can be added, in menu order. */
export const ADDABLE: PartKind[] = ['head', 'left', 'right', 'hips', 'chest', 'custom', 'base', 'tip', 'belly', 'legs', 'ignore']

export const drives = (p: TrackPart): boolean => !['ignore', 'base', 'tip', 'belly', 'legs'].includes(p.kind)

/** "Right hand", or "Custom 2" when there are several of a kind. */
export function nameOf(p: TrackPart, parts: TrackPart[]): string {
  const same = parts.filter((q) => q.kind === p.kind)
  return same.length > 1 ? `${KIND_LABELS[p.kind]} ${same.findIndex((q) => q.id === p.id) + 1}` : KIND_LABELS[p.kind]
}

/** A number not used yet. */
export function newId(parts: TrackPart[]): number {
  let id = 1
  while (id === BASE_ID || id === TIP_ID || parts.some((p) => p.id === id)) id++
  return id
}

export function newPart(kind: PartKind, parts: TrackPart[]): TrackPart {
  // Each new box a little further along, so they don't hide each other.
  const n = parts.filter((p) => p.kind !== 'base' && p.kind !== 'tip').length % 4
  if (kind === 'base' || kind === 'tip') {
    const y = kind === 'base' ? 0.72 : 0.4
    return { id: kind === 'base' ? BASE_ID : TIP_ID, kind, lock: 'follow', gone: false, x: 0.46, y: y - 0.06, w: 0.08, h: 0.13 }
  }
  return { id: newId(parts), kind, lock: kind === 'ignore' ? 'loose' : 'follow', gone: false, x: 0.3 + n * 0.1, y: 0.3 + n * 0.08, w: 0.16, h: 0.26 }
}

/** The boxes behind the base and tip points: as large as the line is long allows. `aspect`: width / height of the picture. */
export function stick(base: { x: number; y: number }, tip: { x: number; y: number }, aspect: number): TrackPart[] {
  const len = Math.hypot((tip.x - base.x) * aspect, tip.y - base.y)
  const h = Math.min(0.3, Math.max(0.07, len * 0.4))
  const w = h / aspect
  const box = (id: number, kind: PartKind, p: { x: number; y: number }): TrackPart => ({ id, kind, lock: 'fixed', gone: false, x: p.x - w / 2, y: p.y - h / 2, w, h })
  return [box(BASE_ID, 'base', base), box(TIP_ID, 'tip', tip)]
}

export const centre = (p: { x: number; y: number; w: number; h: number }): { x: number; y: number } => ({ x: p.x + p.w / 2, y: p.y + p.h / 2 })

/** What an axis can be driven by: the parts that move, and the shaft (base and tip as one). Not for twist. */
export function sources(axis: TrackAxis, parts: TrackPart[]): { id: number; name: string; kind: PartKind }[] {
  const shaft = axis !== 'twist' && [BASE_ID, TIP_ID].every((id) => parts.some((p) => p.id === id))
  const list = parts.filter(drives)
  return [...(shaft ? [{ id: BASE_ID, name: 'Shaft', kind: 'base' as PartKind }] : []), ...list.map((p) => ({ id: p.id, name: nameOf(p, list), kind: p.kind }))]
}

/** Takes a source to what drives an axis, or away from it; with none left it is automatic again. */
export function toggled(d: TrackDriver, id: number): TrackDriver {
  const of = (p: number): number => (p === TIP_ID ? BASE_ID : p)
  const had = d.parts.map(of)
  const parts = had.includes(id) ? had.filter((p) => p !== id) : [...had, id]
  const moving = parts.filter((p) => p !== BASE_ID).length
  return { parts: [...new Set(parts)], strongest: moving > 1 && d.strongest }
}

/** What automatic means for an axis here. */
export function automatic(axis: TrackAxis, parts: TrackPart[], lean: boolean): string {
  const list = parts.filter(drives)
  const shaft = [BASE_ID, TIP_ID].every((id) => parts.some((p) => p.id === id))
  if (shaft && lean && axis !== 'stroke' && axis !== 'twist') return 'the shaft'
  if (axis === 'twist' && list.some((p) => p.kind === 'left' || p.kind === 'right')) return 'hands'
  if ((axis === 'roll' || axis === 'pitch') && list.some((p) => p.kind === 'head')) return 'head'
  return !list.length ? (shaft ? 'the shaft' : 'nothing yet') : list.length > 1 ? 'all parts' : nameOf(list[0], list).toLowerCase()
}

/** The section a moment is in. */
export function sectionAt(sections: TrackSection[], ms: number): TrackSection | null {
  return sections.find((s) => ms >= s.startMs - 1 && ms < s.endMs - 1) ?? (sections.length && ms >= sections[sections.length - 1].endMs - 1 ? sections[sections.length - 1] : null)
}

/** Pairs out of a flat list. */
export const pairs = (v: number[]): [number, number][] => Array.from({ length: v.length >> 1 }, (_, i) => [v[i * 2], v[i * 2 + 1]])
