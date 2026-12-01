import { app } from 'electron'
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import type { DeviceSettings, PlaybackSettings, Settings, UiSettings } from '../shared/api'
import { log } from './log'
import { cleanDevice, defaultDevice, migrateDevice, type OldDevice } from './model'

/** Settings file: Mac ~/Library/Application Support/Galaxis Funscripter/settings.json */
const file = (): string => join(app.getPath('userData'), 'settings.json')

export const DEFAULT_UI: UiSettings = {
  scale: 100,
  look: 'dark',
  canvas: '#3a3a3a',
  info: true,
  thumb: 190,
  transparency: 10,
  tray: 'auto',
  fullscreenControls: 'auto',
  reduceMotion: false,
  heatmap: true,
  library: true,
  studio: true,
  start: 'play'
}

export const DEFAULT_PLAYBACK: PlaybackSettings = {
  resume: true,
  rememberVolume: true,
  onEnd: 'stop',
  seekStep: 10,
  studioStep: '1f',
  hwdec: 'auto',
  vrFov: 100,
  whenPaused: 'centre',
  countIn: 0
}

const defaults = (): Settings => ({
  device: defaultDevice(),
  volume: 100,
  muted: false,
  ui: { ...DEFAULT_UI },
  playback: { ...DEFAULT_PLAYBACK },
  shortcuts: {}
})

let current: Settings | null = null
let timer: NodeJS.Timeout | null = null

export function settings(): Settings {
  if (current) return current
  current = defaults()
  try {
    if (existsSync(file())) {
      const saved = JSON.parse(readFileSync(file(), 'utf8')) as Partial<Settings>
      current = {
        ...current,
        ...saved,
        ui: cleanUi({ ...DEFAULT_UI, ...(saved.ui ?? {}) }),
        playback: { ...DEFAULT_PLAYBACK, ...(saved.playback ?? {}) },
        shortcuts: saved.shortcuts ?? {},
        device: loadDevice(saved.device)
      }
    }
  } catch (e) {
    log.warn('settings file unreadable; using defaults', e)
  }
  return current
}

/** Own colours and themes went away: what they were is dropped. */
function cleanUi(ui: UiSettings & { accent?: string; colours?: unknown; editor?: unknown }): UiSettings {
  const { accent: _a, colours: _c, editor: _e, ...rest } = ui
  return { ...rest, look: ['dark', 'light', 'system'].includes(rest.look) ? rest.look : 'dark' }
}

function loadDevice(d: Partial<DeviceSettings> | undefined): DeviceSettings {
  if (!d) return defaultDevice()
  if (d.version === 2) return cleanDevice(d)
  // Before Phase 5b: keep the old file beside the new one, just in case.
  copyFileSync(file(), join(dirname(file()), 'settings.before-5b.json'))
  log.info('settings moved to the Phase 5b layout (old file kept as settings.before-5b.json)')
  return migrateDevice(d as unknown as OldDevice)
}

/** Changes settings and saves them shortly after (changes from sliders arrive in bursts). */
export function updateSettings(change: (s: Settings) => void): void {
  change(settings())
  if (timer) clearTimeout(timer)
  timer = setTimeout(saveNow, 400)
}

export function saveNow(): void {
  if (timer) clearTimeout(timer)
  timer = null
  if (!current) return
  try {
    mkdirSync(dirname(file()), { recursive: true })
    // Write then rename, so a crash mid-write never leaves a half-written file.
    writeFileSync(file() + '.tmp', JSON.stringify(current, null, 2))
    renameSync(file() + '.tmp', file())
  } catch (e) {
    log.error('could not save settings', e)
  }
}

export const settingsFile = file

/** Stops any pending save, so a replaced settings file isn't overwritten on quit. */
export function discardSettings(): void {
  if (timer) clearTimeout(timer)
  timer = null
  current = null
}
