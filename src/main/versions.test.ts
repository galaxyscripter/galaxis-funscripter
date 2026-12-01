import { describe, expect, it } from 'vitest'
import * as v from './versions'

const same = <T>(x: T): T => x

describe('script versions', () => {
  it('starts with the original, and changing that makes a version', () => {
    const a = v.noVersions()
    expect(v.current(a)).toBeNull()
    const b = v.edit(a, (x) => ({ ...x, fixes: { offsetMs: 5 } }))
    expect([b.active, b.list[0]?.name, b.list[0]?.fixes.offsetMs]).toEqual([1, 'My fixes', 5])
    expect(a.list[0]).toBeNull()
    const c = v.edit(b, (x) => ({ ...x, fixes: { offsetMs: 9 } }))
    expect([c.active, c.list[0]?.fixes.offsetMs, c.list.filter(Boolean).length]).toEqual([1, 9, 1])
  })
  it('duplicates, renames, switches and deletes', () => {
    let a = v.edit(v.noVersions(), (x) => ({ ...x, fixes: { offsetMs: 5 } }))
    a = v.add(a, 'Softer')!
    a = v.edit(a, (x) => ({ ...x, fixes: { offsetMs: 7 } }))
    expect([a.active, a.list[0]!.fixes.offsetMs, a.list[1]!.fixes.offsetMs]).toEqual([2, 5, 7])
    expect(v.rename(a, 2, '  Edge ').list[1]!.name).toBe('Edge')
    expect(v.select(a, 0).active).toBe(0)
    expect(v.select(a, 7).active).toBe(2)
    const d = v.remove(a, 2)
    expect([d.active, d.list[1]]).toEqual([0, null])
    expect(v.remove(a, 1).active).toBe(2)
  })
  it('has nine slots besides the original', () => {
    let a: v.Versions | null = v.noVersions()
    for (let i = 0; i < 9; i++) a = v.add(a!)
    expect(a!.list.every(Boolean)).toBe(true)
    expect(v.add(a!)).toBeNull()
  })
  it('survives a damaged file', () => {
    expect(v.cleanVersions({ active: 4, list: [{ name: '', fixes: {} }] as never }, same)).toEqual({ active: 0, list: [{ name: 'Version 1', fixes: {} }, ...Array(8).fill(null)] })
    expect(v.cleanVersions(undefined, same)).toEqual(v.noVersions())
  })
})
