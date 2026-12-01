import { app, BrowserWindow, ipcMain } from 'electron'
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { TRACK_AXES, AXES, type AxisName, type Adjustment, type AxisShape, type HistoryEntry, type Selection, type GenOptions, type Stretch, type MadeAxis, type StudioOutput, type PartKind, type PartLock, type StudioOptions, type StudioState, type TrackAxis, type TrackBox, type TrackDriver, type TrackLayout, type TrackPart, type TrackSection, type VrFormat, type VrView } from '../shared/api'
import type { DeviceController } from './device'
import { playable, adjusted, complete, join as joined, setAdjust, splice } from '../shared/adjust'
import { cleanShape, isPlain } from '../shared/shape'
import { follows } from '../shared/sr6'
import { goesAlong } from '../shared/steps'
import { loadEngine } from './engine'
import { sizeOf } from './fixes'
import { readBeside, writeBeside } from './beside'
import { log } from './log'
import type { WindowPlayer } from './player'
import { settings, updateSettings } from './settings'

type Tracker = InstanceType<ReturnType<typeof loadEngine>['MotionTracker']>
type Built = Awaited<ReturnType<Tracker['build']>>

/** Half-range of extra axes, % of travel. */
const STRENGTH = { subtle: 15, natural: 28, lively: 42 }
/** Axes below this confidence start unticked. */
export const WEAK = 0.5

/** Beside the tracking cache: what was drawn on, and the axes kept as script options. */
interface Meta {
  vr: (VrFormat & VrView) | null
  aspect: number
  axes: Partial<Record<TrackAxis, number[]>>
  /** From before there were adjustments per stretch. */
  shapes?: Partial<Record<TrackAxis, AxisShape>>
  made?: Partial<Record<TrackAxis, Made>>
  adjust?: Partial<Record<TrackAxis, Adjustment[]>>
}

/** Generated points of one axis: where, and what the tracking was like then (revision per section). */
interface Made {
  points: number[]
  /** Stretches in which it goes along with roll and pitch, and how far. */
  along?: (Stretch & { k: number })[]
  where: Stretch[]
  of: Record<string, number>
  confidence: number
}

/** What an edit is called in the history; none = it isn't noted by itself. */
const LABELS: Record<string, string> = {
  addMarker: 'Marker at {t}',
  removeMarker: 'Marker removed',
  moveMarker: 'Marker moved',
  useCuts: 'Sections at the cuts',
  pin: 'Moved boxes at {t}',
  unpin: 'Point removed at {t}',
  movePin: 'Point moved',
  setPart: 'Part changed',
  removePart: 'Part removed',
  setPresence: 'Part comes in or leaves',
  setBackground: 'Background changed',
  setDrivers: 'What drives the axes',
  trust: 'Looks right',
  clear: 'Section cleared',
  setRest: 'Section rest',
  rest: 'Rest changed',
  flip: 'Section flipped',
  scene: 'Sections and views named',
  confirm: 'Part confirmed or opened',
  setGen: 'How it is made',
  remember: 'Look remembered at {t}',
  forget: 'Look forgotten',
  setLength: 'Length set',
  trackParts: 'Tracked parts',
  track: 'Tracked a section',
  trackAll: 'Tracked everything'
}

const clock = (ms: number): string => {
  const s = Math.max(0, ms) / 1000
  return `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}.${Math.floor((s * 10) % 10)}`
}

const dir = (): string => join(app.getPath('userData'), 'tracks')

/** Studio: one video's tracking job, its result, and what was kept of it. */
export class Studio {
  private video: string | null = null
  /** File size names the cache: it survives renames and moves. */
  private key = ''
  private tracker: Tracker | null = null
  private meta: Meta = { vr: null, aspect: 16 / 9, axes: {} }
  private curvesVersion = 0
  private lastSent = ''
  private timer: NodeJS.Timeout

  constructor(
    private win: BrowserWindow,
    private device: DeviceController,
    private player: WindowPlayer
  ) {
    this.timer = setInterval(() => this.tick(), 250)
  }

  private file(ext: string): string {
    return join(dir(), `${this.key}.${ext}`)
  }

  /** Tracking that lies beside the video is taken over, but never instead of what is already here. */
  private fromBeside(path: string): void {
    if (existsSync(this.file('json')) || existsSync(this.file('axes.json'))) return
    const k = readBeside(path, sizeOf(path))
    if (!k) return
    try {
      mkdirSync(dir(), { recursive: true })
      writeFileSync(this.file('json'), k.tracks)
      if (k.axes) writeFileSync(this.file('axes.json'), k.axes)
      log.info('tracking taken over from beside the video')
    } catch (e) {
      log.warn('tracking beside the video could not be taken over', e)
    }
  }

