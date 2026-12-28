import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import '@/i18n'
import type { Edit, Journal, Kept, Reading, Shelf, Whole } from '@/lib/api'
import type { Paper } from '@/lib/api/generated/Paper'
import { outline, untitled } from '@/screens/documents/outline'
import { grouped, placeOf } from '@/screens/documents/shelf'
import { openWindow } from '@/test/window'

const paper = (slug: string, kind: string, title: string): Paper => ({
  slug,
  kind,
  title,
  updated_at: '2026-10-02T10:00:00Z',
})

const SHELF: Shelf = {
  documents: [paper('rules', 'rituals', 'How the work is done'), paper('vision', 'vision', 'Why')],
  latest: [
    {
      id: 71,
      date: '2026-10-03',
      kind: 'decision',
      body: 'One lamp for the whole room: two blind.',
      project: 'sample',
    },
  ] as Shelf['latest'],
  decisions: 4,
}

const BODY =
  '# How the work is done\n\n## Order\n\nLight first.\n\n### Detail\n\nThen glass.\n\n## End\n\nDark.\n'

const READING: Reading = {
  slug: 'rules',
  kind: 'rituals',
  title: 'How the work is done',
  body: BODY,
  created_at: '2026-10-01T10:00:00Z',
  updated_at: '2026-10-02T10:00:00Z',
  written_by: 'assistant',
  edit: 2,
}

const edit = (number: number, more: Partial<Edit> = {}): Edit => ({
  number,
  at: '2026-10-02T10:00:00Z',
  by: 'assistant',
  title: 'How the work is done',
  renamed: false,
  sections: ['Order'],
  added: 1,
  removed: 1,
  ...more,
})

const whole = (number: number): Whole => ({
  ...edit(number),
  body: number === 1 ? 'The first text.\n' : BODY,
  changes:
    number === 1
      ? []
      : [
          {
            heading: 'Order',
            lines: [
              { how: 'removed', text: 'Glass first.' },
              { how: 'added', text: 'Light first.' },
            ],
          },
        ],
})

const answers = {
  documents: () => SHELF,
  document: () => READING,
  edits: () => [edit(2), edit(1, { by: null, sections: [], removed: 0 })],
  edit: ({ number }: Record<string, unknown>) => whole(number as number),
}

const AT = '/documents/sample/text/rules'

beforeEach(() => localStorage.clear())

describe('the shelf of a project', () => {
  it('groups the texts in the order they are read', () => {
    const groups = grouped(SHELF.documents, '', []).filter(({ papers }) => papers.length > 0)
    expect(groups.map(({ group }) => group)).toEqual(['vision', 'rituals'])
  })

  it('folds a long group until something is looked for', () => {
    const many = Array.from({ length: 20 }, (_, n) => paper(`r-${n}`, 'research', `Study ${n}`))
    const research = (sought: string, unfolded: 'research'[] = []) =>
      grouped(many, sought, unfolded).find(({ group }) => group === 'research')
    expect(research('')?.folded).toBe(8)
    expect(research('', ['research'])?.folded).toBe(0)
    expect(research('study 19')?.papers.map(({ slug }) => slug)).toEqual(['r-19'])
  })

  it('reads a place out of the address, whatever the slug holds', () => {
    expect(placeOf('/documents/sample/text/a%2Fb/edit')).toEqual({
      project: 'sample',
      place: { at: 'text', slug: 'a/b', editing: true },
    })
    expect(placeOf('/documents/sample/journal/71').place).toEqual({ at: 'journal', decision: 71 })
  })

  it('leads to the texts and to the newest decisions', async () => {
    openWindow('/documents/sample', answers)
    expect(await screen.findByRole('link', { name: 'How the work is done' })).toBeTruthy()
    expect(screen.getByRole('link', { name: /One lamp for the whole room$/ })).toBeTruthy()
    expect(screen.getByRole('link', { name: 'All decisions: 4' })).toBeTruthy()
  })
})

