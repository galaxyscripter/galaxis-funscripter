/** Presets, device profile and script fixes: plain data and rules, no Electron (unit-tested). */
import {
  AXES,
  GENERATED_AXES,
  type AxisFixes,
  type AxisLimits,
  type AxisName,
  type AxisSource,
  type DeviceProfile,
  type DeviceSettings,
  type FeelAxis,
  type FeelPreset,
  type LiveState,
  type SmoothingPreset,
  type SmoothingValues,
  type VideoFixes
} from '../shared/api'

export const SLOTS = 10
export const ESTOP_DEFAULT = process.platform === 'darwin' ? 'Command+Shift+.' : 'Control+Shift+.'
/** Always works too, whatever key is chosen. */
export const ESTOP_FALLBACK = process.platform === 'darwin' ? 'Command+Shift+Escape' : 'Control+Alt+Space'

const isExtra = (a: AxisName): boolean => (GENERATED_AXES as readonly string[]).includes(a)
const num = (v: unknown, lo: number, hi: number, d: number): number =>
  typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d
const each = <T>(f: (a: AxisName) => T): Record<AxisName, T> => Object.fromEntries(AXES.map((a) => [a, f(a)])) as Record<AxisName, T>

// ── Device profile ──────────────────────────────────────────────────────────

export function defaultLimits(a: AxisName): AxisLimits {
  if (a === 'stroke') return { min: 10, max: 90, speedCap: 500, invert: false }
  if (a === 'vibe' || a === 'suction') return { min: 0, max: 100, speedCap: 1000, invert: false }
  return { min: 25, max: 75, speedCap: 350, invert: false }
}

export const defaultProfile = (): DeviceProfile => ({
  axes: each(defaultLimits),
  accel: 0,
  blendMs: 500,
  startSpeed: 25,
  watchdogMs: 250,
  rateHz: 100
})

export function cleanLimits(l: Partial<AxisLimits> | undefined, a: AxisName): AxisLimits {
  const d = defaultLimits(a)
  const x = num(l?.min, 0, 100, d.min)
  const y = num(l?.max, 0, 100, d.max)
  return { min: Math.min(x, y), max: Math.max(x, y), speedCap: num(l?.speedCap, 20, 5000, d.speedCap), invert: !!l?.invert }
}

export function cleanProfile(p: Partial<DeviceProfile> | undefined): DeviceProfile {
  const d = defaultProfile()
  return {
    axes: each((a) => cleanLimits(p?.axes?.[a], a)),
    accel: num(p?.accel, 0, 50000, d.accel),
    blendMs: num(p?.blendMs, 100, 2000, d.blendMs),
    startSpeed: num(p?.startSpeed, 5, 50, d.startSpeed),
    watchdogMs: num(p?.watchdogMs, 100, 1000, d.watchdogMs),
    rateHz: num(p?.rateHz, 25, 100, d.rateHz)
  }
}

// ── Feel presets ────────────────────────────────────────────────────────────

const full: FeelAxis = { lo: 0, hi: 100 }

export function feel(name: string, ranges: Partial<Record<AxisName, [number, number]>> = {}, intensity = 100, extra = 100): FeelPreset {
  return { name, intensity, extra, axes: each((a) => (ranges[a] ? { lo: ranges[a]![0], hi: ranges[a]![1] } : { ...full })) }
}

export function starterFeel(): FeelPreset[] {
  return [
    feel('Default'),
    feel('Gentle', { stroke: [20, 80] }, 80, 60),
    feel('Edge', { stroke: [30, 62], surge: [40, 60], sway: [42, 58], twist: [35, 65], roll: [40, 60], pitch: [38, 62] }, 70, 40),
    feel('Deep', { stroke: [0, 55] }, 100, 70),
    feel('Fast', { stroke: [25, 75], surge: [20, 80], sway: [20, 80] }, 110, 60),
    feel('Sway', { stroke: [30, 70], twist: [30, 70], pitch: [35, 65] }, 100, 100)
  ]
}

export function cleanFeel(p: Partial<FeelPreset>): FeelPreset {
  return {
    name: String(p.name ?? '').trim().slice(0, 32) || 'Preset',
    intensity: num(p.intensity, 0, 200, 100),
    extra: num(p.extra, 0, 100, 100),
    axes: each((a) => {
      const x = num(p.axes?.[a]?.lo, 0, 100, 0)
      const y = num(p.axes?.[a]?.hi, 0, 100, 100)
      const out: FeelAxis = { lo: Math.min(x, y), hi: Math.max(x, y) }
      const speed = p.axes?.[a]?.speed
      if (typeof speed === 'number' && Number.isFinite(speed) && speed > 0) out.speed = Math.min(5000, speed)
      if (p.axes?.[a]?.invert) out.invert = true
      return out
    })
  }
}

