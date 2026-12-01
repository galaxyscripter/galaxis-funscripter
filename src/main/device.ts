import { app, BrowserWindow, globalShortcut, ipcMain } from 'electron'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  AXES,
  SIMULATED_PORT,
  type AxisFixes,
  type AxisInfo,
  type AxisLimits,
  type AxisName,
  type DevicePhase,
  type DeviceProfile,
  type DeviceStatus,
  type FeelPreset,
  type ScriptsInfo,
  type SmoothingPreset,
  type VideoFixes
} from '../shared/api'
import { loadEngine, type MotionEngineHandle } from './engine'
import { clearFixes, fixedVideos, saveFixesNow } from './fixes'
import { log } from './log'
import { ESTOP_FALLBACK } from './model'
import { settings, updateSettings } from './settings'
import { Studio } from './studio'
import { notePlay } from './videoinfo'
import { Tuning } from './tuning'
import type { WindowPlayer } from './player'

/** Owns the motion engine: device connection, scripts, limits, and the e-stop. */
export class DeviceController {
  readonly engine: MotionEngineHandle
  private connecting = false
  private timer: NodeJS.Timeout
  private lastPhase: DevicePhase = 'disconnected'
  readonly tuning: Tuning
  readonly studio: Studio
  private scripts: ScriptsInfo | null = null
  constructor(
    private win: BrowserWindow,
    private player: WindowPlayer
  ) {
    const native = loadEngine()
    this.engine = new native.MotionEngine(player.player ?? undefined)

    // The device profile, presets and delay go into the engine.
    this.tuning = new Tuning(this.engine, (t) => {
      if (!this.win.isDestroyed()) this.win.webContents.send('device:tuning', t)
    })

    this.applyPlayback()
    this.studio = new Studio(this.win, this, player)
    this.tuning.onSources = () => this.sendScripts()
    this.tuning.onVersion = () => {
      this.studio.versionChanged()
      this.refreshTracked()
    }
    player.onDuration = (ms) => this.tuning.setDuration(ms)
    player.onLoad = (path) => {
      notePlay(path)
      this.tuning.loadVideo(path)
      this.loadScripts(path)
    }
    this.timer = setInterval(() => this.push(), 66)
    win.on('close', () => this.dispose())
  }

  async connect(port: string): Promise<string | null> {
    if (this.connecting) return 'Already connecting'
    this.connecting = true
    this.push()
    try {
      if (port === SIMULATED_PORT) {
        this.engine.connectSimulated(join(app.getPath('logs'), 'simulated-device.log'))
      } else {
        await this.engine.connectSerial(port, join(app.getPath('logs'), 'sr6.log'))
      }
      log.info(`connected to ${port}`)
      updateSettings((s) => (s.device.port = port))
      return null
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      log.warn(`connect to ${port} failed: ${msg}`)
      return msg
    } finally {
      this.connecting = false
      this.push()
    }
  }

  /** Playback settings the engine needs. */
  applyPlayback(): void {
    const p = settings().playback
    this.engine.setPlayback(p.whenPaused === 'hold', p.countIn * 1000)
  }

  estop(): void {
    this.engine.estop()
    this.player.command({ kind: 'pause' })
    this.push()
  }


  private loadScripts(video: string): void {
    const r = this.engine.loadScriptsFor(video)
    const info: ScriptsInfo = {
      video,
      scripts: r.scripts.map((x) => ({ ...x, axis: x.axis as AxisName })),
      errors: r.errors
    }
    const axes = info.scripts.map((x) => x.axis).join(', ') || 'none'
    log.info(`scripts for ${video}: ${axes}${r.errors.length ? ` (errors: ${r.errors.join('; ')})` : ''}`)
    this.scripts = info
    this.studio.loadVideo(video)
    this.refreshTracked()
  }

  /** Axes tracked in Studio and kept for this video. */
  trackedAxes(): AxisName[] {
    return this.studio.keptAxes()
  }

  /** The video has a script of its own for this axis (a separate file, or inside a combined one). */
  hasScript(a: AxisName): boolean {
    return !!this.scripts?.scripts.some((s) => s.axis === a)
  }

  /** What an axis plays in the version in force, flat (at, pos, …). */
  pointsOf(a: AxisName): number[] {
    const src = this.tuning.sources()[a]
    if (src === 'tracked') return (this.tuning.tracked as Partial<Record<AxisName, number[]>>)[a] ?? []
    return src === 'file' ? this.engine.scriptPoints(a) : []
  }

