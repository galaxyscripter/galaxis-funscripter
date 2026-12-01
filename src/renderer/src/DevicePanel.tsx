import { useCallback, useEffect, useRef, useState } from 'react'
import {
  AXES,
  SIMULATED_PORT,
  type AxisLimits,
  type AxisName,
  type DeviceStatus,
  type FeelAxis,
  type PlayerState,
  type PortInfo,
  type ScriptsInfo,
  type SmoothingPreset,
  type TuningState
} from '../../shared/api'
import { prettyAccelerator } from './ControlBar'
import { NumberField, Switch } from './Fields'
import { Icon } from './Icon'
import { usePairs } from './Pairs'
import { Info } from './Info'
import { Segmented } from './LibraryPanel'
import { Row, Tabs } from './SettingsPopup'
import { showAxis, TuningGraph } from './Graph'
import { RangeSlider, Slider } from './Slider'
import { deviceDot } from './TopBar'
import { AXIS_LABELS, formatTime } from './useDevice'
import { isMac } from './useSettings'
import { Fold, useLeaving, usePage } from './Motion'

const dev = window.galaxy.device
const TABS = ['Connection', 'Feel presets', 'Smoothing', 'Advanced'] as const
type Tab = (typeof TABS)[number]
/** Axes shown by default; vibe and suction only when the connected device has them. */
const MAIN: AxisName[] = ['stroke', 'surge', 'sway', 'twist', 'roll', 'pitch']

/** What each phase means, in words. */
const PHASE_TEXT: Record<DeviceStatus['phase'], string> = {
  disconnected: 'Not connected',
  homing: 'moving slowly to centre…',
  waiting: 'holding at centre until you press play',
  playing: 'following the video',
  resting: 'resting',
  stalled: 'video stalled, holding position',
  testing: 'following the test sliders',
  stopped: 'Emergency stop. Reconnect to continue.'
}

interface Props {
  status: DeviceStatus | null
  tuning: TuningState | null
  player: PlayerState
  scripts: ScriptsInfo | null
  onClose: () => void
}

let lastTab: Tab = 'Connection'

export function DevicePanel({ status, tuning, player, scripts, onClose }: Props) {
  const [tab, setTab] = useState<Tab>(lastTab)
  lastTab = tab
  const connected = !!status?.device
  const axes = connected && status ? AXES.filter((a) => MAIN.includes(a) || status.info.axes.includes(a)) : MAIN
  const card = useRef<HTMLElement>(null)
  useLeaving(card)
  const page = usePage(TABS, tab)
  return (
    <aside className="device-card" aria-label="Device" ref={card}>
      <header className="panel-head">
        <span className={`status-dot ${deviceDot(status)}`} />
        <span className="device-title">
          <b>SR6</b>
          <span className="head-status">{connected ? `${status?.info.name || 'Simulated SR6'} · connected` : status?.connecting ? 'connecting…' : 'not connected'}</span>
        </span>
        <div className="panel-head-spacer" />
        <button className="icon-button small" title="Close" onClick={onClose}>
          <Icon name="close" size={16} label="Close" />
        </button>
      </header>
      <div className="panel-tabs">
        <Tabs tabs={TABS} value={tab} onChange={setTab} />
      </div>
      <div className={`panel-body${page}`} key={tab}>
        {tab !== 'Connection' && tuning && <TuningGraph tuning={tuning} player={player} scripts={scripts} />}
        {tab === 'Connection' && <Connection status={status} tuning={tuning} paused={player.paused} axes={axes} />}
        {tab === 'Feel presets' && tuning && <Feel tuning={tuning} axes={axes} />}
        {tab === 'Smoothing' && tuning && <Smoothing tuning={tuning} />}
        {tab === 'Advanced' && tuning && <Advanced status={status} tuning={tuning} axes={axes} />}
      </div>
    </aside>
  )
}

// ── Connection ──────────────────────────────────────────────────────────────

