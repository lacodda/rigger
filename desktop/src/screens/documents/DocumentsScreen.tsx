import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { useLocation, useNavigate } from 'react-router'
import { EmptyState } from '@/components/ui/empty-state'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'
import { useRemembered } from '@/lib/remembered'
import { Editor } from '@/screens/documents/Editor'
import { Journal } from '@/screens/documents/Journal'
import { Places } from '@/screens/documents/Places'
import { Reader } from '@/screens/documents/Reader'
import { placeOf } from '@/screens/documents/shelf'
import { ShelfList } from '@/screens/documents/ShelfList'

/** What the line and its projects have written down: read, edited, and what
 *  each text said before. */
export function DocumentsScreen() {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const faces = useQuery(queries.faces())
  const [last, setLast] = useRemembered('documents/at', '')
  const { project, place } = placeOf(pathname)

  // Coming back from another screen is coming back to the text that was open.
  const bare = project === ''
  useEffect(() => {
    if (!bare) setLast(pathname)
    else if (last !== '') void navigate(last, { replace: true })
  }, [bare, last, navigate, pathname, setLast])

  if (faces.isPending || (bare && last !== '')) return <main aria-busy className="h-full" />
  // The line's own texts first: they are the rules of every project below.
  const places = (faces.data ?? []).toSorted((a, b) => Number(b.line) - Number(a.line))
  const face = places.find((one) => one.name === project) ?? places[0]
  if (face === undefined)
    return (
      <main className="grid h-full place-items-center p-8">
        {faces.isError ? (
          <EmptyState variant="error" title={t('documents.unread')} body={why(faces.error)} />
        ) : (
          <EmptyState title={t('today.nobody')} body={t('today.nobodyIs')} />
        )}
      </main>
    )
  if (place.at === 'text' && place.editing)
    return <Editor key={pathname} face={face} slug={place.slug} />
  return (
    <div className="grid h-full min-h-0 grid-cols-[auto_15.5rem_minmax(0,1fr)] xl:grid-cols-[184px_15.5rem_minmax(0,1fr)]">
      <Places faces={places} current={face.name} />
      <ShelfList key={face.name} face={face} place={place} />
      {place.at === 'text' ? (
        <Reader key={pathname} project={face.name} slug={place.slug} />
      ) : place.at === 'journal' ? (
        <Journal key={pathname} project={face.name} decision={place.decision} />
      ) : (
        <main className="grid h-full place-items-center p-8">
          <EmptyState title={t('documents.pick')} body={t('documents.pickIs')} />
        </main>
      )}
    </div>
  )
}
