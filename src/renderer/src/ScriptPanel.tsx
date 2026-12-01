import { useEffect, useRef, useState } from 'react'
import {
  AXES,
  GENERATED_AXES,
  type AxisInfo,
  type AxisName,
  type AxisSource,
  type FillRule,
  type DeviceStatus,
  type PlayerState,
  type ScriptsInfo,
  type SmoothingValues,
  type TuningState,
  type VideoInfo
} from '../../shared/api'
import { Check, NumberField, Switch } from './Fields'
import { Icon } from './Icon'
import { usePairs } from './Pairs'
import { Popover, Segmented } from './LibraryPanel'
import { Row, Tabs } from './SettingsPopup'
import { showAxis, TuningGraph } from './Graph'
import { BY_LABEL } from '../../shared/help'
import { pairRows } from '../../shared/pairs'
import { Info } from './Info'
import { RangeSlider, Slider } from './Slider'
import { AXIS_LABELS, formatTime } from './useDevice'
import { useKeyLabel } from './useSettings'
import { usePage } from './Motion'

const dev = window.galaxy.device
export const SCRIPT_TABS = ['Info', 'Script', 'Timing', 'Smoothing', 'Fill gaps'] as const
export type ScriptTab = (typeof SCRIPT_TABS)[number]

interface Props {
  tuning: TuningState
  scripts: ScriptsInfo | null
  player: PlayerState
  device: DeviceStatus | null
  tab: ScriptTab
  setTab: (t: ScriptTab) => void
  taps: TapState
}

/** Corrections for the current video's script. Everything here saves by itself. */
export function ScriptPanel({ tuning, scripts, player, device, tab, setTab, taps }: Props) {
  const page = usePage(SCRIPT_TABS, tab)
  const [info, setInfo] = useState<AxisInfo[]>([])
  useEffect(() => void dev.axisInfo().then(setInfo), [tuning.revision, scripts])
  const [video, setVideo] = useState<VideoInfo | null>(null)
  useEffect(() => {
    if (!player.path) return setVideo(null)
    let live = true
    // Once it's loaded; again when the version or what it plays changes.
    const t = setTimeout(() => void dev.videoInfo(player.path!, player.duration * 1000).then((v) => live && setVideo(v)), 150)
    return () => {
      live = false
      clearTimeout(t)
    }
  }, [player.path, player.duration, tuning.version, tuning.revision])
  if (!player.path || !tuning.video) {
    return (
      <Shell>
        <p className="hint">Open a video to see its page.</p>
      </Shell>
    )
  }
  const live = liveText(tuning, !!device?.motionPaused)
  return (
    <Shell>
      <VideoHead video={video} player={player} />
      <VersionPicker tuning={tuning} />
      <Tabs tabs={SCRIPT_TABS} value={tab} onChange={setTab} />
      <div className={`script-tab${page}`} key={tab}>
        {tab !== 'Info' && <TuningGraph tuning={tuning} player={player} scripts={scripts} />}
        {tab === 'Info' && <InfoTab video={video} tuning={tuning} info={info} />}
        {tab === 'Timing' && <Timing tuning={tuning} scripts={scripts} taps={taps} />}
        {tab === 'Script' && <Axes tuning={tuning} info={info} />}
        {tab === 'Smoothing' && <Smoothing tuning={tuning} />}
        {tab === 'Fill gaps' && <FillGaps tuning={tuning} info={info} />}
      </div>
      {tab !== 'Info' && (
        <div className="script-save pinned">
          <span className="hint">{tuning.version ? 'Saved in this version by itself' : 'Changes make a version of their own'}</span>
          <div className="panel-head-spacer" />
          <button className="link" disabled={!tuning.hasFixes} onClick={() => dev.resetFixes()}>
            As written
          </button>
          <CopyFrom current={tuning.video} />
        </div>
      )}
      {live && <p className="hint">On top now: {live}</p>}
    </Shell>
  )
}

const bytes = (n: number): string => (n > 1e9 ? `${(n / 1e9).toFixed(1)} GB` : n > 0 ? `${Math.round(n / 1e6)} MB` : '')

