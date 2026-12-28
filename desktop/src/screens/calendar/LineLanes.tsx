import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { ChevronRight, CircleCheck, TriangleAlert } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Button } from '@/components/ui/button'
import { ProjectMark } from '@/components/ProjectMark'
import type { Lane, Went } from '@/lib/api'
import { useDays } from '@/lib/days'
import { useRemembered } from '@/lib/remembered'
import { bare } from '@/lib/versions'
import { inMotion } from '@/screens/calendar/lanes'
import { NextCard, NowCard, WaitsForYou } from '@/screens/calendar/Versions'
import { calls } from '@/screens/today/digest'

/** How many versions to come a lane shows before it says how many more. */
const SHOWN = 4

/** Every project of the line in its lane, the ones that moved this week first
 *  and the rest folded under them. */
export function LineLanes({ lanes }: { lanes: Lane[] }) {
  const { t } = useTranslation()
  const [open, setOpen] = useRemembered('calendar/still', false)
  const moving = lanes.filter(inMotion)
  const still = lanes.filter((lane) => !inMotion(lane))
  const red = still.filter((lane) => calls(lane) === 'red').map((lane) => lane.project)
  return (
    <>
      <table className="w-full table-fixed border-collapse text-sm">
        <thead>
          <tr className="text-left text-xs tracking-wide text-faint uppercase">
            <th scope="col" className="w-[17%] pb-1.5 font-normal">
              {t('calendar.product')}
            </th>
            <th scope="col" className="w-[14%] pb-1.5 font-normal">
              {t('calendar.out')}
            </th>
            <th scope="col" className="w-[38%] pb-1.5 font-semibold text-text">
              {t('calendar.now')}
            </th>
            <th scope="col" className="pb-1.5 pl-4 font-normal">
              {t('calendar.next')}
            </th>
          </tr>
        </thead>
        <tbody>
          {[...moving, ...(open ? still : [])].map((lane) => (
            <LaneRow key={lane.project} lane={lane} />
          ))}
        </tbody>
      </table>
      {still.length > 0 && (
        <p className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line pt-2 text-xs">
          <Button size="sm" aria-expanded={open} onClick={() => setOpen(!open)}>
            <ChevronRight
              aria-hidden
              className={cn(
                'transition-transform duration-(--duration-quick)',
                open && 'rotate-90',
              )}
            />
            {t(open ? 'calendar.hideStill' : 'calendar.still', { count: still.length })}
          </Button>
          {!open && red.length > 0 && (
            <span className="flex items-center gap-1.5 text-bad">
              <TriangleAlert aria-hidden className="size-3.5" />
              {t('calendar.redAmong', { projects: red.join(', ') })}
            </span>
          )}
        </p>
      )}
    </>
  )
}

function LaneRow({ lane }: { lane: Lane }) {
  const { t } = useTranslation()
  const more = lane.next.length - SHOWN
  return (
    <tr className="border-t border-line align-top">
      <th scope="row" className="py-2.5 pr-3 text-left font-normal">
        <span className="flex min-h-6 items-center gap-2 font-semibold">
          <ProjectMark project={lane.project} size={18} />
          <Link
            to={`/calendar/${lane.project}`}
            className="min-w-0 rounded-xs hover:underline focus-visible:outline-2 focus-visible:outline-accent"
          >
            {lane.project}
          </Link>
        </span>
        <WaitsForYou
          ids={lane.waiting.filter((id) => !lane.now.some((one) => one.held_by.includes(id)))}
        />
      </th>
      <td className="py-2.5 pr-3">
        <ul>
          {lane.shipped === null && lane.early === null && (
            <li className="text-faint">{t('calendar.nothingOut')}</li>
          )}
          {lane.shipped !== null && <Newest out={lane.shipped} />}
          {lane.early !== null && <Newest out={lane.early} />}
        </ul>
      </td>
      <td className="py-2.5">
        <ul className="flex flex-col gap-1.5">
          {lane.now.map((version) => (
            <NowCard key={version.version} lane={lane} version={version} />
          ))}
          {lane.now.length === 0 && <li className="text-faint">{t('calendar.nothingNow')}</li>}
        </ul>
      </td>
      <td className="py-2.5 pl-4">
        <ul className="grid gap-1.5 xl:grid-cols-2 xl:*:last:odd:col-span-2">
          {lane.next.slice(0, SHOWN).map((version) => (
            <NextCard key={version.version ?? version.title} version={version} />
          ))}
          {lane.next.length === 0 && <li className="text-faint">-</li>}
        </ul>
        {more > 0 && (
          <Link
            to={`/calendar/${lane.project}`}
            className="mt-1 inline-flex min-h-6 items-center rounded-xs text-xs text-accent underline underline-offset-3 hover:text-accent-2 focus-visible:outline-2 focus-visible:outline-accent"
          >
            {t('today.more', { count: more })}
          </Link>
        )}
      </td>
    </tr>
  )
}

function Newest({ out }: { out: Pick<Went, 'version' | 'date'> }) {
  const days = useDays()
  return (
    <li className="flex min-h-6 flex-wrap items-center gap-x-1.5 font-mono text-xs">
      <CircleCheck aria-hidden className="size-3.5 text-good" />
      {bare(out.version)}
      {out.date !== null && <span className="text-faint">{days.number(out.date)}</span>}
    </li>
  )
}
