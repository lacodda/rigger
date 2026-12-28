import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import { expect, it } from 'vitest'
import '@/i18n'
import { SCREENS } from '@/app/screens'
import { openWindow } from '@/test/window'

const press = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))

it('shows the five screens of the menu once the record can be worked on', async () => {
  openWindow()
  const menu = await screen.findByRole('navigation', { name: 'Screens' })
  for (const name of ['Inbox', 'Today', 'Plan', 'Documents', 'Calendar'])
    expect(within(menu).getByText(name)).toBeTruthy()
})

it('makes a record where there is none, and goes on into the window', async () => {
  const { count } = openWindow('/', {
    record: () => ({ path: 'C:/data/rigger.db', state: 'missing' }),
    prepare_record: () => ({ path: 'C:/data/rigger.db', state: 'ready' }),
  })
  await screen.findByRole('heading', { name: 'Nothing is recorded yet' })
  expect(screen.getByText('C:/data/rigger.db')).toBeTruthy()
  expect(count('prepare_record')).toBe(0)
  press('Make the record')
  await screen.findByRole('navigation', { name: 'Screens' })
})

it('says what bringing an older record up does before it is done', async () => {
  const older = { path: 'rigger.db', state: 'older', record: 47, program: 48 }
  const { count } = openWindow('/', {
    record: () => older,
    prepare_record: () => {
      throw { kind: 'refused', said: 'the backup did not finish' }
    },
  })
  await screen.findByRole('heading', { name: 'An older rigger wrote this record' })
  expect(screen.getByText(/command line on this machine/)).toBeTruthy()
  expect(count('prepare_record')).toBe(0)
  press('Copy it and bring it up')
  expect((await screen.findByRole('alert')).textContent).toBe('the backup did not finish')
})

it('offers a record of a newer rigger nothing but an update of the window', async () => {
  openWindow('/', {
    record: () => ({ path: 'rigger.db', state: 'newer', record: 49, program: 48 }),
  })
  await screen.findByRole('heading', { name: 'A newer rigger wrote this record' })
  expect(screen.queryByRole('button', { name: /bring it up/ })).toBeNull()
  press(/^About rigger/)
  await screen.findByRole('dialog')
})

it('asks again on the channel chosen, and names the newer version beside its own', async () => {
  let channel = 'stable'
  openWindow('/', {
    update_channel: () => channel,
    set_update_channel: (args) => (channel = args.channel as string),
    new_rigger: () =>
      channel === 'alpha'
        ? { version: '9.0.0-alpha.1', notes: '- A window', page: 'https://x', installs: true }
        : null,
  })
  await screen.findByRole('navigation', { name: 'Screens' })
  press(/^About rigger/)
  await screen.findByText('This is the newest version of the channel.')
  await screen.findByRole('radio', { name: 'Stable', checked: true })
  fireEvent.click(screen.getByRole('radio', { name: 'Alpha' }))
  await screen.findByRole('heading', { name: 'Version 9.0.0-alpha.1 is out' })
  expect(screen.getByText('A window')).toBeTruthy()
  expect(screen.getByRole('button', { name: 'Update and restart' })).toBeTruthy()
})

it('says why an update did not come, in the words of the window', async () => {
  openWindow('/', {
    new_rigger: () => {
      throw { kind: 'asked-too-often' }
    },
  })
  await screen.findByRole('navigation', { name: 'Screens' })
  press(/^About rigger/)
  expect((await screen.findByRole('alert')).textContent).toMatch(/no more questions/)
})

it('names the command line beside it, and puts its own there when that is due', async () => {
  let version: string | null = null
  openWindow('/', {
    command_line: () => ({ version, brings: version === null ? '2.0.0' : null }),
    bring_command_line: () => {
      version = '2.0.0'
      return { version, brings: null }
    },
  })
  await screen.findByRole('navigation', { name: 'Screens' })
  press(/^About rigger/)
  await screen.findByText(/^None on this computer/)
  press('Install 2.0.0')
  await screen.findByText(/^2\.0\.0 - what a terminal/)
  expect(screen.queryByRole('button', { name: 'Install 2.0.0' })).toBeNull()
})

it('speaks the language chosen at the foot of the menu', async () => {
  openWindow()
  await screen.findByRole('navigation', { name: 'Screens' })
  // Round the three of them: the system's, English, Russian.
  press('System language')
  press('English')
  await screen.findByRole('navigation', { name: 'Экраны' })
})

it('finds a command by its name and does it', async () => {
  openWindow()
  await screen.findByRole('navigation', { name: 'Screens' })
  press(/^Search and commands/)
  const box = await screen.findByRole('combobox')
  fireEvent.change(box, { target: { value: 'fold' } })
  fireEvent.click(await screen.findByRole('option', { name: /Fold or unfold/ }))
  // Folded to icons, the names stand in their tooltips.
  await waitFor(() => expect(screen.queryByText('Fold the menu')).toBeNull())
})

it('gives every screen a letter of its own', () => {
  const letters = SCREENS.map((one) => one.letter)
  expect(new Set(letters).size).toBe(letters.length)
})
