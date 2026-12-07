import { Minus, Plus, Scissors } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { cn } from '../../lib/utils'
import { useChapterMap, useEditChapters, useSectionPreview } from '../../lib/queries'
import { useUi } from '../../lib/ui-store'
import { ReadingView } from './ReadingView'

/** Preview tab: what will be read, and the boundary editor (design.md §5.4). */
export function PreviewTab() {
  const { id = '' } = useParams()
  const [params, setParams] = useSearchParams()
  const { data: map } = useChapterMap(id)
  const edit = useEditChapters(id)
  const [showAll, setShowAll] = useState(false)
  const [boundary, setBoundary] = useState(false)
  const size = useUi((s) => s.readingSize)
  const setSize = useUi((s) => s.setReadingSize)

  const list = useMemo(
    () => (map?.sections ?? []).filter((s) => showAll || s.selected),
    [map, showAll],
  )
  const wanted = params.get('section')
  const current = map?.sections.find((s) => s.id === wanted) ?? list[0] ?? map?.sections[0]
  const { data: preview, error, refetch } = useSectionPreview(id, current?.id)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement
      if (
        e.key.toLowerCase() === 'b' &&
        !e.ctrlKey &&
        !e.metaKey &&
        !/INPUT|SELECT|TEXTAREA/.test(t.tagName)
      ) {
        setBoundary((b) => !b)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  if (!map) return <p className="p-6 text-muted-foreground">Reading the chapters…</p>
  if (!current) return <p className="p-6 text-muted-foreground">This book has no sections.</p>

  const run = (p: Promise<unknown>) => p.catch((e: unknown) => toast.error(toAppError(e).message))

  return (
    <div className="flex min-h-0 flex-1">
      <nav
        aria-label="Sections"
        className="w-64 shrink-0 overflow-auto border-r border-border p-2 text-sm"
      >
        <label className="mb-2 flex items-center gap-1.5 px-2">
          <input
            type="checkbox"
            checked={showAll}
            onChange={(e) => setShowAll(e.target.checked)}
            className="size-4 accent-[var(--primary)]"
          />
          Show excluded too
        </label>
        <ul>
          {list.map((s) => (
            <li key={s.id}>
              <button
                type="button"
                aria-current={s.id === current.id}
                onClick={() => setParams({ section: s.id })}
                className={cn(
                  'w-full truncate rounded-control px-2 py-1.5 text-left hover:bg-muted',
                  s.id === current.id && 'bg-accent font-medium',
                  !s.selected && 'text-muted-foreground',
                )}
              >
                {s.title}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex flex-wrap items-center gap-3 border-b border-border px-6 py-2 text-sm">
          <span className="flex items-center gap-1">
            <Button
              size="icon-sm"
              variant="outline"
              aria-label="Smaller text"
              onClick={() => setSize(size - 2)}
            >
              <Minus />
            </Button>
            <span className="w-10 text-center tabular-nums">{size} px</span>
            <Button
              size="icon-sm"
              variant="outline"
              aria-label="Larger text"
              onClick={() => setSize(size + 2)}
            >
              <Plus />
            </Button>
          </span>
          <Button
            size="sm"
            variant={boundary ? 'default' : 'outline'}
            aria-pressed={boundary}
            onClick={() => setBoundary(!boundary)}
          >
            <Scissors /> Boundary mode (B)
          </Button>
          {preview && (
            <span className="text-muted-foreground tabular-nums">
              {preview.text.char_count.toLocaleString()} characters
            </span>
          )}
          {preview?.text.warnings.map((w) => (
            <span key={w} className="text-warning">
              {w}
            </span>
          ))}
        </div>
        <div className="min-h-0 flex-1 overflow-auto p-8">
          {error ? (
            <ErrorDisplay error={error} onRetry={() => void refetch()} />
          ) : !preview ? (
            <p className="text-muted-foreground">Preparing the text…</p>
          ) : (
            <ReadingView
              preview={preview}
              size={size}
              boundaryMode={boundary}
              onSplit={(at) =>
                void run(edit.mutateAsync({ type: 'split', section_id: current.id, at }))
              }
              onMergePrevious={() =>
                preview.previous_section_id &&
                void run(
                  edit.mutateAsync({
                    type: 'merge',
                    first: preview.previous_section_id,
                    second: current.id,
                  }),
                )
              }
            />
          )}
        </div>
      </div>
    </div>
  )
}
