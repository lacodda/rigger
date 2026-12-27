import { openUrl } from '@tauri-apps/plugin-opener'

/** Open a web address in the browser. Anything that is not one is let be: what
 *  a document links to is not always ours to follow. */
export function openExternal(url: string): void {
  if (/^https?:\/\//i.test(url)) openUrl(url).catch(() => undefined)
}
