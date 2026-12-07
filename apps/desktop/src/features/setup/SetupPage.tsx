import { CheckCircle2, Circle } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { PageHeader } from '../../layout/PageHeader'
import { useAudio } from '../../lib/audio-store'
import { pickFolder } from '../../lib/dialogs'
import { ipc } from '../../lib/ipc'
import { useSetOutputRoot, useSetup } from '../../lib/queries'
import { EngineSetup } from '../voice/EngineSetup'
import { VoiceStudio } from '../voice/VoiceStudio'
import { isReady, stepsFor } from './steps'

/** First-run checklist: output folder, FFmpeg, Piper, a voice, then a test sample (design.md §5.7). */
export function SetupPage() {
  const { data: setup } = useSetup()
  const setRoot = useSetOutputRoot()
  const play = useAudio((s) => s.play)
  const [open, setOpen] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  if (!setup)
    return (
      <>
        <PageHeader title="Get ready to make audiobooks" />
        <p className="px-6 text-muted-foreground">Checking your computer…</p>
      </>
    )
  const steps = stepsFor(setup)
  const done = steps.filter((s) => s.done).length

  const chooseFolder = async () => {
    const p = await pickFolder('Where should audiobooks be saved?')
    if (p) setRoot.mutate(p)
  }
  const sample = async () => {
    if (!setup.last_voice) return
    setBusy(true)
    try {
      play(await ipc.voiceSample(setup.last_voice), 'Your first sample')
    } catch (e) {
      toast.error(toAppError(e).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <PageHeader title="Get ready to make audiobooks" />
      <div className="max-w-3xl space-y-4 px-6 pb-8">
        <p className="text-sm tabular-nums text-muted-foreground" aria-live="polite">
          {done} of {steps.length} complete
        </p>
        <div
          className="h-2 overflow-hidden rounded-full bg-muted"
          role="progressbar"
          aria-valuenow={done}
          aria-valuemin={0}
          aria-valuemax={steps.length}
        >
          <div
            className="h-full bg-primary transition-[width]"
            style={{ width: `${(done * 100) / steps.length}%` }}
          />
        </div>
        <ol className="space-y-3">
          {steps.map((s) => {
            const Icon = s.done ? CheckCircle2 : Circle
            const expanded = open === s.id
            return (
              <li key={s.id} className="rounded-card border border-border p-4">
                <div className="flex items-center gap-3">
                  <Icon
                    className={`size-5 shrink-0 ${s.done ? 'text-success' : 'text-muted-foreground'}`}
                    aria-hidden="true"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="font-medium">
                      {s.title}{' '}
                      <span className="sr-only">{s.done ? '(done)' : '(not done yet)'}</span>
                    </div>
                    <div className="truncate text-sm text-muted-foreground">{s.summary}</div>
                  </div>
                  {s.id === 'folder' ? (
                    <Button
                      size="sm"
                      variant={s.done ? 'outline' : 'default'}
                      onClick={() => void chooseFolder()}
                    >
                      {s.done ? 'Change' : 'Choose folder'}
                    </Button>
                  ) : (
                    <Button
                      size="sm"
                      variant={s.done ? 'outline' : 'default'}
                      aria-expanded={expanded}
                      onClick={() => setOpen(expanded ? null : s.id)}
                    >
                      {s.id === 'voice' ? 'Browse voices' : s.done ? 'Details' : 'Set up'}
                    </Button>
                  )}
                </div>
                {expanded && (
                  <div className="mt-4 border-t border-border pt-4">
                    {s.id === 'voice' ? <VoiceStudio /> : <EngineSetup />}
                  </div>
                )}
              </li>
            )
          })}
        </ol>
        {isReady(setup) && (
          <div className="rounded-card border border-primary/40 bg-selection p-4">
            <p className="font-medium">Everything is ready.</p>
            <p className="mb-3 text-sm text-muted-foreground">
              Hear a short sample with {setup.last_voice} to make sure it all works.
            </p>
            <div className="flex gap-2">
              <Button disabled={busy} onClick={() => void sample()}>
                {busy ? 'Generating…' : 'Play a sample'}
              </Button>
              <Button variant="outline" asChild>
                <Link to="/library">Import your first EPUB</Link>
              </Button>
            </div>
          </div>
        )}
      </div>
    </>
  )
}