  /** Puts the tracking beside the video. Returns what went wrong, if anything. */
  async keepBeside(): Promise<string | null> {
    const [video, key] = [this.video, this.key]
    if (!video) return 'no video is open'
    this.saveMeta()
    // The engine writes its file a moment after a change.
    await new Promise((r) => setTimeout(r, 700))
    if (this.video !== video) return 'another video was opened'
    try {
      const read = (ext: string): string | null => (existsSync(join(dir(), `${key}.${ext}`)) ? readFileSync(join(dir(), `${key}.${ext}`), 'utf8') : null)
      const tracks = read('json')
      if (!tracks) return 'nothing was tracked'
      writeBeside(video, { version: 1, size: sizeOf(video), tracks, axes: read('axes.json') })
      return null
    } catch (e) {
      log.warn('tracking could not be put beside the video', e)
      return e instanceof Error ? e.message : String(e)
    }
  }

  /** A new video: its earlier tracking, if any, comes back. */
  loadVideo(path: string): void {
    if (this.shapeTimer) {
      clearTimeout(this.shapeTimer)
      this.shapeTimer = null
      this.saveMeta()
    }
    if (path !== this.video) this.stop()
    else void this.tracker?.cancel()
    if (path !== this.video) this.ticked = {}
    this.video = path
    this.key = String(sizeOf(path))
    this.meta = { vr: null, aspect: 16 / 9, axes: {} }
    this.tracker = null
    this.fromBeside(path)
    try {
      if (existsSync(this.file('axes.json'))) this.meta = { ...this.meta, ...(JSON.parse(readFileSync(this.file('axes.json'), 'utf8')) as Meta) }
    } catch (e) {
      log.warn('tracked axes unreadable', e)
    }
    if (Object.keys(this.meta.axes).length) {
      if (!this.keptAxes().length) this.device.tuning.setTrackedAxes(this.meta.axes)
      this.meta.axes = {}
      this.saveMeta()
    }
    if (this.meta.shapes) {
      const old = Object.entries(this.meta.shapes).filter(([, v]) => v && !isPlain(cleanShape(v)))
      this.meta.adjust = { ...Object.fromEntries(old.map(([a, v]) => [a, [{ from: 0, to: 1e9, shape: cleanShape(v) }]])), ...this.meta.adjust }
      delete this.meta.shapes
    }
    if (existsSync(this.file('json'))) this.tracker = this.make()
    this.past = []
    this.selection = { section: null, part: null, mark: null }
    this.pastAt = -1
    this.pending = null
    this.muted.clear()
    this.adjustOn = true
    // What is generated, if anything is.
    this.output = TRACK_AXES.some((a) => this.meta.made?.[a]?.where.length) ? 'tracking' : 'off'
    this.applyOutput()
    this.send()
  }

  private make(): Tracker {
    const v = this.meta.vr
    return new (loadEngine().MotionTracker)(
      this.video!,
      this.file('json'),
      v ? { projection: v.projection, stereo: v.stereo, lensFov: v.lensFov, yaw: v.yaw, pitch: v.pitch, fov: v.fov } : undefined,
      this.meta.aspect,
      true
    )
  }

  private saveMeta(): void {
    try {
      mkdirSync(dir(), { recursive: true })
      writeFileSync(this.file('axes.tmp'), JSON.stringify(this.meta))
      renameSync(this.file('axes.tmp'), this.file('axes.json'))
    } catch (e) {
      log.error('could not save tracked axes', e)
    }
  }

  private get kept(): Partial<Record<TrackAxis, number[]>> {
    return this.device.tuning?.tracked ?? {}
  }

  /** Another script version: its own tracked axes play. */
  versionChanged(): void {
    this.applyOutput()
    this.send()
  }

  keptAxes(): TrackAxis[] {
    return TRACK_AXES.filter((a) => (this.kept[a]?.length ?? 0) > 0)
  }

