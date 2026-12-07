import { ListChecks } from 'lucide-react'
import { useState } from 'react'
import type { SectionDto } from '../../bindings/SectionDto'
import type { SelectionOpDto } from '../../bindings/SelectionOpDto'
import type { SectionKindDto } from '../../bindings/SectionKindDto'
import { Button } from '../../components/ui/button'
import { kindLabel } from './kinds'

function label(s: SectionDto): string {
  return s.number ? `${s.kind_label} ${s.number}: ${s.title}` : s.title
}

/** The selection summary and its controls: all, none, invert, a range and toggles by kind. */
export function SelectionMenu({
  summary,
  sections,
  onSelect,
}: {
  summary: string
  sections: SectionDto[]
  onSelect: (op: SelectionOpDto) => void
}) {
  const [open, setOpen] = useState(false)
  const [from, setFrom] = useState(0)
  const [to, setTo] = useState(Math.max(0, sections.length - 1))
  const kinds = [...new Set(sections.map((s) => s.kind))]
  return (
    <div className="relative">
      <Button variant="outline" size="sm" aria-expanded={open} onClick={() => setOpen(!open)}>
        <ListChecks /> {summary}
      </Button>
      {open && (
        <div className="absolute right-0 z-30 mt-1 w-96 space-y-3 rounded-dialog border border-border bg-popover p-4 text-sm shadow-lg">
          <div className="flex gap-2">
            <Button size="sm" variant="outline" onClick={() => onSelect({ type: 'all' })}>
              Select all
            </Button>
            <Button size="sm" variant="outline" onClick={() => onSelect({ type: 'none' })}>
              None
            </Button>
            <Button size="sm" variant="outline" onClick={() => onSelect({ type: 'invert' })}>
              Invert
            </Button>
          </div>
          <fieldset className="space-y-2">
            <legend className="font-medium">Select a range</legend>
            <label className="block">
              From
              <select
                value={from}
                onChange={(e) => setFrom(Number(e.target.value))}
                className="mt-1 block h-8 w-full rounded-control border border-input bg-background px-2"
              >
                {sections.map((s, i) => (
                  <option key={s.id} value={i}>
                    {String(i + 1).padStart(3, '0')} · {label(s)}
                  </option>
                ))}
              </select>
            </label>
            <label className="block">
              To
              <select
                value={to}
                onChange={(e) => setTo(Number(e.target.value))}
                className="mt-1 block h-8 w-full rounded-control border border-input bg-background px-2"
              >
                {sections.map((s, i) => (
                  <option key={s.id} value={i}>
                    {String(i + 1).padStart(3, '0')} · {label(s)}
                  </option>
                ))}
              </select>
            </label>
            <Button
              size="sm"
              onClick={() => onSelect({ type: 'range', from_order: from, to_order: to })}
            >
              Select this range
            </Button>
          </fieldset>
          <fieldset className="space-y-1">
            <legend className="font-medium">By kind</legend>
            {kinds.map((k: SectionKindDto) => (
              <div key={k} className="flex items-center justify-between">
                <span>{kindLabel(k)}</span>
                <span className="flex gap-1">
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => onSelect({ type: 'by_kind', kind: k, selected: true })}
                  >
                    Include all
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => onSelect({ type: 'by_kind', kind: k, selected: false })}
                  >
                    Exclude all
                  </Button>
                </span>
              </div>
            ))}
          </fieldset>
        </div>
      )}
    </div>
  )
}
