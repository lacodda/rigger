import { useLayoutEffect, useRef, type ReactNode, type RefObject } from 'react'
import { ScrollArea } from '@/components/ui/scroll-area'
import { recall, remember } from '@/lib/remembered'

/** What takes the box from here: from then on it stands where the person puts it. */
const HANDS = ['wheel', 'pointerdown', 'keydown'] as const

interface ScreenAreaProps {
  /** Which place this is: a screen, or the project or the text it is open at. */
  place: string
  /** For a screen that reads the position itself. */
  viewportRef?: RefObject<HTMLDivElement | null>
  children: ReactNode
}

/** The part of a screen that scrolls. Whoever comes back to a place finds it
 *  where they were reading, for as long as the window is open. */
export function ScreenArea({ place, viewportRef, children }: ScreenAreaProps) {
  const own = useRef<HTMLDivElement>(null)
  const viewport = viewportRef ?? own
  useLayoutEffect(() => {
    const box = viewport.current
    if (box === null) return
    const key = `scrolled/${place}`
    const wanted = recall<number>(key) ?? 0
    // What was read may be drawn after the box is: until it is long enough,
    // the box goes as far as it can and waits.
    let coming = true
    const there = () => {
      coming = false
      grows.disconnect()
      for (const hand of HANDS) box.removeEventListener(hand, there)
    }
    const go = () => {
      box.scrollTop = wanted
      if (Math.abs(box.scrollTop - wanted) <= 1) there()
    }
    const grows = new ResizeObserver(go)
    const keep = () => {
      if (!coming) remember(key, box.scrollTop)
    }
    for (const hand of HANDS) box.addEventListener(hand, there, { passive: true })
    box.addEventListener('scroll', keep, { passive: true })
    if (box.firstElementChild !== null) grows.observe(box.firstElementChild)
    go()
    return () => {
      there()
      box.removeEventListener('scroll', keep)
    }
  }, [place, viewport])
  return (
    <ScrollArea render={<main />} orientation="vertical" viewportRef={viewport} className="h-full">
      {children}
    </ScrollArea>
  )
}
