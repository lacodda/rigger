import { useState } from 'react'

/** Text the person has written and not kept yet, with the edit it began from. */
export interface Draft {
  body: string
  over: number
}

const keyOf = (project: string, slug: string) => `rigger.draft/${project}/${slug}`

function read(key: string): Draft | null {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(key) ?? 'null')
    const { body, over } = (kept ?? {}) as Partial<Draft>
    return typeof body === 'string' && typeof over === 'number' ? { body, over } : null
  } catch {
    return null
  }
}

/**
 * The unfinished edit of a document. It is on this machine from the first
 * letter, so neither another screen nor a closed window loses it.
 */
export function useDraft(project: string, slug: string) {
  const key = keyOf(project, slug)
  const [draft, setDraft] = useState(() => read(key))
  const keep = (next: Draft | null) => {
    setDraft(next)
    try {
      if (next === null) localStorage.removeItem(key)
      else localStorage.setItem(key, JSON.stringify(next))
    } catch {
      // Storage the machine refuses holds nothing; the page still does.
    }
  }
  return [draft, keep] as const
}
