/** Numbers about a script, for the video's page. Pure. `points`: at, pos, at, pos, … */
export interface ScriptStats {
  strokes: number
  /** Strokes a minute, where it moves. */
  pace: number
  /** Average stroke length, %. */
  length: number
  /** %/s. */
  speed: number
  top: number
  /** Share of moves faster than `cap`. */
  over: number
  /** Share of the video with motion. */
  motion: number
}

export function scriptStats(points: number[], durationMs: number, cap: number): ScriptStats | null {
  // Turning points: smaller wiggles belong to the stroke they are in.
  const turns: [number, number][] = []
  let dir = 0
  const n = points.length >> 1
  for (let i = 0; i < n; i++) {
    const p: [number, number] = [points[i * 2], points[i * 2 + 1]]
    const l = turns[turns.length - 1]
    if (!l) {
      turns.push(p)
      continue
    }
    const d = p[1] - l[1]
    if (dir !== 0 && Math.sign(d) === dir) turns[turns.length - 1] = p
    else if (Math.abs(d) >= 6) {
      turns.push(p)
      dir = Math.sign(d)
    }
  }
  if (turns.length < 3) return null
  let [len, time, moving, over, k] = [0, 0, 0, 0, 0]
  const speeds: number[] = []
  for (let i = 1; i < turns.length; i++) {
    const dt = turns[i][0] - turns[i - 1][0]
    const d = Math.abs(turns[i][1] - turns[i - 1][1])
    if (dt <= 0) continue
    const v = (d / dt) * 1000
    // A long slow move is a pause.
    if (dt > 4000) continue
    moving += dt
    len += d
    time += dt
    speeds.push(v)
    if (v > cap) over++
    k++
  }
  if (!k) return null
  speeds.sort((a, b) => a - b)
  return {
    strokes: Math.round(k / 2),
    pace: (k / 2 / moving) * 60_000,
    length: len / k,
    speed: (len / time) * 1000,
    top: speeds[Math.min(speeds.length - 1, Math.floor(speeds.length * 0.995))],
    over: over / k,
    motion: durationMs > 0 ? Math.min(1, moving / durationMs) : 0
  }
}
