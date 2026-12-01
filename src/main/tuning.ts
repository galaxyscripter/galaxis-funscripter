import {
  AXES,
  type AxisFixes,
  type AxisLimits,
  type AxisName,
  type DeviceProfile,
  type FeelPreset,
  type LiveState,
  type SmoothingPreset,
  type TuningState,
  type VideoFixes
} from '../shared/api'
import type { MotionEngineHandle } from './engine'
import { entryByPath, loadFixes, sizeOf, storeVersions, versionsFor } from './fixes'
import * as ver from './versions'
import { log } from './log'
import * as m from './model'
import { settings, updateSettings } from './settings'

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b)

/** What a version has, in a word or two. */
function summary(x: ver.Version): string {
  const t = Object.keys(x.tracked ?? {})
  const a = Object.values(x.fixes.axes ?? {}).filter((f) => f && Object.keys(f).length).length
  return t.length ? `${t.length} tracked` : a ? `${a} ax${a === 1 ? 'is' : 'es'} changed` : Object.keys(x.fixes).length ? 'adjusted' : 'as written'
}

/**
 * The four layers, kept in step with the engine: device profile (safety) → script fixes (per
 * video) → feel and smoothing presets → live nudges.
 */
export class Tuning {
  private feelNow: FeelPreset
  private smoothingNow: SmoothingPreset
  private video: m.VideoKey | null = null
  private versions: ver.Versions = ver.noVersions()
  private get fixes(): VideoFixes {
    return ver.current(this.versions)?.fixes ?? {}
  }
  private live: LiveState = { ...m.LIVE_NONE }
  private revision = 0
  /** What the current video has, so sources can be resolved. */
  private have: Record<AxisName, { file: boolean; tracked: boolean }> = {} as never

  constructor(
    private engine: MotionEngineHandle,
    private emit: (t: TuningState) => void
  ) {
    const d = settings().device
    loadFixes(d.delayMs)
    this.feelNow = structuredClone(d.feel[d.activeFeel]!)
    this.smoothingNow = structuredClone(d.smoothing[d.activeSmoothing]!)
    this.applyProfile(0)
    this.applyFeel(0)
    this.applySmoothing(0)
    this.applyFixes()
    this.applyLive()
  }

  // ── Into the engine ───────────────────────────────────────────────────────

  private applyProfile(blendMs: number): void {
    const p = settings().device.profile
    this.engine.setDevice(AXES.map((axis) => ({ axis, ...p.axes[axis] })), blendMs)
    this.engine.setAccel(p.accel)
    this.engine.setSafety(p.startSpeed, p.watchdogMs, p.rateHz)
  }

  private applyFeel(blendMs: number): void {
    this.engine.setFeel(AXES.map((a) => m.feelForEngine(this.feelNow, a)), blendMs)
  }

  private applySmoothing(blendMs: number): void {
    const v = m.effectiveSmoothing(this.smoothingNow, this.fixes)
    this.engine.setShaping(
      {
        curve: v.curve,
        windows: m.windowsForEngine(v),
        turnMs: v.turnMs,
        micro: v.micro,
        humanMs: v.humanMs,
        humanDepth: v.humanDepth,
        soft: v.soft,
        maxSpeed: v.maxSpeed,
        accel: v.accel
      },
      blendMs
    )
  }

  private delay(): number {
    return settings().device.delayMs + (this.fixes.offsetMs ?? 0)
  }

  private applyFixes(): void {
    this.engine.setFixes(AXES.map((a) => m.axisFixForEngine(this.fixes, a)))
    this.engine.setDelay(this.delay())
  }

  /** Chosen sources, resolved against what this video really has. */
  sources(): Record<AxisName, ReturnType<typeof m.sourceOf>> {
    if (this.override) return this.override
    return Object.fromEntries(
      AXES.map((a) => [a, m.sourceOf(this.fixes, a, this.have[a] ?? { file: false, tracked: false })])
    ) as Record<AxisName, ReturnType<typeof m.sourceOf>>
  }

  private applySources(): void {
    const src = this.sources()
    this.engine.setSources(AXES.map((a) => src[a]), m.rulesFor(this.fixes, src), (this.fixes.gapS ?? 10) * 1000)
    this.onSources?.()
  }

