import { app, BrowserWindow, clipboard, dialog, ipcMain, shell } from 'electron'
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import type { AboutInfo, Settings, SettingsPatch } from '../shared/api'
import { device } from './device'
import { loadEngine } from './engine'
import { library } from './library'
import { log, logFile } from './log'
import { player } from './player'
import { discardSettings, saveNow, settings, settingsFile, updateSettings } from './settings'

/** Files an export carries, all in userData. */
const DATA_FILES = ['settings.json', 'fixes.json', 'vr-views.json', 'plays.json']
export const SCALES = [90, 100, 110, 125]

let windowOf: () => BrowserWindow | null = () => null
let onShortcuts: () => void = () => {}

export function applyScale(win: BrowserWindow): void {
  win.webContents.setZoomFactor(settings().ui.scale / 100)
}

function changed(): void {
  windowOf()?.webContents.send('settings:changed', settings())
}

export function patchSettings(c: SettingsPatch): void {
  updateSettings((s) => {
    if (c.ui) s.ui = { ...s.ui, ...c.ui }
    if (c.playback) s.playback = { ...s.playback, ...c.playback }
    if (c.shortcuts) s.shortcuts = { ...c.shortcuts }
  })
  const win = windowOf()
  if (c.ui?.scale && win) applyScale(win)
  if (c.playback) {
    player()?.applyPlayback()
    device()?.applyPlayback()
  }
  if (c.shortcuts) onShortcuts()
  changed()
}

/** ⌘+ / ⌘−: the next interface size up or down; 0 = 100 %. */
export function stepScale(dir: number): void {
  const i = SCALES.indexOf(settings().ui.scale)
  const scale = dir === 0 ? 100 : SCALES[Math.max(0, Math.min(SCALES.length - 1, (i < 0 ? 1 : i) + dir))]
  patchSettings({ ui: { scale } })
}

function about(): AboutInfo {
  const st = device()?.status()
  const l = library()
  const videos = l?.list() ?? []
  const p = player()
  return {
    version: app.getVersion(),
    engine: loadEngine().version(),
    mpv: loadEngine().mpvStatus() ? 'not found' : 'libmpv',
    device: st?.device ? `${st.info.name || st.device}${st.info.tcode ? ` · ${st.info.tcode}` : ''}` : 'Not connected',
    library: `${l?.folders().length ?? 0} folders · ${videos.length} videos · ${videos.filter((v) => v.axes.length).length} with scripts`,
    video: p?.error
      ? p.error
      : `${process.platform === 'darwin' ? 'OpenGL layer' : 'mpv window'} · hardware decoding ${settings().playback.hwdec}`
  }
}

function diagnostics(): string {
  const a = about()
  let tail = ''
  try {
    tail = readFileSync(logFile, 'utf8').split('\n').slice(-120).join('\n')
  } catch {
    tail = '(no log)'
  }
  return [
    `Galaxis Funscriptor ${a.version} · engine ${a.engine} · ${a.mpv}`,
    `${process.platform} ${process.arch} · Electron ${process.versions.electron}`,
    `Device: ${a.device}`,
    `Library: ${a.library}`,
    `Video: ${a.video}`,
    '',
    tail
  ].join('\n')
}

/** Restarts so a replaced settings file takes effect everywhere. */
function restart(): void {
  discardSettings()
  app.relaunch()
  app.quit()
}

function backup(): string {
  const dir = join(app.getPath('userData'), 'backups', new Date().toISOString().replace(/[:.]/g, '-'))
  mkdirSync(dir, { recursive: true })
  for (const f of DATA_FILES) {
    const from = join(app.getPath('userData'), f)
    if (existsSync(from)) copyFileSync(from, join(dir, f))
  }
  return dir
}

export function registerSettings(getWindow: () => BrowserWindow | null, shortcutsChanged: () => void): void {
  windowOf = getWindow
  onShortcuts = shortcutsChanged
  ipcMain.handle('settings:get', (): Settings => settings())
  ipcMain.on('settings:set', (_e, c: SettingsPatch) => patchSettings(c))
  ipcMain.handle('settings:about', () => about())
  ipcMain.handle('settings:diagnostics', () => clipboard.writeText(diagnostics()))
  ipcMain.on('settings:open-folder', (_e, which: 'logs' | 'settings') => {
    if (which === 'logs') void shell.openPath(dirname(logFile))
    else void shell.openPath(app.getPath('userData'))
  })
  ipcMain.handle('settings:export', async (): Promise<string | null> => {
    saveNow()
    const opts: Electron.SaveDialogOptions = { title: 'Export settings', defaultPath: 'Galaxis Funscriptor settings.json' }
    const win = getWindow()
    const r = win ? await dialog.showSaveDialog(win, opts) : await dialog.showSaveDialog(opts)
    if (r.canceled || !r.filePath) return null
    try {
      writeFileSync(r.filePath, JSON.stringify(bundle(), null, 2))
      return 'Exported.'
    } catch (e) {
      return `Couldn't export: ${e instanceof Error ? e.message : String(e)}`
    }
  })
  ipcMain.handle('settings:import', async (): Promise<string | null> => {
    const opts: Electron.OpenDialogOptions = { title: 'Import settings', properties: ['openFile'], filters: [{ name: 'Settings', extensions: ['json'] }] }
    const win = getWindow()
    const r = win ? await dialog.showOpenDialog(win, opts) : await dialog.showOpenDialog(opts)
    if (r.canceled || !r.filePaths[0]) return null
    try {
      const data = JSON.parse(readFileSync(r.filePaths[0], 'utf8')) as { galaxyPlayer?: number; files?: Record<string, unknown> }
      if (data.galaxyPlayer !== 1 || !data.files) return "That isn't a Galaxis Funscriptor settings file."
      saveNow()
      const dir = backup()
      for (const f of DATA_FILES) if (data.files[f]) writeFileSync(join(app.getPath('userData'), f), JSON.stringify(data.files[f], null, 2))
      log.info(`settings imported; previous ones kept in ${dir}`)
      setTimeout(restart, 600)
      return 'Imported. Restarting…'
    } catch (e) {
      return `Couldn't import: ${e instanceof Error ? e.message : String(e)}`
    }
  })
  ipcMain.handle('settings:reset', async (): Promise<void> => {
    const opts: Electron.MessageBoxOptions = {
      type: 'warning',
      message: 'Reset all settings?',
      detail:
        'Appearance, playback, shortcuts, device range and presets go back to defaults, and the app restarts. Script fixes, the library, your videos and script files are kept. A backup is saved in the settings folder.',
      buttons: ['Reset', 'Cancel'],
      defaultId: 1,
      cancelId: 1
    }
    const win = getWindow()
    const r = win ? await dialog.showMessageBox(win, opts) : await dialog.showMessageBox(opts)
    if (r.response !== 0) return
    saveNow()
    log.info(`settings reset; previous ones kept in ${backup()}`)
    writeFileSync(settingsFile(), '{}')
    restart()
  })
}

/** Everything an export holds. */
export function bundle(): { galaxyPlayer: number; version: string; files: Record<string, unknown> } {
  const files: Record<string, unknown> = {}
  for (const f of DATA_FILES) {
    const p = join(app.getPath('userData'), f)
    if (existsSync(p)) files[f] = JSON.parse(readFileSync(p, 'utf8'))
  }
  return { galaxyPlayer: 1, version: app.getVersion(), files }
}
