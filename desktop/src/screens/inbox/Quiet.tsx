import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { ChevronRight } from 'lucide-react'
import { ProjectMark } from '@/components/ProjectMark'
import { Button } from '@/components/ui/button'
import type { Inbox } from '@/lib/api'
import { daysSince, useDays } from '@/lib/days'

/** What waits and asks nothing of the person now: the questions put off, and
 *  what the projects ordered of each other. Folded, at the end. */
export function Quiet({ inbox, onBack }: { inbox: Inbox; onBack: (id: number) => void }) {
  const { t } = useTranslation()
  const days = useDays()
  return (
    <div className="pb-6">
      <Fold title={t('inbox.putOff')} count={inbox.put_off.length}>
        {inbox.put_off.map((question) => (
          <Line key={question.id} project={question.project} subject={question.subject}>
            {question.put_off_until !== null &&
              t('inbox.backOn', { day: days.short(question.put_off_until) })}
            <Button size="xs" onClick={() => onBack(question.id)}>
              {t('inbox.bringBack')}
            </Button>
          </Line>
        ))}
      </Fold>
      <Fold title={t('inbox.orders')} count={inbox.asked_by_neighbours.length}>
        {inbox.asked_by_neighbours.map((order) => (
          <Line key={order.id} project={order.project} subject={order.subject}>
            {t('inbox.orderedBy', {
              project: order.asked_by,
              age: days.age(daysSince(order.date)),
            })}
          </Line>
        ))}
      </Fold>
    </div>
  )
}

function Fold({ title, count, children }: { title: string; count: number; children: ReactNode }) {
  if (count === 0) return null
  return (
    <details className="group">
      <summary className="flex cursor-pointer list-none items-center gap-2 border-b border-line px-5 pt-3.5 pb-1.5 text-sm text-dim hover:text-text focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent">
        <ChevronRight
          aria-hidden
          className="size-4 transition-transform duration-(--duration-quick) group-open:rotate-90"
        />
        {title}
        <span className="font-mono text-faint">{count}</span>
      </summary>
      <ul>{children}</ul>
    </details>
  )
}

function Line({
  project,
  subject,
  children,
}: {
  project: string
  subject: string
  children: ReactNode
}) {
  return (
    <li className="flex items-center gap-2.5 border-b border-line px-5 py-2 text-sm">
      <ProjectMark project={project} />
      <span className="shrink-0 text-xs text-faint">{project}</span>
      <span className="min-w-0 flex-1 truncate" title={subject}>
        {subject}
      </span>
      <span className="flex shrink-0 items-center gap-2 text-xs text-faint">{children}</span>
    </li>
  )
}
