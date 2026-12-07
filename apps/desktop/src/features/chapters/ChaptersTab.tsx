import { RotateCcw, Search } from 'lucide-react'
import { useMemo, useState } from 'react'
import { useParams } from 'react-router'
import { toast } from 'sonner'
import type { ChapterEditDto } from '../../bindings/ChapterEditDto'
import type { SectionDto } from '../../bindings/SectionDto'
import type { SectionKindDto } from '../../bindings/SectionKindDto'
import { Modal } from '../../components/Dialog'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { useChapterMap, useEditChapters, useRedetect, useSelectChapters } from '../../lib/queries'
import { ChapterTable, type EditField } from './ChapterTable'
import { Inspector } from './Inspector'
import { KIND_OPTIONS } from './kinds'
import { SelectionMenu } from './SelectionMenu'
import { WarningsPanel } from './WarningsPanel'

type Filter = {
  text: string
  kind: SectionKindDto | 'all'
  warnings: boolean
  included: 'all' | 'yes' | 'no'
}

export function applyFilter(sections: SectionDto[], f: Filter): SectionDto[] {
  const q = f.text.trim().toLowerCase()
  return sections.filter(
    (s) =>
      (q === '' ||
        s.title.toLowerCase().includes(q) ||
        (s.number ?? '').toLowerCase().includes(q)) &&
      (f.kind === 'all' || s.kind === f.kind) &&
      (!f.warnings || s.warnings.length > 0) &&
      (f.included === 'all' || (f.included === 'yes') === s.selected),
  )
}

