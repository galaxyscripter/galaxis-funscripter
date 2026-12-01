import { useEffect, useRef, useState } from 'react'
import type { PlayerState, StudioState, TrackSection } from '../../shared/api'
import { KIND_LABELS, nameOf } from '../../shared/parts'
import { bothSeen, followedTo, hud, moments } from '../../shared/steps'
import { Icon } from './Icon'
import { Info } from './Info'
import { Segmented } from './LibraryPanel'
import { EVERY, type Quick } from './QuickPass'
import { inSpan, WHY, type Draw } from './Studio'
import { formatTime } from './useDevice'

const api = window.galaxy.studio
const cmd = window.galaxy.player.command
const seek = (ms: number): void => cmd({ kind: 'seek', seconds: ms / 1000 })
const precise = (ms: number): string => `${formatTime(ms / 1000)}.${Math.floor((ms % 1000) / 100)}`

export const doubtKey = (s: TrackSection): string => `doubts ${s.id} ${s.doubts.map((d) => Math.round(d.from)).join()}`
export const stopKey = (studio: StudioState, s: TrackSection): string => `stopped ${s.id} ${studio.error ?? ''} ${followedTo(s, [])}`

/** Where tracking stopped by itself, ms; null = it didn't. */
export const stoppedAt = (studio: StudioState, s: TrackSection, ids: number[]): number | null => (studio.error || s.status === 'needs' ? followedTo(s, ids) : null)

