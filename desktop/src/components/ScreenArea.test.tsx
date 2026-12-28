import { act, fireEvent, render } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ScreenArea } from '@/components/ScreenArea'

/** How tall the text is by now: jsdom lays nothing out, so a box of it scrolls
 *  as far as it is told. */
let tall = 1000
const watching = new Set<() => void>()
const grown = () => watching.forEach((told) => told())

beforeEach(() => {
  tall = 1000
  const at = new WeakMap<Element, number>()
  vi.spyOn(Element.prototype, 'scrollTop', 'get').mockImplementation(function (this: Element) {
    return at.get(this) ?? 0
  })
  vi.spyOn(Element.prototype, 'scrollTop', 'set').mockImplementation(function (this: Element, to) {
    at.set(this, Math.min(to, tall))
  })
  vi.stubGlobal(
    'ResizeObserver',
    class {
      told: () => void
      constructor(told: () => void) {
        this.told = told
      }
      observe() {
        watching.add(this.told)
      }
      unobserve() {}
      disconnect() {
        watching.delete(this.told)
      }
    },
  )
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const shown = (place: string) => render(<ScreenArea place={place}>text</ScreenArea>)
const box = () => document.querySelector('main')!
const scroll = (to: number) => {
  box().scrollTop = to
  fireEvent.scroll(box())
}

it('is where it was left, each place at its own', () => {
  const first = shown('one')
  scroll(400)
  first.rerender(<ScreenArea place="two">text</ScreenArea>)
  expect(box().scrollTop).toBe(0)
  scroll(70)
  first.unmount()
  shown('one')
  expect(box().scrollTop).toBe(400)
})

it('waits for the text to be long enough, unless the person scrolls first', () => {
  const first = shown('one')
  scroll(400)
  first.unmount()

  tall = 50
  const second = shown('one')
  expect(box().scrollTop).toBe(50)
  // The way there is not a place it was left at.
  fireEvent.scroll(box())
  tall = 1000
  act(grown)
  expect(box().scrollTop).toBe(400)
  second.unmount()

  tall = 50
  shown('one')
  fireEvent.wheel(box())
  tall = 1000
  act(grown)
  expect(box().scrollTop).toBe(50)
})
