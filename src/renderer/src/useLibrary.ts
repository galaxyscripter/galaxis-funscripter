import { useCallback, useEffect, useMemo, useState } from 'react'
import type { AxisName, LibraryStatus, LibraryVideo } from '../../shared/api'

export type SortKey = 'name' | 'added' | 'played' | 'duration' | 'size'
export type ScriptFilter = 'any' | 'with' | 'without'
export type QuickFilter = 'all' | 'multi' | 'tuned' | 'none' | 'vr'
export type TypeFilter = 'any' | '2d' | 'vr'

export type LibraryLayout = 'grid' | 'list' | 'text'

export interface LibraryView {
  /** Cards, rows with a picture, or rows of text. */
  layout: LibraryLayout
  search: string
  sort: SortKey
  descending: boolean
  script: ScriptFilter
  /** Videos must have a script for every one of these axes. */
  axes: AxisName[]
  type: TypeFilter
  /** The chips above the grid. */
  quick: QuickFilter
}

export const DEFAULT_VIEW: LibraryView = {
  layout: 'grid',
  search: '',
  sort: 'added',
  descending: true,
  script: 'any',
  axes: [],
  type: 'any',
  quick: 'all'
}

const VIEW_KEY = 'galaxy.libraryView'

export function filtersActive(v: LibraryView): boolean {
  return v.script !== 'any' || v.axes.length > 0 || v.type !== 'any'
}

/** Library contents, kept fresh as scans and thumbnails finish. */
export function useLibrary(): { videos: LibraryVideo[]; status: LibraryStatus | null; reload: () => void } {
  const [videos, setVideos] = useState<LibraryVideo[]>([])
  const [status, setStatus] = useState<LibraryStatus | null>(null)
  const reload = useCallback(() => {
    void window.galaxy.library.list().then(setVideos)
    void window.galaxy.library.status().then(setStatus)
  }, [])
  useEffect(() => {
    reload()
    return window.galaxy.library.onChanged((s) => {
      setStatus(s)
      void window.galaxy.library.list().then(setVideos)
    })
  }, [reload])
  return { videos, status, reload }
}

/** Search/sort/filter settings, remembered between launches. */
export function useLibraryView(): [LibraryView, (change: Partial<LibraryView>) => void] {
  const [view, setView] = useState<LibraryView>(() => {
    try {
      return { ...DEFAULT_VIEW, ...JSON.parse(localStorage.getItem(VIEW_KEY) ?? '{}'), search: '' }
    } catch {
      return DEFAULT_VIEW
    }
  })
  const update = useCallback((change: Partial<LibraryView>) => {
    setView((v) => {
      const next = { ...v, ...change }
      const { search: _search, ...saved } = next
      localStorage.setItem(VIEW_KEY, JSON.stringify(saved))
      return next
    })
  }, [])
  return [view, update]
}

export function matchesQuick(v: LibraryVideo, q: QuickFilter): boolean {
  if (q === 'multi') return v.axes.length > 1
  if (q === 'tuned') return v.tuned
  if (q === 'none') return v.axes.length === 0
  if (q === 'vr') return v.vr
  return true
}

/** Natural name order: "Part 2" before "Part 10". */
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** Display title: file name without extension. */
export function title(v: LibraryVideo): string {
  return v.name.replace(/\.[^.]+$/, '')
}

export function useVisibleVideos(videos: LibraryVideo[], view: LibraryView): LibraryVideo[] {
  return useMemo(() => {
    const words = view.search.toLowerCase().split(/\s+/).filter(Boolean)
    const list = videos.filter((v) => {
      if (!matchesQuick(v, view.quick)) return false
      if (view.script === 'with' && v.axes.length === 0) return false
      if (view.script === 'without' && v.axes.length > 0) return false
      if (view.axes.some((a) => !v.axes.includes(a))) return false
      if (view.type === 'vr' && !v.vr) return false
      if (view.type === '2d' && v.vr) return false
      if (words.length) {
        // File name plus the folder it's in; not the whole path, or "users" would match everything.
        const parts = v.path.split(/[\\/]/)
        const hay = `${parts.at(-2) ?? ''} ${v.name}`.toLowerCase()
        if (!words.every((w) => hay.includes(w))) return false
      }
      return true
    })
    const by: Record<SortKey, (a: LibraryVideo, b: LibraryVideo) => number> = {
      name: (a, b) => collator.compare(title(a), title(b)),
      added: (a, b) => a.added - b.added,
      played: (a, b) => a.lastPlayed - b.lastPlayed,
      duration: (a, b) => a.durationMs - b.durationMs,
      size: (a, b) => a.size - b.size
    }
    const dir = view.descending ? -1 : 1
    // Ties fall back to name, always A→Z.
    return list.sort((a, b) => by[view.sort](a, b) * dir || collator.compare(title(a), title(b)))
  }, [videos, view])
}
