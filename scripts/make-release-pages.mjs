// Writes the pages of the old releases repository (galaxis-funscripter-beta) to dist/release-pages: a note that the project,
// its source and its downloads are now in the open source repository.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const to = join(root, 'dist/release-pages')
const home = 'https://github.com/galaxyscripter/galaxis-funscripter'
rmSync(to, { recursive: true, force: true })
mkdirSync(to, { recursive: true })
writeFileSync(
  join(to, 'README.md'),
  `# Galaxis Funscripter has moved\n\nIt is now free and open source (GNU GPL v3). The source, downloads and issues are at\n**[${home.replace('https://', '')}](${home})**.\n\nThe beta release below stays here for now; new versions come out there.\n`
)
console.log(to)
