import { useTranslation } from 'react-i18next'
import { ExternalLink } from 'lucide-react'
import { cn } from 'dowel-ui'
import { ProjectMark } from '@/components/ProjectMark'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { daysSince, useDays } from '@/lib/days'
import { labelOf } from '@/screens/inbox/choice'
import { choicesOf, type Entry } from '@/screens/inbox/entries'

/** After how many days a question has waited long enough to stand out. */
const LONG = 60

interface EntryRowProps {
  entry: Entry
  /** The one the keys speak to. */
  current: boolean
  /** Whether an answer to it is written and not sent. */
  begun: boolean
  hold: (row: HTMLElement | null) => void
  onOpen: () => void
  /** To answer in words of one's own. */
  onWrite: () => void
  onPick: (choice: number) => void
  onLater: () => void
}

/** One thing that waits: whose it is, what it is, and the ways to answer. */
export function EntryRow(props: EntryRowProps) {
  const { entry, current, begun, hold, onOpen, onWrite, onPick, onLater } = props
  const { t } = useTranslation()
  const days = useDays()
  const waited = daysSince(entry.date)
  const quiet = current ? 'text-dim' : 'text-faint'
  return (
    <div
      className={cn(
        'grid grid-cols-[20px_44px_minmax(0,1fr)_auto] gap-x-2.5 border-b border-line px-5 py-2.5',
        current && 'bg-accent-soft',
      )}
    >
      <span className="pt-px">
        <ProjectMark project={entry.project} />
      </span>
      <span className={cn('font-mono text-xs leading-5.5', quiet)}>{entry.id}</span>
      <div className="flex min-w-0 flex-col gap-1.5">
        <p className="flex items-baseline gap-2">
          <span className={cn('shrink-0 text-xs', quiet)}>{entry.project}</span>
          <Button
            variant="link"
            ref={hold}
            onClick={onOpen}
            className={cn(
              'block min-w-0 text-left text-sm leading-5.5 text-text',
              current ? 'font-semibold whitespace-normal' : 'truncate font-normal',
            )}
          >
            {entry.subject}
          </Button>
        </p>
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5">
          {choicesOf(entry).map((choice, number) => (
            <Button key={number} className="bg-raise text-text" onClick={() => onPick(number)}>
              {current && <Kbd keys={String(number + 1)} />}
              {labelOf(t, entry, choice)}
              {choice.does === 'open' && (
                <ExternalLink aria-hidden className="size-3.5 text-faint" />
              )}
            </Button>
          ))}
          {(entry.group === 'decide' || begun) && (
            <Button
              className={cn(choicesOf(entry).length === 0 && 'bg-raise text-text')}
              variant={choicesOf(entry).length === 0 ? 'ghost' : 'icon'}
              onClick={onWrite}
            >
              {t(begun ? 'inbox.goOn' : 'inbox.inWords')}
            </Button>
          )}
          {entry.group !== 'holds' && (
            <Button variant="icon" onClick={onLater}>
              {current && <Kbd keys="S" />}
              {t('inbox.laterShort')}
            </Button>
          )}
          <span className={cn('min-w-0 flex-1 basis-50 pl-1 text-xs', quiet)}>
            {[
              entry.holds !== null && t('inbox.holds', { version: entry.holds }),
              entry.opens.length > 0 && t('inbox.opens', { what: entry.opens.join(', ') }),
              entry.advice !== null && t('inbox.advice', { advice: entry.advice }),
            ]
              .filter(Boolean)
              .join(' · ')}
          </span>
        </div>
      </div>
      <span
        className={cn(
          'pl-2 text-right text-xs leading-5.5',
          entry.overdue ? 'font-semibold text-bad' : waited >= LONG ? 'font-semibold' : quiet,
        )}
      >
        {entry.due === null
          ? days.age(waited)
          : t(entry.overdue ? 'inbox.overdue' : 'inbox.due', { day: days.short(entry.due) })}
      </span>
    </div>
  )
}
