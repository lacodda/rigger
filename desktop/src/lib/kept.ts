import { useSyncExternalStore } from 'react'

/**
 * One choice of the person at this screen, kept on this machine and read by
 * every place that shows or changes it: the menu folded, the language. Each
 * place keeping a copy of its own would leave the others showing the old one.
 *
 * A value that is none of `values` - from another version, or typed by hand -
 * is the first of them.
 */
export interface Kept<T extends string> {
  read: () => T
  keep: (value: T) => void
  use: () => T
}

export function kept<T extends string>(key: string, values: readonly [T, ...T[]]): Kept<T> {
  const changed = `kept:${key}`
  // Storage the machine refuses is not an error: the choice holds for as long
  // as the window is open.
  let held: T | null = null

  const read = (): T => {
    if (held !== null) return held
    try {
      const raw = localStorage.getItem(key)
      return values.find((value) => value === raw) ?? values[0]
    } catch {
      return values[0]
    }
  }

  const keep = (value: T) => {
    try {
      localStorage.setItem(key, value)
      held = null
    } catch {
      held = value
    }
    window.dispatchEvent(new Event(changed))
  }

  const subscribe = (onChange: () => void) => {
    window.addEventListener(changed, onChange)
    return () => window.removeEventListener(changed, onChange)
  }

  return { read, keep, use: () => useSyncExternalStore(subscribe, read) }
}

/** The value after `current`, for a button that goes round them all. */
export function after<T>(values: readonly T[], current: T): T {
  return values[(values.indexOf(current) + 1) % values.length] ?? current
}
