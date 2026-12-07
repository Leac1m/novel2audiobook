import { AlertTriangle } from 'lucide-react'
import { useState } from 'react'
import type { SectionDto } from '../../bindings/SectionDto'
import { Button } from '../../components/ui/button'

const GROUPS: Record<string, string> = {
  DUPLICATE_TITLE: 'Duplicate titles',
  DUPLICATE_NUMBER: 'Duplicate numbers',
  NUMBER_GAP: 'Numbering gaps',
  LOW_CONFIDENCE: 'Unsure detections',
  UNRESOLVED_BOUNDARY: 'Boundaries to check',
  EMPTY_SECTION: 'Empty sections',
}

/** All warnings grouped by kind; choosing one jumps to its chapter. */
export function WarningsPanel({
  sections,
  onGo,
}: {
  sections: SectionDto[]
  onGo: (id: string) => void
}) {
  const [open, setOpen] = useState(false)
  const groups = new Map<string, { s: SectionDto; message: string }[]>()
  for (const s of sections) {
    for (const w of s.warnings) {
      const list = groups.get(w.code) ?? []
      list.push({ s, message: w.message })
      groups.set(w.code, list)
    }
  }
  const total = [...groups.values()].reduce((n, g) => n + g.length, 0)
  if (total === 0) return null
  return (
    <div className="relative">
      <Button size="sm" variant="outline" aria-expanded={open} onClick={() => setOpen(!open)}>
        <AlertTriangle className="text-warning" /> {total} {total === 1 ? 'warning' : 'warnings'}
      </Button>
      {open && (
        <div
          role="dialog"
          aria-label="Warnings"
          className="absolute left-0 z-30 mt-1 max-h-96 w-96 overflow-auto rounded-dialog border border-border bg-popover p-3 text-sm shadow-lg"
        >
          {[...groups.entries()].map(([code, list]) => (
            <section key={code} className="mb-3">
              <h3 className="font-medium">
                {GROUPS[code] ?? code} ({list.length})
              </h3>
              <ul>
                {list.map(({ s, message }) => (
                  <li key={s.id + code}>
                    <button
                      type="button"
                      className="w-full rounded-control px-2 py-1 text-left hover:bg-muted"
                      onClick={() => {
                        onGo(s.id)
                        setOpen(false)
                      }}
                    >
                      <span className="block truncate">{s.title}</span>
                      <span className="block text-xs text-muted-foreground">{message}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
    </div>
  )
}
