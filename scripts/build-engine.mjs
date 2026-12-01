// Builds the Rust engine. Finds Rust even when it isn't on this Terminal's PATH
// (rustup's ~/.cargo/bin or Homebrew's rustup), and installs a toolchain if rustup has none.
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, readdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'

const exe = process.platform === 'win32' ? '.exe' : ''
const candidates = [
  join(homedir(), '.cargo', 'bin'),
  '/opt/homebrew/opt/rustup/bin',
  '/usr/local/opt/rustup/bin',
  join(homedir(), '.homebrew', 'opt', 'rustup', 'bin')
]
try {
  candidates.push(join(execFileSync('brew', ['--prefix', 'rustup'], { encoding: 'utf8' }).trim(), 'bin'))
} catch {
  // Homebrew not on PATH; the fixed locations above still apply.
}

const extra = candidates.filter((d) => existsSync(d))
const env = { ...process.env, PATH: [...extra, process.env.PATH ?? ''].join(delimiter) }
// The compiled engine must not carry the home folder's name of whoever builds it.
env.RUSTFLAGS = [env.RUSTFLAGS, `--remap-path-prefix=${homedir()}=~`].filter(Boolean).join(' ')
const run = (cmd, args, opts = {}) => spawnSync(cmd, args, { env, stdio: 'inherit', shell: process.platform === 'win32', ...opts })
const works = (cmd) => spawnSync(cmd, ['--version'], { env, stdio: 'ignore', shell: process.platform === 'win32' }).status === 0

if (!works('cargo' + exe)) {
  if (works('rustup' + exe)) {
    console.log('Rust is installed but has no toolchain yet — installing stable (one time)…')
    if (run('rustup', ['default', 'stable']).status !== 0) process.exit(1)
  }
  if (!works('cargo' + exe)) {
    console.error('\nCan\'t find Rust (cargo). Run the setup first:\n\n  bash scripts/setup-mac.sh\n')
    console.error('Looked in your PATH and: ' + candidates.join(', '))
    process.exit(1)
  }
}

const cwd = join(import.meta.dirname, '..', 'engine', 'node')
for (const [cmd, args] of [
  ['npm', ['install', '--no-audit', '--no-fund', '--silent']],
  ['npm', ['run', 'build']]
]) {
  const r = run(cmd, args, { cwd })
  if (r.status !== 0) process.exit(r.status ?? 1)
}

// On a Mac the file also carries the folder it was made in as its name, and with it whose computer that is.
if (process.platform === 'darwin') {
  for (const f of readdirSync(cwd).filter((f) => f.endsWith('.node'))) {
    execFileSync('install_name_tool', ['-id', `@rpath/${f}`, join(cwd, f)], { stdio: 'ignore' })
    execFileSync('codesign', ['--force', '--sign', '-', join(cwd, f)], { stdio: 'ignore' })
  }
}
