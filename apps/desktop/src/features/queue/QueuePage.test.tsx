import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { JobDto } from '../../bindings/JobDto'
import type { JobItemDto } from '../../bindings/JobItemDto'
import type { QueueDto } from '../../bindings/QueueDto'

const job = (over: Partial<JobDto> = {}): JobDto => ({
  id: 'j1',
  book_id: 'b1',
  book_title: 'The Long Road',
  status: 'running',
  block_reason: null,
  interrupted: false,
  total: 10,
  done: 3,
  failed: 0,
  output_dir: '/out',
  voice: 'lessac',
  preset: 'standard',
  queue_pos: 0,
  ...over,
})
let q: QueueDto = { jobs: [job()], stop_after_current: false, paused_reason: null }
let items: JobItemDto[] = []
const calls = {
  move: vi.fn(),
  stop: vi.fn(),
  pause: vi.fn(),
  resume: vi.fn(),
  cancel: vi.fn(),
  retry: vi.fn(),
  resumeQueue: vi.fn(),
}
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      queue: () => Promise.resolve(q),
      jobItems: () => Promise.resolve(items),
      moveJob: (...a: unknown[]) => calls.move(...a),
      setStopAfterCurrent: (...a: unknown[]) => calls.stop(...a),
      pauseJob: (...a: unknown[]) => calls.pause(...a),
      resumeJob: (...a: unknown[]) => calls.resume(...a),
      cancelJob: (...a: unknown[]) => calls.cancel(...a),
      retryJob: (...a: unknown[]) => calls.retry(...a),
      resumeQueue: (...a: unknown[]) => calls.resumeQueue(...a),
    },
  }
})
import { QueuePage } from './QueuePage'

function renderPage() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <QueuePage />
      </MemoryRouter>
    </QueryClientProvider>,
  )
}
beforeEach(() => {
  q = { jobs: [job()], stop_after_current: false, paused_reason: null }
  items = []
  Object.values(calls).forEach((f) => f.mockReset().mockResolvedValue(undefined))
})

describe('QueuePage', () => {
  it('shows progress for the running job and pauses it', async () => {
    renderPage()
    expect(await screen.findByText('The Long Road')).toBeInTheDocument()
    expect(screen.getByText('3/10')).toBeInTheDocument()
    expect(screen.getByText('Converting')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: /Pause/ }))
    await waitFor(() => expect(calls.pause).toHaveBeenCalledWith('j1'))
  })

  it('asks before cancelling', async () => {
    renderPage()
    await userEvent.click(await screen.findByRole('button', { name: /Cancel/ }))
    expect(calls.cancel).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Cancel conversion' }))
    await waitFor(() => expect(calls.cancel).toHaveBeenCalledWith('j1'))
  })

  it('offers resume or dismiss for an interrupted job', async () => {
    q = {
      jobs: [job({ status: 'paused', interrupted: true })],
      stop_after_current: false,
      paused_reason: 'The app stopped.',
    }
    renderPage()
    expect(await screen.findByText(/was interrupted at chapter 4/)).toBeInTheDocument()
    expect(screen.getByText(/All 3 finished chapters are saved/)).toBeInTheDocument()
    await userEvent.click(screen.getAllByRole('button', { name: 'Resume' })[0] as HTMLElement)
    await waitFor(() => expect(calls.resume).toHaveBeenCalledWith('j1'))
    await userEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(screen.queryByText(/was interrupted/)).toBeNull()
  })

  it('names a runtime problem that paused the queue and resumes it', async () => {
    q = {
      jobs: [job({ status: 'queued' })],
      stop_after_current: false,
      paused_reason: 'The speech engine could not be found.',
    }
    renderPage()
    expect(await screen.findByText(/speech engine could not be found/)).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Resume' }))
    await waitFor(() => expect(calls.resumeQueue).toHaveBeenCalled())
  })

  it('lists failed chapters with reasons and retries one or all', async () => {
    q = {
      jobs: [job({ status: 'completed_with_failures', total: 3, done: 2, failed: 1 })],
      stop_after_current: false,
      paused_reason: null,
    }
    items = [
      {
        section_id: 's2',
        title: 'Chapter 2',
        ord: 1,
        status: 'failed',
        attempts: 1,
        error_code: 'PIPER_CRASHED',
        error_message: 'The speech engine stopped.',
        file_name: null,
        duration_seconds: null,
      },
    ]
    renderPage()
    expect(
      await screen.findByText(/1 chapter failed. Your other 2 chapters are saved/),
    ).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: /Retry failed/ }))
    await waitFor(() => expect(calls.retry).toHaveBeenCalledWith('j1', []))
    await userEvent.click(screen.getByText('Which chapters'))
    expect(await screen.findByText('The speech engine stopped.')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }))
    await waitFor(() => expect(calls.retry).toHaveBeenCalledWith('j1', ['s2']))
  })

  it('filters by tab', async () => {
    q = {
      jobs: [job(), job({ id: 'j2', book_title: 'Other', status: 'completed' })],
      stop_after_current: false,
      paused_reason: null,
    }
    renderPage()
    await screen.findByText('Other')
    await userEvent.click(screen.getByRole('tab', { name: /Completed/ }))
    expect(screen.queryByText('The Long Road')).toBeNull()
    expect(screen.getByText('Other')).toBeInTheDocument()
  })

  it('moves a waiting book up and can stop after the current book', async () => {
    q = {
      jobs: [
        job({ id: 'a', book_title: 'First' }),
        job({ id: 'b', book_title: 'Second', status: 'queued' }),
      ],
      stop_after_current: false,
      paused_reason: null,
    }
    renderPage()
    await userEvent.click(await screen.findByRole('button', { name: 'Move Second up' }))
    await waitFor(() => expect(calls.move).toHaveBeenCalledWith('b', 0))
    expect(screen.getByRole('button', { name: 'Move First up' })).toBeDisabled()
    await userEvent.click(screen.getByLabelText('Stop after the current book'))
    await waitFor(() => expect(calls.stop).toHaveBeenCalledWith(true))
  })
})
