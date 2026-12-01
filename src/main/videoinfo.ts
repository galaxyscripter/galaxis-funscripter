import { app, ipcMain } from 'electron'
import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { TrackAxis, VideoInfo } from '../shared/api'
import { scriptStats } from '../shared/stats'
import { device } from './device'
import { library } from './library'
import { log } from './log'

/** userData/plays.json: how often each video was opened, by file size (survives renames). */
const file = (): string => join(app.getPath('userData'), 'plays.json')
let plays: Record<string, { n: number; first: number; last: number }> | null = null

function all(): NonNullable<typeof plays> {
  if (!plays) {
    plays = {}
    try {
      if (existsSync(file())) plays = JSON.parse(readFileSync(file(), 'utf8')) as NonNullable<typeof plays>
    } catch (e) {
      log.warn('play counts unreadable', e)
    }
  }
  return plays
}

const key = (path: string): string => {
  try {
    return String(statSync(path).size)
  } catch {
    return path
  }
}

/** A video was opened. Reopening the same one within ten minutes isn't another play. */
export function notePlay(path: string): void {
  const p = all()
  const k = key(path)
  const now = Date.now()
  const old = p[k]
  if (old && now - old.last < 600_000) return
  p[k] = { n: (old?.n ?? 0) + 1, first: old?.first ?? now, last: now }
  try {
    mkdirSync(app.getPath('userData'), { recursive: true })
    writeFileSync(file() + '.tmp', JSON.stringify(p))
    renameSync(file() + '.tmp', file())
  } catch (e) {
    log.warn('could not save play counts', e)
  }
}

/** Disks on Mac and Windows don't tell capitals apart. */
const norm = (p: string): string => p.normalize('NFC').toLowerCase()

function probe(path: string): Promise<{ fps: number; video: string; audio: string; width: number; height: number }> {
  const tool = ['/opt/homebrew/bin/ffprobe', '/usr/local/bin/ffprobe'].find(existsSync) ?? 'ffprobe'
  return new Promise((done) => {
    execFile(tool, ['-v', 'error', '-show_entries', 'stream=codec_type,codec_name,width,height,avg_frame_rate,channels', '-of', 'json', path], { timeout: 8000 }, (e, out) => {
      const none = { fps: 0, video: '', audio: '', width: 0, height: 0 }
      if (e) return done(none)
      try {
        type S = { codec_type: string; codec_name?: string; width?: number; height?: number; avg_frame_rate?: string; channels?: number }
        const s = (JSON.parse(out) as { streams: S[] }).streams
        const v = s.find((x) => x.codec_type === 'video')
        const a = s.find((x) => x.codec_type === 'audio')
        const [n, d] = (v?.avg_frame_rate ?? '0/1').split('/').map(Number)
        done({
          fps: d ? n / d : 0,
          video: (v?.codec_name ?? '').toUpperCase(),
          audio: a ? `${(a.codec_name ?? '').toUpperCase()}${a.channels ? (a.channels === 2 ? ' stereo' : ` ${a.channels} ch`) : ''}` : '',
          width: v?.width ?? 0,
          height: v?.height ?? 0
        })
      } catch {
        done(none)
      }
    })
  })
}

export async function videoInfo(path: string, durationMs: number): Promise<VideoInfo> {
  const d = device()
  const lib = library()?.list().find((v) => v.path === path || norm(v.path) === norm(path))
  const p = await probe(path)
  let size = 0
  try {
    size = statSync(path).size
  } catch {
    // gone
  }
  const cap = d ? d.tuning.state().device.axes.stroke.speedCap : 500
  const main = d?.pointsOf('stroke') ?? []
  return {
    path,
    size,
    fps: p.fps,
    width: p.width || lib?.width || 0,
    height: p.height || lib?.height || 0,
    video: p.video,
    audio: p.audio,
    added: lib?.added ?? 0,
    thumb: lib?.thumb ?? null,
    plays: all()[key(path)]?.n ?? 0,
    lastPlayed: all()[key(path)]?.last ?? 0,
    stats: scriptStats(main, durationMs, cap),
    points: Object.fromEntries((['stroke', 'surge', 'sway', 'twist', 'roll', 'pitch', 'vibe', 'suction'] as const).map((a) => [a, (d?.pointsOf(a as TrackAxis)?.length ?? 0) >> 1]))
  }
}

export function registerVideoInfo(): void {
  ipcMain.handle('video:info', (_e, path: string, ms: number) => videoInfo(path, Number(ms) || 0))
}
