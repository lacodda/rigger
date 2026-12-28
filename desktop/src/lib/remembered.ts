import { useCallback, useSyncExternalStore } from 'react'

const held = new Map<string, unknown>()
const listeners = new Set<() => void>()

/** What is kept under a key, when anything is. */
export const recall = <T>(key: string): T | undefined => held.get(key) as T | undefined

/** Set what `useRemembered` keeps under a key, from outside of the component
 *  that reads it. */
export function remember(key: string, value: unknown): void {
  if (Object.is(held.get(key), value) && held.has(key)) return
  held.set(key, value)
  for (const tell of listeners) tell()
}

/** As a window just opened has it. */
export function forgetAll(): void {
  held.clear()
  for (const tell of listeners) tell()
}

function listen(tell: () => void): () => void {
  listeners.add(tell)
  return () => listeners.delete(tell)
}

/** State of a screen that outlives it for as long as the window is open: what
 *  was unfolded is unfolded when the person comes back from another screen. */
export function useRemembered<T>(key: string, initial: T): [T, (value: T) => void] {
  const value = useSyncExternalStore(listen, () => (held.has(key) ? (held.get(key) as T) : initial))
  return [value, useCallback((next: T) => remember(key, next), [key])]
}
