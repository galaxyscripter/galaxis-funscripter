import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { type TrackDriver, BASE_ID, TIP_ID, TRACK_AXES, type AxisShape, type GenOptions, type PartKind, type PartView, type PlayerState, type StudioOutput, type StudioState, type TrackAxis, type TrackPart, type TrackSection, type TuningState } from '../../shared/api'
import { shapeAt } from '../../shared/adjust'
import { automatic, sources, toggled, centre, drives, KIND_LABELS, nameOf, newPart, pairs } from '../../shared/parts'
import { AS_TRACKED, cleanShape, isPlain } from '../../shared/shape'
import { before, firstOthers, FACE, oval, points, type PointKind, coverPoints, coveredBy, dotBits, free, bothSeen, headline, type Todo, type Ends, together, lookPoints, chips, followed, from, GROUPS, madeState } from '../../shared/steps'
import { Check, Switch } from './Fields'
import { Icon } from './Icon'
import { Info } from './Info'
import type { Quick } from './QuickPass'
import { doubtKey, stopKey, stoppedAt } from './TrackHud'
import { Names, ViewMenu } from './StudioTools'
import { counterpart, driversFor, genFor, letter, sameView, sceneColour, sceneName, sceneOf, scenes, viewName } from '../../shared/scenes'
import { Popover, Segmented } from './LibraryPanel'
import { Tabs } from './SettingsPopup'
import { RangeSlider, Slider } from './Slider'
import { BG, freeCuts, inSpan, STUDIO_TABS, WHY, type Draw, type Scope, type Stretch } from './Studio'
import { AXIS_LABELS, formatTime, useTuning } from './useDevice'
import { ViewBadge } from './ViewBadge'
import { HeatBars } from './Heat'
import { heatOf } from '../../shared/look'
import { Fold, found, Glide, usePage } from './Motion'

const api = window.galaxy.studio
const cmd = window.galaxy.player.command
/** Below this an axis starts unticked. */
const WEAK = 0.4

interface Props {
  studio: StudioState
  draw: Draw
  quick: Quick
  player: PlayerState
  tuning: TuningState | null
}

export function StudioPanel({ studio, draw, quick, player, tuning }: Props) {
  const s = draw.section
  const page = usePage(STUDIO_TABS, draw.tab)
  return (
    <aside className="panel studio-panel" aria-label="Studio">
      {player.loaded && s ? (
        <>
          {draw.tab === 'Save' ? <SaveHeader studio={studio} player={player} /> : <Header studio={studio} draw={draw} s={s} tuning={tuning} />}
          <div className={`panel-body${page}`} key={draw.tab}>
            {draw.tab === 'Sections' ? (
              <Sections studio={studio} draw={draw} s={s} />
            ) : draw.tab === 'Track' ? (
              <Track studio={studio} draw={draw} quick={quick} player={player} s={s} />
            ) : draw.tab === 'Generate' ? (
              <Generate key={studio.video ?? ''} studio={studio} draw={draw} s={s} />
            ) : draw.tab === 'Adjust' ? (
              <Adjust studio={studio} draw={draw} player={player} />
            ) : (
              <Save studio={studio} player={player} />
            )}
          </div>
          {draw.tab === 'Track' && <TrackFoot studio={studio} draw={draw} quick={quick} player={player} s={s} />}
          {draw.tab === 'Generate' && <GenerateFoot studio={studio} draw={draw} s={s} />}
          {draw.tab === 'Adjust' && <AdjustFoot studio={studio} draw={draw} />}
        </>
      ) : (
        <div className="panel-body">
          <p className="hint">{player.loaded ? 'Reading the video…' : 'Open a video to track it.'}</p>
        </div>
      )}
    </aside>
  )
}

// ── Header: the section at the playhead ─────────────────────────────────────

const STATUS: Record<TrackSection['status'], string> = { waiting: 'not tracked', tracking: 'tracking…', tracked: '', rest: 'rest', needs: 'nothing clear' }

function Header({ studio, draw, s, tuning }: { studio: StudioState; draw: Draw; s: TrackSection; tuning: TuningState | null }) {
  const scene = sceneOf(studio.sections, s.id)!
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const close = useCallback(() => setMenu(null), [])
  const done = s.parts.filter((p) => p.stage === 'confirmed').length
  const same = sameView(studio.sections, s)
  const busy = studio.phase === 'tracking' || studio.phase === 'cuts'
  return (
    <header className="studio-head">
      <div className="studio-where">
        {draw.mark ? (
          <div>
            <b>Highlight</b>
            <span>
              {inSpan(draw.mark)} · in {sceneName(scene)} › {viewName(studio.sections, s)}
            </span>
          </div>
        ) : (
          <div>
            <b>
              <i className="part-dot" style={{ background: sceneColour(scene, scenes(studio.sections)) || 'var(--off)' }} /> {sceneName(scene)} <em>›</em> <ViewBadge sections={studio.sections} s={s} /> {s.label}
            </b>
            <span>
              {inSpan({ from: s.startMs, to: s.endMs })}
              {STATUS[s.status] ? ` · ${STATUS[s.status]}` : !done && s.seen.length ? ' · tracked' : done ? ` · ${done} part${done === 1 ? '' : 's'} confirmed` : ''}
            </span>
          </div>
        )}
        {draw.mark && (
          <div className="inline">
            <button
              className="button compact"
              disabled={busy}
              onClick={() => {
                api.addMarker(draw.mark!.to)
                api.addMarker(draw.mark!.from)
                draw.setTool('select')
              }}
            >
              Make it a view
            </button>
            <button className="button compact" title="Esc" onClick={() => draw.setTool('select')}>
              Deselect
            </button>
          </div>
        )}
        {!draw.mark && (
          <div className="pop-anchor">
            <button className="button compact" title="What happens here, and which view it is (double-click in the timeline)" onClick={(e) => setMenu({ x: e.clientX - 260, y: e.clientY })}>
              Rename
            </button>
          </div>
        )}
        {menu && <ViewMenu studio={studio} s={s} at={menu} onClose={close} below />}
      </div>
      {!draw.mark && (draw.tab === 'Track' || draw.tab === 'Generate' || draw.tab === 'Adjust') && same.length > 1 && (
        <Segmented
          value={draw.all ? 'all' : 'one'}
          options={[
            ['one', `Only ${viewName(studio.sections, s)}`],
            ['all', `All ${same.length} of view ${letter(s.camera)}`]
          ]}
          onChange={(v) => draw.setAll(v === 'all')}
        />
      )}
    </header>
  )
}

/** Saving is about the whole video. */
function SaveHeader({ studio, player }: { studio: StudioState; player: PlayerState }) {
  const title = player.path?.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, '') ?? ''
  const done = studio.sections.filter((s) => TRACK_AXES.some((a) => studio.made[a]?.where.some((w) => w.from < s.endMs - 1 && w.to > s.startMs + 1))).length
  return (
    <header className="studio-head">
      <div className="studio-where">
        <div>
          <b title={title}>{title}</b>
          <span>
            {formatTime(player.duration)} · {done} of {studio.sections.length} view{studio.sections.length === 1 ? '' : 's'} scripted
          </span>
        </div>
      </div>
    </header>
  )
}

// ── Sections: what happens, and the camera views in it ──────────────────────

function Sections({ studio, draw, s }: { studio: StudioState; draw: Draw; s: TrackSection }) {
  const scene = sceneOf(studio.sections, s.id)!
  const busy = studio.phase === 'tracking' || studio.phase === 'cuts'
  const cuts = freeCuts(studio)
  const state = (x: TrackSection): [string, string] => {
    const made = Object.values(studio.made).some((m) => m?.where.some((w) => w.from < x.endMs - 1 && w.to > x.startMs + 1))
    return made ? ['generated', 'done'] : x.seen.length ? ['tracked', ''] : ['to track', 'todo']
  }
  return (
    <>
      <section className="card-block">
        <Names studio={studio} s={s} />
      </section>
      <section className="card-block">
        <span className="card-title">
          Views in the video <span className="hint end">{studio.sections.length}</span>
        </span>
        <div className="view-list">
          {studio.sections.map((x) => (
            <button key={x.id} className={x.id === s.id ? 'on' : ''} title={sceneName(sceneOf(studio.sections, x.id)!)} onClick={() => cmd({ kind: 'seek', seconds: x.startMs / 1000 + 0.02 })}>
              <ViewBadge sections={studio.sections} s={x} />
              <b>{x.label}</b>
              <small>{formatTime(x.startMs / 1000)} – {formatTime(x.endMs / 1000)}</small>
              <small className={`state ${state(x)[1]}`}>{state(x)[0]}</small>
            </button>
          ))}
        </div>
      </section>
      <p className="hint">The same view in another section shares its tracking: give both the same letter.</p>
      <div className="pinned column">
        {(studio.phase === 'tracking' || studio.phase === 'cuts') && <Progress studio={studio} />}
        <div className="studio-pair">
          <button className="button primary big" disabled={busy} title="A new view starts at the playhead (K)" onClick={() => api.addMarker(draw.now())}>
            Split here
          </button>
          {!studio.scanned ? (
            <button className="button big" disabled={busy} onClick={() => api.findCuts()}>
              Find the cuts
            </button>
          ) : (
            <button className="button big" disabled={busy || !cuts.length} onClick={() => api.useCuts()}>
              {cuts.length ? `Split at ${cuts.length} cut${cuts.length === 1 ? '' : 's'}` : 'No more cuts'}
            </button>
          )}
        </div>
        <button className="button" disabled={busy || scene.sections[0].id === s.id} onClick={() => api.scene(s.id, 'new')}>
          A new section starts at {viewName(studio.sections, s)}
        </button>
      </div>
    </>
  )
}

