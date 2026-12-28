import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { cn } from 'dowel-ui'
import { ProjectMark } from '@/components/ProjectMark'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { aboutOf, whyOf } from '@/screens/today/words'

/** What the assistant does next and why: in a row where there is room, one
 *  under the other in a column. */
export function Turns({ narrow = false }: { narrow?: boolean }) {
  const { t } = useTranslation()
  const days = useDays()
  const turns = useQuery(queries.turns())
  if (turns.data === undefined)
    return (
      <p role={turns.isError ? 'alert' : 'status'} className="text-sm text-dim">
        {turns.isError ? why(turns.error) : t('today.reading')}
      </p>
    )
  if (turns.data.length === 0) return <p className="text-sm text-dim">{t('today.noTurns')}</p>
  return (
    <ol className={cn(!narrow && 'border-b border-line')}>
      {turns.data.map((turn, at) => (
        <li
          key={turn.project}
          className={cn(
            'grid items-start gap-x-2.5 text-sm',
            narrow
              ? 'grid-cols-[12px_20px_minmax(0,1fr)] pb-2.5'
              : 'grid-cols-[12px_20px_minmax(0,1.3fr)_minmax(0,1fr)] border-t border-line py-1.5',
          )}
        >
          <span className="font-mono text-xs leading-5 text-faint">{at + 1}</span>
          <ProjectMark project={turn.project} />
          <Clamped>
            <b className="font-semibold">{turn.project}</b>{' '}
            <span className="text-dim">- {aboutOf(t, turn)}</span>
          </Clamped>
          <Clamped className={cn('text-xs text-faint', narrow ? 'col-start-3' : 'pt-0.5')}>
            {t('today.whyIs', { why: whyOf(t, days, turn) })}
          </Clamped>
        </li>
      ))}
    </ol>
  )
}

/** Two lines of a text, and the whole of it under the pointer. */
function Clamped({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <span
      className={cn('line-clamp-2 min-w-0', className)}
      onPointerEnter={(event) => {
        const box = event.currentTarget
        box.title = box.scrollHeight > box.clientHeight ? box.innerText : ''
      }}
    >
      {children}
    </span>
  )
}
