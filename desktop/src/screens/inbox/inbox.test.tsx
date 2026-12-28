import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import '@/i18n'
import type { Inbox } from '@/lib/api'
import type { Waiting } from '@/lib/api/generated/Waiting'
import { daysSince } from '@/lib/days'
import { answerOf, choicesOf, entriesOf, sectionsOf } from '@/screens/inbox/entries'
import { openWindow } from '@/test/window'

const question = (id: number, more: Partial<Waiting> = {}): Waiting => ({
  id,
  project: 'sample',
  date: '2026-12-01',
  body: `Question ${id}?`,
  subject: `Question ${id}?`,
  detail: '',
  due: null,
  overdue: false,
  url: null,
  kind: 'decide',
  options: [],
  advice: null,
  opens: [],
  put_off_until: null,
  place: null,
  also_asks: [],
  card: null,
  ...more,
})
const inboxOf = (more: Partial<Inbox> = {}): Inbox => ({
  blocked: [],
  waiting: [],
  put_off: [],
  shared: [],
  asked_by_neighbours: [],
  taken_without_card: null,
  kasl_said: null,
  ...more,
})
const blocker = {
  id: 7,
  project: 'widget',
  date: '2026-12-20',
  days: 7,
  body: 'The key of the registry',
  subject: 'The key of the registry',
  detail: '',
  holds: 'v1.2.0',
}
const press = (key: string, code = key) => fireEvent.keyDown(document.activeElement!, { key, code })
const heading = () => screen.findByRole('heading', { name: 'Inbox' })

/** A window over an inbox an answer takes the entry out of. */
function openInbox(start: Inbox) {
  let inbox = start
  const without = (id: unknown) => ({
    ...inbox,
    blocked: inbox.blocked.filter((one) => one.id !== id),
    waiting: inbox.waiting.filter((one) => one.id !== id),
  })
  return openWindow('/inbox', {
    inbox: () => inbox,
    answer: ({ id }) => {
      inbox = without(id)
      return null
    },
    put_off: ({ id, day }) => {
      const asked = start.waiting.filter((one) => one.id === id)
      inbox =
        day === 'today'
          ? { ...inbox, waiting: [...inbox.waiting, ...asked], put_off: [] }
          : {
              ...without(id),
              put_off: asked.map((one) => ({ ...one, put_off_until: '2027-01-03' })),
            }
      return day === 'today' ? '2026-12-27' : '2027-01-03'
    },
  })
}

it('answers with an option: a key chooses, and Enter records its words', async () => {
  const asked = question(56, { options: ['Live with the warning', 'Buy a signature'] })
  const { asked: calls } = openInbox(inboxOf({ waiting: [asked] }))
  await heading()
  press('2', 'Digit2')
  await screen.findByRole('article', { name: 'Question 56?' })
  // Chosen, and nothing is recorded yet.
  expect(calls.some(([command]) => command === 'answer')).toBe(false)
  press('Enter')
  await screen.findByText('Nothing waits for you')
  const [, args] = calls.find(([command]) => command === 'answer')!
  expect(args).toEqual({ id: 56, answer: { is: 'words', words: 'Buy a signature' } })
})

it('walks the rows by keys on any keyboard layout, and folds the card back', async () => {
  openInbox(inboxOf({ waiting: [question(1), question(2)] }))
  await heading()
  press('о', 'KeyJ')
  expect(document.activeElement?.textContent).toBe('Question 2?')
  press('л', 'KeyK')
  expect(document.activeElement?.textContent).toBe('Question 1?')
  fireEvent.click(screen.getByRole('button', { name: 'Question 1?' }))
  await screen.findByRole('article', { name: 'Question 1?' })
  press('Escape')
  await waitFor(() => expect(screen.queryByRole('article')).toBeNull())
})

it('takes an answer in words, and records nothing while there is none', async () => {
  const { asked, count } = openInbox(inboxOf({ waiting: [question(3)] }))
  await heading()
  fireEvent.click(screen.getByRole('button', { name: 'Answer in words' }))
  const field = await screen.findByRole('textbox', { name: 'Your own answer in one line' })
  fireEvent.keyDown(field, { key: 'Enter' })
  expect(count('answer')).toBe(0)
  fireEvent.change(field, { target: { value: 'On Fridays' } })
  fireEvent.keyDown(field, { key: 'Enter' })
  await screen.findByText('Nothing waits for you')
  expect(asked.find(([command]) => command === 'answer')![1]).toEqual({
    id: 3,
    answer: { is: 'words', words: 'On Fridays' },
  })
})

it('keeps an answer begun, whatever is looked at before it is sent', async () => {
  const { asked } = openInbox(inboxOf({ waiting: [question(1), question(2)] }))
  await heading()
  fireEvent.click(screen.getAllByRole('button', { name: 'Answer in words' })[0]!)
  const words = () => screen.findByRole('textbox')
  // The words go where they were asked for, and are no keys of the screen.
  expect(document.activeElement).toBe(await words())
  fireEvent.change(await words(), { target: { value: 'By the end' } })
  for (const name of ['Today', /^Inbox/]) fireEvent.click(screen.getByRole('link', { name }))
  expect(document.activeElement).toBe(await words())
  expect((await words()) as HTMLInputElement).toHaveProperty('value', 'By the end')
  // Folded, the row says there is an answer to finish.
  press('Escape')
  fireEvent.click(await screen.findByRole('button', { name: 'Finish your answer' }))
  fireEvent.keyDown(await words(), { key: 'Enter' })
  await waitFor(() =>
    expect(asked).toContainEqual(['answer', { id: 1, answer: expect.anything() }]),
  )
  await waitFor(() => expect(screen.queryByText('Finish your answer')).toBeNull())
})

