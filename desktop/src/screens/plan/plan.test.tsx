import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import '@/i18n'
import type { OfTask, Plan, Row } from '@/lib/api'
import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Later } from '@/lib/api/generated/Later'
import type { Planned } from '@/lib/api/generated/Planned'
import type { Task } from '@/lib/api/generated/Task'
import { edited } from '@/screens/plan/edits'
import { lineOf, nameOf, stepOf } from '@/screens/plan/plan'
import { openWindow } from '@/test/window'

const task = (id: number, title: string, more: Partial<Task> = {}): Task => ({
  id,
  title,
  status: 'new',
  snoozed_until: null,
  woke: null,
  theme: null,
  ...more,
})
const theme = (id: number, title: string, more: Partial<Task> = {}): InPlan => ({
  theme: null,
  lines: [task(id, title, more)],
})
const planned = (version: string, more: Partial<Planned> = {}): Planned => ({
  version,
  title: null,
  notes: null,
  stand: 'to-come',
  shipped_at: null,
  early: null,
  milestone: null,
  themes: [],
  ...more,
})
const later = (id: number, kind: Later['kind'], title: string, tasks: Task[] = []): Later => ({
  id,
  kind,
  title,
  notes: null,
  promise: null,
  conditions: [],
  done_at: null,
  tasks,
})

const PLAN: Plan = {
  project: 'sample',
  majors: [
    {
      number: 1,
      milestone: null,
      out: ['v1.0.0', 'v1.2.0'],
      versions: [
        planned('v1.3.0', {
          title: 'Second light',
          stand: 'building',
          themes: [
            theme(1, 'Draw the header', { status: 'done' }),
            theme(2, 'Read the page: a paragraph about how it is read'),
            theme(3, 'Turn the page'),
          ],
        }),
        planned('v1.4.0', { title: 'Third light', themes: [theme(4, 'Close the book')] }),
      ],
    },
    {
      number: 2,
      milestone: planned('v2.0.0', {
        title: 'Many books',
        stand: 'alpha',
        early: ['v2.0.0-alpha.1', '2026-12-20'],
        milestone: {
          promise: 'A shelf of them.',
          conditions: [
            { id: 71, text: 'Two books open side by side.', met_at: '2026-12-21T10:00:00Z' },
            { id: 72, text: 'A book survives a crash.', met_at: null },
          ],
        },
        themes: [
          {
            theme: {
              id: 9,
              title: 'The shelf',
              mockup: { state: 'waits', url: 'https://example.com/shelf' },
            },
            lines: [task(5, 'Draw it', { status: 'done' }), task(6, 'Fill it')],
          },
        ],
      }),
      out: null,
      versions: [],
    },
  ],
  later: [
    later(31, 'candidate', 'Books that talk', [task(20, 'Find a voice')]),
    later(32, 'candidate', 'Books that listen'),
    later(33, 'reserve', 'In reserve', [task(21, 'Dust the shelf')]),
    later(34, 'event', 'When paper gets cheap', [task(22, 'Buy paper')]),
  ],
}
const ROW: Row = {
  project: 'sample',
  kind: 'repo',
  weight: 1,
  shipped: { version: 'v1.2.0', title: null, date: '2026-12-01' },
  lately: [],
  release: null,
  checks: [],
  assembled: ['v1.3.0'],
  gap_limit: 2,
  stable: null,
  alpha: null,
  milestone: null,
  waiting: [],
}
const WHY: OfTask = {
  project: 'sample',
  task: {
    id: 2,
    title: 'Read the page',
    status: 'new',
    version: 'v1.3.0',
    theme: null,
    created_at: '2026-12-01T10:00:00Z',
    closed_at: null,
  },
  beside: [],
  named: [],
  about: [
    {
      id: 501,
      project: 'sample',
      kind: 'decision',
      date: '2026-12-22',
      body: 'Pages are read from the left.',
      from_git: false,
      card: null,
      commit_hash: null,
    },
  ],
  meanwhile: [],
  after: null,
}
const answers = {
  line: () => [ROW, { ...ROW, project: 'widget', assembled: [] }],
  plan: ({ project }: Record<string, unknown>) =>
    project === 'sample' ? PLAN : { project, majors: [], later: [] },
  why: () => WHY,
}
const button = (name: RegExp) => screen.findByRole('button', { name })
const asksOf = (asked: [string, Record<string, unknown>][], command: string) =>
  asked.filter(([name]) => name === command).map(([, args]) => args)

