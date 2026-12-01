// Makes "Galaxis Funscripter.app" and a zip of it in dist/, from the Electron that is already installed. Nothing is downloaded.
// The app is signed ad hoc only (no Apple account), so testers have to allow it once: see README.md.
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
const NAME = pkg.productName
const ID = 'app.galaxis.funscripter'
const dist = join(root, 'dist')
const app = join(dist, `${NAME}.app`)
const engine = readdirSync(join(root, 'engine/node')).filter((f) => f.endsWith(`darwin-${process.arch}.node`))
if (process.platform !== 'darwin') throw new Error('only on a Mac')
const media = join(root, 'engine/media')
if (!existsSync(join(media, 'libmpv.2.dylib'))) throw new Error('engine/media is missing: see scripts/build-media.sh')
if (!engine.length || !existsSync(join(root, 'out/main/index.js'))) throw new Error('run "npm run build" first')

const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: ['ignore', 'pipe', 'inherit'] })
const plist = (file, values) => {
  for (const [k, v] of Object.entries(values)) run('plutil', '-replace', k, '-string', v, file)
}

rmSync(app, { recursive: true, force: true })
mkdirSync(dist, { recursive: true })
run('ditto', join(root, 'node_modules/electron/dist/Electron.app'), app)

const contents = join(app, 'Contents')
const info = join(contents, 'Info.plist')
renameSync(join(contents, 'MacOS/Electron'), join(contents, 'MacOS', NAME))
plist(info, { CFBundleName: NAME, CFBundleDisplayName: NAME, CFBundleExecutable: NAME, CFBundleIdentifier: ID, CFBundleShortVersionString: pkg.version.split('-')[0], CFBundleVersion: pkg.version, LSApplicationCategoryType: 'public.app-category.video' })
// What Electron asks for but this app doesn't need.
for (const k of ['ElectronAsarIntegrity', 'NSAudioCaptureUsageDescription', 'NSBluetoothAlwaysUsageDescription', 'NSBluetoothPeripheralUsageDescription', 'NSCameraUsageDescription', 'NSMicrophoneUsageDescription']) {
  try {
    execFileSync('plutil', ['-remove', k, info], { stdio: 'ignore' })
  } catch {
    // It wasn't there.
  }
}
for (const kind of ['', ' (GPU)', ' (Plugin)', ' (Renderer)']) {
  const from = join(contents, `Frameworks/Electron Helper${kind}.app`)
  const to = join(contents, `Frameworks/${NAME} Helper${kind}.app`)
  renameSync(from, to)
  renameSync(join(to, `Contents/MacOS/Electron Helper${kind}`), join(to, `Contents/MacOS/${NAME} Helper${kind}`))
  plist(join(to, 'Contents/Info.plist'), { CFBundleName: `${NAME} Helper${kind}`, CFBundleExecutable: `${NAME} Helper${kind}`, CFBundleIdentifier: `${ID}.helper` })
}

const res = join(contents, 'Resources')
rmSync(join(res, 'default_app.asar'), { force: true })
const to = join(res, 'app')
mkdirSync(join(to, 'engine/node'), { recursive: true })
writeFileSync(join(to, 'package.json'), JSON.stringify({ name: pkg.name, productName: NAME, version: pkg.version, main: pkg.main }, null, 2))
cpSync(join(root, 'out'), join(to, 'out'), { recursive: true })
for (const f of ['index.js', 'package.json', ...engine]) cpSync(join(root, 'engine/node', f), join(to, 'engine/node', f))
for (const f of ['LICENSE', 'THIRD_PARTY.md']) if (existsSync(join(root, f))) cpSync(join(root, f), join(res, f))
mkdirSync(join(res, 'media'))
for (const f of readdirSync(media)) if (f !== 'licences') cpSync(join(media, f), join(res, 'media', f))
// Their licences go with what is contained.
const lic = join(res, 'Licences')
mkdirSync(lic)
const texts = (dir, name) => {
  if (!existsSync(dir)) return
  for (const f of readdirSync(dir)) if (/^(licen[cs]e|copying|notice|unlicense)/i.test(f)) cpSync(join(dir, f), join(lic, `${name} ${f}`), { recursive: true })
}
for (const f of readdirSync(join(media, 'licences'))) cpSync(join(media, 'licences', f), join(lic, f))
for (const f of ['LICENSE', 'LICENSES.chromium.html']) cpSync(join(root, 'node_modules/electron/dist', f), join(lic, `Electron ${f}`))
for (const n of [...Object.keys(pkg.dependencies ?? {}), 'react', 'react-dom', 'scheduler', 'zustand']) texts(join(root, 'node_modules', n), n.replace(/[/@]/g, '-'))
for (const n of existsSync(join(root, 'node_modules/@fontsource')) ? readdirSync(join(root, 'node_modules/@fontsource')) : []) texts(join(root, 'node_modules/@fontsource', n), n)
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--offline', '--manifest-path', join(root, 'engine/Cargo.toml')], { encoding: 'utf8', maxBuffer: 1 << 28, env: { ...process.env, PATH: `${process.env.HOME}/.cargo/bin:/opt/homebrew/opt/rustup/bin:${process.env.PATH}` } }))
for (const c of meta.packages) if (c.source) texts(join(c.manifest_path, '..'), c.name)
// Nothing personal in it: whoever packages it, their home folder's name mustn't be inside.
const home = Buffer.from(homedir())
for (const f of readdirSync(to, { recursive: true, withFileTypes: true })) {
  if (f.isFile() && readFileSync(join(f.parentPath, f.name)).includes(home)) throw new Error(`your home folder's name is in ${f.name}: build the engine again`)
}
const icon = join(root, 'build/icon.icns')
if (existsSync(icon)) cpSync(icon, join(res, 'electron.icns'))

run('codesign', '--force', '--deep', '--sign', '-', app)
run('codesign', '--verify', '--deep', '--strict', app)
const zip = join(dist, `Galaxis-Funscripter-${pkg.version}-mac-${process.arch}.zip`)
rmSync(zip, { force: true })
run('ditto', '-c', '-k', '--keepParent', app, zip)
console.log(app)
console.log(zip)
