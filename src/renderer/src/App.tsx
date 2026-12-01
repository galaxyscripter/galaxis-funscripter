import { useCallback, useEffect, useRef, useState } from 'react'
import type { DeviceStatus, EngineInfo, PlayerState, ScriptsInfo, TuningState, VrState } from '../../shared/api'
import { ControlBar, prettyAccelerator } from './ControlBar'
import { DevicePanel } from './DevicePanel'
import { useHeat } from './Heat'
import { Icon } from './Icon'
import { LibraryPanel } from './LibraryPanel'
import { fit, PANEL_MIN, type PanelKind } from '../../shared/layout'
import { PresetTray, type TrayItem } from './PresetTray'
import { liveText, ScriptPanel, useTaps, type ScriptTab } from './ScriptPanel'
import { ScriptView } from './ScriptView'
import { SettingsPopup } from './SettingsPopup'
import { Side, useHole, useWidthOf, useWidths } from './Side'
import { InfoContext } from './Info'
import { InDevelopment, isComing } from './InDevelopment'
import { Visualizer, useVisualizer } from './Visualizer'
import { TopBar, type Mode } from './TopBar'
import { StudioDock, StudioOverlay, useDraw, useStudio } from './Studio'
import { StudioPanel } from './StudioPanel'
import { StudioBar } from './StudioBar'
import { useQuick } from './QuickPass'
import { useKeyboard } from './useKeyboard'
import { useLibrary, useLibraryView, useVisibleVideos } from './useLibrary'
import { AXIS_LABELS, formatTime, useDeviceStatus, useFullscreen, useScripts, useTuning } from './useDevice'
import { usePlayerState, useVideoRect } from './usePlayer'
import { SettingsContext, useKeyLabel, useLoadSettings, useSettings } from './useSettings'
import { useVr, useVrLook } from './VrControls'
import { useHeight, useLeaving } from './Motion'

const VIDEO_EXT = /\.(mp4|mkv|m4v|mov|webm|avi|wmv|ts)$/i
const cmd = window.galaxy.player.command
const dev = window.galaxy.device


/** The last video and where it was, for starting there again. */
const LAST = 'galaxy.last'

export function App() {
  const settings = useLoadSettings()
  return (
    <SettingsContext.Provider value={settings}>
      <InfoContext.Provider value={settings?.ui.info ?? true}>
        <Main />
      </InfoContext.Provider>
    </SettingsContext.Provider>
  )
}

