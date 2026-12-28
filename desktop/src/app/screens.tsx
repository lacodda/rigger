import type { ReactNode } from 'react'
import { CalendarDays, FileText, Inbox, ListTree, Sunrise, type LucideIcon } from 'lucide-react'
import { CalendarScreen } from '@/screens/calendar/CalendarScreen'
import { DocumentsScreen } from '@/screens/documents/DocumentsScreen'
import { InboxScreen } from '@/screens/inbox/InboxScreen'
import { PlanScreen } from '@/screens/plan/PlanScreen'
import { TodayScreen } from '@/screens/today/TodayScreen'

/** The screens, in the order of the menu. */
export type ScreenKey = 'inbox' | 'today' | 'plan' | 'documents' | 'calendar'

export interface Screen {
  key: ScreenKey
  path: `/${string}`
  icon: LucideIcon
  /** The letter that opens it after `G`. */
  letter: string
  /** What is drawn there. A screen without it is promised by the milestone and
   *  not built yet: its entry says so and leads nowhere. */
  view?: () => ReactNode
}

export const SCREENS: readonly Screen[] = [
  { key: 'inbox', path: '/inbox', icon: Inbox, letter: 'I', view: () => <InboxScreen /> },
  { key: 'today', path: '/today', icon: Sunrise, letter: 'T', view: () => <TodayScreen /> },
  { key: 'plan', path: '/plan', icon: ListTree, letter: 'P', view: () => <PlanScreen /> },
  {
    key: 'documents',
    path: '/documents',
    icon: FileText,
    letter: 'D',
    view: () => <DocumentsScreen />,
  },
  {
    key: 'calendar',
    path: '/calendar',
    icon: CalendarDays,
    letter: 'C',
    view: () => <CalendarScreen />,
  },
]

export const screenAt = (path: string): Screen | undefined =>
  SCREENS.find((screen) => path === screen.path || path.startsWith(`${screen.path}/`))
