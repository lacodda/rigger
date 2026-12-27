import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Toast,
  ToastAction,
  ToastClose,
  ToastDescription,
  ToastProvider,
  ToastTitle,
  ToastViewport,
  useToastManager,
} from '@/components/ui/toast'

/** What was done, said in the corner for a moment. */
export function Toaster({ children }: { children: ReactNode }) {
  return (
    <ToastProvider>
      {children}
      <ToastViewport>
        <Raised />
      </ToastViewport>
    </ToastProvider>
  )
}

function Raised() {
  const { t } = useTranslation()
  const { toasts } = useToastManager()
  return toasts.map((toast) => (
    <Toast key={toast.id} toast={toast}>
      <ToastTitle className="pr-6" />
      <ToastDescription />
      {toast.actionProps && <ToastAction />}
      <ToastClose aria-label={t('window.close')} />
    </Toast>
  ))
}