function Main() {
  const settings = useSettings()
  const [info, setInfo] = useState<EngineInfo | null>(null)
  const [engineError, setEngineError] = useState<string | null>(null)
  // In Play one panel at a time: opening the library closes the video's page, and the other way round.
  const [library_, setLibraryOpen] = useState(() => localStorage.getItem('galaxy.library') === '1')
  const setLeft = (v: boolean): void => {
    setLibraryOpen(v)
    localStorage.setItem('galaxy.library', v ? '1' : '0')
    if (!v) setFull(false)
    if (v) setScript(false)
  }
  /** In Studio the library lies over everything until a video is chosen. */
  const [libraryOver, setLibraryOver] = useState(false)
  /** The library takes the whole window; the player floats in its corner. */
  const [fullLibrary, setFull] = useState(false)
  /** The video's page (or Studio's) on the right; the device is a card of its own. */
  const [script, setScript] = useState(false)
  useEffect(() => {
    if (script) setLeft(false)
  }, [script])
  const [studioOpen, setStudioOpen] = useState(true)
  const [deviceOpen, setDeviceOpen] = useState(false)
  const backdrop = useRef<HTMLDivElement>(null)
  const [visual] = useVisualizer()
  const [widths, setWidth] = useWidths()
  const bodyRef = useRef<HTMLDivElement>(null)
  const stageRef = useRef<HTMLElement>(null)
  const bodyWidth = useWidthOf(bodyRef)
  const [mode, setMode] = useState<Mode>('play')
  const openedFile = useRef(false)
  const [popup, setPopup] = useState(false)
  const player = usePlayerState()
  const device = useDeviceStatus()
  const scripts = useScripts()
  const tuning = useTuning()
  const vr = useVr()
  const [scriptView, setScriptView] = useState(() => localStorage.getItem('galaxy.scriptView') === '1')
  const toggleScriptView = (): void =>
    setScriptView((v) => {
      localStorage.setItem('galaxy.scriptView', v ? '0' : '1')
      return !v
    })
  const fullscreen = useFullscreen()
  const videoRef = useRef<HTMLDivElement>(null)
  useVideoRect(videoRef, true)
  const library = useLibrary()
  const [view, setView] = useLibraryView()
  const visible = useVisibleVideos(library.videos, view)
  const [scriptTab, setScriptTab] = useState<ScriptTab>('Info')
  const taps = useTaps(player, tuning)
  const studio = useStudio()
  const heat = useHeat(player, scripts, tuning)
  const inStudio = mode === 'studio' && !fullscreen && !!studio
  const draw = useDraw(studio, player, inStudio)
  const quick = useQuick(studio, player, draw, inStudio)
  const switchMode = (m: Mode): void => {
    // Nothing plays, or moves the device, behind a tab that shows something else.
    if (isComing(m)) cmd({ kind: 'pause' })
    setMode(m)
    window.galaxy.studio.open(m === 'studio')
    if (m === 'studio') setStudioOpen(true)
    else draw.setLoop(false)
  }
  // Switched off in Settings: nothing goes on there unseen.
  const studioOff = settings?.ui.studio === false
  useEffect(() => {
    if (!studioOff) return
    if (studio?.phase === 'tracking' || studio?.phase === 'cuts') window.galaxy.studio.cancel()
    if (mode === 'studio') switchMode('play')
  }, [studioOff])
  useEffect(() => {
    if (mode === 'library' && settings?.ui.library === false) switchMode('play')
  }, [settings?.ui.library])
  // A video is opened to be seen.
  useEffect(() => {
    if (isComing(mode)) switchMode('play')
  }, [player.path])
  // Where I was: the last video, paused, in Play or Studio as it was.
  const started = useRef<'no' | 'wait' | 'done'>('no')
  useEffect(() => {
    if (started.current !== 'no' || !settings) return
    started.current = 'done'
    const last = JSON.parse(localStorage.getItem(LAST) ?? 'null') as { path: string; mode: Mode } | null
    if (settings.ui.start !== 'last' || !last || player.path) return
    if (last.mode === 'studio' && settings.ui.studio) started.current = 'wait'
    // A file it was started with comes first.
    setTimeout(() => !openedFile.current && cmd({ kind: 'load', path: last.path }), 600)
  }, [!settings])
  useEffect(() => {
    if (!player.loaded || !player.path) return
    if (started.current === 'wait') {
      started.current = 'done'
      if (!openedFile.current && JSON.parse(localStorage.getItem(LAST) ?? 'null')?.path === player.path) return switchMode('studio')
    }
    localStorage.setItem(LAST, JSON.stringify({ path: player.path, mode: mode === 'studio' ? mode : 'play' }))
  }, [player.loaded, player.path, mode])
  const toggleLibrary = (): void => (inStudio ? setLibraryOver((v) => !v) : setLeft(!library_))
  const closeOver = useCallback(() => setLibraryOver(false), [])
  useEffect(() => {
    if (!inStudio) setLibraryOver(false)
  }, [inStudio])
  // Around the picture: grey while editing, black otherwise.
  const canvas = inStudio ? (settings?.ui.canvas ?? '#3a3a3a') : '#000000'
  useEffect(() => cmd({ kind: 'canvas', colour: canvas }), [canvas, player.path, player.loaded])
  useHole(backdrop, videoRef, true, fullscreen ? 0 : 12, true)
  const closePopup = useCallback(() => setPopup(false), [])

  // Next / previous follow the library as currently searched, sorted and filtered.
  const index = player.path ? visible.findIndex((v) => v.path === player.path) : -1
  const nextVideo = index >= 0 ? visible[index + 1] : undefined
  const prevVideo = index > 0 ? visible[index - 1] : undefined
  const play = (path: string): void => cmd({ kind: 'load', path })
  const onPrevious = (): void => {
    // Like most players: a few seconds in, "previous" restarts the current video.
    if (player.time > 3 || !prevVideo) cmd({ kind: 'seek', seconds: 0 })
    else play(prevVideo.path)
  }
  const onNext = nextVideo ? () => play(nextVideo.path) : null

  useOnEnd(player, settings?.playback.onEnd ?? 'stop', () => {
    if (settings?.playback.onEnd === 'shuffle') {
      const others = visible.filter((v) => v.path !== player.path)
      return others[Math.floor(Math.random() * others.length)]?.path ?? null
    }
    return nextVideo?.path ?? null
  })

  // First launch with an empty library: open it so adding a folder is the obvious next step.
  const openedOnce = useRef(false)
  useEffect(() => {
    if (openedOnce.current || !library.status) return
    openedOnce.current = true
    if (library.videos.length === 0 && !player.path) setLeft(true)
  }, [library.status, library.videos.length, player.path])

  useEffect(() => {
    window.galaxy
      .engineInfo()
      .then(setInfo)
      .catch((e: unknown) => setEngineError(String(e)))
  }, [])

  useEffect(() => window.galaxy.player.onOpenRequest((path) => ((openedFile.current = true), setMode((m) => (isComing(m) ? 'play' : m)), cmd({ kind: 'load', path }))), [])

  /** Opens the Script panel on a tab; pressing the same key again closes it. */
  const openScript = (tab: ScriptTab, canClose = true): void => {
    if (mode !== 'play') switchMode('play')
    setScript((p) => !(canClose && p && scriptTab === tab))
    setScriptTab(tab)
  }

  const step = settings?.playback.seekStep ?? 10
  // Frame by frame in Studio. Quick presses count from where the last one went, not from where
  // the player has got to.
  const stepped = useRef({ frame: 0, at: -1e9 })
  const move = (dir: 1 | -1, shift: boolean): void => {
    const how = inStudio ? (settings?.playback.studioStep ?? '1f') : 'play'
    if (how === 'play' || how.endsWith('s')) {
      cmd({ kind: 'seekBy', seconds: dir * (how === 'play' ? step : parseFloat(how)) * (shift ? 3 : 1) })
      return
    }
    const fps = studio?.fps || 30
    const t = performance.now()
    const recent = t - stepped.current.at < 500
    // A held key: no faster than the picture can follow.
    if (recent && t - stepped.current.at < 45) return
    const base = recent ? stepped.current.frame : Math.round(player.time * fps)
    const frame = Math.max(0, base + dir * parseInt(how) * (shift ? 10 : 1))
    stepped.current = { frame, at: t }
    if (!player.paused) cmd({ kind: 'pause' })
    cmd({ kind: 'seek', seconds: frame / fps })
  }
  const actions = {
    // Space while tracking along: pause to correct.
    toggle: () => (inStudio && studio?.live ? draw.pause() : cmd({ kind: 'toggle' })),
    back: (e: KeyboardEvent) => move(-1, e.shiftKey),
    forward: (e: KeyboardEvent) => move(1, e.shiftKey),
    volumeUp: () => cmd({ kind: 'volume', volume: Math.min(100, player.volume + 5) }),
    volumeDown: () => cmd({ kind: 'volume', volume: Math.max(0, player.volume - 5) }),
    mute: () => cmd({ kind: 'mute', muted: !player.muted }),
    fullscreen: () => window.galaxy.window.toggleFullscreen(),
    motionPause: () => dev.setMotionPaused(!device?.motionPaused),
    scriptPanel: () => (inStudio ? setStudioOpen((v) => !v) : setScript((v) => !v)),
    scriptView: toggleScriptView,
    fillGaps: () => openScript('Fill gaps'),
    tapSync: () => {
      openScript('Timing', false)
      taps.tap()
    },
    lengthDown: () => dev.nudge('length', -1),
    lengthUp: () => dev.nudge('length', 1),
    depthDown: () => dev.nudge('depth', -1),
    depthUp: () => dev.nudge('depth', 1),
    smoothDown: () => dev.nudge('smooth', -1),
    smoothUp: () => dev.nudge('smooth', 1),
    edge: () => dev.edge(true),
    liveReset: () => {
      // In Studio, a point under the playhead goes first.
      const at = player.time * 1000
      const p = studio?.sections.flatMap((x) => x.pins).find((x) => Math.abs(x - at) < 1000 / (studio.fps || 30))
      if (inStudio && player.paused && p !== undefined) window.galaxy.studio.unpin(p)
      else dev.resetLive()
    },
    release: (id: string) => {
      if (id === 'edge') dev.edge(false)
      else taps.release()
    },
    vrReset: () => vr?.active && window.galaxy.player.resetVrView(),
    toolSelect: () => inStudio && draw.setTool('select'),
    toolHighlight: () => inStudio && draw.setTool('highlight'),
    quickPass: () => inStudio && draw.tab === 'Track' && quick.start(),
    marker: () => inStudio && window.galaxy.studio.addMarker(player.time * 1000),
    feel: (n: number) => dev.selectFeel(n - 1),
    smoothing: (n: number) => dev.selectSmoothing(n - 1),
    escape: () => (inStudio && draw.mark ? draw.setTool('select') : fullscreen ? window.galaxy.window.toggleFullscreen() : fullLibrary && setFull(false))
  }
  useKeyboard(settings?.shortcuts ?? {}, actions, !popup && !isComing(mode) && !(inStudio && libraryOver))

  const menu = useRef<(c: string) => void>(() => {})
  menu.current = (c) => {
    if (isComing(mode) && ['toggle', 'back', 'forward', 'toggle-library', 'toggle-script-view', 'undo', 'redo'].includes(c)) return
    if (c === 'toggle-device-panel') setDeviceOpen((v) => !v)
    else if (c === 'toggle-library') toggleLibrary()
    else if (c === 'add-folder') {
      if (inStudio) setLibraryOver(true)
      else setLeft(true)
      void window.galaxy.library.addFolder()
    } else if (c === 'settings') setPopup((v) => !v)
    else if (c === 'toggle-script-view') toggleScriptView()
    else if (c === 'toggle-generator') openScript('Fill gaps')
    else if (c === 'toggle-adjustments') actions.scriptPanel()
    else if (c === 'undo' || c === 'redo') {
      const typing = document.activeElement?.matches('input, textarea')
      if (typing) document.execCommand(c)
      else if (inStudio && studio) window.galaxy.studio.goHistory(studio.historyAt + (c === 'undo' ? -1 : 1))
    } else if (c === 'motion-pause') actions.motionPause()
    else if (c === 'toggle') cmd({ kind: 'toggle' })
    else if (c === 'back') cmd({ kind: 'seekBy', seconds: -step })
    else if (c === 'forward') cmd({ kind: 'seekBy', seconds: step })
  }
  useEffect(() => window.galaxy.onMenu((c) => menu.current(c)), [])

  const idle = useIdle(fullscreen && settings?.ui.fullscreenControls !== 'always' && !player.paused)
  const left = library_ && !fullscreen && !inStudio
  const dock = useRef<HTMLDivElement>(null)
  useHeight(dock, inStudio, !fullscreen)
  const full = left && fullLibrary
  const right: PanelKind | null = fullscreen ? null : inStudio && !full ? (studioOpen ? 'studio' : null) : script && tuning ? 'script' : null
  const w = fit(
    bodyWidth,
    left && !full ? { want: widths.library, min: PANEL_MIN.library } : null,
    right ? { want: widths[right], min: PANEL_MIN[right] } : null
  )

  const feel: TrayItem[] = (tuning?.feel ?? []).flatMap((p, i) =>
    p ? [{ key: String((i + 1) % 10), name: p.name, active: i === tuning!.activeFeel, onClick: () => dev.selectFeel(i) }] : []
  )
  const smoothing: TrayItem[] = (tuning?.smoothing ?? []).flatMap((p, i) =>
    p ? [{ key: `⇧${(i + 1) % 10}`, name: p.name, active: i === tuning!.activeSmoothing, onClick: () => dev.selectSmoothing(i) }] : []
  )

  const openFor = (path: string, what: 'settings' | 'copy' | 'fill'): void => {
    closeOver()
    if (path !== player.path) play(path)
    setScriptTab(what === 'fill' ? 'Fill gaps' : 'Script')
    if (mode !== 'play') switchMode('play')
    setScript(true)
    if (what === 'copy') setTimeout(() => window.dispatchEvent(new Event('galaxy:copy-from')), 350)
  }

  const rightOpen = right !== null
  const corners = (
    <>
      <CornerButton
        side="left"
        icon="library"
        open={inStudio ? libraryOver : left}
        plain={inStudio}
        title="Library (⌘L)"
        onClick={toggleLibrary}
      />
      <CornerButton
        side="right"
        icon="device"
        open={rightOpen}
        dot={!!tuning?.hasFixes && !inStudio}
        title={inStudio ? 'Studio’s tools' : 'This video: info, script, timing'}
        onClick={() => (inStudio ? setStudioOpen(!studioOpen) : setScript(!script))}
      />
    </>
  )

  return (
    <div className={`app${fullscreen ? ' fullscreen' : ''}${idle ? ' idle' : ''}`}>
      <div className="backdrop" ref={backdrop} />
      {!fullscreen && (
        <TopBar
          mode={mode}
          onMode={switchMode}
          studioReady={player.loaded}
          tabs={{ library: settings?.ui.library !== false, studio: settings?.ui.studio !== false }}
          deviceOpen={deviceOpen}
          status={device}
          studio={studio}
          settingsOpen={popup}
          onDevice={() => setDeviceOpen((v) => !v)}
          onSettings={() => setPopup((v) => !v)}
        />
      )}
      {inStudio && studio && <StudioBar studio={studio} draw={draw} />}
      <div className={`body${full ? ' lib-full' : ''}`} ref={bodyRef} style={{ '--right-space': `${right ? w.right - 24 : 0}px` } as React.CSSProperties}>
        {left && (
          <Side
            side="left"
            kind="library"
            width={w.left}
            total={bodyWidth}
            other={w.right}
            onWidth={(v) => setWidth('library', v)}
            full={full}
            stage={stageRef}
            onCaret={() => setLeft(false)}
          >
          <LibraryPanel
            full={full}
            onFull={setFull}
            videos={library.videos}
            visible={visible}
            status={library.status}
            view={view}
            setView={setView}
            current={player.path}
            onPlay={play}
            onFromStart={(path) => cmd({ kind: 'load', path, fromStart: true })}
            onScript={openFor}
          />
          </Side>
        )}

        <main className="stage" ref={stageRef}>
          <VideoArea
            videoRef={videoRef}
            player={player}
            scripts={scripts}
            device={device}
            info={info}
            engineError={engineError}
            vr={vr}
            corners={!fullscreen && !full && !(player.loaded && !player.error) ? corners : null}
            still={inStudio}
            vrLook={!inStudio ? 'on' : studio.sections.every((s) => !s.pins.length && s.status === 'waiting') ? 'alt' : 'off'}
            onDouble={() => (full ? setFull(false) : window.galaxy.window.toggleFullscreen())}
            overlay={
              full ? null : inStudio ? (
                <>
                  <StudioOverlay studio={studio} draw={draw} quick={quick} player={player} vr={vr} />
                  {visual && <Visualizer key={inStudio ? 'studio' : 'play'} place={inStudio ? 'studio' : 'play'} passive={quick.on} player={player} tuning={tuning} />}
                  {corners}
                  {tuning && <LiveReadout tuning={tuning} paused={!!device?.motionPaused} />}
                </>
              ) : (
              <>
                {visual && <Visualizer key={inStudio ? 'studio' : 'play'} place={inStudio ? 'studio' : 'play'} passive={quick.on} player={player} tuning={tuning} />}
                {!fullscreen && corners}
                {tuning && <LiveReadout tuning={tuning} paused={!!device?.motionPaused} />}
              </>
              )
            }
          />
          <div ref={dock} className={`dock${fullscreen ? ' floating' : ''}`}>
            {full && <MiniBar player={player} onBack={() => setFull(false)} />}
            {!full && inStudio && <StudioDock studio={studio} draw={draw} player={player} />}
            {!full && !inStudio && scriptView && <ScriptView player={player} device={device} scripts={scripts} tuning={tuning} />}
            {!full && !inStudio && <PresetTray feel={feel} smoothing={smoothing} always={settings?.ui.tray === 'always'} />}
            {!full && !inStudio && <ControlBar
              player={player}
              device={device}
              heat={heat}
              fullscreen={fullscreen}
              onPrevious={onPrevious}
              onNext={onNext}
              nextTitle={nextVideo?.name ?? null}
              scriptView={scriptView}
              onScriptView={toggleScriptView}
              vr={vr}
            />}
          </div>
        </main>

        {right && (
        <Side side="right" kind={right} width={w.right} total={bodyWidth} other={w.left} onWidth={(v) => setWidth(right, v)} stage={stageRef}>
        {right === 'studio' && studio && (
          <StudioPanel
            studio={studio}
            draw={draw}
            quick={quick}
            tuning={tuning}
            player={player}
          />
        )}
        {right === 'script' && tuning && (
          <ScriptPanel
            tuning={tuning}
            scripts={scripts}
            player={player}
            device={device}
            tab={scriptTab}
            setTab={setScriptTab}
            taps={taps}
          />
        )}
        </Side>
        )}
      </div>
      {isComing(mode) && !fullscreen && <InDevelopment tab={mode} onPlay={() => switchMode('play')} />}
      {deviceOpen && !fullscreen && (
        <DevicePanel status={device} tuning={tuning} player={player} scripts={scripts} onClose={() => setDeviceOpen(false)} />
      )}
      {inStudio && libraryOver && (
        <LibraryOver onClose={closeOver}>
          <LibraryPanel
            full={false}
            onFull={null}
            videos={library.videos}
            visible={visible}
            status={library.status}
            view={view}
            setView={setView}
            current={player.path}
            onPlay={(path) => (closeOver(), play(path))}
            onFromStart={(path) => (closeOver(), cmd({ kind: 'load', path, fromStart: true }))}
            onScript={openFor}
          />
        </LibraryOver>
      )}
      {popup && settings && <SettingsPopup settings={settings} estop={prettyAccelerator(device?.estopShortcut ?? '')} onClose={closePopup} />}
    </div>
  )
}