describe('a text being read', () => {
  it('names the two upper levels of its headings', () => {
    const headings = outline(untitled(BODY, READING.title))
    expect(headings.map(({ at, text }) => [at, text])).toEqual([
      [0, 'Order'],
      [1, 'Detail'],
      [2, 'End'],
    ])
  })

  it('keeps a first heading that says something else', () => {
    expect(untitled('# Light\n\nText', 'Rules')).toBe('# Light\n\nText')
  })

  it('says its title once and who wrote it last', async () => {
    openWindow(AT, answers)
    expect(await screen.findAllByRole('heading', { name: 'How the work is done' })).toHaveLength(1)
    expect(screen.getByText(/last edit: an assistant/)).toBeTruthy()
  })
})

describe('a text being edited', () => {
  const box = () => screen.findByRole<HTMLTextAreaElement>('textbox', { name: /The text of/ })

  it('is kept over the edit it began from', async () => {
    const { asked } = openWindow(`${AT}/edit`, {
      ...answers,
      write_document: (): Kept => ({ is: 'written', edit: 3 }),
    })
    fireEvent.change(await box(), { target: { value: 'New words.\n' } })
    fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() =>
      expect(asked.find(([command]) => command === 'write_document')?.[1]).toEqual({
        project: 'sample',
        slug: 'rules',
        body: 'New words.\n',
        over: 2,
      }),
    )
    expect(await screen.findByText('saved')).toBeTruthy()
  })

  it('outlives the window', async () => {
    const { unmount } = openWindow(`${AT}/edit`, answers)
    fireEvent.change(await box(), { target: { value: 'Half a thought' } })
    unmount()
    openWindow(`${AT}/edit`, answers)
    expect((await box()).value).toBe('Half a thought')
    expect(screen.getByText('there are unsaved changes')).toBeTruthy()
  })

  it('is not put over a text written meanwhile until the owner says so', async () => {
    let newer = false
    const { asked } = openWindow(`${AT}/edit`, {
      ...answers,
      document: () => (newer ? { ...READING, body: 'Theirs.\n', edit: 3 } : READING),
      write_document: ({ over }): Kept =>
        over === 3 ? { is: 'written', edit: 4 } : { is: 'overtaken', by: edit(3) },
    })
    fireEvent.change(await box(), { target: { value: 'Mine.\n' } })
    newer = true
    fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    const warned = await screen.findByRole('alert')
    expect((await box()).value).toBe('Mine.\n')
    fireEvent.click(within(warned).getByRole('button', { name: 'Save over' }))
    await waitFor(() =>
      expect(
        asked.filter(([command]) => command === 'write_document').map(([, { over }]) => over),
      ).toEqual([2, 3]),
    )
  })

  it('shows what an edit changed and takes an older text back', async () => {
    openWindow(`${AT}/edit`, answers)
    expect(await screen.findByText('Glass first.')).toBeTruthy()
    fireEvent.click(await screen.findByRole('button', { name: /The history begins here/ }))
    fireEvent.click(await screen.findByRole('button', { name: 'Take this text back' }))
    expect((await box()).value).toBe('The first text.\n')
  })
})

describe('the journal of decisions', () => {
  const JOURNAL: Journal = {
    project: 'sample',
    versions: [
      {
        version: {
          name: 'v0.2.0',
          title: 'Light',
          status: 'shipped',
          shipped_at: '2026-10-03',
          shipped_ts: null,
        },
        themes: [{ theme: 'Draw the lamp', decisions: SHELF.latest }],
      },
      { version: null, themes: [] },
    ],
  }

  it('is told by version, and one decision is read by itself', async () => {
    openWindow('/documents/sample/journal', { ...answers, journal: () => JOURNAL })
    expect(await screen.findByRole('heading', { name: /0\.2\.0.*Light/ })).toBeTruthy()
    expect(screen.getByRole('heading', { name: 'Draw the lamp' })).toBeTruthy()
    fireEvent.click(screen.getByRole('link', { name: /One lamp for the whole room$/ }))
    expect(await screen.findByRole('heading', { name: /^Decision of/ })).toBeTruthy()
  })
})
