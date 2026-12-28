import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useLocation } from 'react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Alert } from '@/components/ui/alert'
import { Breadcrumbs } from '@/components/ui/breadcrumbs'
import { Button } from '@/components/ui/button'
import { useCommands } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { Textarea } from '@/components/ui/textarea'
import { useToastManager } from '@/components/ui/toast'
import * as api from '@/lib/api'
import type { Face } from '@/lib/api'
import { useDraft } from '@/lib/drafts'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { Edits } from '@/screens/documents/Edits'
import { textPath } from '@/screens/documents/shelf'

/**
 * A text being edited, with what it said before beside it.
 *
 * What is typed is a draft on this machine until it is kept. An assistant may
 * write the same document meanwhile: its text is never written over unseen, so
 * keeping a draft begun from an older one asks first.
 */
export function Editor({ face, slug }: { face: Face; slug: string }) {
  const { t } = useTranslation()
  const { name: project } = face
  const client = useQueryClient()
  const toasts = useToastManager()
  const forHistory = (useLocation().state as { history?: boolean } | null)?.history === true
  const reading = useQuery(queries.document(project, slug))
  const [draft, setDraft] = useDraft(project, slug)
  const [saved, setSaved] = useState(false)
  const [picked, setPicked] = useState<number | null>(null)

  const keep = useMutation({
    mutationFn: ({ body, over }: { body: string; over: number }) =>
      api.writeDocument(project, slug, body, over),
    onSuccess: async (kept) => {
      if (kept.is === 'written') {
        await client.invalidateQueries({ queryKey: queries.document(project, slug).queryKey })
        setDraft(null)
        setSaved(true)
        setPicked(null)
      }
      // Overtaken: the text it was written over is read, and the page asks.
      void client.invalidateQueries({ queryKey: queries.record().queryKey })
    },
    onError: (cause) =>
      toasts.add({ type: 'error', title: t('documents.notKept'), description: why(cause) }),
  })

  const stored = reading.data
  const changed = draft !== null && draft.body !== stored?.body
  const overtaken = changed && stored !== undefined && draft.over !== stored.edit
  const save = () => {
    if (changed && !overtaken && !keep.isPending) keep.mutate(draft)
  }
  useCommands([
    {
      id: 'document-save',
      label: t('documents.save'),
      group: t('screen.documents'),
      keys: 'Mod+S',
      whileTyping: true,
      run: save,
    },
  ])

  if (stored === undefined)
    return (
      <main aria-busy={reading.isPending} className="grid h-full place-items-center p-8">
        {reading.isError && (
          <EmptyState variant="error" title={t('documents.unread')} body={why(reading.error)} />
        )}
      </main>
    )

  const write = (body: string) => {
    setSaved(false)
    // A draft goes on from the edit it was begun from; back at the text as it
    // is stored there is nothing to keep.
    setDraft(body === stored.body ? null : { body, over: draft?.over ?? stored.edit })
  }
  const place = textPath(project, slug)
  const crumbs = [
    { id: '/documents', label: t('screen.documents') },
    {
      id: `/documents/${encodeURIComponent(project)}`,
      label: face.line ? t('documents.line') : project,
    },
    { id: 'kind', label: t(`documents.kind.${stored.kind}`, stored.kind) },
  ]
  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(0,1fr)_18.75rem]">
      <main className="flex min-h-0 flex-col gap-3 px-5 pt-3 pb-4">
        <Breadcrumbs
          label={t('documents.where')}
          items={crumbs}
          render={({ id }) => <Link to={id} />}
        />
        <header className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <h1 className="min-w-0 text-xl font-semibold">
            <Link to={place} className="rounded-xs hover:underline">
              {stored.title}
            </Link>
          </h1>
          <span role="status" className={changed ? 'text-xs text-warn' : 'text-xs text-dim'}>
            {t(changed ? 'documents.unsaved' : saved ? 'documents.saved' : 'documents.noChanges')}
          </span>
          <span className="ml-auto flex gap-2">
            <Button disabled={!changed} onClick={() => setDraft(null)}>
              {t('documents.discard')}
            </Button>
            <Button
              variant="primary"
              disabled={!changed || overtaken || keep.isPending}
              onClick={save}
            >
              {t('documents.save')}
            </Button>
          </span>
        </header>
        {overtaken && (
          <Alert
            tone="warn"
            role="alert"
            title={t(`documents.overtaken.${stored.written_by ?? 'unknown'}`)}
            action={
              <span className="flex flex-wrap gap-2">
                <Button size="sm" onClick={() => setPicked(stored.edit)}>
                  {t('documents.seeTheirs')}
                </Button>
                <Button
                  size="sm"
                  disabled={keep.isPending}
                  onClick={() => keep.mutate({ body: draft.body, over: stored.edit })}
                >
                  {t('documents.saveOver')}
                </Button>
              </span>
            }
          >
            {t('documents.overtakenIs')}
          </Alert>
        )}
        <Textarea
          aria-label={t('documents.textOf', { title: stored.title })}
          value={draft?.body ?? stored.body}
          onChange={(event) => write(event.target.value)}
          autoFocus={!forHistory}
          spellCheck={false}
          className="min-h-0 flex-1 resize-none p-4 font-mono text-sm font-normal leading-relaxed"
        />
        <p className="text-xs text-faint">{t('documents.keptIn')}</p>
      </main>
      <Edits
        project={project}
        slug={slug}
        picked={picked}
        onPick={setPicked}
        onTake={(body) => write(body)}
      />
    </div>
  )
}