  options(): StudioOptions {
    // `strength`: from before it was a slider.
    const o: Partial<StudioOptions> & { strength?: keyof typeof STRENGTH } = settings().studio ?? {}
    // An axis with its own script stays that unless ticked for this video.
    const axes = Object.fromEntries(
      TRACK_AXES.map((a) => [a, this.ticked[a] ?? (this.device.hasScript(a) ? false : (o.axes?.[a] ?? true))])
    ) as StudioOptions['axes']
    return { splitAtCuts: o.splitAtCuts ?? true, multi: Math.min(47, Math.max(0, o.multi ?? STRENGTH[o.strength ?? 'natural'])), lineUp: o.lineUp ?? true, audio: o.audio ?? true, axes }
  }
  /** Axes ticked or unticked by hand for this video. */
  private ticked: Partial<Record<TrackAxis, boolean>> = {}

  private hasStroke(): boolean {
    return this.device.engine.strokePoints().length > 0
  }

  setOptions(c: Partial<StudioOptions>): void {
    const { axes, ...rest } = c
    if (axes) this.ticked = { ...axes }
    updateSettings((s) => {
      // Remembered for next time, except for axes this video scripts itself.
      const keep = axes ? Object.fromEntries(TRACK_AXES.filter((a) => !this.device.hasScript(a)).map((a) => [a, axes[a]])) : {}
      s.studio = { ...s.studio, ...rest, axes: { ...(s.studio?.axes ?? {}), ...keep } as StudioOptions['axes'] }
    })
    this.send()
  }

  // ── History ───────────────────────────────────────────────────────────────

  private past: (HistoryEntry & { snap: number; made: Meta['made']; adjust: Meta['adjust']; what: Selection })[] = []
  private pastAt = -1
  private selection: Selection = { section: null, part: null, mark: null }
  private chosen: StudioState['chosen'] = null
  /** What the tracking that is running was asked for; noted when it ends. */
  private pending: string | null = null

  private note(label: string): void {
    const t = this.tracker
    if (!t) return
    this.past = this.past.slice(0, this.pastAt + 1)
    this.past.push({ label, at: Date.now(), snap: t.snap(), made: this.meta.made, adjust: this.meta.adjust, what: this.selection })
    if (this.past.length > 80) this.past.shift()
    this.pastAt = this.past.length - 1
  }

  /** Choosing something is a step as well, with everything else as it was. After going back it isn't: that would take
   *  away what can still be redone. */
  select(what: Selection, label: string): void {
    const old = this.selection
    this.selection = what
    const last = this.past[this.past.length - 1]
    if (!label || !last || this.pastAt < this.past.length - 1 || this.busy()) return
    if (JSON.stringify(old) === JSON.stringify(what)) return
    // Dragging a highlight, or clicking through parts, is one step.
    if (last.selection && last.label === label && Date.now() - last.at < 1500) Object.assign(last, { what, at: Date.now() })
    else {
      this.past.push({ ...last, label, at: Date.now(), selection: true, what })
      if (this.past.length > 80) this.past.shift()
      this.pastAt = this.past.length - 1
    }
    this.send()
  }

  goHistory(i: number): void {
    const e = this.past[i]
    const t = this.tracker
    if (!e || !t || this.busy()) return
    if (!t.restore(e.snap)) return
    // Always replaced, never changed in place: the entry's own are still as they were.
    this.meta.made = e.made
    this.meta.adjust = e.adjust
    this.pastAt = i
    this.selection = e.what
    this.chosen = { n: (this.chosen?.n ?? 0) + 1, what: e.what }
    this.curvesVersion++
    this.saveMeta()
    this.applyOutput()
    this.send()
  }

  private busy(): boolean {
    const p = this.tracker?.view().phase
    return p === 'tracking' || p === 'cuts'
  }

  // ── What the device gets ──────────────────────────────────────────────────

  private output: StudioOutput = 'off'
  private isOpen = false

  opened(on: boolean): void {
    this.isOpen = on
    this.applyOutput()
  }

  setOutput(o: StudioOutput): void {
    this.output = o
    log.info(`studio output: ${o}`)
    this.applyOutput()
    this.send()
  }

  /** In Play the script plays as always; in Studio what was chosen. */
  private applyOutput(): void {
    const all = (f: (a: AxisName) => 'tracked' | 'off') => Object.fromEntries(AXES.map((a) => [a, f(a)])) as Record<AxisName, 'tracked' | 'off'>
    if (!this.isOpen || this.output === 'script') {
      this.pushTracked()
      // In Studio an axis that is switched off doesn't go through either.
      const off = this.isOpen && this.muted.size > 0
      this.device.tuning.setOverride(off ? this.device.tuning.without([...this.muted]) : null)
    } else if (this.output === 'off') this.device.tuning.setOverride(all(() => 'off'))
    else {
      const now = TRACK_AXES.map((a) => ({ axis: a, points: this.ready_(a) })).filter((x) => x.points.length >= 4)
      this.device.engine.setTracked(now.map((a) => ({ axis: a.axis, confidence: 1, points: a.points })))
      this.device.tuning.setOverride(all((a) => (now.some((x) => x.axis === a) ? 'tracked' : 'off')))
      // Whoever draws what plays (the visualizer, the graphs) has to look again.
      this.device.tuning.renewed()
    }
  }

