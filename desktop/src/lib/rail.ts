import { after, kept } from '@/lib/kept'

/** Whether the menu is drawn in full or as a column of icons: a habit of the
 *  person at this screen, so it is kept on this machine. */
const WIDTHS = ['full', 'compact'] as const
const rail = kept<(typeof WIDTHS)[number]>('rigger.rail', WIDTHS)

export const useRail = rail.use
export const toggleRail = () => rail.keep(after(WIDTHS, rail.read()))
