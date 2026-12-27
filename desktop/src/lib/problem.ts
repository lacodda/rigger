import i18n from '@/i18n'
import type { Problem } from '@/lib/api/generated/Problem'

const isProblem = (cause: unknown): cause is Problem =>
  typeof cause === 'object' && cause !== null && typeof (cause as Problem).kind === 'string'

/**
 * Why something did not come about, for a person. What the record refuses is
 * said as the command line would have printed it, in English; the rest has a
 * sentence of its own.
 */
export function why(cause: unknown): string {
  if (!isProblem(cause)) return cause instanceof Error ? cause.message : String(cause)
  switch (cause.kind) {
    case 'refused':
      return cause.said
    case 'no-answer':
      return i18n.t('problem.noAnswer', { cause: cause.cause })
    case 'asked-too-often':
      return i18n.t('problem.askedTooOften')
    case 'not-signed':
      return i18n.t('problem.notSigned')
    case 'not-installed':
      return i18n.t('problem.notInstalled')
    case 'nothing-newer':
      return i18n.t('problem.nothingNewer')
    case 'not-put-in-place':
      return i18n.t('problem.notPutInPlace', { cause: cause.cause })
  }
}