  /** What is generated and adjusted, nothing else; an axis switched off plays nothing. */
  private ready_(a: TrackAxis): number[] {
    const m = this.meta.made?.[a]
    return m && !this.muted.has(a) ? playable(this.final(a, !this.adjustOn), m.where) : []
  }

  /** Axes that don't go through to the device and the visualizer, for now. */
  private muted = new Set<TrackAxis>()

  setMuted(axes: TrackAxis[]): void {
    this.muted = new Set(axes.filter((a) => TRACK_AXES.includes(a)))
    this.applyOutput()
    this.send()
  }

  /** Off: what is played and drawn is as it was generated. What is saved is always adjusted. */
  private adjustOn = true

  setAdjustOn(on: boolean): void {
    this.adjustOn = !!on
    this.curvesVersion++
    this.applyOutput()
    this.send()
  }

  removeAxes(axes: TrackAxis[]): void {
    const left = { ...this.kept }
    for (const a of axes) delete left[a]
    this.device.tuning.setTrackedAxes(left)
    if (!(this.isOpen && this.output === 'tracking')) this.pushTracked()
    const fixes = { ...this.device.tuning.current.axes }
    for (const a of axes) if (fixes[a]?.source === 'tracked') fixes[a] = { ...fixes[a], source: undefined }
    this.device.refreshTracked()
    this.device.tuning.setFixes({ axes: fixes })
    log.info(`tracked axes removed: ${axes.join(', ')}`)
    this.send()
  }

  // ── Live ──────────────────────────────────────────────────────────────────

  live(what: string, ms: number, parts?: number[]): void {
    if (what === 'to') this.tracker?.liveTo(ms)
    else if (what === 'end') this.tracker?.liveEnd()
    else
      this.queue = this.queue
        .then(async () => {
          const t = await this.ready()
          if (!t) return
          this.saveMeta()
          if (t.live(ms, parts)) this.pending = 'Tracked live'
          this.send()
        })
        .catch((e: unknown) => log.error('live tracking failed', e))
  }

  // ── The job ───────────────────────────────────────────────────────────────

  /** Studio opened (or the first edit): the video gets its section and, for VR, its view. */
  async ready(): Promise<Tracker | null> {
    if (!this.video) return null
    const path = this.video
    if (!this.hasWork()) {
      // Nothing placed yet: whatever way a VR video is being looked at now is the way to track it.
      const vr = this.player.vr?.current()
      const before = JSON.stringify([this.meta.vr, this.meta.aspect])
      this.meta.vr = vr?.active && vr.format ? { ...vr.format, ...vr.view } : null
      this.meta.aspect = this.meta.vr ? (this.player.vr?.shape ?? 16 / 9) : this.meta.aspect
      if (!this.tracker || before !== JSON.stringify([this.meta.vr, this.meta.aspect])) {
        const old = this.tracker
        this.tracker = null
        await old?.cancel()
        this.tracker = this.make()
      }
    }
    const t = this.tracker!
    if (!t.view().sections.length) {
      try {
        await t.prepare()
      } catch (e) {
        log.error('could not read the video for tracking', e)
      }
    }
    if (this.video !== path) return null
    this.send()
    return t
  }

  /** Something was pinned or tracked, so the view it was done in must stay. */
  private hasWork(): boolean {
    return !!this.tracker?.view().sections.some((s) => s.pins.length || s.status !== 'waiting')
  }

