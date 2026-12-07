import { Button } from '../../components/ui/button'
import { ipc } from '../../lib/ipc'
import { useJobsUi } from '../../lib/jobs-store'

/** Progress of a named backend task (a download), with Cancel. Renders nothing when idle. */
export function TaskBar({ task, label }: { task: string; label: string }) {
  const has = useJobsUi((s) => task in s.tasks)
  const percent = useJobsUi((s) => s.tasks[task] ?? null)
  if (!has) return null
  return (
    <div className="flex items-center gap-3" role="status" aria-label={label}>
      <div className="h-2 flex-1 overflow-hidden rounded-full bg-muted">
        <div
          className={
            percent === null ? 'h-full w-1/3 animate-pulse bg-primary' : 'h-full bg-primary'
          }
          style={percent === null ? undefined : { width: `${Math.min(100, percent)}%` }}
        />
      </div>
      <span className="w-24 text-xs tabular-nums text-muted-foreground">
        {percent === null ? label : `${Math.round(percent)}%`}
      </span>
      <Button size="xs" variant="ghost" onClick={() => void ipc.cancelTask(task)}>
        Cancel
      </Button>
    </div>
  )
}
