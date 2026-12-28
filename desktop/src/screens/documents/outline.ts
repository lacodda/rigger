import { marked, type Tokens } from 'marked'
import { plain } from '@/lib/words'

export interface Heading {
  /** Which it is among the headings of the text, counted from zero. */
  at: number
  depth: number
  text: string
}

/** A text without the heading it opens with, when that only says the title the
 *  page has said already. */
export function untitled(body: string, title: string): string {
  const opens = /^\s*# ([^\n]*)\n?/.exec(body)
  return opens !== null && plain(opens[1] ?? '').trim() === title.trim()
    ? body.slice(opens[0].length)
    : body
}

/** The headings a text is found one's way by: its two upper levels. */
export function outline(body: string): Heading[] {
  const all = marked
    .lexer(body)
    .filter((token): token is Tokens.Heading => token.type === 'heading')
    .map(({ depth, text }, at) => ({ at, depth, text: plain(text) }))
  const top = Math.min(...all.map(({ depth }) => depth))
  return all.filter(({ depth }) => depth <= top + 1)
}
