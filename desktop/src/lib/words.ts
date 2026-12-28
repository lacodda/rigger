/** What a text says without the marks of its markdown. */
export const plain = (text: string): string => text.replaceAll('`', '').replaceAll('**', '')

/** Where a first clause may end, and how long one may be. */
const CLAUSE = /:\s|\.\s|;\s|\s[-—]\s/g
const SHORT = 12
const LONG = 90
/** Not in the middle of a bracket or of a quotation. */
const whole = (text: string): boolean =>
  ['()', '«»', '“”'].every(
    ([opens = '', closes = '']) => text.split(opens).length === text.split(closes).length,
  )

/** What a text begins with, in a few words. A line of a plan or a decision is
 *  often a paragraph, and its first clause says what it is about. */
export function opening(text: string): string {
  const line = plain(text.split('\n', 1)[0] ?? '')
  for (const { index } of line.matchAll(CLAUSE)) {
    if (index > LONG) break
    if (index >= SHORT && whole(line.slice(0, index))) return line.slice(0, index)
  }
  return line
}
