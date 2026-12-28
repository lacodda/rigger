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

/** A branch of a project, as its checks have it. */
export interface Branch {
  project: string
  checks: Checks
}

/** The rows of the line, by what they have to say this morning. */
export interface Morning {
  releasing: { project: string; release: Release }[]
  /** The branches that are red, then those whose checks GitHub cut short: both
   *  are somebody's work, and only the first is something broken. */
  red: Branch[]
  cut: Branch[]
  /** The versions that wait for their release, the longest queue first. */
  gap: { project: string; assembled: string[]; limit: number }[]
  out: Outing[]
  /** When GitHub was last asked about any of them; nothing when it never was. */
  askedAt: string | undefined
}

/** What the branches of a project call for, the worse of them. */
export function calls(row: Row): 'red' | 'cut-short' | undefined {
  return (['red', 'cut-short'] as const).find((standing) =>
    row.checks.some((checks) => checks.standing === standing),
  )
}

export function morningOf(rows: Row[]): Morning {
  const standing = (as: Checks['standing']): Branch[] =>
    rows.flatMap(({ project, checks }) =>
      checks.filter((one) => one.standing === as).map((one) => ({ project, checks: one })),
    )
  return {
    releasing: rows.flatMap(({ project, release }) => (release ? [{ project, release }] : [])),
    red: standing('red'),
    cut: standing('cut-short'),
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
      .flatMap(({ checks }) => checks.map((one) => one.read_at))
      .sort()
      .at(-1),
  }
}
