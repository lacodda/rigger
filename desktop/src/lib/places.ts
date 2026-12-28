import { useEffect } from 'react'
import { screenAt, type Screen } from '@/app/screens'
import { useRemembered } from '@/lib/remembered'

/** Where the window was left, for the next start. */
const PLACE = 'rigger.place'

const NOWHERE: Readonly<Record<string, string>> = {}

/** The place the window opens at. */
export function start(): string {
  const left = localStorage.getItem(PLACE) ?? ''
  return screenAt(left) === undefined ? '/inbox' : left
}

/** Keeps where each screen is open: at which project, at which text. */
export function useKeepingPlaces(pathname: string): void {
  const [places, setPlaces] = useRemembered('places', NOWHERE)
  const at = screenAt(pathname)?.path
  useEffect(() => {
    if (at === undefined) return
    localStorage.setItem(PLACE, pathname)
    if (places[at] !== pathname) setPlaces({ ...places, [at]: pathname })
  }, [at, pathname, places, setPlaces])
}

/** Where the way to a screen leads: to what was open there. */
export function useWayTo(): (screen: Pick<Screen, 'path'>) => string {
  const [places] = useRemembered('places', NOWHERE)
  return (screen) => places[screen.path] ?? screen.path
}
