import { useTranslation } from 'react-i18next'
import { cn } from 'dowel-ui'
import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Carrying } from '@/screens/plan/changes'
import { ThemeCell } from '@/screens/plan/ThemeCell'
import { lineOf } from '@/screens/plan/plan'

interface ThemeGridProps {
  themes: InPlan[]
  /** The version they are in; none for what waits outside the plan. */
  version: string | null
  carrying: Carrying
  className?: string
}

/** The themes of a version, side by side where there is room. */
export function ThemeGrid({ themes, version, carrying, className }: ThemeGridProps) {
  const { t } = useTranslation()
  const { carried } = carrying
  const aim = carried?.aim?.version === version && version !== null ? carried.aim : null
  if (themes.length === 0)
    return (
      <p className={cn('px-1.5 py-1 text-sm text-faint', aim && 'text-accent', className)}>
        {t(aim ? 'plan.dropHere' : 'plan.noThemes')}
      </p>
    )
  // The end of a version is after the last of the themes that stay in it.
  const last = themes.map(lineOf).findLast((line) => line !== carried?.line)
  return (
    <ul
      className={cn(
        'grid grid-cols-[repeat(auto-fill,minmax(min(17rem,100%),1fr))] gap-x-3 gap-y-0.5',
        className,
      )}
    >
      {themes.map((theme) => {
        const line = lineOf(theme)
        return (
          <ThemeCell
            key={line}
            theme={theme}
            mark={
              aim === null
                ? null
                : aim.before === line
                  ? 'before'
                  : aim.before === null && line === last
                    ? 'after'
                    : null
            }
            carried={carried?.line === line}
            onOpen={() => carrying.open(line)}
            onTake={(event) => carrying.take(theme, event)}
            onStep={version === null ? undefined : (by) => carrying.step(line, by)}
          />
        )
      })}
    </ul>
  )
}
