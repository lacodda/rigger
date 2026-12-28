import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogActions,
  DialogBody,
  DialogClose,
  DialogDescription,
  DialogHeader,
  DialogPopup,
  DialogTitle,
} from '@/components/ui/dialog'
import { Progress } from '@/components/ui/progress'
import { Segment, SegmentedControl } from '@/components/ui/segmented-control'
import { Markdown } from '@/components/Markdown'
import {
  bringCommandLine,
  onUpdateProgress,
  setUpdateChannel,
  updateRigger,
  type Channel,
} from '@/lib/api'
import { openExternal } from '@/lib/open'
import { why } from '@/lib/problem'
import { queries } from '@/lib/query'

/** An early build: one numbered `2.0.0-alpha.3`. */
const EARLY = __APP_VERSION__.includes('-')

/**
 * What this window is and how it gets newer: its version, the line of releases
 * it follows, and the newer one with what it brings - installed on a press and
 * never without one.
 */
export function AboutDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const channel = useQuery({ ...queries.channel(), enabled: open }).data
  const update = useQuery({ ...queries.update(), enabled: open })
  const command = useQuery({ ...queries.commandLine(), enabled: open }).data
  const [share, setShare] = useState(0)

  useEffect(() => {
    if (!open) return
    const listening = onUpdateProgress(setShare)
    return () => void listening.then((stop) => stop()).catch(() => undefined)
  }, [open])

  const follow = useMutation({
    mutationFn: setUpdateChannel,
    onSuccess: async (followed) => {
      client.setQueryData(queries.channel().queryKey, followed)
      await client.resetQueries({ queryKey: queries.update().queryKey })
    },
  })
  const bring = useMutation({
    mutationFn: bringCommandLine,
    onSuccess: (now) => client.setQueryData(queries.commandLine().queryKey, now),
  })
  const install = useMutation({ mutationFn: updateRigger, onMutate: () => setShare(0) })

  const newer = update.data ?? null
  const problem = install.error ?? bring.error ?? follow.error ?? update.error
  return (
    // While it comes down, closing would only hide that rigger is about to
    // start again.
    <Dialog open={open} onOpenChange={(next) => (next || !install.isPending) && onOpenChange(next)}>
      <DialogPopup size={newer ? 'lg' : 'md'}>
        <DialogHeader action={EARLY && <Badge variant="info">{t('about.early')}</Badge>}>
          <DialogTitle>
            {t('app.name')} <span className="font-mono font-normal">{__APP_VERSION__}</span>
          </DialogTitle>
          <DialogDescription>{t('app.tagline')}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex flex-col items-start gap-1.5">
            <span className="text-xs text-dim">{t('about.channel')}</span>
            <SegmentedControl
              aria-label={t('about.channel')}
              value={channel ?? 'stable'}
              disabled={channel === undefined || follow.isPending || install.isPending}
              onValueChange={(next) => follow.mutate(next as Channel)}
            >
              <Segment value="stable">{t('about.stable')}</Segment>
              <Segment value="alpha">{t('about.alpha')}</Segment>
            </SegmentedControl>
            <p className="text-sm text-dim">
              {t(channel === 'alpha' ? 'about.alphaIs' : EARLY ? 'about.stays' : 'about.stableIs')}
            </p>
          </div>

          {command && (
            <div className="flex flex-col items-start gap-1.5">
              <span className="text-xs text-dim">{t('about.commandLine')}</span>
              <p>
                {command.version === null
                  ? t('about.commandLineNone')
                  : t('about.commandLineIs', { version: command.version })}
              </p>
              {command.brings !== null && (
                <Button disabled={bring.isPending} onClick={() => bring.mutate()}>
                  {t(bring.isPending ? 'about.bringing' : 'about.bring', {
                    version: command.brings,
                  })}
                </Button>
              )}
            </div>
          )}

          <div role="status" className="flex flex-col gap-2">
            {update.isFetching ? (
              <p className="text-dim">{t('about.looking')}</p>
            ) : newer ? (
              <>
                <h3 className="font-semibold">{t('about.newer', { version: newer.version })}</h3>
                <Markdown body={newer.notes} />
                <p className="text-sm text-dim">
                  {t(newer.installs ? 'about.how' : 'problem.notInstalled')}
                </p>
              </>
            ) : (
              update.isSuccess && <p>{t('about.newest')}</p>
            )}
          </div>
          {install.isPending && <Progress value={share * 100} label={t('about.updating')} />}
          {problem !== null && (
            <p role="alert" className="text-bad">
              {why(problem)}
            </p>
          )}
        </DialogBody>
        <DialogActions
          start={
            <Button
              disabled={update.isFetching || install.isPending}
              onClick={() => void update.refetch()}
            >
              {t('about.look')}
            </Button>
          }
        >
          <DialogClose render={<Button disabled={install.isPending} />}>
            {t('about.close')}
          </DialogClose>
          {newer &&
            (newer.installs ? (
              <Button
                variant="primary"
                disabled={install.isPending}
                onClick={() => install.mutate()}
              >
                {t(install.isPending ? 'about.updating' : 'about.install')}
              </Button>
            ) : (
              <Button variant="primary" onClick={() => openExternal(newer.page)}>
                {t('about.page')}
              </Button>
            ))}
        </DialogActions>
      </DialogPopup>
    </Dialog>
  )
}
