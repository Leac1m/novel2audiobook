import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { CatalogVoiceDto } from '../../bindings/CatalogVoiceDto'
import type { InstalledVoiceDto } from '../../bindings/InstalledVoiceDto'
import type { SetupDto } from '../../bindings/SetupDto'

const setup = (over: Partial<SetupDto> = {}): SetupDto => ({
  piper_mode: 'managed',
  custom_exe: null,
  managed: { state: 'not_installed', version: null, detail: null },
  health: { ok: false, code: 'PIPER_MISSING', message: 'The speech engine is not installed.' },
  ffmpeg: { ok: true, origin: 'path', path: '/usr/bin/ffmpeg', message: null, custom: null },
  voice_dirs: [],
  last_voice: 'en_US-lessac-low',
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
  output_root: null,
  ...over,
})
const cat = (key: string, installed: boolean): CatalogVoiceDto => ({
  key,
  name: key.split('-')[1] ?? key,
  language: 'English (US)',
  family: 'en',
  quality: 'low',
  num_speakers: 1,
  size_mb: 60,
  installed,
  card_url: 'https://huggingface.co/rhasspy/piper-voices/tree/main/x',
})
const voice = (over: Partial<InstalledVoiceDto> = {}): InstalledVoiceDto => ({
  key: 'en_US-lessac-low',
  managed: true,
  num_speakers: 1,
  quality: 'low',
  sample_rate: 22050,
  problem: null,
  controls: [
    { key: 'speed', min: 0.5, max: 2, step: 0.05, default: 1, unit: '×' },
    { key: 'volume', min: -12, max: 12, step: 1, default: 0, unit: 'dB' },
  ],
  ...over,
})

let current = setup()
let voices = [voice()]
const api = {
  installVoice: vi.fn(),
  useVoice: vi.fn(),
  installRuntime: vi.fn(),
  setSpeechSettings: vi.fn(),
  setPiperExe: vi.fn(),
}
vi.mock('../../lib/ipc', async (orig) => {
  const real = await orig<typeof import('../../lib/ipc')>()
  return {
    ...real,
    ipc: {
      ...real.ipc,
      speechSetup: () => Promise.resolve(current),
      installedVoices: () => Promise.resolve(voices),
      searchCatalog: () =>
        Promise.resolve([cat('en_US-lessac-low', true), cat('en_US-ryan-high', false)]),
      cancelTask: vi.fn(),
      voiceSample: () => Promise.resolve('/tmp/s.mp3'),
      installVoice: (...a: unknown[]) => api.installVoice(...a),
      useVoice: (...a: unknown[]) => api.useVoice(...a),
      installRuntime: (...a: unknown[]) => api.installRuntime(...a),
      setSpeechSettings: (...a: unknown[]) => api.setSpeechSettings(...a),
      setPiperExe: (...a: unknown[]) => api.setPiperExe(...a),
    },
  }
})

import { EngineSetup } from './EngineSetup'
import { VoiceStudio } from './VoiceStudio'

function wrap(ui: React.ReactElement) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>)
}

beforeEach(() => {
  current = setup()
  voices = [voice()]
  Object.values(api).forEach((f) => f.mockReset().mockResolvedValue(setup()))
})

describe('VoiceStudio', () => {
  it('lists installed and downloadable voices with a model card link', async () => {
    wrap(<VoiceStudio />)
    expect(await screen.findByText('lessac')).toBeInTheDocument()
    expect(screen.getByText('ryan')).toBeInTheDocument()
    expect(screen.getAllByRole('link', { name: /Model card/ })).toHaveLength(2)
    expect(screen.getByRole('button', { name: 'Download' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'In use' })).toBeInTheDocument()
  })

  it('downloads a voice and chooses an installed one', async () => {
    api.installVoice.mockResolvedValue([])
    wrap(<VoiceStudio />)
    await userEvent.click(await screen.findByRole('button', { name: 'Download' }))
    await waitFor(() => expect(api.installVoice).toHaveBeenCalledWith('en_US-ryan-high'))
  })

  it('shows only the controls the voice supports, and never pitch', async () => {
    wrap(<VoiceStudio />)
    const panel = await screen.findByRole('complementary', { name: 'Selected voice' })
    await within(panel).findByLabelText('Speed')
    expect(within(panel).getByLabelText('Volume')).toBeInTheDocument()
    expect(within(panel).queryByLabelText('Sentence gap')).toBeNull()
    expect(within(panel).queryByLabelText(/pitch/i)).toBeNull()
    expect(within(panel).getByText(/Pitch isn’t supported/)).toBeInTheDocument()
  })

  it('explains why an unusable voice cannot be used', async () => {
    voices = [voice({ problem: 'The settings file is missing.', controls: [] })]
    wrap(<VoiceStudio />)
    expect(
      await screen.findByText(/cannot be used: The settings file is missing/),
    ).toBeInTheDocument()
  })

  it('saves a changed control', async () => {
    wrap(<VoiceStudio />)
    const speed = await screen.findByLabelText('Speed')
    fireEvent.change(speed, { target: { value: '1.5' } })
    await waitFor(() => expect(api.setSpeechSettings).toHaveBeenCalled())
    expect(api.setSpeechSettings.mock.calls[0]?.[0]).toMatchObject({ speed: 1.5 })
  })
})

describe('EngineSetup', () => {
  it('offers to install the managed engine and says what is missing', async () => {
    wrap(<EngineSetup />)
    expect(await screen.findByText('The speech engine is not installed.')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Install' }))
    await waitFor(() => expect(api.installRuntime).toHaveBeenCalled())
  })

  it('reports FFmpeg status', async () => {
    current = setup({
      ffmpeg: {
        ok: false,
        origin: null,
        path: null,
        message: 'FFmpeg was not found.',
        custom: null,
      },
    })
    wrap(<EngineSetup />)
    expect(await screen.findByText('FFmpeg was not found.')).toBeInTheDocument()
  })
})
