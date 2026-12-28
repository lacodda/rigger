import type { KeyboardEvent, PointerEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Circle, CircleCheck, Eye, PauseCircle } from 'lucide-react'
import { cn } from 'dowel-ui'
import { RowButton } from '@/components/ui/list-row'
import { useDays } from '@/lib/days'
import type { InPlan } from '@/lib/api/generated/InPlan'
import { plain } from '@/lib/words'
import { isDone, lineOf, nameOf, themeDone } from '@/screens/plan/plan'

interface ThemeCellProps {
  theme: InPlan
  /** Where a carried theme would land beside it. */
  mark: 'before' | 'after' | null
  carried: boolean
  onOpen: () => void
  onTake?: (event: PointerEvent<HTMLElement>) => void
  onStep?: (by: 1 | -1) => void
}

/** One theme of a version: how it stands and what it is, opened by a press and
 *  carried elsewhere by a drag or with Alt and an arrow. */
export function ThemeCell({ theme, mark, carried, onOpen, onTake, onStep }: ThemeCellProps) {
  const { t } = useTranslation()
  const days = useDays()
  const line = lineOf(theme)
  const done = themeDone(theme)
  const mockup = theme.theme?.mockup ?? null
  const waits = !done && mockup?.state === 'waits'
  const open = theme.lines.filter((one) => !isDone(one))
  const until = open.every((one) => one.snoozed_until !== null) ? open[0]?.snoozed_until : null
  const aside = !done && (until != null || open.every((one) => one.status === 'frozen'))
  const Icon = done ? CircleCheck : waits ? Eye : aside ? PauseCircle : Circle

  const said = waits
    ? t('plan.mockup.waits')
    : !done && mockup?.state === 'needed'
      ? t('plan.mockup.needed')
      : until != null
        ? t('plan.asleep', { day: days.short(until) })
        : aside
          ? t('plan.setAside')
          : null

  const notes = [
    said,
    !done &&
      theme.lines.length > 1 &&
      t('plan.lines', { done: theme.lines.length - open.length, of: theme.lines.length }),
  ]
    .filter(Boolean)
    .join(' · ')

  const onKeyDown = (event: KeyboardEvent) => {
    if (!event.altKey || onStep === undefined) return
    const by = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : null
    if (by === null) return
    event.preventDefault()
    event.stopPropagation()
    onStep(by)
  }

  return (
    <li className="relative min-w-0">
      {mark !== null && (
        <span
          aria-hidden
          className={cn(
            'absolute inset-y-0.5 w-0.5 rounded-full bg-accent',
            mark === 'before' ? '-left-1.5' : '-right-1.5',
          )}
        />
      )}
      <RowButton
        data-theme={line}
        title={plain(theme.theme?.title ?? theme.lines[0]?.title ?? '')}
        onClick={onOpen}
        onPointerDown={onTake}
        onKeyDown={onKeyDown}
        start={
          <Icon
            role="img"
            aria-label={t(done ? 'plan.done' : 'plan.toDo')}
            className={cn('size-3.5', done ? 'text-good' : waits ? 'text-warn' : 'text-faint')}
          />
        }
        description={
          notes === '' ? undefined : <span className={cn(waits && 'text-warn')}>{notes}</span>
        }
        className={cn(
          'items-start gap-2 px-1.5 py-1 select-none [&>[data-slot=start]]:h-lh',
          done && 'text-dim',
          carried && 'opacity-40',
        )}
      >
        <span className="line-clamp-2 font-normal break-words whitespace-normal">
          {nameOf(theme)}
        </span>
      </RowButton>
    </li>
  )
}
