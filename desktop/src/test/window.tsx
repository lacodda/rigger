import { MemoryRouter } from 'react-router'
import { render } from '@testing-library/react'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { App } from '@/app/App'
import { Providers } from '@/app/Providers'
import type { RecordAt } from '@/lib/api'
import { createQueryClient } from '@/lib/query'
import { Crash } from '@/shell/Crash'

type Answer = (args: Record<string, unknown>) => unknown

const READY: RecordAt = { path: 'C:/data/rigger.db', state: 'ready' }

/** What the backend answers unless a test says otherwise: a record that can be
 *  worked on, and nothing newer than this window. */
const USUAL: Record<string, Answer> = {
  record: () => READY,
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
