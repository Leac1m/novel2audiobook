import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import type { SetupDto } from '../../bindings/SetupDto'
import { isReady, stepsFor } from './steps'

const base: SetupDto = {
  piper_mode: 'managed',
  custom_exe: null,
  managed: { state: 'installed', version: '1', detail: null },
  health: { ok: true, code: 'OK', message: 'Piper is ready.' },
  ffmpeg: { ok: true, origin: 'path', path: '/usr/bin/ffmpeg', message: null, custom: null },
  voice_dirs: [],
  last_voice: 'v',
  preset: 'standard',
  custom_mp3_kbps: 64,
  custom_aac_kbps: 64,
  settings: {
    speed: 1,
    sentence_pause: 0.2,
    scene_break_pause: 1.2,
    title_pause: 0.8,
    speaker: null,
    volume_db: 0,
  },
  installed_voice_count: 1,
  output_root: '/out',
}
let current = base
const voiceSample = vi.fn().mockResolvedValue('/s.mp3')
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      speechSetup: () => Promise.resolve(current),
      voiceSample: (...a: unknown[]) => voiceSample(...a),
    },
  }
})
import { SetupPage } from './SetupPage'

const renderPage = () =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <MemoryRouter>
        <SetupPage />
      </MemoryRouter>
    </QueryClientProvider>,
  )

describe('first-run setup', () => {
  it('derives each step from what the backend reports', () => {
    const s = stepsFor({
      ...base,
      output_root: null,
      installed_voice_count: 0,
      last_voice: null,
      ffmpeg: { ...base.ffmpeg, ok: false, message: 'FFmpeg was not found.' },
    })
    expect(s.map((x) => [x.id, x.done])).toEqual([
      ['folder', false],
      ['ffmpeg', false],
      ['piper', true],
      ['voice', false],
    ])
    expect(isReady(base)).toBe(true)
  })

  it('counts completed steps and offers no sample until everything is ready', async () => {
    current = { ...base, output_root: null }
    renderPage()
    expect(await screen.findByText('3 of 4 complete')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Play a sample' })).toBeNull()
  })

  it('ends with a sample once everything is ready', async () => {
    current = base
    renderPage()
    await userEvent.click(await screen.findByRole('button', { name: 'Play a sample' }))
    expect(voiceSample).toHaveBeenCalledWith('v')
    expect(screen.getByRole('link', { name: 'Import your first EPUB' })).toBeInTheDocument()
  })
})
