import i18n from '@/i18n'

/** The lines of the splash that are words, by their class in `index.html`. */
const LINES = {
  tagline: 'app.tagline',
  status: 'splash.opening',
  tip: 'splash.tip',
} as const

/** Put the person's language into the splash `index.html` paints, before the
 *  window is shown. */
export function paintSplash(): void {
  const splash = document.getElementById('splash')
  for (const [line, key] of Object.entries(LINES)) {
    const place = splash?.querySelector(`.${line}`)
    if (place) place.textContent = i18n.t(key)
  }
}

/** When the bar of the painted splash set off, on the document's clock. */
let setOff: CSSNumberish | null | undefined

const sweepIn = (splash: Element | null) => splash?.getAnimations?.({ subtree: true })[0]

/** Take the painted splash down from under the one drawn in its place, whose
 *  bar goes on from where the painted one's was. */
export function takeOverSplash(drawn: Element | null): void {
  const painted = document.getElementById('splash')
  const sweep = sweepIn(drawn)
  setOff ??= sweepIn(painted)?.startTime ?? sweep?.startTime
  if (sweep && setOff != null) sweep.startTime = setOff
  painted?.remove()
}
