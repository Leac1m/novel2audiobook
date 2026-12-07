import { Scissors } from 'lucide-react'
import type { SectionPreviewDto } from '../../bindings/SectionPreviewDto'
import type { PosDto } from '../../bindings/PosDto'
import { Button } from '../../components/ui/button'
import { cn } from '../../lib/utils'

/**
 * Renders PreparedText exactly as the engine will read it. The view is read-only; in boundary
 * mode each paragraph's gutter offers "Start section here" (design.md §5.4).
 */
export function ReadingView({
  preview,
  size,
  boundaryMode,
  onSplit,
  onMergePrevious,
}: {
  preview: SectionPreviewDto
  size: number
  boundaryMode: boolean
  onSplit: (at: PosDto) => void
  onMergePrevious: () => void
}) {
  const firstParagraph = preview.text.items.findIndex((i) => i.type === 'paragraph')
  return (
    <article
      aria-label="Chapter text"
      className="mx-auto max-w-[66ch] rounded-dialog bg-card px-10 py-8 font-serif leading-[1.7] text-card-foreground"
      style={{ fontSize: size }}
    >
      {boundaryMode && (
        <div className="-mx-4 mb-6 flex items-center gap-3 border-b border-primary pb-2 font-sans text-sm">
          <span className="font-medium text-primary">Section starts here: {preview.title}</span>
          {preview.previous_section_id && (
            <Button size="xs" variant="outline" onClick={onMergePrevious}>
              Merge with previous
            </Button>
          )}
        </div>
      )}
      {preview.text.items.map((item, i) => {
        if (item.type === 'title') {
          return (
            <header key={i} className="mb-6">
              <div className="font-sans text-xs uppercase tracking-wide text-muted-foreground">
                Spoken title
              </div>
              <h2 className="text-[1.35em] font-semibold">{item.text}</h2>
            </header>
          )
        }
        if (item.type === 'scene_break') {
          return (
            <div key={i} className="my-6 text-center text-muted-foreground" aria-label="Pause">
              <span aria-hidden="true">⁂</span>
              <div className="font-sans text-xs">pause</div>
            </div>
          )
        }
        const anchor = preview.anchors[i]
        const isFirst = i === firstParagraph
        return (
          <div key={i} className="group relative mb-[1em]">
            <span
              aria-hidden="true"
              className={cn(
                'absolute -left-6 top-1 bottom-1 w-0.5 rounded bg-border group-hover:bg-primary',
              )}
            />
            {boundaryMode && anchor && !isFirst && (
              <button
                type="button"
                onClick={() => onSplit(anchor)}
                className="absolute -left-2 -top-[0.9em] z-10 hidden -translate-x-full items-center gap-1 rounded-control bg-primary px-2 py-0.5 font-sans text-xs text-primary-foreground group-hover:inline-flex focus-visible:inline-flex"
                aria-label={`Start a new section at paragraph ${i + 1}`}
              >
                <Scissors className="size-3" aria-hidden="true" /> Start section here
              </button>
            )}
            <p>{item.text}</p>
          </div>
        )
      })}
      {preview.text.items.length === 0 && (
        <p className="font-sans text-muted-foreground">
          There is no readable text in this section.
        </p>
      )}
    </article>
  )
}
