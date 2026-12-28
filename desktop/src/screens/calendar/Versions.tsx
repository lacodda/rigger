import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { Hand, TriangleAlert, Upload } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Badge } from '@/components/ui/badge'
import { Pips } from '@/components/Pips'
import type { Lane } from '@/lib/api'
import type { Ahead } from '@/lib/api/generated/Ahead'
import { bare, spoken } from '@/lib/versions'
import { checksOf, nextBuild } from '@/screens/calendar/lanes'
import { howFar } from '@/screens/today/words'

/** A version being built, or waiting for its release. */
export function NowCard({ lane, version }: { lane: Lane; version: Ahead }) {
  const { t } = useTranslation()
  const assembled = version.stand === 'assembled'
  const releasing = lane.release !== null && lane.release.version === version.version
  const standing = checksOf(lane, version)?.standing
  return (
    <li
      className={cn(
        'flex flex-wrap content-start items-center gap-x-2.5 gap-y-1 rounded-md border px-2.5 py-1.5',
        assembled || releasing ? 'border-warn bg-warn-soft' : 'border-line bg-raise',
      )}
    >
      {version.stand === 'alpha' ? (
        <Badge>{t('calendar.alpha', { number: nextBuild(lane) })}</Badge>
      ) : (
        <span className="font-mono font-semibold">
          {assembled ? bare(version.version ?? '') : spoken(version.version ?? '')}
        </span>
      )}
      <Name of={version} />
      <Progress of={version} />
      {(assembled || releasing) && (
        <span className="flex basis-full items-center gap-1.5 text-xs font-semibold text-warn">
          <Upload aria-hidden className="size-3.5" />
          {t(releasing ? 'calendar.releasing' : 'calendar.waits')}
        </span>
      )}
      {(standing === 'red' || standing === 'cut-short') && (
        <span
          className={cn(
            'flex items-center gap-1.5 text-xs',
            standing === 'red' ? 'text-bad' : 'text-warn',
          )}
        >
          <TriangleAlert aria-hidden className="size-3.5" />
          {t(standing === 'red' ? 'calendar.red' : 'today.isCut')}
        </span>
      )}
      <WaitsForYou ids={version.held_by} />
    </li>
  )
}

/** A version still to come: an outline, for nothing of it is there yet. */
export function NextCard({ version }: { version: Ahead }) {
  return (
    <li className="flex flex-wrap content-start items-center gap-x-2.5 gap-y-1 rounded-md border border-dashed border-edge px-2.5 py-1.5 text-dim">
      <Name of={version} />
      {version.themes > 0 && <Progress of={version} />}
      <WaitsForYou ids={version.held_by} />
    </li>
  )
}

/** By its title: a number is what a version gets when it goes out, and stands
 *  here only for one with no title. */
function Name({ of: version }: { of: Ahead }): ReactNode {
  const { t } = useTranslation()
  const now = version.stand !== 'to-come'
  if (version.title === null)
    return now && version.stand !== 'alpha' ? null : (
      <span className="font-mono">{spoken(version.version ?? '')}</span>
    )
  return (
    <span className={cn('min-w-0', now && 'font-semibold')}>
      {t(version.milestone ? 'calendar.milestone' : 'today.quoted', { title: version.title })}
    </span>
  )
}

function Progress({ of: version }: { of: Ahead }) {
  const { t } = useTranslation()
  const { done, of, counted } = howFar(t, version)
  return (
    <span className="flex items-center gap-1.5 text-xs text-dim">
      <Pips done={done} of={of} />
      <span className="font-mono">{counted}</span>
    </span>
  )
}

/** What waits for the person, by its numbers, each a way to it. */
export function WaitsForYou({ ids }: { ids: number[] }) {
  const { t } = useTranslation()
  if (ids.length === 0) return null
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-accent">
      <span className="flex items-center gap-1">
        <Hand aria-hidden className="size-3.5" />
        {t('calendar.waitsForYou')}
      </span>
      {ids.map((id) => (
        <Link
          key={id}
          to="/inbox"
          state={{ open: id }}
          aria-label={t('today.openWaiting', { id })}
          className="inline-flex min-h-6 items-center rounded-xs font-mono underline underline-offset-3 hover:text-accent-2 focus-visible:outline-2 focus-visible:outline-accent"
        >
          {id}
        </Link>
      ))}
    </span>
  )
}
