import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { SetupDto } from '../../bindings/SetupDto'

const setup = { preset: 'custom', custom_mp3_kbps: 96, custom_aac_kbps: 80 } as SetupDto
const set = vi.fn().mockResolvedValue(setup)
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      speechSetup: () => Promise.resolve(setup),
      setAudioPreset: (...a: unknown[]) => set(...a),
    },
  }
})
import { AudioSettings } from './AudioSettings'

describe('AudioSettings', () => {
  it('shows the custom bitrates and saves them', async () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <AudioSettings />
      </QueryClientProvider>,
    )
    const mp3 = await screen.findByLabelText('MP3 kbit/s')
    expect(mp3).toHaveValue(96)
    await userEvent.clear(mp3)
    await userEvent.type(mp3, '128')
    await userEvent.tab()
    await waitFor(() => expect(set).toHaveBeenCalledWith('custom', 128, 80))
  })
})
