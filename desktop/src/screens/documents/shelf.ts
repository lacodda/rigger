import type { Paper } from '@/lib/api/generated/Paper'

/** The groups of a project's texts, in the order they are read: what it is
 *  for, how it is made, what was decided, what was found out. */
export const GROUPS = ['vision', 'rituals', 'decisions', 'research', 'other'] as const
export type Group = (typeof GROUPS)[number]

/** A group longer than this shows its newest and folds the rest. */
const FEW = 12

export interface Grouped {
  group: Group
  papers: Paper[]
  /** How many more there are. */
  folded: number
}

const groupOf = (paper: Paper): Group => GROUPS.find((group) => group === paper.kind) ?? 'other'

/** The texts by group. While one is looked for, all that match are shown. */
export function grouped(papers: Paper[], sought: string, unfolded: Group[]): Grouped[] {
  const words = sought.trim().toLocaleLowerCase()
  const fits = (paper: Paper) => `${paper.title} ${paper.slug}`.toLocaleLowerCase().includes(words)
  return GROUPS.map((group) => {
    const own = papers.filter((paper) => groupOf(paper) === group && fits(paper))
    const shown = words !== '' || unfolded.includes(group) ? own : own.slice(0, FEW)
    return { group, papers: shown, folded: own.length - shown.length }
  })
}

/** Where a page of the documents is. */
export type Place =
  | { at: 'text'; slug: string; editing: boolean }
  | { at: 'journal'; decision: number | null }
  | { at: 'none' }

export const textPath = (project: string, slug: string): string =>
  `/documents/${encodeURIComponent(project)}/text/${encodeURIComponent(slug)}`
export const editPath = (project: string, slug: string): string => `${textPath(project, slug)}/edit`
export const journalPath = (project: string, decision?: number): string =>
  `/documents/${encodeURIComponent(project)}/journal${decision === undefined ? '' : `/${decision}`}`

export function placeOf(pathname: string): { project: string; place: Place } {
  const [, , project = '', what, which, then] = pathname.split('/').map(decodeURIComponent)
  if (what === 'text' && which !== undefined)
    return { project, place: { at: 'text', slug: which, editing: then === 'edit' } }
  if (what === 'journal')
    return {
      project,
      place: { at: 'journal', decision: which === undefined ? null : Number(which) },
    }
  return { project, place: { at: 'none' } }
}
