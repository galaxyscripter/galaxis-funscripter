/** What the main process tells the UI about the engine. */
export interface EngineInfo {
  version: string
  /** Replies from the simulated device's handshake (D0, D1, D2). */
  simulatedDevice: string[]
  logFile: string
}

/** Playback state, pushed to the UI about 20 times a second. */
export interface PlayerState {
  path: string | null
  loaded: boolean
  paused: boolean
  /** mpv is waiting for data. */
  buffering: boolean
  seeking: boolean
  ended: boolean
  /** Seconds. */
  time: number
  duration: number
  /** 0–100. */
  volume: number
  muted: boolean
  width: number
  height: number
  /** Why the current file failed to play. */
  error: string | null
  /** Why there is no video player at all (e.g. libmpv missing). */
  unavailable: string | null
  /** Playback speed, 1 = normal. */
  speed?: number
}

export type PlayerCommand =
  /** `fromStart`: ignore the saved resume point. */
  | { kind: 'load'; path: string; fromStart?: boolean }
  | { kind: 'play' }
  | { kind: 'pause' }
  | { kind: 'toggle' }
  | { kind: 'seek'; seconds: number }
  | { kind: 'seekBy'; seconds: number }
  | { kind: 'volume'; volume: number }
  | { kind: 'mute'; muted: boolean }
  | { kind: 'speed'; speed: number }
  /** Enlarged and moved (shares of the enlarged picture). */
  | { kind: 'zoom'; k: number; x: number; y: number }
  /** Around the picture. */
  | { kind: 'canvas'; colour: string }

export type VrProjection = '180' | '360' | 'fisheye'
export type VrStereo = 'mono' | 'sbs' | 'tb'
export interface VrFormat {
  projection: VrProjection
  stereo: VrStereo
  /** Fisheye lens field of view, degrees. */
  lensFov: number
}
/** Degrees. Yaw: left/right, pitch: up/down, fov: horizontal field of view. */
export interface VrView {
  yaw: number
  pitch: number
  fov: number
}
export interface VrState {
  path: string | null
  /** Shown flattened (a VR layout is in force). */
  active: boolean
  format: VrFormat | null
  /** What the file name / size suggested. */
  detected: VrFormat | null
  /** The user picked the layout for this video. */
  overridden: boolean
  view: VrView
}

/** Where the video sits in the window, in CSS pixels from the page's top-left. */
export interface VideoRect {
  x: number
  y: number
  width: number
  height: number
  visible: boolean
}

export const AXES = ['stroke', 'surge', 'sway', 'twist', 'roll', 'pitch', 'vibe', 'suction'] as const
export type AxisName = (typeof AXES)[number]

/** Device units: 0–100 = the axis's full travel. Speed cap in % of travel per second. */
export interface AxisLimits {
  min: number
  max: number
  speedCap: number
  /** Script 0 goes to max and 100 to min. */
  invert: boolean
}

export type MotionCurve = 'linear' | 'smooth' | 'ease'

/** Once per device: the hard limits everything else sits inside, and how it is driven. */
export interface DeviceProfile {
  axes: Record<AxisName, AxisLimits>
  /** Acceleration limit, % of travel per second²; 0 = off. */
  accel: number
  /** How long switching presets takes, ms. */
  blendMs: number
  /** Safe-start speed, %/s. */
  startSpeed: number
  watchdogMs: number
  rateHz: number
}

/** A feel preset on one axis, as % of the device's safe range. */
export interface FeelAxis {
  lo: number
  hi: number
  /** Own speed cap, %/s (carried over from old presets; the device's still applies). */
  speed?: number
  /** Carried over from old presets that inverted an axis. */
  invert?: boolean
}

export interface FeelPreset {
  name: string
  axes: Record<AxisName, FeelAxis>
  /** %, 100 = as scripted. */
  intensity: number
  /** How much twist, roll, pitch, surge and sway move, %. */
  extra: number
}