function Connection({ status, tuning, paused, axes }: { status: DeviceStatus | null; tuning: TuningState | null; paused: boolean; axes: AxisName[] }) {
  const [ports, setPorts] = useState<PortInfo[]>([])
  const [port, setPort] = useState<string>(SIMULATED_PORT)
  const [error, setError] = useState<string | null>(null)
  const [scanning, setScanning] = useState(false)
  const [test, setTest] = useState<Partial<Record<AxisName, number>>>({})
  const realPort = useRef<string | null>(null)
  const connected = !!status?.device
  const connecting = !!status?.connecting

  const rescan = useCallback(async () => {
    setScanning(true)
    const list = await dev.ports()
    setPorts(list)
    // Keep a sensible selection: last used port, else the first USB port, else the simulator.
    const saved = (await dev.settings()).device.port
    setPort((cur) => {
      const names = new Set([SIMULATED_PORT, ...list.map((p) => p.name)])
      if (cur !== SIMULATED_PORT && names.has(cur)) return cur
      if (saved && names.has(saved)) return saved
      return list.find((p) => p.usb)?.name ?? SIMULATED_PORT
    })
    setTimeout(() => setScanning(false), 400)
  }, [])
  useEffect(() => void rescan(), [rescan])

  // Leaving the tab, playing or disconnecting releases every axis; they ease back to rest.
  useEffect(() => {
    if (paused && connected) return
    setTest({})
    for (const a of AXES) dev.test(a, null)
  }, [paused, connected])
  useEffect(() => () => AXES.forEach((a) => dev.test(a, null)), [])

  const phase = status?.phase ?? 'disconnected'
  const simulated = port === SIMULATED_PORT
  return (
    <>
      <div className="port-row">
        <Row label="Port">
          <label className="select">
            <select value={port} disabled={connected || connecting} onChange={(e) => setPort(e.target.value)} aria-label="Serial port">
              {ports.map((p) => (
                <option key={p.name} value={p.name}>
                  {p.name}
                  {p.usb && p.label !== p.name ? ` · ${p.label}` : ''}
                </option>
              ))}
              <option value={SIMULATED_PORT}>Simulated SR6 (no device)</option>
            </select>
            <Icon name="chevron-down" size={14} />
          </label>
        </Row>
        <button className={`icon-button${scanning ? ' spinning' : ''}`} title="Rescan ports" onClick={() => void rescan()}>
          <Icon name="rescan" size={18} label="Rescan ports" />
        </button>
      </div>
      <div className="inline">
        <button
          className={`button${connected ? '' : ' primary'}`}
          disabled={connecting}
          onClick={() => {
            setError(null)
            if (connected) dev.disconnect()
            else void dev.connect(port).then(setError)
          }}
        >
          {connected ? 'Disconnect' : connecting ? 'Connecting…' : 'Connect'}
        </button>
        <span className="hint end">115200 baud, fixed</span>
      </div>
      {!connected && (
        <p className={`notice${error || status?.error || phase === 'stopped' ? ' bad' : ''}`} role="status">
        <span className={`status-dot ${deviceDot(status)}`} />
        {connecting
          ? 'Connecting. The SR6 restarts when its port opens; this takes a few seconds.'
          : connected
            ? `Connected · handshake OK · ${status?.motionPaused ? 'motion paused' : PHASE_TEXT[phase]}`
            : (error ?? status?.error ?? PHASE_TEXT[phase])}
      </p>
      )}
      {connected && status && (
        <dl className="facts">
          <dt>State</dt>
          <dd>{status.motionPaused ? 'motion paused' : PHASE_TEXT[phase]}</dd>
          <dt>Firmware</dt>
          <dd>{status.info.name || '–'}</dd>
          <dt>Protocol</dt>
          <dd>{status.info.tcode || '–'}</dd>
          <dt>Axes reported</dt>
          <dd title={status.info.axes.map((a) => AXIS_LABELS[a]).join(', ')}>{status.info.axes.length}</dd>
          <dt>Commands sent</dt>
          <dd>{status.linesSent.toLocaleString()}</dd>
        </dl>
      )}
        <Row label="Global delay">
          <span className="with-unit">
            <NumberField
              value={tuning?.delayMs ?? 0}
              label="Global delay in milliseconds"
              min={-2000}
              max={2000}
              step={5}
              allowNegative
              onCommit={(v) => v !== null && dev.setDelay(v)}
            />
            ms <span className="hint">Positive: the device moves later.</span>
          </span>
        </Row>
          <Switch
            checked={!!tuning?.connectOnLaunch}
            onChange={(v) => dev.setConnectOnLaunch(v)}
            label="Connect on launch"
          />
          <Switch
            checked={simulated}
            disabled={connected || connecting}
            onChange={(v) => {
              if (v) realPort.current = port
              setPort(v ? SIMULATED_PORT : (realPort.current ?? ports.find((p) => p.usb)?.name ?? ports[0]?.name ?? SIMULATED_PORT))
            }}
            label="Use simulated SR6"
          />
      <section className="card-block">
        <div className="field-label-row">
          <span className="card-title">Test motion <Info id="testMotion" /></span>
          <button
            className="button compact"
            disabled={!connected || !paused}
            onClick={() => {
              setTest({})
              for (const a of axes) dev.test(a, a === 'vibe' || a === 'suction' ? 0 : 50)
            }}
          >
            <Icon name="recenter" size={14} />
            Centre all
          </button>
        </div>
        <div className={`set-grid test-grid${connected && paused ? '' : ' disabled'}`}>
          {axes.map((a) => (
            <div className="test-row" key={a}>
              <span>{AXIS_LABELS[a]}</span>
              <span className="num">{Math.round(test[a] ?? (connected ? (status?.positions[AXES.indexOf(a)] ?? 50) : 50))}</span>
              <Slider
                label={`Test ${AXIS_LABELS[a]}`}
                min={0}
                max={100}
                value={test[a] ?? (connected ? (status?.positions[AXES.indexOf(a)] ?? 50) : 50)}
                onChange={(v) => {
                  if (!connected || !paused) return
                  setTest((t) => ({ ...t, [a]: v }))
                  dev.test(a, v)
                }}
              />
            </div>
          ))}
        </div>
      </section>
    </>
  )
}

