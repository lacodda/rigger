import type { PointerEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useToastManager } from '@/components/ui/toast'
import * as api from '@/lib/api'
import type { Stood } from '@/lib/api'
import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Plan } from '@/lib/api/generated/Plan'
import type { Planned } from '@/lib/api/generated/Planned'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { spoken } from '@/lib/versions'
import type { Carried } from '@/screens/plan/drag'
import { edited, type Edit } from '@/screens/plan/edits'

/** What a theme on the page can be done with. */
export interface Carrying {
  carried: Carried | null
  open: (line: number) => void
  take: (theme: InPlan, event: PointerEvent<HTMLElement>) => void
  step: (line: number, by: 1 | -1) => void
}

/** Every change of a plan the page makes. It is seen at once and read anew when
 *  the record has answered; what went to another version can be had back. */
export function useChanges(plan: Plan) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const toasts = useToastManager()
  const { project } = plan
  const { queryKey } = queries.plan(project)
  const called = (version: string) =>
    titled(
      t,
      versionsOf(plan).find((one) => one.version === version),
      version,
    )

  const { mutate } = useMutation({
    mutationKey: ['plan', project],
    // One after another, in the order they were asked for.
    scope: { id: `plan-${project}` },
    mutationFn: ({ edit }: Asked) => write(project, edit),
    onMutate: async ({ edit }) => {
      await client.cancelQueries({ queryKey })
      client.setQueryData(queryKey, (before) => before && edited(before, edit))
    },
    onSuccess: (stood, { edit, name, back }) => {
      // Within a version the page itself shows where it went.
      if (edit.does !== 'theme' || back === true || stood?.version === edit.to.version) return
      toasts.add({
        title: t('plan.movedTo', { version: called(edit.to.version) }),
        description: name,
        ...(stood !== null && {
          actionProps: {
            children: t('plan.moveBack'),
            onClick: () => mutate({ edit: { ...edit, to: stood }, back: true }),
          },
        }),
      })
    },
    onError: (cause) =>
      toasts.add({ type: 'error', title: t('plan.notWritten'), description: why(cause) }),
    onSettled: () => {
      // With another on its way, the plan as written has yet to catch up with
      // the one on the page.
      if (client.isMutating({ mutationKey: ['plan', project] }) > 1) return
      void client.invalidateQueries({ queryKey: queries.record().queryKey })
    },
  })
  return (edit: Edit, name?: string) => mutate({ edit, name })
}

export type Change = ReturnType<typeof useChanges>

interface Asked {
  edit: Edit
  /** What a theme is called, for the words about its move. */
  name?: string | undefined
  /** It only takes an earlier one back. */
  back?: true
}

/** Where a theme stood is the only answer the page has a use for. */
async function write(project: string, edit: Edit): Promise<Stood | null> {
  switch (edit.does) {
    case 'theme':
      return api.moveTheme(project, edit.line, edit.to.version, edit.to.place)
    case 'version':
      await api.moveVersion(project, edit.version, edit.place)
      break
    case 'name':
      await api.nameVersion(project, edit.version, edit.title)
      break
    case 'condition':
      await api.meetCondition(edit.id, edit.met)
      break
    case 'later':
      await api.moveLater(edit.id, edit.place)
  }
  return null
}

const versionsOf = (plan: Plan): Planned[] =>
  plan.majors.flatMap(({ milestone, versions }) => [...(milestone ? [milestone] : []), ...versions])

/** What a version is called: by its title, for the number comes with the
 *  release; one without a title has only the number. */
export function titled(
  t: (key: string, options: Record<string, unknown>) => string,
  version: Planned | undefined,
  number: string,
): string {
  return version?.title == null ? spoken(number) : t('today.quoted', { title: version.title })
}