export interface SmoothingValues {
  curve: MotionCurve
  windowMs: number
  turnMs: number
  /** Ignore moves smaller than this, % of travel. */
  micro: number
  humanMs: number
  humanDepth: number
  soft: boolean
  /** %/s; 0 = no more than the device's own. */
  maxSpeed: number
  /** %/s²; 0 = no more than the device's own. */
  accel: number
  /** Axes with their own window, ms; the rest follow `windowMs`. */
  perAxis: Partial<Record<AxisName, number>>
}

export interface SmoothingPreset extends SmoothingValues {
  name: string
}

export type AxisSource = 'file' | 'tracked' | 'generated' | 'off'

/** Corrections for one axis of one video. Missing = as written. */
export interface AxisFixes {
  off?: boolean
  source?: AxisSource
  /** %, 100 = as written. */
  sensitivity?: number
  min?: number
  max?: number
  invert?: boolean
  /** On top of the video's offset, ms. */
  offsetMs?: number
}

export interface FillRule {
  on: boolean
  intensity: number
  smoothing: number
}

/** Script fixes: saved per video, following the file when it is renamed or moved. */
export interface VideoFixes {
  /** Negative = the device moves earlier. The global delay still applies on top. */
  offsetMs?: number
  axes?: Partial<Record<AxisName, AxisFixes>>
  /** Smoothing fields that win over the smoothing preset for this video. */
  smoothing?: Partial<SmoothingValues>
  fill?: Partial<Record<GeneratedAxis, FillRule>>
  /** A gap must be this long to be filled, seconds. */
  gapS?: number
}

/** Temporary changes made while playing. */
export interface LiveState {
  /** %, 100 = the preset's own. */
  length: number
  /** % of the device range. */
  depth: number
  /** Steps of smoothness. */
  smooth: number
  edge: boolean
}

/** Presets, fixes and nudges, pushed to the UI on change. */
export interface TuningState {
  device: DeviceProfile
  feel: (FeelPreset | null)[]
  activeFeel: number
  /** The active preset as currently set (may have unsaved edits). */
  feelNow: FeelPreset
  feelDirty: boolean
  smoothing: (SmoothingPreset | null)[]
  activeSmoothing: number
  smoothingNow: SmoothingPreset
  smoothingDirty: boolean
  /** Global delay, ms. */
  delayMs: number
  connectOnLaunch: boolean
  video: string | null
  fixes: VideoFixes
  hasFixes: boolean
  /** Script versions of this video: names by slot 1–9, null = empty. Slot 0 is the original. */
  versions: ({ name: string; axes: string } | null)[]
  version: number
  live: LiveState
  /** Delay in force: global + the video's offset. */
  effectiveDelayMs: number
  /** Device range each axis can reach now (preset and nudges applied), AXES order. */
  ranges: { min: number; max: number }[]
  /** Goes up when the motion itself changes (fixes, presets, sources). */
  revision: number
}

/** The simulated SR6's port name. */
export const SIMULATED_PORT = 'simulated'

export interface DeviceSettings {
  /** Settings layout; 2 = Phase 5b. */
  version: 2
  /** Last port connected: a serial path, or SIMULATED_PORT. */
  port: string | null
  connectOnLaunch: boolean
  /** Positive = the device acts later than the video. */
  delayMs: number
  /** Emergency stop shortcut, Electron accelerator. */
  estop: string
  profile: DeviceProfile
  /** Feel presets on keys 1–0 (null = empty slot). */
  feel: (FeelPreset | null)[]
  activeFeel: number
  /** Smoothing presets on ⇧1–⇧0. */
  smoothing: (SmoothingPreset | null)[]
  activeSmoothing: number
}

/** Settings → Appearance. */
export interface UiSettings {
  /** Interface size, %. */
  scale: number
  /** 'system' = as the Mac or Windows is. */
  look: 'dark' | 'light' | 'system'
  /** Around the picture in Studio and the Editor. */
  canvas: string
  /** Show the ⓘ buttons. */
  info: boolean
  /** Library thumbnails, px wide. */
  thumb: number
  /** How much video shows through floating panels, 0–60 %. */
  transparency: number
  tray: 'auto' | 'always'
  fullscreenControls: 'auto' | 'always'
  reduceMotion: boolean
  heatmap: boolean
  /** The tabs there are besides Play. Studio off: Galaxis Funscripter only plays scripts. */
  library: boolean
  studio: boolean
  /** What there is when it starts: nothing in Play, or the last video where it was left. */
  start: 'play' | 'last'
}

