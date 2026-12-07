import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { ChapterMapDto } from '../../bindings/ChapterMapDto'
import type { SectionDto } from '../../bindings/SectionDto'

function section(i: number, over: Partial<SectionDto> = {}): SectionDto {
  return {
    id: `s${i}`,
    order: i,
    start: { spine_index: i, block_index: 0 },
    end: { spine_index: i, block_index: 5 },
    title: `Chapter ${i + 1}`,
    number: String(i + 1),
    kind: 'chapter',
    kind_label: 'Chapter',
    selected: true,
    edited: false,
    detected_title: `Chapter ${i + 1}`,
    confidence: 'high',
    evidence: [],
    warnings: [],
    chars: 1000,
    ...over,
  }
}
function map(n: number): ChapterMapDto {
  return {
    book_id: 'b1',
    sections: Array.from({ length: n }, (_, i) => section(i)),
    detector_version: 1,
    linearizer_version: 1,
    user_modified: false,
    selection_summary: `${n} chapters`,
    notes: [],
    reading_order: true,
  }
}

let current = map(3)
const editChapterMap = vi.fn()
const applySelection = vi.fn()
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      getChapterMap: () => Promise.resolve(current),
      editChapterMap: (...a: unknown[]) => editChapterMap(...a),
      applySelection: (...a: unknown[]) => applySelection(...a),
    },
  }
})

import { ChaptersTab, applyFilter } from './ChaptersTab'

function renderTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={['/book/b1/chapters']}>
        <Routes>
          <Route path="book/:id/chapters" element={<ChaptersTab />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

// jsdom has no layout; give the scroller a size so the virtualiser renders rows.
Object.defineProperty(HTMLElement.prototype, 'clientHeight', { configurable: true, value: 600 })
Object.defineProperty(HTMLElement.prototype, 'clientWidth', { configurable: true, value: 1000 })

beforeEach(() => {
  current = map(3)
  editChapterMap.mockReset()
  applySelection.mockReset()
})

describe('ChaptersTab', () => {
  it('lists the chapters and the selection summary', async () => {
    renderTab()
    expect(await screen.findByText('Chapter 2')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /3 chapters/ })).toBeInTheDocument()
  })

  it('renders only the visible rows of a 3,000-section book', async () => {
    current = map(3000)
    renderTab()
    await screen.findByText('Chapter 1')
    const rows = screen.getAllByRole('row')
    expect(rows.length).toBeLessThan(80)
    expect(screen.getByRole('table')).toHaveAttribute('aria-rowcount', '3001')
  })

  it('toggling a checkbox sends a toggle selection', async () => {
    applySelection.mockResolvedValue(current)
    renderTab()
    await userEvent.click(await screen.findByLabelText('Include Chapter 2'))
    await waitFor(() =>
      expect(applySelection).toHaveBeenCalledWith('b1', { type: 'toggle', section_ids: ['s1'] }),
    )
  })

  it('double-click edits a title and Enter commits it', async () => {
    editChapterMap.mockResolvedValue(current)
    renderTab()
    await userEvent.dblClick(await screen.findByText('Chapter 2'))
    const input = screen.getByLabelText('Title')
    await userEvent.clear(input)
    await userEvent.type(input, 'The Middle{Enter}')
    await waitFor(() =>
      expect(editChapterMap).toHaveBeenCalledWith('b1', {
        type: 'set_title',
        section_id: 's1',
        title: 'The Middle',
      }),
    )
  })

  it('Escape cancels an edit without sending anything', async () => {
    renderTab()
    await userEvent.dblClick(await screen.findByText('Chapter 2'))
    await userEvent.type(screen.getByLabelText('Title'), 'x{Escape}')
    expect(editChapterMap).not.toHaveBeenCalled()
  })

  it('shows the custom-order chip when the order differs from the book', async () => {
    current = { ...map(3), reading_order: false }
    renderTab()
    expect(await screen.findByText(/differs from reading order/)).toBeInTheDocument()
  })
})

describe('applyFilter', () => {
  const all = [
    section(0),
    section(1, {
      kind: 'author_note',
      kind_label: 'Author’s note',
      title: 'Note',
      selected: false,
    }),
    section(2, { warnings: [{ code: 'X', message: 'm' }] }),
  ]
  const base = { text: '', kind: 'all' as const, warnings: false, included: 'all' as const }
  it('filters by text, kind, warnings and inclusion', () => {
    expect(applyFilter(all, { ...base, text: 'note' }).map((s) => s.id)).toEqual(['s1'])
    expect(applyFilter(all, { ...base, kind: 'author_note' }).map((s) => s.id)).toEqual(['s1'])
    expect(applyFilter(all, { ...base, warnings: true }).map((s) => s.id)).toEqual(['s2'])
    expect(applyFilter(all, { ...base, included: 'no' }).map((s) => s.id)).toEqual(['s1'])
  })
})

describe('warnings and reverts', () => {
  it('groups warnings and jumps to the chapter', async () => {
    current = {
      ...map(3),
      sections: [
        section(0),
        section(1, {
          warnings: [{ code: 'DUPLICATE_TITLE', message: 'Another section has the same title.' }],
        }),
        section(2),
      ],
    }
    renderTab()
    await userEvent.click(await screen.findByRole('button', { name: /1 warning/ }))
    expect(screen.getByText('Duplicate titles (1)')).toBeInTheDocument()
    await userEvent.click(screen.getByText('Another section has the same title.'))
    expect(screen.queryByRole('dialog', { name: 'Warnings' })).toBeNull()
  })

  it('reverts one field of an edited chapter from the inspector', async () => {
    current = {
      ...map(2),
      sections: [
        section(0, { edited: true, title: 'Mine', detected_title: 'Chapter 1' }),
        section(1),
      ],
    }
    editChapterMap.mockResolvedValue(current)
    renderTab()
    await userEvent.click(await screen.findByText('Mine'))
    await userEvent.click(screen.getByRole('button', { name: 'Revert title' }))
    await waitFor(() =>
      expect(editChapterMap).toHaveBeenCalledWith('b1', {
        type: 'clear_override',
        section_id: 's0',
        field: 'title',
      }),
    )
  })
})
