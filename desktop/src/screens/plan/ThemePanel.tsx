import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { ChevronDown, Circle, CircleCheck, ExternalLink, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Drawer,
  DrawerBody,
  DrawerClose,
  DrawerDescription,
  DrawerHeader,
  DrawerPopup,
  DrawerTitle,
} from '@/components/ui/drawer'
import {
  Select,
  SelectIcon,
  SelectItem,
  SelectItemText,
  SelectPopup,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Markdown } from '@/components/Markdown'
import type { Found } from '@/lib/api/generated/Found'
import type { InPlan } from '@/lib/api/generated/InPlan'
import type { Planned } from '@/lib/api/generated/Planned'
import { useDays } from '@/lib/days'
import { openExternal } from '@/lib/open'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { titled } from '@/screens/plan/changes'
import { isDone, lineOf, nameOf, plain, themeDone } from '@/screens/plan/plan'

interface ThemePanelProps {
  theme: InPlan | undefined
  /** The version it is in; none, when it waits outside the plan. */
  version: Planned | undefined
  /** Where it can go. */
  shelves: Planned[]
  onMove: (version: string) => void
  onClose: () => void
}

/** One theme whole: its lines as they were written, the version it is in, and
 *  why it is there at all. */
export function ThemePanel({ theme, version, shelves, onMove, onClose }: ThemePanelProps) {
  return (
    <Drawer open={theme !== undefined} onOpenChange={(open) => !open && onClose()}>
      <DrawerPopup size="lg">
        {theme !== undefined && (
          <Inside theme={theme} version={version} shelves={shelves} onMove={onMove} />
        )}
      </DrawerPopup>
    </Drawer>
  )
}

function Inside({
  theme,
  version,
  shelves,
  onMove,
}: Omit<ThemePanelProps, 'theme' | 'onClose'> & { theme: InPlan }) {
  const { t } = useTranslation()
  const days = useDays()
  const story = useQuery(queries.why(lineOf(theme)))
  const mockup = theme.theme?.mockup ?? null
  const places = shelves.map((shelf) => ({
    value: shelf.version,
    label: titled(t, shelf, shelf.version),
  }))
  const parts: [key: string, events: Found[]][] = story.data
    ? [
        ['named', story.data.named],
        ['about', story.data.about],
        ['meanwhile', story.data.meanwhile],
      ]
    : []
  return (
    <>
      <DrawerHeader
        action={
          <DrawerClose
            render={
              <Button variant="ghost" size="icon-sm" aria-label={t('window.close')}>
                <X aria-hidden />
              </Button>
            }
          />
        }
      >
        <DrawerTitle>{nameOf(theme)}</DrawerTitle>
        {themeDone(theme) && version !== undefined && (
          <DrawerDescription>{titled(t, version, version.version)}</DrawerDescription>
        )}
      </DrawerHeader>
      <DrawerBody className="flex flex-col gap-4">
        {!themeDone(theme) && (
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-dim">{t('plan.version')}</span>
            <Select
              items={places}
              value={version?.version ?? null}
              onValueChange={(to) => to !== null && to !== version?.version && onMove(to)}
            >
              <SelectTrigger size="sm" aria-label={t('plan.moveTo')} className="w-auto max-w-full">
                <SelectValue placeholder={t('plan.outside')} />
                <SelectIcon>
                  <ChevronDown aria-hidden className="size-3.5 text-dim" />
                </SelectIcon>
              </SelectTrigger>
              <SelectPopup>
                {places.map((place) => (
                  <SelectItem key={place.value} value={place.value}>
                    <SelectItemText>{place.label}</SelectItemText>
                  </SelectItem>
                ))}
              </SelectPopup>
            </Select>
            {mockup?.url != null && (
              <Button size="sm" onClick={() => mockup.url !== null && openExternal(mockup.url)}>
                <ExternalLink aria-hidden />
                {t('plan.mockup.open')}
              </Button>
            )}
          </div>
        )}
        <ul className="flex flex-col gap-2">
          {theme.lines.map((line) => (
            <li key={line.id} className="flex items-start gap-2 text-sm">
              <span className="flex h-lh shrink-0 items-center">
                {isDone(line) ? (
                  <CircleCheck
                    role="img"
                    aria-label={t('plan.done')}
                    className="size-3.5 text-good"
                  />
                ) : (
                  <Circle role="img" aria-label={t('plan.toDo')} className="size-3.5 text-faint" />
                )}
              </span>
              <span className="min-w-0 break-words">
                {plain(line.title)}{' '}
                <span className="font-mono text-2xs text-faint select-text">[{line.id}]</span>
              </span>
            </li>
          ))}
        </ul>
        {story.isError && <p className="text-sm text-bad">{why(story.error)}</p>}
        {story.data !== undefined && parts.every(([, events]) => events.length === 0) && (
          <p className="text-sm text-faint">{t('plan.why.nothing')}</p>
        )}
        {parts.map(
          ([key, events]) =>
            events.length > 0 && (
              <section key={key} aria-label={t(`plan.why.${key}`)}>
                <h3 className="text-sm font-semibold">{t(`plan.why.${key}`)}</h3>
                {key === 'meanwhile' && (
                  <p className="text-xs text-faint">
                    {t('plan.why.meanwhileIs', {
                      day: days.short(story.data?.after?.closed_at ?? new Date()),
                    })}
                  </p>
                )}
                <ul className="mt-1 flex flex-col">
                  {events.map((event) => (
                    <Said key={event.id} event={event} />
                  ))}
                </ul>
              </section>
            ),
        )}
      </DrawerBody>
    </>
  )
}

/** One event: its first line, and the whole of it once it is unfolded. */
function Said({ event }: { event: Found }) {
  const { t } = useTranslation()
  const days = useDays()
  return (
    <li className="border-b border-line last:border-b-0">
      <details className="group">
        <summary className="flex cursor-pointer list-none gap-2 rounded-sm py-1.5 text-sm hover:bg-softer focus-visible:outline-2 focus-visible:outline-accent">
          <span className="w-10 shrink-0 font-mono text-xs leading-5 text-faint">
            {days.number(event.date)}
          </span>
          <span className="min-w-0">
            <span className="text-xs text-dim">{t(`plan.kind.${event.kind}`, event.kind)}</span>
            <span className="line-clamp-2 break-words group-open:hidden">{plain(event.body)}</span>
          </span>
        </summary>
        <Markdown body={event.body} className="pb-2 pl-12 select-text" />
      </details>
    </li>
  )
}
