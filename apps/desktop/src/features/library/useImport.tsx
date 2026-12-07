import { getCurrentWebview } from '@tauri-apps/api/webview'
import { useEffect, useState } from 'react'
import { toast } from 'sonner'
import type { BookDto } from '../../bindings/BookDto'
import { toAppError } from '../../components/ErrorDisplay'
import { pickEpub } from '../../lib/dialogs'
import { useImportEpub } from '../../lib/queries'

export interface DuplicatePrompt {
  path: string
  existing: BookDto
}

/** Import by dialog or drag-and-drop, with the duplicate prompt (design.md §5.1). */
export function useImport(onOpen: (book: BookDto) => void) {
  const mutation = useImportEpub()
  const [duplicate, setDuplicate] = useState<DuplicatePrompt | null>(null)
  const [dragging, setDragging] = useState(false)

  const importPath = async (path: string, allowDuplicate = false) => {
    try {
      const r = await mutation.mutateAsync({ path, allowDuplicate })
      if (r.already_present) setDuplicate({ path, existing: r.book })
      else toast.success(`Imported “${r.book.title}”.`)
    } catch (e) {
      toast.error(toAppError(e).message)
    }
  }

  const chooseAndImport = async () => {
    const path = await pickEpub()
    if (path) await importPath(path)
  }

  useEffect(() => {
    let off: (() => void) | undefined
    let cancelled = false
    Promise.resolve()
      .then(() => getCurrentWebview())
      .then((w) =>
        w.onDragDropEvent((e) => {
          const p = e.payload
          if (p.type === 'enter' || p.type === 'over') setDragging(true)
          else if (p.type === 'leave') setDragging(false)
          else if (p.type === 'drop') {
            setDragging(false)
            const epub = p.paths.find((x) => x.toLowerCase().endsWith('.epub'))
            if (epub) void importPath(epub)
            else toast.error('Only EPUB files can be imported.')
          }
        }),
      )
      .then((u) => (cancelled ? u() : (off = u)))
      .catch(() => undefined) // not running inside Tauri (browser or tests)
    return () => {
      cancelled = true
      off?.()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return {
    importing: mutation.isPending,
    dragging,
    duplicate,
    chooseAndImport,
    importCopy: async () => {
      if (!duplicate) return
      const path = duplicate.path
      setDuplicate(null)
      await importPath(path, true)
    },
    openExisting: () => {
      if (duplicate) onOpen(duplicate.existing)
      setDuplicate(null)
    },
    dismissDuplicate: () => setDuplicate(null),
  }
}
