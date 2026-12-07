import { openPath } from '@tauri-apps/plugin-opener'
import { FolderOpen, Play, RefreshCw } from 'lucide-react'
import { useState } from 'react'
import { useParams } from 'react-router'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
import { Modal } from '../../components/Dialog'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { StatusBadge } from '../../components/StatusBadge'
import { Button } from '../../components/ui/button'
import { useAudio } from '../../lib/audio-store'
import { ipc } from '../../lib/ipc'
import { useJobsUi } from '../../lib/jobs-store'
import { TaskBar } from '../voice/TaskBar'
import { useOutputRoot, useSetBookOutputRoot } from '../../lib/queries'
import { OutputFolder } from '../settings/OutputFolder'

function fmt(s: number) {
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = s % 60
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
    : `${m}:${String(sec).padStart(2, '0')}`
}

/** Output tab: where the audio goes, the finished chapter files, and regenerate (design.md §5.8). */
export function OutputTab() {
  const { id = '' } = useParams()
  const qc = useQueryClient()
  const out = useQuery({ queryKey: ['book-output', id], queryFn: () => ipc.bookOutput(id) })
  const book = useQuery({ queryKey: ['book', id], queryFn: () => ipc.getBook(id) })
  const root = useOutputRoot()
  const setRoot = useSetBookOutputRoot()
  const play = useAudio((s) => s.play)
  const [picked, setPicked] = useState<Set<string>>(new Set())
  const [confirm, setConfirm] = useState(false)
  const [building, setBuilding] = useState(false)
  const build = async () => {
    setBuilding(true)
    useJobsUi.getState().setTask(`m4b:${id}`, null)
    try {
      await ipc.buildM4b(id)
      toast.success('The audiobook file is ready')
    } catch (e) {
      toast.error(toAppError(e).message)
    } finally {
      useJobsUi.getState().clearTask(`m4b:${id}`)
      setBuilding(false)
      void qc.invalidateQueries({ queryKey: ['book-output', id] })
    }
  }

  if (out.error)
    return (
      <div className="p-6">
        <ErrorDisplay error={out.error} onRetry={() => void out.refetch()} />
      </div>
    )
  const data = out.data
  const m4b = data?.m4b
  const files = data?.files ?? []
  const stale = files.filter((f) => f.status === 'stale')
  const total = files.reduce((n, f) => n + f.duration_seconds, 0)
  const toggle = (sid: string) => {
    const n = new Set(picked)
    if (n.has(sid)) n.delete(sid)
    else n.add(sid)
    setPicked(n)
  }
  const regenerate = async () => {
    setConfirm(false)
    try {
      await ipc.regenerate(data?.job_id ?? '', [...picked])
      setPicked(new Set())
      toast.success('Regenerating the chosen chapters')
      void qc.invalidateQueries({ queryKey: ['queue'] })
    } catch (e) {
      toast.error(toAppError(e).message)
    }
  }

  return (
    <div className="max-w-4xl space-y-6 p-6">
      <section aria-labelledby="folder-h" className="space-y-2">
        <h2 id="folder-h" className="text-xl font-semibold">
          Audiobook folder
        </h2>
        <p className="text-muted-foreground">
          Where this book’s audio is saved. By default it uses the folder from Settings.
        </p>
        {book.data && (
          <OutputFolder
            value={book.data.output_root}
            fallback={root.data ?? 'The default folder (not chosen yet)'}
            onChange={(p) => setRoot.mutateAsync({ id, path: p })}
          />
        )}
      </section>

      <section aria-labelledby="m4b-h" className="space-y-2 rounded-card border border-border p-4">
        <h2 id="m4b-h" className="text-lg font-semibold">
          Audiobook file (M4B)
        </h2>
        {m4b?.status === 'completed' ? (
          <p className="text-sm">
            Built · {fmt(m4b.duration_seconds)} · {m4b.size_mb.toFixed(0)} MB
            <span className="block break-all font-mono text-xs text-muted-foreground">
              {m4b.path}
            </span>
          </p>
        ) : m4b?.status === 'failed' ? (
          <div role="alert" className="rounded-control border border-destructive/40 p-3 text-sm">
            <p className="font-medium text-destructive">
              Building the M4B failed. Your MP3 chapter files are untouched.
            </p>
            {m4b.error && <p className="mt-1 text-muted-foreground">{m4b.error}</p>}
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">
            Not built. This joins your finished chapters into one audiobook file with chapter marks.
          </p>
        )}
        {building && <TaskBar task={`m4b:${id}`} label="Building…" />}
        <div className="flex gap-2">
          <Button size="sm" disabled={files.length === 0 || building} onClick={() => void build()}>
            {building
              ? 'Building…'
              : m4b?.status === 'completed'
                ? 'Rebuild M4B'
                : m4b?.status === 'failed'
                  ? 'Try again'
                  : 'Build M4B'}
          </Button>
          {m4b?.status === 'completed' && m4b.path && (
            <Button
              size="sm"
              variant="outline"
              onClick={() =>
                void openPath(m4b.path ?? '').catch(() => toast.error('Could not open the file.'))
              }
            >
              <Play /> Play
            </Button>
          )}
        </div>
      </section>

      <section aria-labelledby="files-h" className="space-y-3">
        <div className="flex flex-wrap items-center gap-3">
          <h2 id="files-h" className="text-lg font-semibold">
            Chapter files
          </h2>
          {files.length > 0 && (
            <span className="text-sm tabular-nums text-muted-foreground">
              {files.length} files · {fmt(total)}
            </span>
          )}
          <span className="ml-auto flex gap-2">
            {picked.size > 0 && (
              <Button size="sm" variant="outline" onClick={() => setConfirm(true)}>
                <RefreshCw /> Regenerate {picked.size} selected
              </Button>
            )}
            {data?.output_dir && (
              <Button
                size="sm"
                variant="outline"
                onClick={() =>
                  void openPath(data.output_dir ?? '').catch(() =>
                    toast.error('Could not open the folder.'),
                  )
                }
              >
                <FolderOpen /> Open folder
              </Button>
            )}
          </span>
        </div>
        {stale.length > 0 && (
          <div
            role="status"
            className="flex items-center gap-3 rounded-control border border-warning/50 bg-muted p-3 text-sm"
          >
            <span className="flex-1">
              {stale.length} {stale.length === 1 ? 'chapter has' : 'chapters have'} changed since
              the audio was made. Nothing is remade unless you ask.
            </span>
            <Button
              size="sm"
              onClick={() => {
                setPicked(new Set(stale.map((f) => f.section_id)))
                setConfirm(true)
              }}
            >
              Regenerate {stale.length}
            </Button>
          </div>
        )}
        {files.length === 0 ? (
          <p className="text-muted-foreground">No chapters have been converted yet.</p>
        ) : (
          <ul
            className="divide-y divide-border rounded-card border border-border"
            aria-label="Chapter files"
          >
            {files.map((f) => (
              <li key={f.section_id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <input
                  type="checkbox"
                  aria-label={`Select ${f.file_name}`}
                  checked={picked.has(f.section_id)}
                  onChange={() => toggle(f.section_id)}
                  className="size-4 accent-[var(--primary)]"
                />
                <span className="min-w-0 flex-1 truncate font-mono text-xs" title={f.file_name}>
                  {f.file_name}
                </span>
                <span className="w-14 text-right tabular-nums">{fmt(f.duration_seconds)}</span>
                <span className="w-16 text-right tabular-nums text-muted-foreground">
                  {f.size_mb.toFixed(1)} MB
                </span>
                <StatusBadge
                  status={
                    f.status === 'completed'
                      ? 'completed'
                      : f.status === 'stale'
                        ? 'stale'
                        : 'failed'
                  }
                  label={
                    f.status === 'completed'
                      ? 'Completed'
                      : f.status === 'stale'
                        ? 'Out of date'
                        : 'File missing'
                  }
                />
                {f.status === 'stale' && (
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => {
                      setPicked(new Set([f.section_id]))
                      setConfirm(true)
                    }}
                  >
                    Regenerate
                  </Button>
                )}
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={`Play ${f.file_name}`}
                  disabled={f.status !== 'completed'}
                  onClick={() => play(f.path, f.title || f.file_name)}
                >
                  <Play />
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <Modal
        open={confirm}
        onOpenChange={setConfirm}
        title="Regenerate these chapters?"
        description="The files below will be replaced with newly made audio."
        actions={
          <>
            <Button variant="outline" onClick={() => setConfirm(false)}>
              Keep the files
            </Button>
            <Button variant="destructive" onClick={() => void regenerate()}>
              Replace {picked.size} files
            </Button>
          </>
        }
      >
        <ul className="max-h-40 overflow-auto font-mono text-xs">
          {files
            .filter((f) => picked.has(f.section_id))
            .map((f) => (
              <li key={f.section_id}>{f.file_name}</li>
            ))}
        </ul>
      </Modal>
    </div>
  )
}