function VideoHead({ video: v, player }: { video: VideoInfo | null; player: PlayerState }) {
  const name = player.path?.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, '') ?? ''
  const h = Math.min(v?.width || player.width, v?.height || player.height)
  const line = [formatTime(player.duration), h ? `${h}p` : '', v?.fps ? `${Math.round(v.fps * 100) / 100} fps` : '', bytes(v?.size ?? 0)].filter(Boolean)
  return (
    <div className="video-head">
      <div className="video-thumb">{v?.thumb && <img src={`galaxy-thumb://t/${v.thumb}`} alt="" />}</div>
      <div className="video-title">
        <b title={name}>{name}</b>
        <span>{line.join(' · ')}</span>
      </div>
    </div>
  )
}

/** Ten slots, like the feel presets; the first is the script as it came. */
function VersionPicker({ tuning }: { tuning: TuningState }) {
  const [open, setOpen] = useState(false)
  const [naming, setNaming] = useState<string | null>(null)
  const [sure, setSure] = useState(false)
  const [note, setNote] = useState<string | null>(null)
  const now = tuning.version
  const name = now ? tuning.versions[now - 1]?.name : 'Original'
  const full = !tuning.versions.includes(null)
  useEffect(() => {
    setSure(false)
    setNaming(null)
  }, [now, open])
  useEffect(() => setNote(null), [now])
  return (
    <div className="version-row">
      <span className="set-hint">
        Version <Info id="version" />
      </span>
      <div className="menu-anchor version-pick">
        <button className="version-button" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
          <span className="slot-key">{(now + 1) % 10}</span>
          <span className="ellipsis">{name}</span>
          <Icon name="chevron-down" size={14} />
        </button>
        {open && (
          <Popover onClose={() => setOpen(false)} wide>
            {naming !== null ? (
              <input
                className="field wide"
                autoFocus
                aria-label="Name of this version"
                value={naming}
                maxLength={40}
                onChange={(e) => setNaming(e.target.value)}
                onKeyDown={(e) => {
                  e.stopPropagation()
                  if (e.key === 'Enter') {
                    dev.renameVersion(now, naming)
                    setNaming(null)
                  }
                  if (e.key === 'Escape') setNaming(null)
                }}
              />
            ) : (
              <div className="slot-list versions" role="listbox" aria-label="Script versions">
                {[{ name: 'Original', axes: 'never changes' }, ...tuning.versions].map((v, i) => (
                  <button
                    key={i}
                    role="option"
                    aria-selected={i === now}
                    className={`slot${i === now ? ' on' : ''}${v ? '' : ' empty'}`}
                    title={v ? undefined : 'Copy the current version here'}
                    onClick={() => (v ? dev.selectVersion(i) : dev.addVersion(i))}
                  >
                    <span className="slot-key">{(i + 1) % 10}</span>
                    <span className="ellipsis">{v ? v.name : 'Empty'}</span>
                    {v && <small>{v.axes}</small>}
                  </button>
                ))}
              </div>
            )}
            <div className="section-tools">
              <button className="button compact" disabled={full} onClick={() => dev.addVersion()}>
                Duplicate
              </button>
              <button className="button compact" disabled={!now} onClick={() => setNaming(name ?? '')}>
                Rename
              </button>
              <button className="button compact" title="Writes copies beside the video; your files stay as they are" onClick={() => void dev.exportVersion().then((r) => setNote(r.error ?? `Wrote ${r.files.length} file${r.files.length === 1 ? '' : 's'} beside the video`))}>
                Export
              </button>
              <button className="button compact danger" disabled={!now} onClick={() => (sure ? dev.deleteVersion(now) : setSure(true))} onBlur={() => setSure(false)}>
                {sure ? 'Sure?' : 'Delete'}
              </button>
            </div>
            {note && <span className="set-hint">{note}</span>}
          </Popover>
        )}
      </div>
      <button className="button compact" disabled={full} title="Copy this version into a new one" onClick={() => dev.addVersion()}>
        <Icon name="plus" size={14} /> New
      </button>
    </div>
  )
}

const when = (ms: number): string => (ms ? new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : '–')
const SRC: Record<AxisSource, string> = { file: 'Script file', tracked: 'Tracked', generated: 'Generated', off: 'Off' }

