import { useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import type { DeviceStatus, PlayerState, VrState } from '../../shared/api'
import { Icon } from './Icon'
import { Slider } from './Slider'
import { formatTime } from './useDevice'
import { HeatBars } from './Heat'
import { isMac, useKeyLabel, useSettings } from './useSettings'
import { VisualizerButton } from './Visualizer'
import { VrButton } from './VrControls'

const cmd = window.galaxy.player.command

interface Props {
  player: PlayerState
  device: DeviceStatus | null
  heat: number[]
  fullscreen: boolean
  onPrevious: () => void
  /** null when there's no next video in the library view. */
  onNext: (() => void) | null
  nextTitle: string | null
  scriptView: boolean
  onScriptView: () => void
  vr: VrState | null
}

export function ControlBar({ player, device, heat, fullscreen, onPrevious, onNext, nextTitle, scriptView, onScriptView, vr }: Props) {
  const hasVideo = player.loaded
  const playing = hasVideo && !player.paused
  const key = useKeyLabel()
  const step = useSettings()?.playback.seekStep ?? 10
  const paused = !!device?.motionPaused
  const estop = prettyAccelerator(device?.estopShortcut ?? '')
  return (
    <div className={`controls${fullscreen ? ' floating' : ''}`}>
      <Timeline player={player} heat={heat} />
      <div className="control-row">
        <div className="control-group">
          <span className="control-time">
            {formatTime(player.time)} / {formatTime(player.duration)}
          </span>
          <button
            className={`bar-chip${paused ? ' on' : ''}`}
            title={`${paused ? 'Resume motion' : 'Pause motion'} (${key('motionPause')}). The video plays on.`}
            aria-pressed={paused}
            onClick={(e) => {
              window.galaxy.device.setMotionPaused(!paused)
              e.currentTarget.blur()
            }}
          >
            <Icon name={paused ? 'play' : 'pause'} size={16} />
            <span className="wide-only">{paused ? 'Motion off' : 'Motion'}</span>
          </button>
          <button
            className={`control small${scriptView ? ' on' : ''}`}
            title={`Script view (${key('scriptView')})`}
            aria-pressed={scriptView}
            onClick={onScriptView}
          >
            <Icon name="timeline" size={22} label="Script view" />
          </button>
        </div>
        <div className="transport">
          <button className="control" title={`Back ${step} seconds (${key('back')})`} disabled={!hasVideo} onClick={() => cmd({ kind: 'seekBy', seconds: -step })}>
            <Icon name="seek-back" size={26} label={`Back ${step} seconds`} />
          </button>
          <button className="control" title="Previous video (restarts this one if it's been playing)" disabled={!hasVideo} onClick={onPrevious}>
            <Icon name="skip-previous" size={26} label="Previous" />
          </button>
          <button
            className="control play"
            title={`${playing ? 'Pause' : 'Play'} (${key('toggle')})`}
            disabled={!hasVideo}
            onClick={() => cmd({ kind: 'toggle' })}
          >
            <Icon name={playing ? 'pause' : 'play'} size={28} label={playing ? 'Pause' : 'Play'} />
          </button>
          <button
            className="control"
            title={nextTitle ? `Next: ${nextTitle.replace(/\.[^.]+$/, '')}` : 'No next video in the library view'}
            disabled={!onNext}
            onClick={() => onNext?.()}
          >
            <Icon name="skip-next" size={26} label="Next video" />
          </button>
          <button className="control" title={`Forward ${step} seconds (${key('forward')})`} disabled={!hasVideo} onClick={() => cmd({ kind: 'seekBy', seconds: step })}>
            <Icon name="seek-forward" size={26} label={`Forward ${step} seconds`} />
          </button>
        </div>
        <div className="control-group right">
          <VrButton state={vr?.path === player.path ? vr : null} disabled={!hasVideo} />
          <VisualizerButton />
          <Volume player={player} />
          <button
            className="control small"
            title={fullscreen ? 'Exit fullscreen (Esc)' : `Fullscreen (${key('fullscreen')})`}
            onClick={() => window.galaxy.window.toggleFullscreen()}
          >
            <Icon name={fullscreen ? 'exit-fullscreen' : 'fullscreen'} size={24} label="Fullscreen" />
          </button>
          {/* Elsewhere it is in the top bar; in fullscreen there is none. */}
          {fullscreen && device?.device && (
            <button className="stop-button" title={`Emergency stop (${estop}, works anywhere)`} onClick={() => window.galaxy.device.estop()}>
              <Icon name="e-stop" size={18} />
              <span className="wide-only">Stop</span>
            </button>
          )}
        </div>
      </div>
    </div>
  )
}

/** "Command+Shift+Escape" → "⌘⇧Esc". */
export function prettyAccelerator(s: string): string {
  if (!isMac) return s.replace(/\+/g, ' + ')
  return s.replace('Command+', '⌘').replace('Control+', '⌃').replace('Alt+', '⌥').replace('Shift+', '⇧').replace('Escape', 'Esc')
}

/** The bar above the transport: the script's heatmap, progress, and scrubbing. */
function Timeline({ player, heat }: { player: PlayerState; heat: number[] }) {
  const show = useSettings()?.ui.heatmap !== false && heat.length > 0
  const ref = useRef<HTMLDivElement>(null)
  const [hover, setHover] = useState<number | null>(null)
  const [scrub, setScrub] = useState<number | null>(null)
  const lastSeek = useRef(0)
  const d = player.duration
  const usable = player.loaded && d > 0

  const timeAt = (clientX: number): number => {
    const r = ref.current!.getBoundingClientRect()
    return Math.min(d, Math.max(0, ((clientX - r.left) / r.width) * d))
  }

  const down = (e: ReactPointerEvent<HTMLDivElement>): void => {
    if (!usable) return
    e.currentTarget.setPointerCapture(e.pointerId)
    const t = timeAt(e.clientX)
    setScrub(t)
    cmd({ kind: 'seek', seconds: t })
  }
  const move = (e: ReactPointerEvent<HTMLDivElement>): void => {
    if (!usable) return
    const t = timeAt(e.clientX)
    setHover(t)
    if (scrub !== null) {
      setScrub(t)
      // Seeking costs a decode each time; ~12 a second keeps scrubbing smooth.
      const now = performance.now()
      if (now - lastSeek.current > 80) {
        lastSeek.current = now
        cmd({ kind: 'seek', seconds: t })
      }
    }
  }
  const up = (): void => {
    if (scrub !== null) cmd({ kind: 'seek', seconds: scrub })
    setScrub(null)
  }

  const shown = scrub ?? player.time
  const pct = (t: number): string => `${usable ? (t / d) * 100 : 0}%`

  return (
    <div
      ref={ref}
      className={`timeline${show ? ' has-heat' : ''}${usable ? '' : ' empty'}${scrub !== null ? ' scrubbing' : ''}`}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onPointerLeave={() => setHover(null)}
      role="slider"
      aria-label="Position"
      aria-valuemin={0}
      aria-valuemax={Math.round(d)}
      aria-valuenow={Math.round(shown)}
      aria-valuetext={`${formatTime(shown)} of ${formatTime(d)}`}
    >
      {show && usable && <HeatBars heat={heat} played={Math.floor((shown / d) * heat.length) / heat.length} />}
      {!show && <div className="timeline-played" style={{ width: pct(shown) }} />}
      {usable && hover !== null && scrub === null && (
        <>
          <div className="timeline-ghost" style={{ left: pct(hover) }} />
          <div className="timeline-tip" style={{ left: pct(hover) }}>
            {formatTime(hover)}
          </div>
        </>
      )}
      {usable && <div className="timeline-head" style={{ left: pct(shown) }} />}
    </div>
  )
}

function Volume({ player }: { player: PlayerState }) {
  const [local, setLocal] = useState<number | null>(null)
  const v = local ?? player.volume
  const icon = player.muted || v === 0 ? 'volume-mute' : 'volume'
  return (
    <div className="volume">
      <div className="volume-slider">
        <Slider
          label="Volume"
          value={v}
          min={0}
          max={100}
          onChange={(x) => {
            setLocal(x)
            cmd({ kind: 'volume', volume: x })
            if (player.muted && x > 0) cmd({ kind: 'mute', muted: false })
          }}
          onCommit={() => setLocal(null)}
        />
      </div>
      <button
        className="control small"
        title={player.muted ? 'Unmute (M)' : 'Mute (M)'}
        onClick={() => cmd({ kind: 'mute', muted: !player.muted })}
      >
        <Icon name={icon} size={24} label={player.muted ? 'Unmute' : 'Mute'} />
      </button>
    </div>
  )
}
