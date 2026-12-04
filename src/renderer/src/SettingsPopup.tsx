import { useEffect, useState, useRef } from 'react'
import type { AboutInfo, Settings } from '../../shared/api'
import { actionLabel, clash, DEFAULT_KEYS, keyId, keysFor, pretty, reserved, SHORTCUT_GROUPS, type ActionId } from '../../shared/shortcuts'
import { Info } from './Info'
import { Switch } from './Fields'
import { BY_LABEL } from '../../shared/help'
import { Logo } from './Logo'
import { Icon } from './Icon'
import { Segmented } from './LibraryPanel'
import { Slider } from './Slider'
import { isMac, patchSettings } from './useSettings'
import { Glide, useLeaving, usePage } from './Motion'

const TABS = ['General', 'Appearance', 'Playback', 'Shortcuts', 'About'] as const
type Tab = (typeof TABS)[number]

/** Centred popup; Esc or a click outside closes it. Everything applies live. */
export function SettingsPopup({ settings, estop, onClose }: { settings: Settings; estop: string; onClose: () => void }) {
  const [tab, setTab] = useState<Tab>('General')
  const [capturing, setCapturing] = useState(false)
  const shade = useRef<HTMLDivElement>(null)
  useLeaving(shade)
  const page = usePage(TABS, tab)
  useEffect(() => {
    const key = (e: KeyboardEvent): void => {
      if (e.key === 'Escape' && !capturing) onClose()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [capturing, onClose])
  return (
    <div className="popup-shade" ref={shade} onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="popup settings" role="dialog" aria-label="Settings" aria-modal="true">
        <header className="popup-head">
          <h2>Settings</h2>
          <button className="icon-button" title="Close (Esc)" onClick={onClose}>
            <Icon name="close" label="Close" />
          </button>
        </header>
        <Tabs tabs={TABS} value={tab} onChange={setTab} />
        <div className={`popup-body${page}`} key={tab}>
          {tab === 'General' && <General s={settings} />}
          {tab === 'Appearance' && <Appearance s={settings} />}
          {tab === 'Playback' && <Playback s={settings} />}
          {tab === 'Shortcuts' && <Shortcuts s={settings} estop={estop} onCapture={setCapturing} />}
          {tab === 'About' && <About />}
        </div>
      </div>
    </div>
  )
}

export function Tabs<T extends string>({ tabs, value, onChange }: { tabs: readonly T[]; value: T; onChange: (t: T) => void }) {
  return (
    <div className="tabs glides" role="tablist">
      <Glide />
      {tabs.map((t) => (
        <button key={t} role="tab" aria-selected={t === value} className={t === value ? 'on' : ''} onClick={() => onChange(t)}>
          {t}
        </button>
      ))}
    </div>
  )
}

/** The ⓘ says what it does; `hint` only shows where there is none, or with `say`. */
export function Row({ label, value, hint, help, say, children }: { label: string; value?: string; hint?: string; help?: string; say?: boolean; children: React.ReactNode }) {
  const about = help ?? BY_LABEL[label]
  return (
    <div className="set-row" title={about && !say ? hint : undefined}>
      <div className="set-label">
        <span>
          {label} {about && <Info id={about} />}
        </span>
        {value !== undefined && <span className="set-value">{value}</span>}
      </div>
      {children}
      {hint && (!about || say) && <span className="set-hint">{hint}</span>}
    </div>
  )
}

function General({ s }: { s: Settings }) {
  const set = (c: Partial<typeof s.ui>): void => patchSettings({ ui: c })
  return (
    <>
      <section className="card-block">
        <span className="card-title">Parts of the program</span>
        <Switch checked={s.ui.library} onChange={(library) => set({ library })} label="Library" note="in development" />
        <Switch checked={s.ui.studio} onChange={(studio) => set({ studio })} label="Studio" note="track motion, generate and edit scripts" />
        <span className="set-hint">Studio off: Galaxis is a script player only. Nothing is deleted; your tracking and scripts are there again when you switch it on.</span>
      </section>
      <Row label="When it starts" hint={s.ui.start === 'last' ? 'The last video, paused where you left it. Nothing moves until you press play.' : undefined}>
        <Segmented
          value={s.ui.start}
          options={[
            ['last', 'Where I was'],
            ['play', 'Play, empty']
          ]}
          onChange={(start) => set({ start })}
        />
      </Row>
    </>
  )
}

function Appearance({ s }: { s: Settings }) {
  const ui = s.ui
  const set = (c: Partial<typeof ui>): void => patchSettings({ ui: c })
  return (
    <>
      <Row label="Look">
        <Segmented
          value={ui.look}
          options={[
            ['dark', 'Dark'],
            ['light', 'Light'],
            ['system', isMac ? 'As the Mac' : 'As Windows']
          ]}
          onChange={(look) => set({ look })}
        />
      </Row>
      <Row label="Editing canvas" hint="Around the picture in Studio. Play keeps black.">
        <div className="canvas-row">
          {['#0b0b0b', '#1c1c1c', '#3a3a3a', '#9aa3ae', '#e9ecf1'].map((c) => (
            <button key={c} className={ui.canvas === c ? 'on' : ''} style={{ background: c }} title={c} aria-label={`Canvas ${c}`} onClick={() => set({ canvas: c })} />
          ))}
          <label className="button compact">
            Own colour
            <input type="color" value={ui.canvas} aria-label="Own canvas colour" onChange={(e) => set({ canvas: e.target.value })} />
          </label>
        </div>
      </Row>
      <div className="set-grid">
      <Row label="Interface size" hint={isMac ? 'Scales text, buttons and panels. ⌘+ and ⌘− also work.' : 'Scales text, buttons and panels. Ctrl+ and Ctrl− also work.'}>
        <Segmented
          value={String(ui.scale)}
          options={[90, 100, 110, 125].map((n) => [String(n), `${n} %`] as [string, string])}
          onChange={(v) => set({ scale: Number(v) })}
        />
      </Row>
        <Row label="Panel transparency" value={`${ui.transparency} %`} hint="How much video shows through panels over it">
          <Slider label="Panel transparency" value={ui.transparency} min={0} max={60} step={5} onChange={(transparency) => set({ transparency })} />
        </Row>
        <Row label="Presets on the player">
          <Segmented
            value={ui.tray}
            options={[
              ['auto', 'Auto-hide'],
              ['always', 'Always visible']
            ]}
            onChange={(tray) => set({ tray })}
          />
        </Row>
        <Row label="Controls in fullscreen">
          <Segmented
            value={ui.fullscreenControls}
            options={[
              ['auto', 'Hide after 3 s'],
              ['always', 'Always visible']
            ]}
            onChange={(fullscreenControls) => set({ fullscreenControls })}
          />
        </Row>
      </div>
      <Switch checked={ui.info} onChange={(info) => set({ info })} label="Show ⓘ beside adjustments" />
      <Switch checked={ui.reduceMotion} onChange={(reduceMotion) => set({ reduceMotion })} label="Reduce motion" />
      <Switch checked={ui.heatmap} onChange={(heatmap) => set({ heatmap })} label="Script heatmap on the timeline" />
    </>
  )
}

function Playback({ s }: { s: Settings }) {
  const p = s.playback
  const set = (c: Partial<typeof p>): void => patchSettings({ playback: c })
  return (
    <>
      <div className="set-grid">
        <Switch checked={p.resume} onChange={(resume) => set({ resume })} label="Resume where I left off" />
        <Switch checked={p.rememberVolume} onChange={(rememberVolume) => set({ rememberVolume })} label="Remember volume" />
      </div>
      <div className="set-grid">
      <Row label="When a video ends" hint="Next follows the library's current sort and filter.">
        <Segmented
          value={p.onEnd}
          options={[
            ['stop', 'Stop'],
            ['next', 'Play next'],
            ['shuffle', 'Shuffle']
          ]}
          onChange={(onEnd) => set({ onEnd })}
        />
      </Row>
      <Row label="Seek step" hint="← and →. Hold ⇧ for three times as far.">
        <Segmented
          value={String(p.seekStep)}
          options={[5, 10, 15, 30].map((n) => [String(n), `${n} s`] as [string, string])}
          onChange={(v) => set({ seekStep: Number(v) })}
        />
      </Row>
      </div>
      <Row label="Arrow keys in Studio" hint="Hold ⇧ for ten times as many frames, or three times the seconds.">
        <Segmented
          value={p.studioStep}
          options={[
            ['1f', '1 frame'],
            ['5f', '5 frames'],
            ['10f', '10 frames'],
            ['0.5s', '0.5 s'],
            ['1s', '1 s'],
            ['play', 'As in Play']
          ]}
          onChange={(studioStep) => set({ studioStep })}
        />
      </Row>
      <div className="set-grid">
        <Row label="Hardware decoding" hint="Off can help if a video shows glitches.">
          <Segmented
            value={p.hwdec}
            options={[
              ['auto', 'Auto'],
              ['on', 'On'],
              ['off', 'Off']
            ]}
            onChange={(hwdec) => set({ hwdec })}
          />
        </Row>
        <Row label="VR field of view" value={`${p.vrFov}°`} hint="Starting zoom for VR videos">
          <Slider label="VR field of view" value={p.vrFov} min={60} max={140} step={5} onChange={(vrFov) => set({ vrFov })} />
        </Row>
        <Row label="Device when paused">
          <Segmented
            value={p.whenPaused}
            options={[
              ['hold', 'Hold'],
              ['centre', 'Ease to centre']
            ]}
            onChange={(whenPaused) => set({ whenPaused })}
          />
        </Row>
        <Row label="Start motion" hint="A short count-in before the device starts.">
          <Segmented
            value={String(p.countIn)}
            options={[
              ['0', 'On play'],
              ['3', 'After 3 s']
            ]}
            onChange={(v) => set({ countIn: Number(v) })}
          />
        </Row>
      </div>
    </>
  )
}

function Shortcuts({ s, estop, onCapture }: { s: Settings; estop: string; onCapture: (on: boolean) => void }) {
  const [editing, setEditing] = useState<ActionId | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [pending, setPending] = useState<{ action: ActionId; id: string; other: ActionId } | null>(null)
  const keys = keysFor(s.shortcuts)

  const save = (action: ActionId, id: string, swapWith?: ActionId): void => {
    const next = { ...s.shortcuts }
    const put = (a: ActionId, k: string): void => {
      if (k === DEFAULT_KEYS[a]) delete next[a]
      else next[a] = k
    }
    // Taking a key from another action gives that action this one's old key.
    if (swapWith) put(swapWith, keys[action])
    put(action, id)
    patchSettings({ shortcuts: next })
    setEditing(null)
    setPending(null)
    setProblem(null)
  }

  useEffect(() => {
    onCapture(editing !== null || pending !== null)
    if (!editing) return
    const key = (e: KeyboardEvent): void => {
      e.preventDefault()
      e.stopPropagation()
      const id = keyId(e)
      if (!id) return
      if (id === 'Escape') {
        setEditing(null)
        return
      }
      const no = reserved(id)
      if (no) return setProblem(`${pretty(id, isMac)}: ${no.toLowerCase()}.`)
      const other = clash(id, editing, s.shortcuts)
      if (other) {
        setPending({ action: editing, id, other })
        setEditing(null)
        return
      }
      save(editing, id)
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [editing, pending, s.shortcuts])
  useEffect(() => () => onCapture(false), [])

  return (
    <>
      <div className="shortcut-grid">
        {SHORTCUT_GROUPS.map((g) => (
          <section key={g.title}>
            <h3 className="set-label">{g.title}</h3>
            {g.rows.filter((r) => s.ui.studio || !r.label.startsWith('Studio')).map((r) => (
              <div className="shortcut-row" key={r.label}>
                <span>{r.label === 'Back / forward' ? `Back / forward ${s.playback.seekStep} s` : r.label}</span>
                <span className="keys">
                  {r.keys.map((k) => (
                    <button
                      key={k}
                      className={`key${editing === k ? ' editing' : ''}${s.shortcuts[k] ? ' changed' : ''}`}
                      title="Click, then press the new key (Esc cancels)"
                      onClick={(e) => {
                        e.currentTarget.blur()
                        setProblem(null)
                        setPending(null)
                        setEditing(editing === k ? null : k)
                      }}
                    >
                      {editing === k ? 'press…' : pretty(keys[k], isMac)}
                    </button>
                  ))}
                </span>
              </div>
            ))}
            {g.fixed?.map((f) => (
              <div className="shortcut-row" key={f.label}>
                <span>{f.label}</span>
                <span className="key fixed">{f.text}</span>
              </div>
            ))}
            {g.title === 'Panels and safety' && (
              <div className="shortcut-row">
                <span>Emergency stop · works anywhere</span>
                <span className="key fixed" title="Changed in Device → Advanced">
                  {estop}
                </span>
              </div>
            )}
          </section>
        ))}
      </div>
      {pending ? (
        <p className="shortcut-note warn" role="alert">
          {pretty(pending.id, isMac)} is already “{actionLabel(pending.other)}”.
          <button className="button" onClick={() => save(pending.action, pending.id, pending.other)}>
            Swap them
          </button>
          <button className="button" onClick={() => setPending(null)}>
            Cancel
          </button>
        </p>
      ) : problem ? (
        <p className="shortcut-note warn" role="alert">
          {problem}
        </p>
      ) : (
        <p className="hint">Click a key to change it. A key already in use is flagged before it's saved. Shortcuts don't fire while you type in a field.</p>
      )}
      <div>
        <button className="button" disabled={!Object.keys(s.shortcuts).length} onClick={() => patchSettings({ shortcuts: {} })}>
          Restore defaults
        </button>
      </div>
    </>
  )
}

function About() {
  const [a, setA] = useState<AboutInfo | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [licences, setLicences] = useState(false)
  useEffect(() => void window.galaxy.settings.about().then(setA), [])
  const api = window.galaxy.settings
  return (
    <>
      <p className="about-name">
        <Logo size={40} />
        Galaxis Funscripter {a?.version}
      </p>
      <dl className="facts">
        <dt>Engine</dt>
        <dd>{a && `${a.engine} · ${a.mpv}`}</dd>
        <dt>Device</dt>
        <dd>{a?.device}</dd>
        <dt>Library</dt>
        <dd>{a?.library}</dd>
        <dt>Video</dt>
        <dd>{a?.video}</dd>
      </dl>
      <div className="inline">
        <span className="grow">Troubleshooting</span>
          <button className="button" onClick={() => api.openFolder('logs')}>
            Open log folder
          </button>
          <button className="button" onClick={() => void api.copyDiagnostics().then(() => setNote('Diagnostics copied.'))}>
            Copy diagnostics
          </button>
      </div>
      <div className="inline">
        <span className="grow">Your data</span>
          <button className="button" onClick={() => api.openFolder('settings')}>
            Open settings folder
          </button>
          <button className="button" onClick={() => void api.exportAll().then(setNote)}>
            Export
          </button>
          <button className="button" onClick={() => void api.importAll().then(setNote)}>
            Import
          </button>
      </div>
      {note && (
        <p className="hint" role="status">
          {note}
        </p>
      )}
      <div className="inline about-reset">
        <span>Start over</span>
        <span className="hint grow">Asks first. Your videos and scripts are never touched.</span>
        <button className="button danger" onClick={() => void api.resetAll()}>
          Reset all settings
        </button>
      </div>
      <p className="hint">
        Free and open source under the GNU GPL v3. Contains mpv and FFmpeg (LGPL).{' '}
        <button className="link" onClick={() => setLicences((v) => !v)}>
          Licences
        </button>
      </p>
      {licences && (
        <p className="hint">
          mpv, FFmpeg, libplacebo and fribidi: LGPL-2.1-or-later, each a file of its own that you may replace; their source is where you got this
          app. libass, FreeType, HarfBuzz, dav1d: ISC, FTL, MIT, BSD. Electron and React: MIT. SQLite:
          public domain. Kode Mono and Nunito Sans: SIL Open Font License 1.1.
        </p>
      )}
    </>
  )
}