function InfoTab({ video: v, tuning, info }: { video: VideoInfo | null; tuning: TuningState; info: AxisInfo[] }) {
  const s = v?.stats
  const tiles: [string, string][] = s
    ? [
        [s.strokes.toLocaleString(), 'strokes'],
        [`${Math.round(s.pace)} /min`, 'pace'],
        [`${Math.round(s.length)} %`, 'length'],
        [`${Math.round(s.speed)} %/s`, 'average speed'],
        [`${Math.round(s.top)} %/s`, 'top speed'],
        [`${(s.over * 100).toFixed(s.over < 0.1 ? 1 : 0)} %`, 'over your limit']
      ]
    : []
  const shown = AXES.filter((a) => info.find((i) => i.axis === a)?.file || info.find((i) => i.axis === a)?.tracked || tuning.fixes.axes?.[a]?.source === 'generated' || GENERATED_AXES.includes(a as never) || a === 'stroke')
  const src = (a: AxisName): AxisSource => {
    const i = info.find((x) => x.axis === a)
    const f = tuning.fixes.axes?.[a]
    if (f?.off) return 'off'
    if (f?.source && (f.source !== 'tracked' || i?.tracked)) return f.source
    return i?.file ? 'file' : 'off'
  }
  return (
    <>
      <section>
        <span className="set-label">
          Script <Info id="stats" />
        </span>
        {s ? (
          <div className="stat-grid">
            {tiles.map(([a, b]) => (
              <div key={b}>
                <b>{a}</b>
                <small>{b}</small>
              </div>
            ))}
          </div>
        ) : (
          <span className="set-hint">{v ? 'No stroke script in this version.' : 'Reading…'}</span>
        )}
        {s && (
          <div className="set-label">
            <span>Motion through the video</span>
            <span>{Math.round(s.motion * 100)} % of it</span>
          </div>
        )}
        {s && (
          <div className="bar">
            <div style={{ width: `${s.motion * 100}%` }} />
          </div>
        )}
      </section>
      <section className="card-block">
        <span className="card-title">Axes in this version</span>
        {pairRows(shown, [], (a, b) => src(a) === src(b)).map(({ name, axes: list }) => {
          const x = src(list[0])
          const n = list.reduce((s, a) => s + (v?.points[a] ?? 0), 0)
          return (
            <div key={name} className={`axis-info${x === 'off' ? ' off' : ''}`}>
              <Icon name={`axis-${list[0]}`} size={16} />
              <span>{name}</span>
              <span className={x}>{SRC[x]}</span>
              <span>{n ? `${n.toLocaleString()} points` : ''}</span>
            </div>
          )
        })}
      </section>
      {v && (
        <section>
          <dl className="facts">
            {(
              [
                ['Size', v.width ? `${v.width} × ${v.height}` : '–'],
                ['Played', `${v.plays} time${v.plays === 1 ? '' : 's'}`],
                ['Picture', v.video || '–'],
                ['Last played', when(v.lastPlayed)],
                ['Sound', v.audio || 'none'],
                ['Added', when(v.added * 1000)],
                ['Folder', v.path.split(/[\\/]/).slice(-2, -1)[0] ?? '–']
              ] as const
            ).map(([a, b]) => (
              <div key={a}>
                <dt>{a}</dt>
                <dd title={b}>{b}</dd>
              </div>
            ))}
          </dl>
        </section>
      )}
    </>
  )
}

function Shell({ children }: { children: React.ReactNode }) {
  return (
    <aside className="panel script-panel" aria-label="Video and script">
      <div className="panel-body">{children}</div>
    </aside>
  )
}

export function liveText(t: TuningState, paused: boolean): string | null {
  const l = t.live
  const parts = [
    paused && 'Motion off',
    l.edge && 'Edge',
    l.length !== 100 && `Stroke ${l.length} %`,
    l.depth !== 0 && `Depth ${l.depth > 0 ? '+' : '−'}${Math.abs(l.depth)}`,
    l.smooth !== 0 && `Smooth ${l.smooth > 0 ? '+' : '−'}${Math.abs(l.smooth)}`
  ].filter(Boolean)
  return parts.length ? parts.join(' · ') : null
}

function CopyFrom({ current }: { current: string }) {
  const [open, setOpen] = useState(false)
  const [list, setList] = useState<{ path: string; name: string }[]>([])
  useEffect(() => {
    if (open) void dev.fixedVideos().then((v) => setList(v.filter((x) => x.path !== current)))
  }, [open, current])
  // The library card's "Copy settings from…" opens this too.
  useEffect(() => {
    const on = (): void => setOpen(true)
    window.addEventListener('galaxy:copy-from', on)
    return () => window.removeEventListener('galaxy:copy-from', on)
  }, [])
  return (
    <div className="menu-anchor">
      <button className="link" onClick={() => setOpen((v) => !v)}>
        Copy from…
      </button>
      {open && (
        <Popover wide onClose={() => setOpen(false)}>
          <span className="menu-label">Use the fixes of another video</span>
          <div className="copy-list">
            {list.length === 0 && <span className="hint">No other video has fixes yet.</span>}
            {list.map((v) => (
              <button
                key={v.path}
                className="menu-item"
                title={v.path}
                onClick={() => {
                  dev.copyFixesFrom(v.path)
                  setOpen(false)
                }}
              >
                <span className="ellipsis">{v.name}</span>
              </button>
            ))}
          </div>
        </Popover>
      )}
    </div>
  )
}