  /** Every change to sections, pins and parts comes through here, in order. */
  edit(what: string, a: unknown, b: unknown, c: unknown, d: unknown): void {
    this.queue = this.queue
      .then(async () => {
        const t = await this.ready()
        if (!t) return
        // Live tracking was just told to stop: let it finish its step.
        for (let i = 0; i < 80 && t.view().live; i++) await new Promise((r) => setTimeout(r, 25))
        if (!this.past.length) this.note('Opened')
        const n = Number(a)
        if (what === 'addMarker') t.addMarker(n)
        else if (what === 'removeMarker') t.removeMarker(n)
        else if (what === 'moveMarker') t.moveMarker(n, Number(b))
        else if (what === 'findCuts') t.findCuts()
        else if (what === 'lookThrough') {
          this.saveMeta()
          t.lookThrough(n, b as number[])
        } else if (what === 'setSoft') t.setSoft(n, b as number[], Number(c))
        else if (what === 'setSteady') t.setSteady(n, b as number[], Number(c))
        else if (what === 'skipMoment') t.skipMoment(n, (b as number | null) ?? undefined, c as number[])
        else if (what === 'useCuts') t.useCuts()
        else if (what === 'pin') {
          this.saveMeta()
          t.pin(n, b as TrackPart[], (c as TrackBox | null) ?? undefined)
        } else if (what === 'unpin') t.unpin(n)
        else if (what === 'setPart') t.setPart(n, Number(b), c as PartKind, d as PartLock)
        else if (what === 'removePart') t.removePart(n, Number(b))
        else if (what === 'setPresence') t.setPresence(n, b as TrackPart, Number(c), String(d))
        else if (what === 'setBackground') t.setBackground(n, (b as TrackBox | null) ?? undefined)
        else if (what === 'setDrivers') t.setDrivers(n, b as TrackDriver[])
        else if (what === 'trust') t.trust(n)
        else if (what === 'clear') t.clear(n)
        else if (what === 'track') {
          this.saveMeta()
          t.track(n)
        } else if (what === 'trackAll') {
          this.saveMeta()
          t.trackAll(n, this.options().splitAtCuts)
        } else if (what === 'setRest') t.setRest(n, !!b)
        else if (what === 'flip') t.flip(n)
        else if (what === 'scene') t.scene(n, String(b), String(c ?? ''))
        if (what === 'movePin') t.movePin(n, Number(b))
        else if (what === 'rest') t.rest(n, Number(b), !!c)
        else if (what === 'trackParts') {
          this.saveMeta()
          t.trackParts(n, b as number[])
        } else if (what === 'confirm') t.confirm(n, Number(b), !!c)
        else if (what === 'remember') {
          const p = b as TrackPart
          t.remember(n, p.id, { x: p.x, y: p.y, w: p.w, h: p.h }, p.rot ?? 0, p.dots ?? [], !!c)
        } else if (what === 'forget') t.forget(n, Number(b), !!c)
        else if (what === 'setLength') t.setLength(n, Number(b))
        else if (what === 'retrack') {
          if (t.retrack(n, Number(b), c as number[] | undefined)) this.pending = `Retracked ${clock(n)} – ${clock(Number(b))}`
        } else if (what === 'redo') {
          if (t.redo(n, b as number[])) this.pending = 'Tracked around new points'
        } else if (what === 'setGen') t.setGen(n, b as GenOptions)
        const label = LABELS[what]
        if (what === 'track' || what === 'trackAll' || what === 'trackParts') this.pending = LABELS[what] ?? null
        else if (label) this.note(label.replace('{t}', clock(n)))
        this.send()
      })
      .catch((e: unknown) => log.error(`studio: ${what} failed`, e))
  }
  private queue: Promise<unknown> = Promise.resolve()

  /** Tracked VR: back to the view the boxes belong to. */
  showView(): void {
    const v = this.meta.vr
    if (v && this.hasWork()) this.player.vr?.setView({ yaw: v.yaw, pitch: v.pitch, fov: v.fov })
  }

  pause(on: boolean): void {
    this.tracker?.pause(on)
    this.send()
  }

  async cancel(): Promise<void> {
    await this.tracker?.cancel()
    this.send()
  }

  async discard(): Promise<void> {
    await this.tracker?.discard()
    this.tracker = null
    this.meta.made = undefined
    // Adjustments were of what was made: they don't fit whatever is made next.
    this.meta.adjust = undefined
    this.saveMeta()
    this.curvesVersion++
    await this.ready()
    this.send()
  }

  private tick(): void {
    const t = this.tracker
    if (!t) return
    for (const l of t.drainLog()) (l.level === 'error' ? log.error : l.level === 'warn' ? log.warn : log.info)(l.message)
    if (this.pending && !this.busy()) {
      this.note(this.pending)
      this.pending = null
    }
    this.send()
  }

  // ── The script ────────────────────────────────────────────────────────────

  private generating = false