describe('a plan', () => {
  it('stands as milestones with the lines that go on from them', async () => {
    openWindow('/plan/sample', answers)
    const first = await screen.findByRole('region', { name: 'Milestone 1' })
    expect(within(first).getByText('1.0.0 - 1.2.0')).toBeTruthy()
    const second = screen.getByRole('region', { name: 'Milestone 2' })
    expect(within(second).getByText('2.0.0-alpha.1')).toBeTruthy()
    expect(within(second).getByText('A shelf of them.')).toBeTruthy()
    expect(within(second).getByText('waits for your word · 1 of 2 lines')).toBeTruthy()
    expect(screen.getByText(/Gap 1 of 2/).parentElement?.textContent).toBe(
      'Gap 1 of 2 - 1.3.0 is assembled',
    )
  })

  it('unfolds what is being built, and the rest when asked, and remembers it', async () => {
    const { unmount } = openWindow('/plan/sample', answers)
    expect(await button(/Turn the page/)).toBeTruthy()
    expect(screen.queryByRole('button', { name: /Close the book/ })).toBeNull()
    fireEvent.click(await button(/Third light.*0 of 1/))
    expect(await button(/Close the book/)).toBeTruthy()
    unmount()
    openWindow('/plan', answers)
    expect(await button(/Close the book/)).toBeTruthy()
    fireEvent.click(await button(/Third light.*0 of 1/))
  })

  it('opens at the project looked at last', async () => {
    openWindow('/plan/widget', answers)
    expect(await screen.findByText('Nothing is planned')).toBeTruthy()
    for (const name of ['Today', 'Plan']) fireEvent.click(screen.getByRole('link', { name }))
    expect(await screen.findByRole('heading', { name: 'The plan of widget' })).toBeTruthy()
  })
})

describe('an edit', () => {
  const versions = (plan: Plan) =>
    plan.majors.flatMap(({ milestone, versions: own }) =>
      (milestone ? [milestone, ...own] : own).map(
        (one) => `${one.version} ${one.title}: ${one.themes.map(lineOf).join(' ')}`,
      ),
    )

  it('puts a theme to its place in its version and in another', () => {
    const within = edited(PLAN, { does: 'theme', line: 3, to: { version: 'v1.3.0', place: 1 } })
    expect(versions(within)[0]).toBe('v1.3.0 Second light: 3 1 2')
    const beyond = edited(PLAN, { does: 'theme', line: 5, to: { version: 'v1.4.0', place: 2 } })
    expect(versions(beyond)).toEqual([
      'v1.3.0 Second light: 1 2 3',
      'v1.4.0 Third light: 4 6',
      'v2.0.0 Many books: ',
    ])
  })

  it('takes a line out of the reserve into a version', () => {
    const taken = edited(PLAN, { does: 'theme', line: 21, to: { version: 'v1.4.0', place: 1 } })
    expect(versions(taken)[1]).toBe('v1.4.0 Third light: 21 4')
    expect(taken.later.find((one) => one.kind === 'reserve')?.tasks).toEqual([])
  })

  it('gives a version moved the number of its new place', () => {
    const moved = edited(PLAN, { does: 'version', version: 'v1.4.0', place: 1 })
    expect(versions(moved).slice(0, 2)).toEqual([
      'v1.3.0 Third light: 4',
      'v1.4.0 Second light: 1 2 3',
    ])
  })

  it('refused by the record is taken back, and says so', async () => {
    openWindow('/plan/sample', {
      ...answers,
      move_theme: () => {
        throw { kind: 'refused', said: 'the book is closed' }
      },
    })
    const second = () => screen.getByRole('region', { name: 'Second light' })
    fireEvent.keyDown(await button(/Turn the page/), { key: 'ArrowDown', altKey: true })
    expect(await screen.findByText('the book is closed')).toBeTruthy()
    await waitFor(() => expect(within(second()).getByText('Turn the page')).toBeTruthy())
  })
})

