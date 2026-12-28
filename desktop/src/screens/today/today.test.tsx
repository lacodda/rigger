import { fireEvent, screen, within } from '@testing-library/react'
import { expect, it } from 'vitest'
import i18next from 'i18next'
import '@/i18n'
import type { Waiting } from '@/lib/api/generated/Waiting'
import type { Row, Turn } from '@/lib/api'
import type { Checks } from '@/lib/api/generated/Checks'
import { spoken } from '@/lib/versions'
import { openWindow } from '@/test/window'

const row = (project: string, more: Partial<Row> = {}): Row => ({
  project,
  kind: 'repo',
  weight: 1,
  shipped: { version: 'v0.2.0', title: null, date: '2026-12-01' },
  lately: [],
  release: null,
  checks: [],
  assembled: [],
  gap_limit: 2,
  stable: { version: 'v0.3.0', title: 'Second light', done: 2, themes: 7, conditions: null },
  alpha: null,
  milestone: null,
  waiting: [],
  ...more,
})
const checks = (more: Partial<Checks> = {}): Checks => ({
  standing: 'green',
  branch: 'main',
  main: true,
  commit: 'c0ffee',
  subject: 'feat: draw the header',
  done: 5,
  total: 5,
  unpassed: [],
  red_since: null,
  read_at: '2026-12-22T12:00:00Z',
  ...more,
})
const red = checks({
  standing: 'red',
  red_since: '2026-12-07T12:00:00Z',
  unpassed: [{ workflow: 'CI', job: 'macOS', how: 'failed', url: null }],
})
const turn = (project: string, more: Partial<Turn> = {}): Turn => ({
  project,
  kind: 'repo',
  weight: 2,
  reason: 'turn',
  version: 'v0.3.0',
  title: 'Second light',
  assembled: 0,
  gap_limit: 2,
  then: null,
  alpha: null,
  unfinished: null,
  moved: [],
  waited: 3,
  last_turn: '2026-12-20',
  waiting: 0,
  asked: 0,
  refactor: false,
  blockers: [],
  theme: { title: 'A page to read', place: 3, of: 7 },
  ...more,
})
const nothingLeft = {
  changed: 0,
  untracked: 0,
  unpushed: 0,
  operation: null,
  untagged: [],
  assembled: null,
  undelivered: null,
  checks: [],
  sitting: null,
  sitting_live: null,
}
const lineOf = async (project: string) =>
  (await screen.findByRole('rowheader', { name: new RegExp(project) })).closest('tr')!

it('says a version still to come the way people do, and a patch whole', () => {
  expect(['v0.57.0', 'v2.0.0', 'v1.10.0', 'v1.29.1', 'v1.10'].map(spoken)).toEqual([
    '0.57',
    '2.0',
    '1.10',
    '1.29.1',
    '1.10',
  ])
})

it('puts what goes out, what is red, the gap and the week in four cards', async () => {
  const release = { version: 'v0.3.0', step: 'checking', done: 12, total: 20 } as const
  const out = (version: string) => ({ version, title: null, date: '2026-12-21' })
  openWindow('/today', {
    line: () => [
      row('sample', { release, assembled: ['v0.3.0'], checks: [checks({ standing: 'running' })] }),
      row('widget', { checks: [red] }),
      row('gadget', { lately: [out('v1.4.2'), out('v1.4.1'), out('v1.4.0')] }),
    ],
  })
  const cards = within(await screen.findByRole('region', { name: 'At a glance' }))
  expect(cards.getByText('checked before its tag, 12 of 20 checks done')).toBeTruthy()
  expect(cards.getByRole('heading', { name: 'Red: 1' })).toBeTruthy()
  expect(cards.getByText('widget - macOS, since 12/07')).toBeTruthy()
  expect(cards.getByRole('heading', { name: 'Gap 1 of 2' })).toBeTruthy()
  expect(cards.getByText('sample: 0.3 is assembled and not out')).toBeTruthy()
  expect(cards.getByText(/^gadget 3 releases, up to 1.4.2/)).toBeTruthy()
  // The bar over every screen says it too, and leads here.
  expect(screen.getByRole('link', { name: 'Red: 1' }).getAttribute('href')).toBe('/today')
})

it('tells a line that is green from one nobody asked about', async () => {
  const { unmount } = openWindow('/today', { line: () => [row('sample')] })
  expect(await screen.findByText(/GitHub was not asked/)).toBeTruthy()
  expect(screen.queryByText('Nothing is red')).toBeNull()
  unmount()
  openWindow('/today', { line: () => [row('sample', { checks: [checks()] })] })
  expect(await screen.findByText(/^GitHub was asked at/)).toBeTruthy()
  expect(screen.getByText('Nothing is red')).toBeTruthy()
  expect(screen.queryByRole('link', { name: /^Red/ })).toBeNull()
})

it('tells checks GitHub cut short from a branch that is red', async () => {
  const cut = checks({
    standing: 'cut-short',
    branch: 'next',
    main: false,
    unpassed: [{ workflow: 'CI', job: 'macOS', how: 'cancelled', url: null }],
  })
  const { unmount } = openWindow('/today', {
    line: () => [row('sample', { checks: [checks(), cut] })],
  })
  const cards = within(await screen.findByRole('region', { name: 'At a glance' }))
  expect(cards.getByRole('heading', { name: 'Not checked to the end: 1' })).toBeTruthy()
  expect(cards.getByText('sample - next: macOS')).toBeTruthy()
  expect(within(await lineOf('sample')).getByText('not checked to the end')).toBeTruthy()
  // Nothing is broken, so the bar over every screen is quiet.
  expect(screen.queryByRole('link', { name: /^Red/ })).toBeNull()
  unmount()

  openWindow('/today', { line: () => [row('sample', { checks: [red, cut] })] })
  const both = within(await screen.findByRole('region', { name: 'At a glance' }))
  expect(both.getByRole('heading', { name: 'Red: 1' })).toBeTruthy()
  expect(both.getByText('sample - macOS, since 12/07')).toBeTruthy()
  expect(both.getByText('sample - next: macOS, not checked to the end')).toBeTruthy()
  expect(within(await lineOf('sample')).getByText('red')).toBeTruthy()
})

