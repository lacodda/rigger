import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/list-row'
import { ScrollArea } from '@/components/ui/scroll-area'
import { SearchField } from '@/components/ui/search-field'
import type { Face } from '@/lib/api'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { opening } from '@/lib/words'
import { grouped, journalPath, textPath, type Group, type Place } from '@/screens/documents/shelf'

/** With fewer texts than this there is nothing to look for them with. */
const MANY = 15

/** What a project has written down, by kind, with its newest decisions. */
export function ShelfList({ face, place }: { face: Face; place: Place }) {
  const { t } = useTranslation()
  const days = useDays()
  const project = face.name
  const shelf = useQuery(queries.documents(project))
  const [sought, setSought] = useState('')
  const [unfolded, setUnfolded] = useState<Group[]>([])
  const papers = shelf.data?.documents ?? []
  const looking = sought.trim() !== ''
  return (
    <ScrollArea
      render={<nav aria-label={t('documents.texts')} />}
      orientation="vertical"
      className="h-full border-r border-line"
    >
      <div className="flex flex-col gap-3 p-2 pt-3">
        <h2 className="px-2 text-base font-semibold">
          {face.line ? t('documents.line') : project}
        </h2>
        {papers.length > MANY && (
          <SearchField
            value={sought}
            onValueChange={setSought}
            aria-label={t('documents.seek')}
            placeholder={t('documents.seek')}
            clearLabel={t('documents.seekClear')}
            className="mx-1"
          />
        )}
        {shelf.isError && <p className="px-2 text-sm text-bad">{why(shelf.error)}</p>}
        {grouped(papers, sought, unfolded).map(({ group, papers: own, folded }) => {
          const latest = group === 'decisions' && !looking ? (shelf.data?.latest ?? []) : []
          if (own.length === 0 && latest.length === 0) return null
          return (
            <Group key={group} title={t(`documents.kind.${group}`)}>
              {own.map((paper) => (
                <Entry
                  key={paper.slug}
                  to={textPath(project, paper.slug)}
                  open={place.at === 'text' && place.slug === paper.slug}
                >
                  {paper.title}
                </Entry>
              ))}
              {folded > 0 && (
                <li>
                  <Button
                    variant="link"
                    onClick={() => setUnfolded([...unfolded, group])}
                    className="mx-2 my-1 text-xs"
                  >
                    {t('documents.more', { count: folded })}
                  </Button>
                </li>
              )}
              {latest.map((decision) => (
                <Entry
                  key={decision.id}
                  to={journalPath(project, decision.id)}
                  open={place.at === 'journal' && place.decision === decision.id}
                >
                  <span className="font-mono text-xs text-dim">{days.number(decision.date)}</span> ·{' '}
                  {opening(decision.body)}
                </Entry>
              ))}
              {latest.length > 0 && (
                <Entry
                  to={journalPath(project)}
                  open={place.at === 'journal' && place.decision === null}
                >
                  {t('documents.allDecisions', { count: shelf.data?.decisions ?? 0 })}
                </Entry>
              )}
            </Group>
          )
        })}
        {shelf.data !== undefined &&
          (looking
            ? papers.length > 0 &&
              grouped(papers, sought, []).every(({ papers: own }) => own.length === 0) && (
                <p className="px-2 text-sm text-faint">{t('documents.noneFound')}</p>
              )
            : papers.length === 0 &&
              shelf.data.decisions === 0 && (
                <p className="px-2 text-sm text-faint">{t('documents.none')}</p>
              ))}
      </div>
    </ScrollArea>
  )
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h3 className="caption px-2 pb-1">{title}</h3>
      <ul className="flex flex-col gap-0.5">{children}</ul>
    </section>
  )
}

function Entry({ to, open, children }: { to: string; open: boolean; children: ReactNode }) {
  return (
    <li>
      <RowButton render={<Link to={to} />} selected={open} className="px-2 py-1.5">
        <span className="line-clamp-2 font-normal break-words whitespace-normal">{children}</span>
      </RowButton>
    </li>
  )
}
