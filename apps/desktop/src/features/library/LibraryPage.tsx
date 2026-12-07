import { BookOpen } from 'lucide-react'
import { Link } from 'react-router'
import { CoverImage } from '../../components/CoverImage'
import { ErrorDisplay } from '../../components/ErrorDisplay'
import { PageHeader } from '../../layout/PageHeader'
import { useBooks } from '../../lib/queries'

/** The library list. Import, duplicates and removal arrive in U2. */
export function LibraryPage() {
  const { data, error, isPending, refetch } = useBooks()
  return (
    <>
      <PageHeader title="Library" />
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
          </div>
        ) : (
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(140px,1fr))] gap-6">
            {data.map((b) => (
              <li key={b.id}>
                <Link to={`/book/${b.id}`} className="flex flex-col gap-2">
                  <CoverImage path={b.cover_path} title={b.title} />
                  <span className="line-clamp-2 text-sm font-medium">{b.title}</span>
                  <span className="truncate text-xs text-muted-foreground">
                    {b.authors.join(', ')}
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        )}
      </div>
    </>
  )
}
