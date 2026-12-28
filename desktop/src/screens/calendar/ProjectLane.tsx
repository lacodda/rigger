import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { EmptyState } from '@/components/ui/empty-state'
import { Button } from '@/components/ui/button'
import type { Lane, Went } from '@/lib/api'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { useRemembered } from '@/lib/remembered'
import { bare } from '@/lib/versions'
import { monthsOf, type Month } from '@/screens/calendar/lanes'
import { NextCard, NowCard, WaitsForYou } from '@/screens/calendar/Versions'

/** How many months of releases are told before the rest is asked for. */
const MONTHS = 3

/** One project in the same lane, whole: every release it had, by months, and
 *  every version to come. */
export function ProjectLane({ lane }: { lane: Lane }) {
  const { t } = useTranslation()
  const out = useQuery(queries.wentOut(lane.project))
  return (
    <div className="grid items-start gap-6 lg:grid-cols-3">
      <Part title={t('calendar.now')}>
        <WaitsForYou ids={lane.waiting} />
        <ul className="flex flex-col gap-1.5">
          {lane.now.map((version) => (
            <NowCard key={version.version} lane={lane} version={version} />
          ))}
        </ul>
        {lane.now.length === 0 && <p className="text-faint">{t('calendar.nothingNow')}</p>}
      </Part>
      <Part title={t('calendar.next')}>
        <ol className="flex flex-col gap-1.5">
          {lane.next.map((version) => (
            <NextCard key={version.version ?? version.title} version={version} />
          ))}
        </ol>
        {lane.next.length === 0 && <p className="text-faint">{t('calendar.nothingNext')}</p>}
      </Part>
      <Part title={t('calendar.out')}>
        {out.isError && (
          <EmptyState variant="error" title={t('calendar.unread')} body={why(out.error)} />
        )}
        {out.data !== undefined && (
          <History key={lane.project} project={lane.project} out={out.data} />
        )}
      </Part>
    </div>
  )
}

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="flex min-w-0 flex-col gap-2">
      <h2 className="border-b border-line pb-1.5 text-xs tracking-wide text-faint uppercase">
        {title}
      </h2>
      {children}
    </section>
  )
}

function History({ project, out }: { project: string; out: Went[] }) {
  const { t } = useTranslation()
  const [whole, setWhole] = useRemembered(`calendar/${project}/whole`, false)
  const months = monthsOf(out)
  const earlier = months.slice(MONTHS).flatMap((month) => month.out)
  if (out.length === 0) return <p className="text-faint">{t('calendar.nothingOut')}</p>
  return (
    <>
      {months.slice(0, whole ? undefined : MONTHS).map((month) => (
        <OneMonth key={month.key ?? ''} month={month} />
      ))}
      {!whole && earlier.length > 0 && (
        <Button size="sm" className="self-start" onClick={() => setWhole(true)}>
          {t('calendar.earlier', { count: earlier.length })}
        </Button>
      )}
    </>
  )
}

function OneMonth({ month }: { month: Month }) {
  const { t } = useTranslation()
  const days = useDays()
  return (
    <section>
      <h3 className="text-sm font-semibold">
        {month.key === undefined ? t('calendar.noDay') : days.month(`${month.key}-01`)}
      </h3>
      <ol>
        {month.out.map((one) => (
          <li key={one.version} className="flex gap-x-2 py-0.5 text-sm">
            <span className="w-11 shrink-0 font-mono text-xs leading-5 text-faint">
              {one.date === null ? '' : days.number(one.date)}
            </span>
            <span className="min-w-0">
              <span className="font-mono text-xs">{bare(one.version)}</span>
              {one.title !== null && ` ${t('today.quoted', { title: one.title })}`}
              {one.carried.length > 0 && (
                <span className="block text-xs text-faint">
                  {t('calendar.with', { versions: one.carried.map(bare).join(', ') })}
                </span>
              )}
            </span>
          </li>
        ))}
      </ol>
    </section>
  )
}