// ── Track: one part at a time, or all that are open ─────────────────────────

const SPEEDS: [string, string][] = [
  ['0.25', '¼×'],
  ['0.5', '½×'],
  ['1', '1×'],
  ['2', '2×'],
  ['4', '4×']
]

const MENU: [string, PartKind[]][] = [
  ['Moves the stroke', ['head', 'left', 'right', 'hips', 'chest', 'custom']],
  ['His', ['base', 'belly', 'legs']]
]

function Track({ studio, draw, quick, player, s }: { studio: StudioState; draw: Draw; quick: Quick; player: PlayerState; s: TrackSection }) {
  const [menu, setMenu] = useState(false)
  const list = chips(s)
  const on = s.parts.find((p) => p.id === draw.active && p.kind !== 'ignore')
  // For this part only: the next one starts with both again.
  useEffect(() => draw.setEnds('both'), [on && (on.kind === 'base' || on.kind === 'tip'), s.id])
  const part = draw.layout.parts.find((p) => p.id === on?.id)
  const running = (studio.phase === 'cuts' || studio.phase === 'tracking') && !studio.live
  const line = (p: PartView): boolean => p.kind === 'base' || p.kind === 'tip'
  const sameAs = (p: PartView): PartView[] => (line(p) ? list.filter(line) : [p])
  const mine = on ? sameAs(on) : []
  // Analysed first: until then only where it is, its dots and its outline.
  const locked = !!on && (before(s, mine.map((p) => p.id)).look.length > 0)
  const wait = draw.analysing.length > 0 || quick.on || running || studio.live || draw.preparing
  if (s.status === 'rest') return <p className="hint">This view rests, so nothing is followed in it. “No rests here” in the timeline’s ⋯ menu opens it.</p>
  const add = (k: PartKind): void => {
    const kinds = k === 'base' ? (['base', 'tip'] as const).filter((x) => !list.some((p) => p.kind === x)) : [k]
    const made = kinds.map((x) => ({ ...newPart(x, draw.layout.parts), ...PLACES[x] }))
    draw.add(made)
    draw.setActive(made[0].id)
    setMenu(false)
  }
  return (
    <>
      <div className="steps" role="tablist" aria-label="Parts" inert={wait}>
        {list
          .filter((p) => p.kind !== 'tip' || !list.some((q) => q.kind === 'base'))
          .map((p) => {
            const all = sameAs(p)
            const open = all.some((q) => q.id === draw.active)
            const stage = all.every((q) => q.stage === 'confirmed') ? 'confirmed' : all.some((q) => q.stage === 'check') ? 'check' : p.stage === 'confirmed' ? 'open' : p.stage
            const seen = all.filter((q) => q.seen.length)
            const news = all.reduce((n, q) => n + q.fresh.length, 0)
            const k = together(p.kind)
            const name = line(p) ? 'Base & tip' : KIND_LABELS[p.kind]
            const ticked = draw.picked.includes(k)
            const open_ = before(s, all.map((q) => q.id))
            const todo_ = news && seen.length ? `${news} new point${news === 1 ? '' : 's'} since it was tracked` : open_.look.length ? 'To be analysed' : open_.place.length ? `${open_.place.length} moment${open_.place.length === 1 ? '' : 's'} to place` : ''
            return (
              <div key={p.id} className="step">
                <button role="tab" aria-selected={open} className={`${open ? 'on' : ''} ${stage}`} onClick={() => !open && draw.setActive(p.id)}>
                  <span>
                    {stage === 'confirmed' ? <Icon name="check" size={13} /> : stage === 'check' ? <Icon name="warning" size={13} /> : null}
                    {name}
                    {todo_ && <i className="todo-dot" role="img" aria-label={todo_} title={todo_} />}
                  </span>
                </button>
                <button className={`tick${ticked ? ' on' : ''}`} role="checkbox" aria-checked={ticked} aria-label={`Track ${name}`} title={ticked ? `Don’t track ${name.toLowerCase()}` : `Track ${name.toLowerCase()}`} onClick={() => draw.pick(k)}>
                  {ticked && <Icon name="check" size={11} />}
                </button>
              </div>
            )
          })}
        <div className="pop-anchor">
          <button className="add" disabled={!draw.editable} aria-expanded={menu} onClick={() => setMenu((v) => !v)}>
            <span>
              <Icon name="plus" size={14} /> Add part
            </span>
          </button>
          {menu && (
            <Popover onClose={() => setMenu(false)}>
              {MENU.map(([name, kinds]) => (
                <div key={name}>
                  <p className="menu-label">{name}</p>
                  {kinds.map((k) => (
                    <button key={k} className="menu-item" disabled={k !== 'custom' && list.some((p) => p.kind === k) && (k !== 'base' || list.some((p) => p.kind === 'tip'))} onClick={() => add(k)}>
                      <span>{k === 'base' ? 'Base & tip' : KIND_LABELS[k]}
                      </span>
                    </button>
                  ))}
                </div>
              ))}
            </Popover>
          )}
        </div>
      </div>
      {list.length === 0 && <span className="set-hint">Go to a moment where what you want to track can be seen well, and add it. Best in this order: hands and head (what is on top), then the stomach if it can be seen, then base and tip. His stomach and legs move nothing by themselves: they hold the base steady, and the stomach says how far the shaft leans.</span>}
      <div inert={wait || locked} className="gated">
        <Extras draw={draw} />
      </div>
      {on && line(on) && mine.length > 1 && <Segmented value={on.kind} options={[['base', 'Base'], ['tip', 'Tip']]} onChange={(k) => draw.setActive(mine.find((p) => p.kind === k)!.id)} />}
      {on && part && <PartCard key={on.id} p={part} v={on} draw={draw} player={player} s={s} quick={quick} locked={locked} wait={wait} />}
    </>
  )
}

