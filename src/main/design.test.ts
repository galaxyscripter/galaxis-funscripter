import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

/** Keeps the styles on the scales of DESIGN.md. When this fails, use a token instead of a new value. */
const css = readFileSync(join(__dirname, '../renderer/src/styles.css'), 'utf8')
const body = css.slice(css.indexOf('\n}', css.indexOf(':root {')) + 2)
const values = (property: string): string[] => [...body.matchAll(new RegExp(`(?<=[\\s{;])${property}: ([^;]+);`, 'g'))].map((m) => m[1])

describe('design language', () => {
  const rules = [...body.replace(/\/\*[^]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => [m[1].trim(), m[2]])
  it('corners come from the scale', () => {
    const ok = /^(0|50%|inherit|calc\(.*\)|var\(--radius-(control|card|panel|pill)\))$/
    expect(values('border-radius').flatMap((v) => v.split(/ (?![^(]*\))/)).filter((v) => !ok.test(v))).toEqual([])
  })
  it('text sizes come from the scale', () => {
    expect(values('font-size').filter((v) => !/^(var\(--text-(graph|small|body|title|big|display)\)|inherit|0\.85em)$/.test(v))).toEqual([])
  })
  it('only titles are bold: everything else is Avenir Next Regular', () => {
    expect(rules.filter(([, d]) => /font-weight: (?!400|inherit)/.test(d) && !d.includes('--font-heading')).map(([s]) => s)).toEqual([])
  })
  it('text is full, quiet or switched off', () => {
    expect(rules.flatMap(([s, d]) => [...d.matchAll(/(?:^|\s)color: rgb\(var\(--ink\) \/ ([\d.]+)\)/g)].map((m) => [s, m[1]])).filter(([, v]) => !['1', '0.65', '0.35'].includes(v))).toEqual([])
  })
  it('controls are 24, 32 or 40 high', () => {
    const controls = rules.filter(([s]) => /button|\.select|\.field|\.chip|\.segmented/.test(s) && !/mode-switch|shortcut|titlebar|studio-bar|mini-bar/.test(s))
    const all = controls.flatMap(([s, d]) => [...d.matchAll(/(?:^|\s)height: (\d+)px/g)].map((m) => ({ s, h: Number(m[1]) })))
    expect(all.filter(({ h }) => h >= 24 && h <= 48 && ![24, 32, 40].includes(h))).toEqual([])
  })
  it('gaps and padding come from the scale', () => {
    // 1 is a hairline; 6 is between a label and its ⓘ, or an icon and its text; 24 is what lies under the player's edge; more than 40 is room for something.
    const off = rules.flatMap(([s, d]) => [...d.matchAll(/(?:^|[\s;])(?:(?:row-|column-)?gap|padding(?:-[a-z]+)?): ([^;]+);/g)].flatMap((m) => [...m[1].matchAll(/(?<![\w.-])(\d+)px/g)].map((n) => ({ s, n: Number(n[1]) }))))
    expect(off.filter(({ s, n }) => n > 1 && n !== 6 && n < 40 && !s.includes('.side'))).toEqual([])
  })
  it('colours are tokens; the few written out don’t become more', () => {
    const raw = [...body.matchAll(/#[0-9a-f]{3,8}\b/gi)].map((m) => m[0].toLowerCase()).filter((c) => c !== '#fff' && c !== '#000')
    expect(raw.length).toBeLessThanOrEqual(15)
  })
})