// ── Feel presets ────────────────────────────────────────────────────────────

/** Preset name with a pencil; editing happens in place. */
function NameEditor({ slot, name, onRename }: { slot: string; name: string; onRename: (n: string) => void }) {
  const [text, setText] = useState<string | null>(null)
  useEffect(() => setText(null), [slot])
  const done = (): void => {
    if (text?.trim()) onRename(text.trim())
    setText(null)
  }
  return (
    <div className="name-row">
      {text === null ? (
        <>
          <span className="preset-title">{name}</span>
          <button className="icon-button small" title="Rename preset" onClick={() => setText(name)}>
            <Icon name="edit" size={16} label="Rename preset" />
          </button>
          <span className="hint end">key {slot}</span>
        </>
      ) : (
        <input
          className="field"
          autoFocus
          value={text}
          maxLength={32}
          aria-label="Preset name"
          onChange={(e) => setText(e.target.value)}
          onBlur={done}
          onKeyDown={(e) => {
            if (e.key === 'Enter') done()
            if (e.key === 'Escape') setText(null)
          }}
        />
      )}
    </div>
  )
}

function SaveBar({
  dirty,
  canDelete,
  full,
  name,
  resetKey,
  onSave,
  onDuplicate,
  onDelete
}: {
  dirty: boolean
  canDelete: boolean
  full: boolean
  name: string
  resetKey: unknown
  onSave: () => void
  onDuplicate: () => void
  onDelete: () => void
}) {
  const [sure, setSure] = useState(false)
  useEffect(() => setSure(false), [resetKey])
  return (
    <div className="pinned">
      <button className="button primary" disabled={!dirty} onClick={onSave}>
        {dirty ? 'Save' : 'Saved'}
      </button>
      <button className="button" disabled={full} title={full ? 'All ten slots are in use' : 'Copy into the first empty slot'} onClick={onDuplicate}>
        Duplicate
      </button>
      {sure ? (
        <>
          <span className="hint">Delete “{name}”?</span>
          <button className="button danger" onClick={onDelete}>
            Delete
          </button>
          <button className="button" onClick={() => setSure(false)}>
            Keep
          </button>
        </>
      ) : (
        <button className="button danger" disabled={!canDelete} onClick={() => setSure(true)}>
          Delete
        </button>
      )}
    </div>
  )
}