function Progress({ studio, what }: { studio: StudioState; what?: string }) {
  const cuts = studio.phase === 'cuts'
  return (
    <section className="track-progress">
      <div className="set-label">
        <span>{studio.paused ? 'Paused' : cuts ? (studio.scanned ? 'Looking through it…' : 'Looking through the video…') : what ? `Tracking ${what}` : 'Tracking…'}</span>
        <span>
          {Math.round(studio.progress * 100)}%{studio.speed > 0.1 && ` · ${studio.speed >= 3 ? Math.round(studio.speed) : studio.speed.toFixed(1)}×`}
        </span>
      </div>
      <div className="bar" role="progressbar" aria-valuenow={Math.round(studio.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
        <div style={{ width: `${studio.progress * 100}%` }} />
      </div>
      <div className="studio-pair">
        <button className="button big" onClick={() => api.pause(!studio.paused)}>
          {studio.paused ? 'Resume' : 'Pause'}
        </button>
        <button className="button big" onClick={() => api.cancel()}>
          Cancel
        </button>
      </div>
    </section>
  )
}

/** The bottom of the Track step: tracking, and what stands in its way. Always in the same place. */
function TrackFoot({ studio, draw, quick, player, s }: { studio: StudioState; draw: Draw; quick: Quick; player: PlayerState; s: TrackSection }) {
  const { ids } = draw
  const running = (studio.phase === 'cuts' || studio.phase === 'tracking') && !studio.live
  const line = (p: PartView): boolean => p.kind === 'base' || p.kind === 'tip'
  const todo = before(s, ids)
  const ready = !todo.look.length && !todo.place.length
  const here = followed(s, ids, player.time * 1000)
  const any = s.parts.some((p) => ids.includes(p.id) && p.seen.length)
  const news = s.parts.filter((p) => p.kind !== 'ignore' && p.seen.length && p.fresh.length)
  const fresh = news.reduce((n, p) => n + p.fresh.length, 0)
  const name = (p: PartView): string => (line(p) ? (bothSeen(s) && draw.ends !== 'both' ? `only the ${draw.ends}` : 'base & tip') : KIND_LABELS[p.kind].split(' / ')[0].toLowerCase())
  const what = [...new Set(s.parts.filter((p) => ids.includes(p.id)).map(name))].join(', ')
  const first = firstOthers(s, ids)
  const stopped = stoppedAt(studio, s, ids)
  // With all of a view: which of them can be tracked, and what the first of the others needs.
  const want = s.parts.filter((p) => ids.includes(p.id)).map((p) => p.kind)
  const group = draw.group.map((x) => {
    const mine = x.parts.filter((p) => want.includes(p.kind) && p.pins.length).map((p) => p.id)
    const b = before(x, mine)
    return { x, need: !want.length || mine.length < want.length ? 'needs its first box' : b.look.length ? 'to be analysed' : b.place.length ? `${b.place.length} to place` : '' }
  })
  const able = group.filter((g) => !g.need)
  if (!s.parts.some((p) => p.kind !== 'ignore') || s.status === 'rest') return null
  if (running && !draw.analysing.length)
    return (
      <footer className="studio-foot">
        <Progress studio={studio} what={what} />
      </footer>
    )
  const off = !ids.length || !ready || draw.analysing.length > 0 || quick.on
  const goTo = (ms: number): void => cmd({ kind: 'seek', seconds: ms / 1000 })
  const some = (n: number, one: string): string => `${n} ${one}${n === 1 ? '' : 's'}`
  // All that could be looked at; the line says the most pressing of it, the menu all of it.
  const hidden = s.doubts.length > 0 && draw.hushed.includes(doubtKey(s)) && !draw.doubt
  const lacking = draw.all ? group.filter((g) => g.need && g.x.id !== s.id) : []
  const list: (Todo & { row?: React.ReactNode })[] = [
    ...(stopped !== null ? [{ tone: 'stop' as const, text: `Tracking stopped at ${formatTime(stopped / 1000)}`, row: <button className="button compact" onClick={() => (goTo(stopped), draw.hush(stopKey(studio, s), true))}>Go there</button> }] : []),
    ...(fresh > 0
      ? [
          {
            tone: 'amber' as const,
            text: `${some(fresh, 'new point')} since it was tracked`,
            row: (
              <button className="button amber compact" title="Follows again from the point before to the point after, from both sides" onClick={() => api.redo(s.id, news.map((p) => p.id))}>
                Track again
              </button>
            )
          }
        ]
      : []),
    ...(hidden ? [{ tone: 'amber' as const, text: s.doubts.length === 1 ? '1 unsure stretch' : `${s.doubts.length} unsure stretches`, row: <button className="button compact" onClick={() => draw.hush(doubtKey(s), true)}>Show</button> }] : []),
    ...(lacking.length ? [{ tone: 'amber' as const, text: lacking.length === 1 ? `${viewName(studio.sections, lacking[0].x)} needs something` : `${lacking.length} views need something` }] : []),
    ...(ready && first.length > 0 ? [{ tone: 'amber' as const, text: `${what.charAt(0).toUpperCase() + what.slice(1)}: best after ${first.map((k) => KIND_LABELS[k].split(' / ')[0].toLowerCase()).join(' and ')}` }] : [])
  ]
  const top = headline(list)
  // The part in hand: base and tip are one.
  const now_ = s.parts.find((p) => p.id === draw.active && p.kind !== 'ignore')
  const mine = now_ ? (line(now_) ? s.parts.filter(line) : [now_]) : []
  const mineName = now_ ? (line(now_) ? 'Base & tip' : KIND_LABELS[now_.kind].split(' / ')[0]) : ''
  const analysed = mine.length > 0 && mine.every((p) => p.looked || p.seen.length) && mine.some((p) => p.pins.length)
  const followed_ = mine.some((p) => p.seen.length)
  const confirmed = mine.length > 0 && mine.every((p) => p.stage === 'confirmed')
  const next_ = s.parts.find((p) => p.kind !== 'ignore' && p.seen.length && p.stage !== 'confirmed' && !mine.includes(p))
  const rest = (
    <>
      {analysed && (
        <TodoRow icon="search" text={`${mineName} was analysed`}>
          <button className="button compact" disabled={!draw.editable} title="Finds the moments where it looks least like at any point so far" onClick={() => draw.analyse(mine.map((p) => p.id))}>
            Analyse again
          </button>
        </TodoRow>
      )}
      {followed_ && (
        <TodoRow icon="check" text={confirmed ? `${mineName} is confirmed` : `${mineName} is right everywhere`}>
          <button
            className="button compact"
            disabled={running || studio.live}
            onClick={() => {
              mine.forEach((p) => api.confirm(s.id, p.id, !confirmed))
              if (!confirmed && next_) draw.setActive(next_.id)
            }}
          >
            {confirmed ? 'Open it again' : 'Confirm'}
          </button>
        </TodoRow>
      )}
    </>
  )
  const plain = quick.on
    ? { icon: 'cursor', text: `Placing ${quick.part ? KIND_LABELS[quick.part.kind].split(' / ')[0].toLowerCase() : ''} by clicks` }
    : draw.analysing.length > 0
      ? { icon: 'search', text: 'Analysing. Tracking opens afterwards' }
      : !ids.length
        ? { icon: 'check', text: 'Tick the parts to track' }
        : todo.look.length
          ? { icon: 'search', text: `Analyse ${what} first` }
          : todo.place.length
            ? { icon: 'check', text: `${some(todo.place.length, 'moment')} still to place` }
            : null
  return (
    <footer className="studio-foot">
      {draw.preparing ? (
        <>
          <Status dot text={`Getting ready · ${Math.max(0, (studio.liveAt - player.time * 1000) / 1000).toFixed(1)} s ahead`} />
          <button className="button big" onClick={draw.pause}>
            Cancel
          </button>
        </>
      ) : studio.live ? (
        <>
          <Status dot text="Tracking along" />
          <div className="split-button">
            <button className="button primary big" onClick={draw.pause}>
              <Icon name="pause" size={16} /> Pause to correct
            </button>
            <Speed draw={draw} />
          </div>
        </>
      ) : (
        <>
          <Status
            icon={plain && !top ? plain.icon : top ? 'warning' : 'check'}
            tone={quick.on || draw.analysing.length > 0 ? undefined : top?.tone}
            text={(quick.on || draw.analysing.length > 0 ? plain!.text : top?.text) ?? plain?.text ?? (any ? (confirmed ? 'Tracked and confirmed' : 'Tracked') : 'Ready to track')}
          >
            {quick.on || draw.analysing.length > 0 || (!top && !analysed && !followed_) ? null : (
              <>
                {list
                  .filter((x) => x.row || !lacking.length || !x.text.includes('need'))
                  .map((x) => (
                    <TodoRow key={x.text} icon={x.text.includes('new point') ? 'plus' : 'warning'} tone={x.tone} text={x.text}>
                      {x.row}
                    </TodoRow>
                  ))}
                {draw.all &&
                  group.map(({ x, need }) => (
                    <TodoRow key={x.id} badge={<ViewBadge sections={studio.sections} s={x} />} text={need ? need.charAt(0).toUpperCase() + need.slice(1) : 'Ready'} todo={!!need}>
                      {need && x.id !== s.id && (
                        <button className="button compact" onClick={() => (goTo(x.startMs + 20), setTimeout(() => found('.steps .step, .steps .add'), 260))}>
                          Go to {viewName(studio.sections, x)}
                        </button>
                      )}
                    </TodoRow>
                  ))}
                {(list.length > 0 || draw.all) && (analysed || followed_) && <hr className="menu-rule" />}
                {rest}
              </>
            )}
          </Status>
          {bothSeen(s) && s.parts.some((p) => line(p) && ids.includes(p.id)) && (
            <div className="inline gated-row" inert={quick.on || draw.analysing.length > 0}>
              <Segmented value={draw.ends} options={[['both', 'Both'], ['base', 'Base'], ['tip', 'Tip']]} onChange={(e: Ends) => draw.setEnds(e)} />
              <Info id="ends" />
            </div>
          )}
          <div className="studio-pair">
            <div className={`split-button${off ? ' off' : ''}`}>
              <button className="button primary big" disabled={off} title={ids.length ? `${what}: plays the video and tracks along` : 'Tick the parts to track'} onClick={draw.startLive}>
                <Icon name="play" size={16} /> {draw.mark ? 'Track from its start' : here ? 'Continue' : 'Track from here'}
              </button>
              <Speed draw={draw} />
            </div>
            <button className="button big" disabled={draw.all ? !able.length || quick.on || draw.analysing.length > 0 : off} title={ids.length ? `Tracks ${what}` : 'Tick the parts to track'} onClick={draw.track}>
              {draw.all ? `Track all ${able.length || group.length}` : draw.mark ? "Track selected" : `Track ${viewName(studio.sections, s)}${any ? ' again' : ''}`}
            </button>
          </div>
        </>
      )}
    </footer>
  )
}

/** One line for everything. With something behind it, it opens a menu upwards. */
function Status({ icon, tone, text, dot, children }: { icon?: string; tone?: Todo['tone']; text: string; dot?: boolean; children?: React.ReactNode }) {
  const [open, setOpen] = useState(false)
  const close = useCallback(() => setOpen(false), [])
  const has = !!children
  useEffect(() => {
    if (!has) setOpen(false)
  }, [has])
  const inside = (
    <>
      {dot ? <span className="section-dot teal pulse" /> : <Icon name={icon!} size={16} />}
      <span key={text} className="status-text">{text}</span>
    </>
  )
  if (!has)
    return (
      <div className={`track-status${tone ? ` ${tone}` : ''}`} role="status">
        {inside}
      </div>
    )
  return (
    <div className="pop-anchor up status-anchor">
      <button className={`track-status more${tone ? ` ${tone}` : ''}${open ? ' open' : ''}`} aria-expanded={open} onClick={() => setOpen((v) => !v)}>
        {inside}
        <Icon name="chevron-down" size={14} />
      </button>
      {open && (
        <Popover onClose={close}>
          {/* What was pressed is done: nothing is left open over the panel. */}
          <div className="todo-list" onClick={(e) => (e.target as HTMLElement).closest('button') && close()}>
            {children}
          </div>
        </Popover>
      )}
    </div>
  )
}

function TodoRow({ icon, badge, tone, todo, text, children }: { icon?: string; badge?: React.ReactNode; tone?: Todo['tone']; todo?: boolean; text: string; children?: React.ReactNode }) {
  return (
    <div className={`todo-row${tone ? ` ${tone}` : ''}`}>
      {badge ?? <Icon name={icon!} size={16} />}
      <span className={todo ? 'todo' : ''}>{text}</span>
      {children}
    </div>
  )
}

/** How fast live tracking plays: opens upwards out of its button. */
function Speed({ draw }: { draw: Draw }) {
  const [open, setOpen] = useState(false)
  const close = useCallback(() => setOpen(false), [])
  const name = SPEEDS.find(([v]) => Number(v) === draw.speed)?.[1] ?? `${draw.speed}×`
  return (
    <div className="pop-anchor up">
      <button className="button primary big" aria-expanded={open} aria-label={`Speed: ${name}`} title="How fast it plays while tracking" onClick={() => setOpen((v) => !v)}>
        {name} <Icon name="chevron-down" size={14} />
      </button>
      {open && (
        <Popover onClose={close}>
          {SPEEDS.map(([v, l]) => (
            <button key={v} className="menu-item" aria-checked={Number(v) === draw.speed} onClick={() => (draw.setSpeed(Number(v)), close())}>
              {l}
              {Number(v) === draw.speed && <Icon name="check" size={14} />}
            </button>
          ))}
        </Popover>
      )}
    </div>
  )
}

const PLACES: Partial<Record<PartKind, Partial<TrackPart>>> = {
  left: { x: 0.3, y: 0.45, w: 0.13, h: 0.2 },
  right: { x: 0.57, y: 0.45, w: 0.13, h: 0.2 },
  head: { x: 0.4, y: 0.25, w: 0.2, h: 0.32 },
  hips: { x: 0.35, y: 0.5, w: 0.3, h: 0.25 },
  chest: { x: 0.35, y: 0.3, w: 0.3, h: 0.25 },
  belly: { x: 0.36, y: 0.74, w: 0.28, h: 0.22 },
  legs: { x: 0.1, y: 0.68, w: 0.24, h: 0.26 }
}

/** “ by the right hand”, when one of the others is over it. */
const by = (p: TrackPart, parts: TrackPart[]): string => {
  const l = coveredBy(p, parts).map((q) => nameOf(q, parts).split(' / ')[0].toLowerCase())
  return l.length ? ` by ${l.join(' and ')}` : ''
}

/** The part in hand: where it is, whether it can be seen, its dots and looks. */
function PartCard({ p, v, draw, player, s, quick, locked, wait }: { p: TrackPart; v: PartView; draw: Draw; player: PlayerState; s: TrackSection; quick: Quick; locked: boolean; wait: boolean }) {
  const dots = pairs(p.dots ?? [])
  const bits = dotBits(draw.layout, p.id)
  const seen = bits === null ? null : dots.filter((_, i) => (bits >> i) & 1).length
  const put = (c: Partial<TrackPart>): void => draw.keep({ ...draw.layout, parts: draw.layout.parts.map((x) => (x.id === p.id ? { ...x, ...c } : x)) }, [p.id])
  const now = player.time * 1000
  const atLook = v.looks.find((ms) => Math.abs(ms - now) < 70)
  const line = p.kind === 'base' || p.kind === 'tip'
  const aspect = player.width && player.height ? player.width / player.height : 16 / 9
  const which = line ? [BASE_ID, TIP_ID] : [p.id]
  const shared = (f: (x: TrackSection, ids: number[]) => void): void => draw.group.forEach((x) => f(x, which.map((id) => counterpart(id, s, x)).filter((id) => id !== null)))
  const [b, t] = [BASE_ID, TIP_ID].map((id) => draw.layout.parts.find((x) => x.id === id))
  const long = b && t ? Math.hypot(centre(t).x - centre(b).x, (centre(t).y - centre(b).y) / aspect) : 0
  return (
    <section className="card-block part-card">
      <div className="inline">
        <span className="card-title">{nameOf(p, draw.layout.parts)} <Info id={line ? 'tipBase' : p.kind === 'belly' || p.kind === 'legs' ? 'hisBody' : 'parts'} />
        </span>
        <small className="part-state end">{p.gone ? 'out of the picture here' : p.covered ? `covered here${by(p, draw.layout.parts)}` : p.partly ? `partly covered${by(p, draw.layout.parts)}` : draw.layout.covered?.includes(p.id) ? `seems covered here${by(p, draw.layout.parts)}` : v.seen.length ? `${Math.round(v.sure * 100)} % seen` : 'not tracked yet'}</small>
        <button className="icon-button small" title={line ? 'Take base and tip out of the section' : 'Take this part out of the section'} disabled={!draw.editable} onClick={() => draw.remove(line ? s.parts.filter((x) => x.kind === 'base' || x.kind === 'tip').map((x) => x.id) : [p.id])}>
          <Icon name="trash" size={16} label="Remove part" />
        </button>
      </div>
      <Points draw={draw} player={player} s={s} v={v} quick={quick} locked={locked || wait} />
      <div className="set-row gated" inert={locked || wait}>
        <span className="set-label">
          <span>
            Visibility <Info id="covered" />
          </span>
          <small className="part-state">{p.gone ? 'until it is visible again' : p.partly && dots.length > 0 ? 'click the dots that can’t be seen' : p.covered || p.partly ? 'at this moment' : ''}</small>
        </span>
        <Segmented
          value={p.gone ? 'off' : p.covered ? 'covered' : p.partly ? 'partly' : 'seen'}
          options={[
            ['seen', 'Visible'],
            ['partly', 'Partly'],
            ['covered', 'Covered'],
            ['off', 'Off screen']
          ]}
          onChange={(w) => {
            if (!draw.editable) return
            if (w === 'off') draw.presence(p, 'leaves')
            else put({ gone: false, covered: w === 'covered', partly: w === 'partly', hid: w === 'partly' ? (p.hid ?? 0) : 0 })
          }}
        />
      </div>
      <div className="gated" inert={wait}>
      <div className="inline-row">
        <span className="set-label">
          Dots <Info id="dots" />
          {seen !== null && dots.length > 0 && <small className="part-state"> {seen} of {dots.length} seen</small>}
        </span>
        <button className="button compact" disabled={!draw.editable || dots.length >= 16} onClick={() => put({ dots: [...dots, free(dots)].flat() })}>
          <Icon name="plus" size={13} /> Dot
        </button>
        <button className="button compact" disabled={!draw.editable} title="Puts dots on the clearest spots of the box" onClick={() => void api.suggestDots(now, p, 8).then((d) => d.length && put({ dots: d }))}>
          Place for me
        </button>
        {dots.length > 0 && (
          <button className="link quiet" onClick={() => put({ dots: [], face: false })}>
            None
          </button>
        )}
      </div>
      {p.kind === 'head' && (
        <div className="inline-row">
          <span className="set-label">
            Face points <Info id="face" />
          </span>
          <button className={`button compact${p.face ? ' on' : ''}`} disabled={!draw.editable} onClick={() => (p.face ? put({ face: false }) : put({ face: true, dots: [...FACE.map((f) => f.at), ...dots].slice(0, 16).flat() }))}>
            {p.face ? 'Eyes, nose, mouth' : 'Add face points'}
          </button>
        </div>
      )}
      {p.kind !== 'ignore' && (
        <div className="inline-row">
          <span className="set-label">
            Outline <Info id="outline" />
          </span>
          {(p.outline?.length ?? 0) >= 6 ? (
            <>
              <button className="button compact" disabled={!draw.editable || p.outline!.length >= 32} onClick={() => put({ outline: denser(p.outline!) })}>
                <Icon name="plus" size={13} /> Point
              </button>
              <button className="link quiet" disabled={!draw.editable} onClick={() => put({ outline: [] })}>
                Box only
              </button>
            </>
          ) : (
            <button className="button compact" disabled={!draw.editable} onClick={() => put({ outline: oval() })}>
              Draw an outline
            </button>
          )}
        </div>
      )}
      </div>
      <div className="gated" inert={locked || wait}>
      {line && b && t && (
        <div className="inline-row">
          <span className="set-label">
            Length <Info id="lineLength" />
          </span>
          <button className={`button compact${s.length > 0 && Math.abs(s.length - long) < 0.004 ? ' on' : ''}`} onClick={() => api.setLength(s.id, long)}>
            Full length here
          </button>
          {s.length > 0 && (
            <button className="link quiet" onClick={() => api.setLength(s.id, 0)}>
              Automatic
            </button>
          )}
        </div>
      )}
      {v.seen.length > 0 && (
        <>
          <Slide label="Steadiness" help="steady" value={v.steady ? `${Math.round(v.steady * 100)} %` : 'Off'}>
            <Slider label="Steadiness" value={v.steady * 100} min={0} max={100} step={5} onChange={(x) => shared((g, l) => api.setSteady(g.id, l, x / 100))} />
          </Slide>
          <Slide label="Motion smoothing" help="motionSmooth" value={v.soft ? `${Math.round(v.soft * 100)} %` : 'Off'}>
            <Slider label="Motion smoothing" value={v.soft * 100} min={0} max={100} step={5} onChange={(x) => shared((g, l) => api.setSoft(g.id, l, x / 100))} />
          </Slide>
        </>
      )}
      <div className="inline-row">
        <span className="set-label">
          Remembered looks <Info id="looks" />
        </span>
        <button className="button compact warn" disabled={!draw.editable || p.gone} title="The box is on something else here: never take that for it again" onClick={() => api.remember(now, p, true)}>
          Not this
        </button>
        <button className={`button compact${atLook !== undefined ? ' on' : ''}`} disabled={p.gone} onClick={() => (atLook !== undefined ? api.forget(atLook, p.id, false) : api.remember(now, p, false))}>
          {atLook !== undefined ? 'Forget this look' : 'Remember this look'}
        </button>
      </div>
      {(v.looks.length > 0 || lookPoints(v).length > 0 || coverPoints(v).length > 0 || v.nots.length > 0) && (
        <div className="looks">
          {lookPoints(v).map((ms) => (
            <Look key={`p${ms}`} ms={ms} id={p.id} kind="point" />
          ))}
          {v.looks.map((ms) => (
            <Look key={`l${ms}`} ms={ms} id={p.id} kind="look" />
          ))}
          {coverPoints(v).map((ms) => (
            <Look key={`c${ms}`} ms={ms} id={p.id} kind="cover" />
          ))}
          {v.nots.map((ms) => (
            <Look key={`n${ms}`} ms={ms} id={p.id} kind="not" />
          ))}
        </div>
      )}
      </div>
    </section>
  )
}

/** One more point in the longest side. */
function denser(o: number[]): number[] {
  const p = pairs(o)
  const next = (i: number): number[] => p[(i + 1) % p.length]
  const long = p.map((q, i) => Math.hypot(q[0] - next(i)[0], q[1] - next(i)[1]))
  const k = long.indexOf(Math.max(...long))
  return [...p.slice(0, k + 1), [(p[k][0] + next(k)[0]) / 2, (p[k][1] + next(k)[1]) / 2], ...p.slice(k + 1)].flat() as number[]
}

/** A small picture of the part at a moment. */
function Look({ ms, id, kind }: { ms: number; id: number; kind: 'point' | 'look' | 'not' | 'cover' }) {
  const ref = useRef<HTMLCanvasElement>(null)
  const [over, setOver] = useState('')
  useEffect(() => {
    let live = true
    void (async () => {
      const l = await api.layoutAt(ms)
      const p = l.parts.find((x) => x.id === id)
      if (live && p && kind === 'cover') setOver(by(p, l.parts))
      const px = p && (await api.look(ms, p, 56))
      const g = ref.current?.getContext('2d')
      if (!live || !px || !g) return
      const img = g.createImageData(56, 56)
      for (let i = 0; i < 56 * 56; i++) img.data.set([px[i], px[i], px[i], 255], i * 4)
      g.putImageData(img, 0, 0)
    })()
    return () => {
      live = false
    }
  }, [ms, id, kind])
  return (
    <span className={`look ${kind}`}>
      <button title={`${kind === 'not' ? 'Not this' : kind === 'cover' ? `Covered${over}` : kind === 'point' ? 'A point' : 'Remembered'} at ${formatTime(ms / 1000)}: click to go there`} onClick={() => cmd({ kind: 'seek', seconds: ms / 1000 })}>
        <canvas ref={ref} width={56} height={56} />
      </button>
      <button className="look-x" title={kind === 'point' || kind === 'cover' ? 'Forget this look: the point stays' : 'Forget it'} onClick={() => api.forget(ms, id, kind === 'not')}>
        <Icon name="close" size={11} label="Forget" />
      </button>
    </span>
  )
}

const POINT: Record<PointKind, string> = { own: 'Placed by you', found: 'Found by analysing, placed', open: 'Found by analysing, still to place', covered: 'Covered', away: 'Off screen from here', not: 'Not this: something taken for it' }

/** Every point of the part: placed, found by analysing, covered, off screen, or not this. */
function Points({ draw, player, s, v, quick, locked }: { draw: Draw; player: PlayerState; s: TrackSection; v: PartView; quick: Quick; locked: boolean }) {
  const all = points(v)
  const box = useRef<HTMLDivElement>(null)
  const at = (ms: number): boolean => Math.abs(ms - player.time * 1000) < 60
  const here = all.findIndex((p) => at(p.ms))
  // Only a point that was just made grows in.
  const known = useRef<Set<number> | null>(null)
  const isNew = (ms: number): boolean => known.current !== null && !known.current.has(ms)
  useEffect(() => {
    known.current = new Set(all.map((p) => p.ms))
  })
  // The one at the playhead stays in view, without moving the panel.
  useEffect(() => {
    const el = box.current
    const c = el?.children[here] as HTMLElement | undefined
    if (el && c && (c.offsetTop < el.scrollTop || c.offsetTop + c.offsetHeight > el.scrollTop + el.clientHeight)) el.scrollTop = c.offsetTop - el.clientHeight / 2
  }, [here, all.length])
  const take = (ms: number, kind: PointKind): void => (kind === 'not' ? api.forget(ms, v.id, true) : kind === 'open' ? api.skipMoment(s.id, ms, [v.id]) : api.unpin(ms))
  const word: Record<PointKind, string> = { own: 'Remove this point', found: 'Remove this point', covered: 'Remove this point', away: 'Remove this point', open: 'Skip it', not: 'Forget it' }
  return (
    <div className="gated points-block" inert={locked}>
      <div className="set-label">
        <span>
          Points <Info id="points" /> <small className="part-state">{all.length}</small>
        </span>
      </div>
      <div className="pin-box">
        <div ref={box}>
          {all.map(({ ms, kind }) => (
            <span key={`${kind}${ms}`} className={`pin-chip ${kind}${at(ms) ? ' on' : ''}${isNew(ms) ? ' new' : ''}`} title={POINT[kind]}>
              <button title={`${POINT[kind]}: go there`} onClick={() => cmd({ kind: 'seek', seconds: ms / 1000 })}>
                <i /> {formatTime(ms / 1000)}
              </button>
              <button title={word[kind]} disabled={s.status === 'tracking'} onClick={() => take(ms, kind)}>
                <Icon name="close" size={12} label={word[kind]} />
              </button>
            </span>
          ))}
        </div>
      </div>
      <div className="inline point-buttons">
        <button className="button" disabled={!draw.editable || v.pins.some(at)} title="Says: at this moment the box is right" onClick={() => draw.keep(draw.layout, [v.id])}>
          Add a point here
        </button>
        <button className="button" disabled={!!quick.no} title={quick.no ?? 'From the playhead on (Q)'} onClick={quick.start}>
          Place by clicks
        </button>
        <Info id="quickPass" />
      </div>
    </div>
  )
}

/** What helps whatever step is being worked on. */
function Extras({ draw }: { draw: Draw }) {
  const ignore = draw.layout.parts.filter((p) => p.kind === 'ignore')
  return (
    <section>
      <div className="inline-row">
        <span className="set-label">
          Helpers <Info id="helpers" />
        </span>
        <button
          className="button compact"
          disabled={!draw.editable}
          onClick={() => {
            const p = newPart('ignore', draw.layout.parts)
            draw.add([p])
            draw.setActive(p.id)
          }}
        >
          <Icon name="plus" size={13} /> Ignore box
        </button>
        <button
          className={`button compact${draw.layout.background ? ' on' : ''}`}
          disabled={!draw.editable}
          onClick={() => {
            draw.setBackground(draw.layout.background ? null : { x: 0.03, y: 0.05, w: 0.17, h: 0.24 })
            if (!draw.layout.background) draw.setActive(BG)
          }}
        >
          {draw.layout.background ? 'Background box: on' : 'Background box'}
        </button>
        {ignore.map((p, i) => (
          <button key={p.id} className="link quiet" onClick={() => draw.remove([p.id])}>
            Remove ignore {i + 1}
          </button>
        ))}
      </div>
    </section>
  )
}

// ── Generate ────────────────────────────────────────────────────────────────

/** Where multi-axis intensity starts. */
const MULTI = 28

/** How it is made, changed at once here and a moment later in the engine; with all of a view, in each of them. */
function useGen(draw: Draw, s: TrackSection): [GenOptions, (c: Partial<GenOptions>) => void] {
  const [g, setLocal] = useState<GenOptions>(s.gen)
  const timer = useRef<number | null>(null)
  const seen = JSON.stringify([s.id, s.gen])
  useEffect(() => {
    if (!timer.current) setLocal(s.gen)
  }, [seen])
  const set = (c: Partial<GenOptions>): void => {
    const next = { ...g, ...c }
    setLocal(next)
    if (timer.current) clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      for (const x of draw.group) api.setGen(x.id, x.id === s.id ? next : genFor(next, s, x))
      timer.current = null
    }, 120)
  }
  return [g, set]
}

