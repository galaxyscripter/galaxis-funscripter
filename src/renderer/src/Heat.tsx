import { memo, useEffect, useState } from 'react'
import { heatBar } from '../../shared/look'
import type { AxisName, PlayerState, ScriptsInfo, TuningState } from '../../shared/api'

export const BINS = 240

/** Script speed over the current video, refetched when its scripts or fixes change. */
export function useHeat(player: PlayerState, scripts: ScriptsInfo | null, tuning: TuningState | null): number[] {
  const [heat, setHeat] = useState<number[]>([])
  const ms = Math.round(player.duration * 1000)
  useEffect(() => {
    if (!player.loaded || !ms) return setHeat([])
    let live = true
    const t = setTimeout(() => void window.galaxy.device.heatmap(ms, BINS).then((h) => live && setHeat(h)), 60)
    return () => {
      live = false
      clearTimeout(t)
    }
  }, [player.loaded, player.path, ms, scripts, tuning?.revision])
  return heat
}

export const HeatBars = memo(function HeatBars({ heat, played, axis = 'stroke' }: { heat: number[]; played?: number; axis?: AxisName }) {
  return (
    <div className="heat" aria-hidden>
      {heat.map((h, i) => {
        const b = heatBar(h)
        return <i key={i} className={played !== undefined && (i + 0.5) / heat.length <= played ? 'past' : undefined} style={{ height: `${b.height * 100}%`, ['--heat' as string]: `color-mix(in srgb, var(--peak) ${b.peak * 100}%, rgb(from var(--ax-${axis}) r g b / ${b.alpha}))` }} />
      })}
    </div>
  )
})
