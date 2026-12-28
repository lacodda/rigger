import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { ChevronRight, Clock, Hammer, Pencil } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Button } from '@/components/ui/button'
import { useFieldDraft } from '@/components/ui/field-draft'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/list-row'
import { ReorderGrip, type Reorder } from '@/components/ui/reorderable-list'
import type { Planned } from '@/lib/api/generated/Planned'
import { useRemembered } from '@/lib/remembered'
import { bare, spoken } from '@/lib/versions'
import type { Carrying } from '@/screens/plan/changes'
import { plain } from '@/lib/words'
import { beginsOpen, foldOf, themeDone } from '@/screens/plan/plan'
import { ThemeGrid } from '@/screens/plan/ThemeGrid'

interface VersionPartProps {
  project: string
  version: Planned
  /** Its release is on its way to the shops. */
  releasing: boolean
  carrying: Carrying
  /** Its place among the versions of the line, which it can be moved in. */
  reorder: Reorder<string>
  onName: (title: string) => void
}

/** One version still to come: a line that says how far it is, and its themes
 *  under it once it is unfolded. */
export function VersionPart({
  project,
  version,
  releasing,
  carrying,
  reorder,
  onName,
}: VersionPartProps) {
  const { t } = useTranslation()
  const [open, setOpen] = useRemembered(foldOf(project, version), beginsOpen(version))
  const [renaming, setRenaming] = useState(false)
  const { carried } = carrying
  const aimed = carried?.aim?.version === version.version
  const done = version.themes.filter(themeDone).length
  const numbered = version.stand === 'assembled' || version.title === null
  const { ref, ...row } = reorder.rowProps(version.version)
  return (
    <section
      data-shelf={version.version}
      aria-label={version.title ?? spoken(version.version)}
      className={cn(
        'rounded-md',
        aimed && !open && 'bg-softer outline-1 -outline-offset-1 outline-accent',
      )}
    >
      <div ref={ref} {...row} className="group flex items-center gap-1">
        <ReorderGrip
          {...reorder.gripProps(version.version)}
          className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
        />
        {renaming ? (
          <TitleField
            title={version.title ?? ''}
            onKeep={(title) => onName(title)}
            onDone={() => setRenaming(false)}
          />
        ) : (
          <>
            <h3 className="min-w-0">
              <RowButton
                aria-expanded={open}
                onClick={() => setOpen(!open)}
                start={
                  <ChevronRight
                    aria-hidden
                    className={cn(
                      'size-3.5 transition-transform duration-(--duration-quick)',
                      open && 'rotate-90',
                    )}
                  />
                }
                className="gap-2 px-1 py-1"
              >
                <span className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 whitespace-normal">
                  {numbered && (
                    <span className="font-mono font-normal text-dim">
                      {version.stand === 'assembled'
                        ? bare(version.version)
                        : spoken(version.version)}
                    </span>
                  )}
                  {version.title !== null && (
                    <span className="font-semibold">
                      {t('today.quoted', { title: version.title })}
                    </span>
                  )}
                  <span className="font-mono text-xs font-normal text-dim">
                    {t('plan.of', { done, of: version.themes.length })}
                  </span>
                  <State version={version} releasing={releasing} />
                </span>
              </RowButton>
            </h3>
            <Button
              variant="icon"
              size="icon-xs"
              aria-label={t('plan.rename', { title: version.title ?? spoken(version.version) })}
              onClick={() => setRenaming(true)}
              className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
            >
              <Pencil aria-hidden />
            </Button>
          </>
        )}
      </div>
      {open && (
        <div className="pt-0.5 pb-2 pl-6">
          {version.notes !== null && (
            <p className="max-w-prose px-1.5 pb-1 text-sm whitespace-pre-line text-dim">
              {plain(version.notes)}
            </p>
          )}
          <ThemeGrid themes={version.themes} version={version.version} carrying={carrying} />
        </div>
      )}
    </section>
  )
}

function State({ version, releasing }: { version: Planned; releasing: boolean }) {
  const { t } = useTranslation()
  const says = (tone: string, icon: ReactNode, words: string) => (
    <span
      className={cn(
        'flex items-baseline gap-1 text-xs font-normal [&>svg]:size-3.5 [&>svg]:self-center',
        tone,
      )}
    >
      {icon}
      {words}
    </span>
  )
  if (releasing) return says('text-info', <Clock aria-hidden />, t('today.releasing'))
  if (version.stand === 'assembled')
    return says('text-info', <Clock aria-hidden />, t('plan.stand.assembled'))
  if (version.stand === 'building')
    return says('text-dim', <Hammer aria-hidden />, t('plan.stand.building'))
  return says('text-faint', null, version.title === null ? '' : t('plan.stand.toCome'))
}

/** The title of a version while it is being changed: Enter or leaving it keeps
 *  what was typed, Escape does not. */
function TitleField({
  title,
  onKeep,
  onDone,
}: {
  title: string
  onKeep: (title: string) => void
  onDone: () => void
}) {
  const { t } = useTranslation()
  const { onBlur, onKeyDown, ...draft } = useFieldDraft(title, (text) => onKeep(text.trim()), {
    readable: (text) => text.trim() !== '',
  })
  return (
    <Input
      {...draft}
      autoFocus
      aria-label={t('plan.titleOf')}
      className="h-control-sm max-w-md"
      onBlur={() => {
        onBlur()
        onDone()
      }}
      onKeyDown={(event) => {
        onKeyDown(event)
        if (event.key === 'Escape') onDone()
      }}
    />
  )
}