/** Settings → Playback. */
export type StudioStep = '1f' | '5f' | '10f' | '0.5s' | '1s' | 'play'

export interface PlaybackSettings {
  resume: boolean
  rememberVolume: boolean
  onEnd: 'stop' | 'next' | 'shuffle'
  /** Seconds. */
  seekStep: number
  /** Arrow keys in Studio: frames, or seconds, or the same as in Play. */
  studioStep: StudioStep
  hwdec: 'auto' | 'on' | 'off'
  /** Starting VR field of view, degrees. */
  vrFov: number
  whenPaused: 'hold' | 'centre'
  /** Seconds to wait after play before the device moves. */
  countIn: number
}

export interface Settings {
  device: DeviceSettings
  volume: number
  muted: boolean
  ui: UiSettings
  playback: PlaybackSettings
  /** Keys changed from their defaults: action → key. */
  shortcuts: Record<string, string>
  studio?: Partial<StudioOptions>
}

export type SettingsPatch = {
  ui?: Partial<UiSettings>
  playback?: Partial<PlaybackSettings>
  /** Replaces the whole map. */
  shortcuts?: Record<string, string>
}

export interface AboutInfo {
  version: string
  engine: string
  mpv: string
  device: string
  library: string
  video: string
}

export interface PortInfo {
  name: string
  label: string
  usb: boolean
}

export type DevicePhase = 'disconnected' | 'homing' | 'waiting' | 'playing' | 'resting' | 'stalled' | 'testing' | 'stopped'

/** Pushed to the UI about 15 times a second. */
export interface DeviceStatus {
  phase: DevicePhase
  /** Port or "Simulated SR6" while connected. */
  device: string | null
  info: { name: string; tcode: string; axes: AxisName[]; raw: string[] }
  armed: boolean
  /** Device position (0–100) per axis, in AXES order. */
  positions: number[]
  linesSent: number
  lastLine: string
  error: string | null
  stalls: number
  delayMs: number
  limits: Record<AxisName, AxisLimits>
  /** The video plays on while the device rests. */
  motionPaused: boolean
  /** ms left before the device starts after pressing play. */
  countInLeft: number
  /** Axes with a script for the current video. */
  scriptAxes: AxisName[]
  /** A connect is in progress (the SR6 restarts when its port opens: 1–3 s). */
  connecting: boolean
  /** Global e-stop shortcut, in Electron accelerator form. */
  estopShortcut: string
}

export interface ScriptsInfo {
  video: string
  scripts: { axis: AxisName; file: string; actions: number; durationMs: number; generated?: boolean }[]
  errors: string[]
}

/** Axes that can be generated from a stroke script. */
export const GENERATED_AXES = ['surge', 'sway', 'twist', 'roll', 'pitch'] as const
export type GeneratedAxis = (typeof GENERATED_AXES)[number]

/** What the Script panel needs to know about the current video's axes. */
export interface AxisInfo {
  axis: AxisName
  /** Script file beside the video, or null. */
  file: string | null
  tracked: boolean
  /** Long gaps in its own script while the stroke carries on. */
  gaps: number
  gapMs: number
  /** What Export would write for it, if it is generated or filled. */
  exportPath: string | null
  exportExists: boolean
}

export interface LibraryVideo {
  id: number
  path: string
  name: string
  size: number
  /** Unix seconds. */
  modified: number
  added: number
  /** 0 until the file has been read. */
  durationMs: number
  width: number
  height: number
  vr: boolean
  axes: AxisName[]
  /** Script speed over the video as hex digits; empty without a script. */
  heat: string
  /** Has script fixes. */
  tuned: boolean
  /** Thumbnail file name (load as galaxy-thumb://t/<name>). */
  thumb: string | null
  resumeMs: number
  /** Unix seconds; 0 = never played. */
  lastPlayed: number
}

