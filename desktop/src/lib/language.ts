import i18n from '@/i18n'
import { kept } from '@/lib/kept'

/** `system` follows the operating system; the others pin a language. */
export const LANGUAGES = ['system', 'en', 'ru'] as const
export type Language = (typeof LANGUAGES)[number]

const FALLBACK = 'en'
const choice = kept<Language>('rigger.language', LANGUAGES)

/** The language a choice comes to: the first of the system's that is spoken. */
function resolve(chosen: Language): string {
  if (chosen !== 'system') return chosen
  const spoken: readonly string[] = LANGUAGES
  const bases = navigator.languages.map((tag) => tag.split('-')[0]?.toLowerCase() ?? '')
  return bases.find((base) => base !== 'system' && spoken.includes(base)) ?? FALLBACK
}

/** Called once, before the first paint: the window never changes its language
 *  under the eye a moment in. */
export function initLanguage(): void {
  const tell = (language: string) => {
    // What hyphenation, screen readers and dowel's dates go by.
    document.documentElement.lang = language
  }
  i18n.on('languageChanged', tell)
  void i18n.changeLanguage(resolve(choice.read()))
  tell(i18n.language)
}

export function setLanguage(language: Language): void {
  choice.keep(language)
  void i18n.changeLanguage(resolve(language))
}

export const useLanguage = choice.use
