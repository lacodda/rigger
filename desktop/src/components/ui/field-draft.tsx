import { useRef, useState, type KeyboardEvent } from 'react'

/*
 * FieldDraft.
 *
 * The rules between a value stored somewhere and the text someone is typing
 * over it, as a pure step and a hook to spread on an input.
 *
 * A field that writes to a database, a file or a server holds two things at
 * once - what is stored and what is in the box - and every product that wrote
 * one by hand broke a different rule between them. kilna broke all of them,
 * one screen at a time, which is why they are written down here:
 *
 * - **Leaving writes only a change.** The Overview wrote on every blur, so
 *   tabbing through twelve fields was twelve operations in the history and
 *   twelve toasts.
 * - **While nobody is typing, the box follows the stored value.** The fields
 *   were uncontrolled, so a value a plugin wrote kept showing the old one -
 *   and the next blur wrote the old one back over it.
 * - **While someone is typing, their words win until they leave.** A refetch
 *   in the middle of a sentence does not take it away from them.
 * - **Escape puts back what is stored and writes nothing.**
 * - **Enter on something unreadable keeps the words and says so.** "1:75" is
 *   a typo one key from right; throwing it away teaches nothing. Leaving the
 *   field with it is different: the box goes back to what is stored, because
 *   a box showing a value that was not saved is a second truth.
 * - **A save that is still on its way keeps the words, and one that failed
 *   keeps them too.** `onCommit` may answer with a promise. While it is out,
 *   a refetch of the old value does not put the old text back under the
 *   reader. If it rejects - the network, a server that fell over - the words
 *   stay in the box, marked as not saved, and the next Enter or leaving
 *   tries them again; throwing away what someone typed because a request
 *   failed is the one thing they cannot undo. A promise of `false` is the
 *   same refusal as a plain `false`: the server said no to the value, so
 *   the box goes back to what is stored.
 *
 * `stepDraft` is the whole of it, pure, so it is tested without a DOM; the
 * hook only wires it to an input. The donor is kilna's `lib/fieldDraft.ts`.
 * InlineField is built on this, and a product's own field can use it directly:
 * spread `useFieldDraft(...)` onto an Input or a Textarea.
 */

export interface DraftState {
  /** What the box shows. */
  draft: string
  /** What is stored, as last seen, in the same spelling the box uses. */
  stored: string
  /** Whether someone is in the field. */
  editing: boolean
  /** Whether the last attempt to commit was refused as unreadable. */
  invalid: boolean
  /** Whether a commit answered with a promise that has not settled. */
  saving: boolean
  /** Whether the last commit failed, with its words still in the box. */
  failed: boolean
}

export type DraftEvent =
  | { type: 'stored'; value: string }
  | { type: 'focus' }
  | { type: 'type'; text: string }
  | { type: 'refuse' }
  | { type: 'escape' }
  | { type: 'leave' }
  /** A commit went out and answered with a promise. */
  | { type: 'pending' }
  /** The promise of the latest commit kept it. */
  | { type: 'saved' }
  /** It answered `false`: the value was refused, and `text` is what was sent. */
  | { type: 'refused'; text: string }
  /** It rejected: nothing was saved, and `text` is what was sent. */
  | { type: 'failed'; text: string }

export function startDraft(stored: string): DraftState {
  return { draft: stored, stored, editing: false, invalid: false, saving: false, failed: false }
}

/** The next state, and the text to write when the event commits one. */
export function stepDraft(state: DraftState, event: DraftEvent): { state: DraftState; commit: string | null } {
  switch (event.type) {
    case 'stored':
      // Mid-sentence, mid-save, or after a save that failed, the words are
      // the reader's: the new stored value is noted and the box is left
      // alone. Otherwise the box takes it at once. A failure is over when the
      // store holds exactly what the box does - a retry from elsewhere landed.
      if (state.editing || state.saving || state.failed) {
        return {
          state: { ...state, stored: event.value, failed: state.failed && event.value !== state.draft },
          commit: null,
        }
      }
      return { state: startDraft(event.value), commit: null }
    case 'focus':
      return { state: { ...state, editing: true }, commit: null }
    case 'type':
      return { state: { ...state, draft: event.text, editing: true, invalid: false, failed: false }, commit: null }
    case 'refuse':
      return { state: { ...state, invalid: true }, commit: null }
    case 'escape':
      return {
        state: { ...state, draft: state.stored, editing: false, invalid: false, failed: false },
        commit: null,
      }
    case 'leave':
      return {
        state: { ...state, editing: false, invalid: false, failed: false },
        commit: state.draft !== state.stored ? state.draft : null,
      }
    case 'pending':
      return { state: { ...state, saving: true }, commit: null }
    case 'saved':
      return { state: { ...state, saving: false }, commit: null }
    case 'refused':
      // Back to what is stored - unless the reader has since moved on: new
      // words of theirs are not the value the server turned down.
      return {
        state:
          !state.editing && state.draft === event.text
            ? { ...state, draft: state.stored, saving: false, failed: false }
            : { ...state, saving: false },
        commit: null,
      }
    case 'failed':
      return { state: { ...state, saving: false, failed: state.draft === event.text }, commit: null }
  }
}

