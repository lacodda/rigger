import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate } from 'react-router'
import { useQuery } from '@tanstack/react-query'
import { History, Pencil } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useCommands } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { ScrollArea } from '@/components/ui/scroll-area'
import { SectionNav } from '@/components/ui/section-nav'
import { Markdown } from '@/components/Markdown'
import { useDays } from '@/lib/days'
import { useDraft } from '@/lib/drafts'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { outline, untitled } from '@/screens/documents/outline'
import { editPath } from '@/screens/documents/shelf'

/** How far below the top edge a heading is the one being read. */
const READ_AT = 96

/** A text to read, with its headings beside it. */
export function Reader({ project, slug }: { project: string; slug: string }) {
  const { t } = useTranslation()
  const days = useDays()
  const navigate = useNavigate()
  const reading = useQuery(queries.document(project, slug))
  const [draft] = useDraft(project, slug)
  const viewport = useRef<HTMLDivElement>(null)
  const text = useRef<HTMLDivElement>(null)
  const [at, setAt] = useState(0)

  const { body = '', title = '' } = reading.data ?? {}
  const shown = useMemo(() => untitled(body, title), [body, title])
  const headings = useMemo(() => outline(shown), [shown])

  const elements = () => [
    ...(text.current?.querySelectorAll<HTMLElement>(':scope > div > :is(h1,h2,h3,h4,h5,h6)') ?? []),
  ]
  useEffect(() => {
    const scrolled = viewport.current
    if (scrolled === null) return
    const look = () => {
      const top = scrolled.getBoundingClientRect().top + READ_AT
      const last = elements().findLastIndex((heading) => heading.getBoundingClientRect().top <= top)
      setAt(Math.max(last, 0))
    }
    scrolled.addEventListener('scroll', look, { passive: true })
    return () => scrolled.removeEventListener('scroll', look)
  }, [])

  const edit = editPath(project, slug)
  useCommands([
    {
      id: 'document-edit',
      label: t('documents.edit'),
      group: t('screen.documents'),
      keys: 'E',
      run: () => void navigate(edit),
    },
  ])

  // The heading being read may be a lower one than the list has.
  const near = headings.findLast((heading) => heading.at <= at) ?? headings[0]
  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(0,1fr)] 2xl:grid-cols-[minmax(0,1fr)_15rem] xl:grid-cols-[minmax(0,1fr)_13rem]">
      <ScrollArea
        render={<main />}
        orientation="vertical"
        viewportRef={viewport}
        className="h-full"
      >
        <article className="max-w-3xl px-6 pt-4 pb-16">
          {reading.isError && (
            <EmptyState variant="error" title={t('documents.unread')} body={why(reading.error)} />
          )}
          {reading.data !== undefined && (
            <>
              <h1 className="text-xl font-semibold">{reading.data.title}</h1>
              <p className="mt-1 text-xs text-faint">
                {[
                  reading.data.edit > 1 || reading.data.updated_at !== reading.data.created_at
                    ? t('documents.lastEdit', {
                        when: [
                          reading.data.written_by && t(`documents.by.${reading.data.written_by}`),
                          days.short(new Date(reading.data.updated_at)),
                        ]
                          .filter(Boolean)
                          .join(', '),
                      })
                    : null,
                  t('documents.begun', { day: days.short(new Date(reading.data.created_at)) }),
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </p>
              <div className="mt-3 flex flex-wrap items-center gap-2 border-b border-line pb-3">
                <Button variant="primary" render={<Link to={edit} />}>
                  <Pencil aria-hidden />
                  {t(draft === null ? 'documents.edit' : 'documents.editOn')}
                </Button>
                <Button render={<Link to={edit} state={{ history: true }} />}>
                  <History aria-hidden />
                  {t('documents.history')}
                </Button>
                {draft !== null && (
                  <span className="text-xs text-warn">{t('documents.unsaved')}</span>
                )}
              </div>
              <div ref={text} className="pt-4 select-text">
                <Markdown body={shown} />
              </div>
            </>
          )}
        </article>
      </ScrollArea>
      {headings.length > 1 && (
        <ScrollArea
          label={t('documents.sections')}
          orientation="vertical"
          className="hidden h-full xl:block"
        >
          <SectionNav
            label={t('documents.sections')}
            items={headings.map((heading) => ({ id: String(heading.at), label: heading.text }))}
            activeId={near === undefined ? undefined : String(near.at)}
            onSelect={(id) => elements()[Number(id)]?.scrollIntoView({ block: 'start' })}
            className="py-4 pr-3"
          />
        </ScrollArea>
      )}
    </div>
  )
}