function Feel({ tuning, axes }: { tuning: TuningState; axes: AxisName[] }) {
  const p = tuning.feelNow
  const slot = tuning.activeFeel
  // Local copy so sliders feel instant.
  const [ranges, setRanges] = useState(p.axes)
  useEffect(() => setRanges(p.axes), [p])
  const setAxis = (a: AxisName, v: FeelAxis): void => {
    setRanges((r) => ({ ...r, [a]: v }))
    dev.editFeel({ axes: { [a]: v } })
  }
  const rows = usePairs('feel', axes, (a, b) => ranges[a].lo === ranges[b].lo && ranges[a].hi === ranges[b].hi, (a, b) => setAxis(b, { ...ranges[b], lo: ranges[a].lo, hi: ranges[a].hi }))
  /** Each keeps its own speed and direction; only the range is shared. */
  const setAll = (list: AxisName[], lo: number, hi: number): void => {
    const next = Object.fromEntries(list.map((a) => [a, { ...ranges[a], lo, hi }]))
    setRanges((r) => ({ ...r, ...next }))
    dev.editFeel({ axes: next })
  }
  const carried = axes.filter((a) => p.axes[a].speed || p.axes[a].invert)
  return (
    <>
      <div className="smooth-slots" role="listbox" aria-label="Feel presets">
        {tuning.feel.map((f, i) => (
          <button
            key={i}
            role="option"
            aria-selected={i === slot}
            className={`smooth-slot${i === slot ? ' on' : ''}${f ? '' : ' empty'}`}
            title={f ? undefined : 'Add a preset here'}
            onClick={() => (f ? dev.selectFeel(i) : dev.createFeel(i))}
          >
            <span className="slot-key">{(i + 1) % 10}</span>
            <span className="ellipsis">{f ? f.name : '+'}</span>
            {i === slot && tuning.feelDirty && <span className="slot-dot" title="Unsaved changes" />}
          </button>
        ))}
      </div>
          <NameEditor slot={String((slot + 1) % 10)} name={p.name} onRename={(name) => dev.editFeel({ name })} />
          <section className="card-block">
            <span className="card-title">
              Range per axis <Info id="range" />
            </span>
            {rows.map(({ name, axes: list, button }) => {
              const r = ranges[list[0]]
              return (
                <div className="range-row" key={name} onPointerDown={() => showAxis(list[0])}>
                  <Icon name={`axis-${list[0]}`} size={16} />
                  <span className="pair-name">
                    {name} {button}
                  </span>
                  <RangeSlider label={name} low={r.lo} high={r.hi} onChange={(lo, hi) => setAll(list, lo, hi)} />
                  <span>
                    {Math.round(r.lo)} – {Math.round(r.hi)}
                  </span>
                </div>
              )
            })}
          </section>
          <section className="card-block">
            <Row label="Intensity" value={`${Math.round(p.intensity)} %`}>
              <Slider label="Intensity" value={p.intensity} min={0} max={200} step={5} onChange={(intensity) => dev.editFeel({ intensity })} />
            </Row>
            <Row label="Extra-axis amount" value={`${Math.round(p.extra)} %`} hint="How much twist, roll, pitch, surge and sway move">
              <Slider label="Extra-axis amount" value={p.extra} min={0} max={100} step={5} onChange={(extra) => dev.editFeel({ extra })} />
            </Row>
          </section>
          {carried.length > 0 && (
            <p className="hint">
              From your old preset:{' '}
              {carried
                .map((a) => `${AXIS_LABELS[a]} ${[p.axes[a].speed && `max ${Math.round(p.axes[a].speed!)} %/s`, p.axes[a].invert && 'inverted'].filter(Boolean).join(', ')}`)
                .join(' · ')}
              .{' '}
              <button
                className="link"
                onClick={() => dev.editFeel({ axes: Object.fromEntries(carried.map((a) => [a, { lo: p.axes[a].lo, hi: p.axes[a].hi }])) })}
              >
                Remove
              </button>
            </p>
          )}
          <SaveBar
            dirty={tuning.feelDirty}
            full={!tuning.feel.includes(null)}
            canDelete={tuning.feel.filter(Boolean).length > 1}
            name={p.name}
            resetKey={slot}
            onSave={dev.saveFeel}
            onDuplicate={dev.duplicateFeel}
            onDelete={() => dev.deleteFeel(slot)}
          />
    </>
  )
}

// ── Smoothing ───────────────────────────────────────────────────────────────

const OWN: AxisName[] = ['roll', 'sway', 'pitch', 'surge', 'twist']

const ms = (v: number): string => (v === 0 ? 'Off' : `${Math.round(v)} ms`)