type Editable = HTMLInputElement | HTMLTextAreaElement

export interface FieldDraftOptions {
  /** Keep Enter for new lines, for a Textarea. Otherwise Enter leaves the
   * field, which writes it. */
  multiline?: boolean
  /** Whether the typed text can be written at all. Unreadable text is never
   * handed to `onCommit`: on Enter the field keeps it and is marked invalid,
   * on leaving it goes back to what is stored. */
  readable?: (text: string) => boolean
}

/** What a commit may answer: nothing, `false` to refuse, or a promise of
 * either - which rejects when the value could not be saved at all. */
export type CommitAnswer = boolean | void | Promise<boolean | void>

const isPromise = (answer: CommitAnswer): answer is Promise<boolean | void> =>
  typeof answer === 'object' && answer !== null && typeof answer.then === 'function'

/**
 * An input's props for a stored value - `value`, `aria-invalid`, `aria-busy`,
 * `data-failed` and the handlers, nothing else - to spread onto an Input or a
 * Textarea.
 *
 * `value` is the stored value already spelled as text. `onCommit` receives
 * the typed text when it differs, and may refuse it by returning `false` - a
 * server that said no, a number past the end of the board - and the box goes
 * back to what is stored. It may answer with a promise instead: the box is
 * `aria-busy` while it is out, goes back on a promise of `false`, and on a
 * rejection keeps the words, says `data-failed`, and tries them again on the
 * next Enter or leave.
 */
export function useFieldDraft(
  value: string,
  onCommit: (text: string) => CommitAnswer,
  { multiline = false, readable }: FieldDraftOptions = {},
) {
  const [state, setState] = useState(() => startDraft(value))
  // Which commit is the latest. A slow answer to an older one must not mark
  // a newer attempt saved, refused or failed.
  const latest = useRef(0)

  // The stored value moved underneath - a refetch, a plugin, an undo. Taken in
  // during render, the way a controlled value is, so the first paint after it
  // already shows it.
  if (value !== state.stored) {
    setState(stepDraft(state, { type: 'stored', value }).state)
  }

  const send = (event: DraftEvent) => {
    const next = stepDraft(state, event)
    if (next.commit === null) {
      setState(next.state)
      return
    }
    const text = next.commit
    if (readable !== undefined && !readable(text)) {
      setState(stepDraft(next.state, { type: 'escape' }).state)
      return
    }
    const answer = onCommit(text)
    if (!isPromise(answer)) {
      setState(answer === false ? stepDraft(next.state, { type: 'escape' }).state : next.state)
      return
    }
    const attempt = ++latest.current
    setState(stepDraft(next.state, { type: 'pending' }).state)
    // Settled into whatever the state is by then - the reader may have typed
    // again - and only for the latest attempt.
    const settle = (settled: DraftEvent) => {
      if (attempt === latest.current) setState((current) => stepDraft(current, settled).state)
    }
    answer.then(
      (kept) => settle(kept === false ? { type: 'refused', text } : { type: 'saved' }),
      () => settle({ type: 'failed', text }),
    )
  }

  return {
    value: state.draft,
    'aria-invalid': state.invalid || undefined,
    'aria-busy': state.saving || undefined,
    'data-failed': state.failed ? '' : undefined,
    onFocus: () => send({ type: 'focus' }),
    onChange: (event: { target: { value: string } }) => send({ type: 'type', text: event.target.value }),
    onBlur: () => send({ type: 'leave' }),
    onKeyDown: (event: KeyboardEvent<Editable>) => {
      if (event.key === 'Escape') {
        // Taken here, so a screen-level Escape - closing a panel, a dialog -
        // does not also fire while the field is only putting its text back.
        event.stopPropagation()
        send({ type: 'escape' })
        return
      }
      // Not while an input method is composing: Enter there picks the
      // candidate, and leaving the field would commit half a word.
      if (event.key !== 'Enter' || multiline || event.nativeEvent.isComposing) return
      event.preventDefault()
      if (readable !== undefined && state.draft !== state.stored && !readable(state.draft)) {
        send({ type: 'refuse' })
        return
      }
      event.currentTarget.blur()
    },
  }
}