/** One axis as the engine wants it. */
export function feelForEngine(p: FeelPreset, a: AxisName): { lo: number; hi: number; gain: number; speed: number; invert: boolean } {
  const f = p.axes[a]
  return { lo: f.lo, hi: f.hi, gain: (p.intensity / 100) * (isExtra(a) ? p.extra / 100 : 1), speed: f.speed ?? 0, invert: !!f.invert }
}

// ── Smoothing presets ───────────────────────────────────────────────────────

export const RAW: SmoothingValues = {
  curve: 'linear',
  windowMs: 0,
  turnMs: 0,
  micro: 0,
  humanMs: 0,
  humanDepth: 0,
  soft: false,
  maxSpeed: 0,
  accel: 0,
  perAxis: {}
}

export function starterSmoothing(): SmoothingPreset[] {
  return [
    { ...RAW, name: 'Raw', perAxis: {} },
    { ...RAW, name: 'Silky', curve: 'smooth', windowMs: 120, turnMs: 60, micro: 3, soft: true, perAxis: {} },
    { ...RAW, name: 'Soft', curve: 'ease', windowMs: 180, turnMs: 120, micro: 4, soft: true, accel: 6000, perAxis: {} },
    { ...RAW, name: 'Organic', curve: 'smooth', windowMs: 100, turnMs: 60, micro: 2, humanMs: 8, humanDepth: 2, soft: true, perAxis: {} },
    { ...RAW, name: 'Melt', curve: 'ease', windowMs: 500, turnMs: 250, micro: 12, soft: true, accel: 4000, perAxis: {} }
  ]
}

export function cleanSmoothingValues(v: Partial<SmoothingValues>): SmoothingValues {
  const perAxis: SmoothingValues['perAxis'] = {}
  for (const a of AXES) {
    const w = v.perAxis?.[a]
    if (typeof w === 'number' && Number.isFinite(w)) perAxis[a] = Math.min(1500, Math.max(0, w))
  }
  return {
    curve: v.curve === 'smooth' || v.curve === 'ease' ? v.curve : 'linear',
    windowMs: num(v.windowMs, 0, 1500, 0),
    turnMs: num(v.turnMs, 0, 500, 0),
    micro: num(v.micro, 0, 50, 0),
    humanMs: num(v.humanMs, 0, 250, 0),
    humanDepth: num(v.humanDepth, 0, 40, 0),
    soft: !!v.soft,
    maxSpeed: num(v.maxSpeed, 0, 5000, 0),
    accel: num(v.accel, 0, 50000, 0),
    perAxis
  }
}

export const cleanSmoothing = (p: Partial<SmoothingPreset>): SmoothingPreset => ({
  name: String(p.name ?? '').trim().slice(0, 32) || 'Smoothing',
  ...cleanSmoothingValues(p)
})

/** The smoothing preset with the video's own smoothing fixes on top. */
export function effectiveSmoothing(p: SmoothingPreset, fixes: VideoFixes): SmoothingValues {
  const own = fixes.smoothing ?? {}
  return cleanSmoothingValues({ ...p, ...own, perAxis: { ...p.perAxis, ...(own.perAxis ?? {}) } })
}

export const windowsForEngine = (v: SmoothingValues): number[] => AXES.map((a) => v.perAxis[a] ?? v.windowMs)

// ── Script fixes ────────────────────────────────────────────────────────────

const SOURCES: AxisSource[] = ['file', 'tracked', 'generated', 'off']

