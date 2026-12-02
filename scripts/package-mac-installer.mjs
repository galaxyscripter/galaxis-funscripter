// Makes an installer (.pkg) in dist/ from the app that scripts/package-mac.mjs has put there. Nothing is downloaded or installed.
// The pages are in installer/, for every system.
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { personal } from './personal.mjs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const { productName: NAME, version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
const ID = 'app.galaxis.funscripter'
const app = join(root, 'dist', `${NAME}.app`)
if (!existsSync(app)) throw new Error('run "npm run package" first')
// No extended attributes: they would become files of their own.
const env = { ...process.env, COPYFILE_DISABLE: '1' }
const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8', env, stdio: ['ignore', 'pipe', 'inherit'] })
const plain = (t) => t.replace(/&/g, '&amp;').replace(/</g, '&lt;')

const dir = mkdtempSync(join(tmpdir(), 'pkg-'))
try {
  const res = join(dir, 'res')
  const payload = join(dir, 'payload')
  mkdirSync(res)
  mkdirSync(payload)
  run('ditto', '--norsrc', '--noextattr', '--noacl', '--noqtn', app, join(payload, `${NAME}.app`))
  // Without this it would be installed over any other copy of the app, wherever that is.
  const parts = join(dir, 'parts.plist')
  run('pkgbuild', '--analyze', '--root', payload, parts)
  // Analysing names the helpers inside as well; only the app's own settings matter.
  for (const key of ['BundleIsRelocatable', 'BundleIsVersionChecked']) run('plutil', '-replace', `0.${key}`, '-bool', 'NO', parts)
  run('pkgbuild', '--root', payload, '--component-plist', parts, '--identifier', ID, '--version', version.split('-')[0], '--install-location', '/Applications', '--ownership', 'recommended', '--min-os-version', '13.0', join(dir, 'app.pkg'))
  const look = '<style>:root{color-scheme:light dark}body{font:13px/18px -apple-system,sans-serif}h2{font-size:17px}li{margin:4px 0}</style>'
  const page = (f, o) => writeFileSync(join(res, f), '<meta charset="utf-8">' + look + Object.entries(o).reduce((t, [k, v]) => t.replaceAll(`{${k}}`, v), readFileSync(join(root, 'installer', f), 'utf8')))
  page('welcome.html', { STOPKEYS: '⌘⇧. or ⌘⇧Esc' })
  page('done.html', { WHERE: 'your Applications folder', DATA: `Library/Application Support/${NAME} in your home folder` })
  writeFileSync(join(res, 'licence.html'), `<meta charset="utf-8">${look}<pre style="white-space:pre-wrap;font:12px/17px -apple-system,sans-serif">${plain(readFileSync(join(root, 'LICENSE'), 'utf8').replace(/\n {3}/g, ' '))}</pre>`)
  writeFileSync(
    join(dir, 'dist.xml'),
    `<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>${NAME}</title>
  <welcome file="welcome.html" mime-type="text/html"/>
  <license file="licence.html" mime-type="text/html"/>
  <conclusion file="done.html" mime-type="text/html"/>
  <options customize="never" require-scripts="false" hostArchitectures="${process.arch === 'arm64' ? 'arm64' : 'x86_64'}"/>
  <domains enable_localSystem="true" enable_currentUserHome="true"/>
  <volume-check><allowed-os-versions><os-version min="13.0"/></allowed-os-versions></volume-check>
  <choices-outline><line choice="app"/></choices-outline>
  <choice id="app" title="${NAME}"><pkg-ref id="${ID}"/></choice>
  <pkg-ref id="${ID}" version="${version.split('-')[0]}">app.pkg</pkg-ref>
</installer-gui-script>
`
  )
  const out = join(root, 'dist', `Galaxis-Funscripter-${version}-mac-${process.arch}.pkg`)
  rmSync(out, { force: true })
  const named = join(dir, 'named.pkg')
  run('productbuild', '--distribution', join(dir, 'dist.xml'), '--resources', res, '--package-path', dir, named)
  // Its table of contents says who owned the files: packed again without that.
  const flat = join(dir, 'flat')
  run('pkgutil', '--expand', named, flat)
  // And its file list without the "._" files that a mark of macOS's (com.apple.provenance) turns into.
  const part = join(flat, 'app.pkg')
  const list = run('lsbom', join(part, 'Bom')).split('\n').filter((l) => l && !/\/\._/.test(l.split('\t')[0]))
  writeFileSync(join(dir, 'list'), list.join('\n') + '\n')
  run('mkbom', '-i', join(dir, 'list'), join(part, 'Bom'))
  execFileSync('bsdtar', ['--format', 'odc', '--uid', '0', '--gid', '0', '--uname', '', '--gname', '', '--no-xattrs', '--no-mac-metadata', '--no-acls', '-czf', join(part, 'Payload'), '.'], { cwd: payload, env })
  const info = join(part, 'PackageInfo')
  writeFileSync(info, readFileSync(info, 'utf8').replace(/numberOfFiles="\d+"/, `numberOfFiles="${list.length}"`))
  const hide = ['user', 'group', 'uid', 'gid', 'mode', 'ctime', 'mtime', 'atime', 'inode', 'deviceno'].map((k) => `--prop-exclude=${k}`)
  execFileSync('xar', ['--compression', 'none', ...hide, '-cf', out, ...readdirSync(flat)], { cwd: flat, env })
  // Nobody's name in it.
  const open = join(dir, 'open')
  run('pkgutil', '--expand-full', out, open)
  const names = personal()
  const toc = run('xar', '--dump-toc=-', '-f', out)
  if (names.some((n) => toc.includes(n))) throw new Error('a name of yours or of this computer is in the table of contents')
  if (run('lsbom', join(open, 'app.pkg/Bom')).includes('/._')) throw new Error('extended attributes have become files')
  for (const n of names) {
    try {
      console.error(execFileSync('grep', ['-rlaiF', n, open], { encoding: 'utf8' }))
      rmSync(out)
      throw new Error('a name of yours or of this computer is inside')
    } catch (e) {
      if (e.status !== 1) throw e
    }
  }
  console.log(out)
} finally {
  rmSync(dir, { recursive: true, force: true })
}
