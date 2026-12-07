import { BookOpen, FileUp, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router'
import { toast } from 'sonner'
import type { BookDto } from '../../bindings/BookDto'
import { CoverImage } from '../../components/CoverImage'
import { Modal } from '../../components/Dialog'
import { ErrorDisplay, toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { PageHeader } from '../../layout/PageHeader'
import { useBooks, useRemoveBook } from '../../lib/queries'
import { useImport } from './useImport'

function ImportButton({ onClick, busy }: { onClick: () => void; busy: boolean }) {
  return (
    <Button onClick={onClick} disabled={busy}>
      <FileUp /> {busy ? 'Importing…' : 'Import EPUB'}
    </Button>
  )
}

/** The library: covers, import by dialog or drop, duplicate prompt and removal. */
export function LibraryPage() {
  const navigate = useNavigate()
  const { data, error, isPending, refetch } = useBooks()
  const imp = useImport((b) => void navigate(`/book/${b.id}`))
  const remove = useRemoveBook()
  const [removing, setRemoving] = useState<BookDto | null>(null)

  return (
    <>
      <PageHeader
        title="Library"
        action={<ImportButton onClick={() => void imp.chooseAndImport()} busy={imp.importing} />}
      />
      <div className="px-6 pb-6">
        {error ? (
          <ErrorDisplay error={error} onRetry={() => void refetch()} />
        ) : isPending ? (
          <p className="text-muted-foreground">Loading your library…</p>
        ) : data.length === 0 ? (
          <div className="mx-auto mt-24 flex max-w-sm flex-col items-center gap-3 text-center">
            <BookOpen
              className="size-12 text-muted-foreground"
              strokeWidth={1.25}
              aria-hidden="true"
            />
            <h2 className="text-xl font-semibold">Your library is empty</h2>
            <p className="text-muted-foreground">
              Import an EPUB to review its chapters and turn it into an audiobook.
            </p>
            <ImportButton onClick={() => void imp.chooseAndImport()} busy={imp.importing} />
          </div>
        ) : (
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(140px,1fr))] gap-6">
            {data.map((b) => (
              <li key={b.id} className="group relative">
                <Link to={`/book/${b.id}`} className="flex flex-col gap-2">
                  <CoverImage path={b.cover_path} title={b.title} />
                  <span className="line-clamp-2 text-sm font-medium">{b.title}</span>
                  <span className="truncate text-xs text-muted-foreground">
                    {b.authors.join(', ')}
                  </span>
                  <span className="text-xs text-muted-foreground">Not started</span>
                </Link>
                <Button
                  variant="secondary"
                  size="icon-sm"
                  className="absolute right-2 top-2 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
                  aria-label={`Remove ${b.title}`}
                  onClick={() => setRemoving(b)}
                >
                  <Trash2 />
                </Button>
              </li>
            ))}
          </ul>
        )}
      </div>

      {imp.dragging && (
        <div className="pointer-events-none fixed inset-4 z-40 flex items-center justify-center rounded-dialog border-2 border-dashed border-primary bg-background/80 text-lg font-medium text-primary">
          Drop EPUB to import
        </div>
      )}

      <Modal
        open={imp.duplicate !== null}
        onOpenChange={(o) => !o && imp.dismissDuplicate()}
        title="This book is already in your library"
        description={
          imp.duplicate
            ? `“${imp.duplicate.existing.title}” has the same contents as the file you chose.`
            : undefined
        }
        actions={
          <>
            <Button variant="outline" onClick={() => void imp.importCopy()}>
              Import as copy
            </Button>
            <Button onClick={imp.openExisting}>Open existing</Button>
          </>
        }
      />

      <Modal
        open={removing !== null}
        onOpenChange={(o) => !o && setRemoving(null)}
        title={removing ? `Remove “${removing.title}”?` : 'Remove book'}
        description="The book leaves your library along with its chapter edits. Audiobook files you have already saved are kept."
        actions={
          <>
            <Button variant="outline" onClick={() => setRemoving(null)}>
              Keep book
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                const b = removing
                setRemoving(null)
                if (b)
                  remove.mutate(b.id, {
                    onSuccess: () => toast.success(`Removed “${b.title}”.`),
                    onError: (e) => toast.error(toAppError(e).message),
                  })
              }}
            >
              Remove book
            </Button>
          </>
        }
      />
    </>
  )
}