function Smoothing({ tuning }: { tuning: TuningState }) {
  const p = tuning.smoothingNow
  const slot = tuning.activeSmoothing
  const [advanced, setAdvanced] = useState(false)
  const set = (c: Partial<SmoothingPreset>): void => dev.editSmoothing(c)
  const key = (i: number): string => `⇧${(i + 1) % 10}`
  const putOwn = (list: AxisName[], v: number | undefined): void => {
    const next = { ...p.perAxis }
    for (const a of list) {
      if (v === undefined) delete next[a]
      else next[a] = v
    }
    set({ perAxis: next })
  }
  const own_ = usePairs('smoothing', OWN, (a, b) => p.perAxis[a] === p.perAxis[b], (a, b) => putOwn([b], p.perAxis[a]))
  return (
    <>
      <div className="smooth-slots" role="listbox" aria-label="Smoothing presets">
        {tuning.smoothing.map((s, i) =>
          s ? (
            <button key={i} role="option" aria-selected={i === slot} className={`smooth-slot${i === slot ? ' on' : ''}`} onClick={() => dev.selectSmoothing(i)}>
              <span className="slot-key">{key(i)}</span>
              <span className="ellipsis">{s.name}</span>
              {i === slot && tuning.smoothingDirty && <span className="slot-dot" title="Unsaved changes" />}
            </button>
          ) : (
            <button key={i} className="smooth-slot empty" title="Add a smoothing preset here" onClick={() => dev.createSmoothing(i)}>
              <span className="slot-key">{key(i)}</span>+
            </button>
          )
        )}
      </div>
      <NameEditor slot={key(slot)} name={p.name} onRename={(name) => set({ name })} />
      <section className="card-block">
      <div className="set-grid">
        <Row label="Motion curve">
          <Segmented
            value={p.curve}
            options={[
              ['linear', 'Linear'],
              ['smooth', 'Smooth'],
              ['ease', 'Ease']
            ]}
            onChange={(curve) => set({ curve })}
          />
        </Row>
        <Row label="Smoothing window" value={ms(p.windowMs)} hint="Rounds off jerky sections, no lag">
          <Slider label="Smoothing window" value={p.windowMs} min={0} max={1200} step={20} onChange={(windowMs) => set({ windowMs })} />
        </Row>
        <Row label="Turnaround softness" value={p.curve === 'ease' && p.turnMs < 50 ? 'Full' : ms(p.turnMs)} hint="Eases the top and bottom of each stroke; high values linger there">
          <Slider label="Turnaround softness" value={p.turnMs} min={0} max={400} step={10} onChange={(turnMs) => set({ turnMs })} />
        </Row>
        <Row label="Ignore small movements" value={p.micro === 0 ? 'Off' : `${p.micro} %`} hint="Drops movements smaller than this">
          <Slider label="Ignore small movements" value={p.micro} min={0} max={40} step={1} onChange={(micro) => set({ micro })} />
        </Row>
        <Row label="Humanize timing" value={p.humanMs === 0 ? 'Off' : `±${p.humanMs} ms`}>
          <Slider label="Humanize timing" value={p.humanMs} min={0} max={200} step={2} onChange={(humanMs) => set({ humanMs })} />
        </Row>
        <Row label="Humanize depth" value={p.humanDepth === 0 ? 'Off' : `±${p.humanDepth} %`}>
          <Slider label="Humanize depth" value={p.humanDepth} min={0} max={40} step={1} onChange={(humanDepth) => set({ humanDepth })} />
        </Row>
      </div>
      <Switch checked={p.soft} onChange={(soft) => set({ soft })} label="Soft limits" />
      </section>
      <div className="sub-panel">
        <button className="disclosure" aria-expanded={advanced} onClick={() => setAdvanced((v) => !v)}>
          <Icon name={advanced ? 'chevron-down' : 'chevron-right'} size={14} />
          Advanced
        </button>
        <Fold open={advanced}>
          <div className="set-grid">
            <div className="stack wide">
              <Row label="Max speed" value={p.maxSpeed ? `${Math.round(p.maxSpeed)}%/s` : "Device's own"}>
                <Slider label="Max speed" value={p.maxSpeed || 1000} min={50} max={1000} step={10} onChange={(v) => set({ maxSpeed: v >= 1000 ? 0 : v })} />
              </Row>
              <Row label="Max acceleration" value={p.accel ? `${Math.round(p.accel).toLocaleString()}%/s²` : "Device's own"}>
                <Slider label="Max acceleration" value={p.accel || 20000} min={1000} max={20000} step={200} onChange={(v) => set({ accel: v >= 20000 ? 0 : v })} />
              </Row>
            </div>
            <div className="stack">
              <span className="set-label">
                Per-axis smoothing <Info id="ownSmoothing" />
              </span>
              {own_.map((g) => {
                const own = p.perAxis[g.axes[0]]
                const put = (v: number | undefined): void => putOwn(g.axes, v)
                return (
                  <div className="own-row" key={g.name}>
                    <span className="pair-name">
                      {g.name} {g.button}
                    </span>
                    {own !== undefined && (
                      <Slider label={`${g.name} smoothing`} value={own} min={0} max={1200} step={20} onChange={put} />
                    )}
                    <button className="link" title={own === undefined ? 'Give it its own smoothing' : 'Follow the main smoothing window again'} onClick={() => put(own === undefined ? p.windowMs : undefined)}>
                      {own === undefined ? 'Follows the window' : `Own · ${Math.round(own)} ms`}
                    </button>
                  </div>
                )
              })}
            </div>
          </div>
        </Fold>
      </div>
      <SaveBar
        dirty={tuning.smoothingDirty}
        full={!tuning.smoothing.includes(null)}
        canDelete={tuning.smoothing.filter(Boolean).length > 1}
        name={p.name}
        resetKey={slot}
        onSave={dev.saveSmoothing}
        onDuplicate={dev.duplicateSmoothing}
        onDelete={() => dev.deleteSmoothing(slot)}
      />
      {Object.keys(tuning.fixes.smoothing ?? {}).length > 0 && (
        <p className="hint">This video has its own smoothing settings in the Script panel; they win over this preset.</p>
      )}
    </>
  )
}

