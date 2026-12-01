/** The logo (build/mark.svg): strokes of a script that make a galaxy seen from the side. */
const STROKES = [
  'M8.10 60.00L15.90 48.00V66.00L8.10 78.00Z',
  'M27.10 38.50L34.90 26.50V74.50L27.10 86.50Z',
  'M46.10 19.00L53.90 7.00V81.00L46.10 93.00Z',
  'M65.10 31.50L72.90 19.50V55.50L65.10 67.50Z',
  'M84.10 34.00L91.90 22.00V40.00L84.10 52.00Z'
]

export function Logo({ size }: { size: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 100 100" aria-hidden>
      {STROKES.map((d, i) => (
        <path key={i} d={d} className={i === 2 ? 'now' : undefined} />
      ))}
    </svg>
  )
}
