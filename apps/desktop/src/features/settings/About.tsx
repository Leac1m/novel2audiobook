import { openUrl } from '@tauri-apps/plugin-opener'
import { useState } from 'react'
import { toast } from 'sonner'
import { Modal } from '../../components/Dialog'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { useQueue, useSetAutoCheck, useUpdateCheck, useUpdateInfo } from '../../lib/queries'
import { UPDATE_TASK, useUpdateUi } from '../../lib/update-store'
import { TaskBar } from '../voice/TaskBar'

/** The app's version and updates (design.md §5.9, ADR-025). */
export function About() {
  const { data: info, error: infoError } = useUpdateInfo()
  const check = useUpdateCheck()
  const setAuto = useSetAutoCheck()
  const { data: queue } = useQueue()
  const { phase, version, error, download, install } = useUpdateUi()
  const [confirm, setConfirm] = useState(false)
  if (infoError) return <ErrorDisplay error={infoError} />
  if (!info) return null

  const update = check.data
  const converting = queue?.jobs.some((j) => j.status === 'running') ?? false
  const openReleases = () =>
    void openUrl(info.releases_url).catch(() =>
      toast.error(`Could not open your browser. The address is ${info.releases_url}`),
    )
  const status = check.isFetching
    ? 'Checking for updates…'
    : update
      ? null
      : check.isSuccess
        ? 'You have the newest version.'
        : null

  return (
    <div className="space-y-8">
      <section aria-labelledby="about-h">
        <h2 id="about-h" className="mb-2 text-xl font-semibold">
          novel2audiobook {info.current_version}
        </h2>
        <div className="flex items-center gap-3">
          {phase === 'idle' && (
            <Button
              variant="outline"
              disabled={check.isFetching}
              onClick={() => void check.refetch()}
            >
              Check for updates
            </Button>
          )}
          <p role="status" className="text-muted-foreground">
            {status}
          </p>
        </div>
        {check.error && !check.isFetching && (
          <div className="mt-3">
            <ErrorDisplay error={check.error} />
          </div>
        )}
        <label className="mt-4 flex items-start gap-3">
          <input
            type="checkbox"
            className="mt-1"
            checked={info.auto_check}
            disabled={setAuto.isPending}
            onChange={(e) =>
              setAuto.mutate(e.target.checked, {
                onError: (err) => toast.error(toAppError(err).message),
              })
            }
          />
          <span>
            Check for updates automatically
            <span className="block text-sm text-muted-foreground">
              Asks GitHub for the newest version when the app opens and once a day. Nothing about
              you or your books is sent, and nothing is downloaded until you choose to.
            </span>
          </span>
        </label>
      </section>

      {update && (
        <section
          aria-labelledby="update-h"
          className="space-y-3 rounded-card border border-border bg-card p-4"
        >
          <h2 id="update-h" className="text-xl font-semibold">
            Version {update.version} is available
          </h2>
          {update.notes && (
            <div className="max-h-64 overflow-auto whitespace-pre-wrap text-sm">{update.notes}</div>
          )}
          {error !== null && <ErrorDisplay error={error} />}
          {!info.can_install ? (
            <>
              <p className="text-muted-foreground">
                This copy of the app cannot update itself. Download the new version and install it.
              </p>
              <Button onClick={openReleases}>Open the download page</Button>
            </>
          ) : phase === 'downloading' ? (
            <TaskBar task={UPDATE_TASK} label="Downloading" />
          ) : phase === 'ready' || phase === 'installing' ? (
            <>
              <p className="text-muted-foreground">
                Version {version} is downloaded and verified. Your library, voices and audiobooks
                are kept.
              </p>
              <Button
                disabled={phase === 'installing'}
                onClick={() => (converting ? setConfirm(true) : void install(false))}
              >
                {phase === 'installing' ? 'Installing…' : 'Restart and update'}
              </Button>
            </>
          ) : (
            <div className="flex gap-2">
              <Button onClick={() => void download(update.version)}>Download update</Button>
              <Button variant="ghost" onClick={openReleases}>
                Open the download page
              </Button>
            </div>
          )}
        </section>
      )}

      <Modal
        open={confirm}
        onOpenChange={setConfirm}
        title="Update while converting?"
        description="The chapter being made now will be stopped and made again later. Finished chapters are saved, and you can resume from the queue after the restart."
        actions={
          <>
            <Button variant="outline" onClick={() => setConfirm(false)}>
              Keep converting
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                setConfirm(false)
                void install(true)
              }}
            >
              Stop and update
            </Button>
          </>
        }
      />
    </div>
  )
}
