import { useLayoutEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { ProductMark } from '@/components/ui/product-mark'
import { Splash as SplashScreen } from '@/components/ui/splash'
import { takeOverSplash } from '@/lib/splash'

/** What the window shows while the record is being looked at: the picture
 *  `index.html` painted before React started, line for line, so that nothing
 *  jumps when this one takes over. */
export function Splash() {
  const { t } = useTranslation()
  const box = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => takeOverSplash(box.current), [])

  return (
    <div ref={box} className="contents">
      <SplashScreen
        mark={<ProductMark product="rigger" size={56} />}
        name={t('app.name')}
        tagline={t('app.tagline')}
        version={`v${__APP_VERSION__}`}
        status={t('splash.opening')}
        tip={t('splash.tip')}
      />
    </div>
  )
}
