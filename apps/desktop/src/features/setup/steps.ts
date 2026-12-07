import type { SetupDto } from '../../bindings/SetupDto'

export interface Step {
  id: 'folder' | 'ffmpeg' | 'piper' | 'voice'
  title: string
  done: boolean
  summary: string
}

/** The first-run checklist, derived entirely from what the backend reports. */
export function stepsFor(s: SetupDto): Step[] {
  return [
    {
      id: 'folder',
      title: 'Output folder',
      done: s.output_root !== null,
      summary: s.output_root ?? 'Choose where finished audiobooks are saved.',
    },
    {
      id: 'ffmpeg',
      title: 'Audio tools (FFmpeg)',
      done: s.ffmpeg.ok,
      summary: s.ffmpeg.ok
        ? `Found: ${s.ffmpeg.path}`
        : (s.ffmpeg.message ?? 'FFmpeg was not found.'),
    },
    {
      id: 'piper',
      title: 'Text-to-speech (Piper)',
      done: s.health.ok,
      summary: s.health.message,
    },
    {
      id: 'voice',
      title: 'Choose a voice',
      done: s.installed_voice_count > 0 && s.last_voice !== null,
      summary:
        s.installed_voice_count > 0
          ? (s.last_voice ?? 'Pick one of your installed voices.')
          : 'Download at least one voice to continue.',
    },
  ]
}

export const isReady = (s: SetupDto) => stepsFor(s).every((x) => x.done)
