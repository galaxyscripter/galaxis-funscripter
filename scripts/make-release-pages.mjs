// Writes the pages of the public releases repository (no source) to dist/release-pages.
import { cpSync, mkdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const to = join(root, 'dist/release-pages')
rmSync(to, { recursive: true, force: true })
mkdirSync(to, { recursive: true })
for (const f of ['docs/screens', 'docs/hero.png', 'docs/studio-workflow.png', 'README.md', 'LICENSE', 'THIRD_PARTY.md', 'CHANGELOG.md', 'build/icon.png', 'installer/release-notes.md', '.github/ISSUE_TEMPLATE/bug.md']) cpSync(join(root, f), join(to, f), { recursive: true })
console.log(to)
