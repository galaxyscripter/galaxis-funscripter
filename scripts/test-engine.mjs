// Runs the Rust engine tests, finding Rust the same way build-engine.mjs does.
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'

const extra = [join(homedir(), '.cargo', 'bin'), '/opt/homebrew/opt/rustup/bin', '/usr/local/opt/rustup/bin'].filter((d) =>
  existsSync(d)
)
const env = { ...process.env, PATH: [...extra, process.env.PATH ?? ''].join(delimiter) }
const r = spawnSync('cargo', ['test'], {
  cwd: join(import.meta.dirname, '..', 'engine'),
  env,
  stdio: 'inherit',
  shell: process.platform === 'win32'
})
process.exit(r.status ?? 1)
