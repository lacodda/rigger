import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'
import { ArrowLeft, ArrowRight, Languages, PanelLeft, SunMoon } from 'lucide-react'
import { nextTheme } from 'dowel-ui'
import { useCommands, type Command } from '@/components/ui/commands'
import { SCREENS } from '@/app/screens'
import { after } from '@/lib/kept'
import { LANGUAGES, setLanguage, useLanguage } from '@/lib/language'
import { useWayTo } from '@/lib/places'
import { toggleRail } from '@/lib/rail'
import { useTheme } from '@/lib/theme'

/** What can be done from anywhere. The keyboard and the palette read this one
 *  list, so neither promises a key the other does not answer. */
export function useShellCommands(): void {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { theme, setTheme } = useTheme()
  const language = useLanguage()
  const wayTo = useWayTo()
  const actions = t('palette.actions')

  const screens = SCREENS.filter((screen) => screen.view !== undefined).map((screen): Command => {
    const Icon = screen.icon
    return {
      id: `go-${screen.key}`,
      label: t(`screen.${screen.key}`),
      group: t('palette.screens'),
      icon: <Icon aria-hidden />,
      keys: `G ${screen.letter}`,
      run: () => void navigate(wayTo(screen)),
    }
  })

  useCommands([
    ...screens,
    {
      id: 'back',
      label: t('shell.back'),
      group: actions,
      icon: <ArrowLeft aria-hidden />,
      keys: 'Alt+ArrowLeft',
      whileTyping: true,
      run: () => void navigate(-1),
    },
    {
      id: 'forward',
      label: t('shell.forward'),
      group: actions,
      icon: <ArrowRight aria-hidden />,
      keys: 'Alt+ArrowRight',
      whileTyping: true,
      run: () => void navigate(1),
    },
    {
      id: 'rail',
      label: t('shell.toggle'),
      group: actions,
      icon: <PanelLeft aria-hidden />,
      keys: 'Mod+B',
      run: toggleRail,
    },
    {
      id: 'theme',
      label: t('palette.theme'),
      group: actions,
      icon: <SunMoon aria-hidden />,
      run: () => setTheme(nextTheme(theme)),
    },
    {
      id: 'language',
      label: t('palette.language'),
      group: actions,
      icon: <Languages aria-hidden />,
      run: () => setLanguage(after(LANGUAGES, language)),
    },
  ])
}
