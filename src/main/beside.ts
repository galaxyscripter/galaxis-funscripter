import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import { gunzipSync, gzipSync } from 'node:zlib'

/** Tracking kept in a file of its own in a hidden folder beside the video, so it moves along with it. */

/** What a file holds: the tracking and what was made of it, as they are in the app's own files. */
export interface Kept {
  version: 1
  /** Of the video, to tell whether it is still the same one. */
  size: number
  tracks: string
  axes: string | null
}

export const besideFile = (video: string): string => join(dirname(video), '.galaxy', `${basename(video)}.track.gz`)

export function writeBeside(video: string, kept: Kept): void {
  const file = besideFile(video)
  mkdirSync(dirname(file), { recursive: true })
  // Written, then renamed: never half a file.
  writeFileSync(`${file}.tmp`, gzipSync(JSON.stringify(kept)))
  renameSync(`${file}.tmp`, file)
}

/** What lies beside a video, if it belongs to it and can be read. */
export function readBeside(video: string, size: number): Kept | null {
  const file = besideFile(video)
  if (!existsSync(file)) return null
  try {
    const k = JSON.parse(gunzipSync(readFileSync(file)).toString('utf8')) as Kept
    if (k.version !== 1 || k.size !== size || typeof k.tracks !== 'string') return null
    JSON.parse(k.tracks)
    if (k.axes !== null) JSON.parse(k.axes)
    return k
  } catch {
    return null
  }
}