  /** Writes the tracked and generated axes of the version in force beside the video, as copies. */
  exportVersion(): { files: string[]; error: string | null } {
    const video = this.scripts?.video
    if (!video) return { files: [], error: 'No video open' }
    const st = this.tuning.state()
    const name = st.version ? st.versions[st.version - 1]!.name : 'Original'
    const base = `${video.replace(/\.[^.]+$/, '')} (${name.replace(/[\\/:*?"<>|]/g, '-')})`
    const files: string[] = []
    try {
      for (const a of AXES) {
        const p = this.pointsOf(a)
        if (p.length < 4) continue
        const actions = Array.from({ length: p.length >> 1 }, (_, i) => ({ at: Math.round(p[i * 2]), pos: Math.round(p[i * 2 + 1]) }))
        const file = `${base}${a === 'stroke' ? '' : `.${a === 'vibe' ? 'vib' : a}`}.funscript`
        writeFileSync(file, JSON.stringify({ version: '1.0', inverted: false, range: 100, actions }), { flag: 'wx' })
        files.push(file)
      }
      log.info(`exported version ${name}: ${files.length} files`)
      return { files, error: files.length ? null : 'Nothing to export in this version' }
    } catch (e) {
      const code = (e as NodeJS.ErrnoException).code
      return { files, error: code === 'EEXIST' ? 'A file with that name is already there. Rename the version first.' : e instanceof Error ? e.message : String(e) }
    }
  }

  /** The kept tracked axes changed. */
  refreshTracked(): void {
    if (!this.scripts) return
    this.tuning.setHave(
      this.scripts.scripts.map((x) => x.axis),
      this.trackedAxes()
    )
  }

  /** Scripts as they play: each axis with the source its fixes choose. */
  private sendScripts(): void {
    if (!this.scripts || this.win.isDestroyed()) return
    const playing = this.engine.status().scriptAxes as AxisName[]
    const src = this.tuning.sources()
    const info: ScriptsInfo = {
      ...this.scripts,
      scripts: playing.map((axis) => {
        const own = this.scripts!.scripts.find((s) => s.axis === axis)
        return src[axis] === 'file' && own ? own : { axis, file: src[axis], actions: 0, durationMs: 0, generated: true }
      })
    }
    this.win.webContents.send('player:scripts', info)
  }

  axisInfo(): AxisInfo[] {
    const gaps = this.engine.gaps()
    const gen = this.engine.generated()
    const tracked = this.trackedAxes()
    return AXES.map((axis) => {
      const g = gaps.find((x) => x.axis === axis)
      const e = gen.find((x) => x.axis === axis)
      return {
        axis,
        file: this.scripts?.scripts.find((s) => s.axis === axis)?.file ?? null,
        tracked: tracked.includes(axis),
        gaps: g?.count ?? 0,
        gapMs: g?.ms ?? 0,
        exportPath: e?.path ?? null,
        exportExists: e?.exists ?? false
      }
    })
  }

  exportGenerated(): { files: string[]; error: string | null } {
    if (!this.scripts) return { files: [], error: 'No video open' }
    try {
      const files = this.engine.exportGenerated(1)
      log.info(`exported generated axes: ${files.join(', ')}`)
      // The exported files are now the video's own scripts; nothing is generated any more.
      const f = this.tuning.current
      const axes = { ...f.axes }
      for (const a of AXES) if (axes[a]?.source === 'generated') axes[a] = { ...axes[a], source: undefined }
      const fill = Object.fromEntries(Object.entries(f.fill ?? {}).map(([a, r]) => [a, { ...r!, on: false }]))
      const video = this.scripts.video
      this.tuning.setFixes({ axes, fill })
      this.loadScripts(video)
      return { files, error: null }
    } catch (e) {
      log.error('export failed', e)
      return { files: [], error: e instanceof Error ? e.message : String(e) }
    }
  }

