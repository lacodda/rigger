import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { useLocation } from 'react-router'
import { cn } from 'dowel-ui'
import { useCommands } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { ScrollArea } from '@/components/ui/scroll-area'
import { ProjectMark } from '@/components/ProjectMark'
import type { Plan, Row } from '@/lib/api'
import type { InPlan } from '@/lib/api/generated/InPlan'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { remember, useRemembered } from '@/lib/remembered'
import { bare } from '@/lib/versions'
import { useChanges, type Carrying } from '@/screens/plan/changes'
import { useCarry } from '@/screens/plan/drag'
import { MajorPart } from '@/screens/plan/MajorPart'
import { Outside } from '@/screens/plan/Outside'
import { foldOf, lineOf, nameOf, shelvesOf, stepOf } from '@/screens/plan/plan'
import { ProjectList } from '@/screens/plan/ProjectList'
import { ThemePanel } from '@/screens/plan/ThemePanel'

/** The plan of any project of the line, read and rearranged. */
export function PlanScreen() {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  const line = useQuery(queries.line())
  const asked = decodeURIComponent(pathname.split('/')[2] ?? '')
  const [last, setLast] = useRemembered('plan/project', '')
  const wanted = asked === '' ? last : asked
  const row = line.data?.find((one) => one.project === wanted) ?? line.data?.[0]
  const current = row?.project ?? ''
  useEffect(() => {
    if (current !== '') setLast(current)
  }, [current, setLast])
  if (line.isPending) return <main aria-busy className="h-full" />
  if (line.data === undefined || row === undefined)
    return (
      <main className="grid h-full place-items-center p-8">
        {line.data === undefined ? (
          <EmptyState variant="error" title={t('today.unread')} body={why(line.error)} />
        ) : (
          <EmptyState title={t('today.nobody')} body={t('today.nobodyIs')} />
        )}
      </main>
    )
  return (
    <div className="grid h-full min-h-0 grid-cols-[auto_minmax(0,1fr)] lg:grid-cols-[200px_minmax(0,1fr)]">
      <ProjectList rows={line.data} current={row.project} />
      <OnePlan key={row.project} row={row} />
    </div>
  )
}

function OnePlan({ row }: { row: Row }) {
  const { t } = useTranslation()
  const plan = useQuery(queries.plan(row.project))
  return (
    <ScrollArea render={<main />} orientation="vertical" className="h-full">
      <Head row={row} />
      {plan.isError && (
        <div className="grid place-items-center p-10">
          <EmptyState variant="error" title={t('plan.unread')} body={why(plan.error)} />
        </div>
      )}
      {plan.data !== undefined && <Planning plan={plan.data} row={row} />}
    </ScrollArea>
  )
}

function Head({ row }: { row: Row }) {
  const { t } = useTranslation()
  const { assembled, gap_limit: limit, release, shipped } = row
  const says = [
    assembled.length > 0 &&
      t('plan.assembled', {
        count: assembled.length,
        versions: assembled.map(bare).join(', '),
      }),
    release !== null && t('today.releasing'),
  ].filter(Boolean)
  return (
    <header className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-6 pt-3 pb-2.5">
      <ProjectMark project={row.project} size={24} />
      <h1 className="text-xl font-semibold">{t('plan.title', { project: row.project })}</h1>
      <span className="text-sm text-dim">
        {shipped === null ? (
          t('plan.notOut')
        ) : (
          <>
            {t('plan.out')} <span className="font-mono">{bare(shipped.version)}</span>
          </>
        )}
      </span>
      {limit > 0 && (
        <p
          className={cn(
            'ml-auto rounded-md border border-line px-3 py-1 text-sm',
            assembled.length >= limit && 'border-warn',
          )}
        >
          <strong className="font-semibold">
            {t('plan.gap', { count: assembled.length, limit })}
          </strong>
          {says.length > 0 && ` - ${says.join(', ')}`}
        </p>
      )}
    </header>
  )
}

