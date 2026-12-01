import { existsSync, mkdtempSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { besideFile, readBeside, writeBeside } from './beside'

it('tracking beside a video comes back, for that video only', () => {
  const dir = mkdtempSync(join(tmpdir(), 'beside-'))
  const video = join(dir, 'A video.mp4')
  expect(readBeside(video, 10)).toBeNull()
  const kept = { version: 1 as const, size: 10, tracks: '{"sections":[]}', axes: null }
  writeBeside(video, kept)
  expect(readdirSync(dir)).toEqual(['.galaxy'])
  expect(readBeside(video, 10)).toEqual(kept)
  // Another file of the same name, or a broken one.
  expect(readBeside(video, 11)).toBeNull()
  writeFileSync(besideFile(video), 'nonsense')
  expect(readBeside(video, 10)).toBeNull()
  expect(existsSync(`${besideFile(video)}.tmp`)).toBe(false)
})
