import { milliseconds } from '../../shared/time'
import { covered } from './usePlayer'
import { useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react'

/** How things move: see MOTION.md. The values are in design/motion.css. */

const still = (): boolean => document.documentElement.classList.contains('still')
/** Built for use, the styles say .46s where they were written as 460ms. */
const time = (name: string): number => milliseconds(getComputedStyle(document.documentElement).getPropertyValue(name))

/** A picture of an element that is about to go: everything as it was, taking no clicks. */
function picture(el: HTMLElement): HTMLElement {
  const copy = el.cloneNode(true) as HTMLElement
  copy.inert = true
  copy.setAttribute('aria-hidden', 'true')
  copy.removeAttribute('id')
  // What is drawn or scrolled isn't copied by itself.
  const [from, to] = [el.querySelectorAll('canvas'), copy.querySelectorAll('canvas')]
  from.forEach((c, i) => {
    if (c.width && c.height) to[i].getContext('2d')?.drawImage(c, 0, 0)
  })
  // Nor is what was typed or chosen.
  const fields = copy.querySelectorAll<HTMLInputElement | HTMLSelectElement>('input, select')
  el.querySelectorAll<HTMLInputElement | HTMLSelectElement>('input, select').forEach((x, i) => (fields[i].value = x.value))
  const scrolled = [...el.querySelectorAll<HTMLElement>('*')].map((x, i) => [i, x.scrollTop] as const).filter(([, y]) => y > 0)
  if (scrolled.length) {
    const all = copy.querySelectorAll<HTMLElement>('*')
    queueMicrotask(() => scrolled.forEach(([i, y]) => all[i] && (all[i].scrollTop = y)))
  }
  return copy
}

/** When the element goes, it fades away where it was. Nothing waits for it. */
export function useLeaving(ref: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    return () => {
      const home = el.parentElement
      if (!home?.isConnected || !el.offsetWidth) return
      const copy = picture(el)
      copy.classList.add('gone')
      home.append(copy)
      setTimeout(() => copy.remove(), time('--out'))
    }
  }, [])
}

/** The player is about to move: a cover lies over the picture until it has come to rest (see useVideoRect). */
const moving = (): void => covered(time('--slow'))

/** When a panel of a side last went: another one at the same moment only takes its place. */
const went = { left: -1e9, right: -1e9 }
const wide = { left: 0, right: 0 }
const GLIDE = 'cubic-bezier(0.6, 0, 0.1, 1)'

/** A side panel opens and closes under the player, whose edge glides over it: the one is the other backwards. `cut` keeps
 *  the panel out of the picture on the way. Not when another takes its place, nor when the whole window changes. */
export function useSlide(ref: RefObject<HTMLElement | null>, side: 'left' | 'right', cut: (el: HTMLElement) => void): void {
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const edge = side === 'left' ? 'marginRight' : 'marginLeft'
    const run = (x: HTMLElement, back: boolean): Animation | null => {
      if (still() || !x.offsetWidth) return null
      moving()
      const [shut, open] = [{ [edge]: `${-x.offsetWidth}px` }, { [edge]: getComputedStyle(x)[edge] }]
      const a = x.animate(back ? [open, shut] : [shut, open], { duration: time('--slow'), easing: GLIDE, fill: back ? 'forwards' : 'none' })
      const follow = (): void => {
        if (a.playState !== 'running') return
        cut(x)
        requestAnimationFrame(follow)
      }
      follow()
      return a
    }
    const home = el.parentElement
    if (performance.now() - went[side] > 60) run(el, false)
    else if (!still() && wide[side] !== el.offsetWidth) {
      moving()
      el.animate([{ width: `${wide[side]}px` }, { width: `${el.offsetWidth}px` }], { duration: time('--slow'), easing: GLIDE })
    }
    home?.querySelectorAll(`.side.${side}.gliding`).forEach((x) => x.remove())
    return () => {
      went[side] = performance.now()
      wide[side] = el.offsetWidth
      const app = el.closest('.app')
      const after = el.nextElementSibling
      if (!home || !app || !el.offsetWidth) return
      const copy = picture(el)
      queueMicrotask(() => {
        if (!home.isConnected || app.classList.contains('fullscreen') || home.querySelector(`.side.${side}`)) return
        copy.classList.add('gliding')
        home.insertBefore(copy, after?.parentElement === home ? after : null)
        const a = run(copy, true)
        if (a) a.onfinish = () => copy.remove()
        else copy.remove()
      })
    }
  }, [])
}

