import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { EmptyState } from '@/components/ui/empty-state'
import { ScrollArea } from '@/components/ui/scroll-area'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { Cards } from '@/screens/today/Cards'
import { morningOf } from '@/screens/today/digest'
import { LineTable } from '@/screens/today/LineTable'
import { Turns } from '@/screens/today/Turns'

/** How the line stands this morning, and what the assistants do next. */
export function TodayScreen() {
  const { t } = useTranslation()
  const days = useDays()
  const line = useQuery(queries.line())
  if (line.isPending) return <main aria-busy className="h-full" />
  if (line.data === undefined)
    return (
      <main className="grid h-full place-items-center p-8">
        <EmptyState variant="error" title={t('today.unread')} body={why(line.error)} />
      </main>
    )
  return (
    <ScrollArea render={<main />} orientation="vertical" className="h-full">
      <header className="flex flex-wrap items-baseline gap-x-3 gap-y-1 border-b border-line px-5 pt-3 pb-2.5">
        <h1 className="text-xl font-semibold">{t('screen.today')}</h1>
        <span className="text-sm text-faint">{days.long(new Date())}</span>
      </header>
      {line.data.length === 0 ? (
        <div className="grid place-items-center p-10">
          <EmptyState title={t('today.nobody')} body={t('today.nobodyIs')} />
        </div>
      ) : (
        <div className="flex flex-col gap-4 px-5 pt-3 pb-6">
          <Cards morning={morningOf(line.data)} />
          <Part title={t('today.next')}>
            <Turns />
          </Part>
          <Part title={t('today.line')} hint={t('today.projects', { count: line.data.length })}>
            <LineTable rows={line.data} />
          </Part>
        </div>
      )}
    </ScrollArea>
  )
}

function Part({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h2 className="mb-1.5 flex flex-wrap items-baseline gap-x-3 text-base font-semibold">
        {title}
        {hint !== undefined && <span className="text-xs font-normal text-faint">{hint}</span>}
      </h2>
      {children}
    </section>
  )
}
