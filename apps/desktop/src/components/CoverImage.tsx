import { convertFileSrc } from '@tauri-apps/api/core'
import { BookOpen } from 'lucide-react'
import { cn } from '../lib/utils'

/** A 2:3 cover with a hairline inner border so pale covers stay visible. */
export function CoverImage({
  path,
  title,
  className,
}: {
  path: string | null
  title: string
  className?: string
}) {
  return (
    <div
      className={cn(
        'relative aspect-[2/3] overflow-hidden rounded-[4px] bg-muted shadow-[var(--shadow-cover)]',
        className,
      )}
    >
      {path ? (
        <img
          src={convertFileSrc(path)}
          alt={`Cover of ${title}`}
          className="size-full object-cover"
        />
      ) : (
        <div
          className="flex size-full items-center justify-center text-muted-foreground"
          role="img"
          aria-label="No cover"
        >
          <BookOpen className="size-1/3" strokeWidth={1.25} aria-hidden="true" />
        </div>
      )}
      <div className="pointer-events-none absolute inset-0 rounded-[4px] ring-1 ring-inset ring-border" />
    </div>
  )
}
