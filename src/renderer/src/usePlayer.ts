import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react'
import type { PlayerState } from '../../shared/api'

const INITIAL: PlayerState = {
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

/** Live playback state from the main process. */
export function usePlayerState(): PlayerState {
  const [state, setState] = useState<PlayerState>(INITIAL)
  useEffect(() => {
    void window.galaxy.player.state().then(setState)
    return window.galaxy.player.onState(setState)
  }, [])
  return state
}

let until = 0
/** Covers the picture for at least so long. */
export function covered(ms: number): void {
  until = Math.max(until, performance.now() + ms)
  document.documentElement.classList.add('moving')
}

/** Keeps the native video view lined up with `ref`'s box. While the box moves or changes its size, a cover lies over the
 *  picture; the video is put in its new place once, underneath, and shown when it has been drawn there. */
export function useVideoRect(ref: RefObject<HTMLElement | null>, visible: boolean): void {
  const last = useRef('')
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    let frame = 0
    let seen = ''
    let changed = 0
    let sentAt = 0
    // Checked every frame: cheap, and catches layout changes ResizeObserver misses (moves, transitions).
    const loop = (): void => {
      frame = requestAnimationFrame(loop)
      const r = el.getBoundingClientRect()
      const rect = { x: r.left, y: r.top, width: r.width, height: r.height, visible }
      const key = JSON.stringify(rect)
      const now = performance.now()
      if (key !== seen) {
        // Nothing to cover before it was anywhere, or with no video in it.
        if (seen && el.classList.contains('has-video')) covered(0)
        seen = key
        changed = now
      }
      const cover = document.documentElement.classList.contains('moving')
      // At rest for a moment, and nothing more is announced.
      const rest = !cover || (now - changed > SETTLE && now > until)
      if (rest && key !== last.current) {
        last.current = key
        sentAt = now
        window.galaxy.player.setRect(rect)
      }
      if (cover && rest && now - sentAt > DRAWN) document.documentElement.classList.remove('moving')
    }
    loop()
    return () => cancelAnimationFrame(frame)
  }, [ref, visible])
}
/** Still for so long = it has come to rest (ms). */
const SETTLE = 80
/** What the video needs to be drawn in a new place (ms). */
const DRAWN = 160
