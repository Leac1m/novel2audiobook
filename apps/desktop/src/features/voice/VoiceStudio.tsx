import { Download, ExternalLink, Play, Search, Trash2 } from 'lucide-react'
import { useMemo, useState } from 'react'
import { toast } from 'sonner'
import type { InstalledVoiceDto } from '../../bindings/InstalledVoiceDto'
import type { SpeechSettingsDto } from '../../bindings/SpeechSettingsDto'
import { toAppError } from '../../components/ErrorDisplay'
import { Button } from '../../components/ui/button'
import { useAudio } from '../../lib/audio-store'
import { ipc } from '../../lib/ipc'
import {
  useCatalog,
  useInstalledVoices,
  useSaveSpeech,
  useSetup,
  useSetupAction,
} from '../../lib/queries'
import { TaskBar } from './TaskBar'

const FAMILIES = [
  ['', 'All languages'],
  ['en', 'English'],
  ['de', 'German'],
  ['fr', 'French'],
  ['es', 'Spanish'],
  ['it', 'Italian'],
  ['nl', 'Dutch'],
  ['pt', 'Portuguese'],
  ['ru', 'Russian'],
  ['zh', 'Chinese'],
] as const

const SETTING_FIELD = {
  speed: 'speed',
  volume: 'volume_db',
  sentence_pause: 'sentence_pause',
  speaker: 'speaker',
} as const

const LABEL: Record<string, string> = {
  speed: 'Speed',
  volume: 'Volume',
  sentence_pause: 'Sentence gap',
  speaker: 'Speaker',
}

function Controls({ voice, settings }: { voice: InstalledVoiceDto; settings: SpeechSettingsDto }) {
  const save = useSaveSpeech()
  const set = (patch: Partial<SpeechSettingsDto>) => save.mutate({ ...settings, ...patch })
  if (voice.problem) {
    return <p className="text-sm text-destructive">This voice cannot be used: {voice.problem}</p>
  }
  return (
    <div className="space-y-3">
      {voice.controls.map((c) => {
        const field = SETTING_FIELD[c.key as keyof typeof SETTING_FIELD]
        const raw = settings[field]
        const value = raw ?? c.default
        return (
          <label key={c.key} className="block text-sm">
            <span className="flex justify-between">
              <span>{LABEL[c.key] ?? c.key}</span>
              <span className="tabular-nums text-muted-foreground">
                {c.key === 'speaker'
                  ? `#${value}`
                  : `${Number(value).toFixed(c.step < 0.1 ? 2 : 1)} ${c.unit}`}
              </span>
            </span>
            <input
              type="range"
              aria-label={LABEL[c.key] ?? c.key}
              min={c.min}
              max={c.max}
              step={c.step}
              value={value}
              onChange={(e) =>
                set({ [field]: Number(e.target.value) } as Partial<SpeechSettingsDto>)
              }
              className="w-full accent-[var(--primary)]"
            />
          </label>
        )
      })}
      <p className="text-xs text-muted-foreground">Pitch isn’t supported by Piper voices.</p>
      <button
        type="button"
        className="text-sm text-primary underline underline-offset-2"
        onClick={() =>
          set(
            Object.fromEntries(
              voice.controls.map((c) => [
                SETTING_FIELD[c.key as keyof typeof SETTING_FIELD],
                c.key === 'speaker' ? null : c.default,
              ]),
            ) as Partial<SpeechSettingsDto>,
          )
        }
      >
        Reset to defaults
      </button>
    </div>
  )
}

/**
 * Browse and download voices, pick one, tune it, and hear a sample or a test of the current
 * chapter (design.md §5.5). Used in the book's Voice tab and in Settings.
 */
