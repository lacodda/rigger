import type { Row } from '@/lib/api'
import type { Checks } from '@/lib/api/generated/Checks'
import type { Out } from '@/lib/api/generated/Out'
import type { Release } from '@/lib/api/generated/Release'

/** What went out of one project in the week, the newest version first, and the
 *  day of that one. */
export interface Outing {
  project: string
  date: string
  versions: Out[]
}

/** The rows of the line, by what they have to say this morning. */
export interface Morning {
  releasing: { project: string; release: Release }[]
  red: { project: string; checks: Checks }[]
  /** The versions that wait for their release, the longest queue first. */
  gap: { project: string; assembled: string[]; limit: number }[]
  out: Outing[]
  /** When GitHub was last asked about any of them; nothing when it never was. */
  askedAt: string | undefined
}

export function morningOf(rows: Row[]): Morning {
  return {
    releasing: rows.flatMap(({ project, release }) => (release ? [{ project, release }] : [])),
    red: rows.flatMap(({ project, checks }) =>
      checks?.standing === 'red' ? [{ project, checks }] : [],
    ),
    gap: rows
      .filter((row) => row.assembled.length > 0)
      .map((row) => ({ project: row.project, assembled: row.assembled, limit: row.gap_limit }))
      .sort((a, b) => b.assembled.length - a.assembled.length),
    out: rows
      .flatMap(({ project, lately }): Outing[] =>
        lately[0] === undefined ? [] : [{ project, date: lately[0].date, versions: lately }],
      )
      .sort((a, b) => b.date.localeCompare(a.date)),
    askedAt: rows
      .flatMap(({ checks }) => (checks ? [checks.read_at] : []))
      .sort()
      .at(-1),
  }
}
