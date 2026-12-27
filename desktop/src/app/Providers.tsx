import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { QueryClientProvider, type QueryClient } from '@tanstack/react-query'
import { CSPProvider } from '@base-ui/react/csp-provider'
import { LocaleProvider } from 'dowel-ui'
import { Toaster } from '@/components/Toaster'

/**
 * Everything the window is drawn inside, apart from the router: `main.tsx` and
 * the tests draw one tree.
 */
export function Providers({ client, children }: { client: QueryClient; children: ReactNode }) {
  const { i18n } = useTranslation()
  return (
    // Base UI makes no `<style>` of its own: the window's CSP refuses one made
    // at run time, and the rule it would hold is in dowel's theme.
    <CSPProvider disableStyleElements>
      <QueryClientProvider client={client}>
        {/* Dates and numbers in the window's language, not the machine's. */}
        <LocaleProvider locale={i18n.language}>
          <Toaster>{children}</Toaster>
        </LocaleProvider>
      </QueryClientProvider>
    </CSPProvider>
  )
}
