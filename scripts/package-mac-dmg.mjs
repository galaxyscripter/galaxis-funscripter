// Makes a disk image (.dmg) in dist/: the app, a link to Applications and the beta agreement, in a window of its own. Its layout is
// written by scripts/dsstore.py, not by Finder, whose files can name the user or the computer. No background picture: Finder only
// finds one by a bookmark, and bookmarks carry the computer's name. Nothing is downloaded or installed.
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { personal } from './personal.mjs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const { productName: NAME, version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
const app = join(root, 'dist', `${NAME}.app`)
if (!existsSync(app)) throw new Error('run "npm run package" first')
const env = { ...process.env, COPYFILE_DISABLE: '1' }
const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8', env, stdio: ['ignore', 'pipe', 'inherit'] })
const AGREEMENT = 'Beta agreement.txt'
// Where things lie in the window (points).
const SIZE = [640, 420]
const ITEMS = { [`${NAME}.app`]: [180, 205], Applications: [460, 205], [AGREEMENT]: [320, 330] }

const dir = mkdtempSync(join(tmpdir(), 'dmg-'))
const mount = join(dir, 'mnt')
let attached = false
try {
  const stage = join(dir, 'stage')
mkdirSync(stage)
  run('ditto', '--norsrc', '--noextattr', '--noacl', '--noqtn', app, join(stage, `${NAME}.app`))
  symlinkSync('/Applications', join(stage, 'Applications'))
  writeFileSync(join(stage, AGREEMENT), readFileSync(join(root, 'LICENSE'), 'utf8').replace(/\n {3}/g, ' '))
  cpSync(join(root, 'build/icon.icns'), join(stage, '.VolumeIcon.icns'))
  const rw = join(dir, 'rw.dmg')
  run('hdiutil', 'create', '-quiet', '-volname', NAME, '-fs', 'HFS+', '-format', 'UDRW', '-srcfolder', stage, '-ov', rw)
  run('hdiutil', 'attach', '-quiet', '-nobrowse', '-noverify', '-noautoopen', '-mountpoint', mount, rw)
  attached = true
  const o = {
    out: join(mount, '.DS_Store'),
    volume: NAME,
    size: SIZE,
    items: ITEMS
  }
  run('python3', '-I', join(root, 'scripts/dsstore.py'), JSON.stringify(o))
  // The disk shows the app's icon.
  run('SetFile', '-a', 'C', mount)
  run('SetFile', '-a', 'V', join(mount, '.VolumeIcon.icns'))
  run('hdiutil', 'detach', '-quiet', mount)
  attached = false
  // Nobody's name in it: the whole disk, uncompressed, searched.
  const image = readFileSync(rw)
  for (const n of personal()) if (image.includes(n) || image.includes(Buffer.from(n, 'utf16le')) || image.includes(Buffer.from(n, 'utf16le').swap16())) throw new Error('a name of yours or of this computer is in the disk image')
  const out = join(root, 'dist', `Galaxis-Funscripter-${version}-mac-${process.arch}.dmg`)
  rmSync(out, { force: true })
  run('hdiutil', 'convert', '-quiet', rw, '-format', 'ULFO', '-o', out)
  console.log(out)
} finally {
  if (attached) run('hdiutil', 'detach', '-quiet', '-force', mount)
  rmSync(dir, { recursive: true, force: true })
}
