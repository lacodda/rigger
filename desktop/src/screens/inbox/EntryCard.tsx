import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Check, ChevronRight, ChevronUp, ExternalLink } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Markdown } from '@/components/Markdown'
import { ProjectMark } from '@/components/ProjectMark'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Kbd, keyLabel } from '@/components/ui/kbd'
import { daysSince, useDays } from '@/lib/days'
import { labelOf } from '@/screens/inbox/choice'
import { choicesOf, type Draft, type Entry } from '@/screens/inbox/entries'

interface EntryCardProps {
  entry: Entry
  draft: Draft
  busy: boolean
  /** Whether the draft says something. */
  ready: boolean
  /** Whether it was opened to be answered in words. */
  writing: boolean
  onDraft: (draft: Draft) => void
  onPick: (choice: number) => void
  onSend: () => void
  onLater: () => void
  onFold: () => void
}

/** An entry opened in its place: all it says, and the answer being made. The
 *  answer is written in two steps, a choice and a word to send it: what is
 *  recorded becomes a decision, and there is no taking it back by a press. */
export function EntryCard(props: EntryCardProps) {
  const { entry, draft, busy, ready, writing, onDraft, onPick, onSend, onLater, onFold } = props
  const { t } = useTranslation()
  const days = useDays()
  const card = useRef<HTMLElement>(null)
  const words = useRef<HTMLInputElement>(null)
  // Its keyboard is with the words when they are what it was opened for, or
  // with the card and not one of its buttons: Enter sends the answer,
  // whichever way the choice was made.
  const begins = useRef(writing)
  useEffect(() => {
    const first = (begins.current && words.current) || card.current
    first?.focus({ preventScroll: true })
    card.current?.scrollIntoView?.({ block: 'nearest' })
  }, [])

  const choices = choicesOf(entry)
  const picked = draft.picked === null ? undefined : choices[draft.picked]
  return (
    <article
      ref={card}
      tabIndex={-1}
      aria-label={entry.subject}
      onKeyDown={(event) => {
        // On a button of the card Enter is the button's.
        if (event.key === 'Enter' && event.target === event.currentTarget) onSend()
      }}
      className="mx-3 my-2 flex flex-col gap-3 rounded-lg border border-accent bg-raise p-4 shadow-lift outline-none"
    >
      <div className="flex items-start gap-3">
        <span className="pt-0.5">
          <ProjectMark project={entry.project} />
        </span>
        <div className="min-w-0 flex-1">
          <p className="text-xs text-faint">
            <span className="font-mono">{entry.id}</span> · {entry.project} ·{' '}
            {t('inbox.since', {
              day: days.short(entry.date),
              age: days.age(daysSince(entry.date)),
            })}
            {entry.holds !== null && ` · ${t('inbox.holds', { version: entry.holds })}`}
          </p>
          <h3 className="text-lg font-semibold">{entry.subject}</h3>
        </div>
        <Button variant="icon" size="icon-md" aria-label={t('inbox.fold')} onClick={onFold}>
          <ChevronUp aria-hidden />
        </Button>
      </div>
      {entry.detail !== '' && (
        <div className="rounded-md bg-soft px-3 py-2.5 text-sm text-dim">
          <p className="text-2xs font-semibold text-text">{t('inbox.said')}</p>
          <Markdown body={entry.detail} className="max-w-none text-sm" />
        </div>
      )}
      {choices.length > 0 && (
        <div role="group" aria-label={t('inbox.choices')} className="flex flex-wrap gap-2">
          {choices.map((choice, number) => {
            const on = draft.picked === number
            return (
              <Button
                key={number}
                aria-pressed={choice.does === 'open' ? undefined : on}
                className={cn(
                  'h-auto min-h-10 py-1.5 text-left whitespace-normal text-text',
                  on && 'border-accent bg-accent-soft font-semibold',
                )}
                onClick={() => {
                  card.current?.focus({ preventScroll: true })
                  onPick(number)
                }}
              >
                <Kbd keys={String(number + 1)} />
                {labelOf(t, entry, choice)}
                {on && <Check aria-hidden />}
                {choice.does === 'open' && <ExternalLink aria-hidden className="text-faint" />}
              </Button>
            )
          })}
        </div>
      )}
      {entry.advice !== null && (
        <p className="text-xs text-dim">{t('inbox.advice', { advice: entry.advice })}</p>
      )}
      {entry.askedAlso.length > 0 && (
        <p className="text-xs text-dim">
          {t('inbox.askedAlso', { projects: entry.askedAlso.join(', ') })}
        </p>
      )}
      {entry.opens.length > 0 && (
        <div className="flex flex-col gap-1 text-sm">
          <p className="font-semibold">{t('inbox.opensTitle')}</p>
          <ul className="flex flex-wrap gap-x-5 gap-y-1">
            {entry.opens.map((one) => (
              <li key={one} className="flex items-center gap-1.5">
                <ChevronRight aria-hidden className="size-3.5 shrink-0 text-faint" />
                {one}
              </li>
            ))}
          </ul>
        </div>
      )}
      {entry.group !== 'holds' && (
        <Input
          ref={words}
          aria-label={t('inbox.own')}
          placeholder={t(picked === undefined ? 'inbox.own' : 'inbox.beside')}
          value={draft.words}
          onChange={(event) => onDraft({ ...draft, words: event.target.value })}
          onKeyDown={(event) => {
            // The Enter that ends a composed word is the keyboard's own.
            if (event.key === 'Enter' && !event.nativeEvent.isComposing) onSend()
          }}
        />
      )}
      <div className="flex flex-wrap items-center gap-2 border-t border-line pt-3">
        <Button
          variant="primary"
          disabled={!ready || busy}
          disabledReason={ready ? undefined : t('inbox.empty')}
          onClick={onSend}
        >
          {picked === undefined || picked.does === 'open'
            ? t('inbox.send')
            : labelOf(t, entry, picked)}
          <Kbd className="border-current bg-transparent text-on-accent">{keyLabel('Enter')}</Kbd>
        </Button>
        {entry.group !== 'holds' && (
          <Button onClick={onLater} disabled={busy}>
            {t('inbox.later')}
            <Kbd keys="S" />
          </Button>
        )}
        <span className="ml-auto text-xs text-faint">
          {t(`inbox.becomes.${entry.group === 'holds' ? 'holds' : 'question'}`)}
        </span>
      </div>
    </article>
  )
}
