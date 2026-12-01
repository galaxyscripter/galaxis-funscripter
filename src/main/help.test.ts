import { readdirSync, readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { BY_LABEL, HELP } from '../shared/help'

it('every ⓘ in the interface has a text', () => {
  const dir = new URL('../renderer/src/', import.meta.url)
  const used = readdirSync(dir)
    .filter((f) => f.endsWith('.tsx'))
    .flatMap((f) => [...readFileSync(new URL(f, dir), 'utf8').matchAll(/<Info id="(\w+)"|help="(\w+)"/g)].map((m) => m[1] ?? m[2]))
  for (const id of [...used, ...Object.values(BY_LABEL)]) expect(HELP[id], id).toBeTruthy()
})