function Generate({ studio, draw, s }: { studio: StudioState; draw: Draw; s: TrackSection }) {
  const [open, setOpen] = useState<string | null>('Stroke')
  const [g, set] = useGen(draw, s)
  return (
    <>
      {GROUPS.map((x) => (
        <GenGroup key={x.name} group={x} draw={draw} studio={studio} s={s} g={g} set={set} open={open === x.name} onOpen={() => setOpen((o) => (o === x.name ? null : x.name))} />
      ))}
    </>
  )
}

function GenGroup({ group, studio, draw, s, g, set, open, onOpen }: { group: (typeof GROUPS)[number]; studio: StudioState; draw: Draw; s: TrackSection; g: GenOptions; set: (c: Partial<GenOptions>) => void; open: boolean; onOpen: () => void }) {
  const { name, axes } = group
  const on = draw.making.includes(name)
  const st = madeState(studio, axes, draw.group)
  const drivers = useDrivers(axes, draw, s)
  return (
    <section className="card-block gen-card">
      <div className="inline">
        <Check checked={on} label={`Generate ${name}`} onChange={() => draw.setMaking(on ? draw.making.filter((n) => n !== name) : [...draw.making, name])} />
        <Icon name={`axis-${axes[0]}`} size={16} />
        <span className="pair-name">
          {name} {drivers.chain}
        </span>
        <button className="gen-fold" aria-expanded={open} title={open ? 'Fold' : 'Settings'} onClick={onOpen}>
          <small className={st}>{st === 'made' ? 'generated' : st === 'changed' ? 'tracking changed' : from(axes[0], s) ? 'not yet' : 'nothing tracked'}</small>
          <Icon name="chevron-right" size={16} />
        </button>
      </div>
      {drivers.lines}
      <Fold open={open}>
        <div className="gen-settings">
          {name === 'Stroke' ? <StrokeSettings s={s} g={g} set={set} /> : name === 'Twist' ? <Solid label="From" g={g} set={set} /> : name === 'Roll & sway' ? <RollSettings g={g} set={set} /> : <PitchSettings g={g} set={set} />}
        </div>
      </Fold>
    </section>
  )
}

