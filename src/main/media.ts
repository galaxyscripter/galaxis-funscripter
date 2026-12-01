import { app } from 'electron'
import { existsSync } from 'node:fs'
import { join } from 'node:path'

/** The app's own mpv and ffmpeg (scripts/build-media.sh): in the packaged app always and nothing else; in development where they
 *  have been built, else what is installed. */
const EXE = process.platform === 'win32' ? '.exe' : ''
const LIBMPV = process.platform === 'win32' ? 'libmpv-2.dll' : 'libmpv.2.dylib'

/** Before the engine is loaded: it looks at these. */
export function useOwnMedia(): void {
  const dir = app.isPackaged ? join(process.resourcesPath, 'media') : join(app.getAppPath(), 'engine', 'media')
  if (app.isPackaged) process.env['GALAXY_MEDIA_ONLY'] = '1'
  else {
    delete process.env['GALAXY_MEDIA_ONLY']
    if (process.env['GALAXY_LIBMPV'] || !existsSync(join(dir, LIBMPV))) return
  }
  process.env['GALAXY_LIBMPV'] = join(dir, LIBMPV)
  process.env['GALAXY_FFMPEG_DIR'] = dir
}

export function ffprobe(): string {
  const own = process.env['GALAXY_FFMPEG_DIR']
  if (own) return join(own, 'ffprobe' + EXE)
  return ['/opt/homebrew/bin/ffprobe', '/usr/local/bin/ffprobe'].find(existsSync) ?? 'ffprobe' + EXE
}
