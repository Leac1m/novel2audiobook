import { FolderOpen } from 'lucide-react'
import { toast } from 'sonner'
import { toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { pickFolder } from '../../lib/dialogs'

/** Shows a folder path with Choose and Reset buttons. Used for the default and per-book folders. */
export function OutputFolder({
  value,
  fallback,
  onChange,
}: {
  value: string | null
  /** What applies when nothing is chosen, shown as plain text. */
  fallback: string
  onChange: (path: string | null) => Promise<unknown>
}) {
  const run = async (p: () => Promise<string | null>) => {
    try {
      const picked = await p()
      if (picked !== undefined) await onChange(picked)
    } catch (e) {
      toast.error(toAppError(e).message)
    }
  }
  return (
    <div className="flex flex-wrap items-center gap-3">
      <span
        className="min-w-0 flex-1 truncate rounded-control bg-muted px-3 py-2 font-mono text-xs"
        title={value ?? fallback}
      >
        {value ?? fallback}
      </span>
      <Button
        variant="outline"
        onClick={() =>
          void run(async () => {
            const p = await pickFolder('Choose where audiobooks are saved')
            return p ?? (undefined as unknown as null)
          })
        }
      >
        <FolderOpen /> Choose folder…
      </Button>
      {value && (
        <Button variant="ghost" onClick={() => void run(() => Promise.resolve(null))}>
          Use default
        </Button>
      )}
    </div>
  )
}
