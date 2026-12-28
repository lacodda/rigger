import { useLayoutEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ScreenArea } from '@/components/ScreenArea'
import { useLocation } from 'react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Eye, GitFork, Hand, KeyRound, MapPin, OctagonPause, type LucideIcon } from 'lucide-react'
import { useCommands, type Command } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { Kbd } from '@/components/ui/kbd'
import { useToastManager } from '@/components/ui/toast'
import * as api from '@/lib/api'
import { daysSince, useDays } from '@/lib/days'
import { openExternal } from '@/lib/open'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { useRemembered } from '@/lib/remembered'
import { EntryCard } from '@/screens/inbox/EntryCard'
import { EntryRow } from '@/screens/inbox/EntryRow'
import { Quiet } from '@/screens/inbox/Quiet'
import {
  answerOf,
  choicesOf,
  entriesOf,
  sectionsOf,
  type Draft,
  type Entry,
  type Group,
} from '@/screens/inbox/entries'
import { TodayAside } from '@/screens/today/TodayAside'

const ICONS: Record<Group, LucideIcon> = {
  holds: OctagonPause,
  decide: GitFork,
  look: Eye,
  give: KeyRound,
  check: Hand,
}
const NOTHING: Draft = { picked: null, words: '' }
const NO_DRAFTS: Readonly<Record<number, Draft>> = {}
const NOWHERE = { id: 0, place: 0 }

