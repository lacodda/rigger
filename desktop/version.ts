import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const manifest = readFileSync(fileURLToPath(new URL('../Cargo.toml', import.meta.url)), 'utf8')

/** The version of the window: the workspace's own, the one number the command
 *  line and the window come out under. A release moves it there alone. */
export const version = /\[workspace\.package\]\s+version = "([^"]+)"/.exec(manifest)?.[1] ?? ''
if (version === '') throw new Error('../Cargo.toml names no version of the workspace')
