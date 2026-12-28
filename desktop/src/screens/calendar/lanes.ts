import type { Lane, Went } from '@/lib/api'
import type { Ahead } from '@/lib/api/generated/Ahead'
import type { Checks } from '@/lib/api/generated/Checks'

/** Whether a project has anything to look at this week: it moved, or its
 *  release waits. */
export const inMotion = (lane: Lane): boolean =>
  lane.moved || lane.release !== null || lane.assembled.length > 0

/** What the checks have to say of a version being built: a milestone stands on
 *  a branch of its own, everything else on the main one. */
export function checksOf(lane: Lane, version: Ahead): Checks | undefined {
  const beside = version.stand === 'alpha'
  return lane.checks.find((checks) => checks.main !== beside)
}

/** The number the next early build of a milestone gets: `2` after
 *  `2.0.0-alpha.1`, `1` when there was none. */
export function nextBuild(lane: Lane): number {
  const last = /-[a-z]+\.(\d+)$/.exec(lane.early?.version ?? '')
  return Number(last?.[1] ?? 0) + 1
}

/** What went out in one month, the newest first. */
export interface Month {
  /** `2026-12`; nothing for what an old plan gave no day. */
  key: string | undefined
  out: Went[]
}

export function monthsOf(out: Went[]): Month[] {
  const months = new Map<string | undefined, Went[]>()
  for (const one of out) {
    const key = one.date?.slice(0, 7)
    months.set(key, [...(months.get(key) ?? []), one])
  }
  return [...months].map(([key, of]) => ({ key, out: of }))
}
