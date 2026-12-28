import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { Clock, TriangleAlert } from 'lucide-react'
import { cn } from 'dowel-ui'
import { ProjectMark } from '@/components/ProjectMark'
import type { Row } from '@/lib/api'
import type { Stretch } from '@/lib/api/generated/Stretch'
import { bare, spoken } from '@/lib/versions'
import { calls } from '@/screens/today/digest'

/** A project to a row: what is out, what is being built on its stable line and
 *  beside it, what waits for its release and for the person. */
export function LineTable({ rows }: { rows: Row[] }) {
  const { t } = useTranslation()
  const heads: [key: string, width: string][] = [
    ['product', 'w-[14%]'],
    ['out', 'w-[8%]'],
    ['stable', 'w-[32%]'],
    ['alpha', 'w-[27%]'],
    ['gap', 'w-[8%]'],
    ['waits', 'w-[11%]'],
  ]
  return (
    <table className="w-full table-fixed border-separate border-spacing-0 text-xs">
      <thead>
        <tr>
          {heads.map(([key, width]) => (
            <th
              key={key}
              scope="col"
              className={cn(
                'border-b border-line-2 px-2 py-1 text-left text-2xs font-normal text-faint',
                width,
              )}
            >
              {t(`today.head.${key}`)}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <Line key={row.project} row={row} />
        ))}
      </tbody>
    </table>
  )
}

const CELL = 'border-b border-line px-2 py-1 align-middle break-words'

function Line({ row }: { row: Row }) {
  const { t } = useTranslation()
  const waits = row.assembled.length
  const called = calls(row)
  return (
    <tr className="hover:bg-softer">
      <th scope="row" className={cn(CELL, 'text-left font-normal')}>
        <span className="flex min-h-6 min-w-0 items-center gap-2 font-semibold">
          <ProjectMark project={row.project} size={18} />
          <Link
            to={`/plan/${row.project}`}
            className="min-w-0 rounded-xs hover:underline focus-visible:outline-2 focus-visible:outline-accent"
          >
            {row.project}
          </Link>
        </span>
        {called !== undefined && (
          <Note
            tone={called === 'red' ? 'text-bad' : 'text-warn'}
            className="pl-6.5"
            icon={<TriangleAlert aria-hidden />}
          >
            {t(called === 'red' ? 'today.isRed' : 'today.isCut')}
          </Note>
        )}
      </th>
      <td className={cn(CELL, 'font-mono')}>
        {row.shipped === null ? <Nothing /> : bare(row.shipped.version)}
      </td>
      <td className={CELL}>
        {row.stable === null ? <Nothing>{t('today.noPlan')}</Nothing> : <Bar of={row.stable} />}
        {(row.release !== null || waits > 0) && (
          <Note tone="text-info" icon={<Clock aria-hidden />}>
            {row.release !== null
              ? t('today.goesOut', { version: bare(row.release.version) })
              : t('today.waitsForRelease', {
                  versions: row.assembled.map(spoken).join(', '),
                  count: waits,
                })}
          </Note>
        )}
      </td>
      <td className={CELL}>
        {row.alpha !== null ? (
          <Bar of={row.alpha} />
        ) : (
          <Nothing>
            {row.milestone?.title != null
              ? t('today.nextMilestone', { title: row.milestone.title })
              : t('today.noAlpha')}
          </Nothing>
        )}
      </td>
      <td className={CELL}>
        {waits === 0 ? (
          <span className="font-mono text-faint">0</span>
        ) : (
          <span className="flex flex-wrap items-center gap-x-1.5">
            <Pips done={waits} of={row.gap_limit} tone="warn" />
            <span className="font-mono whitespace-nowrap">
              {row.gap_limit > 0
                ? t('today.ofLimit', { count: waits, limit: row.gap_limit })
                : waits}
            </span>
          </span>
        )}
      </td>
      <td className={CELL}>
        {row.waiting.length === 0 ? (
          <Nothing />
        ) : (
          <span className="flex flex-wrap items-center gap-x-2.5">
            {row.waiting.map((id) => (
              <Link
                key={id}
                to="/inbox"
                state={{ open: id }}
                aria-label={t('today.openWaiting', { id })}
                className="inline-flex min-h-6 items-center rounded-xs font-mono text-accent underline underline-offset-3 hover:text-accent-2 focus-visible:outline-2 focus-visible:outline-accent"
              >
                {id}
              </Link>
            ))}
          </span>
        )}
      </td>
    </tr>
  )
}

/** A version by name and how much of it is done: in themes, and once those are
 *  done, in the conditions a milestone has to meet. */
function Bar({ of: version }: { of: Stretch }) {
  const { t } = useTranslation()
  const { conditions } = version
  const promised = conditions !== null && version.done === version.themes
  const [done, all] = promised ? [conditions.met, conditions.of] : [version.done, version.themes]
  const counted = `${done}/${all}`
  return (
    <span className="flex flex-wrap items-center justify-between gap-x-3">
      <span className="min-w-0 flex-[1_1_150px]">
        <span className="font-mono">{spoken(version.version)}</span>
        {version.title !== null && ` ${t('today.quoted', { title: version.title })}`}
      </span>
      <span className="flex shrink-0 items-center gap-1.5 text-dim">
        <Pips done={done} of={all} />
        <span className="font-mono">{promised ? t('today.conditions', { counted }) : counted}</span>
      </span>
    </span>
  )
}

/** More parts than this are a number, not a picture. */
const PIPS = 14

function Pips({ done, of, tone }: { done: number; of: number; tone?: 'warn' }) {
  if (of > PIPS) return null
  return (
    <span aria-hidden className="flex gap-0.5">
      {Array.from({ length: of }, (_, at) => (
        <i
          key={at}
          className={cn(
            'box-border h-3 rounded-sm border',
            tone === 'warn' ? 'w-2' : 'w-1',
            at >= done
              ? 'border-edge'
              : tone === 'warn'
                ? 'border-warn bg-warn'
                : 'border-dim bg-dim',
          )}
        />
      ))}
    </span>
  )
}

function Nothing({ children = '-' }: { children?: ReactNode }) {
  return <span className="font-sans text-faint">{children}</span>
}

interface NoteProps {
  icon: ReactNode
  tone: string
  className?: string
  children: ReactNode
}

function Note({ icon, tone, className, children }: NoteProps) {
  return (
    <span
      className={cn('flex items-center gap-1 text-2xs font-normal [&>svg]:size-3', tone, className)}
    >
      {icon}
      {children}
    </span>
  )
}
