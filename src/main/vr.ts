import { app } from 'electron'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import type { VrFormat, VrProjection, VrState, VrView } from '../shared/api'
import { loadEngine, type VideoPlayerHandle } from './engine'
import { log } from './log'
import { settings } from './settings'

/**
 * VR → 2D. mpv runs a small GPU shader (written here, per layout) that draws the view a
 * camera inside the sphere would see; yaw, pitch and field of view are shader options that
 * change live. This replaces the plan's CPU `v360` filter: the same maths, but on the GPU,
 * so 8K 60 fps stays hardware-decoded with no frame copies. With `keepaspect=no`, mpv
 * stretches the shader's output to the video area and the shader accounts for that aspect.
 */

export const DEFAULT_VIEW: VrView = { yaw: 0, pitch: 0, fov: 100 }
const startView = (): VrView => ({ ...DEFAULT_VIEW, fov: settings().playback.vrFov })
export const FOV_MIN = 40
export const FOV_MAX = 140

// ── Saved per-video layout and view ─────────────────────────────────────────

interface Saved {
  /** User's choice; missing = guessed from the name. `null` projection = shown as 2D. */
  format?: VrFormat | null
  view?: VrView
}

const file = (): string => join(app.getPath('userData'), 'vr-views.json')
let saved: Record<string, Saved> | null = null
let saveTimer: NodeJS.Timeout | null = null

function all(): Record<string, Saved> {
  if (saved) return saved
  saved = {}
  try {
    if (existsSync(file())) saved = JSON.parse(readFileSync(file(), 'utf8'))
  } catch (e) {
    log.warn('VR views file unreadable; starting empty', e)
  }
  return saved!
}

function persist(): void {
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    try {
      mkdirSync(dirname(file()), { recursive: true })
      writeFileSync(file() + '.tmp', JSON.stringify(all(), null, 2))
      renameSync(file() + '.tmp', file())
    } catch (e) {
      log.error('could not save VR views', e)
    }
  }, 500)
}

// ── Shader ──────────────────────────────────────────────────────────────────

function shaderSource(f: VrFormat): string {
  const eyeW = f.stereo === 'sbs' ? 'HOOKED.w 2 /' : 'HOOKED.w'
  const eyeH = f.stereo === 'tb' ? 'HOOKED.h 2 /' : 'HOOKED.h'
  const lens = ((f.lensFov * Math.PI) / 180).toFixed(6)
  const toUv: Record<VrProjection, string> = {
    '180': `
    float lon = atan(d.x, d.z);
    float lat = asin(clamp(d.y, -1.0, 1.0));
    if (abs(lon) > 1.5708) return vec4(0.0, 0.0, 0.0, 1.0);
    vec2 uv = vec2(lon / 3.14159265 + 0.5, 0.5 - lat / 3.14159265);`,
    '360': `
    float lon = atan(d.x, d.z);
    float lat = asin(clamp(d.y, -1.0, 1.0));
    vec2 uv = vec2(lon / 6.2831853 + 0.5, 0.5 - lat / 3.14159265);`,
    fisheye: `
    float theta = acos(clamp(d.z, -1.0, 1.0));
    if (theta > ${lens} / 2.0) return vec4(0.0, 0.0, 0.0, 1.0);
    float r = theta / ${lens};
    float phi = atan(d.y, d.x);
    vec2 uv = vec2(0.5 + r * cos(phi), 0.5 - r * sin(phi));`
  }
  const eye = f.stereo === 'sbs' ? 'uv.x *= 0.5;' : f.stereo === 'tb' ? 'uv.y *= 0.5;' : ''
  const param = (name: string, value: number): string =>
    `//!PARAM ${name}\n//!TYPE float\n${value}\n`
  return `// Galaxis Funscriptor: VR (${f.projection}, ${f.stereo}) flattened to a camera view. Generated.
${param('yaw', 0)}
${param('pitch', 0)}
${param('hfov', 1.75)}
${param('aspect', 1.778)}
//!HOOK MAINPRESUB
//!BIND HOOKED
//!WIDTH ${eyeW}
//!HEIGHT ${eyeH}
//!DESC Galaxy VR view

vec4 hook() {
    vec2 p = HOOKED_pos * 2.0 - 1.0;
    float th = tan(hfov * 0.5);
    vec3 d = normalize(vec3(p.x * th, -p.y * th / aspect, 1.0));
    float cp = cos(pitch), sp = sin(pitch);
    d = vec3(d.x, d.y * cp + d.z * sp, -d.y * sp + d.z * cp);
    float cy = cos(yaw), sy = sin(yaw);
    d = vec3(d.x * cy + d.z * sy, d.y, -d.x * sy + d.z * cy);
    ${toUv[f.projection]}
    ${eye}
    return HOOKED_tex(uv);
}
`
}