it('puts a question off for a week, and has it back on a word', async () => {
  const { asked } = openInbox(inboxOf({ waiting: [question(4)] }))
  await heading()
  press('s', 'KeyS')
  await screen.findByText('Put off until January 3')
  expect(asked.find(([command]) => command === 'put_off')![1]).toEqual({ id: 4, day: '+7d' })
  fireEvent.click(screen.getAllByRole('button', { name: 'Bring back' })[0]!)
  await screen.findByRole('button', { name: 'Question 4?' })
})

it('puts what holds a release first, and never puts it off', async () => {
  openInbox(inboxOf({ blocked: [blocker], waiting: [question(5)] }))
  await heading()
  const held = await screen.findByRole('region', { name: 'Holds a release' })
  expect(within(held).getByText('holds v1.2.0')).toBeTruthy()
  expect(within(held).queryByRole('button', { name: 'Put off' })).toBeNull()
  expect(screen.getByText(/2 things wait for you/)).toBeTruthy()
})

it('says so when an answer was not recorded, and keeps it', async () => {
  openWindow('/inbox', {
    inbox: () => inboxOf({ waiting: [question(6, { options: ['Yes', 'No'] })] }),
    answer: () => {
      throw { kind: 'refused', said: '[6] is no open question' }
    },
  })
  await heading()
  press('1', 'Digit1')
  await screen.findByRole('article')
  press('Enter')
  await screen.findByText('[6] is no open question')
  expect(screen.getByRole('button', { name: /Yes/, pressed: true })).toBeTruthy()
})

it('keeps what waits for one place together, after what is answered here', async () => {
  const waiting = [
    question(1, { kind: 'check', place: 'desk' }),
    question(2, { kind: 'check' }),
    question(3, { kind: 'give', place: 'phone' }),
    question(4),
    question(5, { place: 'desk' }),
  ]
  expect(entriesOf(inboxOf({ waiting })).map((entry) => entry.id)).toEqual([4, 2, 1, 5, 3])
  expect(sectionsOf(entriesOf(inboxOf({ waiting }))).map((section) => section.place)).toEqual([
    null,
    null,
    'desk',
    'phone',
  ])

  openInbox(inboxOf({ waiting }))
  await heading()
  const desk = await screen.findByRole('region', { name: 'In place: desk' })
  expect(within(desk).getAllByRole('listitem')).toHaveLength(2)
  // The keys go down the screen as it reads.
  press('j')
  press('j')
  expect(document.activeElement?.textContent).toBe('Question 1?')
})

describe('an entry', () => {
  const entry = (more: Partial<Waiting>) => entriesOf(inboxOf({ waiting: [question(9, more)] }))[0]!

  it('offers what fits its kind', () => {
    const does = (more: Partial<Waiting>) => choicesOf(entry(more)).map((choice) => choice.does)
    expect(does({ kind: 'decide' })).toEqual([])
    expect(does({ kind: 'decide', options: ['a', 'b'] })).toEqual(['say', 'say'])
    expect(does({ kind: 'look', url: 'https://x' })).toEqual(['open', 'approve'])
    expect(does({ kind: 'give' })).toEqual(['done'])
    expect(does({ kind: 'check', options: ['It works', 'It does not'] })).toEqual(['say', 'say'])
    expect(choicesOf(entriesOf(inboxOf({ blocked: [blocker] }))[0]!)).toEqual([{ does: 'clear' }])
  })

  it('is answered by its choice and the words beside it', () => {
    const mockup = entry({ kind: 'look', url: 'https://x' })
    expect(answerOf(mockup, { picked: 1, words: ' ' }, 'Seen')).toEqual({
      is: 'approve',
      words: null,
    })
    expect(answerOf(mockup, { picked: 1, words: 'Wider' }, 'Seen')).toEqual({
      is: 'approve',
      words: 'Wider',
    })
    // Looking at it is no answer.
    expect(answerOf(mockup, { picked: 0, words: '' }, 'Seen')).toBeNull()
    expect(answerOf(entry({ kind: 'give' }), { picked: 0, words: 'By post' }, 'Done')).toEqual({
      is: 'words',
      words: 'Done\n\nBy post',
    })
    expect(answerOf(entry({}), { picked: null, words: '' }, 'Yes')).toBeNull()
  })
})

it('counts days by the calendar, whatever the hour', () => {
  vi.setSystemTime(new Date(2026, 11, 27, 0, 5))
  expect(daysSince('2026-12-26')).toBe(1)
  vi.setSystemTime(new Date(2026, 11, 27, 23, 55))
  expect(daysSince('2026-12-26')).toBe(1)
  expect(daysSince('2026-12-27')).toBe(0)
  vi.useRealTimers()
})
