import { app, BrowserWindow, dialog, ipcMain, Menu, shell, type MenuItemConstructorOptions } from 'electron'
import { join } from 'node:path'
import { SIMULATED_PORT, type EngineInfo } from '../shared/api'
import { attachDevice, connectOnLaunch, estopAll, registerDeviceIpc, registerEstopShortcut, resetFixesOf, selectPresetSlot } from './device'
import { loadEngine } from './engine'
import { library, registerLibrary, registerThumbScheme } from './library'
import { log, logFile } from './log'
import { registerStudioIpc } from './studio'
import { registerVideoInfo } from './videoinfo'
import { attachPlayer, registerPlayerIpc } from './player'
import { applyScale, registerSettings, stepScale } from './appsettings'
import { saveNow, settings } from './settings'
import { keysFor, type ActionId } from '../shared/shortcuts'

export const VIDEO_EXTENSIONS = ['mp4', 'mkv', 'm4v', 'mov', 'webm', 'avi', 'wmv', 'ts']

// Development: GALAXY_USER_DATA=/some/folder keeps settings, library and thumbnails apart
// from the real ones. Must run before anything reads userData.
if (!app.isPackaged && process.env['GALAXY_USER_DATA']) app.setPath('userData', process.env['GALAXY_USER_DATA'])

let mainWindow: BrowserWindow | null = null
/** A file opened before the window was ready (Finder "Open With", Dock drop). */
let pendingOpen: string | null = process.env['GALAXY_OPEN'] ?? null

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1440,
    height: 930,
    minWidth: 960,
    minHeight: 600,
    title: 'Galaxy Player',
    // Transparent so the video view underneath the page shows through the video area.
    // The page paints everything else (see .video in styles.css).
    backgroundColor: '#00000000',
    show: false,
    // Mac: keep the traffic lights but draw our own title bar, as in the designs.
    titleBarStyle: process.platform === 'darwin' ? 'hiddenInset' : 'default',
    trafficLightPosition: { x: 12, y: 18 },
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: false,
      contextIsolation: true
    }
  })
  mainWindow = win

  win.once('ready-to-show', () => {
    const player = attachPlayer(win)
    const device = attachDevice(win, player)
    // Development: GALAXY_CONNECT=simulated connects the simulated SR6 at start.
    if (!app.isPackaged && process.env['GALAXY_CONNECT'] === 'simulated') void device.connect(SIMULATED_PORT)
    else void connectOnLaunch()
    win.show()
    applyScale(win)
    if (pendingOpen) {
      const path = pendingOpen
      pendingOpen = null
      setTimeout(() => openFile(path), 300)
    }
  })

  win.on('enter-full-screen', () => win.webContents.send('window:fullscreen', true))
  win.on('leave-full-screen', () => win.webContents.send('window:fullscreen', false))
  win.on('closed', () => {
    if (mainWindow === win) mainWindow = null
  })

  // Links open in the browser, never inside the app.
  win.webContents.setWindowOpenHandler(({ url }) => {
    void shell.openExternal(url)
    return { action: 'deny' }
  })

  if (process.env['ELECTRON_RENDERER_URL']) {
    void win.loadURL(process.env['ELECTRON_RENDERER_URL'])
  } else {
    void win.loadFile(join(__dirname, '../renderer/index.html'))
  }
}

function openFile(path: string): void {
  if (!mainWindow) {
    pendingOpen = path
    return
  }
  mainWindow.webContents.send('player:open', path)
}

async function showOpenDialog(): Promise<string | null> {
  const opts: Electron.OpenDialogOptions = {
    title: 'Open video',
    properties: ['openFile'],
    filters: [
      { name: 'Videos', extensions: VIDEO_EXTENSIONS },
      { name: 'All files', extensions: ['*'] }
    ]
  }
  const r = mainWindow ? await dialog.showOpenDialog(mainWindow, opts) : await dialog.showOpenDialog(opts)
  return r.canceled ? null : (r.filePaths[0] ?? null)
}

function sendMenu(command: string): void {
  mainWindow?.webContents.send('app:menu', command)
}