function shaderFile(f: VrFormat): string {
  const dir = join(app.getPath('userData'), 'vr-shaders')
  const name = `vr-${f.projection}-${f.stereo}-${Math.round(f.lensFov)}.glsl`
  const path = join(dir, name)
  const src = shaderSource(f)
  // Rewrite when missing or out of date (a new app version may change the shader).
  if (!existsSync(path) || readFileSync(path, 'utf8') !== src) {
    mkdirSync(dir, { recursive: true })
    writeFileSync(path, src)
  }
  return path
}

// ── Per-window controller ───────────────────────────────────────────────────

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v))

/** Keeps the view inside what the layout has to show (no staring at black past the edge of a 180). */
export function limitView(v: VrView, projection: VrProjection): VrView {
  const fov = clamp(Number.isFinite(v.fov) ? v.fov : DEFAULT_VIEW.fov, FOV_MIN, FOV_MAX)
  const yaw = Number.isFinite(v.yaw) ? v.yaw : 0
  const pitch = clamp(Number.isFinite(v.pitch) ? v.pitch : 0, -85, 85)
  if (projection === '360') return { yaw: ((((yaw + 180) % 360) + 360) % 360) - 180, pitch, fov }
  const half = projection === 'fisheye' ? 100 : 90
  return { yaw: clamp(yaw, -half, half), pitch: clamp(pitch, -half + 5, half - 5), fov }
}

export class VrController {
  private path: string | null = null
  private dims = { w: 0, h: 0 }
  private state: VrState = { path: null, active: false, format: null, detected: null, overridden: false, view: DEFAULT_VIEW }
  private aspect = 16 / 9
  private shader: string | null = null

  constructor(
    private player: VideoPlayerHandle,
    private emit: (s: VrState) => void
  ) {}

  /** A new file: wait for its size before deciding. */
  load(path: string): void {
    this.path = path
    this.dims = { w: 0, h: 0 }
    this.decide()
  }

  /** Called with every player update; acts once the size of a new file is known. */
  size(w: number, h: number): void {
    if (!this.path || (w === this.dims.w && h === this.dims.h) || !w || !h) return
    this.dims = { w, h }
    this.decide()
  }

  /** The video area's shape changed (resize, fullscreen, panel opened). */
  setAspect(width: number, height: number): void {
    if (width <= 0 || height <= 0) return
    const a = width / height
    if (Math.abs(a - this.aspect) < 0.002) return
    this.aspect = a
    if (this.state.active) this.applyView()
  }

  private decide(): void {
    const path = this.path
    if (!path) return
    // Before the size is known only the name counts; the size can add a guess afterwards.
    const detected = (loadEngine().vrFormat(basename(path), this.dims.w, this.dims.h) ?? null) as VrFormat | null
    const s = all()[path]
    const overridden = s?.format !== undefined
    const format = overridden ? (s!.format ?? null) : detected
    const view = limitView(s?.view ?? startView(), format?.projection ?? '180')
    this.state = { path, active: !!format, format, detected, overridden, view }
    this.applyFormat()
    this.emit(this.state)
  }

  private applyFormat(): void {
    const f = this.state.format
    const shader = f ? shaderFile(f) : null
    if (shader !== this.shader) {
      this.shader = shader
      this.player.setProperty('glsl-shaders', shader ?? '')
      this.player.setProperty('keepaspect', shader ? 'no' : 'yes')
      if (f) log.info(`VR view: ${f.projection} ${f.stereo}${f.projection === 'fisheye' ? ` ${f.lensFov}°` : ''}`)
    }
    if (f) this.applyView()
  }

  private applyView(): void {
    const v = this.state.view
    const rad = (d: number): string => ((d * Math.PI) / 180).toFixed(5)
    this.player.setProperty(
      'glsl-shader-opts',
      `yaw=${rad(v.yaw)},pitch=${rad(v.pitch)},hfov=${rad(v.fov)},aspect=${this.aspect.toFixed(4)}`
    )
  }

  current(): VrState {
    return this.state
  }

  /** Look around / zoom. Saved for this video. */
  setView(v: Partial<VrView>): void {
    if (!this.state.active || !this.path) return
    const view = limitView({ ...this.state.view, ...v }, this.state.format!.projection)
    this.state = { ...this.state, view }
    this.applyView()
    all()[this.path] = { ...all()[this.path], view }
    persist()
    this.emit(this.state)
  }

  /** Shape of the video area. */
  get shape(): number {
    return this.aspect
  }

  resetView(): void {
    this.setView(startView())
  }

  /** The user's choice of layout (null = show as normal 2D); `undefined` goes back to the guess. */
  setFormat(format: VrFormat | null | undefined): void {
    if (!this.path) return
    const entry = { ...all()[this.path] }
    if (format === undefined) delete entry.format
    else entry.format = format
    all()[this.path] = entry
    persist()
    this.decide()
  }
}

