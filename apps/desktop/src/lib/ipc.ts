// Typed wrappers around Tauri invoke/listen. All backend calls go through here: nothing else in
// the frontend may call `invoke` directly.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AppErrorDto } from '../bindings/AppErrorDto'
import type { AppEvent } from '../bindings/AppEvent'
import type { BookDto } from '../bindings/BookDto'
import type { SectionPreviewDto } from '../bindings/SectionPreviewDto'
import type { M4bDto } from '../bindings/M4bDto'
import type { BookOutputDto } from '../bindings/BookOutputDto'
import type { CatalogVoiceDto } from '../bindings/CatalogVoiceDto'
import type { DiagnosticsDto } from '../bindings/DiagnosticsDto'
import type { InstalledVoiceDto } from '../bindings/InstalledVoiceDto'
import type { JobDto } from '../bindings/JobDto'
import type { JobItemDto } from '../bindings/JobItemDto'
import type { QueueDto } from '../bindings/QueueDto'
import type { SetupDto } from '../bindings/SetupDto'
import type { SpeechSettingsDto } from '../bindings/SpeechSettingsDto'
import type { UpdateDto } from '../bindings/UpdateDto'
import type { UpdateInfoDto } from '../bindings/UpdateInfoDto'
import type { VoiceQueryDto } from '../bindings/VoiceQueryDto'
import type { ChapterEditDto } from '../bindings/ChapterEditDto'
import type { ChapterMapDto } from '../bindings/ChapterMapDto'
import type { ImportResultDto } from '../bindings/ImportResultDto'
import type { PreparedTextDto } from '../bindings/PreparedTextDto'
import type { SelectionOpDto } from '../bindings/SelectionOpDto'

/** An error from the backend, carrying the stable code and the user-facing message. */
export class IpcError extends Error {
  readonly dto: AppErrorDto

  constructor(dto: AppErrorDto) {
    super(dto.message)
    this.name = 'IpcError'
    this.dto = dto
  }

  get code(): string {
    return this.dto.code
  }
}

function isAppError(e: unknown): e is AppErrorDto {
  return typeof e === 'object' && e !== null && 'code' in e && 'message' in e
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (e) {
    if (isAppError(e)) throw new IpcError(e)
    throw new IpcError({
      code: 'INTERNAL',
      message: 'Something went wrong.',
      detail: String(e),
      book_id: null,
      section_id: null,
      recoverable: true,
    })
  }
}

