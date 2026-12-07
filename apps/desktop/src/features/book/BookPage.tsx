import { NavLink, Outlet, useParams } from 'react-router'
import { CoverImage } from '../../components/CoverImage'
import { ErrorDisplay } from '../../components/ErrorDisplay'
import { PageHeader } from '../../layout/PageHeader'
import { ipc } from '../../lib/ipc'
import { cn } from '../../lib/utils'
import { useQuery } from '@tanstack/react-query'
import { useOutputRoot, useSetBookOutputRoot } from '../../lib/queries'
import { ReadinessStrip } from './ReadinessStrip'
import { AddToQueue } from './AddToQueue'
import { OutputFolder } from '../settings/OutputFolder'

export const BOOK_TABS = ['overview', 'chapters', 'preview', 'voice', 'output'] as const

/** The book page frame with its tabs (design.md §5.2). Tab contents arrive with U3–U8. */
export function BookPage() {
  const { id = '' } = useParams()
  const { data, error, refetch } = useQuery({
    queryKey: ['book', id],
    queryFn: () => ipc.getBook(id),
  })
  if (error) {
    return (
      <div className="p-6">
        <ErrorDisplay error={error} onRetry={() => void refetch()} />
      </div>
    )
  }
  return (
    <>
      <PageHeader
        crumbs={[{ label: 'Library', to: '/library' }, { label: data?.title ?? '…' }]}
        title={data?.title ?? 'Book'}
        action={data ? <AddToQueue book={data} /> : undefined}
      />
      {data && (
        <div className="flex items-center gap-4 px-6 pb-4">
          <CoverImage path={data.cover_path} title={data.title} className="w-24" />
          <div className="text-sm text-muted-foreground">
            <div>{data.authors.join(', ')}</div>
            <div>EPUB {data.epub_version}</div>
          </div>
        </div>
      )}
      <ReadinessStrip />
      <div role="tablist" className="flex gap-1 border-b border-border px-6">
        {BOOK_TABS.map((t) => (
          <NavLink
            key={t}
            to={t}
            role="tab"
            className={({ isActive }) =>
              cn(
                'border-b-2 px-3 py-2 text-sm capitalize',
                isActive
                  ? 'border-primary font-medium text-primary'
                  : 'border-transparent text-muted-foreground hover:text-foreground',
              )
            }
          >
            {t}
          </NavLink>
        ))}
      </div>
      <Outlet />
    </>
  )
}

export function TabPlaceholder({ name }: { name: string }) {
  const { id = '' } = useParams()
  const { data } = useQuery({ queryKey: ['book', id], queryFn: () => ipc.getBook(id) })
  const root = useOutputRoot()
  const setRoot = useSetBookOutputRoot()
  if (name === 'output' && data) {
    return (
      <div className="max-w-xl space-y-3 p-6">
        <h2 className="text-xl font-semibold">Audiobook folder</h2>
        <p className="text-muted-foreground">
          Where this book’s audio is saved. By default it uses the folder from Settings.
        </p>
        <OutputFolder
          value={data.output_root}
          fallback={root.data ?? 'The default folder (not chosen yet)'}
          onChange={(p) => setRoot.mutateAsync({ id, path: p })}
        />
      </div>
    )
  }
  return <p className="p-6 text-muted-foreground">The {name} tab is coming in a later task.</p>
}