// ── Advanced ────────────────────────────────────────────────────────────────

function Advanced({ status, tuning, axes }: { status: DeviceStatus | null; tuning: TuningState; axes: AxisName[] }) {
  const p = tuning.device
  const [limits, setLimits] = useState(p.axes)
  useEffect(() => setLimits(p.axes), [p])
  const [sure, setSure] = useState(false)
  const setAxis = (a: AxisName, l: AxisLimits): void => {
    setLimits((x) => ({ ...x, [a]: l }))
    dev.setProfile({ axes: { [a]: l } })
  }
  const connected = !!status?.device
  return (
    <>
      <section className="card-block">
        <span className="card-title">
          Device safety <Info id="safety" /> <span className="hint end">hard limits</span>
        </span>
        <div className="safety-table">
          <div className="safety-row head">
            <span />
            <span>Axis</span>
            <span>Safe range</span>
            <span />
            <span>Max %/s</span>
            <span>Invert</span>
          </div>
          {axes.map((a) => {
            const l = limits[a]
            return (
              <div className="safety-row" key={a} onPointerDown={() => showAxis(a)}>
                <Icon name={`axis-${a}`} size={16} />
                <span>{AXIS_LABELS[a]}</span>
                <RangeSlider
                  label={`${AXIS_LABELS[a]} safe range`}
                  low={l.min}
                  high={l.max}
                  onChange={(min, max) => setAxis(a, { ...l, min, max })}
                  marker={connected ? (status?.positions[AXES.indexOf(a)] ?? null) : null}
                />
                <span className="num">
                  {Math.round(l.min)}–{Math.round(l.max)}
                </span>
                <span className="with-unit tight">
                  <NumberField value={l.speedCap} label={`${AXIS_LABELS[a]} max speed`} min={20} max={5000} step={10} onCommit={(v) => v !== null && setAxis(a, { ...l, speedCap: v })} />
                </span>
                <Switch bare checked={l.invert} label={`Invert ${AXIS_LABELS[a]}`} onChange={(invert) => setAxis(a, { ...l, invert })} />
              </div>
            )
          })}
        </div>
        <p className="hint">Invert here is for how the SR6 is mounted. Backwards scripts are fixed per video in the Script panel.</p>
      </section>
      <div className="set-grid">
        <Row label="Acceleration limit" value={p.accel ? `${Math.round(p.accel).toLocaleString()} %/s²` : 'Off'} hint="Ramps starts and stops">
          <Slider label="Acceleration limit" value={p.accel || 20000} min={1000} max={20000} step={200} onChange={(v) => dev.setProfile({ accel: v >= 20000 ? 0 : v })} />
        </Row>
        <Row label="Preset blend time" value={`${(p.blendMs / 1000).toFixed(1)} s`} hint="How long switching presets takes">
          <Slider label="Preset blend time" value={p.blendMs} min={100} max={2000} step={100} onChange={(blendMs) => dev.setProfile({ blendMs })} />
        </Row>
        <Row label="Safe start speed" hint="Slow move to centre after connecting">
          <span className="with-unit">
            <NumberField value={p.startSpeed} label="Safe start speed" min={5} max={50} step={5} onCommit={(v) => v !== null && dev.setProfile({ startSpeed: v })} />
            %/s
          </span>
        </Row>
        <Row label="Stall watchdog" hint="Stop output if playback or the loop stalls this long">
          <span className="with-unit">
            <NumberField value={p.watchdogMs} label="Stall watchdog" min={100} max={1000} step={50} onCommit={(v) => v !== null && dev.setProfile({ watchdogMs: v })} />
            ms
          </span>
        </Row>
        <Row label="Update rate">
          <label className="select short">
            <select value={p.rateHz} onChange={(e) => dev.setProfile({ rateHz: Number(e.target.value) })} aria-label="Update rate">
              {[50, 60, 100].map((r) => (
                <option key={r} value={r}>
                  {r} Hz
                </option>
              ))}
            </select>
            <Icon name="chevron-down" size={14} />
          </label>
        </Row>
        <EstopField value={status?.estopShortcut ?? ''} />
      </div>
      <div className="field-row">
        <span className="hint">Changes here apply and save at once.</span>
        <div className="panel-head-spacer" />
        {sure ? (
          <>
            <span className="hint">Put the safe range and drive settings back?</span>
            <button
              className="button danger"
              onClick={() => {
                dev.restoreProfile()
                setSure(false)
              }}
            >
              Restore
            </button>
            <button className="button" onClick={() => setSure(false)}>
              Keep
            </button>
          </>
        ) : (
          <button className="button" onClick={() => setSure(true)}>
            Restore defaults
          </button>
        )}
      </div>
    </>
  )
}

