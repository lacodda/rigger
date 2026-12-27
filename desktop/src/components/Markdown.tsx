import { useMemo } from 'react'
import DOMPurify from 'dompurify'
import { marked } from 'marked'
import { cn } from 'dowel-ui'
import { openExternal } from '@/lib/open'

/** Text written as markdown, drawn. It is sanitised first: documents are
 *  written by assistants too, and this page can ask the backend for things.
 *  A link opens in the browser and never in the window. */
export function Markdown({ body, className }: { body: string; className?: string }) {
  const html = useMemo(() => DOMPurify.sanitize(marked.parse(body, { async: false })), [body])
  return (
    <div
      className={cn('prose', className)}
      onClick={(event) => {
        const link = event.target instanceof Element ? event.target.closest('a') : null
        if (link === null) return
        event.preventDefault()
        openExternal(link.href)
      }}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  )
}