  /** Studio decides what plays for now; nothing is stored. */
  private override: Record<AxisName, ReturnType<typeof m.sourceOf>> | null = null

  /** The points that play are others now, though nothing was set. */
  renewed(): void {
    this.changed()
  }

  /** What plays now, with these axes switched off. */
  without(off: AxisName[]): Record<AxisName, ReturnType<typeof m.sourceOf>> {
    const o = this.override
    this.override = null
    const now = this.sources()
    this.override = o
    return Object.fromEntries(AXES.map((a) => [a, off.includes(a) ? 'off' : now[a]])) as Record<AxisName, ReturnType<typeof m.sourceOf>>
  }

  setOverride(o: Record<AxisName, ReturnType<typeof m.sourceOf>> | null): void {
    if (same(o, this.override)) return
    this.override = o
    this.applySources()
    this.changed()
  }

  /** Called after the axes that play may have changed. */
  onSources: (() => void) | null = null

  private applyLive(): void {
    this.engine.setNudge(m.liveForEngine(this.live))
  }

  state(): TuningState {
    const d = settings().device
    return {
      device: d.profile,
      feel: d.feel,
      activeFeel: d.activeFeel,
      feelNow: this.feelNow,
      feelDirty: !same(this.feelNow, d.feel[d.activeFeel]),
      smoothing: d.smoothing,
      activeSmoothing: d.activeSmoothing,
      smoothingNow: this.smoothingNow,
      smoothingDirty: !same(this.smoothingNow, d.smoothing[d.activeSmoothing]),
      delayMs: d.delayMs,
      connectOnLaunch: d.connectOnLaunch,
      video: this.video?.path ?? null,
      fixes: this.fixes,
      hasFixes: Object.keys(this.fixes).length > 0,
      versions: this.versions.list.map((x) => (x ? { name: x.name, axes: summary(x) } : null)),
      version: this.versions.active,
      live: this.live,
      effectiveDelayMs: this.delay(),
      ranges: this.engine.ranges(),
      revision: this.revision
    }
  }

  private settle: NodeJS.Timeout | null = null
  changed(motion = true): void {
    if (motion) this.revision++
    this.emit(this.state())
    // Ranges blend in; send where they end up too.
    if (this.settle) clearTimeout(this.settle)
    if (motion) this.settle = setTimeout(() => this.emit(this.state()), settings().device.profile.blendMs + 150)
  }

  // ── Device profile ────────────────────────────────────────────────────────

  setProfile(c: Partial<DeviceProfile>): void {
    updateSettings((s) => {
      const p = s.device.profile
      const axes = c.axes ? (Object.fromEntries(AXES.map((a) => [a, { ...p.axes[a], ...(c.axes![a] ?? {}) }])) as Record<AxisName, AxisLimits>) : p.axes
      s.device.profile = m.cleanProfile({ ...p, ...c, axes })
    })
    this.applyProfile(300)
    this.changed()
  }

  restoreProfile(): void {
    updateSettings((s) => (s.device.profile = m.defaultProfile()))
    this.applyProfile(500)
    this.changed()
  }

  setDelay(ms: number): void {
    if (!Number.isFinite(ms)) return
    updateSettings((s) => (s.device.delayMs = Math.max(-2000, Math.min(2000, Math.round(ms)))))
    this.applyFixes()
    this.changed()
  }

  setConnectOnLaunch(on: boolean): void {
    updateSettings((s) => (s.device.connectOnLaunch = on))
    this.changed(false)
  }

  // ── Feel presets ──────────────────────────────────────────────────────────

  private blend(): number {
    return settings().device.profile.blendMs
  }

  selectFeel(slot: number): void {
    const p = settings().device.feel[slot]
    if (!p) return
    // Unsaved edits to the preset being left are dropped, as in any editor without Save.
    this.feelNow = structuredClone(p)
    updateSettings((s) => (s.device.activeFeel = slot))
    this.applyFeel(this.blend())
    log.info(`feel preset: ${p.name}`)
    this.changed()
  }

  editFeel(c: Partial<FeelPreset>): void {
    const name = c.name?.trim()
    this.feelNow = m.cleanFeel({ ...this.feelNow, ...c, name: name || this.feelNow.name, axes: { ...this.feelNow.axes, ...(c.axes ?? {}) } })
    // A new name is kept at once; it isn't part of how the preset feels.
    if (name) updateSettings((s) => (s.device.feel[s.device.activeFeel]!.name = this.feelNow.name))
    this.applyFeel(120)
    this.changed()
  }