export interface LibraryFolder {
  path: string
  videos: number
  /** Folder not found (unplugged drive, moved or renamed). */
  missing: boolean
}

export interface LibraryStatus {
  scanning: boolean
  /** Videos still waiting for duration and thumbnail. */
  pending: number
  version: number
  error: string | null
}

export const TRACK_AXES = ['stroke', 'surge', 'sway', 'twist', 'roll', 'pitch'] as const
export type TrackAxis = (typeof TRACK_AXES)[number]

/** Box in picture coordinates, 0–1. */
export interface TrackBox {
  x: number
  y: number
  w: number
  h: number
}

export type PartKind = 'head' | 'left' | 'right' | 'hips' | 'chest' | 'custom' | 'ignore' | 'base' | 'tip' | 'belly' | 'legs'
export type PartLock = 'fixed' | 'follow' | 'loose'

/** A part being followed, at one moment. */
export interface TrackPart extends TrackBox {
  id: number
  kind: PartKind
  lock: PartLock
  /** Not in the picture at that moment. */
  gone: boolean
  /** Something is in front of it: from here until a point where it isn't. */
  covered?: boolean
  noLook?: boolean
  /** Something is in front of some of it at this moment. */
  partly?: boolean
  /** Dots that can't be seen at this moment, as bits. */
  hid?: number
  /** Tilt, radians. */
  rot?: number
  /** x, y, … 0–1 within the box. */
  dots?: number[]
  /** Its outline, like dots; fewer than three points = the box. */
  outline?: number[]
  /** The first five dots are eyes, nose and the corners of the mouth. */
  face?: boolean
}

/** Where everything is at one moment. */
export interface TrackLayout {
  parts: TrackPart[]
  background: TrackBox | null
  /** From tracking; otherwise from the pins around. */
  tracked: boolean
  /** Parts with something in front of them. */
  covered?: number[]
  /** Part, its dots that can be seen as bits, part, … */
  dotsSeen?: number[]
}

/** Numbers of the base and tip points' boxes. */
export const BASE_ID = 1001
export const TIP_ID = 1002

/** Which parts drive an axis; none = automatic. */
export interface TrackDriver {
  parts: number[]
  /** Whichever moves most at the moment, instead of all together. */
  strongest: boolean
}

export interface TrackDoubt {
  from: number
  to: number
  why: 'lost' | 'apart'
}

/** What the device gets while Studio is open. */
export type StudioOutput = 'tracking' | 'script' | 'off'

/** What is chosen in Studio: a section, one of its parts, a highlight. Not where the playhead is. */
export interface Selection {
  section: number | null
  part: number | null
  mark: Stretch | null
}

export interface HistoryEntry {
  /** Only something was chosen; nothing was changed. */
  selection?: boolean
  label: string
  /** ms since 1970. */
  at: number
}

export interface TrackSection {
  id: number
  startMs: number
  endMs: number
  status: 'waiting' | 'tracking' | 'tracked' | 'rest' | 'needs'
  confidence: number
  /** Moments where the boxes were placed by hand. */
  pins: number[]
  /** Stretches where the boxes may not be on what they were put on. They stay in the script. */
  doubts: TrackDoubt[]
  /** The device rests here: from, to, … */
  rests: number[]
  /** Followed so far: from, to, … */
  seen: number[]
  /** Per axis, in TRACK_AXES order. */
  drivers: TrackDriver[]
  gen: GenOptions
  rev: number
  parts: PartView[]
  /** Base to tip in picture widths, when not foreshortened; 0 = the longest it was placed. */
  length: number
  flip: boolean
  /** Pins or markers changed since it was tracked. */
  stale: boolean
  queued: boolean
  /** Neighbours with the same number are one scene: what is done there. */
  scene: number
  action: string
  /** The camera view: 0 = A. It can come back in its scene. */
  camera: number
  label: string
}

