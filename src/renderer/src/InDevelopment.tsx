import type { Mode } from './TopBar'
import { Icon } from './Icon'

const ABOUT = {
  library: { icon: 'library', title: 'Library', text: 'A place for all your videos, scripts and sources, with collections. Until then the library is in Play: the button in the player’s left corner.' }
} as const

/** A tab that is still to come. */
export function InDevelopment({ tab, onPlay }: { tab: keyof typeof ABOUT; onPlay: () => void }) {
  const a = ABOUT[tab]
  return (
    <main className="in-development">
      <Icon name={a.icon} size={32} />
      <h1>{a.title}</h1>
      <span className="set-label strong">In development</span>
      <p className="set-hint">{a.text}</p>
      <button className="button" onClick={onPlay}>
        Back to Play
      </button>
    </main>
  )
}

export const isComing = (m: Mode): m is keyof typeof ABOUT => m === 'library'