/** What waits for the owner, across the line, answered where it stands. */
export function InboxScreen() {
  const { t } = useTranslation()
  const days = useDays()
  const client = useQueryClient()
  const toasts = useToastManager()
  const inbox = useQuery(queries.inbox())
  const entries = inbox.data === undefined ? [] : entriesOf(inbox.data)

  // What is open here and what is written there are found again after another
  // screen; the words of an answer stay until it is sent.
  const [stand, setStand] = useRemembered('inbox/stand', NOWHERE)
  const [openId, setOpen] = useRemembered<number | undefined>('inbox/open', undefined)
  const [drafts, setDrafts] = useRemembered('inbox/drafts', NO_DRAFTS)
  const [inWords, setInWords] = useState(false)
  const rows = useRef(new Map<number, HTMLElement>())

  // Another screen that names an entry leads to it opened: once, and not again
  // each time the history comes by.
  const { key, state } = useLocation()
  const asked = (state as { open?: number } | null)?.open
  const [followed, setFollowed] = useRemembered('inbox/followed', '')
  useLayoutEffect(() => {
    if (asked === undefined || followed === key) return
    setFollowed(key)
    setStand({ id: asked, place: 0 })
    setOpen(asked)
  }, [asked, followed, key, setFollowed, setOpen, setStand])

  // An entry answered here or anywhere else is gone from the list: the one
  // that stands in its place is the next to look at.
  const found = entries.findIndex((entry) => entry.id === stand.id)
  const place = found >= 0 ? found : Math.min(stand.place, entries.length - 1)
  const at = entries[place]
  const open = entries.find((entry) => entry.id === openId)
  const draft = (open && drafts[open.id]) ?? NOTHING
  const setDraft = (id: number, made: Draft) => setDrafts({ ...drafts, [id]: made })

  const go = (entry: Entry | undefined) => {
    if (entry === undefined) return
    setStand({ id: entry.id, place: entries.indexOf(entry) })
    rows.current.get(entry.id)?.focus()
  }
  const unfold = (entry: Entry, picked: number | null = null, writing = false) => {
    setStand({ id: entry.id, place: entries.indexOf(entry) })
    setOpen(entry.id)
    setInWords(writing)
    setDraft(entry.id, { picked, words: drafts[entry.id]?.words ?? '' })
  }
  const fold = () => setOpen(undefined)

  const failed = (cause: unknown) =>
    toasts.add({ type: 'error', title: t('inbox.notWritten'), description: why(cause) })
  const reread = () => client.invalidateQueries({ queryKey: queries.record().queryKey })

  const answering = useMutation({
    mutationFn: ({ entry, answer }: { entry: Entry; answer: api.Answer }) =>
      api.answer(entry.id, answer),
    onSuccess: (_, { entry }) => {
      toasts.add({
        type: 'success',
        title: t(`inbox.written.${entry.group}`),
        description: entry.subject,
      })
      fold()
      setDraft(entry.id, NOTHING)
      return reread()
    },
    onError: failed,
  })
  const putting = useMutation({
    mutationFn: ({ id, day }: { id: number; day: string }) => api.putOff(id, day),
    onSuccess: (day, { id, day: asked }) => {
      if (asked !== 'today') {
        fold()
        toasts.add({
          title: t('inbox.putOffUntil', { day: days.short(day) }),
          actionProps: {
            children: t('inbox.bringBack'),
            onClick: () => putting.mutate({ id, day: 'today' }),
          },
        })
      }
      return reread()
    },
    onError: failed,
  })
  const busy = answering.isPending || putting.isPending

  const pick = (entry: Entry, number: number) => {
    const choice = choicesOf(entry)[number]
    if (choice?.does === 'open') {
      openExternal(choice.url)
      if (open?.id !== entry.id) unfold(entry)
      return
    }
    if (open?.id !== entry.id) return unfold(entry, number)
    setDraft(entry.id, { ...draft, picked: draft.picked === number ? null : number })
  }
  const answer = open && answerOf(open, draft, t(`inbox.done.${open.group}`))
  const send = () => {
    if (open && answer && !busy) answering.mutate({ entry: open, answer })
  }
  const later = (entry: Entry) => {
    if (!busy && entry.group !== 'holds') putting.mutate({ id: entry.id, day: '+7d' })
  }

  const target = open ?? at
  const group = t('screen.inbox')
  useCommands([
    {
      id: 'inbox-next',
      label: t('inbox.keys.next'),
      group,
      keys: ['J', 'ArrowDown'],
      enabled: open === undefined && entries.length > 0,
      run: () => go(entries[Math.min(place + 1, entries.length - 1)]),
    },
    {
      id: 'inbox-previous',
      label: t('inbox.keys.previous'),
      group,
      keys: ['K', 'ArrowUp'],
      enabled: open === undefined && entries.length > 0,
      run: () => go(entries[Math.max(place - 1, 0)]),
    },
    {
      id: 'inbox-enter',
      label: t('inbox.keys.open'),
      group,
      keys: 'Enter',
      enabled: open === undefined && at !== undefined,
      run: () => at && unfold(at),
    },
    {
      id: 'inbox-fold',
      label: t('inbox.fold'),
      group,
      keys: 'Escape',
      whileTyping: true,
      enabled: open !== undefined,
      run: () => {
        fold()
        // The row the card was comes back, and the keyboard with it.
        requestAnimationFrame(() => open && rows.current.get(open.id)?.focus())
      },
    },
    {
      id: 'inbox-later',
      label: t('inbox.later'),
      group,
      keys: 'S',
      enabled: target !== undefined && target.group !== 'holds',
      run: () => target && later(target),
    },
    ...Array.from({ length: 9 }, (_, number): Command => ({
      id: `inbox-choice-${number + 1}`,
      label: t('inbox.keys.choice', { number: number + 1 }),
      group,
      keys: String(number + 1),
      enabled: target !== undefined && number < choicesOf(target).length,
      offered: false,
      run: () => target && pick(target, number),
    })),
  ])

  if (inbox.isPending) return <main aria-busy className="h-full" />
  if (inbox.data === undefined)
    return (
      <main className="grid h-full place-items-center p-8">
        <EmptyState variant="error" title={t('inbox.unread')} body={why(inbox.error)} />
      </main>
    )

  const oldest = entries.reduce<Entry | undefined>(
    (old, entry) => (old === undefined || entry.date < old.date ? entry : old),
    undefined,
  )
  return (
    <div className="grid h-full min-h-0 xl:grid-cols-[minmax(0,1fr)_320px]">
      <ScreenArea place="inbox">
        <header className="border-b border-line px-5 pt-3 pb-2.5">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <h1 className="text-xl font-semibold">{t('screen.inbox')}</h1>
            <span className="text-sm text-faint">{days.long(new Date())}</span>
            <Hints />
          </div>
          <p className="text-sm text-dim">
            {oldest === undefined
              ? t('inbox.nothingLong')
              : `${t('inbox.waiting', { count: entries.length })} ${t('inbox.oldest', {
                  id: oldest.id,
                  age: days.age(daysSince(oldest.date)),
                })}`}
          </p>
        </header>
        {entries.length === 0 && (
          <div className="grid place-items-center p-10">
            <EmptyState title={t('inbox.nothing')} body={t('inbox.nothingIs')} />
          </div>
        )}
        {sectionsOf(entries).map(({ key, group, place, entries: mine }) => {
          const Icon = place === null ? ICONS[group] : MapPin
          const heading = place === null ? t(`inbox.group.${group}`) : t('inbox.at', { place })
          return (
            <section key={key} aria-label={heading}>
              <h2 className="flex items-center gap-2 border-b border-line px-5 pt-3.5 pb-1.5 text-sm font-semibold">
                <Icon aria-hidden className="size-4 text-dim" />
                {heading}
                <span className="font-mono font-normal text-faint">{mine.length}</span>
                <span className="text-xs font-normal text-faint">
                  {t(place === null ? `inbox.hint.${group}` : 'inbox.hint.at')}
                </span>
              </h2>
              <ul>
                {mine.map((entry) => (
                  <li key={entry.id}>
                    {entry.id === open?.id ? (
                      <EntryCard
                        entry={entry}
                        draft={draft}
                        busy={busy}
                        ready={answer != null}
                        writing={inWords || draft.words !== ''}
                        onDraft={(made) => setDraft(entry.id, made)}
                        onPick={(number) => pick(entry, number)}
                        onSend={send}
                        onLater={() => later(entry)}
                        onFold={fold}
                      />
                    ) : (
                      <EntryRow
                        entry={entry}
                        current={open === undefined && entry.id === at?.id}
                        begun={(drafts[entry.id]?.words ?? '') !== ''}
                        hold={(row) => {
                          if (row === null) rows.current.delete(entry.id)
                          else rows.current.set(entry.id, row)
                        }}
                        onOpen={() => unfold(entry)}
                        onWrite={() => unfold(entry, null, true)}
                        onPick={(number) => pick(entry, number)}
                        onLater={() => later(entry)}
                      />
                    )}
                  </li>
                ))}
              </ul>
            </section>
          )
        })}
        <Quiet inbox={inbox.data} onBack={(id) => putting.mutate({ id, day: 'today' })} />
      </ScreenArea>
      <TodayAside />
    </div>
  )
}

/** The keys of the screen, where they are learned by being seen. */
function Hints() {
  const { t } = useTranslation()
  const hints: [keys: string[], what: string][] = [
    [['J', 'K'], t('inbox.hints.rows')],
    [['Enter'], t('inbox.hints.open')],
    [['1', '2', '3'], t('inbox.hints.answer')],
    [['S'], t('inbox.hints.later')],
  ]
  return (
    <span className="ml-auto hidden gap-3 text-2xs text-faint lg:flex">
      {hints.map(([keys, what]) => (
        <span key={what} className="flex items-center gap-1">
          {keys.map((key) => (
            <Kbd key={key} keys={key} />
          ))}
          {what}
        </span>
      ))}
    </span>
  )
}
