import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation } from 'react-router'
import { ErrorBoundary } from '@/components/ui/error-boundary'

/** A screen that broke says so in its own place, and going to another one
 *  clears it. */
export function Crash({ children }: { children: ReactNode }) {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  return (
    <ErrorBoundary
      resetKey={pathname}
      labels={{
        title: t('crash.title'),
        body: t('crash.body'),
        details: t('crash.details'),
        retry: t('crash.retry'),
      }}
    >
      {children}
    </ErrorBoundary>
  )
}
