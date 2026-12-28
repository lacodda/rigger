// What the window asks of the backend: one function for each command of
// `src-tauri/src`, and nothing else calls `invoke`. The types are generated
// from the Rust ones.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Answer } from '@/lib/api/generated/Answer'
import type { Channel } from '@/lib/api/generated/Channel'
import type { Face } from '@/lib/api/generated/Face'
import type { Inbox } from '@/lib/api/generated/Inbox'
import type { NewRigger } from '@/lib/api/generated/NewRigger'
import type { RecordAt } from '@/lib/api/generated/RecordAt'
import type { Row } from '@/lib/api/generated/Row'
import type { Turn } from '@/lib/api/generated/Turn'

export type { Answer, Channel, Face, Inbox, NewRigger, RecordAt, Row, Turn }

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

export const updateChannel = () => invoke<Channel>('update_channel')
export const setUpdateChannel = (channel: Channel) =>
  invoke<Channel>('set_update_channel', { channel })
/** The newer rigger of the channel; none when this is the newest. */
export const newRigger = () => invoke<NewRigger | null>('new_rigger')
/** Bring it down and install it. This window ends with it. */
export const updateRigger = () => invoke<void>('update_rigger')
export const onUpdateProgress = (told: (share: number) => void) =>
  listen<number>('update-progress', (event) => told(event.payload))