  status(): DeviceStatus {
    const s = this.engine.status()
    const limits = Object.fromEntries(
      s.limits.map((l) => [l.axis, { min: l.min, max: l.max, speedCap: l.speedCap, invert: l.invert }])
    ) as Record<AxisName, AxisLimits>
    return {
      phase: s.phase as DevicePhase,
      device: s.device ?? null,
      info: { ...s.info, axes: s.info.axes.filter((a): a is AxisName => (AXES as readonly string[]).includes(a)) },
      armed: s.armed,
      positions: s.positions,
      linesSent: s.linesSent,
      lastLine: s.lastLine,
      error: s.error ?? null,
      stalls: s.stalls,
      delayMs: s.delayMs,
      limits,
      motionPaused: s.motionPaused,
      countInLeft: s.countInLeft,
      scriptAxes: s.scriptAxes as AxisName[],
      connecting: this.connecting,
      estopShortcut: settings().device.estop
    }
  }

  private push(): void {
    for (const line of this.engine.drainLog()) {
      if (line.level === 'error') log.error(line.message)
      else if (line.level === 'warn') log.warn(line.message)
      else log.info(line.message)
    }
    if (this.win.isDestroyed()) return
    const st = this.status()
    if (st.phase !== this.lastPhase) {
      log.info(`device: ${this.lastPhase} → ${st.phase}`)
      this.lastPhase = st.phase
    }
    this.win.webContents.send('device:status', st)
  }

  dispose(): void {
    clearInterval(this.timer)
    this.studio.dispose()
    // Stop motion before the window (and the video it follows) goes away.
    this.engine.disconnect()
    saveFixesNow()
  }
}

let current: DeviceController | null = null

export function attachDevice(win: BrowserWindow, player: WindowPlayer): DeviceController {
  current = new DeviceController(win, player)
  return current
}

export function estopAll(): void {
  current?.estop()
}

export function registerDeviceIpc(): void {
  ipcMain.handle('device:ports', () => loadEngine().listPorts())
  ipcMain.handle('device:connect', (_e, port: string) => current?.connect(port) ?? 'No window')
  ipcMain.on('device:disconnect', () => current?.engine.disconnect())
  ipcMain.on('device:estop', () => estopAll())
  const t = (): Tuning | undefined => current?.tuning
  ipcMain.on('device:profile', (_e, c: Partial<DeviceProfile>) => t()?.setProfile(c))
  ipcMain.on('device:restore-profile', () => t()?.restoreProfile())
  ipcMain.on('device:delay', (_e, ms: number) => t()?.setDelay(ms))
  ipcMain.on('device:connect-on-launch', (_e, on: boolean) => t()?.setConnectOnLaunch(!!on))
  ipcMain.handle('device:set-estop', (_e, a: string) => setEstopShortcut(a))
  ipcMain.handle('device:tuning', () => t()?.state() ?? null)
  ipcMain.on('version:select', (_e, s: number) => t()?.selectVersion(Number(s)))
  ipcMain.on('version:add', (_e, s?: number, n?: string) => t()?.addVersion(s ? Number(s) : undefined, n))
  ipcMain.on('version:rename', (_e, s: number, n: string) => t()?.renameVersion(Number(s), String(n)))
  ipcMain.on('version:delete', (_e, s: number) => t()?.deleteVersion(Number(s)))
  ipcMain.handle('version:export', () => current?.exportVersion() ?? { files: [], error: 'No window' })
  ipcMain.on('feel:select', (_e, slot: number) => t()?.selectFeel(slot))
  ipcMain.on('feel:edit', (_e, c: Partial<FeelPreset>) => t()?.editFeel(c))
  ipcMain.on('feel:save', () => t()?.saveFeel())
  ipcMain.on('feel:duplicate', () => t()?.duplicateFeel())
  ipcMain.on('feel:create', (_e, slot: number) => t()?.createFeel(slot))
  ipcMain.on('feel:delete', (_e, slot: number) => t()?.deleteFeel(slot))
  ipcMain.on('smoothing:select', (_e, slot: number) => t()?.selectSmoothing(slot))
  ipcMain.on('smoothing:edit', (_e, c: Partial<SmoothingPreset>) => t()?.editSmoothing(c))
  ipcMain.on('smoothing:save', () => t()?.saveSmoothing())
  ipcMain.on('smoothing:duplicate', () => t()?.duplicateSmoothing())
  ipcMain.on('smoothing:create', (_e, slot: number) => t()?.createSmoothing(slot))
  ipcMain.on('smoothing:delete', (_e, slot: number) => t()?.deleteSmoothing(slot))
  ipcMain.on('fixes:set', (_e, c: Partial<VideoFixes>) => t()?.setFixes(c))
  ipcMain.on('fixes:axis', (_e, axis: AxisName, c: Partial<AxisFixes>) => t()?.setAxisFix(axis, c))
  ipcMain.on('fixes:reset', () => t()?.resetFixes())
  ipcMain.on('fixes:copy', (_e, path: string) => t()?.copyFixesFrom(path))
  ipcMain.handle('fixes:list', () => fixedVideos())
  ipcMain.handle('fixes:axis-info', () => current?.axisInfo() ?? [])
  ipcMain.handle('fixes:export', () => current?.exportGenerated() ?? { files: [], error: 'No window' })
  ipcMain.on('live:nudge', (_e, what: 'length' | 'depth' | 'smooth', steps: number) => t()?.nudge(what, steps))
  ipcMain.on('live:edge', (_e, on: boolean) => t()?.edge(!!on))
  ipcMain.on('live:reset', () => t()?.resetLive())
  ipcMain.handle('live:save', () => t()?.saveLive() ?? null)
  ipcMain.handle('device:compare', (_e, axis: AxisName, from: number, to: number, points: number) =>
    current?.engine.compare(axis, from, to, Math.min(2000, Math.max(2, Math.round(points)))) ?? null
  )
  ipcMain.handle('device:preview', (_e, from: number, to: number, points: number) =>
    current?.engine.preview(from, to, Math.min(2000, Math.max(2, Math.round(points)))) ?? []
  )
  ipcMain.handle('device:raw', () => (current ? AXES.map((axis) => ({ axis, points: current!.engine.rawPoints(axis) })).filter((x) => x.points.length) : []))
  ipcMain.on('device:test', (_e, axis: AxisName, position: number | null) => current?.engine.testAxis(axis, position))
  ipcMain.on('device:motion-paused', (_e, on: boolean) => current?.engine.setMotionPaused(!!on))
  ipcMain.handle('device:heatmap', (_e, ms: number, bins: number) => current?.engine.heatmap(ms, bins) ?? [])
  ipcMain.handle('device:settings', () => settings())
}

