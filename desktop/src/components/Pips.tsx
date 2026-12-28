import { cn } from 'dowel-ui'

/** More parts than this are a number, not a picture. */
const PIPS = 14

/** How many of the parts of something are done, one mark to a part. The number
 *  stands beside it, so a reader hears that and not the picture. */
export function Pips({ done, of, tone }: { done: number; of: number; tone?: 'warn' }) {
  if (of > PIPS) return null
  return (
    <span aria-hidden className="flex gap-0.5">
      {Array.from({ length: of }, (_, at) => (
        <i
          key={at}
          className={cn(
            'box-border h-3 rounded-sm border',
            tone === 'warn' ? 'w-2' : 'w-1',
            at >= done
              ? 'border-edge'
              : tone === 'warn'
                ? 'border-warn bg-warn'
                : 'border-dim bg-dim',
          )}
        />
      ))}
    </span>
  )
}
