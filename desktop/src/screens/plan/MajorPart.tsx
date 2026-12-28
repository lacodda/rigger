import { useTranslation } from 'react-i18next'
import { Check, Diamond, ExternalLink } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { ReorderIndicator, useReorder } from '@/components/ui/reorderable-list'
import { useDays } from '@/lib/days'
import type { Major } from '@/lib/api/generated/Major'
import type { Planned } from '@/lib/api/generated/Planned'
import { openExternal } from '@/lib/open'
import { bare } from '@/lib/versions'
import type { Carrying, Change } from '@/screens/plan/changes'
import { plain } from '@/lib/words'
import { themeDone } from '@/screens/plan/plan'
import { ThemeGrid } from '@/screens/plan/ThemeGrid'
import { VersionPart } from '@/screens/plan/VersionPart'

interface MajorPartProps {
  project: string
  major: Major
  releasing: string | null
  carrying: Carrying
  change: Change
}

/** A milestone with the stable line that goes on from it, or the line there is
 *  before the first one. */
export function MajorPart({ project, major, releasing, carrying, change }: MajorPartProps) {
  const { t } = useTranslation()
  const { milestone, number, out, versions } = major
  const order = versions.map((version) => version.version)
  const reorder = useReorder({
    order,
    onMove: (version, to) => change({ does: 'version', version, place: to + 1 }),
  })
  const isOut = milestone === null ? number > 0 : milestone.stand === 'shipped'
  return (
    <section
      aria-label={number === 0 ? t('plan.before') : t('plan.milestone', { number })}
      className="border-t border-line px-6 py-4 first:border-t-0"
    >
      <header className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
        <Diamond aria-hidden className="size-3.5 shrink-0 self-center text-dim" />
        <h2 className="text-base font-semibold">
          {number === 0 ? t('plan.before') : t('plan.milestone', { number })}
          {milestone?.title != null && ` ${t('today.quoted', { title: milestone.title })}`}
        </h2>
        {isOut && (
          <span className="flex items-baseline gap-1 text-xs text-good">
            <Check aria-hidden className="size-3.5 self-center" />
            {t('plan.isOut')}
          </span>
        )}
        {milestone?.stand === 'alpha' && <Badge variant="accent">{t('plan.alpha')}</Badge>}
        {milestone !== null && !isOut && <Early of={milestone} />}
        {out !== null && (
          <span className="font-mono text-xs text-faint">
            {out[0] === out[1] ? bare(out[0]) : `${bare(out[0])} - ${bare(out[1])}`}
          </span>
        )}
      </header>
      <div
        className={cn(
          'mt-1.5 ml-1.5 border-l pl-4',
          milestone?.stand === 'alpha' ? 'border-dashed border-edge' : 'border-line-2',
        )}
      >
        {milestone !== null && !isOut && (
          <ToMeet of={milestone} carrying={carrying} change={change} />
        )}
        {versions.length > 0 && number > 0 && (
          <p className="pt-1 pb-0.5 text-sm font-semibold">
            {t('plan.stable')} <span className="font-mono">{number}.x</span>
          </p>
        )}
        {versions.length > 0 && (
          <div {...reorder.listProps} className="relative flex flex-col">
            {versions.map((version) => (
              <VersionPart
                key={version.title ?? version.version}
                project={project}
                version={version}
                releasing={releasing === version.version}
                carrying={carrying}
                reorder={reorder}
                onName={(title) => change({ does: 'name', version: version.version, title })}
              />
            ))}
            <ReorderIndicator offset={reorder.slotOffset} />
          </div>
        )}
        {versions.length === 0 && isOut && (
          <p className="py-1 text-sm text-faint">{t('plan.nothingPlanned')}</p>
        )}
      </div>
    </section>
  )
}

function Early({ of: milestone }: { of: Planned }) {
  const days = useDays()
  if (milestone.early === null) return null
  const [version, day] = milestone.early
  return (
    <span className="text-xs text-faint">
      <span className="font-mono">{bare(version)}</span> ({days.number(day)})
    </span>
  )
}

/** What a milestone still to come promises, what has to be true for it to go
 *  out, and its own themes. */
function ToMeet({
  of: version,
  carrying,
  change,
}: {
  of: Planned
  carrying: Carrying
  change: Change
}) {
  const { t } = useTranslation()
  const conditions = version.milestone?.conditions ?? []
  const met = conditions.filter((condition) => condition.met_at !== null).length
  const done = version.themes.filter(themeDone).length
  const mockup = version.themes.find((theme) => theme.theme?.mockup?.state === 'waits')?.theme
    ?.mockup?.url
  return (
    <div data-shelf={version.version} className="pb-2">
      {version.milestone?.promise != null && (
        <p className="max-w-prose pb-2 text-sm text-dim">{plain(version.milestone.promise)}</p>
      )}
      <div className={cn('grid gap-x-8', conditions.length > 0 && 'xl:grid-cols-2')}>
        {conditions.length > 0 && (
          <section>
            <h3 className="text-sm font-semibold">
              {t('plan.readyWhen')}{' '}
              <span className="font-mono text-xs font-normal text-dim">
                {t('plan.of', { done: met, of: conditions.length })}
              </span>
            </h3>
            <ul className="flex max-w-prose flex-col gap-1.5 pt-1.5 pb-3">
              {conditions.map((condition) => (
                <li key={condition.id}>
                  <Checkbox
                    checked={condition.met_at !== null}
                    onCheckedChange={(now) =>
                      change({ does: 'condition', id: condition.id, met: now })
                    }
                  >
                    {plain(condition.text)}
                  </Checkbox>
                </li>
              ))}
            </ul>
          </section>
        )}
        <section>
          <h3 className="flex flex-wrap items-center gap-2 pb-0.5 text-sm font-semibold">
            {t('plan.themes')}
            <span className="font-mono text-xs font-normal text-dim">
              {t('plan.of', { done, of: version.themes.length })}
            </span>
            {mockup != null && (
              <Button size="xs" onClick={() => openExternal(mockup)}>
                <ExternalLink aria-hidden />
                {t('plan.mockup.open')}
              </Button>
            )}
          </h3>
          <ThemeGrid
            themes={version.themes}
            version={version.version}
            carrying={carrying}
            className="-ml-1.5"
          />
        </section>
      </div>
    </div>
  )
}