// ── Timing ──────────────────────────────────────────────────────────────────

export interface TapState {
  count: number
  /** Offset change the taps suggest, ms (needs at least 4 taps that agree). */
  suggest: number | null
  /** True while the taps are being held. */
  active: boolean
  clear: () => void
}

/** Taps on the beat (the tap key, pressed on each stroke) compared with the script's nearest
 *  turning points: the typical difference is how far off the script is. */
export function useTaps(player: PlayerState, tuning: TuningState | null): TapState & { tap: () => void; release: () => void } {
  const [times, setTimes] = useState<number[]>([])
  const [suggest, setSuggest] = useState<number | null>(null)
  const [active, setActive] = useState(false)
  const clock = useRef({ time: 0, at: 0, paused: true })
  if (clock.current.time !== player.time || clock.current.paused !== player.paused) clock.current = { time: player.time, at: performance.now(), paused: player.paused }
  useEffect(() => {
    setTimes([])
    setSuggest(null)
  }, [player.path])
  useEffect(() => {
    if (times.length < 4 || !tuning) return setSuggest(null)
    const from = times[0] - 2000
    const to = times[times.length - 1] + 2000
    const delay = tuning.effectiveDelayMs
    const n = Math.min(2000, Math.round((to - from) / 10))
    let live = true
    void dev.compare('stroke', from - delay, to - delay, n).then((d) => {
      if (live) setSuggest(d ? suggestOffset(times, d.written, from, (to - from) / (n - 1)) : null)
    })
    return () => {
      live = false
    }
  }, [times])
  return {
    count: times.length,
    suggest,
    active,
    tap: () => {
      const c = clock.current
      const now = (c.time + (c.paused ? 0 : (performance.now() - c.at) / 1000)) * 1000
      setActive(true)
      // A long break starts a new set of taps.
      setTimes((t) => (t.length && now - t[t.length - 1] > 0 && now - t[t.length - 1] < 4000 ? [...t.slice(-31), now] : [now]))
    },
    release: () => setActive(false),
    clear: () => {
      setTimes([])
      setSuggest(null)
    }
  }
}

/** `written`: stroke positions from video time `from`, every `step` ms. Returns the shift in ms. */
export function suggestOffset(taps: number[], written: number[], from: number, step: number): number | null {
  const lows: number[] = []
  const highs: number[] = []
  for (let i = 1; i < written.length - 1; i++) {
    const a = written[i] - written[i - 1]
    const b = written[i + 1] - written[i]
    if (a < 0 && b >= 0) lows.push(from + i * step)
    if (a > 0 && b <= 0) highs.push(from + i * step)
  }
  // Taps may land on either end of the stroke; take the end they agree with best.
  let best: { median: number; spread: number } | null = null
  for (const turns of [lows, highs]) {
    const diffs = taps
      .map((t) => turns.reduce((d, x) => (Math.abs(t - x) < Math.abs(d) ? t - x : d), Infinity))
      .filter((d) => Math.abs(d) < 500)
      .sort((a, b) => a - b)
    if (diffs.length < 4 || diffs.length < taps.length * 0.6) continue
    const median = diffs[Math.floor(diffs.length / 2)]
    const spread = diffs.map((d) => Math.abs(d - median)).sort((a, b) => a - b)[Math.floor(diffs.length / 2)]
    if (!best || spread < best.spread - 5 || (Math.abs(spread - best.spread) <= 5 && Math.abs(median) < Math.abs(best.median))) best = { median, spread }
  }
  if (!best || best.spread > 90) return null
  return Math.round(best.median / 10) * 10
}

const sign = (v: number): string => (v > 0 ? `+${v}` : v < 0 ? `−${Math.abs(v)}` : '0')

const TIMED: AxisName[] = ['stroke', 'roll', 'sway', 'pitch', 'surge', 'twist']

