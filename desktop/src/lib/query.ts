import { focusManager, QueryClient, queryOptions } from '@tanstack/react-query'
import * as api from '@/lib/api'

/** A client with the window's defaults: one for the window, a fresh one for
 *  every test. */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        // The record is written by others all the time - the command line and
        // the assistant's sessions - so what is shown is asked for again
        // whenever the person comes back to the window.
        staleTime: 0,
        refetchOnWindowFocus: true,
        // A refusal says something now, not after three silent tries.
        retry: false,
      },
      mutations: { retry: false },
    },
  })
}

// Coming back to a window is its focus: switching to another program leaves a
// desktop window visible, and `visibilitychange` is never sent.
focusManager.setEventListener((handleFocus) => {
  const focused = () => handleFocus(true)
  const blurred = () => handleFocus(false)
  window.addEventListener('focus', focused)
  window.addEventListener('blur', blurred)
  return () => {
    window.removeEventListener('focus', focused)
    window.removeEventListener('blur', blurred)
  }
})

/** Every question the window asks, with the key its answer is kept under. */
export const queries = {
  /** Whatever is read of the record is kept under `record`: one word asks for
   *  all of it again when somebody writes there. */
  record: () => queryOptions({ queryKey: ['record'], queryFn: api.record }),
  faces: () => queryOptions({ queryKey: ['record', 'faces'], queryFn: api.faces }),
  inbox: () => queryOptions({ queryKey: ['record', 'inbox'], queryFn: api.inbox }),
  line: () => queryOptions({ queryKey: ['record', 'line'], queryFn: api.line }),
  plan: (project: string) =>
    queryOptions({ queryKey: ['record', 'plan', project], queryFn: () => api.plan(project) }),
  why: (task: number) =>
    queryOptions({ queryKey: ['record', 'why', task], queryFn: () => api.why(task) }),
  documents: (project: string) =>
    queryOptions({
      queryKey: ['record', 'documents', project],
      queryFn: () => api.documents(project),
    }),
  document: (project: string, slug: string) =>
    queryOptions({
      queryKey: ['record', 'document', project, slug],
      queryFn: () => api.document(project, slug),
    }),
  edits: (project: string, slug: string) =>
    queryOptions({
      queryKey: ['record', 'edits', project, slug],
      queryFn: () => api.edits(project, slug),
    }),
  /** What an edit did never changes. */
  edit: (project: string, slug: string, number: number) =>
    queryOptions({
      queryKey: ['edit', project, slug, number],
      queryFn: () => api.edit(project, slug, number),
      staleTime: Infinity,
    }),
  journal: (project: string) =>
    queryOptions({
      queryKey: ['record', 'journal', project],
      queryFn: () => api.journal(project),
    }),
  calendar: () => queryOptions({ queryKey: ['record', 'calendar'], queryFn: api.calendar }),
  wentOut: (project: string) =>
    queryOptions({
      queryKey: ['record', 'went-out', project],
      queryFn: () => api.wentOut(project),
    }),
  /** Reads git in every project, so it is not asked for again with each word
   *  somebody writes in the record: now and then, and on coming back. */
  turns: () =>
    queryOptions({
      queryKey: ['turns'],
      queryFn: api.nextTurns,
      staleTime: 30_000,
      refetchInterval: 120_000,
    }),
  commandLine: () => queryOptions({ queryKey: ['command-line'], queryFn: api.commandLine }),
  channel: () => queryOptions({ queryKey: ['channel'], queryFn: api.updateChannel }),
  /** Asked of GitHub: once a window and by a press, not on every focus. */
  update: () =>
    queryOptions({
      queryKey: ['update'],
      queryFn: api.newRigger,
      staleTime: Infinity,
      refetchOnWindowFocus: false,
    }),
}