/** What drives a group's axes: one line for a pair, one each once the chain is opened. A tick drives, a cross doesn't. */
function useDrivers(axes: TrackAxis[], draw: Draw, s: TrackSection): { chain: React.ReactNode; lines: React.ReactNode } {
  const at = axes.map((a) => TRACK_AXES.indexOf(a))
  const same = at.every((i) => JSON.stringify(s.drivers[i]) === JSON.stringify(s.drivers[at[0]]))
  const [apart, setApart] = useState(!same)
  const parts = draw.layout.parts
  if (!sources(axes[0], parts).length) return { chain: null, lines: null }
  const set = (list: number[], d: TrackDriver): void => {
    const next = s.drivers.map((x, k) => (list.includes(k) ? d : x))
    for (const x of draw.group) api.setDrivers(x.id, x.id === s.id ? next : driversFor(next, s, x))
  }
  const split = axes.length > 1 && (apart || !same)
  const chip = (key: string | number, name: string, on: boolean, title: string | undefined, run: () => void) => (
    <button key={key} className={on ? 'yes' : 'not'} aria-pressed={on} title={title} onClick={run}>
      <Icon name={on ? 'check' : 'close'} size={on ? 14 : 12} /> {name}
    </button>
  )
  const chain =
    axes.length > 1 ? (
      <button
        className="icon-button small chain"
        aria-pressed={!split}
        title={split ? 'One choice for both' : 'A choice for each'}
        onClick={() => {
          if (split) set(at, s.drivers[at[0]])
          setApart(!split)
        }}
      >
        <Icon name="chain" size={14} label={split ? 'One choice for both' : 'A choice for each'} />
      </button>
    ) : null
  const lines = (
    <div className="gen-drivers">
      {(split ? at.map((i) => [i]) : [at]).map((list) => {
        const d = s.drivers[list[0]]
        const a = TRACK_AXES[list[0]]
        const all = sources(a, parts)
        const has = (id: number): boolean => d.parts.some((p) => (p === TIP_ID ? BASE_ID : p) === id)
        const some = all.some((x) => has(x.id))
        return (
          <div key={list.join()} className="driver-chips" role="group" aria-label={`${split ? AXIS_LABELS[a] : axes.map((x) => AXIS_LABELS[x]).join(' and ')} driven by`}>
            <small>{split ? AXIS_LABELS[a] : 'Driven by'}</small>
            {chip('auto', 'Auto', !some, `Automatic: ${automatic(a, parts, a === 'pitch' || a === 'surge' ? s.gen.solid : s.gen.lean)}`, () => set(list, { parts: [], strongest: false }))}
            {all.map((x) => chip(x.id, x.name.split(' / ')[0], has(x.id), undefined, () => set(list, toggled(some ? d : { parts: [], strongest: false }, x.id))))}
            {some && d.parts.filter((p) => p !== BASE_ID && p !== TIP_ID).length > 1 && chip('strongest', 'Strongest only', d.strongest, 'Of these, only whichever moves most at each moment', () => set(list, { ...d, strongest: !d.strongest }))}
          </div>
        )
      })}
    </div>
  )
  return { chain, lines }
}

