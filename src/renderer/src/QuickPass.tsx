import { useEffect, useRef, useState } from 'react'
import { BASE_ID, TIP_ID, type PlayerState, type StudioState, type TrackPart } from '../../shared/api'
import { firstStop, nextStop, onFrame, stopsLeft } from '../../shared/quick'
import { before, beforeLast } from '../../shared/steps'
import type { Draw } from './Studio'

const api = window.galaxy.studio
const cmd = window.galaxy.player.command
const KEY = 'galaxy.placeEvery'
export const EVERY: [string, string][] = [
  ['500', '½'],
  ['1000', '1'],
  ['2000', '2'],
  ['5000', '5'],
  ['10000', '10'],
  ['20000', '20 s'],
  ['0', 'By hand']
]

export interface Quick {
  on: boolean
  /** The part being placed. */
  part: TrackPart | null
  step: number
  setStep: (ms: number) => void
  placed: number
  left: number
  start: () => void
  /** Why it can't start here; null = it can. */
  no: string | null
  /** A click in the picture: its middle goes there. */
  click: (x: number, y: number, covered: boolean) => void
  right: () => void
  covered: () => void
  skip: () => void
  back: () => void
  /** Stops, and tracks again what was placed. */
  done: () => void
}

interface Pass {
  id: number
  section: number
  at: number
  from: number
  to: number
  /** Stops so far, for going back. */
  past: number[]
  placed: number
  /** Points there were before the pass: those are passed over, its own are not. */
  had: number[]
  last: TrackPart
}

