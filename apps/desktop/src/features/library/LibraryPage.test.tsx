import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const book = (id: string, title: string) => ({
  id,
  title,
  authors: ['Ada'],
  language: 'en',
  epub_version: '3.0',
  source_filename: 'a.epub',
  cover_path: null,
  output_root: null,
  imported_at: 0,
})

let books = [book('b1', 'A Tale')]
const importEpub = vi.fn()
const removeBook = vi.fn()

vi.mock('../../lib/dialogs', () => ({
  pickEpub: () => Promise.resolve('/tmp/a.epub'),
  pickFolder: vi.fn(),
}))
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      listBooks: () => Promise.resolve(books),
      importEpub: (...a: unknown[]) => importEpub(...a),
      removeBook: (...a: unknown[]) => removeBook(...a),
    },
  }
})

import { LibraryPage } from './LibraryPage'

function renderPage() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <LibraryPage />
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

describe('LibraryPage', () => {
  beforeEach(() => {
    importEpub.mockReset()
    removeBook.mockReset()
    books = [book('b1', 'A Tale')]
  })

  it('lists books', async () => {
    renderPage()
    expect(await screen.findByText('A Tale')).toBeInTheDocument()
  })

  it('offers Open existing and Import as copy for a duplicate', async () => {
    importEpub.mockResolvedValueOnce({ book: book('b1', 'A Tale'), already_present: true })
    renderPage()
    await userEvent.setup().click(await screen.findByRole('button', { name: /Import EPUB/ }))
    expect(await screen.findByText('This book is already in your library')).toBeInTheDocument()
    importEpub.mockResolvedValueOnce({ book: book('b2', 'A Tale'), already_present: false })
    await userEvent.setup().click(screen.getByRole('button', { name: 'Import as copy' }))
    await waitFor(() => expect(importEpub).toHaveBeenLastCalledWith('/tmp/a.epub', true))
  })

  it('asks before removing a book and keeps saved audio', async () => {
    removeBook.mockResolvedValue(undefined)
    renderPage()
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Remove A Tale' }))
    expect(screen.getByText(/Audiobook files you have already saved are kept/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Keep book' }))
    expect(removeBook).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Remove A Tale' }))
    await user.click(screen.getByRole('button', { name: 'Remove book' }))
    await waitFor(() => expect(removeBook).toHaveBeenCalledWith('b1'))
  })
})
