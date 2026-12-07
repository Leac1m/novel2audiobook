import { ListPlus } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router'
import { toast } from 'sonner'
import type { BookDto } from '../../bindings/BookDto'
import { Modal } from '../../components/Dialog'
import { toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { ipc } from '../../lib/ipc'
import { useChapterMap, useJobAction, useOutputRoot, useSetup } from '../../lib/queries'

/** "Add to queue" with a summary of what will be converted, and what is still missing. */
export function AddToQueue({ book }: { book: BookDto }) {
  const [open, setOpen] = useState(false)
  const { data: map } = useChapterMap(book.id)
  const { data: setup } = useSetup()
  const root = useOutputRoot()
  const act = useJobAction()
  const navigate = useNavigate()
  const selected = map?.sections.filter((s) => s.selected).length ?? 0
  const folder = book.output_root ?? root.data ?? null
  const problems: { text: string; to: string; link: string }[] = []
  if (selected === 0)
    problems.push({
      text: 'No chapters are included.',
      to: `/book/${book.id}/chapters`,
      link: 'Choose chapters',
    })
  if (!setup?.last_voice)
    problems.push({
      text: 'No voice is chosen.',
      to: `/book/${book.id}/voice`,
      link: 'Choose a voice',
    })
  if (setup && !setup.health.ok)
    problems.push({ text: setup.health.message, to: '/settings', link: 'Open settings' })
  if (setup && !setup.ffmpeg.ok)
    problems.push({
      text: setup.ffmpeg.message ?? 'FFmpeg was not found.',
      to: '/settings',
      link: 'Open settings',
    })
  if (!folder)
    problems.push({
      text: 'No output folder is chosen.',
      to: `/book/${book.id}/output`,
      link: 'Choose a folder',
    })

  const add = () =>
    act.mutate(() => ipc.enqueueBook(book.id), {
      onSuccess: () => {
        setOpen(false)
        toast.success('Added to the queue')
        void navigate('/queue')
      },
      onError: (e) => toast.error(toAppError(e).message),
    })

  return (
    <>
      <Button onClick={() => setOpen(true)}>
        <ListPlus /> Add to queue
      </Button>
      <Modal
        open={open}
        onOpenChange={setOpen}
        title="Add to the queue"
        actions={
          <>
            <Button variant="outline" onClick={() => setOpen(false)}>
              Not now
            </Button>
            <Button disabled={problems.length > 0 || act.isPending} onClick={add}>
              Add to queue
            </Button>
          </>
        }
      >
        <dl className="grid grid-cols-[7rem_1fr] gap-y-1 text-sm">
          <dt className="text-muted-foreground">Chapters</dt>
          <dd>
            {selected} included · {map?.selection_summary}
          </dd>
          <dt className="text-muted-foreground">Voice</dt>
          <dd>{setup?.last_voice ?? 'None'}</dd>
          <dt className="text-muted-foreground">Quality</dt>
          <dd className="capitalize">{setup?.preset ?? 'standard'}</dd>
          <dt className="text-muted-foreground">Saved to</dt>
          <dd className="break-all">{folder ?? 'Not chosen'}</dd>
        </dl>
        {problems.length > 0 && (
          <ul className="mt-4 space-y-1 text-sm" aria-label="Before you can start">
            {problems.map((p) => (
              <li key={p.text} className="text-destructive">
                {p.text}{' '}
                <Link to={p.to} className="underline" onClick={() => setOpen(false)}>
                  {p.link}
                </Link>
              </li>
            ))}
          </ul>
        )}
      </Modal>
    </>
  )
}
