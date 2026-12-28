import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import {
  CircleCheck,
  CircleHelp,
  Gauge,
  TriangleAlert,
  Upload,
  type LucideIcon,
} from 'lucide-react'
import { cn } from 'dowel-ui'
import { useDays } from '@/lib/days'
import { bare, spoken } from '@/lib/versions'
import type { Morning } from '@/screens/today/digest'
import { outOf, stepOf, unpassedOf } from '@/screens/today/words'

/** How many lines a card holds before it says how many more there are. */
const HELD = 4

/** The morning in four cards: what goes out, what is red, what waits for its
 *  release, what went out. */
export function Cards({ morning }: { morning: Morning }) {
  const { t } = useTranslation()
  const days = useDays()
  const { releasing, red, cut, gap, out, askedAt } = morning
  const bad = red.length > 0
  const [most] = gap
  return (
    <section
      aria-label={t('today.summary')}
      className="grid grid-cols-[repeat(auto-fit,minmax(min(12.25rem,100%),1fr))] gap-2"
    >
      <Card
        icon={Upload}
        tone="text-info"
        title={t('today.onItsWay')}
        nothing={t('today.nothingOnItsWay')}
      >
        {releasing.map(({ project, release }) => (
          <p key={project}>
            {project} <span className="font-mono">{bare(release.version)}</span>
            <span className="block text-dim">{stepOf(t, release)}</span>
          </p>
        ))}
      </Card>
      <Card
        icon={
          bad || cut.length > 0 ? TriangleAlert : askedAt === undefined ? CircleHelp : CircleCheck
        }
        tone={
          bad
            ? 'text-bad'
            : cut.length > 0
              ? 'text-warn'
              : askedAt === undefined
                ? 'text-dim'
                : 'text-good'
        }
        title={
          bad
            ? t('today.red', { count: red.length })
            : cut.length > 0
              ? t('today.cut', { count: cut.length })
              : t(askedAt === undefined ? 'today.unknown' : 'today.green')
        }
        nothing={
          askedAt === undefined
            ? t('today.neverAsked')
            : t('today.askedAt', { time: days.time(askedAt) })
        }
      >
        {[...red, ...cut].map(({ project, checks }) => (
          <p key={project + checks.branch}>
            {project} - {unpassedOf(t, days, checks)}
            {bad && checks.standing === 'cut-short' && `, ${t('today.isCut')}`}
          </p>
        ))}
      </Card>
      <Card
        icon={Gauge}
        tone={most ? 'text-warn' : 'text-dim'}
        title={
          most && most.limit > 0
            ? t('today.gapOf', { count: most.assembled.length, limit: most.limit })
            : t('today.gap')
        }
        nothing={t('today.noGap')}
      >
        {gap.map(({ project, assembled }) => (
          <p key={project}>
            {t('today.assembled', {
              project,
              versions: assembled.map(spoken).join(', '),
              count: assembled.length,
            })}
          </p>
        ))}
      </Card>
      <Card
        icon={CircleCheck}
        tone="text-good"
        title={t('today.wentOut')}
        nothing={t('today.nothingWentOut')}
      >
        {out.map((outing) => (
          <p key={outing.project} className="tabular-nums">
            {outing.project} {outOf(t, outing)}
            <span className="text-dim"> · {days.number(outing.date)}</span>
          </p>
        ))}
      </Card>
    </section>
  )
}

interface CardProps {
  icon: LucideIcon
  tone: string
  title: string
  /** What it says when there is nothing to list. */
  nothing: string
  children: ReactNode[]
}

function Card({ icon: Icon, tone, title, nothing, children }: CardProps) {
  const { t } = useTranslation()
  // One line more is shown rather than counted: the count takes as much room.
  const held = children.length > HELD + 1 ? HELD : children.length
  return (
    <div className="flex min-w-0 flex-col gap-1 rounded-xl border border-line bg-raise px-3 py-2.5 text-xs">
      <h2 className="flex items-center gap-1.5 font-semibold">
        <Icon aria-hidden className={cn('size-3.5 shrink-0', tone)} />
        {title}
      </h2>
      {children.length === 0 && <p className="text-dim">{nothing}</p>}
      {children.slice(0, held)}
      {children.length > held && (
        <p className="text-dim">{t('today.more', { count: children.length - held })}</p>
      )}
    </div>
  )
}