/** What is chosen in a group glides to its new place: its front edge first, so it stretches a little on the way. */
export function Glide() {
  const ref = useRef<HTMLElement>(null)
  const was = useRef<number | null>(null)
  const place = (quick: boolean): void => {
    const el = ref.current
    const box = el?.parentElement
    const on = box?.querySelector<HTMLElement>(':scope > .on')
    if (!el || !box) return
    el.hidden = !on
    if (!on || !box.clientWidth) return
    const right = on.offsetLeft >= (was.current ?? on.offsetLeft)
    el.style.transition = quick || was.current === null ? 'none' : ''
    el.style.setProperty('--dl', `calc(var(--norm) * ${right ? 1.12 : 0.92})`)
    el.style.setProperty('--dr', `calc(var(--norm) * ${right ? 0.92 : 1.12})`)
    el.style.left = `${on.offsetLeft}px`
    el.style.right = `${box.clientWidth - on.offsetLeft - on.offsetWidth}px`
    el.style.top = `${on.offsetTop}px`
    el.style.height = `${on.offsetHeight}px`
    was.current = on.offsetLeft
  }
  useLayoutEffect(() => place(false))
  useLayoutEffect(() => {
    // Another size of the group isn't a choice.
    const o = new ResizeObserver(() => place(true))
    o.observe(ref.current!.parentElement!)
    return () => o.disconnect()
  }, [])
  return <i ref={ref} className="glide" aria-hidden />
}

/** Which side the new page of a place comes from. */
export function usePage<T>(pages: readonly T[], value: T): string {
  const last = useRef(value)
  const dir = useRef('')
  if (last.current !== value) {
    dir.current = pages.indexOf(value) > pages.indexOf(last.current) ? ' page-next' : ' page-prev'
    last.current = value
  }
  return dir.current
}

/** Opens and closes by its height. */
export function Fold({ open, children }: { open: boolean; children: ReactNode }) {
  const [there, setThere] = useState(open)
  const [wide, setWide] = useState(open)
  useLayoutEffect(() => {
    if (open) {
      setThere(true)
      const f = requestAnimationFrame(() => setWide(true))
      return () => cancelAnimationFrame(f)
    }
    setWide(false)
    const t = setTimeout(() => setThere(false), time('--slow'))
    return () => clearTimeout(t)
  }, [open])
  if (!there) return null
  return (
    <div className={`fold${wide ? ' open' : ''}`} inert={!open}>
      <div>{children}</div>
    </div>
  )
}

/** Edges what something led to, once. */
export function found(selector: string): void {
  requestAnimationFrame(() =>
    document.querySelectorAll<HTMLElement>(selector).forEach((el) => {
      el.classList.remove('found')
      void el.offsetWidth
      el.classList.add('found')
      setTimeout(() => el.classList.remove('found'), time('--long'))
    })
  )
}

/** A bar that comes and goes pushes what is under it, gently both ways. */
export function useUnroll(ref: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const run = (x: HTMLElement, h: number, back: boolean): Animation => {
      moving()
      const at = [{ height: '0px', overflow: 'hidden' }, { height: `${h}px`, overflow: 'hidden' }]
      return x.animate(back ? at.reverse() : at, { duration: time('--slow'), easing: GLIDE, fill: back ? 'forwards' : 'none' })
    }
    if (!still()) run(el, el.offsetHeight, false)
    return () => {
      const [home, after, h] = [el.parentElement, el.nextElementSibling, el.offsetHeight]
      if (!home || !h || still()) return
      const copy = picture(el)
      queueMicrotask(() => {
        if (!home.isConnected || home.classList.contains('fullscreen') || home.querySelector('.studio-bar')) return
        home.insertBefore(copy, after?.parentElement === home ? after : null)
        run(copy, h, true).onfinish = () => copy.remove()
      })
    }
  }, [])
}

/** When `key` changes, the element's height goes from what it was to what it is now. */
export function useHeight(ref: RefObject<HTMLElement | null>, key: unknown, on: boolean): void {
  const was = useRef(0)
  const last = useRef(key)
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const [from, to] = [was.current, el.offsetHeight]
    if (last.current !== key && on && from && from !== to && !still()) {
      moving()
      el.animate([{ height: `${from}px`, overflow: 'hidden' }, { height: `${to}px`, overflow: 'hidden' }], { duration: time('--slow'), easing: GLIDE })
    }
    last.current = key
    was.current = to
    const o = new ResizeObserver(() => (was.current = el.offsetHeight))
    o.observe(el)
    return () => o.disconnect()
  }, [key, on])
}
