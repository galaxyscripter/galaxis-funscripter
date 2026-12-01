import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { AXES, type LibraryFolder, type LibraryStatus, type LibraryVideo } from '../../shared/api'
import { Icon } from './Icon'
import { Slider } from './Slider'
import { patchSettings, useSettings } from './useSettings'
import { AXIS_LABELS, formatTime } from './useDevice'
import { filtersActive, title, type LibraryLayout, type LibraryView, type QuickFilter, type SortKey } from './useLibrary'
import { Glide, useLeaving } from './Motion'

const SORTS: { key: SortKey; label: string; desc: string; asc: string }[] = [
  { key: 'added', label: 'Date added', desc: 'Newest first', asc: 'Oldest first' },
  { key: 'played', label: 'Last played', desc: 'Most recent first', asc: 'Least recent first' },
  { key: 'name', label: 'Name', desc: 'Z to A', asc: 'A to Z' },
  { key: 'duration', label: 'Length', desc: 'Longest first', asc: 'Shortest first' },
  { key: 'size', label: 'File size', desc: 'Largest first', asc: 'Smallest first' }
]

const QUICK: [QuickFilter, string][] = [
  ['all', 'All'],
  ['multi', 'Multi-axis'],
  ['tuned', 'Tuned'],
  ['none', 'No script'],
  ['vr', 'VR']
]

interface Props {
  videos: LibraryVideo[]
  visible: LibraryVideo[]
  status: LibraryStatus | null
  view: LibraryView
  setView: (change: Partial<LibraryView>) => void
  current: string | null
  onPlay: (path: string) => void
  onFromStart: (path: string) => void
  /** Opens the video's Script panel. */
  onScript: (path: string, what: 'settings' | 'copy' | 'fill') => void
  /** Takes the whole window. */
  full: boolean
  onFull: ((v: boolean) => void) | null
}

const LAYOUTS: [LibraryLayout, string, string][] = [
  ['grid', 'grid', 'Cards'],
  ['list', 'list-thumbs', 'List with pictures'],
  ['text', 'list', 'List without pictures']
]