it('names each turn by what it is about, and says why it is next', async () => {
  const moved = [
    { id: 41, head: 'The format moved', since: '2026-12-20', by: null },
    { id: 42, head: 'Another', since: '2026-12-21', by: null },
  ]
  openWindow('/today', {
    line: () => [row('sample')],
    next_turns: () => [
      turn('sample', {
        reason: 'unfinished',
        assembled: 1,
        theme: null,
        unfinished: { ...nothingLeft, assembled: 'v0.3.0', changed: 1, untracked: 1 },
      }),
      turn('widget', { reason: 'moved', moved }),
      turn('gadget', { last_turn: null }),
      turn('acme', {
        reason: 'unfinished',
        unfinished: { ...nothingLeft, checks: ['main is red'] },
      }),
      turn('delta', { version: 'unplanned', title: null, theme: null, waited: 1 }),
    ],
  })
  const next = within(await screen.findByRole('region', { name: /^What the assistant does next/ }))
  await next.findByText('sample')
  expect(next.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
    '1sasample - the release of 0.3.0why: 0.3 is assembled, and its release comes first; 2 files not committed',
    '2wiwidget - “A page to read” (0.3, theme 3 of 7)why: The format moved [41] and 1 more',
    '3gagadget - “A page to read” (0.3, theme 3 of 7)why: it has had no turn yet',
    '4acacme - see to its checkswhy: not every check passed',
    '5dedelta - nothing planned, something unfinishedwhy: its turn: 1 turn since its last, weight 2',
  ])
})

it('gives every project a row, counted in themes and then in conditions', async () => {
  const conditions = { met: 3, of: 4 }
  openWindow('/today', {
    line: () => [
      row('sample', {
        checks: [red],
        alpha: { version: 'v2.0.0', title: 'A window', done: 8, themes: 8, conditions },
      }),
      row('widget', {
        shipped: null,
        stable: null,
        milestone: { version: null, title: 'The second device' },
        assembled: ['v0.3.0', 'v0.4.0'],
      }),
    ],
  })
  const sample = within(await lineOf('sample'))
  expect(sample.getByText('red')).toBeTruthy()
  expect(sample.getByText('0.2.0')).toBeTruthy()
  expect(sample.getByText('2/7')).toBeTruthy()
  expect(sample.getByText('3/4 conditions')).toBeTruthy()
  const widget = within(await lineOf('widget'))
  expect(widget.getByText('nothing planned')).toBeTruthy()
  expect(widget.getByText('none · next is “The second device”')).toBeTruthy()
  expect(widget.getByText('0.3, 0.4 are assembled and wait for their release')).toBeTruthy()
  expect(widget.getByText('2 of 2')).toBeTruthy()
})

it('leads from a number that waits to the question itself, opened', async () => {
  const waiting: Waiting = {
    id: 56,
    project: 'sample',
    date: '2026-12-01',
    body: 'Which day?',
    subject: 'Which day?',
    detail: '',
    due: null,
    overdue: false,
    url: null,
    kind: 'decide',
    options: ['Friday', 'Monday'],
    advice: null,
    opens: [],
    put_off_until: null,
    place: null,
    also_asks: [],
    card: null,
  }
  openWindow('/today', {
    line: () => [row('sample', { waiting: [56] })],
    inbox: () => ({
      blocked: [],
      waiting: [waiting],
      put_off: [],
      shared: [],
      asked_by_neighbours: [],
      taken_without_card: null,
      kasl_said: null,
    }),
  })
  fireEvent.click(await screen.findByRole('link', { name: 'Open 56 in the inbox' }))
  await screen.findByRole('heading', { name: 'Inbox' })
  expect(await screen.findByRole('button', { name: /Record the answer/ })).toBeTruthy()
})

it('says why the line could not be read, and what an empty one waits for', async () => {
  const { unmount } = openWindow('/today', {
    line: () => {
      throw { kind: 'refused', said: 'the record is busy' }
    },
  })
  expect(await screen.findByText('the record is busy')).toBeTruthy()
  unmount()
  openWindow('/today')
  expect(await screen.findByText('No project is recorded yet')).toBeTruthy()
})

it('says the same of the line in Russian', async () => {
  await i18next.changeLanguage('ru')
  try {
    openWindow('/today', {
      line: () => [row('sample', { assembled: ['v0.3.0'] })],
      next_turns: () => [
        turn('sample'),
        turn('widget', {
          reason: 'moved',
          moved: [
            {
              id: 41,
              head: 'gadget broke what it uses: feat!: a new format',
              since: '2026-12-20',
              by: { project: 'gadget', did: 'broke', what: 'feat!: a new format' },
            },
          ],
        }),
      ],
    })
    expect(await screen.findByText('sample: 0.3 собрана, не вышла')).toBeTruthy()
    expect(await screen.findAllByText(/тема «A page to read» \(0.3, 3-я из 7\)/)).toHaveLength(2)
    expect(screen.getByText('почему: его очередь: прошло 3 хода, вес 2')).toBeTruthy()
    // What a neighbour did is said in the window's language, not the record's.
    expect(
      screen.getByText('почему: gadget поменял то, чем он пользуется: feat!: a new format [41]'),
    ).toBeTruthy()
  } finally {
    await i18next.changeLanguage('en')
  }
})