type GenSet = { g: GenOptions; set: (c: Partial<GenOptions>) => void }

/** A share that a slider sets, Off at nothing. */
function Share({ label, help, k, g, set, max = 100, step = 5, off = 'Off' }: GenSet & { label: string; help: string; k: 'settle' | 'along' | 'touch' | 'reach' | 'moving' | 'mouth' | 'even' | 'detail' | 'pad'; max?: number; step?: number; off?: string }) {
  return (
    <Slide label={label} help={help} value={g[k] ? `${Math.round(g[k] * 100)} %` : off}>
      <Slider label={label} value={g[k] * 100} min={0} max={max} step={step} onChange={(v) => set({ [k]: v / 100 })} />
    </Slide>
  )
}

function Solid({ label, g, set }: GenSet & { label: string }) {
  return (
    <div className="inline-row">
      <span className="set-label">
        {label} <Info id="genSolid" />
      </span>
      <Segmented value={g.solid ? 'solid' : 'move'} options={[['solid', 'Turning in space'], ['move', 'Movement']]} onChange={(v) => set({ solid: v === 'solid' })} />
    </div>
  )
}

function RollSettings({ g, set }: GenSet) {
  return (
    <>
      <div className="inline-row">
        <span className="set-label">
          From <Info id="genLean" />
        </span>
        <Segmented value={g.lean ? 'lean' : 'move'} options={[['lean', 'Shaft’s angle'], ['move', 'Movement']]} onChange={(v) => set({ lean: v === 'lean' })} />
      </div>
      <Share label="Straighten towards the base" help="genSettle" k="settle" g={g} set={set} />
      {g.lean && <Share label="Sway goes along" help="genAlong" k="along" max={300} g={g} set={set} />}
    </>
  )
}

function PitchSettings({ g, set }: GenSet) {
  return (
    <>
      <Solid label="From" g={g} set={set} />
      <Share label="Straighten towards the base" help="genSettle" k="settle" g={g} set={set} />
      {g.solid && <Share label="Surge goes along" help="genAlong" k="along" max={300} g={g} set={set} />}
      {g.solid && <Switch checked={g.other} label="Pitch the other way" onChange={(other) => set({ other })} />}
    </>
  )
}

/** How the stroke comes out of what the parts do. */
function StrokeSettings({ s, g, set }: GenSet & { s: TrackSection }) {
  const parts = s.parts.filter((p) => drives(p as unknown as TrackPart))
  const line = [BASE_ID, TIP_ID].every((id) => s.parts.some((p) => p.id === id))
  const w = (id: number): number => g.weights.find((x) => x.part === id)?.w ?? 1
  return (
    <>
      <div className="inline-row">
        <span className="set-label">
          Depth <Info id="genDepth" />
        </span>
        <Segmented value={line ? g.depth : 'movement'} options={[['exact', 'Exact'], ['fit', 'Fit'], ['movement', 'Movement']]} onChange={(depth: GenOptions['depth']) => line && set({ depth })} />
      </div>
      {!line && <span className="set-hint">Without base and tip only the movement counts.</span>}
      <Slide label="Sensitivity" help="genSense" value={`${Math.round(g.sense * 100)} %`}>
        <Slider label="Sensitivity" value={g.sense * 100} min={25} max={400} step={5} onChange={(v) => set({ sense: v / 100 })} />
      </Slide>
      {line && g.depth !== 'exact' && (
        <>
          <Share label="Range from what touches the shaft" help="genTouch" k="touch" g={g} set={set} />
          {g.touch > 0 && parts.length > 1 && (
            <>
              <Share label="Other parts add to the range" help="genReach" k="reach" max={200} g={g} set={set} />
              <Share label="Only as much as they move" help="genMoving" k="moving" off="0 %" g={g} set={set} />
            </>
          )}
          {parts.some((p) => p.kind === 'head') && parts.length > 1 && <Share label="The mouth leads" help="genMouth" k="mouth" g={g} set={set} />}
        </>
      )}
      <Share label="Even out" help="genEven" k="even" g={g} set={set} />
      <Share label="Shape of the strokes" help="genDetail" k="detail" off="Turns only" g={g} set={set} />
      {line && g.depth !== 'movement' && <Share label="Padding around the parts" help="genPad" k="pad" max={300} step={10} g={g} set={set} />}
      {parts.length > 1 && line && <Switch checked={g.tip} label="What is at the tip comes first" onChange={(tip) => set({ tip })} />}
      {parts.length > 1 && (
        <>
          <span className="set-label">
            <span>
              Priority <Info id="genPriority" />
            </span>
          </span>
          {parts.map((p) => (
            <div key={p.id} className="prio">
              <span>{KIND_LABELS[p.kind]}</span>
              <Slider label={`${KIND_LABELS[p.kind]} priority`} value={w(p.id) * 100} min={0} max={400} step={25} onChange={(v) => set({ weights: [...g.weights.filter((x) => x.part !== p.id), { part: p.id, w: v / 100 }] })} />
              <span className="num">{w(p.id) === 0 ? 'Off' : `${w(p.id).toFixed(2).replace(/\.?0+$/, '')}×`}</span>
            </div>
          ))}
        </>
      )}
    </>
  )
}