  /** Script points for some axes over a stretch, from what is tracked there. Nothing else changes. */
  async generate(axes: TrackAxis[], list: Stretch[]): Promise<void> {
    const t = this.tracker
    if (!t || this.generating || !list.length) return
    this.generating = true
    this.send()
    try {
      for (const s of list) {
        if (s.to > s.from) await this.generateIn(t, axes, s)
        if (this.tracker !== t) return
      }
      this.note(`Generated ${axes.join(', ')}${list.length > 1 ? ` in ${list.length} views` : ''}`)
      this.applyOutput()
    } catch (e) {
      log.error('generating failed', e)
    } finally {
      this.generating = false
      this.send()
    }
  }

  /** One stretch, each by itself: what is made in one view doesn't depend on another. */
  private async generateIn(t: NonNullable<Studio['tracker']>, axes: TrackAxis[], s: Stretch): Promise<void> {
      const o = this.options()
      const started = Date.now()
      const b = await t.build(o.multi, this.device.engine.strokePoints(), false, o.audio, s.from, s.to)
      if (this.tracker !== t) return
      const on = t.view().sections.filter((x) => (x.status === 'tracked' || x.status === 'rest') && x.startMs < s.to && x.endMs > s.from)
      const where = on.map((x) => ({ from: Math.max(x.startMs, s.from), to: Math.min(x.endMs, s.to) }))
      const made = { ...this.meta.made }
      for (const a of axes) {
        const got = b.axes.find((x) => x.axis === a)
        if (!got) continue
        const old = made[a] ?? { points: [], where: [], of: {}, confidence: 0 }
        let [points, all] = [old.points, old.where]
        for (const w of where) {
          points = splice(points, got.points, w)
          all = joined(all, w)
        }
        // What goes along with roll and pitch is worked out from those as they finally are.
        const free = (old.along ?? []).filter((x) => !where.some((w) => x.from < w.to && x.to > w.from))
        const along = a === 'sway' || a === 'surge' ? on.filter((x) => goesAlong(x as unknown as TrackSection, a)).map((x) => ({ from: Math.max(x.startMs, s.from), to: Math.min(x.endMs, s.to), k: x.gen.along })) : []
        made[a] = { along: [...free, ...along], points, where: all, of: { ...old.of, ...Object.fromEntries(on.map((x) => [x.id, x.rev])) }, confidence: got.confidence }
      }
      this.meta.made = made
      this.curvesVersion++
      this.saveMeta()
      // What was just made is what plays now.
      if (this.output === 'script') this.output = 'tracking'
      log.info(`generated ${axes.join(', ')} for ${clock(s.from)} – ${clock(s.to)} in ${Date.now() - started} ms`)
  }

  removeMade(axes: TrackAxis[]): void {
    const made = { ...this.meta.made }
    for (const a of axes) delete made[a]
    this.meta.made = made
    this.curvesVersion++
    this.saveMeta()
    this.note('Generated axes removed')
    this.applyOutput()
    this.send()
  }

  /** Generated points, adjusted. */
  private final(a: TrackAxis, plain = false): number[] {
    const m = this.meta.made?.[a]
    if (!m) return []
    return adjusted(a === 'sway' || a === 'surge' ? this.along(a, m, plain) : m.points, plain ? [] : (this.meta.adjust?.[a] ?? []))
  }

  /** Sway and surge as they go along with roll and pitch, adjustments of those included. */
  private along(a: 'sway' | 'surge', m: Made, plain: boolean): number[] {
    // Generated before this was kept: as the sections are set now.
    const list =
      m.along ??
      (this.tracker?.view().sections ?? [])
        .filter((x) => goesAlong(x as unknown as TrackSection, a))
        .flatMap((x) => m.where.filter((w) => w.from < x.endMs && w.to > x.startMs).map((w) => ({ from: Math.max(w.from, x.startMs), to: Math.min(w.to, x.endMs), k: x.gen.along })))
    let points = m.points
    for (const s of list) points = splice(points, follows(a, this.final('roll', plain), this.final('pitch', plain), s.from, s.to, s.k), s)
    return points
  }


  private madeView(): Partial<Record<TrackAxis, MadeAxis>> {
    const sections = this.tracker?.view().sections ?? []
    return Object.fromEntries(
      TRACK_AXES.filter((a) => this.meta.made?.[a]).map((a) => {
        const m = this.meta.made![a]!
        const old = sections.filter((x) => m.of[x.id] !== undefined && m.of[x.id] !== x.rev).map((x) => x.id)
        return [a, { where: m.where, old, last: m.points.length ? m.points[m.points.length - 2] : -1, confidence: m.confidence }]
      })
    )
  }

  // ── Into the motion engine ────────────────────────────────────────────────

  private pushTracked(): void {
    this.device.engine.setTracked(this.keptAxes().map((axis) => ({ axis, confidence: 1, points: this.kept[axis]! })))
  }

