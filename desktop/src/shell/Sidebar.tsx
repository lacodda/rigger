import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { Link, useLocation } from 'react-router'
import {
  Languages,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Sun,
  type LucideIcon,
} from 'lucide-react'
import { nextTheme, type Theme } from 'dowel-ui'
import { Badge } from '@/components/ui/badge'
import { NavColumn, NavRail, NavSpacer, type NavRailItem } from '@/components/ui/nav-rail'
import { SCREENS, screenAt, type Screen } from '@/app/screens'
import { after } from '@/lib/kept'
import { LANGUAGES, setLanguage, useLanguage } from '@/lib/language'
import { useWayTo } from '@/lib/places'
import { queries } from '@/lib/query'
import { toggleRail } from '@/lib/rail'
import { useTheme } from '@/lib/theme'

const THEME_ICONS: Record<Theme, LucideIcon> = { system: Monitor, light: Sun, dark: Moon }

/** The menu: the five screens, and at its foot how the window looks. */
export function Sidebar({ compact }: { compact: boolean }) {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  const { theme, setTheme } = useTheme()
  const language = useLanguage()
  const wayTo = useWayTo()
  const { data: inbox } = useQuery(queries.inbox())
  const waits = inbox === undefined ? 0 : inbox.blocked.length + inbox.waiting.length
  const ThemeIcon = THEME_ICONS[theme]
  const RailIcon = compact ? PanelLeftOpen : PanelLeftClose

  const screens = SCREENS.map((screen): NavRailItem => {
    const Icon = screen.icon
    return {
      id: screen.path,
      label: t(`screen.${screen.key}`),
      icon: <Icon />,
      soon: screen.view === undefined,
      end:
        screen.key === 'inbox' && waits > 0 ? <Badge variant="accent">{waits}</Badge> : undefined,
    }
  })

  const foot: NavRailItem[] = [
    { id: 'rail', label: t(compact ? 'shell.unfold' : 'shell.fold'), icon: <RailIcon /> },
    { id: 'theme', label: t(`theme.${theme}`), icon: <ThemeIcon /> },
    { id: 'language', label: t(`language.${language}`), icon: <Languages /> },
  ]
  const press: Record<string, () => void> = {
    rail: toggleRail,
    theme: () => setTheme(nextTheme(theme)),
    language: () => setLanguage(after(LANGUAGES, language)),
  }

  return (
    <NavColumn label={t('shell.menu')} collapsed={compact}>
      <NavRail
        label={t('shell.screens')}
        items={screens}
        activeId={screenAt(pathname)?.path}
        collapsed={compact}
        render={(item) => <Link to={wayTo({ path: item.id as Screen['path'] })} />}
      />
      <NavSpacer className="border-t border-line pt-2">
        <NavRail
          label={t('shell.look')}
          items={foot}
          collapsed={compact}
          onSelect={(id) => press[id]?.()}
        />
      </NavSpacer>
    </NavColumn>
  )
}
