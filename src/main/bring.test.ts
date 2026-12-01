import { mkdirSync, mkdtempSync, readFileSync, existsSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { bring } from './bring'

const make = (): [string, string] => {
  const d = mkdtempSync(join(tmpdir(), 'bring-'))
  const from = join(d, 'old')
  for (const f of ['tracks', 'Cache', 'tracks.before-x', 'Local Storage/leveldb']) mkdirSync(join(from, f), { recursive: true })
  for (const f of ['settings.json', 'library.sqlite', 'library.sqlite-wal', 'tracks/1.json', 'Cache/c', 'tracks.before-x/1.json', 'Local Storage/leveldb/LOG']) writeFileSync(join(from, f), f)
  return [from, join(d, 'new')]
}
const read = (...p: string[]): string => readFileSync(join(...p), 'utf8')

describe('what was kept under the old name', () => {
  it('is copied once, and stays where it was', () => {
    const [from, to] = make()
    mkdirSync(join(to, 'Local Storage/leveldb'), { recursive: true })
    writeFileSync(join(to, 'Local Storage/leveldb/LOG'), 'empty, from the start')
    expect(bring(from, to)).toBe(true)
    for (const f of ['settings.json', 'library.sqlite', 'library.sqlite-wal', 'tracks/1.json', 'Local Storage/leveldb/LOG']) {
      expect(read(to, f)).toBe(f)
      expect(read(from, f)).toBe(f)
    }
    expect(existsSync(join(to, 'Cache')) || existsSync(join(to, 'tracks.before-x'))).toBe(false)
    writeFileSync(join(to, 'tracks/1.json'), 'worked on since')
    expect(bring(from, to)).toBe(false)
    expect(read(to, 'tracks/1.json')).toBe('worked on since')
  })
  it('is copied again if that was interrupted', () => {
    const [from, to] = make()
    mkdirSync(join(to, 'tracks'), { recursive: true })
    writeFileSync(join(to, 'tracks/1.json'), 'half')
    expect(bring(from, to)).toBe(true)
    expect(read(to, 'tracks/1.json')).toBe('tracks/1.json')
  })
  it('nothing happens where there was nothing', () => {
    const [, to] = make()
    expect(bring(join(to, 'none'), to)).toBe(false)
  })
})