/** Chapters tab: review, edit and choose what gets converted (design.md §5.3). */
export function ChaptersTab() {
  const { id = '' } = useParams()
  const { data: map, error, refetch } = useChapterMap(id)
  const edit = useEditChapters(id)
  const select = useSelectChapters(id)
  const redetect = useRedetect(id)
  const [filter, setFilter] = useState<Filter>({
    text: '',
    kind: 'all',
    warnings: false,
    included: 'all',
  })
  const [highlighted, setHighlighted] = useState<ReadonlySet<string>>(new Set())
  const [anchor, setAnchor] = useState<string | null>(null)
  const [focusedId, setFocusedId] = useState<string | null>(null)
  const [confirmRedetect, setConfirmRedetect] = useState(false)

  const sections = map?.sections
  const visible = useMemo(() => (sections ? applyFilter(sections, filter) : []), [sections, filter])
  const filtered = visible.length !== (sections?.length ?? 0)
  const warningCount = useMemo(
    () => (sections ?? []).reduce((n, s) => n + s.warnings.length, 0),
    [sections],
  )
  const focused = sections?.find((s) => s.id === focusedId) ?? null

  if (error)
    return (
      <div className="p-6">
        <ErrorDisplay error={error} onRetry={() => void refetch()} />
      </div>
    )
  if (!map || !sections) return <p className="p-6 text-muted-foreground">Reading the chapters…</p>

  const run = (p: Promise<unknown>) => p.catch((e: unknown) => toast.error(toAppError(e).message))
  const send = (e: ChapterEditDto) => run(edit.mutateAsync(e))

  const onHighlight = (rowId: string, mode: 'only' | 'toggle' | 'range') => {
    if (mode === 'only') {
      setHighlighted(new Set([rowId]))
      setAnchor(rowId)
    } else if (mode === 'toggle') {
      const n = new Set(highlighted)
      if (n.has(rowId)) n.delete(rowId)
      else n.add(rowId)
      setHighlighted(n)
      setAnchor(rowId)
    } else {
      const a = visible.findIndex((s) => s.id === (anchor ?? rowId))
      const b = visible.findIndex((s) => s.id === rowId)
      if (a >= 0 && b >= 0) {
        setHighlighted(new Set(visible.slice(Math.min(a, b), Math.max(a, b) + 1).map((s) => s.id)))
      }
    }
  }

  const onCommit = (rowId: string, field: EditField, value: string) => {
    if (field === 'title') void send({ type: 'set_title', section_id: rowId, title: value })
    else if (field === 'number') void send({ type: 'set_number', section_id: rowId, number: value })
    else void send({ type: 'set_kind', section_id: rowId, kind: value as SectionKindDto })
  }

  const onMove = (rowId: string, delta: -1 | 1) => {
    const ids = sections.map((s) => s.id)
    const i = ids.indexOf(rowId)
    const j = i + delta
    if (i < 0 || j < 0 || j >= ids.length) return
    ;[ids[i], ids[j]] = [ids[j] as string, ids[i] as string]
    void send({ type: 'reorder', section_ids: ids })
  }

  const resetOrder = () => {
    const byPos = [...sections].sort(
      (a, b) =>
        a.start.spine_index - b.start.spine_index || a.start.block_index - b.start.block_index,
    )
    void send({ type: 'reorder', section_ids: byPos.map((s) => s.id) })
  }

  const hi = [...highlighted]
  const setIncluded = (ids: string[], included: boolean) => {
    const toFlip = sections
      .filter((s) => ids.includes(s.id) && s.selected !== included)
      .map((s) => s.id)
    if (toFlip.length > 0) void run(select.mutateAsync({ type: 'toggle', section_ids: toFlip }))
  }

  return (
    <div className="flex min-h-0 flex-1">
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {map.notes.length > 0 && (
          <ul className="border-b border-border bg-muted px-6 py-2 text-sm">
            {map.notes.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
        )}
        <div className="flex flex-wrap items-center gap-2 px-6 py-3">
          <label className="relative">
            <span className="sr-only">Search titles</span>
            <Search
              className="pointer-events-none absolute left-2 top-2 size-4 text-muted-foreground"
              aria-hidden="true"
            />
            <input
              value={filter.text}
              onChange={(e) => setFilter({ ...filter, text: e.target.value })}
              placeholder="Search titles…"
              className="h-8 w-52 rounded-control border border-input bg-background pl-8 pr-2 text-sm"
            />
          </label>
          <select
            aria-label="Filter by kind"
            value={filter.kind}
            onChange={(e) => setFilter({ ...filter, kind: e.target.value as Filter['kind'] })}
            className="h-8 rounded-control border border-input bg-background px-2 text-sm"
          >
            <option value="all">All kinds</option>
            {KIND_OPTIONS.map((k) => (
              <option key={k.value} value={k.value}>
                {k.label}
              </option>
            ))}
          </select>
          <select
            aria-label="Filter by inclusion"
            value={filter.included}
            onChange={(e) =>
              setFilter({ ...filter, included: e.target.value as Filter['included'] })
            }
            className="h-8 rounded-control border border-input bg-background px-2 text-sm"
          >
            <option value="all">Included or not</option>
            <option value="yes">Included</option>
            <option value="no">Excluded</option>
          </select>
          <label className="flex items-center gap-1.5 text-sm">
            <input
              type="checkbox"
              checked={filter.warnings}
              onChange={(e) => setFilter({ ...filter, warnings: e.target.checked })}
              className="size-4 accent-[var(--primary)]"
            />
            {warningCount} {warningCount === 1 ? 'warning' : 'warnings'}
          </label>
          <WarningsPanel
            sections={sections}
            onGo={(sid) => {
              setFilter({ text: '', kind: 'all', warnings: false, included: 'all' })
              setFocusedId(sid)
              setHighlighted(new Set([sid]))
            }}
          />
          {!map.reading_order && (
            <span className="flex items-center gap-2 rounded-control bg-muted px-2 py-1 text-sm">
              Custom order: differs from reading order
              <Button variant="link" size="xs" onClick={resetOrder}>
                Reset
              </Button>
            </span>
          )}
          <div className="ml-auto flex items-center gap-2">
            <SelectionMenu
              summary={map.selection_summary}
              sections={sections}
              onSelect={(op) => void run(select.mutateAsync(op))}
            />
            <Button variant="outline" size="sm" onClick={() => setConfirmRedetect(true)}>
              <RotateCcw /> Re-detect…
            </Button>
          </div>
        </div>

        {visible.length === 0 ? (
          <p className="px-6 py-8 text-muted-foreground">No chapters match these filters.</p>
        ) : (
          <ChapterTable
            sections={visible}
            highlighted={highlighted}
            focusedId={focusedId}
            canMove={!filtered}
            onFocus={setFocusedId}
            onHighlight={onHighlight}
            onToggleIncluded={(rowId) =>
              void run(select.mutateAsync({ type: 'toggle', section_ids: [rowId] }))
            }
            onCommit={onCommit}
            onMove={onMove}
          />
        )}

        {hi.length > 1 && (
          <div
            role="toolbar"
            aria-label="Actions for highlighted chapters"
            className="mx-auto mb-4 flex items-center gap-2 rounded-dialog border border-border bg-popover px-4 py-2 shadow-lg"
          >
            <span className="text-sm">{hi.length} highlighted</span>
            <Button size="sm" variant="outline" onClick={() => setIncluded(hi, true)}>
              Include
            </Button>
            <Button size="sm" variant="outline" onClick={() => setIncluded(hi, false)}>
              Exclude
            </Button>
            <select
              aria-label="Set kind for highlighted"
              value=""
              onChange={(e) => {
                const kind = e.target.value as SectionKindDto
                if (kind)
                  for (const rid of hi) void send({ type: 'set_kind', section_id: rid, kind })
              }}
              className="h-8 rounded-control border border-input bg-background px-2 text-sm"
            >
              <option value="">Set kind…</option>
              {KIND_OPTIONS.map((k) => (
                <option key={k.value} value={k.value}>
                  {k.label}
                </option>
              ))}
            </select>
            <Button size="sm" variant="ghost" onClick={() => setHighlighted(new Set())}>
              Clear
            </Button>
          </div>
        )}
      </div>

      <Inspector
        section={focused}
        onRevert={(rid, field) => void send({ type: 'clear_override', section_id: rid, field })}
      />

      <Modal
        open={confirmRedetect}
        onOpenChange={setConfirmRedetect}
        title="Detect the chapters again?"
        description={
          map.user_modified
            ? 'This discards your edits to titles, numbers, kinds, order and boundaries, and chooses the chapters again.'
            : 'The chapters will be detected again. You have not edited this book, so nothing is lost.'
        }
        actions={
          <>
            <Button variant="outline" onClick={() => setConfirmRedetect(false)}>
              Keep my chapters
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                setConfirmRedetect(false)
                void run(redetect.mutateAsync())
              }}
            >
              Detect again
            </Button>
          </>
        }
      />
    </div>
  )
}
