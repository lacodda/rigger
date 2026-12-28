import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { ReorderGrip, ReorderIndicator, useReorder } from '@/components/ui/reorderable-list'
import type { Later } from '@/lib/api/generated/Later'
import type { Carrying, Change } from '@/screens/plan/changes'
import { plain } from '@/screens/plan/plan'
import { ThemeGrid } from '@/screens/plan/ThemeGrid'

interface OutsideProps {
  later: Later[]
  carrying: Carrying
  change: Change
}

/** What waits outside the plan: the milestones in line, whose order is the
 *  person's, what comes with its day, and the small things in reserve. */
export function Outside({ later, carrying, change }: OutsideProps) {
  const { t } = useTranslation()
  const of = (kind: Later['kind']) => later.filter((one) => one.kind === kind)
  const reserve = of('reserve')
  return (
    <>
      <Candidates candidates={of('candidate')} change={change} />
      <Part title={t('plan.events')} hint={t('plan.eventsHint')} show={of('event').length > 0}>
        <ul className="flex max-w-prose flex-col gap-1">
          {of('event').map((event) => (
            <li key={event.id} className="text-sm">
              {plain(event.title)}{' '}
              <span className="text-xs text-faint">
                {t('plan.linesOpen', { count: event.tasks.length })}
              </span>
            </li>
          ))}
        </ul>
      </Part>
      <Part title={t('plan.reserve')} hint={t('plan.reserveHint')} show={reserve.length > 0}>
        {reserve.map((one) => (
          <ThemeGrid
            key={one.id}
            themes={one.tasks
              .filter((task) => task.status !== 'done')
              .map((task) => ({ theme: null, lines: [task] }))}
            version={null}
            carrying={carrying}
          />
        ))}
      </Part>
    </>
  )
}

function Candidates({ candidates, change }: { candidates: Later[]; change: Change }) {
  const { t } = useTranslation()
  const reorder = useReorder({
    order: candidates.map((one) => String(one.id)),
    onMove: (id, to) => change({ does: 'later', id: Number(id), place: to + 1 }),
  })
  return (
    <Part title={t('plan.queue')} hint={t('plan.queueHint')} show={candidates.length > 0}>
      <div {...reorder.listProps} className="relative max-w-2xl rounded-md border border-line">
        {candidates.map((one, at) => {
          const { ref, ...row } = reorder.rowProps(String(one.id))
          return (
            <div
              key={one.id}
              ref={ref}
              {...row}
              className="flex items-start gap-2.5 border-b border-line px-3 py-2 last:border-b-0"
            >
              <ReorderGrip {...reorder.gripProps(String(one.id))} className="mt-0.5" />
              <span className="font-mono text-xs leading-5 text-faint">{at + 1}</span>
              <details className="min-w-0 flex-1">
                <summary className="cursor-pointer list-none rounded-sm text-sm focus-visible:outline-2 focus-visible:outline-accent">
                  {plain(one.title)}{' '}
                  <span className="text-xs text-faint">
                    {t('plan.linesOpen', { count: one.tasks.length })}
                  </span>
                </summary>
                <div className="flex flex-col gap-1 pt-1 text-sm text-dim">
                  {(one.promise ?? one.notes) !== null && (
                    <p>{plain(one.promise ?? one.notes ?? '')}</p>
                  )}
                  <ul className="list-disc pl-4">
                    {one.tasks.map((task) => (
                      <li key={task.id}>{plain(task.title)}</li>
                    ))}
                  </ul>
                </div>
              </details>
            </div>
          )
        })}
        <ReorderIndicator offset={reorder.slotOffset} />
      </div>
    </Part>
  )
}

function Part({
  title,
  hint,
  show,
  children,
}: {
  title: string
  hint: string
  show: boolean
  children: ReactNode
}) {
  if (!show) return null
  return (
    <section aria-label={title} className="border-t border-line px-6 py-4">
      <h2 className="mb-2 flex flex-wrap items-baseline gap-x-3 text-base font-semibold">
        {title}
        <span className="text-xs font-normal text-faint">{hint}</span>
      </h2>
      {children}
    </section>
  )
}
