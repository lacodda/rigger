// What the window asks of the backend: one function for each command of
// `src-tauri/src`, and nothing else calls `invoke`. The types are generated
// from the Rust ones.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Channel } from '@/lib/api/generated/Channel'
import type { NewRigger } from '@/lib/api/generated/NewRigger'
import type { RecordAt } from '@/lib/api/generated/RecordAt'

export type { Channel, NewRigger, RecordAt }

/** The page has painted: the window can be seen. */
export const showPainted = () => invoke<void>('show_painted')

/** Where the record is, and whether it can be worked on. */
export const record = () => invoke<RecordAt>('record')
/** Make the record, or bring an older one up to this rigger. */
export const prepareRecord = () => invoke<RecordAt>('prepare_record')

export const updateChannel = () => invoke<Channel>('update_channel')
export const setUpdateChannel = (channel: Channel) =>
  invoke<Channel>('set_update_channel', { channel })
/** The newer rigger of the channel; none when this is the newest. */
export const newRigger = () => invoke<NewRigger | null>('new_rigger')
/** Bring it down and install it. This window ends with it. */
export const updateRigger = () => invoke<void>('update_rigger')
export const onUpdateProgress = (told: (share: number) => void) =>
  listen<number>('update-progress', (event) => told(event.payload))
