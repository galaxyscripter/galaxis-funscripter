// The Galaxis Funscripter icon set (24×24, 1.75 stroke, currentColor), inlined so it takes the text colour.
const files = import.meta.glob('./assets/icons/*.svg', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>

const icons: Record<string, string> = Object.fromEntries(
  Object.entries(files).map(([path, svg]) => [path.split('/').pop()!.replace('.svg', ''), svg])
)

export type IconName = keyof typeof icons & string

export function Icon({ name, size = 24, label }: { name: string; size?: number; label?: string }) {
  const svg = icons[name]
  if (!svg) return null
  const sized = svg.replace(/width="\d+" height="\d+"/, `width="${size}" height="${size}"`)
  return (
    <span
      className="icon"
      data-axis={name.startsWith('axis-') ? name.slice(5) : undefined}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      dangerouslySetInnerHTML={{ __html: sized }}
    />
  )
}
