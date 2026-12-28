import { useTranslation } from 'react-i18next'

const DAY = 86_400_000

/** A day of the record, `2026-12-24`, as the noon of it here: a bare date is
 *  read as midnight in London, which west of it is the day before. */
export const dayOf = (date: string): Date => new Date(`${date.slice(0, 10)}T12:00:00`)

/** How many days have gone by since a day of the record. */
export function daysSince(date: string, now: Date = new Date()): number {
  const noon = new Date(now)
  noon.setHours(12, 0, 0, 0)
  return Math.max(0, Math.round((noon.getTime() - dayOf(date).getTime()) / DAY))
}

/** Days written in the window's language. */
export function useDays() {
  const { t, i18n } = useTranslation()
  const written = (options: Intl.DateTimeFormatOptions) => (day: Date | string) =>
    new Intl.DateTimeFormat(i18n.language, options).format(
      typeof day === 'string' ? dayOf(day) : day,
    )
  return {
    /** `24 December` */
    short: written({ day: 'numeric', month: 'long' }),
    /** `Thursday, 24 December` */
    long: written({ weekday: 'long', day: 'numeric', month: 'long' }),
    /** `December 2026` */
    month: written({ month: 'long', year: 'numeric' }),
    /** `24.12`, for a day among others */
    number: written({ day: '2-digit', month: '2-digit' }),
    /** `14:05`, of a moment and not of a day */
    time: (moment: string) =>
      new Intl.DateTimeFormat(i18n.language, { hour: '2-digit', minute: '2-digit' }).format(
        new Date(moment),
      ),
    /** `21 days`, or `today` */
    age: (days: number) => (days === 0 ? t('days.today') : t('days.count', { count: days })),
  }
}