/** Top, bottom and intensity of one tracked axis. */
export interface AxisShape {
  /** 0–100. */
  lo: number
  hi: number
  /** %; 100 = as tracked. */
  intensity: number
  /** Moves everything up or down, %. */
  height: number
  /** ms. */
  smooth: number
  /** Movements smaller than this are skipped, %. */
  micro: number
  /** ms; positive = later. */
  offset: number
  flip: boolean
}

export interface Stretch {
  from: number
  to: number
}

/** A shape in force over a stretch. */
export interface Adjustment extends Stretch {
  shape: AxisShape
}

/** How a section's script is made from its parts. */
export interface GenOptions {
  /** Exactly where the part is, made to fit, or only how it moves. */
  depth: 'exact' | 'fit' | 'movement'
  /** How far a part reaches beyond its middle, in halves of its box. */
  pad: number
  sense: number
  /** Roll from how the shaft leans, and how far sway goes along (1 = the base stays). */
  lean: boolean
  along: number
  /** Twist and pitch from how the parts are turned in space; surge goes along. */
  solid: boolean
  /** Towards the camera is away from it. */
  other: boolean
  /** What is at the tip counts most. */
  tip: boolean
  /** The stroke's highest and lowest moment: ms, value; empty = not said. */
  top: number[]
  bottom: number[]
  /** How far strokes are brought to the same reach, and how much of the shape between turns is kept, 0–1. */
  even: number
  detail: number
  /** How far roll is straightened towards the base, 0–1. */
  settle: number
  /** The stroke's range comes from what touches the shaft, 0–1; how far other parts add to it; how much that takes
   *  their own movement; how far the mouth is preferred. */
  touch: number
  reach: number
  moving: number
  mouth: number
  weights: { part: number; w: number }[]
}

export type StepState = 'open' | 'confirmed' | 'check'

/** One part in one section. */
export interface PartView {
  id: number
  kind: PartKind
  /** Followed: from, to, … */
  seen: number[]
  /** Where it was placed by hand. */
  pins: number[]
  sure: number
  stage: StepState
  /** Points placed since it was last followed there. */
  fresh: number[]
  /** Moments its looks were remembered at, and moments something else was taken for it. */
  looks: number[]
  /** Points that give no look: covered, gone, or deleted. */
  bare: number[]
  /** Points where it is covered: what is there then is remembered too. */
  covers: number[]
  /** Points from which it is out of the picture. */
  away: number[]
  /** Moments it is worth placing at, and whether the section was looked through for it. */
  moments: number[]
  looked: boolean
  /** How steady its box is, 0–1. */
  steady: number
  /** How much its motion is smoothed, 0–1. */
  soft: number
  nots: number[]
}

/** What was generated for an axis. */
export interface MadeAxis {
  where: Stretch[]
  /** Sections whose tracking or drivers changed since. */
  old: number[]
  /** The last generated point, ms; −1 = none. */
  last: number
  confidence: number
}

export interface StudioOptions {
  axes: Record<TrackAxis, boolean>
  /** How far the other axes move from their middle, % of travel. */
  multi: number
  lineUp: boolean
  audio: boolean
  /** Track all: split at the cuts first. */
  splitAtCuts: boolean
}

/** Studio: motion tracking of the current video. */
export interface StudioState {
  video: string | null
  phase: 'idle' | 'cuts' | 'tracking' | 'done' | 'failed'
  paused: boolean
  progress: number
  speed: number
  error: string | null
  sections: TrackSection[]
  options: StudioOptions
  /** The video has a stroke script of its own. */
  hasStroke: boolean
  /** Axes with a script of their own (separate files or combined in one). */
  scripted: TrackAxis[]
  /** Tracking along with the player. */
  live: boolean
  output: StudioOutput
  /** Axes that don't go through to the device and the visualizer. */
  muted: TrackAxis[]
  adjustOn: boolean
  history: HistoryEntry[]
  /** The entry in force; later ones are undone. */
  historyAt: number
  /** What was chosen at the step gone back to; `n` counts how often. */
  chosen: { n: number; what: Selection } | null
  /** How far live tracking has got, ms. */
  liveAt: number
  adjust: Partial<Record<TrackAxis, Adjustment[]>>
  made: Partial<Record<TrackAxis, MadeAxis>>
  /** Generating right now. */
  generating: boolean
  /** Frames a second; 0 = not known yet. */
  fps: number
  /** Suggested markers (cuts), ms. */
  cuts: number[]
  /** Cuts were looked for. */
  scanned: boolean
  confidence: Partial<Record<TrackAxis, number>>
  /** Axes already added to the script options. */
  added: TrackAxis[]
  /** Goes up when the curves change. */
  curves: number
}