  saveFeel(): void {
    updateSettings((s) => (s.device.feel[s.device.activeFeel] = structuredClone(this.feelNow)))
    this.changed(false)
  }

  private addFeel(p: FeelPreset, slot?: number): boolean {
    const at = slot ?? settings().device.feel.indexOf(null)
    if (at < 0 || at >= m.SLOTS || settings().device.feel[at]) return false
    updateSettings((s) => (s.device.feel[at] = m.cleanFeel(p)))
    this.selectFeel(at)
    return true
  }

  duplicateFeel(): void {
    this.addFeel({ ...structuredClone(this.feelNow), name: `${this.feelNow.name} copy` })
  }

  createFeel(slot: number): void {
    this.addFeel(m.feel(`Preset ${slot + 1}`), slot)
  }

  deleteFeel(slot: number): void {
    const d = settings().device
    if (!d.feel[slot] || d.feel.filter(Boolean).length <= 1) return
    updateSettings((s) => (s.device.feel[slot] = null))
    if (d.activeFeel === slot) this.selectFeel(d.feel.findIndex((p, i) => p && i !== slot))
    else this.changed(false)
  }

  // ── Smoothing presets ─────────────────────────────────────────────────────

  selectSmoothing(slot: number): void {
    const p = settings().device.smoothing[slot]
    if (!p) return
    this.smoothingNow = structuredClone(p)
    updateSettings((s) => (s.device.activeSmoothing = slot))
    this.applySmoothing(this.blend())
    log.info(`smoothing preset: ${p.name}`)
    this.changed()
  }

  editSmoothing(c: Partial<SmoothingPreset>): void {
    const name = c.name?.trim()
    this.smoothingNow = m.cleanSmoothing({ ...this.smoothingNow, ...c, name: name || this.smoothingNow.name })
    if (name) updateSettings((s) => (s.device.smoothing[s.device.activeSmoothing]!.name = this.smoothingNow.name))
    this.applySmoothing(200)
    this.changed()
  }

  saveSmoothing(): void {
    updateSettings((s) => (s.device.smoothing[s.device.activeSmoothing] = structuredClone(this.smoothingNow)))
    this.changed(false)
  }

  private addSmoothing(p: SmoothingPreset, slot?: number): void {
    const at = slot ?? settings().device.smoothing.indexOf(null)
    if (at < 0 || at >= m.SLOTS || settings().device.smoothing[at]) return
    updateSettings((s) => (s.device.smoothing[at] = m.cleanSmoothing(p)))
    this.selectSmoothing(at)
  }

  duplicateSmoothing(): void {
    this.addSmoothing({ ...structuredClone(this.smoothingNow), name: `${this.smoothingNow.name} copy` })
  }

  createSmoothing(slot: number): void {
    this.addSmoothing({ ...structuredClone(this.smoothingNow), name: `Smoothing ${slot + 1}` }, slot)
  }

  deleteSmoothing(slot: number): void {
    const d = settings().device
    if (!d.smoothing[slot] || d.smoothing.filter(Boolean).length <= 1) return
    updateSettings((s) => (s.device.smoothing[slot] = null))
    if (d.activeSmoothing === slot) this.selectSmoothing(d.smoothing.findIndex((p, i) => p && i !== slot))
    else this.changed(false)
  }

  // ── Script fixes ──────────────────────────────────────────────────────────

  /** A new video: its fixes come into force. */
  loadVideo(path: string): void {
    this.video = { path, size: sizeOf(path), durationMs: 0 }
    this.versions = versionsFor(this.video)
    if (Object.keys(this.fixes).length) log.info(`script fixes: ${JSON.stringify(this.fixes)}`)
    this.applySmoothing(0)
    this.applyFixes()
  }

  /** What scripts the video has; call after the engine loaded them. */
  setHave(file: AxisName[], tracked: AxisName[]): void {
    this.have = Object.fromEntries(AXES.map((a) => [a, { file: file.includes(a), tracked: tracked.includes(a) }])) as typeof this.have
    this.applySources()
    this.changed()
  }

