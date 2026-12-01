import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { contrast, heatBar, heatOf, textOn, viewTint } from '../shared/look'
import { SECTION_COLOURS, sceneColour, type Scene } from '../shared/scenes'

const read = (f: string): string => readFileSync(join(__dirname, '../..', f), 'utf8')
const scene = (action: string): Scene => ({ id: 1, action, from: 0, to: 1, at: 0, sections: [] })

describe('look', () => {
  it('text on every section and view can be read', () => {
    for (const c of Object.values(SECTION_COLOURS)) {
      expect(contrast(textOn(c), c), c).toBeGreaterThanOrEqual(4.5)
      for (const l of [true, false]) for (let k = 0; k < 26; k++) expect(contrast(textOn(viewTint(c, k, l)), viewTint(c, k, l))).toBeGreaterThanOrEqual(4.4)
    }
  })
  it('a view is as on the boards', () => {
    expect(viewTint('#c4008f', 0, false)).toBe('#57334d')
  })
  it('own names take a shade not in use', () => {
    const all = [scene('Blowjob'), scene('Mine'), scene('Yours')]
    const c = all.map((x) => sceneColour(x, all))
    expect(new Set(c).size).toBe(3)
    expect(sceneColour(scene(''))).toBe('')
  })
  it('a calm heat bar is almost nothing', () => {
    expect(heatBar(0).height).toBeLessThan(0.05)
    expect(heatBar(0.5).peak).toBe(0)
    expect(heatBar(1)).toEqual({ height: 1, alpha: 1, peak: expect.closeTo(0.62) })
  })
  it('fast stretches are hotter, and where nothing moves there is nothing', () => {
    const h = heatOf([0, 0, 500, 100, 1000, 0, 5000, 0, 5500, 50, 6000, 0], 10000, 10)
    expect(h[0]).toBeGreaterThan(h[5])
    expect([h[2], h[9]]).toEqual([0, 0])
    expect(heatOf([], 0, 3)).toEqual([0, 0, 0])
  })
  it('the app has the values of the boards', () => {
    const boards = read('design/galaxy.css')
    const app = read('src/renderer/src/design/tokens.css')
    for (const [from, to] of [['.g {', ':root {'], ['.g.light {', 'html.light {']]) {
      const cut = (t: string, s: string): string => t.slice(t.indexOf(s), t.indexOf('\n}', t.indexOf(s)))
      const values = [...cut(app, to).matchAll(/: ([^;]+);/g)].map((m) => m[1])
      for (const [, k, v] of cut(boards, from).matchAll(/--([\w-]+): ([^;]+);/g)) if (!['ease', 'fast', 'norm', 'slow', 'h', 'h-small', 'h-main'].includes(k)) expect(values, k).toContain(v)
    }
  })
  it('things move as on the boards', () => {
    const value = (css: string, k: string): string | undefined => css.match(new RegExp(`--${k}: (?:calc\\()?([^;*]+?)(?: \\* var\\(--k\\)\\))?;`))?.[1].trim()
    const [boards, app] = [read('design/motion.css'), read('src/renderer/src/design/motion.css')]
    for (const k of ['out', 'fast', 'menu', 'norm', 'slow', 'long', 'ease', 'glide', 'soft', 'leave']) expect(value(app, k), k).toBe(value(boards, k))
  })
})