/** The e-stop works even when another app is in front. The fallback key always works too. */
export function registerEstopShortcut(): void {
  const hit = (): void => {
    log.warn('e-stop shortcut')
    estopAll()
  }
  for (const key of new Set([settings().device.estop, ESTOP_FALLBACK])) {
    let ok = false
    try {
      ok = globalShortcut.register(key, hit)
    } catch {
      ok = false
    }
    if (!ok) log.error(`couldn't register the e-stop shortcut ${key} (another app has it?)`)
  }
}

/** Changes the e-stop key. The old one stays until the new one is known to work. */
function setEstopShortcut(a: string): string | null {
  const old = settings().device.estop
  if (a === old) return null
  if (!/^(Command|Control|CommandOrControl|Alt|Shift|Super)\+/.test(a)) return 'Use at least one of ⌘ ⌃ ⌥ ⇧ with it, so it can\'t be pressed by accident while typing.'
  const taken = `${a.replace(/\+/g, ' ')} is already used by another app.`
  try {
    if (a !== ESTOP_FALLBACK && !globalShortcut.register(a, () => estopAll())) return taken
  } catch {
    return "That key can't be used."
  }
  if (old !== ESTOP_FALLBACK) globalShortcut.unregister(old)
  updateSettings((s) => (s.device.estop = a))
  log.info(`e-stop shortcut: ${a}`)
  return null
}

app.on('will-quit', () => globalShortcut.unregisterAll())

export function device(): DeviceController | null {
  return current
}

/** Library card → Reset script fixes: live if that video is open. */
export function resetFixesOf(path: string): void {
  if (current?.tuning.key?.path === path) current.tuning.resetFixes()
  else clearFixes(path)
}

/** Feel presets from the menu. */
export function selectPresetSlot(slot: number): void {
  current?.tuning.selectFeel(slot - 1)
}

/** Connect on launch: the last port, if it is still there. */
export async function connectOnLaunch(): Promise<void> {
  const d = settings().device
  if (!current || !d.connectOnLaunch || !d.port) return
  if (d.port !== SIMULATED_PORT && !loadEngine().listPorts().some((p) => p.name === d.port)) {
    log.info(`connect on launch: ${d.port} isn't there`)
    return
  }
  await current.connect(d.port)
}
