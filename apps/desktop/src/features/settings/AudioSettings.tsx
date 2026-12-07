import { toast } from 'sonner'
import { toAppError } from '../../components/ErrorDisplay'
import { ipc } from '../../lib/ipc'
import { useSetup, useSetupAction } from '../../lib/queries'

const PRESETS = [
  { value: 'standard', label: 'Standard', hint: 'Small files, clear speech (mono, 64 kbit/s MP3)' },
  {
    value: 'high',
    label: 'High',
    hint: 'Larger files, a little more detail (mono, 96 kbit/s MP3)',
  },
] as const

export function AudioSettings() {
  const { data } = useSetup()
  const act = useSetupAction()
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
      <p className="text-sm text-muted-foreground">Applies to chapters converted from now on.</p>
    </fieldset>
  )
}
