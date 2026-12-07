import { useParams } from 'react-router'
import { useQuery } from '@tanstack/react-query'
import { ipc } from '../../lib/ipc'
import { useChapterMap } from '../../lib/queries'
import { VoiceStudio } from './VoiceStudio'

/** The book's Voice tab: choose a voice and test it on this book's first included chapter. */
export function VoiceTab() {
  const { id = '' } = useParams()
  const { data: book } = useQuery({ queryKey: ['book', id], queryFn: () => ipc.getBook(id) })
  const { data: map } = useChapterMap(id)
  const section = map?.sections.find((s) => s.selected) ?? map?.sections[0]
  return (
    <div className="space-y-2 p-6">
      {section && <p className="text-sm text-muted-foreground">Tests use “{section.title}”.</p>}
      <VoiceStudio bookId={id} sectionId={section?.id} language={book?.language ?? ''} />
    </div>
  )
}
