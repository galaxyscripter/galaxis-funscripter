import { app } from 'electron'
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import type { VideoFixes } from '../shared/api'
import { log } from './log'
import { cleanVersions, edit, noVersions, type Versions } from './versions'
import { cleanFixes, findEntry, migrateOverrides, type FixEntry, type VideoKey } from './model'

/** userData/fixes.json: script fixes per video. Replaces Phase 3's overrides.json. */
const file = (): string => join(app.getPath('userData'), 'fixes.json')
const oldFile = (): string => join(app.getPath('userData'), 'overrides.json')

let entries: FixEntry[] | null = null
let timer: NodeJS.Timeout | null = null

export function sizeOf(path: string): number {
  try {
    return statSync(path).size
  } catch {
    return 0
  }
}

export function loadFixes(globalDelay: number): void {
  if (entries) return
  entries = []
  try {
    if (existsSync(file())) {
      const d = JSON.parse(readFileSync(file(), 'utf8')) as { videos?: FixEntry[] }
      entries = (d.videos ?? []).map((e) => ({ path: e.path, size: e.size || 0, durationMs: e.durationMs || 0, fixes: cleanFixes(e.fixes ?? {}), ...(e.versions ? { versions: cleanVersions(e.versions, cleanFixes) } : {}) }))
    } else if (existsSync(oldFile())) {
      const old = JSON.parse(readFileSync(oldFile(), 'utf8')) as Record<string, Parameters<typeof migrateOverrides>[0]>
      entries = Object.entries(old).map(([path, o]) => ({ path, size: sizeOf(path), durationMs: 0, fixes: migrateOverrides(o, globalDelay) }))
      log.info(`moved ${entries.length} video overrides into script fixes`)
      saveFixesNow()
    }
  } catch (e) {
    log.warn('script fixes file unreadable; starting empty', e)
  }
}

export function saveFixesNow(): void {
  if (timer) clearTimeout(timer)
  timer = null
  if (!entries) return
  try {
    mkdirSync(dirname(file()), { recursive: true })
    writeFileSync(file() + '.tmp', JSON.stringify({ version: 1, videos: entries }, null, 2))
    renameSync(file() + '.tmp', file())
  } catch (e) {
    log.error('could not save script fixes', e)
  }
}

let version = 0
/** Goes up whenever any video's fixes change (library badges refresh). */
export const fixesVersion = (): number => version

function saveSoon(): void {
  version++
  if (timer) clearTimeout(timer)
  timer = setTimeout(saveFixesNow, 400)
}

/** The fixes for a video, adopting its new path when it was renamed or moved. */
export function fixesFor(v: VideoKey): VideoFixes {
  const e = findEntry(entries ?? [], v)
  if (!e) return {}
  if (e.path !== v.path && existsSync(e.path)) return structuredClone(e.fixes) // a copy: its own entry once edited
  if (e.path !== v.path || e.size !== v.size || (v.durationMs && e.durationMs !== v.durationMs)) {
    if (e.path !== v.path) log.info(`script fixes follow ${basename(e.path)} → ${basename(v.path)}`)
    e.path = v.path
    e.size = v.size
    if (v.durationMs) e.durationMs = v.durationMs
    saveSoon()
  }
  return structuredClone(e.fixes)
}

/** The script versions of a video. What was fixed before there were versions is the first one. */
export function versionsFor(v: VideoKey): Versions {
  fixesFor(v)
  const e = findEntry(entries ?? [], v)
  if (e?.versions) return structuredClone(e.versions)
  return e && Object.keys(e.fixes).length ? edit(noVersions(), (x) => ({ ...x, fixes: structuredClone(e.fixes) })) : noVersions()
}

export function storeVersions(v: VideoKey, versions: Versions): void {
  entries ??= []
  const c = versions.active ? versions.list[versions.active - 1] : null
  const fixes = structuredClone(c?.fixes ?? {})
  const e = entries.find((x) => x.path === v.path)
  if (!versions.list.some(Boolean)) entries = entries.filter((x) => x !== e)
  else if (e) Object.assign(e, { size: v.size, durationMs: v.durationMs || e.durationMs, fixes, versions })
  else entries.push({ ...v, fixes, versions })
  saveSoon()
}

export function storeFixes(v: VideoKey, fixes: VideoFixes): void {
  entries ??= []
  const e = entries.find((x) => x.path === v.path)
  if (!Object.keys(fixes).length) entries = entries.filter((x) => x !== e)
  else if (e) Object.assign(e, { size: v.size, durationMs: v.durationMs || e.durationMs, fixes })
  else entries.push({ ...v, fixes })
  saveSoon()
}

/** Has script fixes (Tuned badge): by path, or by size after a rename. */
export function isTuned(path: string, size: number, durationMs: number): boolean {
  return !!findEntry(entries ?? [], { path, size, durationMs })
}

export function fixedVideos(): { path: string; name: string }[] {
  return (entries ?? []).map((e) => ({ path: e.path, name: basename(e.path).replace(/\.[^.]+$/, '') })).sort((a, b) => a.name.localeCompare(b.name))
}

export function entryByPath(path: string): VideoFixes | null {
  const e = entries?.find((x) => x.path === path)
  return e ? structuredClone(e.fixes) : null
}

/** Clears a video's fixes by path, or by size when the entry is under an older name. */
export function clearFixes(path: string): void {
  const e = findEntry(entries ?? [], { path, size: sizeOf(path), durationMs: 0 })
  entries = (entries ?? []).filter((x) => x !== e)
  saveSoon()
}
