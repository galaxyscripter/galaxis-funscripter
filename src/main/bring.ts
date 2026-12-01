import { constants, cpSync, existsSync, readdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'

/** Made anew by itself, or only a lock of the program that runs; and old backups stay where they are. */
const LEAVE = /cache$|^Singleton|^blob_storage$|^DevToolsActivePort$|\.before-|^Crashpad$/i
/** Copied last: that it is there says everything else is. */
const LAST = 'settings.json'

/** Copies what the program kept under its old name to where it keeps it now, once. The old folder isn't changed. Returns
 *  whether anything was brought over. */
export function bring(from: string, to: string): boolean {
  if (!existsSync(join(from, LAST)) || existsSync(join(to, LAST))) return false
  const copy = (f: string): void => {
    rmSync(join(to, f), { recursive: true, force: true })
    cpSync(join(from, f), join(to, f), { recursive: true, preserveTimestamps: true, mode: constants.COPYFILE_FICLONE })
  }
  for (const f of readdirSync(from)) if (f !== LAST && !LEAVE.test(f)) copy(f)
  copy(LAST)
  return true
}
