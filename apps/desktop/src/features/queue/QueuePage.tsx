import { AlertTriangle, ArrowDown, ArrowUp, Pause, Play, RotateCcw, X } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import type { JobDto } from '../../bindings/JobDto'
import { Modal } from '../../components/Dialog'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { StatusBadge } from '../../components/StatusBadge'
import { Button } from '../../components/ui/button'
import { PageHeader } from '../../layout/PageHeader'
import { ipc } from '../../lib/ipc'
import { useJobsUi } from '../../lib/jobs-store'
import { useJobAction, useJobItems, useQueue } from '../../lib/queries'
import { cn } from '../../lib/utils'
import { formatEta, isActive, jobBadge } from './jobStatus'

const TABS = ['All', 'Active', 'Failed', 'Completed'] as const
type Tab = (typeof TABS)[number]

function inTab(j: JobDto, t: Tab) {
  if (t === 'Active') return isActive(j.status)
  if (t === 'Failed') return j.failed > 0 || j.status === 'blocked'
  if (t === 'Completed') return j.status === 'completed' || j.status === 'completed_with_failures'
  return true
}

function Failures({ job }: { job: JobDto }) {
  const { data } = useJobItems(job.failed > 0 ? job.id : undefined)
  const act = useJobAction()
  const failed = (data ?? []).filter((i) => i.status === 'failed')
  if (job.failed === 0) return null
  const retry = (sections: string[]) =>
    act.mutate(() => ipc.retryJob(job.id, sections), {
      onError: (e) => toast.error(toAppError(e).message),
    })
  return (
    <div className="mt-3 rounded-control border border-warning/50 bg-muted p-3 text-sm">
      <p className="font-medium">
        {job.failed} {job.failed === 1 ? 'chapter' : 'chapters'} failed. Your other {job.done}{' '}
        {job.done === 1 ? 'chapter is' : 'chapters are'} saved.
      </p>
      <Button size="sm" className="mt-2" onClick={() => retry([])}>
        <RotateCcw /> Retry failed
      </Button>
      <details className="mt-2">
        <summary className="cursor-pointer text-muted-foreground">Which chapters</summary>
        <ul className="mt-2 space-y-2">
          {failed.map((i) => (
            <li key={i.section_id} className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <div className="font-medium">{i.title}</div>
                <div className="text-muted-foreground">
                  {i.error_message ?? 'It failed for an unknown reason.'}
                </div>
              </div>
              <Button size="xs" variant="outline" onClick={() => retry([i.section_id])}>
                Retry
              </Button>
            </li>
          ))}
        </ul>
      </details>
    </div>
  )
}

function JobRow({
  job,
  onCancel,
  index,
  count,
}: {
  job: JobDto
  onCancel: (j: JobDto) => void
  index: number
  count: number
}) {
  const act = useJobAction()
  const live = useJobsUi((s) => s.progress[job.id])
  const b = jobBadge(job.status)
  const run = (f: () => Promise<unknown>) =>
    act.mutate(f, { onError: (e) => toast.error(toAppError(e).message) })
  const pct =
    job.status === 'running' && live
      ? live.percent
      : job.total > 0
        ? (job.done * 100) / job.total
        : 0
  return (
    <li className="rounded-card border border-border p-4">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <Link to={`/book/${job.book_id}/chapters`} className="font-medium hover:underline">
            {job.book_title || 'Untitled'}
          </Link>
          <div className="text-xs text-muted-foreground">
            {job.voice || 'No voice'} · {job.preset}
          </div>
        </div>
        <StatusBadge status={b.status} label={b.label} />
        <span className="w-16 text-right text-sm tabular-nums">
          {job.done}/{job.total}
        </span>
        {job.status === 'running' && (
          <Button size="sm" variant="outline" onClick={() => run(() => ipc.pauseJob(job.id))}>
            <Pause /> Pause
          </Button>
        )}
        {(job.status === 'paused' || job.status === 'blocked') && (
          <Button size="sm" onClick={() => run(() => ipc.resumeJob(job.id))}>
            <Play /> Resume
          </Button>
        )}
        {isActive(job.status) && count > 1 && (
          <span className="flex">
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={`Move ${job.book_title} up`}
              disabled={index === 0}
              onClick={() => run(() => ipc.moveJob(job.id, index - 1))}
            >
              <ArrowUp />
            </Button>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={`Move ${job.book_title} down`}
              disabled={index === count - 1}
              onClick={() => run(() => ipc.moveJob(job.id, index + 1))}
            >
              <ArrowDown />
            </Button>
          </span>
        )}
        {isActive(job.status) && (
          <Button size="sm" variant="ghost" onClick={() => onCancel(job)}>
            <X /> Cancel
          </Button>
        )}
      </div>
      {job.status === 'running' && (
        <div className="mt-3">
          <div
            className="h-2 overflow-hidden rounded-full bg-muted"
            role="progressbar"
            aria-valuenow={Math.round(pct)}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <div className="h-full bg-primary" style={{ width: `${pct}%` }} />
          </div>
          <div className="mt-1 flex justify-between text-sm tabular-nums text-muted-foreground">
            <span>
              Chapter {live?.itemIndex ?? job.done + 1} of {job.total} · {pct.toFixed(1)}%
              {live?.currentTitle ? ` · ${live.currentTitle}` : ''}
            </span>
            <span>{formatEta(live?.etaSeconds)}</span>
          </div>
        </div>
      )}
      {job.block_reason && <p className="mt-2 text-sm text-destructive">{job.block_reason}</p>}
      <Failures job={job} />
    </li>
  )
}

