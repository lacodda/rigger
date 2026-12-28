import type { Answer, Inbox } from '@/lib/api'

/** The groups of the screen, in its order: what holds a release up, then the
 *  questions by what they ask of the person. */
export const GROUPS = ['holds', 'decide', 'look', 'give', 'check'] as const
export type Group = (typeof GROUPS)[number]

/** One thing that waits, whether it is a question or a blocker. */
export interface Entry {
  id: number
  group: Group
  project: string
  subject: string
  detail: string
  date: string
  options: string[]
  advice: string | null
  opens: string[]
  due: string | null
  overdue: boolean
  /** Where the mockup is, when the question asks about one. */
  url: string | null
  /** The version whose tag it holds. */
  holds: string | null
  /** The projects that ask the same in the same words. */
  askedAlso: string[]
  /** Where the person has to be to answer it. */
  place: string | null
}

/** What stands under one heading: what asks the same of the person, or what
 *  waits for them to be in one place. */
export interface Section {
  key: string
  group: Group
  place: string | null
  entries: Entry[]
}

export function entriesOf(inbox: Inbox): Entry[] {
  const held = inbox.blocked.map((blocker): Entry => ({
    ...blocker,
    group: 'holds',
    options: [],
    advice: null,
    opens: [],
    due: null,
    overdue: false,
    url: null,
    askedAlso: [],
    place: null,
  }))
  const asked = inbox.waiting.map((question): Entry => ({
    ...question,
    group: question.kind,
    holds: null,
    askedAlso:
      inbox.shared
        .find((group) => group.subject === question.subject)
        ?.projects.filter((project) => project !== question.project) ?? [],
  }))
  return sectionsOf([...held, ...asked]).flatMap((section) => section.entries)
}

/** The entries under their headings. What can be answered only in some place
 *  is not in the way of what can be answered here: it comes after. */
export function sectionsOf(entries: Entry[]): Section[] {
  const here = GROUPS.map((group) => ({
    key: group as string,
    group,
    place: null,
    entries: entries.filter((entry) => entry.place === null && entry.group === group),
  }))
  const places = [...new Set(entries.flatMap((entry) => entry.place ?? []))].map((place) => {
    const there = entries.filter((entry) => entry.place === place)
    return { key: `at ${place}`, group: 'check' as const, place, entries: there }
  })
  return [...here, ...places].filter((section) => section.entries.length > 0)
}

/** What a button under an entry says. The words of an option are its author's;
 *  the rest are the window's. */
export type Choice =
  | { does: 'open'; url: string }
  | { does: 'approve' }
  | { does: 'clear' }
  | { does: 'say'; words: string }
  /** `Done` to what was to be given, `Checked` to what was to be tried. */
  | { does: 'done' }

export function choicesOf(entry: Entry): Choice[] {
  if (entry.group === 'holds') return [{ does: 'clear' }]
  const options = entry.options.map((words): Choice => ({ does: 'say', words }))
  if (entry.url !== null) return [{ does: 'open', url: entry.url }, { does: 'approve' }, ...options]
  if (options.length === 0 && (entry.group === 'give' || entry.group === 'check'))
    return [{ does: 'done' }]
  return options
}

/** An answer being made: the choice pressed and the words typed beside it. */
export interface Draft {
  picked: number | null
  words: string
}

/** What a draft says, or none while it says nothing. `done` is the word the
 *  button carries: that is what the person said. */
export function answerOf(entry: Entry, draft: Draft, done: string): Answer | null {
  const choice = draft.picked === null ? undefined : choicesOf(entry)[draft.picked]
  const words = draft.words.trim()
  const beside = (said: string): Answer => ({
    is: 'words',
    words: words === '' ? said : `${said}\n\n${words}`,
  })
  switch (choice?.does) {
    case 'clear':
      return { is: 'cleared' }
    case 'approve':
      return { is: 'approve', words: words === '' ? null : words }
    case 'say':
      return beside(choice.words)
    case 'done':
      return beside(done)
    default:
      return words === '' ? null : { is: 'words', words }
  }
}
