import { expect, it } from 'vitest'
import { fireEvent, screen, within } from '@testing-library/react'
import type { Lane } from '@/lib/api'
import type { Ahead } from '@/lib/api/generated/Ahead'
import { monthsOf } from '@/screens/calendar/lanes'
import { openWindow } from '@/test/window'

const ahead = (version: string | null, title: string | null, more: Partial<Ahead> = {}): Ahead => ({
  version,
  title,
  stand: 'to-come',
  milestone: false,
  done: 0,
  themes: 4,
  conditions: null,
  held_by: [],
  ...more,
})
const lane = (project: string, more: Partial<Lane> = {}): Lane => ({
  project,
  kind: 'repo',
  weight: 1,
  shipped: { version: 'v0.2.0', title: null, date: '2026-12-01' },
  lately: [],
  release: null,
  checks: [],
  assembled: [],
  gap_limit: 2,
  stable: null,
  alpha: null,
  milestone: null,
  waiting: [],
  moved: true,
  early: null,
  now: [ahead('v0.3.0', 'Second light', { stand: 'building', done: 2 })],
  next: [],
  ...more,
})
const failing = (branch: string, main: boolean) => ({
  standing: 'red' as const,
  branch,
  main,
  commit: 'c0ffee',
  subject: 'feat: draw the header',
  done: 1,
  total: 1,
  unpassed: [],
  red_since: null,
  read_at: '2026-12-22T12:00:00Z',
})
const laneOf = async (project: string) =>
  within((await screen.findByRole('rowheader', { name: new RegExp(project) })).closest('tr')!)

it('draws a project from what went out to what comes last', async () => {
  openWindow('/calendar', {
    calendar: () => [
      lane('sample', {
        early: { version: 'v2.0.0-alpha.1', title: null, date: '2026-12-10', carried: [] },
        assembled: ['v0.3.0'],
        checks: [failing('next', false)],
        waiting: [41, 42],
        now: [
          ahead('v0.3.0', 'Second light', { stand: 'assembled', done: 4, held_by: [41] }),
          ahead('v0.4.0', 'Third light', { stand: 'building', done: 1 }),
          ahead('v2.0.0', 'A window', {
            stand: 'alpha',
            milestone: true,
            done: 4,
            conditions: { met: 1, of: 3 },
          }),
        ],
        next: [
          ahead('v0.5.0', 'Fourth light'),
          ahead('v0.6.0', null),
          ahead(null, 'The second device', { milestone: true, themes: 0 }),
        ],
      }),
    ],
  })
  const row = await laneOf('sample')
  const cards = row.getAllByRole('listitem').map((item) => item.textContent)
  expect(cards).toEqual([
    '0.2.012/01',
    '2.0.0-alpha.112/10',
    '0.3.0“Second light”4/4assembled, waits for its releasewaits for you41',
    '0.4“Third light”1/4',
    'alpha 2milestone “A window”1/3 conditionsits checks are red',
    '“Fourth light”0/4',
    '0.60/4',
    'milestone “The second device”',
  ])
  // What holds no version is said beside the project, and once.
  const head = within(screen.getByRole('rowheader', { name: /sample/ }))
  expect(head.getByRole('link', { name: /42/ })).toBeTruthy()
  expect(head.queryByRole('link', { name: /41/ })).toBeNull()
})

it('folds what did not move this week, and says when something there is red', async () => {
  openWindow('/calendar', {
    calendar: () => [
      lane('sample'),
      lane('widget', { moved: false, checks: [failing('main', true)] }),
      // Nobody committed for a week, and yet its release waits.
      lane('gadget', { moved: false, assembled: ['v0.3.0'] }),
    ],
  })
  await laneOf('sample')
  await laneOf('gadget')
  expect(screen.queryByRole('rowheader', { name: /widget/ })).toBeNull()
  expect(screen.getByText('red among them: widget')).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: /^1 more product, still/ }))
  expect((await laneOf('widget')).getByText('its checks are red')).toBeTruthy()
})

it('shows one project whole, with its releases by months', async () => {
  const went = (version: string, date: string | null, carried: string[] = []) => ({
    version,
    title: null,
    date,
    carried,
  })
  const next = Array.from({ length: 6 }, (_, at) => ahead(`v0.${at + 4}.0`, `Light ${at + 4}`))
  openWindow('/calendar', {
    calendar: () => [lane('sample', { next }), lane('widget')],
    went_out: () => [
      went('v0.2.0', '2026-12-01', ['v0.1.9']),
      went('v0.1.8', '2026-11-20'),
      went('v0.1.7', '2026-10-20'),
      went('v0.1.6', '2026-09-20'),
      went('v0.1.5', null),
    ],
  })
  // The line shows four of what comes next and leads to the rest.
  fireEvent.click((await laneOf('sample')).getByRole('link', { name: 'and 2 more' }))
  const coming = within(await screen.findByRole('region', { name: 'Next, in order' }))
  expect(coming.getAllByRole('listitem')).toHaveLength(6)
  const out = within(screen.getByRole('region', { name: 'Out' }))
  expect((await out.findAllByRole('heading', { level: 3 })).map((one) => one.textContent)).toEqual([
    'December 2026',
    'November 2026',
    'October 2026',
  ])
  expect(out.getByText('with 0.1.9 in it')).toBeTruthy()
  fireEvent.click(out.getByRole('button', { name: '2 earlier releases' }))
  expect(out.getByRole('heading', { name: 'With no day' })).toBeTruthy()
  // Back to the line, and to the project that was read last.
  fireEvent.click(screen.getByRole('radio', { name: 'The line' }))
  await laneOf('widget')
  fireEvent.click(screen.getByRole('radio', { name: 'A project' }))
  expect((await screen.findByRole('combobox', { name: 'Which project' })).textContent).toContain(
    'sample',
  )
})

it('keeps the months in the order the releases came', () => {
  const out = ['2026-12-20', '2026-12-01', '2026-11-30'].map((date, at) => ({
    version: `v0.${3 - at}.0`,
    title: null,
    date,
    carried: [],
  }))
  expect(monthsOf(out).map(({ key, out }) => [key, out.length])).toEqual([
    ['2026-12', 2],
    ['2026-11', 1],
  ])
})