function Timing({ tuning, taps }: { tuning: TuningState; scripts: ScriptsInfo | null; taps: TapState }) {
  const offset = tuning.fixes.offsetMs ?? 0
  const set = (v: number): void => dev.setFixes({ offsetMs: Math.max(-2000, Math.min(2000, v)) })
  const key = useKeyLabel()
  const own_ = (a: AxisName): number | undefined => tuning.fixes.axes?.[a]?.offsetMs
  const rows = usePairs('timing', TIMED, (a, b) => own_(a) === own_(b), (a, b) => dev.setAxisFix(b, { offsetMs: own_(a) }))
  return (
    <>
      <section className="card-block">
      <Row label="Offset for this video" say hint={`Negative = the device moves earlier. Global delay (${tuning.delayMs} ms) still applies on top.`}>
        <div className="field-row">
          <NumberField value={offset} label="Offset for this video, ms" min={-2000} max={2000} step={5} allowNegative onCommit={(v) => set(v ?? 0)} />
          <span className="unit">ms</span>
          {[-50, -10, 10, 50].map((d) => (
            <button key={d} className="button compact" onClick={() => set(offset + d)}>
              {sign(d)}
            </button>
          ))}
        </div>
      </Row>
      </section>
      <section className="card-block">
      <Row label="Tap to sync">
        <div className="field-row">
          <span className={`tap-box${taps.active ? ' on' : ''}`}>Press {key('tapSync')} on each stroke while it plays</span>
          <span className="set-hint" role="status">
            {taps.count === 0
              ? 'Tap at least four strokes.'
              : taps.suggest !== null
                ? taps.suggest === 0
                  ? `${taps.count} taps · already in time`
                  : `${taps.count} taps · suggests ${sign(offset + taps.suggest)} ms`
                : taps.count < 4
                  ? `${taps.count} taps`
                  : `${taps.count} taps · they don't line up with the strokes yet`}
          </span>
          {taps.suggest !== null && taps.suggest !== 0 && (
            <button
              className="button compact primary"
              onClick={() => {
                set(offset + taps.suggest!)
                taps.clear()
              }}
            >
              Apply {sign(offset + taps.suggest)} ms
            </button>
          )}
          {taps.count > 0 && (
            <button className="link" onClick={taps.clear}>
              Clear
            </button>
          )}
        </div>
      </Row>
      </section>
      <section className="card-block">
        <span className="card-title">Per-axis timing <Info id="axisTiming" /></span>
        <div>
          {rows.map((g) => {
            const own = own_(g.axes[0])
            const put = (v: number | undefined): void => g.axes.forEach((a) => dev.setAxisFix(a, { offsetMs: v }))
            return (
              <div className="line-row" key={g.name}>
                <Icon name={`axis-${g.axes[0]}`} size={16} />
                <span className="pair-name">
                  {g.name} {g.button}
                </span>
                {own === undefined ? (
                  <button className="link quiet" onClick={() => put(10)}>
                    follows the offset
                  </button>
                ) : (
                  <span className="with-unit tight">
                    <NumberField value={own} label={`${g.name} extra offset`} min={-2000} max={2000} step={5} allowNegative onCommit={(v) => put(v || undefined)} />
                    ms
                    <button className="icon-button small" title="Follow the script offset" onClick={() => put(undefined)}>
                      <Icon name="close" size={14} label="Follow the script offset" />
                    </button>
                  </span>
                )}
              </div>
            )
          })}
        </div>
      </section>
    </>
  )
}

// ── Axes ────────────────────────────────────────────────────────────────────

const SOURCE_LABEL: Record<AxisSource, string> = { file: 'Script file', tracked: 'Tracked', generated: 'Generated', off: 'None' }