function Planning({ plan, row }: { plan: Plan; row: Row }) {
  const { t } = useTranslation()
  const change = useChanges(plan)
  const page = useRef<HTMLDivElement>(null)
  const [openLine, setOpenLine] = useState<number | null>(null)
  // A theme moved with the keyboard takes the keyboard along: it is drawn anew
  // in another version, and the button that had the focus is gone.
  const follow = useRef<number | null>(null)

  const shelves = shelvesOf(plan)
  const outside = plan.later.flatMap((one) =>
    one.tasks.map((task): InPlan => ({ theme: null, lines: [task] })),
  )
  const all = [...shelves.flatMap((shelf) => shelf.themes), ...outside]
  const themeOf = (line: number) => all.find((theme) => theme.lines.some((one) => one.id === line))
  const nameAt = (line: number) => {
    const theme = themeOf(line)
    return theme && nameOf(theme)
  }

  const { carried, take } = useCarry((line, to) =>
    change({ does: 'theme', line, to }, nameAt(line)),
  )
  const carrying: Carrying = {
    carried,
    open: setOpenLine,
    take: (theme, event) => take(lineOf(theme), nameOf(theme), event),
    step: (line, by) => {
      const to = stepOf(plan, line, by)
      if (to === null) return
      const shelf = shelves.find((one) => one.version === to.version)
      if (shelf !== undefined) remember(foldOf(plan.project, shelf), true)
      follow.current = line
      change({ does: 'theme', line, to }, nameAt(line))
    },
  }
  useEffect(() => {
    const line = follow.current
    if (line === null) return
    const cell = page.current?.querySelector<HTMLElement>(`[data-theme="${line}"]`)
    if (cell == null || cell === document.activeElement) return
    follow.current = null
    cell.focus()
  }, [plan])

  const walk = (by: 1 | -1) => {
    const cells = [...(page.current?.querySelectorAll<HTMLElement>('[data-theme]') ?? [])]
    const at = cells.findIndex((cell) => cell === document.activeElement)
    cells[at === -1 ? (by === 1 ? 0 : cells.length - 1) : at + by]?.focus()
  }
  const group = t('screen.plan')
  useCommands([
    {
      id: 'plan-next',
      label: t('plan.keys.next'),
      group,
      keys: 'J',
      enabled: openLine === null,
      run: () => walk(1),
    },
    {
      id: 'plan-previous',
      label: t('plan.keys.previous'),
      group,
      keys: 'K',
      enabled: openLine === null,
      run: () => walk(-1),
    },
  ])

  const opened = openLine === null ? undefined : themeOf(openLine)
  const within = shelves.find((shelf) => opened !== undefined && shelf.themes.includes(opened))
  return (
    <div ref={page} className="pb-8">
      {plan.majors.map((major) => (
        <MajorPart
          key={major.number}
          project={plan.project}
          major={major}
          releasing={row.release?.version ?? null}
          carrying={carrying}
          change={change}
        />
      ))}
      {plan.majors.length === 0 && (
        <div className="grid place-items-center p-10">
          <EmptyState title={t('plan.empty')} body={t('plan.emptyIs')} />
        </div>
      )}
      <Outside later={plan.later} carrying={carrying} change={change} />
      <ThemePanel
        theme={opened}
        version={within}
        shelves={shelves}
        onMove={(version) => {
          const last = shelves.find((shelf) => shelf.version === version)?.themes.length ?? 0
          if (openLine !== null)
            change(
              { does: 'theme', line: openLine, to: { version, place: last + 1 } },
              nameAt(openLine),
            )
        }}
        onClose={() => setOpenLine(null)}
      />
      {carried !== null && (
        <span
          aria-hidden
          className="pointer-events-none fixed z-(--z-overlay) max-w-72 truncate rounded-md border border-line-2 bg-raise px-2.5 py-1 text-sm shadow-float"
          style={{ left: carried.x + 12, top: carried.y + 12 }}
        >
          {carried.name}
        </span>
      )}
    </div>
  )
}
