import type { TrackSection } from '../../shared/api'
import { textOn, viewTint } from '../../shared/look'
import { sceneColour, scenes, viewName } from '../../shared/scenes'
import { isLight, useLook } from './useSettings'

/** "A1" in its section's tint. */
export function ViewBadge({ sections, s, text }: { sections: TrackSection[]; s: TrackSection; text?: string }) {
  useLook()
  const c = viewColour(sections, s, s.camera)
  const on = c && textOn(c)
  return (
    <span className={`view-badge${on === '#ffffff' ? ' w' : ''}`} style={{ background: c || 'var(--control)', color: on || 'var(--text-quiet)' }}>
      {text ?? viewName(sections, s)}
    </span>
  )
}

/** The tint of a letter in the section `s` is in; '' when that has no name. */
export function viewColour(sections: TrackSection[], s: TrackSection, camera: number): string {
  const all = scenes(sections)
  const own = all.find((x) => x.sections.some((q) => q.id === s.id))
  const c = own ? sceneColour(own, all) : ''
  return c && viewTint(c, camera, isLight())
}
