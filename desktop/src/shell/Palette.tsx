import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  CommandPalette,
  CommandPaletteEmpty,
  CommandPaletteGroup,
  CommandPaletteGroupLabel,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPalettePopup,
  CommandPaletteRow,
} from '@/components/ui/command-palette'
import {
  groupCommands,
  matchCommands,
  useCommandList,
  type ListedCommand,
} from '@/components/ui/commands'
import { Kbd } from '@/components/ui/kbd'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** One box over everything the window can do. */
export function Palette({ open, onOpenChange }: Props) {
  // Mounted while open: every visit starts from an empty box.
  return open ? <Contents onOpenChange={onOpenChange} /> : null
}

interface Group {
  label: string
  items: ListedCommand[]
}

function Contents({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const commands = useCommandList().filter((command) => command.run !== undefined)
  const groups = groupCommands(matchCommands(query, commands)).map(
    ({ group, commands }): Group => ({ label: group ?? t('palette.actions'), items: commands }),
  )

  return (
    <CommandPalette
      items={groups}
      // Narrowed above; left to filter too, the box would drop what matched by
      // anything but its label.
      filter={null}
      autoHighlight
      inputValue={query}
      onInputValueChange={(next: string) => setQuery(next)}
      open
      onOpenChange={(next) => {
        if (!next) onOpenChange(false)
      }}
      onValueChange={(command: ListedCommand | null) => {
        if (command === null) return
        onOpenChange(false)
        command.run?.()
      }}
      isItemEqualToValue={(a: ListedCommand, b: ListedCommand) => a.id === b.id}
    >
      <CommandPalettePopup size="lg" aria-label={t('palette.open')}>
        <CommandPaletteInput
          placeholder={t('palette.open')}
          aria-label={t('palette.open')}
          hint="Escape"
        />
        <CommandPaletteEmpty className="px-4 py-6 text-center text-xs text-faint empty:hidden">
          {t('palette.nothing', { query })}
        </CommandPaletteEmpty>
        <CommandPaletteList className="py-2">
          {(group: Group) => (
            <CommandPaletteGroup key={group.label} items={group.items}>
              <CommandPaletteGroupLabel className="caption px-2.5 pt-2 pb-1">
                {group.label}
              </CommandPaletteGroupLabel>
              {group.items.map((command) => (
                <CommandPaletteItem key={command.id} value={command}>
                  <CommandPaletteRow
                    icon={command.icon}
                    hint={command.keys[0] && <Kbd keys={command.keys[0]} />}
                  >
                    {command.label}
                  </CommandPaletteRow>
                </CommandPaletteItem>
              ))}
            </CommandPaletteGroup>
          )}
        </CommandPaletteList>
      </CommandPalettePopup>
    </CommandPalette>
  )
}
