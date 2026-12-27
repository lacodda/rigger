import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter } from 'react-router'
import { overlayScrollbars } from 'dowel-ui'
import { App } from '@/app/App'
import { Providers } from '@/app/Providers'
import { showPainted } from '@/lib/api'
import { initLanguage } from '@/lib/language'
import { createQueryClient } from '@/lib/query'
import { paintSplash } from '@/lib/splash'
import { initTheme } from '@/lib/theme'
import { Crash } from '@/shell/Crash'
import '@/i18n'
import '@/styles.css'

// Before the first paint, so the window never flashes the wrong colour or
// changes its language a moment in.
initTheme()
initLanguage()
paintSplash()

// The bar the engine draws takes no width, which no stylesheet can ask for:
// tauri.conf.json asks the engine, and this measures what it drew.
overlayScrollbars()

// The window is made hidden and shown now that its splash stands in the right
// colours: shown earlier, it flashed white for as long as the bundle took. In a
// browser tab there is no window to show.
showPainted().catch(() => undefined)

// The webview's own menu - Back, Reload, Save as - means nothing over a window.
// A field keeps it, where it is the way to paste with the mouse, and so does
// text just selected.
document.addEventListener('contextmenu', (event) => {
  const field = 'input, textarea, [contenteditable=""], [contenteditable="true"]'
  if (event.target instanceof Element && event.target.closest(field)) return
  if ((window.getSelection()?.toString() ?? '') !== '') return
  event.preventDefault()
})

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Providers client={createQueryClient()}>
      <BrowserRouter>
        <Crash>
          <App />
        </Crash>
      </BrowserRouter>
    </Providers>
  </StrictMode>,
)