function GenerateFoot({ studio, draw, s }: { studio: StudioState; draw: Draw; s: TrackSection }) {
  const picked = GROUPS.filter((g) => draw.making.includes(g.name))
  const ready = draw.group.filter((x) => x.status === 'tracked' || x.status === 'rest')
  const busy = studio.phase === 'tracking' || studio.phase === 'cuts'
  const check = draw.group.some((x) => x.parts.some((v) => v.stage === 'check'))
  const where = draw.mark ? 'the highlight' : draw.all ? ready.map((x) => viewName(studio.sections, x)).join(', ') : viewName(studio.sections, s)
  return (
    <footer className="studio-foot">
      {check && <Status icon="warning" tone="amber" text="Some parts say “check this”" />}
      <div className="set-row">
        <div className="set-label">
          <span>
            Multi-axis intensity <Info id="strength" />{' '}
            {Math.round(studio.options.multi) !== MULTI && (
              <button className="link quiet" onClick={() => api.setOptions({ multi: MULTI })}>
                Reset
              </button>
            )}
          </span>
          <span className="set-value">{Math.round(studio.options.multi)}</span>
        </div>
        <Slider label="Multi-axis intensity" value={studio.options.multi} min={0} max={47} step={1} onChange={(multi) => api.setOptions({ multi })} />
      </div>
      <Switch checked={studio.options.audio} label="Use audio for timing" onChange={(audio) => api.setOptions({ audio })} />
      <button className="button primary big" disabled={!picked.length || !ready.length || studio.generating || busy} onClick={() => api.generate(picked.flatMap((g) => g.axes), draw.mark ? [draw.mark] : ready.map((x) => ({ from: x.startMs, to: x.endMs })))}>
        <Icon name="generate" size={17} /> {studio.generating ? 'Generating…' : draw.mark ? 'Generate selected' : draw.all ? `Generate ${ready.length === draw.group.length ? `all ${ready.length}` : `${ready.length} of ${draw.group.length}`} of view ${letter(s.camera)}` : `Generate ${viewName(studio.sections, s)}`}
      </button>
      <span className="set-hint">{!ready.length ? 'Nothing is tracked here yet.' : !picked.length ? 'Tick what to generate.' : `${picked.map((g) => g.name).join(', ')} in ${where}. The rest stays as it is.`}</span>
    </footer>
  )
}

// ── Adjust ──────────────────────────────────────────────────────────────────

/** The pair being adjusted, and its axes that were generated. */
function pairOf(studio: StudioState, axis: TrackAxis): { name: string; axes: TrackAxis[] } | null {
  const has = (g: (typeof GROUPS)[number]): boolean => g.axes.some((a) => studio.made[a])
  const g = GROUPS.find((x) => x.axes.includes(axis) && has(x)) ?? GROUPS.find(has)
  return g ? { name: g.name, axes: g.axes.filter((a) => studio.made[a]) } : null
}

function Adjust({ studio, draw, player }: { studio: StudioState; draw: Draw; player: PlayerState }) {
  const pair = pairOf(studio, draw.axis)
  if (!pair) return <p className="hint">Nothing generated yet. Generate an axis first; then its limits, height and intensity are set here.</p>
  return (
    <>
      <div className="axis-chips pairs glides">
        <Glide />
        {GROUPS.map((g) => (
          <button key={g.name} className={g.name === pair.name ? 'on' : ''} disabled={!g.axes.some((a) => studio.made[a])} onClick={() => draw.setAxis(g.axes.find((a) => studio.made[a])!)}>
            {g.name}
          </button>
        ))}
      </div>
      <div className="adjust-switches">
        <Switch checked={studio.adjustOn} label="Adjustments" onChange={(v) => api.setAdjustOn(v)} />
        <Switch checked={draw.compare} label="Show before" onChange={draw.setCompare} />
      </div>
      {!studio.adjustOn && <span className="set-hint">Off only for looking and feeling. What is saved is always adjusted.</span>}
      <section className="card-block">
        <Pair key={`${studio.video} ${pair.name} ${pair.axes.join()} ${draw.all} ${draw.section?.id} ${draw.mark?.from}-${draw.mark?.to}`} axes={pair.axes} studio={studio} draw={draw} player={player} />
      </section>
    </>
  )
}

/** How an axis is adjusted here. A local copy, so dragging feels instant; it goes to the engine a few times a second. */
function useShape(axis: TrackAxis | undefined, studio: StudioState, draw: Draw, player: PlayerState): { shape: AxisShape; set: (c: Partial<AxisShape>) => void } {
  const r = draw.range()
  const list = (axis && studio.adjust[axis]) ?? []
  const kept = cleanShape(r ? shapeAt(list, (Math.max(0, r.from) + Math.min(r.to, player.duration * 1000)) / 2) : AS_TRACKED)
  const [shape, setLocal] = useState<AxisShape>(kept)
  const timer = useRef<number | null>(null)
  const now = useRef(kept)
  const seen = JSON.stringify(kept)
  useEffect(() => {
    if (timer.current) return
    now.current = kept
    setLocal(kept)
  }, [seen])
  const set = (c: Partial<AxisShape>): void => {
    const where = draw.ranges()
    if (!axis || !where.length) return
    now.current = cleanShape({ ...now.current, ...c })
    setLocal(now.current)
    if (timer.current) clearTimeout(timer.current)
    const next = now.current
    timer.current = window.setTimeout(() => {
      for (const x of where) api.setAdjust(axis, x, next)
      timer.current = null
    }, 70)
  }
  return { shape, set }
}

function Pair({ axes, studio, draw, player }: { axes: TrackAxis[]; studio: StudioState; draw: Draw; player: PlayerState }) {
  const a = useShape(axes[0], studio, draw, player)
  const b = useShape(axes[1], studio, draw, player)
  const both = axes.length > 1
  const list = both ? [a, b] : [a]
  const linked = both && draw.linked
  const set = (c: Partial<AxisShape>): void => list.forEach((x) => x.set(c))
  const ms = (n: number): string => (n ? `${Math.round(n)} ms` : 'Off')
  /** One slider for both, or one each side by side. */
  const row = (label: string, help: string, value: (s: AxisShape) => string, slider: (s: AxisShape, set: (c: Partial<AxisShape>) => void, name: string) => React.ReactNode) =>
    linked || !both ? (
      <Slide label={label} help={help} value={value(a.shape) === value(list[list.length - 1].shape) ? value(a.shape) : `${value(a.shape)} / ${value(b.shape)}`}>
        {slider(a.shape, set, label)}
      </Slide>
    ) : (
      <div className="pair-row">
        {list.map((x, i) => (
          <Slide key={axes[i]} label={label} help={help} value={value(x.shape)}>
            {slider(x.shape, x.set, `${AXIS_LABELS[axes[i]]} ${label.toLowerCase()}`)}
          </Slide>
        ))}
      </div>
    )
  return (
    <>
      {both && (
        <div className="inline">
          <span className="grow-text">Move both together</span>
          <Switch bare checked={draw.linked} label="Move both together" onChange={draw.setLinked} />
        </div>
      )}
      {!linked && both && (
        <div className="pair-row heads">
          {axes.map((x) => (
            <span key={x} className="card-title">
              <Icon name={`axis-${x}`} size={16} /> {AXIS_LABELS[x]}
            </span>
          ))}
        </div>
      )}
      {row('Bottom and top', 'shape', (s) => `${Math.round(s.lo)} – ${Math.round(s.hi)}`, (s, f, n) => <RangeSlider label={n} low={s.lo} high={s.hi} onChange={(lo, hi) => f({ lo, hi })} />)}
      {row('Height', 'height', (s) => `${s.height > 0 ? '+' : ''}${Math.round(s.height)}`, (s, f, n) => <Slider label={n} value={s.height} min={-50} max={50} step={1} onChange={(height) => f({ height })} />)}
      {row('Intensity', 'shapeIntensity', (s) => `${Math.round(s.intensity)} %`, (s, f, n) => <Slider label={n} value={s.intensity} min={0} max={300} step={5} onChange={(intensity) => f({ intensity })} />)}
      {row('Smoothing', 'window', (s) => ms(s.smooth), (s, f, n) => <Slider label={n} value={s.smooth} min={0} max={1200} step={20} onChange={(smooth) => f({ smooth })} />)}
      {row('Ignore small', 'micro', (s) => (s.micro ? `${Math.round(s.micro)} %` : 'Off'), (s, f, n) => <Slider label={n} value={s.micro} min={0} max={40} step={1} onChange={(micro) => f({ micro })} />)}
      {row('Timing', 'axisTiming', (s) => `${s.offset > 0 ? '+' : ''}${Math.round(s.offset)} ms`, (s, f, n) => <Slider label={n} value={s.offset} min={-500} max={500} step={10} onChange={(offset) => f({ offset })} />)}
      {both && !linked ? (
        <div className="pair-row">
          {list.map((x, i) => (
            <div key={axes[i]} className="inline">
              <span className="grow-text">Invert</span>
              <Switch bare checked={x.shape.flip} label={`Invert ${AXIS_LABELS[axes[i]].toLowerCase()}`} onChange={(flip) => x.set({ flip })} />
            </div>
          ))}
        </div>
      ) : (
        <div className="inline">
          <span className="grow-text">Invert</span>
          <Switch bare checked={a.shape.flip} label="Invert" onChange={(flip) => set({ flip })} />
        </div>
      )}
    </>
  )
}