/** One part, click after click. Frames come to you; nothing is tracked until the end. */
export function useQuick(studio: StudioState | null, player: PlayerState, draw: Draw, on: boolean): Quick {
  const [step, setStep_] = useState(() => Number(localStorage.getItem(KEY) ?? 5000))
  const [pass, setPass_] = useState<Pass | null>(null)
  const now = useRef<Pass | null>(null)
  const setPass = (p: Pass | null): void => {
    now.current = p
    setPass_(p)
  }
  const busy = useRef(false)
  const stepNow = useRef(step)
  /** The moment on its way to the picture. */
  const want = useRef(0)
  const fps = studio?.fps || 30
  const section = draw.section
  const part = draw.layout.parts.find((p) => p.id === draw.active && p.kind !== 'ignore') ?? null
  const span = draw.scope === 'highlight' && draw.mark ? draw.mark : section ? { from: section.startMs, to: section.endMs } : null
  const no = !section || !draw.editable || studio?.live || draw.preparing || studio?.phase === 'tracking' || studio?.phase === 'cuts' ? 'Not while tracking' : !part ? 'Choose a part first' : before(section, part.id === BASE_ID || part.id === TIP_ID ? [BASE_ID, TIP_ID] : [part.id]).look.length ? 'Analyse it first' : null
  const go = (ms: number): void => {
    want.current = ms
    cmd({ kind: 'seek', seconds: ms / 1000 })
  }
  const setStep = (ms: number): void => {
    localStorage.setItem(KEY, String(ms))
    setStep_(ms)
    stepNow.current = ms
  }
  const start = (): void => {
    if (no || !section || !part || !span || now.current) return
    const had = section.parts.find((p) => p.id === part.id)?.pins ?? []
    const to = Math.min(span.to, section.endMs)
    const here = Math.max(span.from, section.startMs, Math.min(player.time * 1000, to))
    // With every stop placed, or by hand: from here.
    const at = (step ? firstStop(here, step, had, to, fps) : null) ?? onFrame(here, fps)
    cmd({ kind: 'pause' })
    draw.setLoop(false)
    ;(document.activeElement as HTMLElement | null)?.blur()
    setPass({ id: part.id, section: section.id, at, from: here, to, past: [], placed: 0, had, last: part })
    go(at)
  }
  const done = (): void => {
    const p = now.current
    if (!p) return
    setPass(null)
    const s = studio?.sections.find((x) => x.id === p.section)
    const v = s?.parts.find((x) => x.id === p.id)
    if (!s || !v || !p.placed) return
    // After the points have arrived (edits go in order). Followed before: only around them.
    if (v.seen.length) api.redo(s.id, [p.id])
    else {
      const ids = p.id === BASE_ID || p.id === TIP_ID ? [BASE_ID, TIP_ID] : [p.id]
      const b = before(s, ids)
      if (!b.look.length && !b.place.length) api.trackParts(s.id, ids)
    }
  }
  /** The picture shows the moment in question, not one before it. */
  const there = (): boolean => Math.abs(player.time * 1000 - want.current) < 600 / fps
  // Moved on the timeline: once it stays there, that is the moment meant.
  useEffect(() => {
    if (!pass || there()) return
    const t = setTimeout(() => (want.current = onFrame(player.time * 1000, fps)), 350)
    return () => clearTimeout(t)
  }, [player.time, !!pass])
  const frames = (n: number): void => {
    const p = now.current
    const s = p && studio?.sections.find((x) => x.id === p.section)
    if (p && s && !busy.current) go(onFrame(Math.min(s.endMs - 1000 / fps, Math.max(s.startMs, want.current + (n * 1000) / fps)), fps))
  }
  const onward = (p: Pass): void => {
    // By hand it stays where it is.
    if (!stepNow.current) return setPass({ ...p, past: [...p.past, want.current] })
    const next = nextStop(want.current, stepNow.current, p.had, p.to, fps)
    setPass({ ...p, past: [...p.past, want.current], at: next ?? want.current })
    if (next === null) done()
    else go(next)
  }
  const put = async (how: (shown: TrackPart) => TrackPart): Promise<void> => {
    const p = now.current
    if (!p || busy.current || !there()) return
    busy.current = true
    const at = want.current
    try {
      // As it is shown at this very moment; where it is away, as it was last.
      const l = await api.layoutAt(at)
      if (now.current !== p) return
      const shown = l.parts.find((x) => x.id === p.id && !x.gone) ?? p.last
      const b = { ...how({ ...shown, gone: false, partly: false, hid: 0, noLook: false }), id: p.id }
      api.pin(at, [b], null)
      onward({ ...p, placed: p.placed + 1, last: b })
    } finally {
      busy.current = false
    }
  }
  const click = (x: number, y: number, covered: boolean): void => void put((b) => ({ ...b, x: x - b.w / 2, y: y - b.h / 2, covered }))
  const right = (): void => void put((b) => ({ ...b, covered: false }))
  const cover = (): void => void put((b) => ({ ...b, covered: true }))
  const skip = (): void => {
    const p = now.current
    if (p && stepNow.current && !busy.current && there()) onward(p)
  }
  const back = (): void => {
    const p = now.current
    if (!p || busy.current || !p.past.length) return
    const at = p.past[p.past.length - 1]
    // By hand the last point is taken back: it was the last thing done.
    if (!stepNow.current && studio && studio.historyAt > 0) api.goHistory(beforeLast(studio.history, studio.historyAt))
    setPass({ ...p, placed: stepNow.current ? p.placed : Math.max(0, p.placed - 1), at, past: p.past.slice(0, -1) })
    go(at)
  }
  const live = useRef({ right, cover, skip, back, done, frames })
  live.current = { right, cover, skip, back, done, frames }
  const running = !!pass
  useEffect(() => {
    if (!running) return
    const key = (e: KeyboardEvent): void => {
      if (e.metaKey || e.ctrlKey || e.altKey || (e.target as HTMLElement).closest?.('input, textarea, select')) return
      const f = { ' ': live.current.right, c: live.current.cover, Backspace: live.current.back, ArrowUp: live.current.back, ArrowDown: live.current.skip, Enter: live.current.done, Escape: live.current.done }[e.key.length === 1 ? e.key.toLowerCase() : e.key]
      // Nothing else plays, pauses or steps meanwhile.
      e.preventDefault()
      e.stopImmediatePropagation()
      if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') return live.current.frames((e.key === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 10 : 1))
      // Held down, it would run through moments nobody looked at.
      if (!e.repeat) f?.()
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [running])
  // Leaving Studio, another video, or something else playing or tracking ends it.
  const stop = !on || studio?.live || studio?.phase === 'tracking' || studio?.phase === 'cuts' || (pass && studio && !studio.sections.some((s) => s.id === pass.section))
  useEffect(() => {
    if (stop && now.current) setPass(null)
  }, [stop, studio?.video])
  return {
    on: running,
    part: pass?.last ?? part,
    step,
    setStep,
    placed: pass?.placed ?? 0,
    left: pass ? stopsLeft(pass.at, step, pass.had, pass.to, fps) : span && part && section ? ((a) => (a === null ? 0 : stopsLeft(a, step, section.parts.find((p) => p.id === part.id)?.pins ?? [], Math.min(span.to, section.endMs), fps)))(firstStop(Math.max(span.from, Math.min(player.time * 1000, span.to)), step, section.parts.find((p) => p.id === part.id)?.pins ?? [], Math.min(span.to, section.endMs), fps)) : 0,
    start,
    no,
    click,
    right,
    covered: cover,
    skip,
    back,
    done
  }
}
