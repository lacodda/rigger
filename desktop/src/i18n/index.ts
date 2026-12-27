import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import en from './locales/en.json'
import ru from './locales/ru.json'

// English is the source language, never a fallback for a missing translation:
// `tools/check-locales.mjs` holds the locales to one shape, so a gap fails the
// build instead of reaching a person as a stray English line.
void i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, ru: { translation: ru } },
  // The language itself is chosen in `lib/language.ts`, before the first paint.
  lng: 'en',
  fallbackLng: false,
  interpolation: { escapeValue: false },
})

export default i18n