/** Key press → Electron accelerator. */
function accelerator(e: KeyboardEvent): string | null {
  if (['Shift', 'Control', 'Alt', 'Meta'].includes(e.key)) return null
  const code = /^Key([A-Z])$/.exec(e.code)?.[1] ?? /^Digit(\d)$/.exec(e.code)?.[1]
  const named: Record<string, string> = { ' ': 'Space', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', Escape: 'Escape', Enter: 'Return', Backspace: 'Backspace' }
  const punct: Record<string, string> = { Period: '.', Comma: ',', Slash: '/', Semicolon: ';', Quote: "'", BracketLeft: '[', BracketRight: ']', Backslash: '\\', Minus: '-', Equal: '=' }
  const key = code ?? named[e.key] ?? punct[e.code] ?? (/^F\d+$/.test(e.key) ? e.key : null)
  if (!key) return null
  return [e.metaKey && (isMac ? 'Command' : 'Super'), e.ctrlKey && 'Control', e.altKey && 'Alt', e.shiftKey && 'Shift', key].filter(Boolean).join('+')
}

function EstopField({ value }: { value: string }) {
  const [editing, setEditing] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!editing) return
    const key = (e: KeyboardEvent): void => {
      e.preventDefault()
      e.stopPropagation()
      if (e.key === 'Escape' && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) return setEditing(false)
      const a = accelerator(e)
      if (!a) return
      setEditing(false)
      void dev.setEstop(a).then(setError)
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [editing])
  return (
    <Row label="Emergency stop key" say={!!error} hint={error ?? `Works even when the app isn't focused. ${isMac ? '⌘⇧Esc' : 'Ctrl+Alt+Space'} always works too.`}>
      <button className={`key estop-key${editing ? ' editing' : ''}`} title="Click, then press the new key" onClick={() => setEditing((v) => !v)}>
        {editing ? 'press…' : prettyAccelerator(value)}
      </button>
    </Row>
  )
}