function Axes({ tuning, info }: { tuning: TuningState; info: AxisInfo[] }) {
  const stroke = info.find((i) => i.axis === 'stroke')
  const shown = AXES.filter((a) => a !== 'vibe' || info.find((i) => i.axis === 'vibe')?.file)
  const of = (a: AxisName) => {
    const i = info.find((x) => x.axis === a)
    const f = tuning.fixes.axes?.[a] ?? {}
    const canGen = (GENERATED_AXES as readonly string[]).includes(a) && !!(stroke?.file || stroke?.tracked)
    const options: AxisSource[] = [...(i?.file ? (['file'] as const) : []), ...(i?.tracked ? (['tracked'] as const) : []), ...(canGen ? (['generated'] as const) : [])]
    const filling = !!tuning.fixes.fill?.[a as never] && (tuning.fixes.fill as Record<string, { on: boolean }>)[a].on
    // The same rule the engine side uses: the choice if it exists, else the file, else a fill.
    const source: AxisSource = f.source && (options.includes(f.source) || f.source === 'off') ? f.source : i?.file ? 'file' : filling ? 'generated' : 'off'
    return {
      on: !f.off && source !== 'off',
      source,
      options,
      sens: f.sensitivity ?? 100,
      lo: f.min ?? 0,
      hi: f.max ?? 100,
      invert: !!f.invert,
      note: f.off ? 'off' : !options.length ? 'no script' : f.invert ? 'inverted' : filling && i?.gaps ? 'gaps filled' : null
    }
  }
  // One row only where both come from the same and are set alike; a pair from two sources can't be one.
  const alike = (a: AxisName, b: AxisName, k: ('on' | 'source' | 'sens' | 'lo' | 'hi' | 'invert')[]): boolean => ((x, y) => k.every((q) => x[q] === y[q]) && x.options.join() === y.options.join())(of(a), of(b))
  const rows = usePairs(
    'script',
    shown,
    (a, b) => alike(a, b, ['on', 'source', 'sens', 'lo', 'hi', 'invert']),
    (a, b) => {
      const { off, source, sensitivity, min, max, invert } = tuning.fixes.axes?.[a] ?? {}
      dev.setAxisFix(b, { off, source, sensitivity, min, max, invert })
    },
    (a, b) => alike(a, b, [])
  )
  return (
    <div className="axis-cards">
      {rows.map(({ name, axes, button }) => {
        const all = axes.map(of)
        const one = all[0]
        return <AxisLine key={name} name={name} axes={axes} chain={button} {...one} note={one.note ?? all[1]?.note ?? null} />
      })}
    </div>
  )
}

function AxisLine({
  name,
  axes,
  chain,
  on,
  source,
  options,
  sens,
  lo,
  hi,
  invert,
  note
}: {
  name: string
  axes: AxisName[]
  chain: React.ReactNode
  on: boolean
  source: AxisSource
  options: AxisSource[]
  sens: number
  lo: number
  hi: number
  invert: boolean
  note: string | null
}) {
  const [range, setRange] = useState<[number, number]>([lo, hi])
  useEffect(() => setRange([lo, hi]), [lo, hi])
  const label = name
  const set = (c: Parameters<typeof dev.setAxisFix>[1]): void => axes.forEach((a) => dev.setAxisFix(a, c))
  const none = options.length === 0
  return (
    <section className={`card-block${on ? '' : ' off'}`} onPointerDown={() => showAxis(axes[0])}>
      <div className="inline">
      <Switch
        bare
        checked={on}
        disabled={none}
        label={`${label} on`}
        // Turning on an axis that has nothing chosen picks the first source it has.
        onChange={(v) => set(v ? { off: undefined, source: source === 'off' ? options[0] : source } : { off: true })}
      />
      <Icon name={`axis-${axes[0]}`} size={16} />
        <span className="axis-title">
          <span className="pair-name">
            {label} {chain}
          </span>
          {note && note !== 'off' && <small>{note}</small>}
        </span>
        <span className="end" />
      <label className="select small">
        <select
          value={source}
          disabled={none}
          aria-label={`${label} source`}
          onChange={(e) => set(e.target.value === 'off' ? { off: true } : { source: e.target.value as AxisSource, off: undefined })}
        >
          {options.map((o) => (
            <option key={o} value={o}>
              {SOURCE_LABEL[o]}
            </option>
          ))}
          <option value="off">{none ? 'None' : 'Off'}</option>
        </select>
        <Icon name="chevron-down" size={12} />
      </label>
      </div>
      {on && (
        <>
          <div className="inline">
            <span className="hint">
              Sensitivity <Info id="sensitivity" />
            </span>
      <span className="stepper">
        <button aria-label={`${label} less sensitive`} disabled={!on} onClick={() => set({ sensitivity: Math.max(0, sens - 10) })}>
          −
        </button>
        <span>{none ? '–' : `${sens} %`}</span>
        <button aria-label={`${label} more sensitive`} disabled={!on} onClick={() => set({ sensitivity: Math.min(300, sens + 10) })}>
          +
        </button>
      </span>
            <span className="end" />
            <span className="hint">
              Invert <Info id="invert" />
            </span>
            <Switch bare checked={invert} disabled={!on} label={`Invert ${label}`} onChange={(v) => set({ invert: v })} />
          </div>
          <div className="set-row">
            <div className="set-label">
              <span>
                Limits <Info id="limits" />
              </span>
              <span>
                {Math.round(range[0])} – {Math.round(range[1])}
              </span>
            </div>
      <RangeSlider
        label={`${label} limits`}
        low={range[0]}
        high={range[1]}
        step={5}
        disabled={!on}
        onChange={(a, b) => {
          setRange([a, b])
          set({ min: a, max: b })
        }}
      />
          </div>
        </>
      )}
    </section>
  )
}