/** Drops everything that is at its default, so "no fixes" is always `{}`. */
export function cleanFixes(f: VideoFixes): VideoFixes {
  const out: VideoFixes = {}
  if (f.offsetMs) out.offsetMs = Math.round(num(f.offsetMs, -2000, 2000, 0)) || undefined
  if (out.offsetMs === undefined) delete out.offsetMs
  const axes: VideoFixes['axes'] = {}
  for (const a of AXES) {
    const x = f.axes?.[a]
    if (!x) continue
    const y: AxisFixes = {}
    if (x.off) y.off = true
    if (x.source && SOURCES.includes(x.source)) y.source = x.source
    const sens = Math.round(num(x.sensitivity, 0, 300, 100))
    if (sens !== 100) y.sensitivity = sens
    const lo = num(x.min, 0, 100, 0)
    const hi = num(x.max, 0, 100, 100)
    if (Math.min(lo, hi) > 0) y.min = Math.min(lo, hi)
    if (Math.max(lo, hi) < 100) y.max = Math.max(lo, hi)
    if (x.invert) y.invert = true
    const off = Math.round(num(x.offsetMs, -2000, 2000, 0))
    if (off) y.offsetMs = off
    if (Object.keys(y).length) axes[a] = y
  }
  if (Object.keys(axes).length) out.axes = axes
  if (f.smoothing && Object.keys(f.smoothing).length) {
    const c = cleanSmoothingValues(f.smoothing)
    const s: Record<string, unknown> = {}
    for (const k of Object.keys(c) as (keyof SmoothingValues)[]) if (f.smoothing[k] !== undefined) s[k] = c[k]
    if (s.perAxis && !Object.keys(s.perAxis as object).length) delete s.perAxis
    if (Object.keys(s).length) out.smoothing = s as VideoFixes['smoothing']
  }
  const fill: VideoFixes['fill'] = {}
  for (const a of GENERATED_AXES) {
    const r = f.fill?.[a]
    if (r) fill[a] = { on: !!r.on, intensity: num(r.intensity, 0, 100, 50), smoothing: num(r.smoothing, 0, 100, 30) }
  }
  if (Object.keys(fill).length) out.fill = fill
  if (typeof f.gapS === 'number' && Number.isFinite(f.gapS) && f.gapS !== 10) out.gapS = num(f.gapS, 2, 120, 10)
  return out
}

export function axisFixForEngine(f: VideoFixes, a: AxisName): { sensitivity: number; lo: number; hi: number; invert: boolean; offsetMs: number } {
  const x = f.axes?.[a] ?? {}
  return { sensitivity: (x.sensitivity ?? 100) / 100, lo: x.min ?? 0, hi: x.max ?? 100, invert: !!x.invert, offsetMs: x.offsetMs ?? 0 }
}

/** Where an axis really comes from: its choice, else the file, else tracked, else a fill rule. */
export function sourceOf(f: VideoFixes, a: AxisName, have: { file: boolean; tracked: boolean }): AxisSource {
  const x = f.axes?.[a]
  if (x?.off) return 'off'
  const filling = (GENERATED_AXES as readonly string[]).includes(a) && !!f.fill?.[a as (typeof GENERATED_AXES)[number]]?.on
  const s = x?.source
  if (s === 'off' || s === 'generated') return s
  if (s === 'tracked' && have.tracked) return 'tracked'
  if (s === 'file' && have.file) return 'file'
  if (have.file) return 'file'
  if (s === 'tracked' || s === 'file') return filling ? 'generated' : 'off'
  return filling ? 'generated' : 'off'
}

/** What to generate from the stroke: every axis whose source is Generated or that fills gaps. */
export function rulesFor(f: VideoFixes, sources: Record<AxisName, AxisSource>): { axis: AxisName; intensity: number; smoothing: number }[] {
  return GENERATED_AXES.filter((a) => sources[a] === 'generated' || (f.fill?.[a]?.on && sources[a] !== 'off')).map((a) => ({
    axis: a,
    intensity: f.fill?.[a]?.intensity ?? 50,
    smoothing: f.fill?.[a]?.smoothing ?? 30
  }))
}

// ── Finding a video's fixes: by path, or by size + length after a rename ────

export interface FixEntry {
  path: string
  size: number
  /** 0 until the video has been opened with fixes. */
  durationMs: number
  fixes: VideoFixes
  /** Script versions; older files have only `fixes`. */
  versions?: import('./versions').Versions
}

export interface VideoKey {
  path: string
  size: number
  /** 0 = not known yet. */
  durationMs: number
}

const sameLength = (a: number, b: number): boolean => !a || !b || Math.abs(a - b) < 250

/** The entry for this video. An exact path wins unless the file there is clearly another video. */
export function findEntry<T extends { path: string; size: number; durationMs: number }>(all: T[], v: VideoKey): T | null {
  const same = (e: T): boolean => !!v.size && e.size === v.size && sameLength(e.durationMs, v.durationMs)
  const byPath = all.find((e) => e.path === v.path && same(e))
  if (byPath) return byPath
  const byFile = all.find(same)
  if (byFile) return byFile
  // Same path, different size: re-encoded or re-downloaded. Same length = same video.
  return all.find((e) => e.path === v.path && (!e.size || (!!v.durationMs && !!e.durationMs && sameLength(e.durationMs, v.durationMs)))) ?? null
}

