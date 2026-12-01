import type { TrackAxis, VideoFixes } from '../shared/api'

/** Script versions of one video. Slot 0 is always the original and can't be changed. Pure. */
export interface Version {
  name: string
  fixes: VideoFixes
  /** Tracked axes of this version, flat points. */
  tracked?: Partial<Record<TrackAxis, number[]>>
}

export interface Versions {
  active: number
  /** Slots 1–9; index 0 here is slot 1. */
  list: (Version | null)[]
}

export const VERSION_SLOTS = 10

export const noVersions = (): Versions => ({ active: 0, list: Array<Version | null>(VERSION_SLOTS - 1).fill(null) })

export function cleanVersions(v: Partial<Versions> | undefined, clean: (f: VideoFixes) => VideoFixes): Versions {
  const list = noVersions().list.map((_, i) => {
    const x = v?.list?.[i]
    return x ? { name: cleanName(x.name, i + 1), fixes: clean(x.fixes ?? {}), ...(x.tracked ? { tracked: x.tracked } : {}) } : null
  })
  const a = Number(v?.active) || 0
  return { active: a > 0 && list[a - 1] ? a : 0, list }
}

export const cleanName = (n: unknown, slot: number): string => String(n ?? '').trim().slice(0, 40) || `Version ${slot}`
const free = (v: Versions): number => v.list.indexOf(null) + 1

export const current = (v: Versions): Version | null => (v.active ? v.list[v.active - 1] : null)

function put(v: Versions, slot: number, x: Version | null): Versions {
  return { ...v, list: v.list.map((old, i) => (i === slot - 1 ? x : old)) }
}

/** A new version, from the one in force unless told otherwise; null = all slots are in use. */
export function add(v: Versions, name?: string, from?: Version, slot?: number): Versions | null {
  const at = slot && !v.list[slot - 1] ? slot : free(v)
  if (at < 1) return null
  const base = from ?? current(v) ?? { name: '', fixes: {} }
  return { ...put(v, at, { ...structuredClone(base), name: cleanName(name ?? (at === 1 && !current(v) ? 'My fixes' : undefined), at) }), active: at }
}

export function select(v: Versions, slot: number): Versions {
  return slot === 0 || v.list[slot - 1] ? { ...v, active: slot } : v
}

export function rename(v: Versions, slot: number, name: string): Versions {
  const x = v.list[slot - 1]
  return x ? put(v, slot, { ...x, name: cleanName(name, slot) }) : v
}

export function remove(v: Versions, slot: number): Versions {
  if (!v.list[slot - 1]) return v
  return { ...put(v, slot, null), active: v.active === slot ? 0 : v.active }
}

/** Changes the version in force. Changing the original makes a version of its own first. */
export function edit(v: Versions, change: (x: Version) => Version): Versions {
  const c = current(v)
  if (c) return put(v, v.active, change(c))
  const n = add(v)
  // Every slot taken: the last one is as good a place as any to refuse.
  return n ? put(n, n.active, change(n.list[n.active - 1]!)) : v
}
