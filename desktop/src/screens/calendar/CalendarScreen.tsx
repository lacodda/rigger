import { useEffect, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { useLocation, useNavigate } from 'react-router'
import { EmptyState } from '@/components/ui/empty-state'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Segment, SegmentedControl } from '@/components/ui/segmented-control'
import {
  Select,
  SelectIcon,
  SelectItem,
  SelectItemText,
  SelectPopup,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useDays } from '@/lib/days'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { useRemembered } from '@/lib/remembered'
import { LineLanes } from '@/screens/calendar/LineLanes'
import { ProjectLane } from '@/screens/calendar/ProjectLane'

/** What went out, what is being built, what comes after: of the whole line, or
 *  of one project of it. */
export function CalendarScreen() {
  const { t } = useTranslation()
  const days = useDays()
  const navigate = useNavigate()
  const asked = decodeURIComponent(useLocation().pathname.split('/')[2] ?? '')
  const lanes = useQuery(queries.calendar())
  const [last, setLast] = useRemembered('calendar/project', '')
  const lane = lanes.data?.find((one) => one.project === asked)
  useEffect(() => {
    if (lane !== undefined) setLast(lane.project)
  }, [lane, setLast])
  if (lanes.isPending) return <main aria-busy className="h-full" />
  if (lanes.data === undefined)
    return (
      <Middle>
        <EmptyState variant="error" title={t('calendar.unread')} body={why(lanes.error)} />
      </Middle>
    )
  const [first] = lanes.data
  if (first === undefined)
    return (
      <Middle>
        <EmptyState title={t('today.nobody')} body={t('today.nobodyIs')} />
      </Middle>
    )
  const open = (project: string) => void navigate(`/calendar/${encodeURIComponent(project)}`)
  return (
    <ScrollArea render={<main />} orientation="vertical" className="h-full">
      <header className="flex flex-wrap items-baseline gap-x-3 gap-y-1 border-b border-line px-5 pt-3 pb-2.5">
        <h1 className="text-xl font-semibold">{t('screen.calendar')}</h1>
        <span className="text-sm text-faint">{days.long(new Date())}</span>
      </header>
      <div className="flex flex-col gap-3 px-5 pt-3 pb-6">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <SegmentedControl
            aria-label={t('calendar.show')}
            value={lane === undefined ? 'line' : 'project'}
            onValueChange={(next) => {
              if (next === 'line') void navigate('/calendar')
              else open(last === '' ? first.project : last)
            }}
          >
            <Segment value="line">{t('calendar.line')}</Segment>
            <Segment value="project">{t('calendar.project')}</Segment>
          </SegmentedControl>
          {lane !== undefined && (
            <Select value={lane.project} onValueChange={(next) => open(String(next))}>
              <SelectTrigger aria-label={t('calendar.which')} className="w-48">
                <SelectValue />
                <SelectIcon />
              </SelectTrigger>
              <SelectPopup>
                {lanes.data.map(({ project }) => (
                  <SelectItem key={project} value={project}>
                    <SelectItemText>{project}</SelectItemText>
                  </SelectItem>
                ))}
              </SelectPopup>
            </Select>
          )}
          <p className="text-xs text-faint">{t('calendar.orderIs')}</p>
        </div>
        {lane === undefined ? <LineLanes lanes={lanes.data} /> : <ProjectLane lane={lane} />}
      </div>
    </ScrollArea>
  )
}

const Middle = ({ children }: { children: ReactNode }) => (
  <main className="grid h-full place-items-center p-8">{children}</main>
)
