import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router'
import { describe, expect, it, vi } from 'vitest'

vi.mock('./lib/ipc', async (orig) => {
  const real = await orig<typeof import('./lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      listBooks: () => Promise.resolve([]),
      outputRoot: () => Promise.resolve(null),
      dataDir: () => Promise.resolve('/data'),
      getBook: (id: string) =>
        Promise.resolve({
          id,
          title: 'A Tale',
          authors: ['Ada Example'],
          language: 'en',
          epub_version: '3.0',
          source_filename: 'a.epub',
          cover_path: null,
          output_root: null,
          imported_at: 0,
        }),
    },
  }
})

import { AppRoutes } from './App'

function renderAt(path: string) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[path]}>
        <AppRoutes />
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

describe('shell', () => {
  it('opens on the library and shows the empty state', async () => {
    renderAt('/')
    expect(await screen.findByRole('heading', { name: 'Library' })).toBeInTheDocument()
    expect(await screen.findByText('Your library is empty')).toBeInTheDocument()
  })

  it('navigates to every main route from the sidebar', async () => {
    renderAt('/library')
    const user = userEvent.setup()
    await user.click(screen.getByRole('link', { name: 'Queue' }))
    expect(await screen.findByRole('heading', { name: 'Queue' })).toBeInTheDocument()
    await user.click(screen.getByRole('link', { name: 'Settings' }))
    expect(await screen.findByRole('heading', { name: 'Settings' })).toBeInTheDocument()
    await user.click(screen.getByRole('link', { name: 'Library' }))
    expect(await screen.findByRole('heading', { name: 'Library' })).toBeInTheDocument()
  })

  it('keyboard shortcuts switch areas', async () => {
    renderAt('/library')
    const user = userEvent.setup()
    await user.keyboard('{Control>}2{/Control}')
    expect(await screen.findByRole('heading', { name: 'Queue' })).toBeInTheDocument()
  })

  it('shows the book page with all five tabs', async () => {
    renderAt('/book/abc')
    expect(await screen.findByRole('heading', { name: 'A Tale' })).toBeInTheDocument()
    for (const t of ['overview', 'chapters', 'preview', 'voice', 'output']) {
      expect(screen.getByRole('tab', { name: t })).toBeInTheDocument()
    }
    await waitFor(() => expect(screen.getByText(/overview tab is coming/)).toBeInTheDocument())
  })
})
