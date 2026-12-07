import { useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { channels, onBackendEvent } from './ipc'
import { useJobsUi } from './jobs-store'

/** Subscribes once to backend events: keeps queries fresh and feeds the live-progress store. */
export function useBackendSync(onCloseRequested?: () => void) {
  const qc = useQueryClient()
  useEffect(() => {
    const unlisten: (() => void)[] = []
    let cancelled = false
    const add = (p: Promise<() => void>) =>
      p.then((u) => (cancelled ? u() : unlisten.push(u))).catch(() => undefined)
    const ui = useJobsUi.getState()
    // `listen` throws outside Tauri (tests, plain browser); the app still renders.
    void Promise.resolve().then(() => {
      add(
        onBackendEvent(channels.jobsChanged, () => {
          void qc.invalidateQueries({ queryKey: ['queue'] })
          void qc.invalidateQueries({ queryKey: ['job-items'] })
        }),
      )
      add(
        onBackendEvent(channels.jobProgress, (e) => {
          if (e.type === 'job_progress') {
            ui.setProgress({
              jobId: e.job_id,
              bookId: e.book_id,
              itemIndex: e.item_index,
              total: e.total,
              currentTitle: e.current_title,
              percent: e.percent,
              etaSeconds: e.eta_seconds,
            })
          }
        }),
      )
      add(
        onBackendEvent(channels.queue, (e) => {
          ui.setQueuePaused(e.type === 'queue_paused' ? e.reason : null)
          void qc.invalidateQueries({ queryKey: ['queue'] })
        }),
      )
      add(
        onBackendEvent(channels.taskProgress, (e) => {
          if (e.type === 'task_progress') ui.setTask(e.task, e.percent)
        }),
      )
      if (onCloseRequested) add(onBackendEvent(channels.closeRequested, onCloseRequested))
    })
    return () => {
      cancelled = true
      unlisten.forEach((u) => u())
    }
  }, [qc, onCloseRequested])
}
