/** "460ms" and ".46s" are the same time. */
export function milliseconds(css: string): number {
  const n = parseFloat(css) || 0
  return /\ds\s*$|\.s\s*$/.test(css) ? n * 1000 : n
}
