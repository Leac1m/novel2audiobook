import { useVirtualizer } from '@tanstack/react-virtual'
import { AlertTriangle, ArrowDown, ArrowUp } from 'lucide-react'
import { useRef, useState, type KeyboardEvent } from 'react'
import type { SectionDto } from '../../bindings/SectionDto'
import type { SectionKindDto } from '../../bindings/SectionKindDto'
import { EditedMarker } from '../../components/EditedMarker'
import { StatusBadge } from '../../components/StatusBadge'
import { cn } from '../../lib/utils'
import { KIND_OPTIONS } from './kinds'

export const ROW_HEIGHT = 40
export const GRID = '36px 52px 76px minmax(220px,1fr) 132px 80px 52px 96px'

export type EditField = 'title' | 'number' | 'kind'

export interface TableActions {
  onFocus: (id: string) => void
  onHighlight: (id: string, mode: 'only' | 'toggle' | 'range') => void
  onToggleIncluded: (id: string) => void
  onCommit: (id: string, field: EditField, value: string) => void
  onMove: (id: string, delta: -1 | 1) => void
}

interface Props extends TableActions {
  sections: SectionDto[]
  highlighted: ReadonlySet<string>
  focusedId: string | null
  /** True when rows are filtered or the order is not the output order, so moving is disabled. */
  canMove: boolean
}

function Cell({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn('truncate px-2', className)}>{children}</div>
}

function InlineInput({
  initial,
  label,
  onDone,
}: {
  initial: string
  label: string
  onDone: (value: string | null) => void
}) {
  const [v, setV] = useState(initial)
  return (
    <input
      autoFocus
      aria-label={label}
      value={v}
      onChange={(e) => setV(e.target.value)}
      onBlur={() => onDone(v)}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Enter') onDone(v)
        if (e.key === 'Escape') onDone(null)
      }}
      className="h-7 w-full rounded-control border border-ring bg-background px-1.5 text-sm"
    />
  )
}

function KindSelect({
  value,
  onDone,
}: {
  value: SectionKindDto
  onDone: (value: string | null) => void
}) {
  return (
    <select
      autoFocus
      aria-label="Kind"
      value={value}
      onChange={(e) => onDone(e.target.value)}
      onBlur={() => onDone(null)}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Escape') onDone(null)
      }}
      className="h-7 w-full rounded-control border border-ring bg-background px-1 text-sm"
    >
      {KIND_OPTIONS.map((k) => (
        <option key={k.value} value={k.value}>
          {k.label}
        </option>
      ))}
    </select>
  )
}