  /** How an axis is adjusted over a stretch. */
  setAdjust(axis: TrackAxis, s: Stretch, shape: AxisShape): void {
    if (!TRACK_AXES.includes(axis) || !(s.to > s.from)) return
    this.meta.adjust = { ...this.meta.adjust, [axis]: setAdjust(this.meta.adjust?.[axis] ?? [], s, shape) }
    this.curvesVersion++
    this.send()
    // Felt and seen while dragging, not only afterwards.
    if (!this.liveTimer)
      this.liveTimer = setTimeout(() => {
        this.liveTimer = null
        if (this.isOpen && this.output === 'tracking') this.applyOutput()
      }, 80)
    if (this.shapeTimer) clearTimeout(this.shapeTimer)
    this.shapeTimer = setTimeout(() => {
      this.shapeTimer = null
      this.note('Values changed')
      if (this.isOpen && this.output === 'tracking') this.applyOutput()
      this.saveMeta()
    }, 250)
  }
  private shapeTimer: NodeJS.Timeout | null = null
  private liveTimer: NodeJS.Timeout | null = null

  /** Saves the generated axes as a script version. `elsewhere`: what the sections without any do. */
  add(axes: TrackAxis[], slot: number, name: string, elsewhere: 'script' | 'rest'): void {
    const total = (this.tracker?.view().sections.at(-1)?.endMs ?? 0) | 0
    const kept: Meta['axes'] = {}
    for (const a of axes) {
      const m = this.meta.made?.[a]
      const p = this.final(a)
      if (m && p.length >= 4) kept[a] = complete(p, m.where, this.device.hasScript(a) ? this.device.engine.scriptPoints(a) : [], elsewhere, total)
    }
    if (!Object.keys(kept).length) return
    if (slot > 0) {
      if (this.device.tuning.state().versions[slot - 1]) this.device.tuning.selectVersion(slot)
      else this.device.tuning.addVersion(slot, name || 'Tracked')
      if (name) this.device.tuning.renameVersion(slot, name)
    }
    this.device.tuning.setTrackedAxes(kept)
    this.pushTracked()
    // The kept axes play; ones tracked before but not kept now go back to the file.
    const fixes = { ...this.device.tuning.current.axes }
    for (const a of TRACK_AXES) {
      if (kept[a]) fixes[a] = { ...fixes[a], source: 'tracked', off: undefined }
      else if (fixes[a]?.source === 'tracked') fixes[a] = { ...fixes[a], source: undefined }
    }
    this.device.refreshTracked()
    this.device.tuning.setFixes({ axes: fixes })
    log.info(`tracked axes kept: ${Object.keys(kept).join(', ') || 'none'}`)
    this.send()
  }

  async look(ms: number, b: TrackBox, n: number): Promise<Uint8Array | null> {
    return (await this.tracker?.look(ms, b, n)) ?? null
  }

  async dots(ms: number, b: TrackBox, n: number): Promise<number[]> {
    return (await this.tracker?.suggestDots(ms, b, n)) ?? []
  }

  // ── For the page ──────────────────────────────────────────────────────────

  layoutAt(ms: number): TrackLayout {
    const l = this.tracker?.layoutAt(ms)
    return { parts: (l?.parts ?? []) as TrackPart[], background: l?.background ?? null, tracked: l?.tracked ?? false, covered: l?.covered ?? [], dotsSeen: l?.dotsSeen ?? [] }
  }

  curves(): { script: Partial<Record<TrackAxis, number[]>>; tracked: Partial<Record<TrackAxis, number[]>>; raw: Partial<Record<TrackAxis, number[]>> } {
    const tracked: Partial<Record<TrackAxis, number[]>> = {}
    const raw: Partial<Record<TrackAxis, number[]>> = {}
    for (const a of TRACK_AXES) {
      const m = this.meta.made?.[a]
      if (!m) continue
      raw[a] = this.final(a, true)
      tracked[a] = this.final(a, !this.adjustOn)
    }
    const script: Partial<Record<TrackAxis, number[]>> = {}
    for (const a of TRACK_AXES) if (this.device.hasScript(a)) script[a] = this.device.engine.scriptPoints(a)
    return { script, tracked, raw }
  }

