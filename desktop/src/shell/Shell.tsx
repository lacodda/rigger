import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Navigate, Route, Routes, useLocation } from 'react-router'
import { EmptyState } from '@/components/ui/empty-state'
import { SCREENS, type Screen } from '@/app/screens'
import { Crash } from '@/shell/Crash'
import { Sidebar } from '@/shell/Sidebar'
import { Titlebar } from '@/shell/Titlebar'
import { useRail } from '@/lib/rail'
import { takeOverSplash } from '@/lib/splash'
import { useShellCommands } from '@/shell/useShellCommands'

/** Where the window was left, for the next start. */
const PLACE = 'rigger.place'

function start(): string {
  const left = localStorage.getItem(PLACE)
  return SCREENS.find((screen) => screen.path === left)?.path ?? '/inbox'
}

/** The frame every screen stands in: the title bar, the menu, and the one
 *  place the screens are drawn at. */
export function Shell() {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  const compact = useRail() === 'compact'
  useShellCommands()

  // The painted splash stands over whatever is drawn first.
  useEffect(() => takeOverSplash(null), [])
  useEffect(() => {
    if (SCREENS.some((screen) => screen.path === pathname)) localStorage.setItem(PLACE, pathname)
  }, [pathname])

  return (
    <div className="flex h-full flex-col bg-bg text-text">
      <Titlebar />
      <div
        className="grid min-h-0 flex-1 transition-[grid-template-columns] duration-(--duration-quick)"
        style={{
          gridTemplateColumns: `var(--spacing-rail${compact ? '-compact' : ''}) minmax(0,1fr)`,
        }}
      >
        <Sidebar compact={compact} />
        <Crash>
          <Routes>
            {SCREENS.map((screen) => (
              <Route
                key={screen.key}
                path={`${screen.path}/*`}
                element={screen.view?.() ?? <Promised screen={screen} />}
              />
            ))}
            <Route path="*" element={<Navigate to={start()} replace />} />
          </Routes>
        </Crash>
      </div>
      <span className="sr-only" aria-live="polite">
        {t('app.name')}
      </span>
    </div>
  )
}

/** The place of a screen the milestone promises and this build has not got. */
function Promised({ screen }: { screen: Screen }) {
  const { t } = useTranslation()
  return (
    <main className="grid h-full place-items-center p-8">
      <EmptyState title={t(`screen.${screen.key}`)} body={t('screen.soon')} />
    </main>
  )
}
