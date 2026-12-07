import { useState } from 'react'
import { toast } from 'sonner'
import { toAppError } from '../../components/ErrorDisplay'
import { ipc } from '../../lib/ipc'
import { useSetup, useSetupAction } from '../../lib/queries'

const PRESETS = [
  { value: 'standard', label: 'Standard', hint: 'Small files, clear speech (mono, 64 kbit/s MP3)' },
  {
    value: 'high',
    label: 'High',
    hint: 'Larger files, a little more detail (mono, 128 kbit/s MP3)',
  },
] as const

export function AudioSettings() {
  const { data } = useSetup()
  const act = useSetupAction()
  const [mp3, setMp3] = useState<number | null>(null)
  const [aac, setAac] = useState<number | null>(null)
  const mp3v = mp3 ?? data?.custom_mp3_kbps ?? 64
  const aacv = aac ?? data?.custom_aac_kbps ?? 64
  const save = (preset: string, a = mp3v, b = aacv) =>
    act.mutate(
      { run: () => ipc.setAudioPreset(preset, a, b) },
      { onError: (e) => toast.error(toAppError(e).message) },
    )
  return (
    <fieldset className="space-y-2">
      <legend className="mb-2 text-xl font-semibold">Audio quality</legend>
      {PRESETS.map((p) => (
        <label
          key={p.value}
          className="flex cursor-pointer items-start gap-3 rounded-control border border-border p-3 has-[:checked]:border-primary has-[:checked]:bg-selection"
        >
          <input
            type="radio"
            name="preset"
            checked={data?.preset === p.value}
            onChange={() =>
              act.mutate(
                { run: () => ipc.setAudioPreset(p.value) },
                { onError: (e) => toast.error(toAppError(e).message) },
              )
            }
          />
          <span>
            <span className="block font-medium">{p.label}</span>
            <span className="text-sm text-muted-foreground">{p.hint}</span>
          </span>
        </label>
      ))}
      <label className="flex cursor-pointer items-start gap-3 rounded-control border border-border p-3 has-[:checked]:border-primary has-[:checked]:bg-selection">
        <input
          type="radio"
          name="preset"
          checked={data?.preset === 'custom'}
          onChange={() => save('custom')}
        />
        <span className="flex-1">
          <span className="block font-medium">Custom</span>
          <span className="text-sm text-muted-foreground">Choose the bitrates yourself.</span>
          {data?.preset === 'custom' && (
            <span className="mt-2 flex gap-4 text-sm">
              <label>
                MP3 kbit/s{' '}
                <input
                  type="number"
                  min={32}
                  max={320}
                  step={16}
                  value={mp3v}
                  onChange={(e) => setMp3(Number(e.target.value))}
                  onBlur={() => save('custom')}
                  className="h-8 w-20 rounded-control border border-input bg-background px-2"
                />
              </label>
              <label>
                AAC kbit/s{' '}
                <input
                  type="number"
                  min={32}
                  max={320}
                  step={16}
                  value={aacv}
                  onChange={(e) => setAac(Number(e.target.value))}
                  onBlur={() => save('custom')}
                  className="h-8 w-20 rounded-control border border-input bg-background px-2"
                />
              </label>
            </span>
          )}
        </span>
      </label>
      <p className="text-sm text-muted-foreground">Applies to chapters converted from now on.</p>
    </fieldset>
  )
}