// ── Live nudges ─────────────────────────────────────────────────────────────

export const LIVE_NONE: LiveState = { length: 100, depth: 0, smooth: 0, edge: false }

export function nudged(l: LiveState, what: 'length' | 'depth' | 'smooth', steps: number): LiveState {
  if (what === 'length') return { ...l, length: num(l.length + steps * 10, 20, 150, 100) }
  if (what === 'depth') return { ...l, depth: num(l.depth + steps * 5, -40, 40, 0) }
  return { ...l, smooth: num(l.smooth + steps, -10, 10, 0) }
}

/** Edge, while held: short, slow strokes around the middle of the range, little else moving. */
export function liveForEngine(l: LiveState): { length: number; depth: number; extra: number; speed: number; windowMs: number } {
  const e = l.edge
  return {
    length: (l.length / 100) * (e ? 0.35 : 1),
    depth: l.depth,
    extra: e ? 0.35 : 1,
    speed: e ? 0.5 : 1,
    windowMs: l.smooth * 30 + (e ? 60 : 0)
  }
}

/** The preset with the live length and depth built in. */
export function bakeLive(p: FeelPreset, l: LiveState): FeelPreset {
  const s = p.axes.stroke
  const mid = (s.lo + s.hi) / 2 + l.depth
  const half = ((s.hi - s.lo) / 2) * (l.length / 100)
  const lo = Math.round(Math.max(0, mid - half))
  const hi = Math.round(Math.min(100, mid + half))
  return { ...p, axes: { ...p.axes, stroke: { ...s, lo: Math.min(lo, hi), hi: Math.max(lo, hi) } } }
}

// ── Migration from Phases 1–5 ───────────────────────────────────────────────

interface OldProfile {
  id: string
  name: string
  axes?: Partial<Record<AxisName, Partial<AxisLimits>>>
}
interface OldMotion {
  curve?: string
  smoothing?: number
  easing?: number
  micro?: number
  humanize?: number
  accel?: number
}
export interface OldDevice {
  port?: string | null
  delayMs?: number
  limits?: Partial<Record<AxisName, Partial<AxisLimits>>>
  profiles?: OldProfile[]
  slots?: (string | null)[]
  activeProfile?: string | null
  motion?: OldMotion
}

export const defaultDevice = (): DeviceSettings => ({
  version: 2,
  port: null,
  connectOnLaunch: false,
  delayMs: 0,
  estop: ESTOP_DEFAULT,
  profile: defaultProfile(),
  feel: slots(starterFeel()),
  activeFeel: 0,
  smoothing: slots(starterSmoothing()),
  activeSmoothing: 0
})

const slots = <T>(list: T[]): (T | null)[] => Array.from({ length: SLOTS }, (_, i) => list[i] ?? null)

/** Old presets had absolute ranges. The device range becomes what they cover between them,
 *  and each preset becomes the same motion expressed relative to it. */