function buildMenu(): void {
  const isMac = process.platform === 'darwin'
  const keys = keysFor(settings().shortcuts)
  /** Shown in the menu only: the page handles the key itself, so it doesn't fire while typing. */
  const shown = (id: ActionId): Pick<MenuItemConstructorOptions, 'accelerator' | 'registerAccelerator'> => {
    const k = keys[id].replace('Mod+', 'CmdOrCtrl+').replace('Arrow', '')
    return /^[\x20-\x7e]+$/.test(k) ? { accelerator: k.length === 1 ? k.toUpperCase() : k, registerAccelerator: false } : {}
  }
  const template: MenuItemConstructorOptions[] = [
    ...(isMac
      ? [
          {
            label: app.name,
            submenu: [
              { role: 'about' as const },
              { type: 'separator' as const },
              { label: 'Settings…', accelerator: 'CmdOrCtrl+,', click: () => sendMenu('settings') },
              { type: 'separator' as const },
              { role: 'hide' as const },
              { role: 'hideOthers' as const },
              { role: 'unhide' as const },
              { type: 'separator' as const },
              { role: 'quit' as const }
            ]
          }
        ]
      : []),
    {
      label: 'File',
      submenu: [
        {
          label: 'Open Video…',
          accelerator: 'CmdOrCtrl+O',
          click: async () => {
            const p = await showOpenDialog()
            if (p) openFile(p)
          }
        },
        {
          label: 'Add Folder to Library…',
          accelerator: 'CmdOrCtrl+Shift+O',
          click: () => sendMenu('add-folder')
        },
        { type: 'separator' },
        {
          label: 'Show Log File',
          click: () => shell.showItemInFolder(logFile)
        },
        { type: 'separator' },
        isMac ? { role: 'close' } : { role: 'quit' }
      ]
    },
    {
      label: 'Edit',
      submenu: [
        { label: 'Undo', accelerator: 'CmdOrCtrl+Z', click: () => sendMenu('undo') },
        { label: 'Redo', accelerator: 'CmdOrCtrl+Shift+Z', click: () => sendMenu('redo') },
        { type: 'separator' as const },
        { role: 'cut' as const },
        { role: 'copy' as const },
        { role: 'paste' as const },
        { role: 'selectAll' as const }
      ]
    },
    {
      label: 'Playback',
      submenu: [
        // The page handles these keys itself (so they don't fire while typing in a field);
        // registerAccelerator: false only shows them in the menu.
        { label: 'Play / Pause', ...shown('toggle'), click: () => sendMenu('toggle') },
        { label: 'Back', ...shown('back'), click: () => sendMenu('back') },
        { label: 'Forward', ...shown('forward'), click: () => sendMenu('forward') },
        { type: 'separator' },
        { label: 'Pause Motion', ...shown('motionPause'), click: () => sendMenu('motion-pause') }
      ]
    },
    {
      label: 'Device',
      submenu: [
        { label: 'Device Panel', accelerator: 'CmdOrCtrl+D', click: () => sendMenu('toggle-device-panel') },
        { type: 'separator' },
        ...[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => ({
          label: `Feel Preset ${n}`,
          accelerator: String(n % 10),
          registerAccelerator: false,
          click: () => selectPresetSlot(n)
        })),
        { type: 'separator' },
        // The global shortcut does the work; the accelerator here only shows it in the menu.
        { label: 'Emergency Stop', accelerator: settings().device.estop, registerAccelerator: false, click: () => estopAll() }
      ]
    },
    {
      label: 'View',
      submenu: [
        { label: 'Library', accelerator: 'CmdOrCtrl+L', click: () => sendMenu('toggle-library') },
        { label: 'Fill Gaps', ...shown('fillGaps'), click: () => sendMenu('toggle-generator') },
        { label: 'Script Panel', ...shown('scriptPanel'), click: () => sendMenu('toggle-adjustments') },
        { label: 'Script View', ...shown('scriptView'), click: () => sendMenu('toggle-script-view') },
        { type: 'separator' },
        { label: 'Bigger Interface', accelerator: 'CmdOrCtrl+Plus', click: () => stepScale(1) },
        { label: 'Bigger Interface', accelerator: 'CmdOrCtrl+=', visible: false, acceleratorWorksWhenHidden: true, click: () => stepScale(1) },
        { label: 'Smaller Interface', accelerator: 'CmdOrCtrl+-', click: () => stepScale(-1) },
        { label: 'Normal Size', accelerator: 'CmdOrCtrl+0', click: () => stepScale(0) },
        { type: 'separator' },
        { role: 'togglefullscreen' },
        ...(app.isPackaged ? [] : [{ type: 'separator' as const }, { role: 'reload' as const }, { role: 'toggleDevTools' as const }])
      ]
    },
    { role: 'windowMenu' }
  ]
  Menu.setApplicationMenu(Menu.buildFromTemplate(template))
}

ipcMain.handle('engine:info', (): EngineInfo => {
  const engine = loadEngine()
  const sim = new engine.SimulatedDevice(null)
  return { version: engine.version(), simulatedDevice: sim.handshake(), logFile }
})
ipcMain.handle('player:open-dialog', () => showOpenDialog())
ipcMain.on('window:toggle-fullscreen', (e) => {
  const w = BrowserWindow.fromWebContents(e.sender)
  w?.setFullScreen(!w.isFullScreen())
})
ipcMain.handle('window:is-fullscreen', (e) => BrowserWindow.fromWebContents(e.sender)?.isFullScreen() ?? false)

registerPlayerIpc()
registerDeviceIpc()
registerStudioIpc()
registerVideoInfo()
registerThumbScheme()

// Finder "Open With" and dropping a file on the Dock icon (Mac).
app.on('open-file', (e, path) => {
  e.preventDefault()
  openFile(path)
})

app.whenReady().then(() => {
  log.info(`Galaxy Player ${app.getVersion()} starting on ${process.platform} ${process.arch}`)
  registerSettings(() => mainWindow, buildMenu)
  buildMenu()
  registerEstopShortcut()
  registerLibrary(() => mainWindow, resetFixesOf)
  // Development: GALAXY_ADD_FOLDER=/path adds that folder to the library at start.
  const addFolder = process.env['GALAXY_ADD_FOLDER']
  if (!app.isPackaged && addFolder) void library()?.addFolder(addFolder)
  // Catch changes made while the app was closed (the watcher only sees changes while it runs).
  setTimeout(() => void library()?.rescan(), 2000)
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('before-quit', () => saveNow())

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})

process.on('uncaughtException', (e) => log.error('uncaught exception', e))
