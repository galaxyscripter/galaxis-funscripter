import { app, BrowserWindow, dialog, ipcMain, net, protocol, shell } from 'electron'
import { basename, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { LibraryFolder, LibraryStatus, LibraryVideo, PlayerState } from '../shared/api'
import { loadEngine } from './engine'
import { fixesVersion, isTuned } from './fixes'
import { log } from './log'

type LibraryHandle = InstanceType<ReturnType<typeof loadEngine>['Library']>

/** Thumbnails are served to the page as galaxy-thumb://t/<file>. */
export const THUMB_SCHEME = 'galaxy-thumb'

/** Must run before the app is ready. */
export function registerThumbScheme(): void {
  protocol.registerSchemesAsPrivileged([
    { scheme: THUMB_SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } }
  ])
}

let lib: LibraryHandle | null = null
/** Times all thumbnails were made again: the page must not show old ones it kept. */
let builds = 0
let libError: string | null = null

export function library(): LibraryHandle | null {
  if (lib || libError) return lib
  try {
    const dir = app.getPath('userData')
    lib = new (loadEngine().Library)(join(dir, 'library.sqlite'), join(dir, 'thumbs'))
  } catch (e) {
    libError = e instanceof Error ? e.message : String(e)
    log.error(`library unavailable: ${libError}`)
  }
  return lib
}

function drainLog(): void {
  for (const l of lib?.drainLog() ?? []) {
    if (l.level === 'error') log.error(l.message)
    else if (l.level === 'warn') log.warn(l.message)
    else log.info(l.message)
  }
}

function status(): LibraryStatus {
  const s = lib?.status()
  return { scanning: s?.scanning ?? false, pending: s?.pending ?? 0, version: s?.version ?? 0, error: libError }
}

/** Remembers where each video stopped: every 5 s while playing, on pause, and on switching files. */
export class ResumeTracker {
  private path: string | null = null
  private time = 0
  private duration = 0
  private wasPaused = true
  private lastSave = 0

  update(s: PlayerState): void {
    const l = library()
    if (!l) return
    if (s.path !== this.path) {
      this.flush()
      this.path = s.path
      this.wasPaused = true
    }
    if (!s.path || !s.loaded) return
    this.time = s.time
    this.duration = s.duration
    const now = Date.now()
    const justPaused = s.paused && !this.wasPaused
    this.wasPaused = s.paused
    if (justPaused || (!s.paused && now - this.lastSave > 5000) || (s.ended && now - this.lastSave > 1000)) {
      this.lastSave = now
      l.setResume(s.path, s.ended ? 0 : s.time * 1000, s.duration * 1000)
    }
  }

  flush(): void {
    if (this.path && this.time > 0) library()?.setResume(this.path, this.time * 1000, this.duration * 1000)
  }
}

/** Resume point in seconds for `path`, if far enough in to be worth it. */
export function resumeAt(path: string): number {
  const ms = library()?.resume(path) ?? 0
  return ms > 10_000 ? ms / 1000 : 0
}

export function registerLibrary(getWindow: () => BrowserWindow | null, resetFixesOf: (path: string) => void): void {
  const thumbsDir = join(app.getPath('userData'), 'thumbs')
  protocol.handle(THUMB_SCHEME, (req) => {
    // Only plain file names inside the thumbnails folder.
    const name = basename(decodeURIComponent(new URL(req.url).pathname))
    if (!/^[\w.-]+\.jpg$/.test(name)) return new Response(null, { status: 404 })
    return net.fetch(pathToFileURL(join(thumbsDir, name)).toString())
  })

  ipcMain.handle(
    'library:list',
    (): LibraryVideo[] =>
      (library()?.list() ?? []).map((v) => ({ ...v, thumb: v.thumb ? `${v.thumb}${builds ? `?${builds}` : ''}` : null, tuned: isTuned(v.path, v.size, v.durationMs), axes: v.axes as LibraryVideo['axes'] }))
  )
  ipcMain.handle('library:folders', (): LibraryFolder[] => library()?.folders() ?? [])
  ipcMain.handle('library:status', () => status())
  ipcMain.handle('library:add-folder', async (): Promise<string | null> => {
    const l = library()
    if (!l) return libError
    const win = getWindow()
    const opts: Electron.OpenDialogOptions = {
      title: 'Add a folder of videos',
      buttonLabel: 'Add Folder',
      properties: ['openDirectory', 'multiSelections']
    }
    const r = win ? await dialog.showOpenDialog(win, opts) : await dialog.showOpenDialog(opts)
    if (r.canceled) return null
    try {
      for (const p of r.filePaths) await l.addFolder(p)
      return null
    } catch (e) {
      return e instanceof Error ? e.message : String(e)
    }
  })
  ipcMain.on('library:remove-folder', (_e, path: string) => library()?.removeFolder(path))
  ipcMain.handle('library:rescan', async (_e, rebuild?: boolean) => {
    const l = library()
    const none = { added: 0, removed: 0, changed: 0 }
    if (!l) return none
    const look = (): Map<string, string> => new Map(l.list().map((v) => [v.path, `${v.size} ${v.modified} ${v.axes.join()}`]))
    const before = look()
    if (rebuild) {
      l.rebuildThumbs()
      builds++
    }
    await l.rescan()
    const after = look()
    const added = [...after.keys()].filter((p) => !before.has(p)).length
    const removed = [...before.keys()].filter((p) => !after.has(p)).length
    const changed = [...after].filter(([p, s]) => before.has(p) && before.get(p) !== s).length
    return { added, removed, changed }
  })
  ipcMain.on('library:reveal', (_e, path: string) => shell.showItemInFolder(path))
  ipcMain.on('library:reset-fixes', (_e, path: string) => resetFixesOf(path))

  // Tell the page when anything changed (scan finished, thumbnail made, resume saved).
  let lastVersion = -1
  let lastScanning = false
  let lastFixes = -1
  setInterval(() => {
    if (!lib) return
    drainLog()
    const s = status()
    if (s.version !== lastVersion || s.scanning !== lastScanning || fixesVersion() !== lastFixes) {
      lastFixes = fixesVersion()
      lastVersion = s.version
      lastScanning = s.scanning
      getWindow()?.webContents.send('library:changed', s)
    }
  }, 400)
}