// ── Smoothing ───────────────────────────────────────────────────────────────

/** Each setting follows the smoothing preset until it is changed for this video. */
function Smoothing({ tuning }: { tuning: TuningState }) {
  const own = tuning.fixes.smoothing ?? {}
  const preset = tuning.smoothingNow
  const set = (c: Partial<SmoothingValues>): void => dev.setFixes({ smoothing: { ...own, ...c } })
  const clear = (k: keyof SmoothingValues): void => {
    const next = { ...own }
    delete next[k]
    dev.setFixes({ smoothing: next })
  }
  const value = <K extends keyof SmoothingValues>(k: K): SmoothingValues[K] => (own[k] ?? preset[k]) as SmoothingValues[K]
  const tag = (k: keyof SmoothingValues) =>
    own[k] !== undefined ? (
      <button className="link tag" onClick={() => clear(k)} title={`Follow “${preset.name}” again`}>
        this video · reset
      </button>
    ) : (
      <span className="tag">from {preset.name}</span>
    )
  const ms = (v: number): string => (v ? `${Math.round(v)} ms` : 'Off')
  return (
    <>
      <section className="card-block">
      <p className="hint">
        Settings changed here win over the smoothing preset (⇧{(tuning.activeSmoothing + 1) % 10} · {preset.name}) for this video only.
      </p>
      <div className="set-grid">
        <Field label="Motion curve" tag={tag('curve')}>
          <Segmented
            value={value('curve')}
            options={[
              ['linear', 'Linear'],
              ['smooth', 'Smooth'],
              ['ease', 'Ease']
            ]}
            onChange={(curve) => set({ curve })}
          />
        </Field>
        <Field label={`Smoothing window · ${ms(value('windowMs'))}`} tag={tag('windowMs')}>
          <Slider label="Smoothing window" value={value('windowMs')} min={0} max={1200} step={20} onChange={(windowMs) => set({ windowMs })} />
        </Field>
        <Field label={`Turnaround softness · ${ms(value('turnMs'))}`} tag={tag('turnMs')}>
          <Slider label="Turnaround softness" value={value('turnMs')} min={0} max={400} step={10} onChange={(turnMs) => set({ turnMs })} />
        </Field>
        <Field label={`Ignore small movements · ${value('micro') ? `${value('micro')} %` : 'Off'}`} tag={tag('micro')}>
          <Slider label="Ignore small movements" value={value('micro')} min={0} max={40} step={1} onChange={(micro) => set({ micro })} />
        </Field>
        <Field label={`Humanize timing · ${value('humanMs') ? `±${value('humanMs')} ms` : 'Off'}`} tag={tag('humanMs')}>
          <Slider label="Humanize timing" value={value('humanMs')} min={0} max={200} step={2} onChange={(humanMs) => set({ humanMs })} />
        </Field>
        <Field label={`Humanize depth · ${value('humanDepth') ? `±${value('humanDepth')} %` : 'Off'}`} tag={tag('humanDepth')}>
          <Slider label="Humanize depth" value={value('humanDepth')} min={0} max={40} step={1} onChange={(humanDepth) => set({ humanDepth })} />
        </Field>
      </div>
      <div className="field-row">
        <Switch checked={value('soft')} onChange={(soft) => set({ soft })} label="Soft limits" />
        {tag('soft')}
      </div>
      </section>
    </>
  )
}

function Field({ label, tag, children }: { label: string; tag: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="set-row">
      <div className="set-label">
        <span>
          {label} {BY_LABEL[label] && <Info id={BY_LABEL[label]} />}
        </span>
        {tag}
      </div>
      {children}
    </div>
  )
}

// ── Fill gaps ───────────────────────────────────────────────────────────────

const fileName = (p: string): string => p.split(/[\\/]/).pop() ?? p

