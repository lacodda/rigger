import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { FileText, TriangleAlert } from 'lucide-react'
import { cn } from 'dowel-ui'
import { ScrollArea } from '@/components/ui/scroll-area'
import { ProjectMark } from '@/components/ProjectMark'
import type { Row } from '@/lib/api'
import { calls } from '@/screens/today/digest'

/** The projects, each with the versions that wait for their release. */
export function ProjectList({ rows, current }: { rows: Row[]; current: string }) {
  const { t } = useTranslation()
  return (
    <ScrollArea
      render={<nav aria-label={t('plan.projects')} />}
      orientation="vertical"
      className="h-full border-r border-line"
    >
      <ul className="flex flex-col gap-0.5 p-2">
        {rows.map((row) => {
          const called = calls(row)
          return (
            <li key={row.project}>
              <Link
                to={`/plan/${row.project}`}
                title={row.project}
                aria-current={row.project === current ? 'page' : undefined}
                className={cn(
                  'flex h-9 items-center gap-2.5 rounded-md px-2 text-sm hover:bg-softer',
                  'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent',
                  'aria-[current]:bg-accent-soft aria-[current]:font-semibold',
                )}
              >
                <ProjectMark project={row.project} size={18} />
                <span className="hidden min-w-0 flex-1 truncate lg:block">{row.project}</span>
                {called !== undefined && (
                  <TriangleAlert
                    aria-label={t(called === 'red' ? 'today.isRed' : 'today.isCut')}
                    className={cn(
                      'hidden size-3.5 shrink-0 lg:block',
                      called === 'red' ? 'text-bad' : 'text-warn',
                    )}
                  />
                )}
                {row.kind === 'folder' ? (
                  <FileText aria-hidden className="hidden size-3.5 shrink-0 text-faint lg:block" />
                ) : (
                  <Gap waits={row.assembled.length} limit={row.gap_limit} />
                )}
              </Link>
            </li>
          )
        })}
      </ul>
    </ScrollArea>
  )
}

function Gap({ waits, limit }: { waits: number; limit: number }) {
  const { t } = useTranslation()
  if (limit === 0) return null
  return (
    <span
      role="img"
      aria-label={t('plan.gap', { count: waits, limit })}
      className="hidden shrink-0 gap-1 lg:flex"
    >
      {Array.from({ length: limit }, (_, at) => (
        <i
          key={at}
          className={cn(
            'size-1.5 rounded-full border',
            at < waits ? 'border-text bg-text' : 'border-edge',
          )}
        />
      ))}
    </span>
  )
}
