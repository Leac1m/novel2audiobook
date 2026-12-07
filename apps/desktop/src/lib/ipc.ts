// Typed wrappers around Tauri invoke/listen. All backend calls go through here: nothing else in
// the frontend may call `invoke` directly.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AppErrorDto } from '../bindings/AppErrorDto'
import type { AppEvent } from '../bindings/AppEvent'
import type { BookDto } from '../bindings/BookDto'
import type { SectionPreviewDto } from '../bindings/SectionPreviewDto'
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
}

/** Backend event channels, as named by `AppEvent::channel` in n2a-app. */
export const channels = {
  libraryChanged: 'library://changed',
  chaptersChanged: 'chapters://changed',
} as const

export function onBackendEvent(
  channel: (typeof channels)[keyof typeof channels],
  handler: (event: AppEvent) => void,
): Promise<UnlistenFn> {
  return listen<AppEvent>(channel, (e) => handler(e.payload))
}