function FillGaps({ tuning, info }: { tuning: TuningState; info: AxisInfo[] }) {
  const [sure, setSure] = useState(false)
  const [result, setResult] = useState<{ files: string[]; error: string | null } | null>(null)
  const rule = (a: AxisName): FillRule => (tuning.fixes.fill as Partial<Record<AxisName, FillRule>> | undefined)?.[a] ?? { on: false, intensity: 50, smoothing: 30 }
  const note = (a: AxisName): string => {
    const i = info.find((x) => x.axis === a)
    return !(i?.file || i?.tracked) ? 'no script: whole axis' : i.gaps ? `${i.gaps} gap${i.gaps === 1 ? '' : 's'}, ${formatTime(i.gapMs / 1000)} in all` : 'no long gaps'
  }
  const rows = usePairs(
    'fill',
    GENERATED_AXES,
    (a, b) => ((x, y) => x.on === y.on && x.intensity === y.intensity && x.smoothing === y.smoothing)(rule(a), rule(b)),
    (a, b) => dev.setFixes({ fill: { ...tuning.fixes.fill, [b]: rule(a) } })
  )
  const stroke = info.find((i) => i.axis === 'stroke')
  if (!stroke?.file && !stroke?.tracked) {
    return <p className="hint">Filling needs a stroke to follow. This video has no stroke script; Studio can track one from the picture.</p>
  }
  const gapS = tuning.fixes.gapS ?? 10
  const out = info.filter((i) => i.exportPath)
  const replaces = out.filter((i) => i.exportExists)
  const run = (): void => {
    setSure(false)
    void dev.exportGenerated().then(setResult)
  }
  return (
    <>
      <Row label="Fill gaps longer than" value={`${gapS} s`}>
        <Slider label="Fill gaps longer than" value={gapS} min={2} max={60} onChange={(v) => dev.setFixes({ gapS: v })} />
      </Row>
      <div className="gen-axes">
        {rows.map(({ name, axes, button }) => {
          const r = rule(axes[0])
          const set = (c: Partial<FillRule>): void => dev.setFixes({ fill: { ...tuning.fixes.fill, ...Object.fromEntries(axes.map((a) => [a, { ...rule(a), ...c }])) } })
          const notes = [...new Set(axes.map(note))]
          return (
            <div className={`gen-axis card-block${r.on ? '' : ' off'}`} key={name}>
              <div className="gen-axis-head">
                <Check checked={r.on} label={`Fill ${name}`} onChange={(on) => set({ on })} />
                <Icon name={`axis-${axes[0]}`} size={16} />
                <span className="gen-axis-name pair-name">
                  {name} {button}
                </span>
                <span className="gen-note">{notes.length === 1 ? notes[0] : axes.map((a) => `${AXIS_LABELS[a].toLowerCase()}: ${note(a)}`).join(' · ')}</span>
              </div>
              {r.on && (
                <>
                  <div className="set-grid">
                    <Row help="genIntensity" label="Intensity" value={`${Math.round(r.intensity)} %`}>
                      <Slider label={`${name} intensity`} value={r.intensity} min={0} max={100} step={5} onChange={(intensity) => set({ intensity })} />
                    </Row>
                    <Row help="genSmoothing" label="Smoothing" value={r.smoothing ? `${Math.round(r.smoothing)} %` : 'Off'}>
                      <Slider label={`${name} smoothing`} value={r.smoothing} min={0} max={100} step={5} onChange={(smoothing) => set({ smoothing })} />
                    </Row>
                  </div>
                </>
              )}
            </div>
          )
        })}
      </div>
      {out.length > 0 && (
        <section>
          <span className="set-label">Export as script files · optional</span>
          <p className="hint">
            The filled axes already play in Galaxy Player. Export writes them beside the video for other players:{' '}
            {out.map((o) => fileName(o.exportPath!)).join(', ')}.
          </p>
          <div className="field-row">
            {sure ? (
              <>
                <span className="hint">
                  Replace {replaces.length} existing file{replaces.length === 1 ? '' : 's'}?
                </span>
                <button className="button danger" onClick={run}>
                  Replace
                </button>
                <button className="button" onClick={() => setSure(false)}>
                  Cancel
                </button>
              </>
            ) : (
              <button className="button" onClick={() => (replaces.length ? setSure(true) : run())}>
                <Icon name="save" size={16} />
                Export {out.length} file{out.length === 1 ? '' : 's'}
              </button>
            )}
          </div>
        </section>
      )}
      {result && <p className={result.error ? 'status-error hint' : 'hint ok-text'}>{result.error ?? `Saved ${result.files.map(fileName).join(', ')}.`}</p>}
    </>
  )
}