/** The library over Studio. */
function LibraryOver({ onClose, children }: { onClose: () => void; children: React.ReactNode }) {
  const pop = useRef<HTMLDivElement>(null)
  useLeaving(pop)
  useEffect(() => {
    const key = (e: KeyboardEvent): void => {
      if (e.key === 'Escape' && !document.querySelector('.library-over .popover')) onClose()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [onClose])
  return (
    <div className="popup-shade library-over" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="library-pop" ref={pop} role="dialog" aria-label="Library" aria-modal="true">
        {children}
        <button className="icon-button library-x" title="Close (Esc)" onClick={onClose}>
          <Icon name="close" label="Close" />
        </button>
      </div>
    </div>
  )
}

/** Under the small player while the library fills the window. */
function MiniBar({ player, onBack }: { player: PlayerState; onBack: () => void }) {
  const name = player.path?.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, '') ?? 'No video open'
  const at = player.duration > 0 ? player.time / player.duration : 0
  return (
    <div className="mini-bar">
      <div
        className="mini-seek"
        role="slider"
        tabIndex={0}
        aria-label="Position"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(at * 100)}
        onPointerDown={(e) => {
          const r = e.currentTarget.getBoundingClientRect()
          cmd({ kind: 'seek', seconds: ((e.clientX - r.left) / r.width) * player.duration })
        }}
      >
        <i style={{ width: `${at * 100}%` }} />
      </div>
      <button className="icon-button" disabled={!player.loaded} title={player.paused ? 'Play' : 'Pause'} onClick={() => cmd({ kind: 'toggle' })}>
        <Icon name={player.paused ? 'play' : 'pause'} size={20} label={player.paused ? 'Play' : 'Pause'} />
      </button>
      <span className="ellipsis" title={name}>
        {name}
      </span>
      <span className="mini-time">
        {formatTime(player.time)} / {formatTime(player.duration)}
      </span>
      <button className="icon-button" title="Back to the player (Esc)" onClick={onBack}>
        <Icon name="fullscreen" size={18} label="Back to the player" />
      </button>
    </div>
  )
}

