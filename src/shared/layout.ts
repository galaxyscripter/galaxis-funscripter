/** Widths of the panels beside the player. Pure, so it can be tested. */
export const GAP = 12
/** How far a side page lies under the player. */
export const TUCK = 24
export const PLAYER_MIN = 400
export type PanelKind = 'library' | 'script' | 'studio'
export const PANEL_MIN: Record<PanelKind, number> = { library: 280, script: 430, studio: 360 }
export const PANEL_DEFAULT: Record<PanelKind, number> = { library: 480, script: 580, studio: 470 }

/** What fits: the player keeps its least width, the left panel gives way first, then the right. */
export function fit(total: number, left: { want: number; min: number } | null, right: { want: number; min: number } | null): { left: number; right: number } {
  const room = total - GAP * 2 - PLAYER_MIN + (left ? TUCK : 0) + (right ? TUCK : 0)
  let l = left ? Math.max(left.min, left.want) : 0
  let r = right ? Math.max(right.min, right.want) : 0
  const give = (v: number, min: number, over: number): number => v - Math.min(Math.max(0, over), v - min)
  if (left) l = give(l, left.min, l + r - room)
  if (right) r = give(r, right.min, l + r - room)
  return { left: Math.round(l), right: Math.round(r) }
}

/** How wide one panel may be dragged with the other as it is. */
export function widest(total: number, other: number): number {
  return total - GAP * 2 - PLAYER_MIN + TUCK - (other ? other - TUCK : 0)
}
