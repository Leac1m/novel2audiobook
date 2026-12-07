import { Link } from 'react-router'
import { useJobsUi } from '../lib/jobs-store'
import { useQueue } from '../lib/queries'

/** Shows the active conversion on every screen, linking to the queue. */
export function ConversionDock() {
  const { data } = useQueue()
  const progress = useJobsUi((s) => s.progress)
  const running = data?.jobs.find((j) => j.status === 'running')
  const waiting = data?.jobs.filter((j) => j.status === 'queued').length ?? 0
  const paused = data?.paused_reason
  if (!running && !paused) return null
  const live = running ? progress[running.id] : undefined
  const pct =
    live?.percent ?? (running && running.total > 0 ? (running.done * 100) / running.total : 0)
  return (
    <Link
      to="/queue"
      className="block rounded-card border border-border bg-background p-3 text-sm hover:bg-muted"
      aria-label="Conversion in progress"
    >
      <div className="truncate font-medium">{running ? running.book_title : 'Queue paused'}</div>
      {running ? (
        <>
          <div
            className="mt-2 h-1.5 overflow-hidden rounded-full bg-muted"
            role="progressbar"
            aria-valuenow={Math.round(pct)}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <div className="h-full bg-primary" style={{ width: `${pct}%` }} />
          </div>
          <div className="mt-1 text-xs tabular-nums text-muted-foreground">
            Chapter {live?.itemIndex ?? running.done + 1}/{running.total} · {pct.toFixed(1)}%
            {waiting > 0 && ` · ${waiting} waiting`}
          </div>
        </>
      ) : (
        <div className="mt-1 text-xs text-warning">{paused}</div>
      )}
    </Link>
  )
}