/** Plays whatever `next` picks when the video ends. */
function useOnEnd(player: PlayerState, onEnd: string, next: () => string | null): void {
  const was = useRef(false)
  useEffect(() => {
    if (player.ended && !was.current && onEnd !== 'stop') {
      const path = next()
      if (path) {
        cmd({ kind: 'load', path, fromStart: true })
        cmd({ kind: 'play' })
      }
    }
    was.current = player.ended
  }, [player.ended])
}

/** True after 3 s without the pointer or keyboard moving, while `on`. */
function useIdle(on: boolean): boolean {
  const [idle, setIdle] = useState(false)
  useEffect(() => {
    if (!on) return setIdle(false)
    let t = setTimeout(() => setIdle(true), 3000)
    const wake = (): void => {
      setIdle(false)
      clearTimeout(t)
      t = setTimeout(() => setIdle(true), 3000)
    }
    window.addEventListener('pointermove', wake)
    window.addEventListener('keydown', wake)
    return () => {
      clearTimeout(t)
      window.removeEventListener('pointermove', wake)
      window.removeEventListener('keydown', wake)
    }
  }, [on])
  return idle
}

/** What the live nudges are doing, top right, with reset and Save as preset. */
function LiveReadout({ tuning, paused }: { tuning: TuningState; paused: boolean }) {
  const key = useKeyLabel()
  const [note, setNote] = useState<string | null>(null)
  useEffect(() => {
    if (!note) return
    const t = setTimeout(() => setNote(null), 2500)
    return () => clearTimeout(t)
  }, [note])
  const text = liveText(tuning, paused)
  if (!text && !note) return null
  const savable = tuning.live.length !== 100 || tuning.live.depth !== 0
  return (
    <div className="live-readout" role="status" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
      <span className="live-values">{note ?? text}</span>
      {!note && (
        <span className="live-hint">
          Live changes · <button onClick={() => dev.resetLive()}>{key('liveReset')} to reset</button>
          {savable && (
            <>
              {' · '}
              <button onClick={() => void dev.saveLive().then((n) => setNote(n ? `Saved as “${n}”` : 'All ten preset slots are in use'))}>Save as preset</button>
            </>
          )}
        </span>
      )}
    </div>
  )
}