  state(): StudioState {
    const v = this.tracker?.view()
    return {
      video: this.video,
      phase: (v?.phase ?? 'idle') as StudioState['phase'],
      paused: v?.paused ?? false,
      progress: v?.progress ?? 0,
      speed: v?.speed ?? 0,
      error: v?.error ?? null,
      sections: (v?.sections ?? []) as StudioState['sections'],
      live: v?.live ?? false,
      output: this.output,
      muted: [...this.muted],
      adjustOn: this.adjustOn,
      history: this.past.map(({ label, at, selection }) => ({ label, at, selection })),
      historyAt: this.pastAt,
      chosen: this.chosen,
      liveAt: v?.liveAt ?? 0,
      adjust: this.meta.adjust ?? {},
      made: this.madeView(),
      generating: this.generating,
      fps: v?.fps ?? 0,
      cuts: v?.cuts ?? [],
      scanned: v?.scanned ?? false,
      options: this.options(),
      hasStroke: this.hasStroke(),
      scripted: TRACK_AXES.filter((a) => this.device.hasScript(a)),
      confidence: Object.fromEntries(TRACK_AXES.map((a) => [a, this.meta.made?.[a]?.confidence ?? 0])),
      added: this.keptAxes(),
      curves: this.curvesVersion
    }
  }

  send(): void {
    if (this.win.isDestroyed()) return
    const s = this.state()
    const text = JSON.stringify(s)
    if (text === this.lastSent) return
    this.lastSent = text
    this.win.webContents.send('studio:state', s)
  }

  private stop(): void {
    void this.tracker?.cancel()
    this.tracker = null
  }

  /** Removes the tracking cache of the current video (tests, Discard). */
  clean(): void {
    for (const e of ['json', 'axes.json']) rmSync(this.file(e), { force: true })
  }

  dispose(): void {
    clearInterval(this.timer)
    this.stop()
  }
}

export function registerStudioIpc(): void {
  // Looked up late: the device controller (which owns Studio) belongs to the window.
  const s = async (): Promise<Studio | undefined> => (await import('./device')).device()?.studio
  const on = (ch: string, f: (st: Studio, ...a: never[]) => unknown): void => {
    ipcMain.on(ch, (_e, ...a) => void s().then((st) => st && f(st, ...(a as never[]))))
  }
  ipcMain.handle('studio:state', async () => (await s())?.state() ?? null)
  on('studio:open', (st, open: boolean) => {
    st.opened(open)
    if (!open) return
    st.showView()
    void st.ready()
  })
  on('studio:options', (st, c: Partial<StudioOptions>) => st.setOptions(c))
  on('studio:edit', (st, w: string, a: unknown, b: unknown, c: unknown, d: unknown) => st.edit(w, a, b, c, d))
  on('studio:adjust', (st, a: TrackAxis, s: Stretch, v: AxisShape) => st.setAdjust(a, s, v))
  on('studio:generate', (st, a: TrackAxis[], s: Stretch[]) => st.generate(a, s))
  on('studio:adjustOn', (st, v: boolean) => st.setAdjustOn(v))
  on('studio:remove-made', (st, a: TrackAxis[]) => st.removeMade(a))
  ipcMain.handle('studio:look', async (_e, ms: number, b: TrackBox, n: number) => (await s())?.look(ms, b, n) ?? null)
  ipcMain.handle('studio:dots', async (_e, ms: number, b: TrackBox, n: number) => (await s())?.dots(ms, b, n) ?? [])
  on('studio:live', (st, w: string, ms: number, p?: number[]) => st.live(w, Number(ms) || 0, p))
  on('studio:muted', (st, a: TrackAxis[]) => st.setMuted(Array.isArray(a) ? a : []))
  on('studio:output', (st, o: StudioOutput) => st.setOutput(o))
  on('studio:select', (st, w: Selection, l: string) => st.select(w, String(l)))
  on('studio:history', (st, i: number) => st.goHistory(Number(i)))
  on('studio:remove-axes', (st, a: TrackAxis[]) => st.removeAxes(a))
  on('studio:pause', (st, p: boolean) => st.pause(!!p))
  on('studio:cancel', (st) => st.cancel())
  on('studio:add', (st, a: TrackAxis[], slot: number, name: string, how: 'script' | 'rest') => st.add(a, slot, name, how))
  on('studio:discard', (st) => st.discard())
  ipcMain.handle('studio:beside', async () => (await s())?.keepBeside() ?? null)
  ipcMain.handle('studio:layout', async (_e, ms: number) => (await s())?.layoutAt(ms) ?? { parts: [], background: null, tracked: false })
  ipcMain.handle('studio:curves', async () => (await s())?.curves() ?? { script: {}, tracked: {}, raw: {} })
}