export function LibraryPanel({ full, onFull, videos, visible, status, view, setView, current, onPlay, onFromStart, onScript }: Props) {
  const [menu, setMenu] = useState<'sort' | 'filter' | 'folders' | null>(null)
  const [folders, setFolders] = useState<LibraryFolder[]>([])
  const [addError, setAddError] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [card, setCard] = useState<{ video: LibraryVideo; x: number; y: number } | null>(null)
  const openMenu = useCallback((video: LibraryVideo, x: number, y: number) => setCard({ video, x, y }), [])
  const search = useRef<HTMLInputElement>(null)
  const thumb = useSettings()?.ui.thumb ?? 190
  const [found, setFound] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [arrive, setArrive] = useState(false)
  const [tools, setTools] = useState<{ x: number; y: number } | null>(null)
  const reload = async (rebuild = false): Promise<void> => {
    if (loading) return
    setLoading(true)
    setFound(null)
    const started = Date.now()
    const r = await window.galaxy.library.rescan(rebuild)
    // Long enough to see that something happened.
    await new Promise((d) => setTimeout(d, Math.max(0, 650 - (Date.now() - started))))
    setLoading(false)
    setArrive(true)
    setTimeout(() => setArrive(false), 1200)
    const bits = [r.added && `${r.added} new`, r.removed && `${r.removed} removed`, r.changed && `${r.changed} changed`].filter(Boolean)
    setFound(rebuild ? 'Making all pictures again' : bits.length ? bits.join(', ') : 'Nothing new')
    setTimeout(() => setFound(null), 6000)
  }
  const grid = useRef<HTMLDivElement>(null)

  useEffect(() => {
    void window.galaxy.library.folders().then(setFolders)
  }, [status?.version])

  // ⌘F focuses search while the panel is open.
  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault()
        search.current?.focus()
        search.current?.select()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  // Bring the playing video into view when the panel opens.
  useEffect(() => {
    grid.current?.querySelector('.card.current')?.scrollIntoView({ block: 'center' })
  }, [])

  const addFolder = async (): Promise<void> => {
    setMenu(null)
    setAdding(true)
    setAddError(await window.galaxy.library.addFolder())
    setAdding(false)
  }

  const scanning = !!status?.scanning || adding || loading
  const noFolders = folders.length === 0 && videos.length === 0

  return (
    <aside className="panel library-panel" aria-label="Library">
      <header className="panel-head">
        <h2>Library</h2>
        <button
          className={`icon-button${scanning ? ' spinning-loop' : ''}`}
          title="Reload the library (right-click for more)"
          onClick={() => void reload()}
          onContextMenu={(e) => {
            e.preventDefault()
            setTools({ x: e.clientX, y: e.clientY })
          }}
        >
          <Icon name="rescan" size={20} label="Rescan folders" />
        </button>
        <div className="panel-head-spacer" />
      </header>

      <div className="library-tools">
        <label className="search">
          <Icon name="search" size={16} />
          <input
            ref={search}
            type="search"
            placeholder="Search"
            value={view.search}
            onChange={(e) => setView({ search: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                setView({ search: '' })
                ;(e.target as HTMLInputElement).blur()
              }
              if (e.key === 'Enter' && visible[0]) onPlay(visible[0].path)
            }}
            aria-label="Search the library"
          />
        </label>
        <div className="menu-anchor">
          <button
            className={`icon-button${menu === 'sort' ? ' active' : ''}`}
            title="Sort"
            onClick={() => setMenu((m) => (m === 'sort' ? null : 'sort'))}
          >
            <Icon name="sort" size={20} label="Sort" />
          </button>
          {menu === 'sort' && (
            <Popover onClose={() => setMenu(null)}>
              {SORTS.map((s) => (
                <button
                  key={s.key}
                  className={`menu-item${view.sort === s.key ? ' selected' : ''}`}
                  onClick={() =>
                    // Picking the current sort again flips its direction.
                    setView(
                      view.sort === s.key
                        ? { descending: !view.descending }
                        : { sort: s.key, descending: s.key !== 'name' }
                    )
                  }
                >
                  <span>{s.label}</span>
                  {view.sort === s.key && <span className="menu-note">{view.descending ? s.desc : s.asc}</span>}
                </button>
              ))}
            </Popover>
          )}
        </div>
        <div className="menu-anchor">
          <button
            className={`icon-button${menu === 'filter' ? ' active' : ''}`}
            title="Filter"
            onClick={() => setMenu((m) => (m === 'filter' ? null : 'filter'))}
          >
            <Icon name="filter" size={20} label="Filter" />
            {filtersActive(view) && <span className="badge-dot" />}
          </button>
          {menu === 'filter' && (
            <Popover onClose={() => setMenu(null)} wide>
              <p className="menu-label">Script</p>
              <Segmented
                value={view.script}
                options={[
                  ['any', 'Any'],
                  ['with', 'Has script'],
                  ['without', 'No script']
                ]}
                onChange={(script) => setView({ script, axes: script === 'without' ? [] : view.axes })}
              />
              <p className="menu-label">Axes</p>
              <div className="axis-toggles">
                {AXES.map((a) => {
                  const on = view.axes.includes(a)
                  return (
                    <button
                      key={a}
                      className={`axis-toggle${on ? ' on' : ''}`}
                      title={`Only videos with a ${AXIS_LABELS[a].toLowerCase()} script`}
                      aria-pressed={on}
                      onClick={() =>
                        setView({
                          axes: on ? view.axes.filter((x) => x !== a) : [...view.axes, a],
                          script: view.script === 'without' ? 'any' : view.script
                        })
                      }
                    >
                      <Icon name={`axis-${a}`} size={16} />
                      {AXIS_LABELS[a]}
                    </button>
                  )
                })}
              </div>
              <p className="menu-label">Type</p>
              <Segmented
                value={view.type}
                options={[
                  ['any', 'Any'],
                  ['2d', '2D'],
                  ['vr', 'VR']
                ]}
                onChange={(type) => setView({ type })}
              />
              {filtersActive(view) && (
                <button className="button reset" onClick={() => setView({ script: 'any', axes: [], type: 'any' })}>
                  Clear filters
                </button>
              )}
            </Popover>
          )}
        </div>
      </div>

      <div className="folder-bar">
        <Icon name="folder" size={16} />
        <span className="ellipsis" title={folders.map((f) => f.path).join('\n')}>
          {folders.length ? folders.map((f) => f.path.split(/[\\/]/).pop()).join(' · ') : 'No folders yet'}
        </span>
        <div className="menu-anchor">
          <button
            className={`button compact${menu === 'folders' ? ' active' : ''}`}
            onClick={() => setMenu((m) => (m === 'folders' ? null : 'folders'))}
          >
            Folders
            <Icon name="chevron-down" size={14} />
            {folders.some((f) => f.missing) && <span className="badge-dot warn" />}
          </button>
          {menu === 'folders' && (
            <Popover onClose={() => setMenu(null)} wide>
              <p className="menu-label">Folders in the library</p>
              {folders.length === 0 && <p className="hint">None yet.</p>}
              {folders.map((f) => (
                <div className="folder-row" key={f.path}>
                  <Icon name={f.missing ? 'warning' : 'folder'} size={16} />
                  <div className="folder-text">
                    <span className="folder-name" title={f.path}>
                      {f.path.split(/[\\/]/).pop()}
                    </span>
                    <span className="hint">
                      {f.missing ? "Can't find this folder (drive unplugged?)" : `${f.videos} video${f.videos === 1 ? '' : 's'}`}
                      {' · '}
                      {f.path}
                    </span>
                  </div>
                  <button
                    className="icon-button"
                    title="Remove from the library (files are not deleted)"
                    onClick={() => window.galaxy.library.removeFolder(f.path)}
                  >
                    <Icon name="trash" size={18} label="Remove folder" />
                  </button>
                </div>
              ))}
              <button className="button" onClick={() => void addFolder()}>
                <Icon name="folder-add" size={18} />
                Add folder…
              </button>
            </Popover>
          )}
        </div>
        <button className="icon-button small" title="Add folder…" onClick={() => void addFolder()}>
          <Icon name="plus" size={16} label="Add folder" />
        </button>
      </div>

      <div className="library-grid-wrap" ref={grid}>
      <div className="quick-filters" role="radiogroup" aria-label="Show">
        {QUICK.map(([q, label]) => (
          <button key={q} role="radio" aria-checked={view.quick === q} className={view.quick === q ? 'on' : ''} onClick={() => setView({ quick: q })}>
            {label}
          </button>
        ))}
      </div>

      <div className="library-line">
      <p className="library-summary hint" role="status">
        {scanning
          ? 'Scanning…'
          : status?.error
            ? `Library unavailable: ${status.error}`
            : videos.length > 0 &&
              (visible.length === videos.length
                ? `${videos.length} video${videos.length === 1 ? '' : 's'}`
                : `${visible.length} of ${videos.length} videos`)}
        {!scanning && status && status.pending > 0 && ` · reading ${status.pending} new…`}
        {found && !scanning && <span className="found"> · {found}</span>}
        {addError && <span className="status-error"> · {addError}</span>}
      </p>
      {view.layout === 'grid' && (
        <div className="thumb-size" title="Thumbnail size">
          <Slider label="Thumbnail size" value={thumb} min={110} max={420} step={10} onChange={(t) => patchSettings({ ui: { thumb: t } })} />
        </div>
      )}
      <div className="layout-switch" role="radiogroup" aria-label="View">
        {LAYOUTS.map(([l, icon, label]) => (
          <button key={l} role="radio" aria-checked={view.layout === l} className={view.layout === l ? 'on' : ''} title={label} onClick={() => setView({ layout: l })}>
            <Icon name={icon} size={17} label={label} />
          </button>
        ))}
      </div>
      </div>

        {noFolders ? (
          <div className="library-empty">
            <Icon name="folder-add" size={32} />
            <p className="empty-title">Add your videos</p>
            <p className="hint">
              Pick a folder. Everything inside it, including subfolders, is added and matched to its scripts. The library
              updates by itself when files change.
            </p>
            <button className="button" onClick={() => void addFolder()} disabled={adding}>
              {adding ? 'Scanning…' : 'Add folder…'}
            </button>
          </div>
        ) : visible.length === 0 && !scanning ? (
          <div className="library-empty">
            <p className="hint">No videos match.</p>
            <button className="button" onClick={() => setView({ search: '', script: 'any', axes: [], type: 'any', quick: 'all' })}>
              Clear search and filters
            </button>
          </div>
        ) : (
          <div className={`${view.layout === 'grid' ? 'library-grid' : `library-list ${view.layout}`}${arrive ? ' arriving' : ''}`} style={{ '--thumb': `${thumb}px` } as React.CSSProperties}>
            {loading && Array.from({ length: Math.min(24, Math.max(4, visible.length)) }, (_, i) => (
              <div key={i} className={`card-skeleton${view.layout === 'grid' ? '' : ' row'}`} aria-hidden>
                <div />
                <div />
              </div>
            ))}
            {!loading && visible.map((v) => (
              <Card
                layout={view.layout} key={v.id} video={v} current={v.path === current} onPlay={onPlay} onMenu={openMenu} />
            ))}
          </div>
        )}
      </div>
      {tools && (
        <CardMenu
          at={tools}
          onClose={() => setTools(null)}
          items={[
            { icon: 'rescan', label: 'Reload', run: () => void reload() },
            { icon: 'rescan', label: 'Make all pictures again', run: () => void reload(true) }
          ]}
        />
      )}
      {card && (
        <CardMenu
          at={card}
          onClose={() => setCard(null)}
          items={[
            { icon: 'play', label: 'Play', run: () => onPlay(card.video.path) },
            ...(card.video.resumeMs > 0 ? [{ icon: 'loop', label: 'Play from the start', run: () => onFromStart(card.video.path) }] : []),
            { icon: 'edit', label: 'Script settings…', run: () => onScript(card.video.path, 'settings') },
            { icon: 'rescan', label: 'Copy settings from…', run: () => onScript(card.video.path, 'copy') },
            { icon: 'generate', label: 'Fill missing axes…', run: () => onScript(card.video.path, 'fill'), disabled: !card.video.axes.includes('stroke') },
            null,
            { icon: 'close', label: 'Reset script fixes', run: () => window.galaxy.library.resetFixes(card.video.path), disabled: !card.video.tuned },
            {
              icon: 'folder',
              label: window.galaxy.platform === 'darwin' ? 'Show in Finder' : 'Show in folder',
              run: () => window.galaxy.library.reveal(card.video.path)
            }
          ]}
        />
      )}
    </aside>
  )
}

