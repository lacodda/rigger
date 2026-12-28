import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { Undo2 } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/list-row'
import { ScrollArea } from '@/components/ui/scroll-area'
import type { Edit } from '@/lib/api'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { plain } from '@/lib/words'

interface EditsProps {
  project: string
  slug: string
  /** None is the newest. */
  picked: number | null
  onPick: (number: number) => void
  /** Take the text an edit left into the one being written. */
  onTake: (body: string) => void
}

/** Every edit of a text, newest first, and what the one picked changed. */
export function Edits({ project, slug, picked, onPick, onTake }: EditsProps) {
  const { t } = useTranslation()
  const days = useDays()
  const edits = useQuery(queries.edits(project, slug))
  const newest = edits.data?.[0]?.number
  const shown = picked ?? newest
  return (
    <ScrollArea
      render={<aside aria-label={t('documents.edits')} />}
      orientation="vertical"
      className="h-full border-l border-line"
    >
      <div className="flex flex-col gap-3 p-3 pt-4">
        <h2 className="px-2 text-base font-semibold">{t('documents.edits')}</h2>
        {edits.isError && <p className="px-2 text-sm text-bad">{why(edits.error)}</p>}
        <ul className="flex flex-col gap-0.5">
          {edits.data?.map((edit) => (
            <li key={edit.number}>
              <RowButton
                selected={edit.number === shown}
                onClick={() => onPick(edit.number)}
                className="px-2 py-1.5"
              >
                <span className="block text-xs font-normal text-dim">
                  <span className="font-mono">{days.number(new Date(edit.at))}</span>
                  {edit.by !== null && ` · ${t(`documents.by.${edit.by}`)}`}
                </span>
                <span className="line-clamp-2 break-words whitespace-normal">
                  <What edit={edit} />
                </span>
              </RowButton>
            </li>
          ))}
        </ul>
        {shown !== undefined && (
          <Change
            key={shown}
            project={project}
            slug={slug}
            number={shown}
            onTake={shown === newest ? null : onTake}
          />
        )}
      </div>
    </ScrollArea>
  )
}

/** An edit in a line: the sections it touched, for that is what is remembered
 *  of one. */
function What({ edit }: { edit: Edit }) {
  const { t } = useTranslation()
  if (edit.number === 1) return t('documents.first')
  const sections = edit.sections.map((heading) =>
    heading === null ? t('documents.above') : plain(heading),
  )
  if (edit.renamed) sections.unshift(t('documents.renamed', { title: edit.title }))
  return sections.length === 0 ? t('documents.blank') : sections.join(', ')
}

function Change({
  project,
  slug,
  number,
  onTake,
}: {
  project: string
  slug: string
  number: number
  onTake: ((body: string) => void) | null
}) {
  const { t } = useTranslation()
  const edit = useQuery(queries.edit(project, slug, number))
  if (edit.isError) return <p className="px-2 text-sm text-bad">{why(edit.error)}</p>
  if (edit.data === undefined) return null
  const { changes, body } = edit.data
  if (changes.length === 0 && onTake === null) return null
  return (
    <section aria-label={t('documents.changed')} className="border-t border-line px-2 pt-3">
      {onTake !== null && (
        <Button size="sm" onClick={() => onTake(body)} className="mb-3">
          <Undo2 aria-hidden />
          {t('documents.take')}
        </Button>
      )}
      {changes.map((section, at) => (
        <div key={at} className="mb-3">
          <h3 className="pb-1 text-xs text-dim">
            {t('documents.changedIn', {
              section: section.heading === null ? t('documents.above') : plain(section.heading),
            })}
          </h3>
          <ul className="overflow-hidden rounded-md font-mono text-2xs leading-relaxed">
            {section.lines.map((line, index) => (
              <li
                key={index}
                className={cn(
                  'flex gap-2 px-2 py-0.5 break-words whitespace-pre-wrap select-text',
                  line.how === 'added' ? 'bg-good-soft' : 'bg-bad-soft',
                )}
              >
                <span
                  role="img"
                  aria-label={t(`documents.line_${line.how}`)}
                  className={cn('shrink-0', line.how === 'added' ? 'text-good' : 'text-bad')}
                >
                  {line.how === 'added' ? '+' : '-'}
                </span>
                <span className="min-w-0">{line.text}</span>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </section>
  )
}
