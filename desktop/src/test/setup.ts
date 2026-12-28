import { afterEach } from 'vitest'
import { cleanup, configure } from '@testing-library/react'
import { clearMocks } from '@tauri-apps/api/mocks'
import { setLanguage } from '@/lib/language'
import { forgetAll } from '@/lib/remembered'

// Testing Library's second is written for a quiet machine; a wait that ends on
// success costs nothing, so the ceiling is raised instead of racing it.
configure({ asyncUtilTimeout: 10_000 })

/* What jsdom has not got and the window does: the smallest stand-in that lets
 * a component mount. None of them pretends to lay anything out. */
class Unobserved {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return []
  }
}
globalThis.ResizeObserver ??= Unobserved as unknown as typeof ResizeObserver
globalThis.IntersectionObserver ??= Unobserved as unknown as typeof IntersectionObserver
window.matchMedia ??= (query: string) =>
  ({
    matches: false,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }) as unknown as MediaQueryList
Element.prototype.scrollIntoView ??= () => {}
Element.prototype.getAnimations ??= () => []

afterEach(async () => {
  cleanup()
  // A listener is taken down when the promise that made it settles, a turn
  // after the unmount.
  await new Promise((resolve) => setTimeout(resolve, 0))
  clearMocks()
  setLanguage('en')
  localStorage.clear()
  forgetAll()
})
