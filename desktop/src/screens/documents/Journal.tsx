import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { EmptyState } from '@/components/ui/empty-state'
import { ScrollArea } from '@/components/ui/scroll-area'
import { EventLine } from '@/components/EventLine'
import { Markdown } from '@/components/Markdown'
import type { Found } from '@/lib/api/generated/Found'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { bare } from '@/lib/versions'

/** Every decision of a project by the version it led to, or one of them. */
export function Journal({ project, decision }: { project: string; decision: number | null }) {
  const { t } = useTranslation()
  const days = useDays()
  const journal = useQuery(queries.journal(project))

  const chapters = journal.data?.versions ?? []
  const one =
    decision === null
      ? undefined
      : chapters
          .flatMap(({ themes }) => themes)
          .flatMap(({ decisions }) => decisions)
          .find(({ id }) => id === decision)
  return (
    <ScrollArea render={<main />} orientation="vertical" className="h-full">
      <article className="max-w-3xl px-6 pt-4 pb-16">
        {journal.isError && (
          <EmptyState variant="error" title={t('documents.unread')} body={why(journal.error)} />
        )}
        {journal.data !== undefined && decision !== null && <One decision={one} />}
        {journal.data !== undefined && decision === null && (
          <>
            <h1 className="text-xl font-semibold">{t('documents.journal')}</h1>
            <p className="mt-1 text-xs text-faint">{t('documents.journalIs')}</p>
            {chapters.map(({ version, themes }) => (
              <section
                key={version?.name ?? ''}
                aria-label={version?.name ?? t('documents.noVersion')}
                className="mt-6 border-t border-line pt-3"
              >
                <h2 className="flex flex-wrap items-baseline gap-x-2 text-base font-semibold">
                  {version === null ? (
                    t('documents.noVersion')
                  ) : (
                    <>
                      <span className="font-mono">{bare(version.name)}</span>
                      {version.title !== null && t('today.quoted', { title: version.title })}
                      <span className="text-xs font-normal text-faint">
                        {version.shipped_at === null
                          ? t('plan.stand.building')
                          : days.short(version.shipped_at)}
                      </span>
                    </>
                  )}
                </h2>
                {themes.map(({ theme, decisions }) => (
                  <div key={theme ?? ''}>
                    {theme !== null && (
                      <h3 className="mt-2 text-sm font-semibold text-dim">{theme}</h3>
                    )}
                    <ul className="flex flex-col">
                      {decisions.map((event) => (
                        <EventLine key={event.id} event={event} kind={false} />
                      ))}
                    </ul>
                  </div>
                ))}
              </section>
            ))}
          </>
        )}
      </article>
    </ScrollArea>
  )
}

function One({ decision }: { decision: Found | undefined }) {
  const { t } = useTranslation()
  const days = useDays()
  if (decision === undefined) return <EmptyState title={t('documents.noDecision')} />
  return (
    <>
      <h1 className="text-xl font-semibold">
        {t('documents.decisionOf', { day: days.short(decision.date) })}
      </h1>
      <p className="mt-1 font-mono text-xs text-faint select-text">{decision.id}</p>
      <Markdown body={decision.body} className="mt-4 select-text" />
    </>
  )
}