export function VoiceStudio({
  bookId,
  sectionId,
  language = '',
}: {
  bookId?: string
  sectionId?: string
  language?: string
}) {
  const [text, setText] = useState('')
  const [family, setFamily] = useState(
    FAMILIES.some(([f]) => f === language.slice(0, 2)) ? language.slice(0, 2) : '',
  )
  const [installedOnly, setInstalledOnly] = useState(false)
  const catalog = useCatalog({ text, family: family || null, quality: null })
  const installed = useInstalledVoices()
  const setup = useSetup()
  const act = useSetupAction()
  const play = useAudio((s) => s.play)
  const [busy, setBusy] = useState<string | null>(null)
  const selectedKey = setup.data?.last_voice ?? null
  const selected = installed.data?.find((v) => v.key === selectedKey) ?? null

  const rows = useMemo(() => {
    const cat = catalog.data ?? []
    const catKeys = new Set(cat.map((c) => c.key))
    const external = (installed.data ?? [])
      .filter(
        (v) =>
          !catKeys.has(v.key) && (text === '' || v.key.toLowerCase().includes(text.toLowerCase())),
      )
      .map((v) => ({
        key: v.key,
        name: v.key,
        language: 'Your own',
        family: '',
        quality: v.quality ?? '',
        num_speakers: v.num_speakers,
        size_mb: 0,
        installed: true,
        card_url: '',
      }))
    const all = [...external, ...cat]
    return installedOnly ? all.filter((r) => r.installed) : all
  }, [catalog.data, installed.data, installedOnly, text])

  const guard = async (what: string, fn: () => Promise<void>) => {
    setBusy(what)
    try {
      await fn()
    } catch (e) {
      toast.error(toAppError(e).message)
    } finally {
      setBusy(null)
    }
  }

  const choose = (key: string) =>
    act.mutate(
      { run: () => ipc.useVoice(key) },
      { onError: (e) => toast.error(toAppError(e).message) },
    )

  return (
    <div className="grid gap-6 lg:grid-cols-[1fr_20rem]">
      <div className="min-w-0 space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <label className="relative">
            <span className="sr-only">Search voices</span>
            <Search
              className="pointer-events-none absolute left-2 top-2 size-4 text-muted-foreground"
              aria-hidden="true"
            />
            <input
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder="Search voices…"
              className="h-8 w-52 rounded-control border border-input bg-background pl-8 pr-2 text-sm"
            />
          </label>
          <select
            aria-label="Language"
            value={family}
            onChange={(e) => setFamily(e.target.value)}
            className="h-8 rounded-control border border-input bg-background px-2 text-sm"
          >
            {FAMILIES.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
          <label className="flex items-center gap-1.5 text-sm">
            <input
              type="checkbox"
              checked={installedOnly}
              onChange={(e) => setInstalledOnly(e.target.checked)}
              className="size-4 accent-[var(--primary)]"
            />
            Installed only
          </label>
        </div>
        {rows.length === 0 && <p className="py-6 text-muted-foreground">No voices match.</p>}
        <ul
          className="divide-y divide-border rounded-card border border-border"
          aria-label="Voices"
        >
          {rows.slice(0, 100).map((v) => {
            const task = `voice:${v.key}`
            return (
              <li
                key={v.key}
                className={`flex flex-wrap items-center gap-3 px-3 py-2 ${v.key === selectedKey ? 'bg-selection' : ''}`}
              >
                <span
                  aria-hidden="true"
                  className="flex size-8 shrink-0 items-center justify-center rounded-control bg-muted text-sm font-medium"
                >
                  {v.name.charAt(0).toUpperCase()}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium">{v.name}</div>
                  <div className="text-xs text-muted-foreground">
                    {v.language} · {v.quality || 'unknown quality'}
                    {v.size_mb > 0 && ` · ${Math.round(v.size_mb)} MB`}
                    {v.num_speakers > 1 && ` · ${v.num_speakers} speakers`}
                  </div>
                </div>
                {v.card_url && (
                  <a
                    href={v.card_url}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 text-xs text-primary hover:underline"
                  >
                    Model card <ExternalLink className="size-3" aria-hidden="true" />
                  </a>
                )}
                {v.installed ? (
                  <>
                    <Button
                      size="icon-sm"
                      variant="ghost"
                      aria-label={`Play a sample of ${v.name}`}
                      disabled={busy !== null}
                      onClick={() =>
                        void guard(`sample:${v.key}`, async () => {
                          play(await ipc.voiceSample(v.key), `Sample: ${v.name}`)
                        })
                      }
                    >
                      <Play />
                    </Button>
                    <Button
                      size="sm"
                      variant={v.key === selectedKey ? 'secondary' : 'outline'}
                      aria-pressed={v.key === selectedKey}
                      onClick={() => choose(v.key)}
                    >
                      {v.key === selectedKey ? 'In use' : 'Use'}
                    </Button>
                    {installed.data?.find((i) => i.key === v.key)?.managed && (
                      <Button
                        size="icon-sm"
                        variant="ghost"
                        aria-label={`Remove ${v.name}`}
                        onClick={() =>
                          act.mutate(
                            { run: () => ipc.removeVoice(v.key) },
                            { onError: (e) => toast.error(toAppError(e).message) },
                          )
                        }
                      >
                        <Trash2 />
                      </Button>
                    )}
                  </>
                ) : (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() =>
                      act.mutate(
                        { task, run: () => ipc.installVoice(v.key) },
                        { onError: (e) => toast.error(toAppError(e).message) },
                      )
                    }
                  >
                    <Download /> Download
                  </Button>
                )}
                <div className="w-full">
                  <TaskBar task={task} label="Downloading…" />
                </div>
              </li>
            )
          })}
        </ul>
        {rows.length > 100 && (
          <p className="text-sm text-muted-foreground">
            Showing 100 of {rows.length}. Search to narrow the list.
          </p>
        )}
      </div>

      <aside
        aria-label="Selected voice"
        className="space-y-4 rounded-card border border-border p-4"
      >
        {selected && setup.data ? (
          <>
            <div>
              <h3 className="text-lg font-semibold">{selected.key}</h3>
              <p className="text-xs text-muted-foreground">
                {selected.quality ?? 'unknown quality'} ·{' '}
                {selected.num_speakers > 1 ? `${selected.num_speakers} speakers` : 'one speaker'}
              </p>
            </div>
            <Controls voice={selected} settings={setup.data.settings} />
            <div className="space-y-2 border-t border-border pt-3">
              <h4 className="font-medium">Test</h4>
              {bookId && sectionId ? (
                <Button
                  size="sm"
                  disabled={busy !== null}
                  onClick={() =>
                    void guard('test', async () => {
                      play(
                        await ipc.testSection(bookId, sectionId, selected.key, 1000),
                        'Chapter test',
                      )
                    })
                  }
                >
                  {busy === 'test' ? 'Generating…' : 'Generate from the first 1,000 characters'}
                </Button>
              ) : (
                <p className="text-sm text-muted-foreground">
                  Open a book’s Voice tab to test a chapter.
                </p>
              )}
              <Button
                size="sm"
                variant="outline"
                disabled={busy !== null}
                onClick={() =>
                  void guard('sample', async () => {
                    play(await ipc.voiceSample(selected.key), `Sample: ${selected.key}`)
                  })
                }
              >
                {busy === 'sample' ? 'Generating…' : 'Play a sample sentence'}
              </Button>
            </div>
          </>
        ) : (
          <p className="text-sm text-muted-foreground">
            Download a voice, then choose “Use” to tune it and hear it here.
          </p>
        )}
      </aside>
    </div>
  )
}
