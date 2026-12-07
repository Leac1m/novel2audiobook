import { PencilLine } from 'lucide-react'

/** Marks a value the user corrected; the detected value stays one click away. */
export function EditedMarker({ detected }: { detected?: string }) {
  return (
    <span
      className="inline-flex items-center gap-1 text-xs text-primary"
      title={detected ? `Detected as “${detected}”` : 'Edited by you'}
    >
      <PencilLine className="size-3" aria-hidden="true" />
      <span className="sr-only">Edited</span>
    </span>
  )
}
