import type { TFunction } from 'i18next'
import type { Choice, Entry } from '@/screens/inbox/entries'

/** What the button of a choice says. */
export function labelOf(t: TFunction, entry: Entry, choice: Choice): string {
  switch (choice.does) {
    case 'say':
      return choice.words
    case 'open':
      return t('inbox.openMockup')
    case 'approve':
      return t('inbox.approve')
    case 'clear':
      return t('inbox.done.holds')
    case 'done':
      return t(`inbox.done.${entry.group}`)
  }
}
