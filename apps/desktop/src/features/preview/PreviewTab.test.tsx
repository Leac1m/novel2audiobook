import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { ChapterMapDto } from '../../bindings/ChapterMapDto'
import type { SectionDto } from '../../bindings/SectionDto'
import type { SectionPreviewDto } from '../../bindings/SectionPreviewDto'

const sec = (i: number, selected = true): SectionDto => ({
  id: `s${i}`,
  order: i,
  start: { spine_index: i, block_index: 0 },
  end: { spine_index: i, block_index: 9 },
  title: `Chapter ${i + 1}`,
  number: String(i + 1),
  kind: 'chapter',
  kind_label: 'Chapter',
  selected,
  edited: false,
  detected_title: `Chapter ${i + 1}`,
  confidence: 'high',
  evidence: [],
  warnings: [],
  chars: 10,
})
const map: ChapterMapDto = {
  book_id: 'b1',
  sections: [sec(0), sec(1), sec(2, false)],
  detector_version: 1,
  linearizer_version: 1,
  user_modified: false,
  selection_summary: '2',
  notes: [],
  reading_order: true,
}
const preview: SectionPreviewDto = {
  title: 'Chapter 2',
  previous_section_id: 's0',
  anchors: [null, { spine_index: 1, block_index: 0 }, null, { spine_index: 1, block_index: 2 }],
  text: {
    cleaner_version: 1,
    char_count: 40,
    warnings: [],
    items: [
      { type: 'title', text: 'Chapter 2' },
      { type: 'paragraph', text: 'First paragraph.' },
      { type: 'scene_break' },
      { type: 'paragraph', text: 'Second paragraph.' },
    ],
  },
}
const edit = vi.fn()
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      getChapterMap: () => Promise.resolve(map),
      previewWithAnchors: () => Promise.resolve(preview),
      editChapterMap: (...a: unknown[]) => edit(...a),
    },
  }
})
import { PreviewTab } from './PreviewTab'

function renderTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={['/book/b1/preview?section=s1']}>
        <Routes>
          <Route path="book/:id/preview" element={<PreviewTab />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

beforeEach(() => edit.mockReset().mockResolvedValue(map))

describe('PreviewTab', () => {
  it('renders the prepared text with the spoken title and a pause marker', async () => {
    renderTab()
    expect(await screen.findByText('Spoken title')).toBeInTheDocument()
    expect(screen.getByText('First paragraph.')).toBeInTheDocument()
    expect(screen.getByText('pause')).toBeInTheDocument()
    expect(screen.getByText('40 characters')).toBeInTheDocument()
  })

  it('lists only included sections until asked for all', async () => {
    renderTab()
    await screen.findByText('First paragraph.')
    const nav = screen.getByRole('navigation', { name: 'Sections' })
    expect(nav).not.toHaveTextContent('Chapter 3')
    await userEvent.click(screen.getByLabelText('Show excluded too'))
    expect(nav).toHaveTextContent('Chapter 3')
  })

  it('has no way to edit the text', async () => {
    renderTab()
    await screen.findByText('First paragraph.')
    expect(screen.queryByRole('textbox')).toBeNull()
  })

  it('boundary mode splits at a paragraph and merges with the previous section', async () => {
    renderTab()
    await screen.findByText('First paragraph.')
    expect(screen.queryByText('Start section here')).toBeNull()
    await userEvent.keyboard('b')
    await userEvent.click(
      screen.getByRole('button', { name: 'Start a new section at paragraph 4' }),
    )
    await waitFor(() =>
      expect(edit).toHaveBeenCalledWith('b1', {
        type: 'split',
        section_id: 's1',
        at: { spine_index: 1, block_index: 2 },
      }),
    )
    await userEvent.click(screen.getByRole('button', { name: 'Merge with previous' }))
    await waitFor(() =>
      expect(edit).toHaveBeenCalledWith('b1', { type: 'merge', first: 's0', second: 's1' }),
    )
  })
})
