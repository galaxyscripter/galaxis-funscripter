import { useEffect, useRef, useState } from 'react'
import type { DeviceStatus, StudioState } from '../../shared/api'
import { prettyAccelerator } from './ControlBar'
import { Icon } from './Icon'
import { Glide } from './Motion'

export type Mode = 'library' | 'play' | 'studio'

/** Dot colour for the device button and panel. */
export function deviceDot(status: DeviceStatus | null): 'ok' | 'busy' | 'warn' | 'bad' | 'off' {
  if (!status) return 'off'
  if (status.connecting) return 'busy'
  if (status.device) return status.phase === 'homing' ? 'busy' : status.phase === 'stalled' ? 'warn' : 'ok'
  return status.error || status.phase === 'stopped' ? 'bad' : 'off'
}

interface Props {
  mode: Mode
  onMode: (m: Mode) => void
  studioReady: boolean
  /** Switched on in Settings. */
  tabs: { library: boolean; studio: boolean }
  deviceOpen: boolean
  status: DeviceStatus | null
  studio: StudioState | null
  settingsOpen: boolean
  onDevice: () => void
  onSettings: () => void
}

export function TopBar({ tabs, mode, onMode, studioReady, deviceOpen, status, studio, settingsOpen, onDevice, onSettings }: Props) {
  const dot = deviceDot(status)
  const estop = prettyAccelerator(status?.estopShortcut ?? '')
  const state = status?.device ? 'connected' : status?.connecting ? 'connecting' : 'not connected'
  return (
    <header className="titlebar">
      <span className="titlebar-name">Galaxy Player</span>
      {tabs.studio && <TrackProgress studio={studio} mode={mode} onOpen={() => onMode('studio')} />}
      <nav className="titlebar-nav" aria-label="Main">
        {(tabs.library || tabs.studio) && (
          <div className="mode-switch glides" role="radiogroup" aria-label="Mode">
            <Glide />
            {(['library', 'play', 'studio'] as const)
              .filter((m) => m === 'play' || tabs[m])
              .map((m) => (
                <button
                  key={m}
                  role="radio"
                  aria-checked={mode === m}
                  className={mode === m ? (m === 'studio' ? 'on studio' : 'on') : ''}
                  disabled={m === 'studio' && !studioReady}
                  title={m === 'studio' ? (studioReady ? 'Make extra axes by tracking the video' : 'Open a video first') : m === 'play' ? undefined : 'In development'}
                  onClick={() => onMode(m)}
                >
                  {m[0].toUpperCase() + m.slice(1)}
                </button>
              ))}
          </div>
        )}
      </nav>
      <div className="titlebar-right">
        <button
          className={`bar-button device${deviceOpen ? ' on' : ''}`}
          aria-pressed={deviceOpen}
          aria-label={`Device: SR6 ${state}`}
          title={`SR6 ${state} (⌘D)`}
          onClick={onDevice}
        >
          <Icon name="connect" size={16} />
          <span className={`status-dot ${dot}`} />
          SR6
        </button>
        {status?.device && (
          <button className="stop-button" title={`Emergency stop (${estop}, works anywhere)`} onClick={() => window.galaxy.device.estop()}>
            <Icon name="e-stop" size={16} /> Stop
          </button>
        )}
        <button className={`bar-button icon-only${settingsOpen ? ' on' : ''}`} aria-pressed={settingsOpen} title="Settings (⌘,)" onClick={onSettings}>
          <Icon name="settings" size={18} label="Settings" />
        </button>
      </div>
    </header>
  )
}

/** Tracking progress, wherever you are in the app. Click to go to Studio. Says when it's done. */
function TrackProgress({ studio, mode, onOpen }: { studio: StudioState | null; mode: Mode; onOpen: () => void }) {
  const running = studio?.phase === 'cuts' || studio?.phase === 'tracking'
  const was = useRef(false)
  const [ended, setEnded] = useState(false)
  useEffect(() => {
    if (was.current && !running && (studio?.phase === 'done' || studio?.phase === 'failed')) setEnded(true)
    if (running) setEnded(false)
    was.current = running
  }, [running, studio?.phase])
  // Seen in Studio: nothing left to announce.
  useEffect(() => {
    if (mode === 'studio' && !running) setEnded(false)
  }, [mode, running, ended])
  if (!studio || (!running && !ended)) return null
  const failed = studio.phase === 'failed'
  const cuts = studio.phase === 'cuts'
  const needs = studio.sections.filter((s) => s.status === 'needs').length
  const total = running ? (studio.progress) : 1
  const text = running
    ? `${studio.paused ? 'Paused' : cuts ? 'Finding cuts' : 'Tracking'} ${Math.round(total * 100)} %`
    : failed
      ? 'Tracking stopped'
      : needs
        ? `Tracked · ${needs} unclear`
        : 'Tracking done'
  return (
    <button className={`track-pill${failed ? ' failed' : running ? '' : ' done'}`} title="Open Studio" onClick={onOpen}>
      <span>{text}</span>
      <span className="track-pill-bar" role="progressbar" aria-label="Tracking" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(total * 100)}>
        <i style={{ width: `${total * 100}%` }} />
      </span>
    </button>
  )
}
