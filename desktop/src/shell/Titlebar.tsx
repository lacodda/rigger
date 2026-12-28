import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate } from 'react-router'
import { useQuery } from '@tanstack/react-query'
import { ArrowLeft, ArrowRight, ArrowUp, Bell, Search } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useCommand } from '@/components/ui/commands'
import { Kbd } from '@/components/ui/kbd'
import { ProductMark } from '@/components/ui/product-mark'
import { TitleBar, type WindowButtonsProps } from '@/components/ui/window-frame'
import { queries } from '@/lib/query'
import { AboutDialog } from '@/shell/AboutDialog'
import { Palette } from '@/shell/Palette'

/** The window's three buttons by name. */
function useWindowLabels(): WindowButtonsProps['labels'] {
  const { t } = useTranslation()
  return {
    minimize: t('window.minimize'),
    maximize: t('window.maximize'),
    restore: t('window.restore'),
    close: t('window.close'),
  }
}

/** The mark, the name and the version, which opens what is known of it: the
 *  channel it is updated from, and the newer one when there is one. */
export function Brand() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  // Asked once as the window opens; offline it is simply not known.
  const newer = useQuery(queries.update()).data
  return (
    <>
      <div className="flex shrink-0 items-center gap-2 pr-1.5">
        <ProductMark product="rigger" size={20} />
        <b className="font-semibold">{t('app.name')}</b>
        <Button
          size="xs"
          variant="ghost"
          className="border-transparent px-1 font-mono text-2xs text-faint"
          aria-label={t('about.open', { version: __APP_VERSION__ })}
          onClick={() => setOpen(true)}
        >
          {__APP_VERSION__}
          {newer && (
            <span className="inline-flex items-center gap-0.5 text-accent">
              <ArrowUp aria-hidden className="size-3" />
              {newer.version}
            </span>
          )}
        </Button>
      </div>
      <AboutDialog open={open} onOpenChange={setOpen} />
    </>
  )
}

/** The bar over a window with no record to work on: it can be moved, updated
 *  and closed. */
export function BareTitlebar() {
  return <TitleBar labels={useWindowLabels()} mark={<Brand />} />
}

export function Titlebar() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [searching, setSearching] = useState(false)
  const line = useQuery(queries.line()).data ?? []
  const red = line.flatMap((row) => row.checks).filter((one) => one.standing === 'red').length
  useCommand({
    id: 'palette',
    label: t('palette.open'),
    group: t('palette.actions'),
    keys: 'Mod+K',
    whileTyping: true,
    offered: false,
    run: () => setSearching(true),
  })

  return (
    <>
      <TitleBar
        labels={useWindowLabels()}
        mark={<Brand />}
        center={
          <Button
            className="w-90 max-w-full justify-start bg-soft font-normal text-faint"
            size="sm"
            onClick={() => setSearching(true)}
          >
            <Search aria-hidden />
            {t('palette.open')}
            <Kbd keys="Mod+K" className="ml-auto" />
          </Button>
        }
        actions={
          red > 0 && (
            <Button
              variant="icon"
              size="sm"
              render={<Link to="/today" />}
              aria-label={t('shell.red', { count: red })}
              title={t('shell.red', { count: red })}
            >
              <Bell aria-hidden />
              <span className="text-bad">{red}</span>
            </Button>
          )
        }
      >
        <div className="flex items-center">
          <Button
            variant="icon"
            size="icon-sm"
            aria-label={t('shell.back')}
            title={t('shell.back')}
            onClick={() => void navigate(-1)}
          >
            <ArrowLeft aria-hidden />
          </Button>
          <Button
            variant="icon"
            size="icon-sm"
            aria-label={t('shell.forward')}
            title={t('shell.forward')}
            onClick={() => void navigate(1)}
          >
            <ArrowRight aria-hidden />
          </Button>
        </div>
      </TitleBar>
      <Palette open={searching} onOpenChange={setSearching} />
    </>
  )
}