/** A video and its script, for its page. */
export interface VideoInfo {
  path: string
  size: number
  fps: number
  width: number
  height: number
  video: string
  audio: string
  /** Unix seconds; 0 = not in the library. */
  added: number
  thumb: string | null
  plays: number
  /** ms since 1970; 0 = never. */
  lastPlayed: number
  stats: import('./stats').ScriptStats | null
  /** Points per axis in the version in force. */
  points: Record<string, number>
}

/** The API the preload script exposes to the UI as `window.galaxy`. */
export interface GalaxyApi {
  engineInfo(): Promise<EngineInfo>
  platform: string
  player: {
    state(): Promise<PlayerState>
    onState(cb: (s: PlayerState) => void): () => void
    command(c: PlayerCommand): void
    setRect(r: VideoRect): void
    /** Called when the app asks the UI to open a file (menu, dev shortcut, file drop on the Dock). */
    onOpenRequest(cb: (path: string) => void): () => void
    /** Shows the file picker; resolves to the chosen video, or null. */
    openDialog(): Promise<string | null>
    /** Full path of a file dropped onto the window. */
    pathForFile(file: File): string
    /** Scripts found for the video just opened. */
    onScripts(cb: (s: ScriptsInfo) => void): () => void
    /** The video just opened continued from its saved position (seconds). */
    onResumed(cb: (r: { path: string; seconds: number }) => void): () => void
    /** VR layout and view of the current video. */
    vr(): Promise<VrState | null>
    onVr(cb: (s: VrState) => void): () => void
    setVrView(v: Partial<VrView>): void
    resetVrView(): void
    /** A layout for this video (null = show as 2D); undefined = back to the automatic guess. */
    setVrFormat(f: VrFormat | null | undefined): void
  }
  library: {
    list(): Promise<LibraryVideo[]>
    folders(): Promise<LibraryFolder[]>
    status(): Promise<LibraryStatus>
    /** Shows the folder picker and scans what's chosen. Resolves to an error message or null. */
    addFolder(): Promise<string | null>
    removeFolder(path: string): void
    /** Looks for new files; `rebuild` also makes every thumbnail again. */
    rescan(rebuild?: boolean): Promise<{ added: number; removed: number; changed: number }>
    /** Shows the file in Finder / Explorer. */
    reveal(path: string): void
    /** Clears the script fixes of any video. */
    resetFixes(path: string): void
    onChanged(cb: (s: LibraryStatus) => void): () => void
  }
  device: {
    ports(): Promise<PortInfo[]>
    /** `port`: a serial path or SIMULATED_PORT. Resolves to an error message, or null when connected. */
    connect(port: string): Promise<string | null>
    disconnect(): void
    estop(): void
    /** Device range and drive settings; applies and saves at once. */
    setProfile(change: Partial<Omit<DeviceProfile, 'axes'>> & { axes?: Partial<Record<AxisName, AxisLimits>> }): void
    restoreProfile(): void
    setDelay(ms: number): void
    setConnectOnLaunch(on: boolean): void
    /** Resolves to an error when another app already has the shortcut. */
    setEstop(accelerator: string): Promise<string | null>
    tuning(): Promise<TuningState>
    onTuning(cb: (t: TuningState) => void): () => void
    /** Feel presets: slots are 0–9. */
    selectFeel(slot: number): void
    editFeel(change: Partial<Omit<FeelPreset, 'axes'>> & { axes?: Partial<Record<AxisName, FeelAxis>> }): void
    saveFeel(): void
    /** Copies the active preset into the first empty slot. */
    duplicateFeel(): void
    createFeel(slot: number): void
    deleteFeel(slot: number): void
    selectSmoothing(slot: number): void
    editSmoothing(change: Partial<SmoothingPreset>): void
    saveSmoothing(): void
    duplicateSmoothing(): void
    createSmoothing(slot: number): void
    deleteSmoothing(slot: number): void
    /** Script fixes for the current video; saved by themselves. */
    setFixes(change: Partial<VideoFixes>): void
    setAxisFix(axis: AxisName, change: Partial<AxisFixes>): void
    resetFixes(): void
    videoInfo(path: string, durationMs: number): Promise<VideoInfo>
    selectVersion(slot: number): void
    /** Copies the version in force into a slot (or the first free one). */
    addVersion(slot?: number, name?: string): void
    renameVersion(slot: number, name: string): void
    deleteVersion(slot: number): void
    exportVersion(): Promise<{ files: string[]; error: string | null }>
    copyFixesFrom(path: string): void
    /** Videos that have fixes, for Copy from…. */
    fixedVideos(): Promise<{ path: string; name: string }[]>
    axisInfo(): Promise<AxisInfo[]>
    exportGenerated(): Promise<{ files: string[]; error: string | null }>
    /** Live nudges: steps up or down. */
    nudge(what: 'length' | 'depth' | 'smooth', steps: number): void
    edge(on: boolean): void
    resetLive(): void
    /** Turns the live length and depth into a new feel preset. Resolves to its name, or null when all slots are full. */
    saveLive(): Promise<string | null>
    /** What every axis plays, point for point (at, pos, …): no presets, no smoothing. */
    raw(): Promise<{ axis: AxisName; points: number[] }[]>
    /** Device targets per scripted axis between script times (ms), `points` samples each. */
    preview(fromMs: number, toMs: number, points: number): Promise<{ axis: AxisName; positions: number[] }[]>
    /** Script as written and as played between two script times (ms). */
    compare(axis: AxisName, fromMs: number, toMs: number, points: number): Promise<{ written: number[]; played: number[]; asked: number[]; sent: number[] } | null>
    /** Pause or resume motion while the video plays. */
    setMotionPaused(on: boolean): void
    /** Script speed over the video in `bins` slices (0–1); empty without a script. */
    heatmap(durationMs: number, bins: number): Promise<number[]>
    /** Test slider: a position moves the axis there while paused; null releases it. */
    test(axis: AxisName, position: number | null): void
    onStatus(cb: (s: DeviceStatus) => void): () => void
    settings(): Promise<Settings>
  }
  studio: {
    state(): Promise<StudioState>
    onState(cb: (s: StudioState) => void): () => void
    /** Studio mode opened or closed. */
    open(on: boolean): void
    setOptions(c: Partial<StudioOptions>): void
    addMarker(ms: number): void
    /** Takes away the marker a section starts at. */
    removeMarker(section: number): void
    moveMarker(section: number, ms: number): void
    findCuts(): void
    /** Looks through a section for the moments these parts are worth placing at. */
    lookThrough(section: number, parts: number[]): void
    /** How much these parts' motion is smoothed, 0–1. */
    setSoft(section: number, parts: number[], k: number): void
    /** How steady these parts' boxes are, 0–1. */
    setSteady(section: number, parts: number[], k: number): void
    /** They needn't be placed at this moment; null = at none. */
    skipMoment(section: number, ms: number | null, parts: number[]): void
    useCuts(): void
    /** Pins where everything is at a moment. */
    pin(ms: number, parts: TrackPart[], background: TrackBox | null): void
    unpin(ms: number): void
    movePin(from: number, to: number): void
    /** Tracks a stretch again; only these parts, or all. */
    retrack(from: number, to: number, parts?: number[]): void
    trackParts(section: number, parts: number[]): void
    confirm(section: number, part: number, on: boolean): void
    /** Follows parts again around their new points, from both sides. */
    redo(section: number, parts: number[]): void
    setGen(section: number, g: GenOptions): void
    /** Remembers how a part looks at a moment; `not`: that this isn't it. */
    remember(ms: number, part: TrackPart, not: boolean): void
    forget(ms: number, part: number, not: boolean): void
    /** Base to tip in picture widths. */
    setLength(section: number, length: number): void
    /** A small grey picture: size × size bytes. */
    look(ms: number, box: TrackBox, size: number): Promise<Uint8Array | null>
    suggestDots(ms: number, box: TrackBox, n: number): Promise<number[]>
    /** Makes script points for these axes over a stretch. */
    generate(axes: TrackAxis[], s: Stretch[]): void
    /** Whether what plays in Studio is adjusted. Saving always is. */
    setAdjustOn(on: boolean): void
    setAdjust(axis: TrackAxis, s: Stretch, shape: AxisShape): void
    /** Takes generated axes away again. */
    removeMade(axes: TrackAxis[]): void
    rest(from: number, to: number, on: boolean): void
    /** Tracks on from a moment, along with the player. */
    live(ms: number, parts?: number[]): void
    liveTo(ms: number): void
    liveEnd(): void
    setOutput(o: StudioOutput): void
    setMuted(axes: TrackAxis[]): void
    /** Goes to an entry of the history. */
    goHistory(i: number): void
    /** Notes what is chosen now; `label` for the history. */
    select(what: Selection, label: string): void
    /** Takes tracked axes away from this video's script options. */
    removeAxes(axes: TrackAxis[]): void
    setPart(section: number, part: number, kind: PartKind, lock: PartLock): void
    removePart(section: number, part: number): void
    /** When a part is in the picture: from here on, until here, or throughout. */
    setPresence(section: number, part: TrackPart, ms: number, what: 'leaves' | 'comes' | 'throughout'): void
    setBackground(section: number, box: TrackBox | null): void
    setDrivers(section: number, d: TrackDriver[]): void
    /** The doubtful stretch at `ms` is right after all. */
    trust(ms: number): void
    /** Forgets a section's tracking and pins. */
    clear(section: number): void
    track(section: number): void
    /** Everything that isn't tracked yet. */
    trackAll(ms: number): void
    /** Names and groups: the scene's action, a section's view and its name; a new scene here, or part of the one before. */
    scene(section: number, what: 'action' | 'camera' | 'label' | 'new' | 'join', value?: string): void
    setRest(section: number, rest: boolean): void
    /** Turns a section's stroke over. */
    flip(section: number): void
    pause(on: boolean): void
    cancel(): void
    /** Keeps `axes` as the Tracked source in the Script panel. */
    add(axes: TrackAxis[], slot: number, name: string, elsewhere: 'script' | 'rest'): void
    /** Puts the tracking in a hidden folder beside the video; what went wrong, if anything. */
    keepBeside(): Promise<string | null>
    discard(): void
    layoutAt(ms: number): Promise<TrackLayout>
    /** Points per axis, flat (at, pos, …): the video's own scripts and everything tracked. */
    curves(): Promise<{ script: Partial<Record<TrackAxis, number[]>>; tracked: Partial<Record<TrackAxis, number[]>>; raw: Partial<Record<TrackAxis, number[]>> }>
  }
  settings: {
    get(): Promise<Settings>
    set(change: SettingsPatch): void
    onChange(cb: (s: Settings) => void): () => void
    about(): Promise<AboutInfo>
    /** Versions and recent log lines, copied to the clipboard. */
    copyDiagnostics(): Promise<void>
    openFolder(which: 'logs' | 'settings'): void
    /** Resolves to a message to show, or null when cancelled. */
    exportAll(): Promise<string | null>
    importAll(): Promise<string | null>
    resetAll(): Promise<void>
  }
  window: {
    toggleFullscreen(): void
    onFullscreen(cb: (fullscreen: boolean) => void): () => void
    isFullscreen(): Promise<boolean>
  }
  /** Menu commands forwarded to the UI (e.g. "toggle-device-panel"). */
  onMenu(cb: (command: string) => void): () => void
}