/** The virtualised chapter table (design.md §5.3): only the visible rows are in the DOM. */
export function ChapterTable({
  sections,
  highlighted,
  focusedId,
  canMove,
  onFocus,
  onHighlight,
  onToggleIncluded,
  onCommit,
  onMove,
}: Props) {
  const scroller = useRef<HTMLDivElement>(null)
  const [editing, setEditing] = useState<{ id: string; field: EditField } | null>(null)
  const virtualizer = useVirtualizer({
    count: sections.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 10,
    initialRect: { width: 1000, height: 600 },
  })

  const finish = (s: SectionDto, field: EditField, value: string | null) => {
    setEditing(null)
    if (value === null) return
    const current = field === 'title' ? s.title : field === 'number' ? (s.number ?? '') : s.kind
    if (value.trim() !== current) onCommit(s.id, field, value.trim())
  }

  const onKey = (e: KeyboardEvent<HTMLDivElement>, index: number) => {
    const s = sections[index]
    if (!s) return
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault()
      if (canMove) onMove(s.id, e.key === 'ArrowUp' ? -1 : 1)
      return
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      const next = sections[index + (e.key === 'ArrowDown' ? 1 : -1)]
      if (next) {
        onFocus(next.id)
        onHighlight(next.id, e.shiftKey ? 'range' : 'only')
        virtualizer.scrollToIndex(sections.indexOf(next))
      }
    } else if (e.key === ' ') {
      e.preventDefault()
      onToggleIncluded(s.id)
    } else if (e.key === 'Enter') {
      e.preventDefault()
      setEditing({ id: s.id, field: 'title' })
    }
  }

  return (
    <div
      role="table"
      aria-label="Chapters"
      aria-rowcount={sections.length + 1}
      className="flex min-h-0 flex-1 flex-col"
    >
      <div
        role="row"
        className="grid items-center border-b border-border bg-muted/50 text-xs font-medium text-muted-foreground"
        style={{ gridTemplateColumns: GRID, height: 32 }}
      >
        <Cell>
          <span className="sr-only">Included</span>
        </Cell>
        <Cell className="tabular-nums">#</Cell>
        <Cell>No.</Cell>
        <Cell>Title</Cell>
        <Cell>Kind</Cell>
        <Cell className="text-right">Chars</Cell>
        <Cell>
          <span className="sr-only">Warnings</span>
          <AlertTriangle className="size-3.5" aria-hidden="true" />
        </Cell>
        <Cell>Audio</Cell>
      </div>
      <div
        ref={scroller}
        role="rowgroup"
        className="min-h-0 flex-1 overflow-auto"
        data-testid="chapter-scroll"
      >
        <div style={{ height: virtualizer.getTotalSize(), position: 'relative' }}>
          {virtualizer.getVirtualItems().map((v) => {
            const s = sections[v.index]
            if (!s) return null
            const isHi = highlighted.has(s.id)
            const isEditing = (f: EditField) => editing?.id === s.id && editing.field === f
            return (
              <div
                key={s.id}
                role="row"
                aria-rowindex={v.index + 2}
                aria-selected={isHi}
                tabIndex={focusedId === s.id ? 0 : -1}
                data-row-id={s.id}
                onKeyDown={(e) => onKey(e, v.index)}
                onFocus={() => onFocus(s.id)}
                onClick={(e) =>
                  onHighlight(
                    s.id,
                    e.shiftKey ? 'range' : e.ctrlKey || e.metaKey ? 'toggle' : 'only',
                  )
                }
                className={cn(
                  'group absolute left-0 grid w-full items-center border-b border-border text-sm outline-none',
                  isHi ? 'bg-accent' : 'hover:bg-muted/60',
                  focusedId === s.id && 'ring-2 ring-inset ring-ring',
                  !s.selected && 'text-muted-foreground',
                )}
                style={{ gridTemplateColumns: GRID, height: ROW_HEIGHT, top: v.start }}
              >
                <Cell>
                  <input
                    type="checkbox"
                    aria-label={`Include ${s.title}`}
                    checked={s.selected}
                    onClick={(e) => e.stopPropagation()}
                    onChange={() => onToggleIncluded(s.id)}
                    className="size-4 accent-[var(--primary)]"
                  />
                </Cell>
                <Cell className="tabular-nums text-muted-foreground">
                  {String(s.order + 1).padStart(3, '0')}
                </Cell>
                <Cell className="tabular-nums">
                  <span onDoubleClick={() => setEditing({ id: s.id, field: 'number' })}>
                    {isEditing('number') ? (
                      <InlineInput
                        initial={s.number ?? ''}
                        label="Chapter number"
                        onDone={(val) => finish(s, 'number', val)}
                      />
                    ) : (
                      (s.number ?? '—')
                    )}
                  </span>
                </Cell>
                <Cell>
                  <span
                    className="flex items-center gap-1.5"
                    onDoubleClick={() => setEditing({ id: s.id, field: 'title' })}
                  >
                    {isEditing('title') ? (
                      <InlineInput
                        initial={s.title}
                        label="Title"
                        onDone={(val) => finish(s, 'title', val)}
                      />
                    ) : (
                      <>
                        <span className="truncate" title={s.title}>
                          {s.title}
                        </span>
                        {s.edited && <EditedMarker detected={s.detected_title} />}
                      </>
                    )}
                  </span>
                </Cell>
                <Cell>
                  <span onDoubleClick={() => setEditing({ id: s.id, field: 'kind' })}>
                    {isEditing('kind') ? (
                      <KindSelect value={s.kind} onDone={(val) => finish(s, 'kind', val)} />
                    ) : (
                      s.kind_label
                    )}
                  </span>
                </Cell>
                <Cell className="text-right tabular-nums">{s.chars.toLocaleString()}</Cell>
                <Cell>
                  {s.warnings.length > 0 && (
                    <span
                      className="inline-flex items-center gap-0.5 text-warning"
                      title={s.warnings.map((w) => w.message).join('\n')}
                    >
                      <AlertTriangle className="size-3.5" aria-hidden="true" />
                      <span className="text-xs">{s.warnings.length}</span>
                      <span className="sr-only">warnings</span>
                    </span>
                  )}
                </Cell>
                <Cell>
                  <span className="flex items-center justify-between gap-1">
                    {s.selected ? (
                      <span className="text-muted-foreground">—</span>
                    ) : (
                      <StatusBadge status="excluded" label="Excluded" className="text-xs" />
                    )}
                    <span className="hidden items-center group-hover:flex group-focus-within:flex">
                      <button
                        type="button"
                        aria-label={`Move ${s.title} up`}
                        disabled={!canMove || v.index === 0}
                        onClick={(e) => {
                          e.stopPropagation()
                          onMove(s.id, -1)
                        }}
                        className="rounded p-0.5 hover:bg-accent disabled:opacity-30"
                      >
                        <ArrowUp className="size-3.5" />
                      </button>
                      <button
                        type="button"
                        aria-label={`Move ${s.title} down`}
                        disabled={!canMove || v.index === sections.length - 1}
                        onClick={(e) => {
                          e.stopPropagation()
                          onMove(s.id, 1)
                        }}
                        className="rounded p-0.5 hover:bg-accent disabled:opacity-30"
                      >
                        <ArrowDown className="size-3.5" />
                      </button>
                    </span>
                  </span>
                </Cell>
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