/** Library top left, the video's page top right; the caret points the way it will move. */
function CornerButton({ side, icon, open, dot, plain, title, onClick }: { side: 'left' | 'right'; icon: string; open: boolean; plain?: boolean; dot?: boolean; title: string; onClick: () => void }) {
  const caret = <Icon name={(side === 'left') === open ? 'chevron-left' : 'chevron-right'} size={14} />
  return (
    <button
      className={`corner-button ${side}${open ? ' on' : ''}${plain ? ' plain' : ''}`}
      title={title}
      aria-pressed={open}
      onPointerDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onClick={(e) => {
        e.stopPropagation()
        e.currentTarget.blur()
        onClick()
      }}
    >
      {side === 'left' && !plain && caret}
      <Icon name={icon} size={20} label={title} />
      {side === 'right' && caret}
      {dot && <span className="control-dot" />}
    </button>
  )
}

interface VideoProps {
  /** Studio: a click on the picture does nothing by itself. */
  still?: boolean
  videoRef: React.RefObject<HTMLDivElement | null>
  player: PlayerState
  scripts: ScriptsInfo | null
  device: DeviceStatus | null
  info: EngineInfo | null
  engineError: string | null
  vr: VrState | null
  /** VR: dragging looks around; with ⌥ while drawing boxes; not once tracked (boxes belong to that view). */
  vrLook: 'on' | 'alt' | 'off'
  overlay: React.ReactNode
  onDouble: () => void
  /** The corner buttons while there is no picture to lay them over. */
  corners: React.ReactNode
}