  /** The player found out how long the video is: a renamed file can now be recognised for sure. */
  setDuration(ms: number): void {
    if (!this.video || this.video.durationMs || ms <= 0) return
    this.video.durationMs = Math.round(ms)
    const found = versionsFor(this.video)
    if (!same(found, this.versions)) {
      this.versions = found
      this.onVersion?.()
      this.refresh(true)
    } else if (found.list.some(Boolean)) storeVersions(this.video, found)
  }

  // ── Script versions ───────────────────────────────────────────────────────

  /** Another version is in force: its tracked axes come along. */
  onVersion: (() => void) | null = null

  private useVersions(v: ver.Versions | null): boolean {
    if (!v || !this.video) return false
    const other = v.active !== this.versions.active
    this.versions = v
    storeVersions(this.video, v)
    if (other) log.info(`script version: ${ver.current(v)?.name ?? 'Original'}`)
    this.onVersion?.()
    this.refresh(true)
    return true
  }

  selectVersion(slot: number): void {
    this.useVersions(ver.select(this.versions, Math.trunc(slot)))
  }

  addVersion(slot?: number, name?: string): boolean {
    return this.useVersions(ver.add(this.versions, name, undefined, slot))
  }

  renameVersion(slot: number, name: string): void {
    this.useVersions(ver.rename(this.versions, Math.trunc(slot), name))
  }

  deleteVersion(slot: number): void {
    this.useVersions(ver.remove(this.versions, Math.trunc(slot)))
  }

  /** Tracked axes kept in the version in force. */
  get tracked(): NonNullable<ver.Version['tracked']> {
    return ver.current(this.versions)?.tracked ?? {}
  }

  setTrackedAxes(t: NonNullable<ver.Version['tracked']>): void {
    const none = !Object.keys(t).length
    if (none && !ver.current(this.versions)) return
    if (this.video) storeVersions(this.video, (this.versions = ver.edit(this.versions, (x) => ({ ...x, tracked: none ? undefined : t }))))
  }

  private refresh(sources: boolean): void {
    this.applySmoothing(300)
    this.applyFixes()
    if (sources) this.applySources()
    this.changed()
  }

  private put(next: VideoFixes): void {
    if (!this.video) return
    const clean = m.cleanFixes(next)
    if (!ver.current(this.versions) && !Object.keys(clean).length) return
    this.versions = ver.edit(this.versions, (x) => ({ ...x, fixes: clean }))
    storeVersions(this.video, this.versions)
    this.refresh(true)
  }

  setFixes(c: Partial<VideoFixes>): void {
    this.put({ ...this.fixes, ...c })
  }

  setAxisFix(axis: AxisName, c: Partial<AxisFixes>): void {
    if (!AXES.includes(axis)) return
    this.put({ ...this.fixes, axes: { ...this.fixes.axes, [axis]: { ...this.fixes.axes?.[axis], ...c } } })
  }

  resetFixes(): void {
    this.put({})
  }

  copyFixesFrom(path: string): void {
    const f = entryByPath(path)
    if (f) this.put(f)
  }

  get current(): VideoFixes {
    return this.fixes
  }

  get key(): m.VideoKey | null {
    return this.video
  }

  // ── Live nudges ───────────────────────────────────────────────────────────

  nudge(what: 'length' | 'depth' | 'smooth', steps: number): void {
    if (!Number.isFinite(steps)) return
    this.live = m.nudged(this.live, what, steps)
    this.applyLive()
    this.changed()
  }

  edge(on: boolean): void {
    if (this.live.edge === on) return
    this.live = { ...this.live, edge: on }
    this.applyLive()
    this.changed()
  }

  resetLive(): void {
    this.live = { ...m.LIVE_NONE }
    this.applyLive()
    this.engine.setMotionPaused(false)
    this.changed()
  }

  saveLive(): string | null {
    const p = m.bakeLive({ ...structuredClone(this.feelNow), name: `${this.feelNow.name} live` }, this.live)
    if (!this.addFeel(p)) return null
    // The preset has them now; smoothness stays a nudge (it belongs to smoothing presets).
    this.live = { ...this.live, length: 100, depth: 0 }
    this.applyLive()
    this.changed()
    return p.name
  }
}
