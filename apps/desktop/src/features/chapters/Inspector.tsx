import { Link } from 'react-router'
import type { SectionDto } from '../../bindings/SectionDto'
import type { OverrideFieldDto } from '../../bindings/OverrideFieldDto'
import { Button } from '../../components/ui/button'

/** The focused row's details: effective vs detected values, evidence and warnings. */
export function Inspector({
  section,
  onRevert,
}: {
  section: SectionDto | null
  onRevert: (id: string, field: OverrideFieldDto) => void
}) {
  if (!section) {
    return (
      <aside
        aria-label="Details"
        className="w-72 shrink-0 border-l border-border p-4 text-sm text-muted-foreground"
      >
        Select a chapter to see how it was detected.
      </aside>
    )
  }
  return (
    <aside
      aria-label="Details"
      className="w-72 shrink-0 space-y-4 overflow-auto border-l border-border p-4 text-sm"
    >
      <div>
        <h3 className="text-base font-semibold">{section.title}</h3>
        <p className="text-muted-foreground">
          {section.kind_label}
          {section.number ? ` ${section.number}` : ''} · {section.chars.toLocaleString()} characters
        </p>
      </div>
      {section.edited && (
        <div className="space-y-2 rounded-control bg-muted p-3">
          <p>
            Detected as <span className="font-medium">{section.detected_title}</span>
          </p>
          <div className="flex flex-wrap gap-1">
            {(['title', 'number', 'kind'] as const).map((f) => (
              <Button key={f} variant="outline" size="xs" onClick={() => onRevert(section.id, f)}>
                Revert {f}
              </Button>
            ))}
            <Button variant="outline" size="xs" onClick={() => onRevert(section.id, 'all')}>
              Revert all
            </Button>
          </div>
        </div>
      )}
      <div>
        <h4 className="mb-1 font-medium">How it was found</h4>
        <p className="text-muted-foreground">Confidence: {section.confidence}</p>
        {section.evidence.length === 0 ? (
          <p className="text-muted-foreground">No evidence recorded.</p>
        ) : (
          <ul className="list-disc pl-4 text-muted-foreground">
            {section.evidence.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        )}
        <p className="mt-2 text-xs text-muted-foreground">
          Source document <span className="font-mono">#{section.start.spine_index}</span>, block{' '}
          <span className="font-mono">{section.start.block_index}</span> (shown for reference; file
          names are never used for numbering).
        </p>
      </div>
      {section.warnings.length > 0 && (
        <div>
          <h4 className="mb-1 font-medium">Warnings</h4>
          <ul className="space-y-1">
            {section.warnings.map((w) => (
              <li key={w.code} className="text-warning">
                {w.message}
              </li>
            ))}
          </ul>
        </div>
      )}
      <Link
        to={`../preview?section=${section.id}`}
        className="text-primary underline-offset-4 hover:underline"
      >
        Open in Preview
      </Link>
    </aside>
  )
}
