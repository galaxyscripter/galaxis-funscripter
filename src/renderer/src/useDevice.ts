import { useEffect, useState } from 'react'
import type { DeviceStatus, ScriptsInfo, TuningState } from '../../shared/api'

/** Live device status from the main process (null until the first update). */
export function useDeviceStatus(): DeviceStatus | null {
  const [status, setStatus] = useState<DeviceStatus | null>(null)
  useEffect(() => window.galaxy.device.onStatus(setStatus), [])
  return status
}

/** Scripts found for the current video. */
export function useScripts(): ScriptsInfo | null {
  const [scripts, setScripts] = useState<ScriptsInfo | null>(null)
  useEffect(() => window.galaxy.player.onScripts(setScripts), [])
  return scripts
}

export function useFullscreen(): boolean {
  const [fs, setFs] = useState(false)
  useEffect(() => {
    void window.galaxy.window.isFullscreen().then(setFs)
    return window.galaxy.window.onFullscreen(setFs)
  }, [])
  return fs
}

/** "1:05", "1:02:03". */
export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) seconds = 0
  const s = Math.floor(seconds % 60)
  const m = Math.floor((seconds / 60) % 60)
  const h = Math.floor(seconds / 3600)
  const ss = String(s).padStart(2, '0')
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`
}

export const AXIS_LABELS: Record<string, string> = {
  stroke: 'Stroke',
  surge: 'Surge',
  sway: 'Sway',
  twist: 'Twist',
  roll: 'Roll',
  pitch: 'Pitch',
  vibe: 'Vibe',
  suction: 'Suction'
}

/** Presets, motion settings and the current video's overrides (null until loaded). */
export function useTuning(): TuningState | null {
  const [t, setT] = useState<TuningState | null>(null)
  useEffect(() => {
    void window.galaxy.device.tuning().then((x) => x && setT(x))
    return window.galaxy.device.onTuning(setT)
  }, [])
  return t
}
