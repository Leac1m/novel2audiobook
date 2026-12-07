import { openPath } from '@tauri-apps/plugin-opener'
import { toast } from 'sonner'
import { useQuery } from '@tanstack/react-query'
import { ErrorDisplay } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { ipc } from '../../lib/ipc'

/** Versions, paths and tool status, with the two actions support needs (design.md §5.9). */
export function Diagnostics() {
  const { data, error, refetch } = useQuery({ queryKey: ['diagnostics'], queryFn: ipc.diagnostics })
  if (error) return <ErrorDisplay error={error} onRetry={() => void refetch()} />
  return (
    <section aria-labelledby="diag-h" className="space-y-3">
      <h2 id="diag-h" className="text-xl font-semibold">
        Diagnostics
      </h2>
      <pre
        className="max-h-96 overflow-auto whitespace-pre-wrap rounded-control bg-muted p-3 font-mono text-xs"
        aria-label="Diagnostics report"
      >
        {data?.text ?? 'Collecting…'}
      </pre>
      <div className="flex gap-2">
        <Button
          variant="outline"
          disabled={!data}
          onClick={() =>
            void navigator.clipboard
              .writeText(data?.text ?? '')
              .then(() =>
                toast.success('Diagnostics copied. They contain paths and versions only.'),
              )
              .catch(() =>
                toast.error('Could not copy. Select the text above and copy it by hand.'),
              )
          }
        >
          Copy diagnostics
        </Button>
        <Button
          variant="outline"
          disabled={!data}
          onClick={() =>
            void openPath(data?.logs_dir ?? '').catch(() =>
              toast.error('Could not open the logs folder.'),
            )
          }
        >
          Open logs folder
        </Button>
        <Button variant="ghost" onClick={() => void refetch()}>
          Check again
        </Button>
      </div>
    </section>
  )
}
