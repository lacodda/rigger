import { MemoryRouter } from 'react-router'
import { render } from '@testing-library/react'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { App } from '@/app/App'
import { Providers } from '@/app/Providers'
import type { Inbox, RecordAt } from '@/lib/api'
import { createQueryClient } from '@/lib/query'
import { Crash } from '@/shell/Crash'

type Answer = (args: Record<string, unknown>) => unknown

const READY: RecordAt = { path: 'C:/data/rigger.db', state: 'ready' }

const NOTHING_WAITS: Inbox = {
  blocked: [],
  waiting: [],
  put_off: [],
  shared: [],
  asked_by_neighbours: [],
  taken_without_card: null,
  kasl_said: null,
}

/** What the backend answers unless a test says otherwise: a record that can be
 *  worked on, and nothing newer than this window. */
const USUAL: Record<string, Answer> = {
  record: () => READY,
  faces: () => [{ name: 'sample', code: 'sa', accent: null, accent2: null, line: false }],
  inbox: () => NOTHING_WAITS,
  line: () => [],
  next_turns: () => [],
  command_line: () => ({ version: '1.4.0', brings: null }),
  update_channel: () => 'stable',
  new_rigger: () => null,
}

/**
 * The whole window at `path` over a backend that answers `answers`. A command
 * with no answer is refused, so a test never passes over a question it does
 * not know was asked.
 */
export function openWindow(path = '/', answers: Record<string, Answer> = {}) {
  const asked: [command: string, args: Record<string, unknown>][] = []
  mockWindows('main')
  mockIPC(
    (command, args) => {
      const given = (args ?? {}) as Record<string, unknown>
      const answer = answers[command] ?? USUAL[command]
      asked.push([command, given])
      if (answer === undefined) throw { kind: 'refused', said: `nobody answers ${command}` }
      return answer(given)
    },
    { shouldMockEvents: true },
  )
  const view = render(
    <Providers client={createQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Crash>
          <App />
        </Crash>
      </MemoryRouter>
    </Providers>,
  )
  return { ...view, asked, count: (name: string) => asked.filter(([one]) => one === name).length }
}
