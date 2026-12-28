import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Major } from '@/lib/api/generated/Major'
import type { Plan } from '@/lib/api/generated/Plan'
import type { Planned } from '@/lib/api/generated/Planned'
import type { Place } from '@/screens/plan/plan'

/*
 * What every change of a plan does to the plan on the page, before the record
 * has answered: a theme stands where it was dropped at once, and the key that
 * moved it can be pressed again. The record has the last word - the plan is
 * read anew after the change, whether it was taken or refused.
 */

export type Edit =
  | { does: 'theme'; line: number; to: Place }
  | { does: 'version'; version: string; place: number }
  | { does: 'name'; version: string; title: string }
  | { does: 'condition'; id: number; met: boolean }
  | { does: 'later'; id: number; place: number }

/** The list with one of it put to a place, counted from one among the rest. */
function put<T>(list: T[], is: (one: T) => boolean, place: number): T[] {
  const one = list.filter(is)
  const rest = list.filter((other) => !is(other))
  return [...rest.slice(0, place - 1), ...one, ...rest.slice(place - 1)]
}

const eachVersion = (plan: Plan, change: (version: Planned) => Planned): Plan => ({
  ...plan,
  majors: plan.majors.map((major) => ({
    ...major,
    milestone: major.milestone && change(major.milestone),
    versions: major.versions.map(change),
  })),
})

export function edited(plan: Plan, edit: Edit): Plan {
  switch (edit.does) {
    case 'theme': {
      const { line, to } = edit
      const is = (theme: InPlan) => theme.lines.some((one) => one.id === line)
      const versions = plan.majors.flatMap(({ milestone, versions: own }) =>
        milestone === null ? own : [milestone, ...own],
      )
      const waiting = plan.later.flatMap((one) => one.tasks).filter((task) => task.id === line)
      const theme =
        versions.flatMap((version) => version.themes).find(is) ??
        (waiting.length > 0 ? { theme: null, lines: waiting } : undefined)
      if (theme === undefined) return plan
      const moved = eachVersion(plan, (version) => {
        const rest = version.themes.filter((one) => !is(one))
        if (version.version !== to.version)
          return rest.length === version.themes.length ? version : { ...version, themes: rest }
        return { ...version, themes: put([...rest, theme], is, to.place) }
      })
      return {
        ...moved,
        later: plan.later.map((one) => ({
          ...one,
          tasks: one.tasks.filter((task) => task.id !== line),
        })),
      }
    }
    case 'version':
      return {
        ...plan,
        majors: plan.majors.map((major): Major => {
          const { versions } = major
          if (!versions.some((one) => one.version === edit.version)) return major
          // A number belongs to a place: a version moved takes the one there.
          return {
            ...major,
            versions: put(versions, (one) => one.version === edit.version, edit.place).map(
              (one, at) => ({ ...one, version: versions[at]?.version ?? one.version }),
            ),
          }
        }),
      }
    case 'name':
      return eachVersion(plan, (version) =>
        version.version === edit.version ? { ...version, title: edit.title } : version,
      )
    case 'condition':
      return eachVersion(plan, (version) =>
        version.milestone === null
          ? version
          : {
              ...version,
              milestone: {
                ...version.milestone,
                conditions: version.milestone.conditions.map((one) =>
                  one.id === edit.id
                    ? { ...one, met_at: edit.met ? new Date().toISOString() : null }
                    : one,
                ),
              },
            },
      )
    case 'later': {
      const kind = plan.later.find((one) => one.id === edit.id)?.kind
      const own = plan.later.filter((one) => one.kind === kind)
      return {
        ...plan,
        later: [
          ...put(own, (one) => one.id === edit.id, edit.place),
          ...plan.later.filter((one) => one.kind !== kind),
        ],
      }
    }
  }
}
