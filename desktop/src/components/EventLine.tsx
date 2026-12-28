import { useTranslation } from 'react-i18next'
import { Markdown } from '@/components/Markdown'
import type { Found } from '@/lib/api/generated/Found'
import { useDays } from '@/lib/days'
import { plain } from '@/lib/words'

/** One event of the record: how it begins, and the whole of it once it is
 *  unfolded. */
export function EventLine({ event, kind = true }: { event: Found; kind?: boolean }) {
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
            {kind && (
              <span className="text-xs text-dim">{t(`plan.kind.${event.kind}`, event.kind)}</span>
            )}
            <span className="line-clamp-2 break-words group-open:hidden">{plain(event.body)}</span>
          </span>
        </summary>
        <Markdown body={event.body} className="pb-2 pl-12 select-text" />
      </details>
    </li>
  )
}
