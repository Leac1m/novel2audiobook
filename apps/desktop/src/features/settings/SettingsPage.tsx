import { PageHeader } from '../../layout/PageHeader'
import { useTheme, type ThemeChoice } from '../../lib/theme'

const THEMES: { value: ThemeChoice; label: string }[] = [
  { value: 'system', label: 'Match system' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
]

/** Skeleton: appearance now; output folder and data locations arrive with U2 and the settings task. */
export function SettingsPage() {
  const { choice, setChoice } = useTheme()
  return (
    <>
      <PageHeader title="Settings" />
      <div className="max-w-xl space-y-8 px-6 pb-6">
        <section aria-labelledby="appearance">
          <h2 id="appearance" className="mb-2 text-xl font-semibold">
            Appearance
          </h2>
          <fieldset className="flex gap-2">
            <legend className="sr-only">Theme</legend>
            {THEMES.map((t) => (
              <label
                key={t.value}
                className="flex cursor-pointer items-center gap-2 rounded-control border border-border px-3 py-2 has-[:checked]:border-primary has-[:checked]:bg-selection"
              >
                <input
                  type="radio"
                  name="theme"
                  value={t.value}
                  checked={choice === t.value}
                  onChange={() => setChoice(t.value)}
                />
                {t.label}
              </label>
            ))}
          </fieldset>
        </section>
        <section aria-labelledby="output">
          <h2 id="output" className="mb-2 text-xl font-semibold">
            Audiobook folder
          </h2>
          <p className="text-muted-foreground">
            Where finished audiobooks are saved. You will be able to choose it here soon.
          </p>
        </section>
        <section aria-labelledby="data">
          <h2 id="data" className="mb-2 text-xl font-semibold">
            Data
          </h2>
          <p className="text-muted-foreground">
            Your library, voices and logs are stored in the app’s data folder.
          </p>
        </section>
      </div>
    </>
  )
}
