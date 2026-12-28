import type { TFunction } from 'i18next'
import type { Turn } from '@/lib/api'
import type { Checks } from '@/lib/api/generated/Checks'
import type { Note } from '@/lib/api/generated/Note'
import type { Release } from '@/lib/api/generated/Release'
import type { Stretch } from '@/lib/api/generated/Stretch'
import type { Unfinished } from '@/lib/api/generated/Unfinished'
import type { useDays } from '@/lib/days'
import { bare, spoken } from '@/lib/versions'
import type { Outing } from '@/screens/today/digest'

type Days = ReturnType<typeof useDays>

/** A line of the record without the marks of its markdown code. */
const plain = (line: string) => line.replaceAll('`', '')

/** What a turn is about: its release, a theme, a refactoring, a version. */
export function aboutOf(t: TFunction, turn: Turn): string {
  // Nothing goes out past checks that did not pass: the turn begins with them.
  if (turn.unfinished && turn.unfinished.checks.length > 0) return t('today.about.mend')
  const version = spoken(turn.version)
  if (turn.assembled > 0) return t('today.about.release', { version: bare(turn.version) })
  if (turn.refactor) return t('today.about.refactor')
  if (turn.theme !== null)
    return t('today.about.theme', { ...turn.theme, theme: plain(turn.theme.title), version })
  if (turn.title !== null) return t('today.about.version', { version, title: turn.title })
  return turn.version === 'unplanned' ? t('today.about.unplanned') : version
}

/** Why a turn comes where it does, in the order the queue weighs it. */
export function whyOf(t: TFunction, days: Days, turn: Turn): string {
  const [stopped] = turn.blockers
  const asks = turn.moved.length > 0 ? [headsOf(t, turn.moved)] : []
  const reason = {
    unfinished: () => [...leftOver(t, days, turn.unfinished), ...asks],
    moved: () => asks,
    turn: () => [
      turn.last_turn === null
        ? t('today.why.first')
        : t('today.why.turn', { count: turn.waited, weight: turn.weight }),
      ...asks,
    ],
  }[turn.reason]()
  return [
    ...(stopped ? [t('today.why.lookAgain', { what: plain(stopped.head), id: stopped.id })] : []),
    ...reason,
  ].join('; ')
}

function headsOf(t: TFunction, [first, ...rest]: Note[]): string {
  if (first === undefined) return ''
  const what =
    first.by === null
      ? plain(first.head)
      : t(`today.why.${first.by.did}`, { ...first.by, what: plain(first.by.what) })
  const said = `${what} [${first.id}]`
  return rest.length === 0 ? said : t('today.why.andMore', { said, count: rest.length })
}

function leftOver(t: TFunction, days: Days, left: Unfinished | null): string[] {
  if (left === null) return []
  const files = left.changed + left.untracked
  return [
    left.assembled !== null && t('today.why.assembled', { version: spoken(left.assembled) }),
    left.checks.length > 0 && t('today.why.checks'),
    left.undelivered !== null && t('today.why.undelivered'),
    left.operation !== null && t('today.why.operation', { operation: left.operation }),
    files > 0 && t('today.why.files', { count: files }),
    left.unpushed > 0 && t('today.why.unpushed', { count: left.unpushed }),
    left.untagged.length > 0 && t('today.why.untagged', { count: left.untagged.length }),
    left.sitting !== null &&
      t(left.sitting_live === true ? 'today.why.atWork' : 'today.why.sitting', {
        day: days.number(left.sitting),
      }),
  ].filter((said) => said !== false)
}

/** What did not pass, by the names of the checks, and since when: with the
 *  branch, when it is the one a milestone is built in. */
export function unpassedOf(t: TFunction, days: Days, checks: Checks): string {
  const [first, second, ...rest] = checks.unpassed.map((one) => one.job)
  const jobs = [first, second].filter(Boolean).join(', ')
  const named = checks.main ? jobs : `${checks.branch}: ${jobs}`
  const what =
    rest.length === 0 ? named : t('today.why.andMore', { said: named, count: rest.length })
  return checks.red_since === null
    ? what
    : t('today.redSince', { what, day: days.number(new Date(checks.red_since)) })
}

/** How far a release got. */
export function stepOf(t: TFunction, release: Release): string {
  const step = t(`today.step.${release.step}`)
  return release.done === null || release.total === null
    ? step
    : `${step}, ${t('today.ofChecks', { done: release.done, total: release.total })}`
}

/** `1.29.1`, or `5 releases, up to 1.39.0`: a week of patches is one line. */
export function outOf(t: TFunction, { versions }: Outing): string {
  const newest = versions[0] === undefined ? '' : bare(versions[0].version)
  return versions.length < 3
    ? versions.map((one) => bare(one.version)).join(', ')
    : t('today.releases', { count: versions.length, newest })
}

/** How much of a version is done: in themes, and once those are done, in the
 *  conditions a milestone has to meet. */
export function howFar(
  t: TFunction,
  { done, themes, conditions }: Pick<Stretch, 'done' | 'themes' | 'conditions'>,
): { done: number; of: number; counted: string } {
  if (conditions === null || done < themes)
    return { done, of: themes, counted: `${done}/${themes}` }
  const counted = `${conditions.met}/${conditions.of}`
  return { done: conditions.met, of: conditions.of, counted: t('today.conditions', { counted }) }
}