/** The queue: banners for interruptions and blocked work, the list, and failure retry. */
export function QueuePage() {
  const { data, error, refetch } = useQueue()
  const act = useJobAction()
  const [tab, setTab] = useState<Tab>('All')
  const [cancelling, setCancelling] = useState<JobDto | null>(null)
  const [dismissed, setDismissed] = useState<Set<string>>(new Set())
  const liveReason = useJobsUi((s) => s.queuePaused)
  const reason = data?.paused_reason ?? liveReason

  const jobs = data?.jobs ?? []
  const interrupted = jobs.filter(
    (j) => j.interrupted && j.status === 'paused' && !dismissed.has(j.id),
  )
  const shown = jobs.filter((j) => inTab(j, tab))
  const activeIds = jobs.filter((j) => isActive(j.status)).map((j) => j.id)
  const resumeQueue = () => act.mutate(() => ipc.resumeQueue())

  return (
    <>
      <PageHeader title="Queue" />
      <div className="space-y-4 px-6 pb-6">
        {error && <ErrorDisplay error={error} onRetry={() => void refetch()} />}
        {interrupted.map((j) => (
          <div
            key={j.id}
            role="alert"
            className="flex items-start gap-3 rounded-card border border-warning/60 bg-muted p-4"
          >
            <AlertTriangle className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <div className="flex-1 text-sm">
              <p className="font-medium">
                Conversion of {j.book_title} was interrupted at chapter {j.done + 1}.
              </p>
              <p className="text-muted-foreground">
                All {j.done} finished {j.done === 1 ? 'chapter is' : 'chapters are'} saved.
              </p>
            </div>
            <Button size="sm" onClick={() => act.mutate(() => ipc.resumeJob(j.id))}>
              Resume
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setDismissed(new Set(dismissed).add(j.id))}
            >
              Dismiss
            </Button>
          </div>
        ))}
        {reason && !interrupted.length && (
          <div
            role="alert"
            className="flex items-start gap-3 rounded-card border border-destructive/50 bg-muted p-4"
          >
            <AlertTriangle className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <div className="flex-1 text-sm">
              <p className="font-medium">The queue is paused.</p>
              <p className="text-muted-foreground">{reason} No work was lost.</p>
            </div>
            <Button size="sm" variant="outline" asChild>
              <Link to="/settings">Open settings</Link>
            </Button>
            <Button size="sm" onClick={resumeQueue}>
              Resume
            </Button>
          </div>
        )}
        {activeIds.length > 0 && (
          <label className="flex w-fit items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={data?.stop_after_current ?? false}
              onChange={(e) => {
                const on = e.target.checked
                act.mutate(() => ipc.setStopAfterCurrent(on))
              }}
              className="size-4 accent-[var(--primary)]"
            />
            Stop after the current book
          </label>
        )}
        <div role="tablist" aria-label="Filter" className="flex gap-1 border-b border-border">
          {TABS.map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              aria-selected={tab === t}
              onClick={() => setTab(t)}
              className={cn(
                'border-b-2 px-3 py-2 text-sm',
                tab === t
                  ? 'border-primary font-medium text-primary'
                  : 'border-transparent text-muted-foreground hover:text-foreground',
              )}
            >
              {t} <span className="tabular-nums">({jobs.filter((j) => inTab(j, t)).length})</span>
            </button>
          ))}
        </div>
        {shown.length === 0 ? (
          <p className="py-6 text-muted-foreground">
            {jobs.length === 0
              ? 'Nothing is converting. Add a book to the queue from its page.'
              : 'Nothing here.'}
          </p>
        ) : (
          <ul className="space-y-3" aria-label="Conversions">
            {shown.map((j) => (
              <JobRow
                key={j.id}
                job={j}
                onCancel={setCancelling}
                index={activeIds.indexOf(j.id)}
                count={activeIds.length}
              />
            ))}
          </ul>
        )}
      </div>
      <Modal
        open={cancelling !== null}
        onOpenChange={(o) => !o && setCancelling(null)}
        title="Cancel this conversion?"
        description={`Chapters that are already finished stay saved${cancelling ? ` (${cancelling.done} of ${cancelling.total})` : ''}.`}
        actions={
          <>
            <Button variant="outline" onClick={() => setCancelling(null)}>
              Keep going
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                const j = cancelling
                setCancelling(null)
                if (j)
                  act.mutate(() => ipc.cancelJob(j.id), {
                    onError: (e) => toast.error(toAppError(e).message),
                  })
              }}
            >
              Cancel conversion
            </Button>
          </>
        }
      />
    </>
  )
}
