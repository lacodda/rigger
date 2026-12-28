import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { Layers } from 'lucide-react'
import { cn } from 'dowel-ui'
import { ScrollArea } from '@/components/ui/scroll-area'
import { ProjectMark } from '@/components/ProjectMark'
import type { Face } from '@/lib/api'

/** Whose texts to read: the line's own, then every project's. */
export function Places({ faces, current }: { faces: Face[]; current: string }) {
  const { t } = useTranslation()
  return (
    <ScrollArea
      render={<nav aria-label={t('plan.projects')} />}
      orientation="vertical"
      className="h-full border-r border-line"
    >
      <ul className="flex flex-col gap-0.5 p-2">
        {faces.map((face) => (
          <li key={face.name}>
            <Link
              to={`/documents/${encodeURIComponent(face.name)}`}
              title={face.line ? t('documents.line') : face.name}
              aria-current={face.name === current ? 'page' : undefined}
              className={cn(
                'flex h-8 items-center gap-2.5 rounded-md px-2 text-sm hover:bg-softer',
                'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent',
                'aria-[current]:bg-accent-soft aria-[current]:font-semibold',
              )}
            >
              {face.line ? (
                <Layers aria-hidden className="size-4.5 shrink-0" />
              ) : (
                <ProjectMark project={face.name} size={18} />
              )}
              <span className="hidden min-w-0 flex-1 truncate xl:block">
                {face.line ? t('documents.line') : face.name}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </ScrollArea>
  )
}
