import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Plan } from '@/lib/api/generated/Plan'
import type { Planned } from '@/lib/api/generated/Planned'
import type { Task } from '@/lib/api/generated/Task'

/** A place for a theme: a version still to come, and which it is in it, counted
 *  from one among the others. */
export interface Place {
  version: string
  place: number
}

export const isDone = (line: Task): boolean => line.status === 'done'
export const themeDone = (theme: InPlan): boolean => theme.lines.every(isDone)

/** The line a theme is known by: one still open, for a done one stays where it
 *  was done. */
export const lineOf = (theme: InPlan): number =>
  (theme.lines.find((line) => !isDone(line)) ?? theme.lines[0])?.id ?? 0

/** What a line says without the marks of its markdown. */
export const plain = (text: string): string => text.replaceAll('`', '').replaceAll('**', '')

/** Where a first clause may end, and how long one may be. */
const CLAUSE = /:\s|\.\s|;\s|\s[-—]\s/g
const SHORT = 12
const LONG = 90
/** Not in the middle of a bracket or of a quotation. */
const whole = (text: string): boolean =>
  ['()', '«»', '“”'].every(
    ([opens = '', closes = '']) => text.split(opens).length === text.split(closes).length,
  )

/** A theme in a few words: its title, or what a line of the plan begins with.
 *  Such a line is often a paragraph, and its first clause says what it is. */
export function nameOf(theme: InPlan): string {
  if (theme.theme !== null) return plain(theme.theme.title)
  const text = plain(theme.lines[0]?.title ?? '')
  for (const { index } of text.matchAll(CLAUSE)) {
    if (index > LONG) break
    if (index >= SHORT && whole(text.slice(0, index))) return text.slice(0, index)
  }
  return text
}

/** The versions themes can go to, in the order of the page. */
export const shelvesOf = (plan: Plan): Planned[] =>
  plan.majors
    .flatMap(({ milestone, versions }) => [...(milestone ? [milestone] : []), ...versions])
    .filter((version) => version.stand !== 'shipped')

/** Where a theme goes one step earlier or later: past the edge of its version,
 *  into the next one there. Nowhere, at the end of the plan. */
export function stepOf(plan: Plan, line: number, by: 1 | -1): Place | null {
  const shelves = shelvesOf(plan)
  const at = shelves.findIndex((shelf) => shelf.themes.some((theme) => lineOf(theme) === line))
  const shelf = shelves[at]
  if (shelf === undefined) return null
  const place = shelf.themes.findIndex((theme) => lineOf(theme) === line) + 1 + by
  if (place >= 1 && place <= shelf.themes.length) return { version: shelf.version, place }
  const next = shelves[at + by]
  if (next === undefined) return null
  return { version: next.version, place: by === 1 ? 1 : next.themes.length + 1 }
}

/** The versions a person begins with: what goes out, and what is being built. */
export const beginsOpen = (version: Planned): boolean =>
  version.stand === 'assembled' || version.stand === 'building'

/** Under which it is remembered whether a version is unfolded. By its title: a
 *  version moved in the plan takes another number. */
export const foldOf = (project: string, version: Planned): string =>
  `plan/${project}/${version.title ?? version.version}`
