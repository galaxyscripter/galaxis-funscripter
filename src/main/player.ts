import { BrowserWindow, ipcMain } from 'electron'
import type { PlayerCommand, PlayerState, VideoRect, VrFormat, VrView } from '../shared/api'
import { loadEngine, type VideoPlayerHandle } from './engine'
import { ResumeTracker, resumeAt } from './library'
import { log } from './log'
import { settings, updateSettings } from './settings'
import { VrController } from './vr'

/** Owns the embedded mpv player for one window and relays its state to the UI. */
export class WindowPlayer {
  player: VideoPlayerHandle | null
  readonly error: string | null
  private timer: NodeJS.Timeout | null = null
  /** Called after a file is opened (the device controller loads its scripts). */
  onLoad: ((path: string) => void) | null = null
  /** The length of the file just opened became known (ms). */
  onDuration: ((ms: number) => void) | null = null
  private durationSent: string | null = null
  private resume = new ResumeTracker()
  readonly vr: VrController | null = null

  constructor(private win: BrowserWindow) {
    const engine = loadEngine()
    let player: VideoPlayerHandle | null = null
    let error = engine.mpvStatus()
    if (!error) {
      try {
        player = new engine.VideoPlayer(win.getNativeWindowHandle())
      } catch (e) {
        error = e instanceof Error ? e.message : String(e)
      }
    }
    if (error) log.error(`video player unavailable: ${error}`)
    this.player = player
    this.error = error
    if (error) player = null
    if (player) {
      const keep = settings().playback.rememberVolume
      player.setVolume(keep ? settings().volume : 100)
      player.setMuted(keep && settings().muted)
      this.applyPlayback()
      this.vr = new VrController(player, (s) => {
        if (!win.isDestroyed()) win.webContents.send('player:vr', s)
      })
    }

    // ~20 updates a second is plenty for the timeline; device timing never goes through here.
    this.timer = setInterval(() => this.push(), 50)
    // Stop mpv while the window (and the view it draws into) still exists.
    win.on('close', () => this.dispose())
  }

  /** Hardware decoding from Settings → Playback. */
  applyPlayback(): void {
    const mode = settings().playback.hwdec
    this.player?.setProperty('hwdec', mode === 'off' ? 'no' : mode === 'on' ? 'auto' : 'auto-safe')
  }

  state(): PlayerState {
    if (!this.player) return { ...EMPTY, unavailable: this.error }
    const s = this.player.state()
    return { ...s, path: s.path ?? null, error: s.error ?? null, unavailable: null }
  }

  command(c: PlayerCommand): void {
    const p = this.player
    if (!p) return
    switch (c.kind) {
      case 'load':
      {
        // Save where the current video stopped before switching.
        this.resume.flush()
        const start = c.fromStart || !settings().playback.resume ? 0 : resumeAt(c.path)
        log.info(`open ${c.path}${start ? ` at ${start.toFixed(1)} s` : ''}`)
        this.durationSent = null
        p.load(c.path, start)
        this.vr?.load(c.path)
        this.onLoad?.(c.path)
        if (start) this.win.webContents.send('player:resumed', { path: c.path, seconds: start })
        break
      }
      case 'play':
        p.play()
        break
      case 'pause':
        p.pause()
        break
      case 'toggle':
        if (p.state().paused) p.play()
        else p.pause()
        break
      case 'seek':
        p.seek(Math.max(0, c.seconds))
        break
      case 'seekBy':
        p.seekBy(c.seconds)
        break
      case 'volume':
        p.setVolume(c.volume)
        updateSettings((s) => (s.volume = Math.max(0, Math.min(100, c.volume))))
        break
      case 'speed':
        p.setProperty('speed', String(Math.min(4, Math.max(0.1, Number(c.speed) || 1))))
        break
      case 'canvas':
        if (/^#[0-9a-f]{6}$/i.test(c.colour)) p.setProperty('background-color', c.colour)
        break
      case 'zoom': {
        const n = (v: number, lo: number, hi: number, d: number): number => (Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d)
        p.setProperty('video-zoom', String(Math.log2(n(c.k, 0.1, 16, 1))))
        p.setProperty('video-pan-x', String(n(c.x, -3, 3, 0)))
        p.setProperty('video-pan-y', String(n(c.y, -3, 3, 0)))
        break
      }
      case 'mute':
        p.setMuted(c.muted)
        updateSettings((s) => (s.muted = c.muted))
        break
    }
  }

  setRect(r: VideoRect): void {
    // The page measures in CSS pixels; the native view needs window points (interface size).
    const z = this.win.isDestroyed() ? 1 : this.win.webContents.getZoomFactor()
    this.player?.setRect(r.x * z, r.y * z, r.width * z, r.height * z, r.visible)
    this.vr?.setAspect(r.width, r.height)
  }

  private push(): void {
    if (this.win.isDestroyed()) return
    for (const line of this.player?.drainLog() ?? []) {
      if (line.level === 'error' || line.level === 'fatal') log.error(line.message)
      else if (line.level === 'warn') log.warn(line.message)
      else log.info(line.message)
    }
    const st = this.state()
    this.resume.update(st)
    if (st.loaded && st.path && st.duration > 0 && this.durationSent !== st.path) {
      this.durationSent = st.path
      this.onDuration?.(st.duration * 1000)
    }
    if (st.loaded) this.vr?.size(st.width, st.height)
    this.win.webContents.send('player:state', st)
  }

  dispose(): void {
    this.resume.flush()
    if (this.timer) clearInterval(this.timer)
    this.timer = null
    this.player?.destroy()
    this.player = null
  }
}

const EMPTY: PlayerState = {
  path: null,
  loaded: false,
  paused: true,
  buffering: false,
  seeking: false,
  ended: false,
  time: 0,
  duration: 0,
  volume: 100,
  muted: false,
  width: 0,
  height: 0,
  error: null,
  unavailable: null
}

/** Where the video goes in the page. */
let place: VideoRect | null = null
let current: WindowPlayer | null = null

export function player(): WindowPlayer | null {
  return current
}

export function attachPlayer(win: BrowserWindow): WindowPlayer {
  current = new WindowPlayer(win)
  // The page may have said it before there was a player, and only says it again when it changes.
  if (place) current.setRect(place)
  return current
}

export function registerPlayerIpc(): void {
  ipcMain.on('player:rect', (_e, r: VideoRect) => ((place = r), current?.setRect(r)))
  ipcMain.on('player:command', (_e, c: PlayerCommand) => current?.command(c))
  ipcMain.handle('player:state', () => current?.state() ?? EMPTY)
  ipcMain.handle('player:vr', () => current?.vr?.current() ?? null)
  ipcMain.on('player:vr-view', (_e, v: Partial<VrView>) => current?.vr?.setView(v))
  ipcMain.on('player:vr-reset', () => current?.vr?.resetView())
  ipcMain.on('player:vr-format', (_e, f: VrFormat | null | 'auto') => current?.vr?.setFormat(f === 'auto' ? undefined : f))
}
