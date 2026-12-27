import { useEffect, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { ProductMark } from '@/components/ui/product-mark'
import { prepareRecord, type RecordAt } from '@/lib/api'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { takeOverSplash } from '@/lib/splash'
import { BareTitlebar } from '@/shell/Titlebar'

/**
 * A record that cannot be worked on, and what to do about it. The window never
 * brings an older record up by itself: the command line behind every session
 * refuses it from then on until it is updated too, so that is said first.
 */
export function RecordGate({
  record,
  problem,
}: {
  record: RecordAt | undefined
  problem: Error | null
}) {
  const { t } = useTranslation()
  const client = useQueryClient()
  useEffect(() => takeOverSplash(null), [])

  const prepare = useMutation({
    mutationFn: prepareRecord,
    onSuccess: (ready) => client.setQueryData(queries.record().queryKey, ready),
  })
  const act = (label: string): ReactNode => (
    <Button variant="primary" disabled={prepare.isPending} onClick={() => prepare.mutate()}>
      {label}
    </Button>
  )

  const [title, body, action] =
    record === undefined
      ? [t('record.unread'), why(problem), null]
      : record.state === 'missing'
        ? [t('record.missing'), t('record.missingIs'), act(t('record.make'))]
        : record.state === 'older'
          ? [t('record.older'), t('record.olderIs'), act(t('record.bringUp'))]
          : [t('record.newer'), t('record.newerIs'), null]

  return (
    <div className="flex h-full flex-col bg-bg text-text">
      <BareTitlebar />
      <main className="grid min-h-0 flex-1 place-items-center p-8">
        <div className="flex max-w-120 flex-col items-start gap-3">
          <ProductMark product="rigger" size={48} />
          <h1 className="text-xl font-semibold">{title}</h1>
          <p className="text-dim">{body}</p>
          {record && (
            <p className="font-mono text-xs break-all text-faint select-text">{record.path}</p>
          )}
          {prepare.isError && (
            <p role="alert" className="text-bad">
              {why(prepare.error)}
            </p>
          )}
          <div className="mt-1 flex gap-2">
            {action}
            <Button onClick={() => void client.invalidateQueries(queries.record())}>
              {t('record.again')}
            </Button>
          </div>
        </div>
      </main>
    </div>
  )
}
