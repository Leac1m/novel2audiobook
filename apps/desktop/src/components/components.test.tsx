import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { ErrorDisplay } from './ErrorDisplay'
import { StatusBadge, type Status } from './StatusBadge'
import { IpcError } from '../lib/ipc'

describe('StatusBadge', () => {
  const all: Status[] = ['pending', 'running', 'completed', 'failed', 'stale', 'paused', 'excluded']
  it.each(all)('%s shows an icon and a text label', (status) => {
    const { container } = render(<StatusBadge status={status} />)
    expect(container.querySelector('svg')).not.toBeNull()
    expect(container.textContent?.trim().length).toBeGreaterThan(0)
  })

  it('allows a custom label while keeping the icon', () => {
    const { container } = render(<StatusBadge status="running" label="Converting 37/150" />)
    expect(screen.getByText('Converting 37/150')).toBeInTheDocument()
    expect(container.querySelector('svg')).not.toBeNull()
  })
})

describe('ErrorDisplay', () => {
  const dto = {
    code: 'EPUB_INVALID_ARCHIVE',
    message: 'This file is not a valid EPUB.',
    detail: 'zip: could not find EOCD',
    book_id: null,
    section_id: null,
    recoverable: false,
  }

  it('shows the plain message first and the diagnostics behind Details', async () => {
    render(<ErrorDisplay error={new IpcError(dto)} />)
    expect(screen.getByRole('alert')).toHaveTextContent('This file is not a valid EPUB.')
    const details = screen.getByText('Details').closest('details')
    expect(details).not.toHaveAttribute('open')
    await userEvent.setup().click(screen.getByText('Details'))
    expect(details).toHaveAttribute('open')
    expect(screen.getByText(/EOCD/)).toBeInTheDocument()
    expect(screen.getByText(/EPUB_INVALID_ARCHIVE/)).toBeInTheDocument()
  })

  it('wraps unknown errors without exposing raw text as the message', () => {
    render(<ErrorDisplay error={new Error('kaboom')} />)
    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong.')
  })

  it('offers a retry only for recoverable errors', () => {
    const { rerender } = render(<ErrorDisplay error={new IpcError(dto)} onRetry={() => {}} />)
    expect(screen.queryByText('Try again')).toBeNull()
    rerender(
      <ErrorDisplay error={new IpcError({ ...dto, recoverable: true })} onRetry={() => {}} />,
    )
    expect(screen.getByText('Try again')).toBeInTheDocument()
  })
})