export const ipc = {
  listBooks: () => call<BookDto[]>('list_books'),
  getBook: (id: string) => call<BookDto>('get_book', { id }),
  importEpub: (path: string, allowDuplicate = false) =>
    call<ImportResultDto>('import_epub', { path, allowDuplicate }),
  outputRoot: () => call<string | null>('output_root'),
  setOutputRoot: (path: string | null) => call<void>('set_output_root', { path }),
  setBookOutputRoot: (id: string, path: string | null) =>
    call<BookDto>('set_book_output_root', { id, path }),
  dataDir: () => call<string>('data_dir'),
  removeBook: (id: string) => call<void>('remove_book', { id }),
  getChapterMap: (bookId: string) => call<ChapterMapDto>('get_chapter_map', { bookId }),
  editChapterMap: (bookId: string, edit: ChapterEditDto) =>
    call<ChapterMapDto>('edit_chapter_map', { bookId, edit }),
  applySelection: (bookId: string, op: SelectionOpDto) =>
    call<ChapterMapDto>('apply_selection', { bookId, op }),
  redetectChapters: (bookId: string) => call<ChapterMapDto>('redetect_chapters', { bookId }),
  previewSection: (bookId: string, sectionId: string, announceTitle = true) =>
    call<PreparedTextDto>('preview_section', { bookId, sectionId, announceTitle }),
  previewWithAnchors: (bookId: string, sectionId: string, announceTitle = true) =>
    call<SectionPreviewDto>('preview_with_anchors', { bookId, sectionId, announceTitle }),

  // Speech setup and voices
  speechSetup: () => call<SetupDto>('speech_setup'),
  setPiperExe: (exe: string | null) => call<SetupDto>('set_piper_exe', { exe }),
  installRuntime: () => call<SetupDto>('install_runtime'),
  uninstallRuntime: () => call<SetupDto>('uninstall_runtime'),
  setFfmpegPath: (path: string | null) => call<SetupDto>('set_ffmpeg_path', { path }),
  installFfmpeg: () => call<SetupDto>('install_ffmpeg'),
  cancelTask: (name: string) => call<void>('cancel_task', { name }),
  setVoiceDirs: (dirs: string[]) => call<SetupDto>('set_voice_dirs', { dirs }),
  setSpeechSettings: (settings: SpeechSettingsDto) =>
    call<SetupDto>('set_speech_settings', { settings }),
  setAudioPreset: (preset: string, mp3Kbps = 64, aacKbps = 64) =>
    call<SetupDto>('set_audio_preset', { preset, mp3Kbps, aacKbps }),
  setStopAfterCurrent: (on: boolean) => call<void>('set_stop_after_current', { on }),
  moveJob: (jobId: string, newIndex: number) => call<void>('move_job', { jobId, newIndex }),
  refreshCatalog: () => call<void>('refresh_catalog'),
  searchCatalog: (query: VoiceQueryDto) => call<CatalogVoiceDto[]>('search_catalog', { query }),
  installedVoices: () => call<InstalledVoiceDto[]>('installed_voices'),
  installVoice: (key: string) => call<InstalledVoiceDto[]>('install_voice', { key }),
  removeVoice: (key: string) => call<InstalledVoiceDto[]>('remove_voice', { key }),
  useVoice: (key: string) => call<SetupDto>('use_voice', { key }),
  voiceSample: (key: string) => call<string>('voice_sample', { key }),
  testSection: (bookId: string, sectionId: string, voiceKey: string, maxChars = 1000) =>
    call<string>('test_section', { bookId, sectionId, voiceKey, maxChars }),

  // Conversion jobs
  queue: () => call<QueueDto>('queue'),
  enqueueBook: (bookId: string, voiceKey: string | null = null) =>
    call<JobDto>('enqueue_book', { bookId, voiceKey }),
  jobItems: (jobId: string) => call<JobItemDto[]>('job_items', { jobId }),
  pauseJob: (jobId: string) => call<void>('pause_job', { jobId }),
  resumeJob: (jobId: string) => call<void>('resume_job', { jobId }),
  cancelJob: (jobId: string) => call<void>('cancel_job', { jobId }),
  resumeQueue: () => call<void>('resume_queue'),
  retryJob: (jobId: string, sections: string[] = []) =>
    call<number>('retry_job', { jobId, sections }),
  regenerate: (jobId: string, sections: string[]) =>
    call<number>('regenerate', { jobId, sections }),
  buildM4b: (bookId: string) => call<M4bDto>('build_m4b', { bookId }),
  bookOutput: (bookId: string) => call<BookOutputDto>('book_output', { bookId }),
  diagnostics: () => call<DiagnosticsDto>('diagnostics'),
  quitApp: () => call<void>('quit_app'),

  // App updates
  updateInfo: () => call<UpdateInfoDto>('update_info'),
  setUpdateAutoCheck: (on: boolean) => call<void>('set_update_auto_check', { on }),
  checkForUpdate: () => call<UpdateDto | null>('check_for_update'),
  downloadUpdate: () => call<void>('download_update'),
  installUpdate: (stopConversion: boolean) => call<void>('install_update', { stopConversion }),
}

/** Backend event channels, as named by `AppEvent::channel` in n2a-app. */
export const channels = {
  libraryChanged: 'library://changed',
  chaptersChanged: 'chapters://changed',
  taskProgress: 'task://progress',
  jobsChanged: 'jobs://changed',
  jobProgress: 'jobs://progress',
  queue: 'jobs://queue',
  closeRequested: 'app://close-requested',
} as const

export function onBackendEvent(
  channel: (typeof channels)[keyof typeof channels],
  handler: (event: AppEvent) => void,
): Promise<UnlistenFn> {
  return listen<AppEvent>(channel, (e) => handler(e.payload))
}
