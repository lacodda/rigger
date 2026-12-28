import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { Clock, TriangleAlert } from 'lucide-react'
import { cn } from 'dowel-ui'
import { ProjectMark } from '@/components/ProjectMark'
import { Progress } from '@/components/ui/progress'
import { ScrollArea } from '@/components/ui/scroll-area'
import type { Row } from '@/lib/api'
import { useDays } from '@/lib/days'
import { queries } from '@/lib/query'
import { bare, spoken } from '@/lib/versions'
import { morningOf, type Branch } from '@/screens/today/digest'
import { Turns } from '@/screens/today/Turns'
import { outOf, stepOf, unpassedOf } from '@/screens/today/words'

/** How many releases the column names: it is a word beside the questions, and
 *  the screen of the day has them all. */
const NAMED = 5

/** The day beside the questions, where the window is wide enough for both. */
export function TodayAside() {
  const { t } = useTranslation()
  const days = useDays()
  const { data: rows } = useQuery(queries.line())
  if (rows === undefined || rows.length === 0) return null
  const { releasing, red, cut, gap, out } = morningOf(rows)
  return (
    <ScrollArea
      render={<aside aria-label={t('screen.today')} />}
      orientation="vertical"
      className="hidden h-full border-l border-line xl:block"
    >
      <div className="flex flex-col gap-5 px-5 pt-4 pb-6">
        <h2 className="text-lg font-semibold">{t('screen.today')}</h2>
        {releasing.map(({ project, release }) => (
          <div
            key={project}
            className="flex flex-col gap-2 rounded-xl border border-line bg-raise p-3 text-xs"
          >
            <p className="flex items-center gap-2">
              <ProjectMark project={project} />
              <b className="text-sm font-semibold">
                {project} <span className="font-mono">{bare(release.version)}</span>
              </b>
              <span className="ml-auto flex items-center gap-1.5 text-info">
                <Clock aria-hidden className="size-3.5" />
                {t('today.releasing')}
              </span>
            </p>
            <Titled row={rows.find((row) => row.project === project)} version={release.version} />
            {release.done !== null && release.total !== null && (
              <Progress
                label={t('today.checksOf', { project })}
                value={release.done}
                max={release.total}
              />
            )}
            <p className="text-dim">{stepOf(t, release)}</p>
          </div>
        ))}
        <Part title={t('today.nextShort')}>
          <Turns narrow />
        </Part>
        <Branches of={red} title={t('today.red', { count: red.length })} tone="text-bad" />
        <Branches of={cut} title={t('today.cut', { count: cut.length })} tone="text-warn" />
        <div className="flex flex-col gap-2 border-t border-line pt-3 text-xs text-dim">
          <p>
            <b className="font-semibold text-text">{t('today.gapIs')}</b>{' '}
            {gap.length === 0
              ? t('today.noGap')
              : gap
                  .map(({ project, assembled }) => `${project} ${assembled.map(spoken).join(', ')}`)
                  .join(' · ')}
          </p>
          <p>
            <b className="font-semibold text-text">{t('today.wentOutIs')}</b>{' '}
            {out.length === 0
              ? t('today.nothingWentOut')
              : [
                  ...out
                    .slice(0, NAMED)
                    .map(
                      (outing) =>
                        `${outing.project} ${outOf(t, outing)} (${days.number(outing.date)})`,
                    ),
                  ...(out.length > NAMED ? [t('today.more', { count: out.length - NAMED })] : []),
                ].join(', ')}
          </p>
        </div>
      </div>
    </ScrollArea>
  )
}

/** What the version going out is about, where the plan still has it. */
function Titled({ row, version }: { row: Row | undefined; version: string }) {
  const { t } = useTranslation()
  const of = [row?.stable, row?.shipped].find((one) => one?.version === version)
  return of?.title == null ? null : (
    <p className="text-dim">{t('today.quoted', { title: of.title })}</p>
  )
}

function Part({ title, icon, children }: { title: string; icon?: ReactNode; children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h3 className="mb-2 flex items-center gap-2 text-sm font-semibold">
        {icon}
        {title}
      </h3>
      {children}
    </section>
  )
}

/** The branches that call for work alike, each by what did not pass on it. */
function Branches({ of, title, tone }: { of: Branch[]; title: string; tone: string }) {
  const { t } = useTranslation()
  const days = useDays()
  if (of.length === 0) return null
  return (
    <Part title={title} icon={<TriangleAlert aria-hidden className={cn('size-4', tone)} />}>
      <ul className="flex flex-col gap-2 text-xs">
        {of.map(({ project, checks }) => (
          <li key={project + checks.branch} className="flex gap-2">
            <ProjectMark project={project} size={18} />
            <p>
              <b className="font-semibold">{project}</b>{' '}
              <span className="text-dim">- {unpassedOf(t, days, checks)}</span>
            </p>
          </li>
        ))}
      </ul>
    </Part>
  )
}