export function migrateDevice(old: OldDevice): DeviceSettings {
  const d = defaultDevice()
  d.port = old.port ?? null
  d.delayMs = num(old.delayMs, -2000, 2000, 0)
  const list: OldProfile[] = old.profiles?.length ? old.profiles : old.limits ? [{ id: 'default', name: 'Default', axes: old.limits }] : []
  if (list.length) {
    const limits = list.map((p) => each((a) => cleanLimits({ ...defaultLimits(a), ...(p.axes?.[a] ?? {}) }, a)))
    const activeIndex = Math.max(0, list.findIndex((p) => p.id === old.activeProfile))
    d.profile.axes = each((a) => ({
      min: Math.min(...limits.map((l) => l[a].min)),
      max: Math.max(...limits.map((l) => l[a].max)),
      speedCap: Math.max(...limits.map((l) => l[a].speedCap)),
      // How the device is mounted: what the preset in use said.
      invert: limits[activeIndex][a].invert
    }))
    const converted = list.map((p, i) => {
      const f = feel(p.name)
      for (const a of AXES) {
        const dev = d.profile.axes[a]
        const w = dev.max - dev.min || 1
        const l = limits[i][a]
        // Measured along the device's direction, so an inverted mount keeps the same range.
        f.axes[a] = { lo: ((l.min - dev.min) / w) * 100, hi: ((l.max - dev.min) / w) * 100 }
        if (l.speedCap < dev.speedCap) f.axes[a].speed = l.speedCap
        if (l.invert !== dev.invert) f.axes[a].invert = true
      }
      return f
    })
    const out: (FeelPreset | null)[] = slots([])
    const used = new Set<number>()
    ;(old.slots ?? []).slice(0, SLOTS).forEach((id, i) => {
      const k = list.findIndex((p) => p.id === id)
      if (k >= 0 && !used.has(k)) {
        out[i] = converted[k]
        used.add(k)
      }
    })
    // Presets without a key take the first free ones after the old four.
    converted.forEach((f, k) => {
      if (used.has(k)) return
      let at = out.findIndex((x, i) => !x && i >= 4)
      if (at < 0) at = out.indexOf(null)
      if (at >= 0) {
        out[at] = f
        used.add(k)
      }
    })
    d.activeFeel = Math.max(0, out.indexOf(converted[activeIndex]))
    // Starter presets fill the empty keys, so there is something to try.
    const names = new Set(converted.map((c) => c.name.toLowerCase()))
    for (const s of starterFeel()) {
      if (names.has(s.name.toLowerCase()) || s.name === 'Default') continue
      const at = out.indexOf(null)
      if (at >= 0 && at < 6) out[at] = s
    }
    if (!out[d.activeFeel]) out[d.activeFeel] = feel('Default')
    d.feel = out
  }
  const m = old.motion ?? {}
  d.profile.accel = num(m.accel, 0, 50000, 0)
  if (m.curve === 'smooth' || m.smoothing || m.easing || m.micro || m.humanize) {
    const h = num(m.humanize, 0, 100, 0)
    d.smoothing[4] = cleanSmoothing({
      ...RAW,
      name: 'Mine',
      curve: m.curve === 'smooth' ? 'smooth' : 'linear',
      windowMs: num(m.smoothing, 0, 100, 0) * 2.5,
      // Easing covered a share of each stroke; a typical stroke lasts 300 ms.
      turnMs: num(m.easing, 0, 100, 0) * 1.5,
      micro: num(m.micro, 0, 20, 0),
      humanDepth: h / 10
    })
    d.activeSmoothing = 4
  }
  return d
}

/** Fills in anything a hand-edited or older v2 file lacks. */
export function cleanDevice(s: Partial<DeviceSettings>): DeviceSettings {
  const d = defaultDevice()
  const feelList = Array.from({ length: SLOTS }, (_, i) => (s.feel?.[i] ? cleanFeel(s.feel[i]!) : null))
  const smoothList = Array.from({ length: SLOTS }, (_, i) => (s.smoothing?.[i] ? cleanSmoothing(s.smoothing[i]!) : null))
  if (!feelList.some(Boolean)) feelList[0] = feel('Default')
  if (!smoothList.some(Boolean)) smoothList[0] = starterSmoothing()[0]
  const pick = (i: unknown, list: unknown[]): number =>
    typeof i === 'number' && list[i] ? i : list.findIndex(Boolean)
  return {
    version: 2,
    port: s.port ?? null,
    connectOnLaunch: !!s.connectOnLaunch,
    delayMs: num(s.delayMs, -2000, 2000, 0),
    estop: typeof s.estop === 'string' && s.estop ? s.estop : d.estop,
    profile: cleanProfile(s.profile),
    feel: feelList,
    activeFeel: pick(s.activeFeel, feelList),
    smoothing: smoothList,
    activeSmoothing: pick(s.activeSmoothing, smoothList)
  }
}

/** Phase 3 per-video overrides → script fixes. */
export function migrateOverrides(
  o: { delayMs?: number; intensity?: Partial<Record<AxisName, number>>; smoothing?: number; easing?: boolean; humanize?: boolean },
  globalDelay: number
): VideoFixes {
  const f: VideoFixes = {}
  // An override replaced the global delay; a fix adds to it.
  if (typeof o.delayMs === 'number') f.offsetMs = o.delayMs - globalDelay
  if (o.intensity) f.axes = Object.fromEntries(Object.entries(o.intensity).map(([a, v]) => [a, { sensitivity: v }]))
  const s: Partial<SmoothingValues> = {}
  if (typeof o.smoothing === 'number') s.windowMs = o.smoothing * 2.5
  if (o.easing !== undefined) s.turnMs = o.easing ? 75 : 0
  if (o.humanize !== undefined) s.humanDepth = o.humanize ? 5 : 0
  if (Object.keys(s).length) f.smoothing = s
  return cleanFixes(f)
}