describe('a theme', () => {
  it('goes to the next version from the edge of its own, and can be had back', async () => {
    const { asked } = openWindow('/plan/sample', {
      ...answers,
      move_theme: () => ({ version: 'v1.3.0', place: 3 }),
    })
    fireEvent.keyDown(await button(/Turn the page/), { key: 'ArrowDown', altKey: true })
    expect(await screen.findByText('Moved to “Third light”')).toBeTruthy()
    // The keyboard goes with it, so the key can be pressed again.
    expect((await button(/Turn the page/)).matches(':focus')).toBe(true)
    fireEvent.click(await button(/Move back/))
    await screen.findByText('Moved to “Third light”')
    expect(asksOf(asked, 'move_theme')).toEqual([
      { project: 'sample', line: 3, version: 'v1.4.0', place: 1 },
      { project: 'sample', line: 3, version: 'v1.3.0', place: 3 },
    ])
  })

  it('says whole what it is and why', async () => {
    const { asked } = openWindow('/plan/sample', answers)
    fireEvent.click(await button(/^To do ?Read the page$/))
    const panel = await screen.findByRole('dialog', { name: 'Read the page' })
    expect(within(panel).getByText(/a paragraph about how it is read/)).toBeTruthy()
    expect(await within(panel).findAllByText('Pages are read from the left.')).toHaveLength(2)
    expect(asksOf(asked, 'why')).toEqual([{ task: 2 }])
  })

  it('in reserve is outside of every version, so no key moves it', async () => {
    const { asked } = openWindow('/plan/sample', answers)
    fireEvent.keyDown(await button(/Dust the shelf/), { key: 'ArrowUp', altKey: true })
    expect(asksOf(asked, 'move_theme')).toEqual([])
  })

  it('steps within a version, over its edges, and not past the plan', () => {
    expect(stepOf(PLAN, 3, -1)).toEqual({ version: 'v1.3.0', place: 2 })
    expect(stepOf(PLAN, 4, -1)).toEqual({ version: 'v1.3.0', place: 4 })
    expect(stepOf(PLAN, 4, 1)).toEqual({ version: 'v2.0.0', place: 1 })
    expect(stepOf(PLAN, 1, -1)).toBeNull()
    expect(stepOf(PLAN, 6, 1)).toBeNull()
  })

  it('is called by its title, or by what its line begins with', () => {
    expect(nameOf(theme(1, 'Read `the page`: a paragraph'))).toBe('Read the page')
    expect(nameOf(theme(1, 'Go: a paragraph about it'))).toBe('Go: a paragraph about it')
    expect(nameOf(theme(1, 'A page (as a book - drawn): read'))).toBe('A page (as a book - drawn)')
    expect(nameOf(PLAN.majors[1]!.milestone!.themes[0]!)).toBe('The shelf')
  })
})

it('ticks a condition, names a version and reorders the milestones in line', async () => {
  const { asked } = openWindow('/plan/sample', {
    ...answers,
    meet_condition: () => null,
    name_version: () => null,
    move_later: () => 1,
    move_version: () => ({ version: 'v1.3.0', place: 1 }),
  })
  fireEvent.click(await screen.findByRole('checkbox', { name: 'A book survives a crash.' }))
  fireEvent.click(screen.getByRole('button', { name: 'Rename Third light' }))
  const title = await screen.findByRole('textbox', { name: 'The title of the version' })
  fireEvent.focus(title)
  fireEvent.change(title, { target: { value: ' Late light ' } })
  fireEvent.keyDown(title, { key: 'Enter' })
  const queue = screen.getByRole('region', { name: 'Milestones in line' })
  fireEvent.keyDown(within(queue).getByText(/Books that listen/), { key: 'ArrowUp', altKey: true })
  fireEvent.keyDown(await button(/Third light.*0 of 1/), { key: 'ArrowUp', altKey: true })
  await screen.findByRole('button', { name: 'Rename Third light' })
  expect(asksOf(asked, 'meet_condition')).toEqual([{ condition: 72, met: true }])
  expect(asksOf(asked, 'name_version')).toEqual([
    { project: 'sample', version: 'v1.4.0', title: 'Late light' },
  ])
  expect(asksOf(asked, 'move_later')).toEqual([{ id: 32, place: 1 }])
  expect(asksOf(asked, 'move_version')).toEqual([
    { project: 'sample', version: 'v1.4.0', place: 1 },
  ])
})
