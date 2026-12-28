import { useState, type PointerEvent as ReactPointerEvent } from 'react'
import type { Place } from '@/screens/plan/plan'

/*
 * A theme carried with the pointer from one version to another.
 *
 * Pointer events and not HTML5 drag-and-drop, for the reason dowel's
 * reorderable list gives: a desktop shell that takes file drops never lets a
 * `dragstart` reach the page. The list there is one column; here a theme goes
 * between grids, so where it would land is read off the page under the pointer:
 * a version is an element with `data-shelf`, a theme in it one with
 * `data-theme`.
 */

/** Where a drop would go: the place, and the theme it goes before - none at the
 *  end - by which the page draws it. */
export interface Aim extends Place {
  before: number | null
}

export interface Carried {
  line: number
  name: string
  x: number
  y: number
  aim: Aim | null
}

/** A press this far from where it began is a drag, and no longer a click. */
const LIFT = 6
/** This near the edge of what scrolls, it scrolls. */
const EDGE = 48

const lineAt = (cell: Element): number => Number(cell.getAttribute('data-theme'))

function aimAt(x: number, y: number, line: number): Aim | null {
  const shelf = document.elementFromPoint(x, y)?.closest('[data-shelf]')
  const version = shelf?.getAttribute('data-shelf')
  if (shelf == null || version == null) return null
  const cells = [...shelf.querySelectorAll('[data-theme]')]
  const own = cells.findIndex((cell) => lineAt(cell) === line)
  const others = cells.filter((cell) => lineAt(cell) !== line)
  const found = others.findIndex((cell) => {
    const box = cell.getBoundingClientRect()
    return y < box.top || (y <= box.bottom && x < box.left + box.width / 2)
  })
  const place = (found === -1 ? others.length : found) + 1
  // Back where it was is no move, and a mark there would promise one.
  if (own + 1 === place) return null
  const before = others[place - 1]
  return { version, place, before: before === undefined ? null : lineAt(before) }
}

export function useCarry(onDrop: (line: number, place: Place) => void) {
  const [carried, setCarried] = useState<Carried | null>(null)

  const take = (line: number, name: string, event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0 || event.pointerType === 'touch') return
    const from = { x: event.clientX, y: event.clientY }
    const scrolls = scrollerOf(event.currentTarget)
    let at = from
    let lifted = false
    let ticking = 0

    const draw = () => setCarried({ line, name, x: at.x, y: at.y, aim: aimAt(at.x, at.y, line) })
    const tick = () => {
      const box = scrolls?.getBoundingClientRect()
      if (box !== undefined) {
        const by = at.y < box.top + EDGE ? -14 : at.y > box.bottom - EDGE ? 14 : 0
        if (by !== 0) {
          scrolls?.scrollBy({ top: by })
          draw()
        }
      }
      ticking = requestAnimationFrame(tick)
    }
    const move = (moved: PointerEvent) => {
      at = { x: moved.clientX, y: moved.clientY }
      if (!lifted && Math.hypot(at.x - from.x, at.y - from.y) < LIFT) return
      if (!lifted) ticking = requestAnimationFrame(tick)
      lifted = true
      draw()
    }
    const stop = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', drop)
      window.removeEventListener('pointercancel', stop)
      window.removeEventListener('blur', stop)
      window.removeEventListener('keydown', escape, true)
      cancelAnimationFrame(ticking)
      setCarried(null)
      if (lifted) swallowClick()
    }
    const drop = () => {
      const aim = lifted ? aimAt(at.x, at.y, line) : null
      stop()
      if (aim !== null) onDrop(line, { version: aim.version, place: aim.place })
    }
    const escape = (pressed: KeyboardEvent) => {
      if (pressed.key !== 'Escape' || !lifted) return
      pressed.stopPropagation()
      stop()
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', drop)
    window.addEventListener('pointercancel', stop)
    window.addEventListener('blur', stop)
    window.addEventListener('keydown', escape, true)
  }

  return { carried, take }
}

/** What scrolls with an element in it. */
function scrollerOf(element: HTMLElement): HTMLElement | null {
  let above = element.parentElement
  while (above !== null && !/auto|scroll/.test(getComputedStyle(above).overflowY))
    above = above.parentElement
  return above
}

/** The click a drop leaves behind would open the theme that was only moved. */
function swallowClick() {
  const swallow = (event: MouseEvent) => {
    event.stopPropagation()
    event.preventDefault()
  }
  window.addEventListener('click', swallow, { capture: true, once: true })
  setTimeout(() => window.removeEventListener('click', swallow, true))
}
