/** Colours that are worked out: sections, their views, and text on them. Pure. See DESIGN.md. */

type Rgb = [number, number, number]
const rgb = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb
const hex = (v: Rgb): string => `#${v.map((x) => Math.round(Math.min(255, Math.max(0, x))).toString(16).padStart(2, '0')).join('')}`

/** How light a colour looks, 0–1. */
export const light = (h: string): number => {
  const [r, g, b] = rgb(h).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

export const contrast = (a: string, b: string): number => {
  const [x, y] = [light(a), light(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

/** White where it reads well, else near black. */
export const textOn = (h: string): string => (contrast('#ffffff', h) >= 4.5 ? '#ffffff' : '#120a10')

/** A view: its section's hue with little colour, a step lighter (dark) or deeper (light) per letter. */
export function viewTint(section: string, camera: number, lightMode: boolean): string {
  const [r, g, b] = rgb(section).map((v) => v / 255)
  const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)]
  const d = max - min
  const h = !d ? 0 : (max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4) / 6
  // Letters past G go round again, or they'd all be white.
  const k = camera % 7
  const l = lightMode ? 0.82 - 0.07 * k : 0.27 + 0.075 * k
  const s = !d ? 0 : lightMode ? 0.34 : 0.26
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s
  const p = 2 * l - q
  const part = (t: number): number => {
    const u = ((t % 1) + 1) % 1
    return (u < 1 / 6 ? p + (q - p) * 6 * u : u < 1 / 2 ? q : u < 2 / 3 ? p + (q - p) * (2 / 3 - u) * 6 : p) * 255
  }
  return hex([part(h + 1 / 3), part(h), part(h - 1 / 3)])
}

/** A heatmap's bar: height, how much of the axis's colour, and how much of white (dark) or near black (light). */
export function heatBar(v: number): { height: number; alpha: number; peak: number } {
  const x = Math.min(1, Math.max(0, v))
  return { height: 0.04 + 0.96 * x ** 1.7, alpha: 0.16 + 0.84 * Math.min(1, x * 1.5), peak: Math.max(0, (x - 0.62) / 0.38) * 0.62 }
}

/** How fast points (ms, value, …) move in each of `bins` equal slices of the video, 0–1. As the engine's own heatmap. */
export function heatOf(points: number[], ms: number, bins: number): number[] {
  const out = new Array<number>(bins).fill(0)
  if (!(ms > 0)) return out
  const width = ms / bins
  for (let i = 2; i < points.length; i += 2) {
    const [a, b, travel] = [points[i - 2], points[i], Math.abs(points[i + 1] - points[i - 1])]
    if (b <= a || !travel || b <= 0 || a >= ms) continue
    for (let k = Math.max(0, Math.floor(a / width)); k <= Math.min(bins - 1, Math.floor(b / width)); k++) out[k] += (travel * Math.max(0, Math.min(b, (k + 1) * width) - Math.max(a, k * width))) / (b - a)
  }
  return out.map((v) => Math.sqrt(Math.min(1, v / (width / 1000) / 400)))
}
