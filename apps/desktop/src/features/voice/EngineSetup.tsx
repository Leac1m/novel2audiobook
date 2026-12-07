import { CheckCircle2, XCircle } from 'lucide-react'
import { toast } from 'sonner'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { pickFile, pickFolder } from '../../lib/dialogs'
import { ipc } from '../../lib/ipc'
import { useSetup, useSetupAction } from '../../lib/queries'
import { TaskBar } from './TaskBar'

function Row({ ok, children }: { ok: boolean; children: React.ReactNode }) {
  const Icon = ok ? CheckCircle2 : XCircle
  return (
    <li className="flex items-start gap-2 text-sm">
      <Icon
        className={`mt-0.5 size-4 shrink-0 ${ok ? 'text-success' : 'text-destructive'}`}
        aria-hidden="true"
      />
      <span>{children}</span>
    </li>
  )
}

/** Piper (managed or your own), FFmpeg and extra voice folders, each with a live check. */
export function EngineSetup() {
  const { data: setup, error, refetch } = useSetup()
  const act = useSetupAction()
  if (error) return <ErrorDisplay error={error} onRetry={() => void refetch()} />
  if (!setup) return <p className="text-muted-foreground">Checking the speech tools…</p>

  const run = (run: () => Promise<unknown>, task?: string, done?: string) =>
    act.mutate(
      { run, task },
      {
        onSuccess: () => done && toast.success(done),
        onError: (e) => toast.error(toAppError(e).message),
      },
    )
  const custom = setup.piper_mode === 'custom'

  return (
    <div className="space-y-6">
      <section aria-labelledby="piper-h" className="space-y-3">
        <h3 id="piper-h" className="text-lg font-semibold">
          Speech engine (Piper)
        </h3>
        <div
          role="radiogroup"
          aria-label="Piper source"
          className="inline-flex rounded-control border border-border p-0.5"
        >
          {(['managed', 'custom'] as const).map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={setup.piper_mode === m}
              onClick={() => {
                if (m === 'managed' && custom) run(() => ipc.setPiperExe(null))
                if (m === 'custom' && !custom) {
                  void pickFile('Choose the Piper program').then(
                    (p) => p && run(() => ipc.setPiperExe(p)),
                  )
                }
              }}
              className={`rounded-control px-3 py-1 text-sm ${setup.piper_mode === m ? 'bg-primary text-primary-foreground' : 'hover:bg-muted'}`}
            >
              {m === 'managed' ? 'Managed' : 'Use my own'}
            </button>
          ))}
        </div>
        {custom ? (
          <div className="space-y-2">
            <p className="break-all font-mono text-xs">{setup.custom_exe}</p>
            <Button
              size="sm"
              variant="outline"
              onClick={() =>
                void pickFile('Choose the Piper program').then(
                  (p) => p && run(() => ipc.setPiperExe(p)),
                )
              }
            >
              Change…
            </Button>
          </div>
        ) : (
          <div className="space-y-2">
            <p className="text-sm text-muted-foreground">
              {setup.managed.state === 'installed'
                ? `Installed, version ${setup.managed.version}.`
                : setup.managed.state === 'broken'
                  ? `The installed copy is damaged (${setup.managed.detail}). Install it again.`
                  : 'Not installed yet. The app downloads Piper once (about 25 MB).'}
            </p>
            <div className="flex gap-2">
              <Button
                size="sm"
                disabled={act.isPending}
                onClick={() =>
                  run(() => ipc.installRuntime(), 'runtime', 'Speech engine installed')
                }
              >
                {setup.managed.state === 'installed' ? 'Repair' : 'Install'}
              </Button>
              {setup.managed.state !== 'not_installed' && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={act.isPending}
                  onClick={() => run(() => ipc.uninstallRuntime())}
                >
                  Remove
                </Button>
              )}
            </div>
            <TaskBar task="runtime" label="Downloading…" />
          </div>
        )}
        <ul className="space-y-1">
          <Row ok={setup.health.ok}>{setup.health.message}</Row>
        </ul>
      </section>

      <section aria-labelledby="ffmpeg-h" className="space-y-3">
        <h3 id="ffmpeg-h" className="text-lg font-semibold">
          Audio tools (FFmpeg)
        </h3>
        <ul className="space-y-1">
          <Row ok={setup.ffmpeg.ok}>
            {setup.ffmpeg.ok
              ? `Found (${setup.ffmpeg.origin}): ${setup.ffmpeg.path}`
              : (setup.ffmpeg.message ?? 'FFmpeg was not found.')}
          </Row>
        </ul>
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="outline"
            disabled={act.isPending}
            onClick={() => run(() => ipc.installFfmpeg(), 'ffmpeg', 'FFmpeg installed')}
          >
            Download FFmpeg
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() =>
              void pickFile('Choose the ffmpeg program').then(
                (p) => p && run(() => ipc.setFfmpegPath(p)),
              )
            }
          >
            Use my own…
          </Button>
          {setup.ffmpeg.custom && (
            <Button size="sm" variant="ghost" onClick={() => run(() => ipc.setFfmpegPath(null))}>
              Stop using {setup.ffmpeg.custom.split(/[\\/]/).pop()}
            </Button>
          )}
        </div>
        <TaskBar task="ffmpeg" label="Downloading…" />
      </section>

      <section aria-labelledby="dirs-h" className="space-y-3">
        <h3 id="dirs-h" className="text-lg font-semibold">
          Voice folders you manage
        </h3>
        <p className="text-sm text-muted-foreground">
          Voices in these folders (an .onnx file with its .onnx.json) are listed alongside the
          downloaded ones. The app never changes them.
        </p>
        <ul className="space-y-1">
          {setup.voice_dirs.map((d) => (
            <li key={d} className="flex items-center gap-2">
              <span className="min-w-0 flex-1 truncate font-mono text-xs">{d}</span>
              <Button
                size="xs"
                variant="ghost"
                onClick={() => run(() => ipc.setVoiceDirs(setup.voice_dirs.filter((x) => x !== d)))}
              >
                Remove
              </Button>
            </li>
          ))}
        </ul>
        <Button
          size="sm"
          variant="outline"
          onClick={() =>
            void pickFolder('Choose a folder of voices').then(
              (p) => p && run(() => ipc.setVoiceDirs([...setup.voice_dirs, p])),
            )
          }
        >
          Add a folder…
        </Button>
      </section>
    </div>
  )
}