function VideoArea({ videoRef, player, scripts, device, info, engineError, vr, vrLook, overlay, onDouble, corners, still }: VideoProps) {
  const [dragging, setDragging] = useState(false)
  const showVideo = player.loaded && !player.error
  const vrOn = !!vr?.active && vr.path === player.path
  const look = useVrLook(vrOn ? vr : null)
  const handlers =
    vrLook === 'on'
      ? look.handlers
      : vrLook === 'alt'
        ? { ...look.handlers, onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => e.altKey && look.handlers.onPointerDown?.(e) }
        : {}

  const drop = (e: React.DragEvent): void => {
    e.preventDefault()
    setDragging(false)
    const file = [...e.dataTransfer.files].find((f) => VIDEO_EXT.test(f.name))
    if (file) cmd({ kind: 'load', path: window.galaxy.player.pathForFile(file) })
  }

  return (
    <div
      ref={videoRef}
      className={`video${showVideo ? ' has-video' : ''}${dragging ? ' drop-target' : ''}${vrOn ? ' vr' : ''}`}
      {...handlers}
      onDragOver={(e) => {
        e.preventDefault()
        setDragging(true)
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={drop}
      onDoubleClick={() => showVideo && !still && onDouble()}
      onClick={(e) => e.detail === 1 && !still && showVideo && !look.wasDrag() && cmd({ kind: 'toggle' })}
    >
      {showVideo && <div className="cover" aria-hidden />}
      {!showVideo && (
        <div className="empty-state">
          {player.unavailable ? (
            <>
              <Icon name="warning" size={32} />
              <p className="empty-title">Video can't play</p>
              <p className="status-quiet">{player.unavailable}</p>
              <p className="status-quiet">
                Install it with <code>brew install mpv</code>, then restart the app.
              </p>
            </>
          ) : player.error ? (
            <>
              <Icon name="warning" size={32} />
              <p className="empty-title">Couldn't play this file</p>
              <p className="status-quiet">{player.path}</p>
              <OpenButton />
            </>
          ) : player.path ? (
            <p className="status-quiet">Opening…</p>
          ) : (
            <>
              <p className="empty-title">{dragging ? 'Drop to play' : 'Open a video'}</p>
              <OpenButton />
              <p className="status-quiet">or drop a file here · ⌘O</p>
            </>
          )}
          {engineError && <p className="status-error">Engine didn't load: {engineError}</p>}
          {info && !player.path && <p className="engine-version">Engine {info.version}</p>}
        </div>
      )}

      {showVideo && vrLook === 'on' && <ScriptToast scripts={scripts} device={device} />}
      {showVideo && <ResumeToast />}
      {showVideo && player.buffering && <div className="buffering">Loading…</div>}
      {showVideo && !!device && device.countInLeft > 0 && (
        <div className="count-in" role="status">
          {Math.ceil(device.countInLeft / 1000)}
        </div>
      )}
      {showVideo && overlay}
      {corners}
    </div>
  )
}

function OpenButton() {
  return (
    <button
      className="button open-button"
      onClick={async (e) => {
        e.stopPropagation()
        const p = await window.galaxy.player.openDialog()
        if (p) cmd({ kind: 'load', path: p })
      }}
    >
      <Icon name="folder" size={18} />
      Open video…
    </button>
  )
}

/** Briefly shows which scripts were found for the video just opened. */
function ScriptToast({ scripts, device }: { scripts: ScriptsInfo | null; device: DeviceStatus | null }) {
  const [visible, setVisible] = useState(false)
  const video = scripts?.video
  useEffect(() => {
    if (!video) return
    setVisible(true)
    const t = setTimeout(() => setVisible(false), 5000)
    return () => clearTimeout(t)
  }, [video])
  if (!scripts) return null
  const none = scripts.scripts.length === 0
  return (
    <div className={`toast${visible ? ' visible' : ''}`} role="status">
      {none ? (
        <span>No script found for this video. {device?.device ? 'The device stays at rest.' : ''}</span>
      ) : (
        <>
          {scripts.scripts.map((s) => (
            <span className="axis-chip" key={s.axis} title={s.file}>
              <Icon name={`axis-${s.axis}`} size={16} />
              {AXIS_LABELS[s.axis]}
            </span>
          ))}
          {!device?.device && <span className="toast-note">No device connected</span>}
        </>
      )}
      {scripts.errors.length > 0 && <span className="toast-note warn">{scripts.errors.join(' · ')}</span>}
    </div>
  )
}

/** "Resumed at 12:34 · Start over" after opening a video that was stopped part-way. */
function ResumeToast() {
  const [resumed, setResumed] = useState<{ path: string; seconds: number } | null>(null)
  const [visible, setVisible] = useState(false)
  useEffect(
    () =>
      window.galaxy.player.onResumed((r) => {
        setResumed(r)
        setVisible(true)
      }),
    []
  )
  useEffect(() => {
    if (!visible) return
    const t = setTimeout(() => setVisible(false), 6000)
    return () => clearTimeout(t)
  }, [visible, resumed])
  if (!resumed) return null
  return (
    <div className={`toast resume${visible ? ' visible' : ''}`} role="status" onClick={(e) => e.stopPropagation()}>
      <Icon name="resume" size={16} />
      <span>Resumed at {formatTime(resumed.seconds)}</span>
      <button
        className="toast-action"
        onClick={() => {
          cmd({ kind: 'seek', seconds: 0 })
          setVisible(false)
        }}
      >
        Start over
      </button>
    </div>
  )
}
