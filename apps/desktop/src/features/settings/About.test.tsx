import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const m = vi.hoisted(() => ({
  updateInfo: vi.fn(),
  checkForUpdate: vi.fn(),
  setUpdateAutoCheck: vi.fn(),
  downloadUpdate: vi.fn(),
  installUpdate: vi.fn(),
  queue: vi.fn(),
  openUrl: vi.fn(),
}))
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: m.openUrl }))
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return { ...real, ipc: { ...real.ipc, ...m } }
})
import { UpdateCard } from '../../components/UpdateCard'
import { IpcError } from '../../lib/ipc'
import { useUpdateUi } from '../../lib/update-store'
import { About } from './About'

const info = {
  current_version: '0.1.0',
  auto_check: true,
  can_install: true,
  releases_url: 'https://example.com/releases',
}
const update = { version: '0.2.0', notes: 'Faster.\n<b>Not HTML</b>', published: null }
const failure = (code: string, message: string) =>
  new IpcError({
    code,
    message,
    detail: null,
    book_id: null,
    section_id: null,
    recoverable: true,
  })

function show() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <UpdateCard />
        <About />
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

beforeEach(() => {
  vi.resetAllMocks()
  useUpdateUi.setState({ phase: 'idle', version: null, error: null })
  m.updateInfo.mockResolvedValue(info)
  m.checkForUpdate.mockResolvedValue(update)
  m.queue.mockResolvedValue({ jobs: [], paused_reason: null })
  m.downloadUpdate.mockResolvedValue(undefined)
  m.installUpdate.mockReturnValue(new Promise(() => undefined))
  m.setUpdateAutoCheck.mockResolvedValue(undefined)
  m.openUrl.mockResolvedValue(undefined)
})

describe('app updates', () => {
  it('announces a new version, then downloads and installs only when asked', async () => {
    show()
    expect(await screen.findByRole('link', { name: /Version 0.2.0 is available/ })).toHaveAttribute(
      'href',
      '/settings?section=About',
    )
    expect(screen.getByText(/<b>Not HTML<\/b>/)).toBeInTheDocument()
    expect(m.downloadUpdate).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Download update' }))
    const go = await screen.findByRole('button', { name: 'Restart and update' })
    expect(m.installUpdate).not.toHaveBeenCalled()
    await userEvent.click(go)
    expect(m.installUpdate).toHaveBeenCalledWith(false)
    expect(await screen.findByRole('button', { name: 'Installing…' })).toBeDisabled()
  })

  it('asks before stopping a conversion', async () => {
    m.queue.mockResolvedValue({ jobs: [{ id: 'j', status: 'running' }], paused_reason: null })
    useUpdateUi.setState({ phase: 'ready', version: '0.2.0' })
    show()
    await screen.findByRole('button', { name: 'Restart and update' })
    await waitFor(() => expect(m.queue).toHaveBeenCalled())
    await userEvent.click(screen.getByRole('button', { name: 'Restart and update' }))
    expect(await screen.findByText('Update while converting?')).toBeInTheDocument()
    expect(m.installUpdate).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Stop and update' }))
    expect(m.installUpdate).toHaveBeenCalledWith(true)
  })

  it('does not check by itself when that is turned off, but does on request', async () => {
    m.updateInfo.mockResolvedValue({ ...info, auto_check: false })
    m.checkForUpdate.mockResolvedValue(null)
    show()
    const button = await screen.findByRole('button', { name: 'Check for updates' })
    expect(m.checkForUpdate).not.toHaveBeenCalled()
    await userEvent.click(button)
    expect(await screen.findByText('You have the newest version.')).toBeInTheDocument()
  })

  it('saves the automatic check setting', async () => {
    show()
    await userEvent.click(await screen.findByRole('checkbox', { name: /automatically/ }))
    expect(m.setUpdateAutoCheck).toHaveBeenCalledWith(false)
  })

  it('explains a failed download and lets the user try again; a cancel is not an error', async () => {
    m.downloadUpdate.mockRejectedValueOnce(failure('DOWNLOAD_FAILED', 'It did not download.'))
    m.downloadUpdate.mockRejectedValueOnce(failure('CANCELLED', 'Cancelled.'))
    show()
    await userEvent.click(await screen.findByRole('button', { name: 'Download update' }))
    expect(await screen.findByText('It did not download.')).toBeInTheDocument()
    await userEvent.click(await screen.findByRole('button', { name: 'Download update' }))
    await waitFor(() => expect(m.downloadUpdate).toHaveBeenCalledTimes(2))
    expect(await screen.findByRole('button', { name: 'Download update' })).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('offers the download page when this copy cannot replace itself', async () => {
    m.updateInfo.mockResolvedValue({ ...info, can_install: false })
    show()
    await userEvent.click(await screen.findByRole('button', { name: 'Open the download page' }))
    expect(m.openUrl).toHaveBeenCalledWith(info.releases_url)
    expect(screen.queryByRole('button', { name: 'Download update' })).not.toBeInTheDocument()
  })
})