const Card = memo(function Card({
  video: v,
  layout,
  current,
  onPlay,
  onMenu
}: {
  video: LibraryVideo
  layout: LibraryLayout
  current: boolean
  onPlay: (path: string) => void
  onMenu: (video: LibraryVideo, x: number, y: number) => void
}) {
  const [broken, setBroken] = useState(false)
  const progress = v.durationMs > 0 ? Math.min(1, v.resumeMs / v.durationMs) : 0
  const axes = AXES.filter((a) => v.axes.includes(a))
  if (layout !== 'grid') {
    const pct = progress > 0 ? `${Math.round(progress * 100)}% watched` : ''
    return (
      <button
        className={`card row${current ? ' current' : ''}`}
        onClick={() => onPlay(v.path)}
        onContextMenu={(e) => {
          e.preventDefault()
          onMenu(v, e.clientX, e.clientY)
        }}
        title={v.name}
      >
        {layout === 'list' && (
          <div className="card-thumb">
            {v.thumb && !broken ? (
              <img src={`galaxy-thumb://t/${v.thumb}`} alt="" loading="lazy" decoding="async" onError={() => setBroken(true)} />
            ) : (
              <div className={`thumb-placeholder${v.durationMs === 0 ? ' pending' : ''}`} />
            )}
            {v.heat && <CardHeat heat={v.heat} />}
          </div>
        )}
        <span className="row-text">
          <span className="card-title">{title(v)}</span>
          {layout === 'list' && pct && <small>{pct}</small>}
        </span>
        <span className="row-tags">
          {current && <span className="row-tag on">Playing</span>}
          {v.vr && <span className="row-tag">VR</span>}
          {v.tuned && <span className="row-tag">Tuned</span>}
          <span className="row-axes" title={axes.map((a) => AXIS_LABELS[a]).join(', ') || 'No script'}>
            {axes.length ? axes.map((a) => <Icon key={a} name={`axis-${a}`} size={13} />) : <Icon name="no-script" size={13} />}
          </span>
        </span>
        <span className="row-time">{v.durationMs > 0 ? formatTime(v.durationMs / 1000) : ''}</span>
      </button>
    )
  }
  return (
    <button
      className={`card${current ? ' current' : ''}`}
      onClick={() => onPlay(v.path)}
      onContextMenu={(e) => {
        e.preventDefault()
        onMenu(v, e.clientX, e.clientY)
      }}
      title={v.name}
    >
      <div className="card-thumb">
        {v.thumb && !broken ? (
          <img src={`galaxy-thumb://t/${v.thumb}`} alt="" loading="lazy" decoding="async" onError={() => setBroken(true)} />
        ) : (
          <div className={`thumb-placeholder${v.durationMs === 0 ? ' pending' : ''}`} />
        )}
        <div className="card-badges">
          {axes.length > 0 ? (
            <span className="badge axes" title={axes.map((a) => AXIS_LABELS[a]).join(', ')}>
              {axes.map((a) => (
                <Icon key={a} name={`axis-${a}`} size={12} />
              ))}
            </span>
          ) : (
            <span className="badge no-script" title="No script">
              <Icon name="no-script" size={12} />
            </span>
          )}
          {v.vr && <span className="badge text">VR</span>}
        </div>
        {v.tuned && (
          <span className="badge tuned" title="Has script fixes">
            <Icon name="edit" size={11} />
            Tuned
          </span>
        )}
        {v.heat && <CardHeat heat={v.heat} />}
        {v.durationMs > 0 && <span className="badge duration">{formatTime(v.durationMs / 1000)}</span>}
        {current && <span className="badge now-playing">Playing</span>}
        {progress > 0 && (
          <div className="card-progress" aria-hidden>
            <div style={{ width: `${progress * 100}%` }} />
          </div>
        )}
      </div>
      <span className="card-title">{title(v)}</span>
    </button>
  )
})

