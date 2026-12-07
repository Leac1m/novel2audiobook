import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import type { BookOutputDto } from '../../bindings/BookOutputDto'

const file = (n: number, status = 'completed') => ({
  section_id: `s${n}`,
  title: `Chapter ${n}`,
  file_name: `00${n} - Chapter ${n}.mp3`,
  path: `/o/${n}.mp3`,
  size_mb: 3.2,
  duration_seconds: 600,
  status,
})
const out: BookOutputDto = {
  output_dir: '/o',
  job_id: 'j1',
  files: [file(1), file(2, 'missing'), file(3, 'stale')],
  m4b: { status: 'not_built', path: null, size_mb: 0, duration_seconds: 0, error: null },
}
const buildM4b = vi.fn().mockResolvedValue({})
const regenerate = vi.fn().mockResolvedValue(1)
vi.mock('@tauri-apps/plugin-opener', () => ({ openPath: vi.fn() }))
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      bookOutput: () => Promise.resolve(out),
      getBook: () =>
        Promise.resolve({
          id: 'b1',
          title: 'T',
          authors: [],
          language: 'en',
          epub_version: '3',
          source_filename: 'a',
          cover_path: null,
          output_root: null,
          imported_at: 0,
        }),
      outputRoot: () => Promise.resolve('/root'),
      regenerate: (...a: unknown[]) => regenerate(...a),
      buildM4b: (...a: unknown[]) => buildM4b(...a),
    },
  }
})
import { OutputTab } from './OutputTab'

describe('OutputTab', () => {
  it('lists files, flags a missing one, and confirms before regenerating', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={['/book/b1/output']}>
          <Routes>
            <Route path="book/:id/output" element={<OutputTab />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>,
    )
    expect(await screen.findByText('001 - Chapter 1.mp3')).toBeInTheDocument()
    expect(screen.getByText('File missing')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Play 002 - Chapter 2.mp3' })).toBeDisabled()
    expect(screen.getByText(/Not built/)).toBeInTheDocument()
    await userEvent.click(screen.getByLabelText('Select 001 - Chapter 1.mp3'))
    await userEvent.click(screen.getByRole('button', { name: /Regenerate 1 selected/ }))
    expect(regenerate).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Replace 1 files' }))
    await waitFor(() => expect(regenerate).toHaveBeenCalledWith('j1', ['s1']))
  })

  it('builds the M4B on request', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={['/book/b1/output']}>
          <Routes>
            <Route path="book/:id/output" element={<OutputTab />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>,
    )
    await userEvent.click(await screen.findByRole('button', { name: 'Build M4B' }))
    await waitFor(() => expect(buildM4b).toHaveBeenCalledWith('b1'))
  })

  it('flags out-of-date chapters and remakes only when asked', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={['/book/b1/output']}>
          <Routes>
            <Route path="book/:id/output" element={<OutputTab />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>,
    )
    expect(await screen.findByText('Out of date')).toBeInTheDocument()
    expect(screen.getByText(/Nothing is remade unless you ask/)).toBeInTheDocument()
    regenerate.mockClear()
    await userEvent.click(screen.getByRole('button', { name: 'Regenerate 1' }))
    expect(regenerate).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Replace 1 files' }))
    await waitFor(() => expect(regenerate).toHaveBeenCalledWith('j1', ['s3']))
  })
})