function AdjustFoot({ studio, draw }: { studio: StudioState; draw: Draw }) {
  const pair = pairOf(studio, draw.axis)
  if (!pair) return null
  const where = draw.ranges()
  const at = (a: TrackAxis): AxisShape => cleanShape(where.length ? shapeAt(studio.adjust[a] ?? [], (where[0].from + where[0].to) / 2) : AS_TRACKED)
  const plain = pair.axes.every((a) => isPlain(at(a)))
  return (
    <footer className="studio-foot">
      <div className="studio-pair">
        <button className="button big" disabled={plain} onClick={() => pair.axes.forEach((a) => where.forEach((r) => api.setAdjust(a, r, AS_TRACKED)))}>
          Reset {pair.name.toLowerCase()}
        </button>
        <button className="button big" disabled={plain} onClick={() => TRACK_AXES.forEach((a) => !pair.axes.includes(a) && studio.made[a] && where.forEach((r) => api.setAdjust(a, r, at(pair.axes[0]))))}>
          Copy to the other axes
        </button>
      </div>
    </footer>
  )
}

function Slide({ label, help, value, children }: { label: string; help: string; value: string; children: React.ReactNode }) {
  return (
    <div className="set-row">
      <div className="set-label">
        <span>
          {label} <Info id={help} />
        </span>
        <span className="set-value">{value}</span>
      </div>
      {children}
    </div>
  )
}

// ── Save ────────────────────────────────────────────────────────────────────

const BESIDE = 'galaxy.studio.beside'

function Save({ studio, player }: { studio: StudioState; player: PlayerState }) {
  const tuning = useTuning()
  const have = GROUPS.map((g) => ({ name: g.name, axes: g.axes.filter((a) => studio.made[a]) })).filter((g) => g.axes.length)
  const all = have.flatMap((g) => g.axes)
  const conf = (axes: TrackAxis[]): number => Math.min(...axes.map((a) => studio.made[a]?.confidence ?? 0))
  const [keep, setKeep] = useState<Record<string, boolean>>({})
  const kept = (g: (typeof have)[number]): boolean => keep[g.name] ?? conf(g.axes) >= WEAK
  const list = have.filter(kept).flatMap((g) => g.axes)
  const names = tuning?.versions ?? []
  const free = names.indexOf(null) + 1
  const [slot, setSlot] = useState<number | null>(null)
  const at = slot ?? (free || tuning?.version || 1)
  const [name, setName] = useState('')
  const [elsewhere, setElsewhere] = useState<'script' | 'rest'>('script')
  const [beside, setBeside] = useState(() => localStorage.getItem(BESIDE) !== '0')
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null)
  const [curves, setCurves] = useState<Partial<Record<TrackAxis, number[]>>>({})
  useEffect(() => void api.curves().then((c) => setCurves(c.tracked)), [studio.curves, studio.video])
  useEffect(() => {
    setKeep({})
    setSlot(null)
    setName('')
    setNote(null)
  }, [studio.video])
  const scripted = studio.sections.filter((s) => all.some((a) => studio.made[a]!.where.some((w) => w.from < s.endMs - 1 && w.to > s.startMs + 1)))
  const empty = studio.sections.length - scripted.length
  const save = async (): Promise<void> => {
    const n = name.trim() || names[at - 1]?.name || 'Tracked'
    api.add(list, at, n, elsewhere)
    const bad = beside ? await api.keepBeside() : null
    setNote(bad ? { text: `Saved as “${n}”, but the tracked data couldn’t be put beside the video: ${bad}`, bad: true } : { text: `Saved as “${n}”. It is in force now.` })
  }
  return (
    <>
      <section className="card-block">
        <div className="set-row">
          <div className="set-label">
            <span>
              Save as script version <Info id="version" />
            </span>
          </div>
          <div className="studio-pair">
            <label className="select field-wide">
              <select aria-label="Script version" value={at} onChange={(e) => (setSlot(Number(e.target.value)), setName(''))}>
                {names.map((n, i) =>
                  n || i + 1 === free ? (
                    <option key={i} value={i + 1}>
                      {(i + 2) % 10} · {n ? n.name : 'New version'}
                    </option>
                  ) : null
                )}
              </select>
              <Icon name="chevron-down" size={14} />
            </label>
            <input className="field" aria-label="Name" placeholder={names[at - 1]?.name ?? 'Name…'} maxLength={40} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
          </div>
        </div>
      </section>
      <section className="card-block">
        <div className="inline">
          <span className="card-title">
            Axes to include <Info id="confidence" />
          </span>
          {all.length > 1 && (
            <button className="link quiet end" onClick={() => api.removeMade(all)}>
              Remove all
            </button>
          )}
        </div>
        {have.length === 0 && <span className="set-hint">Nothing generated yet.</span>}
        {have.map((g) => {
          const st = madeState(studio, g.axes, studio.sections)
          const label = g.axes.length > 1 ? g.name : AXIS_LABELS[g.axes[0]]
          return (
            <div key={g.name} className="save-axis">
              <div className="inline">
                <Check checked={kept(g)} label={`Include ${label}`} onChange={(v) => setKeep((k) => ({ ...k, [g.name]: v }))} />
                <Icon name={`axis-${g.axes[0]}`} size={16} />
                <span>{label}</span>
                <small className={st === 'changed' || conf(g.axes) < WEAK ? 'changed' : 'made'}>{st === 'changed' ? 'tracking changed' : `${Math.round(conf(g.axes) * 100)} % sure`}</small>
                <button className="icon-button small end" title={`Remove the generated ${label.toLowerCase()}`} onClick={() => api.removeMade(g.axes)}>
                  <Icon name="trash" size={16} label="Remove" />
                </button>
              </div>
              <HeatStrip axis={g.axes[0]} points={curves[g.axes[0]] ?? []} ms={player.duration * 1000} />
            </div>
          )
        })}
      </section>
      <section className="card-block">
        <div className="inline">
          <Check checked={beside} label="Save the tracked data too" onChange={(v) => (setBeside(v), localStorage.setItem(BESIDE, v ? '1' : '0'))} />
          <span className="card-title">
            Save the tracked data too <Info id="beside" />
          </span>
        </div>
        <span className="set-hint">One hidden folder, .galaxy, beside the video. It moves along with your videos.</span>
      </section>
      {empty > 0 && have.length > 0 && (
        <div className="inline">
          <span className="hint">
            {empty} view{empty === 1 ? '' : 's'} without <Info id="elsewhere" />
          </span>
          <div className="grow-text">
            <Segmented
              value={elsewhere}
              options={[
                ['script', 'Own script'],
                ['rest', 'Stay still']
              ]}
              onChange={setElsewhere}
            />
          </div>
        </div>
      )}
      {studio.added.length > 0 && (
        <section className="card-block">
          <div className="inline">
            <span className="card-title">In “{tuning?.version ? names[tuning.version - 1]?.name : 'Original'}” now</span>
            <button className="link quiet end" onClick={() => api.removeAxes(studio.added)}>
              Remove all
            </button>
          </div>
          {studio.added.map((a) => (
            <div key={a} className="inline">
              <Icon name={`axis-${a}`} size={16} />
              <span>{AXIS_LABELS[a]}</span>
              <button className="icon-button small end" title={`Take the tracked ${AXIS_LABELS[a].toLowerCase()} out of this version`} onClick={() => api.removeAxes([a])}>
                <Icon name="trash" size={16} label="Remove" />
              </button>
            </div>
          ))}
        </section>
      )}
      <div className="pinned column">
        {note && (
          <div className={`track-status${note.bad ? ' stop' : ''}`} role="status">
            <Icon name={note.bad ? 'warning' : 'check'} size={16} />
            <span>{note.text}</span>
          </div>
        )}
        <div className="studio-pair">
          <button className="button primary big" disabled={!list.length} onClick={() => void save()}>
            <Icon name="save" size={16} /> Add to the library
          </button>
          <button
            className="button big"
            title="New files beside the video; your own funscripts are never changed"
            onClick={() => void window.galaxy.device.exportVersion().then((r) => setNote(r.error ? { text: r.error, bad: true } : { text: `Wrote ${r.files.length} file${r.files.length === 1 ? '' : 's'} beside the video.` }))}
          >
            Export funscripts
          </button>
        </div>
      </div>
    </>
  )
}

/** A generated axis over the whole video: how fast it moves. */
function HeatStrip({ axis, points, ms }: { axis: TrackAxis; points: number[]; ms: number }) {
  const heat = useMemo(() => heatOf(points, ms, 90), [points, ms])
  return (
    <div className="heat-strip" style={{ '--ax': `var(--ax-${axis})` } as React.CSSProperties}>
      <HeatBars heat={heat} axis={axis} />
    </div>
  )
}