/** Mini script heatmap along the bottom of a thumbnail. */
function CardHeat({ heat }: { heat: string }) {
  // One path for all bars: cheap enough for hundreds of cards.
  const d = [...heat].map((c, i) => `M${i * 4 + 1.5} 16V${(15 - parseInt(c, 16) * 0.9).toFixed(1)}`).join('')
  return (
    <svg className="card-heat" viewBox={`0 0 ${heat.length * 4} 16`} preserveAspectRatio="none" aria-hidden>
      <path d={d} />
    </svg>
  )
}

interface MenuEntry {
  icon: string
  label: string
  run: () => void
  disabled?: boolean
}

function CardMenu({ at, items, onClose }: { at: { x: number; y: number }; items: (MenuEntry | null)[]; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState({ left: at.x, top: at.y })
  useLeaving(ref)
  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect()
    setPos({ left: Math.max(8, Math.min(at.x, innerWidth - r.width - 8)), top: Math.max(8, Math.min(at.y, innerHeight - r.height - 8)) })
    ref.current!.querySelector('button')?.focus({ focusVisible: false } as FocusOptions)
  }, [at.x, at.y])
  useEffect(() => {
    const down = (e: PointerEvent): void => {
      if (!ref.current?.contains(e.target as Node)) onClose()
    }
    const key = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') onClose()
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        e.stopPropagation()
        const list = [...ref.current!.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')]
        const i = list.indexOf(document.activeElement as HTMLButtonElement)
        list[(i + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length]?.focus()
      }
    }
    window.addEventListener('pointerdown', down)
    window.addEventListener('keydown', key, true)
    window.addEventListener('blur', onClose)
    return () => {
      window.removeEventListener('pointerdown', down)
      window.removeEventListener('keydown', key, true)
      window.removeEventListener('blur', onClose)
    }
  }, [onClose])
  return createPortal(
    <div className="card-menu" role="menu" ref={ref} style={pos}>
      {items.map((it, i) =>
        it ? (
          <button
            key={it.label}
            role="menuitem"
            disabled={it.disabled}
            onClick={() => {
              onClose()
              it.run()
            }}
          >
            <Icon name={it.icon} size={16} />
            {it.label}
          </button>
        ) : (
          <hr key={i} />
        )
      )}
    </div>,
    document.body
  )
}

export function Popover({ children, onClose, wide }: { children: React.ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  useLeaving(ref)
  // In a panel that scrolls, all of it is brought into view.
  useEffect(() => void ref.current?.scrollIntoView({ block: 'nearest' }), [])
  useEffect(() => {
    const down = (e: PointerEvent): void => {
      const anchor = ref.current?.parentElement
      if (anchor && !anchor.contains(e.target as Node)) onClose()
    }
    const key = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') onClose()
    }
    // Before anything under the pointer keeps it to itself.
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('keydown', key, true)
    }
  }, [onClose])
  return (
    <div className={`popover${wide ? ' wide' : ''}`} ref={ref} role="menu">
      {children}
    </div>
  )
}

export function Segmented<T extends string>({
  value,
  options,
  onChange
}: {
  value: T
  options: [T, string][]
  onChange: (v: T) => void
}) {
  return (
    <div className="segmented glides" role="radiogroup">
      <Glide />
      {options.map(([v, label]) => (
        <button key={v} role="radio" aria-checked={value === v} className={value === v ? 'on' : ''} onClick={() => onChange(v)}>
          {label}
        </button>
      ))}
    </div>
  )
}

