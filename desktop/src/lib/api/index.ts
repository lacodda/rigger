// What the window asks of the backend: one function for each command of
// `src-tauri/src`, and nothing else calls `invoke`. The types are generated
// from the Rust ones.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Answer } from '@/lib/api/generated/Answer'
import type { Edit } from '@/lib/api/generated/Edit'
import type { Channel } from '@/lib/api/generated/Channel'
import type { CommandLine } from '@/lib/api/generated/CommandLine'
import type { Face } from '@/lib/api/generated/Face'
import type { Inbox } from '@/lib/api/generated/Inbox'
import type { Journal } from '@/lib/api/generated/Journal'
import type { Kept } from '@/lib/api/generated/Kept'
import type { Lane } from '@/lib/api/generated/Lane'
import type { NewRigger } from '@/lib/api/generated/NewRigger'
import type { OfTask } from '@/lib/api/generated/OfTask'
import type { Plan } from '@/lib/api/generated/Plan'
import type { Reading } from '@/lib/api/generated/Reading'
import type { RecordAt } from '@/lib/api/generated/RecordAt'
import type { Row } from '@/lib/api/generated/Row'
import type { Shelf } from '@/lib/api/generated/Shelf'
import type { Stood } from '@/lib/api/generated/Stood'
import type { Turn } from '@/lib/api/generated/Turn'
import type { Went } from '@/lib/api/generated/Went'
import type { Whole } from '@/lib/api/generated/Whole'

export type {
  Answer,
  Channel,
  CommandLine,
  Edit,
  Face,
  Inbox,
  Journal,
  Kept,
  Lane,
  NewRigger,
  OfTask,
  Plan,
  Reading,
  RecordAt,
  Row,
  Shelf,
  Stood,
  Turn,
  Went,
  Whole,
}

/** The page has painted: the window can be seen. */
export const showPainted = () => invoke<void>('show_painted')

/** Where the record is, and whether it can be worked on. */
export const record = () => invoke<RecordAt>('record')
/** Make the record, or bring an older one up to this rigger. */
export const prepareRecord = () => invoke<RecordAt>('prepare_record')

/** Somebody wrote in the record: a session, a command, this window. */
export const onRecordChanged = (told: () => void) => listen('record-changed', told)

/** The projects, with the marks they are drawn by. */
export const faces = () => invoke<Face[]>('faces')
/** What waits for the owner. */
export const inbox = () => invoke<Inbox>('inbox')
/** Where every project of the line stands. */
export const line = () => invoke<Row[]>('line')
/** The turns ahead and why. Reads git across the line: seconds, not a blink. */
export const nextTurns = () => invoke<Turn[]>('next_turns')
/** Record what the owner said to a question or a blocker. */
export const answer = (id: number, answer: Answer) => invoke<void>('answer', { id, answer })
/** Put a question off until a day, as `+7d`; `today` has it back. Answers with
 *  the day. */
export const putOff = (id: number, day: string) => invoke<string>('put_off', { id, day })

/** The plan of a project, whole. */
export const plan = (project: string) => invoke<Plan>('plan', { project })
/** Where a line of a plan came from, and what was said on the way. */
export const why = (task: number) => invoke<OfTask>('why', { task })
/** Bring the theme of a line into a version, to a place in it or to its end.
 *  Answers with where it stood; with nothing, for what was outside the plan. */
export const moveTheme = (project: string, line: number, version: string, place: number | null) =>
  invoke<Stood | null>('move_theme', { project, line, version, place })
/** Put a version to a place among its neighbours. Answers with where it stood,
 *  under the number it has now. */
export const moveVersion = (project: string, version: string, place: number) =>
  invoke<Stood>('move_version', { project, version, place })
export const nameVersion = (project: string, version: string, title: string) =>
  invoke<void>('name_version', { project, version, title })
export const meetCondition = (condition: number, met: boolean) =>
  invoke<void>('meet_condition', { condition, met })
/** Put what waits outside the plan to a place among its kind. Answers with the
 *  place it had. */
export const moveLater = (id: number, place: number) => invoke<number>('move_later', { id, place })

/** The texts a project has written down, and its newest decisions. */
export const documents = (project: string) => invoke<Shelf>('documents', { project })
export const document = (project: string, slug: string) =>
  invoke<Reading>('document', { project, slug })
/** The edits of a document, the newest first. */
export const edits = (project: string, slug: string) => invoke<Edit[]>('edits', { project, slug })
/** One edit, with what it changed and the text it left. */
export const edit = (project: string, slug: string, number: number) =>
  invoke<Whole>('edit', { project, slug, number })
/** Keep a text over the edit it began from. */
export const writeDocument = (project: string, slug: string, body: string, over: number) =>
  invoke<Kept>('write_document', { project, slug, body, over })
/** Every decision of a project, by the version it led to. */
export const journal = (project: string) => invoke<Journal>('journal', { project })

/** What a terminal and an assistant get when they say `rigger`. */
export const commandLine = () => invoke<CommandLine>('command_line')
/** Put the one this window carries in its place. */
export const bringCommandLine = () => invoke<CommandLine>('bring_command_line')

export const updateChannel = () => invoke<Channel>('update_channel')
export const setUpdateChannel = (channel: Channel) =>
  invoke<Channel>('set_update_channel', { channel })
/** The newer rigger of the channel; none when this is the newest. */
export const newRigger = () => invoke<NewRigger | null>('new_rigger')
/** Bring it down and install it. This window ends with it. */
export const updateRigger = () => invoke<void>('update_rigger')
export const onUpdateProgress = (told: (share: number) => void) =>
  listen<number>('update-progress', (event) => told(event.payload))

/** The releases of the line, project by project. */
export const calendar = () => invoke<Lane[]>('calendar')
/** Everything that went out of a project, the newest first. */
export const wentOut = (project: string) => invoke<Went[]>('went_out', { project })
