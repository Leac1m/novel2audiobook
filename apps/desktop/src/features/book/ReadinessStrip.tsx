import { CheckCircle2, CircleDashed, Loader2 } from 'lucide-react'
import { Link, useParams } from 'react-router'
import { useQuery } from '@tanstack/react-query'
import { ipc } from '../../lib/ipc'
import { useChapterMap, useQueue, useSetup } from '../../lib/queries'

type State = 'done' | 'active' | 'todo'

/** Four steps that double as navigation (design.md §5.2). */
export function ReadinessStrip() {
  const { id = '' } = useParams()
  const { data: map } = useChapterMap(id)
  const { data: setup } = useSetup()
  const { data: queue } = useQueue()
  const { data: out } = useQuery({
    queryKey: ['book-output', id],
    queryFn: () => ipc.bookOutput(id),
  })
  const job = queue?.jobs.find(
    (j) => j.book_id === id && ['running', 'queued', 'paused'].includes(j.status),
  )
  const selected = map?.sections.filter((s) => s.selected).length ?? 0
  const finished = (out?.files.length ?? 0) > 0 && !job
  const steps: { label: string; state: State; to: string }[] = [
    { label: 'Chapters reviewed', state: selected > 0 ? 'done' : 'todo', to: 'chapters' },
    { label: 'Voice chosen', state: setup?.last_voice ? 'done' : 'todo', to: 'voice' },
    job
      ? { label: `Converting ${job.done}/${job.total}`, state: 'active', to: '/queue' }
      : { label: 'Converting', state: finished ? 'done' : 'todo', to: '/queue' },
    { label: 'Audiobook', state: finished ? 'done' : 'todo', to: 'output' },
  ]
  return (
    <ol
      aria-label="Progress"
      className="flex flex-wrap items-center gap-x-2 gap-y-1 px-6 pb-3 text-sm"
    >
      {steps.map((s, i) => {
        const Icon =
          s.state === 'done' ? CheckCircle2 : s.state === 'active' ? Loader2 : CircleDashed
        return (
          <li key={s.label} className="flex items-center gap-2">
            {i > 0 && <span aria-hidden="true" className="h-px w-6 bg-border" />}
            <Link
              to={s.to}
              className="inline-flex items-center gap-1.5 hover:underline"
              data-state={s.state}
            >
              <Icon
                className={`size-4 ${s.state === 'done' ? 'text-success' : s.state === 'active' ? 'animate-spin text-primary' : 'text-muted-foreground'}`}
                aria-hidden="true"
              />
              <span className={s.state === 'todo' ? 'text-muted-foreground' : ''}>{s.label}</span>
              <span className="sr-only">
                {s.state === 'done'
                  ? '(done)'
                  : s.state === 'active'
                    ? '(in progress)'
                    : '(not yet)'}
              </span>
            </Link>
          </li>
        )
      })}
    </ol>
  )
}
