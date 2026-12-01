import { describe, expect, it } from 'vitest'
import { clash, DEFAULT_KEYS, keyId, pretty, reserved } from './shortcuts'

const k = (key: string, code = '', mods: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) =>
  keyId({ key, code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods })

describe('shortcuts', () => {
  it('names keys the same however they are typed', () => {
    expect(k(' ', 'Space')).toBe('Space')
    expect(k('A', 'KeyA')).toBe('a')
    expect(k('!', 'Digit1', { shiftKey: true })).toBe('Shift+1')
    expect(k('ArrowLeft', 'ArrowLeft', { shiftKey: true })).toBe('Shift+ArrowLeft')
    expect(k('g', 'KeyG', { metaKey: true })).toBe('Mod+g')
    expect(k('Shift')).toBe('')
  })
  it('has no clashing defaults', () => {
    const v = Object.values(DEFAULT_KEYS)
    expect(new Set(v).size).toBe(v.length)
  })
  it('flags a key already in use, and reserved keys', () => {
    expect(clash('m', 'edge', {})).toBe('mute')
    expect(clash('m', 'mute', {})).toBeNull()
    expect(clash('m', 'edge', { mute: 'n' })).toBeNull()
    expect(reserved('3')).toBeTruthy()
    expect(reserved('Mod+o')).toBeTruthy()
    expect(reserved('k')).toBeNull()
  })
  it('shows Mac symbols', () => {
    expect(pretty('Backspace', true)).toBe('⌫')
    expect(pretty('Mod+g', true)).toBe('⌘G')
    expect(pretty('ArrowUp', true)).toBe('↑')
  })
})