/** What to do next, above the timeline. One element, about one thing; it can be dragged aside. */
export function TrackHud({ studio, draw, quick, player, room, aside }: { studio: StudioState; draw: Draw; quick: Quick; player: PlayerState; room: { w: number; h: number }; aside: boolean }) {
  const s = draw.section
  const [off, setOff] = useState({ x: 0, y: 0 })
  const from = useRef<{ x: number; y: number } | null>(null)
  const ref = useRef<HTMLDivElement>(null)
  const ids = draw.ids
  const stopped = s ? stoppedAt(studio, s, ids) : null
  const kind =
    !s || draw.tab !== 'Track' || s.status === 'rest'
      ? null
      : hud(s, ids, {
          placing: quick.on,
          analysing: draw.analysing.length > 0,
          busy: studio.phase === 'tracking' || studio.phase === 'cuts' || studio.live || draw.preparing,
          stopped: stopped !== null && !draw.hushed.includes(stopKey(studio, s)),
          chosen: !!draw.doubt,
          unsure: s.doubts.length > 0 && !draw.hushed.includes(doubtKey(s))
        })
  // Something else to do starts where it belongs.
  useEffect(() => setOff({ x: 0, y: 0 }), [kind])
  if (!s || !kind) return null
  const width = Math.min(620, room.w - 24)
  // Beside the zoom buttons where there is room, else above them.
  const bottom = (room.w - width) / 2 > 150 ? 34 : 76
  const what = [...new Set(s.parts.filter((p) => (kind === 'analysing' ? draw.analysing : ids).includes(p.id)).map((p) => (p.kind === 'base' || p.kind === 'tip' ? (bothSeen(s) && draw.ends !== 'both' ? `the ${draw.ends}` : 'base & tip') : KIND_LABELS[p.kind].split(' / ')[0].toLowerCase())))].join(', ')
  return (
    <div
      ref={ref}
      className={`track-hud ${kind}${aside ? ' aside' : ''}`}
      role="group"
      aria-label="What to do next"
      style={{ width, bottom, translate: `calc(-50% + ${off.x}px) ${off.y}px` }}
      onDoubleClick={(e) => e.target === e.currentTarget && setOff({ x: 0, y: 0 })}
      onPointerDown={(e) => {
        e.stopPropagation()
        if (e.button !== 0 || (e.target as HTMLElement).closest('button, input, .hud-line')) return
        from.current = { x: e.clientX - off.x, y: e.clientY - off.y }
        e.currentTarget.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => {
        e.stopPropagation()
        if (!from.current) return
        // It stays in the picture.
        const h = ref.current!.offsetHeight
        const [mx, top] = [(room.w - width) / 2, room.h - bottom - h]
        setOff({ x: Math.min(mx, Math.max(-mx, e.clientX - from.current.x)), y: Math.min(bottom - 22, Math.max(-top, e.clientY - from.current.y)) })
      }}
      onPointerUp={(e) => {
        e.stopPropagation()
        from.current = null
      }}
      onPointerCancel={() => (from.current = null)}
    >
      {kind === 'place' ? (
        <Place quick={quick} draw={draw} player={player} />
      ) : kind === 'analysing' ? (
        <>
          <div className="hud-row">
            <b>Analysing {what}</b>
            <span className="hud-side">
              {Math.round(studio.progress * 100)}%{studio.speed > 0.1 && ` · ${studio.speed >= 3 ? Math.round(studio.speed) : studio.speed.toFixed(1)}×`}
            </span>
            <button className="button compact" onClick={() => api.cancel()}>
              Cancel
            </button>
          </div>
          <div className="bar" role="progressbar" aria-valuenow={Math.round(studio.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
            <div style={{ width: `${studio.progress * 100}%` }} />
          </div>
        </>
      ) : kind === 'stopped' ? (
        <div className="hud-row">
          <Icon name="warning" size={18} />
          <p>
            <b>Tracking stopped at {precise(stopped!)}</b>
            <small>{studio.error ?? 'Nothing clear to follow here. Put the boxes on it and track again.'}</small>
          </p>
          <button className="button compact" onClick={() => draw.hush(stopKey(studio, s))}>
            Not now
          </button>
          <button className="button compact" disabled={!ids.length} onClick={draw.track}>
            Track again
          </button>
        </div>
      ) : kind === 'new' ? (
        <div className="hud-row">
          <p>
            <b>
              New: {what} <Info id="moments" />
            </b>
            <small>Put it right at a moment where it can be seen well. Dots and an outline help.</small>
          </p>
          <button className="button big primary" disabled={!draw.editable} onClick={() => draw.analyse(s.parts.filter((p) => ids.includes(p.id) && !p.seen.length && !p.looked).map((p) => p.id))}>
            <Icon name="search" size={16} /> Analyse {what}
          </button>
        </div>
      ) : kind === 'moments' ? (
        <Moments draw={draw} player={player} s={s} what={what} />
      ) : (
        <Unsure draw={draw} player={player} s={s} />
      )}
    </div>
  )
}

/** A line of moments that scrolls sideways and keeps the one at hand in view. */
function Line({ items, at }: { items: { ms: number; done?: boolean; amber?: boolean; onClick: () => void }[]; at: number }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const el = ref.current
    const c = el?.children[at] as HTMLElement | undefined
    if (el && c) el.scrollTo({ left: c.offsetLeft - el.clientWidth / 2 + c.offsetWidth / 2, behavior: 'smooth' })
  }, [at, items.length])
  const by = (n: number): void => ref.current?.scrollBy({ left: n * ref.current.clientWidth * 0.8, behavior: 'smooth' })
  return (
    <div className="hud-line" onWheel={(e) => (e.stopPropagation(), e.deltaX || ref.current?.scrollBy({ left: e.deltaY }))}>
      <button className="icon-button small" title="Earlier" onClick={() => by(-1)}>
        <Icon name="chevron-left" size={16} label="Earlier" />
      </button>
      <div ref={ref}>
        {items.map((m, i) => (
          <button key={m.ms} className={`hud-chip${i === at ? ' on' : ''}${m.done ? ' done' : ''}${m.amber ? ' amber' : ''}`} onClick={m.onClick}>
            {m.done && <Icon name="check" size={11} />} {formatTime(m.ms / 1000)}
          </button>
        ))}
      </div>
      <button className="icon-button small" title="Later" onClick={() => by(1)}>
        <Icon name="chevron-right" size={16} label="Later" />
      </button>
    </div>
  )
}

function Moments({ draw, player, s, what }: { draw: Draw; player: PlayerState; s: TrackSection; what: string }) {
  const all = moments(s, draw.ids)
  const now = player.time * 1000
  const at = all.findIndex((m) => Math.abs(m.ms - now) < 60)
  const done = all.filter((m) => m.done).length
  const here = at >= 0 ? all[at] : null
  const next = all.find((m, i) => !m.done && i > at) ?? all.find((m, i) => !m.done && i !== at)
  const back = all.filter((m) => m.ms < now - 60).pop()
  const tracked = s.parts.filter((p) => draw.ids.includes(p.id)).every((p) => p.seen.length)
  return (
    <>
      <div className="hud-row">
        <Icon name="search" size={17} />
        <b>
          Place {what} at these moments <Info id="moments" />
        </b>
        <span className="hud-side">
          {done} of {all.length}
        </span>
      </div>
      <Line items={all.map((m) => ({ ms: m.ms, done: m.done, onClick: () => seek(m.ms) }))} at={at >= 0 ? at : all.findIndex((m) => !m.done)} />
      <div className="hud-row">
        <small>{here && !here.done ? 'Put the box right, or say it is covered or off screen.' : here ? 'Placed.' : 'It looks different at each of them.'}</small>
        <span className="hud-side" />
        {tracked && (
          <button className="button compact" title="It was tracked before: these are only suggestions" onClick={() => api.skipMoment(s.id, null, draw.ids)}>
            Put away
          </button>
        )}
        <button className="icon-button" disabled={!back} title="The moment before" onClick={() => back && seek(back.ms)}>
          <Icon name="chevron-left" size={16} label="The moment before" />
        </button>
        {here && !here.done ? (
          <>
            <button className="button compact" title="On without placing it" onClick={() => (api.skipMoment(s.id, here.ms, here.parts), next && seek(next.ms))}>
              Skip
            </button>
            <button className="button compact" disabled={!draw.editable} onClick={() => (draw.keep(draw.layout, here.parts), next && setTimeout(() => seek(next.ms), 120))}>
              <Icon name="check" size={15} /> Right{next ? ', next' : ''}
            </button>
          </>
        ) : (
          <button className="button compact" disabled={!next} onClick={() => next && seek(next.ms)}>
            Go to the next
          </button>
        )}
      </div>
    </>
  )
}

function Unsure({ draw, player, s }: { draw: Draw; player: PlayerState; s: TrackSection }) {
  const now = player.time * 1000
  const list = s.doubts
  const at = draw.doubt ? list.findIndex((d) => Math.abs(d.from - draw.doubt!.was.from) < 5) : list.findIndex((d) => now >= d.from - 40 && now <= d.to + 40)
  const pick = (d: (typeof list)[number]): void => {
    draw.setDoubt({ from: d.from, to: d.to, was: { from: d.from, to: d.to }, why: d.why })
    seek(d.from)
  }
  const d = draw.doubt
  const next = list[at + 1] ?? list.find((_, i) => i !== at)
  const then = (f: () => void) => (): void => {
    f()
    if (next && next !== list[at]) pick(next)
    else draw.setDoubt(null)
  }
  return (
    <>
      <div className="hud-row">
        <Icon name="warning" size={17} />
        <b>
          Unsure <Info id="unsure" />
        </b>
        <span className="hud-side">{d ? inSpan(d) : `${list.length} stretch${list.length === 1 ? '' : 'es'}`}</span>
      </div>
      {list.length > 0 && <Line items={list.map((x) => ({ ms: x.from, amber: true, onClick: () => pick(x) }))} at={at} />}
      <div className="hud-row">
        <small>{d ? `${WHY[d.why].replace('Unsure: a', 'A').replace('Unsure: f', 'F')}. Drag its white ends to change what is retracked.` : 'The boxes may be wrong here.'}</small>
        <span className="hud-side" />
        <button className="button compact" onClick={() => (draw.setDoubt(null), draw.hush(doubtKey(s)))}>
          Not now
        </button>
        {d ? (
          <>
            <button className="button compact" onClick={then(() => api.trust((d.was.from + d.was.to) / 2))}>
              Looks right
            </button>
            <button className="button compact amber" onClick={() => (api.retrack(d.from, d.to, draw.ids), draw.setDoubt(null))}>
              Retrack
            </button>
          </>
        ) : (
          <button className="button compact" onClick={() => pick(list[Math.max(0, at)])}>
            Look at {list.length === 1 ? 'it' : 'them'}
          </button>
        )}
      </div>
    </>
  )
}

function Place({ quick, draw, player }: { quick: Quick; draw: Draw; player: PlayerState }) {
  const p = quick.part
  if (!p) return null
  const hand = !quick.step
  const name = nameOf(p, draw.layout.parts).split(' / ')[0].toLowerCase()
  return (
    <>
      <div className="hud-row">
        <b>{hand ? `Go anywhere and click where the ${name} is` : `Click where the ${name} is`}</b>
        <span className="num">{precise(player.time * 1000)}</span>
        <span className="hud-side quick-count">{hand ? `${quick.placed} placed` : quick.left ? `${quick.left} to go` : 'the last one'}</span>
      </div>
      <div className="hud-row">
        <small>Every</small>
        <Segmented value={String(quick.step)} options={EVERY} onChange={(v) => quick.setStep(Number(v))} />
      </div>
      <div className="hud-row">
        <button className="button compact" onClick={quick.right} title="The box is right as it is: kept">
          Right <kbd>Space</kbd>
        </button>
        <button className="button compact" onClick={quick.covered} title="Something is in front of it (⇧ click: covered, and it is there)">
          Covered <kbd>C</kbd>
        </button>
        {hand ? (
          <button className="button compact" disabled={!quick.placed} onClick={quick.back} title="Takes the last point back">
            Take back <kbd>⌫</kbd>
          </button>
        ) : (
          <>
            <button className="button compact" onClick={quick.back} title="Back one; clicking again replaces it">
              Back <kbd>↑</kbd>
            </button>
            <button className="button compact" onClick={quick.skip} title="On without placing it">
              Skip <kbd>↓</kbd>
            </button>
          </>
        )}
        <small title="⇧ for ten">← → frames</small>
        <span className="hud-side" />
        <button className="button compact active" onClick={quick.done}>
          {quick.placed ? 'Done, track' : 'Done'} <kbd>Esc</kbd>
        </button>
      </div>
    </>
  )
}
