// TanStack Query hooks: server state lives here, UI-only state lives in Zustand.
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { ChapterEditDto } from '../bindings/ChapterEditDto'
import type { SelectionOpDto } from '../bindings/SelectionOpDto'
import type { SpeechSettingsDto } from '../bindings/SpeechSettingsDto'
import type { VoiceQueryDto } from '../bindings/VoiceQueryDto'
import { ipc } from './ipc'
import { useJobsUi } from './jobs-store'

export const queryKeys = {
  books: ['books'] as const,
  chapterMap: (bookId: string) => ['chapter-map', bookId] as const,
}

export function useBooks() {
  return useQuery({ queryKey: queryKeys.books, queryFn: ipc.listBooks })
}

export function useImportEpub() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ path, allowDuplicate = false }: { path: string; allowDuplicate?: boolean }) =>
      ipc.importEpub(path, allowDuplicate),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.books }),
  })
}

export function useChapterMap(bookId: string | undefined) {
  return useQuery({
    queryKey: queryKeys.chapterMap(bookId ?? ''),
    queryFn: () => ipc.getChapterMap(bookId as string),
    enabled: bookId !== undefined,
  })
}

export function useRemoveBook() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => ipc.removeBook(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.books }),
  })
}

export function useOutputRoot() {
  return useQuery({ queryKey: ['output-root'], queryFn: ipc.outputRoot })
}

export function useSetOutputRoot() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (path: string | null) => ipc.setOutputRoot(path),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['output-root'] })
      void qc.invalidateQueries({ queryKey: ['setup'] })
    },
  })
}

export function useSetBookOutputRoot() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, path }: { id: string; path: string | null }) =>
      ipc.setBookOutputRoot(id, path),
    onSuccess: (_b, { id }) => {
      void qc.invalidateQueries({ queryKey: ['book', id] })
      void qc.invalidateQueries({ queryKey: queryKeys.books })
    },
  })
}

/** Chapter-map edits return the new map, which replaces the cached one. */
export function useEditChapters(bookId: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (edit: ChapterEditDto) => ipc.editChapterMap(bookId, edit),
    onSuccess: (map) => {
      qc.setQueryData(queryKeys.chapterMap(bookId), map)
      void qc.invalidateQueries({ queryKey: ['preview', bookId] })
    },
  })
}

export function useSelectChapters(bookId: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (op: SelectionOpDto) => ipc.applySelection(bookId, op),
    onSuccess: (map) => {
      qc.setQueryData(queryKeys.chapterMap(bookId), map)
      void qc.invalidateQueries({ queryKey: ['preview', bookId] })
    },
  })
}

export function useRedetect(bookId: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: () => ipc.redetectChapters(bookId),
    onSuccess: (map) => {
      qc.setQueryData(queryKeys.chapterMap(bookId), map)
      void qc.invalidateQueries({ queryKey: ['preview', bookId] })
    },
  })
}

export function useSectionPreview(bookId: string, sectionId: string | undefined) {
  return useQuery({
    // The chapter map is part of the key's scope: edits to boundaries must refetch.
    queryKey: ['preview', bookId, sectionId],
    queryFn: () => ipc.previewWithAnchors(bookId, sectionId as string),
    enabled: sectionId !== undefined,
  })
}

// ---- Speech setup and voices ----

export const setupKey = ['setup'] as const

export function useSetup() {
  return useQuery({ queryKey: setupKey, queryFn: ipc.speechSetup })
}

export function useInstalledVoices() {
  return useQuery({ queryKey: ['voices'], queryFn: ipc.installedVoices })
}

export function useCatalog(query: VoiceQueryDto) {
  return useQuery({
    queryKey: ['catalog', query],
    queryFn: () => ipc.searchCatalog(query),
    placeholderData: (prev) => prev,
  })
}

/** Run a long backend task and clear its progress when it ends. */
async function withTask<T>(name: string, run: () => Promise<T>): Promise<T> {
  useJobsUi.getState().setTask(name, null)
  try {
    return await run()
  } finally {
    useJobsUi.getState().clearTask(name)
  }
}

export function useSetupAction() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ task, run }: { task?: string; run: () => Promise<unknown> }) =>
      task ? withTask(task, run) : run(),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: setupKey })
      void qc.invalidateQueries({ queryKey: ['voices'] })
      void qc.invalidateQueries({ queryKey: ['catalog'] })
    },
  })
}

export function useSaveSpeech() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (s: SpeechSettingsDto) => ipc.setSpeechSettings(s),
    onSuccess: (setup) => qc.setQueryData(setupKey, setup),
  })
}

// ---- Jobs ----

export function useQueue() {
  return useQuery({ queryKey: ['queue'], queryFn: ipc.queue, refetchInterval: 5000 })
}

export function useJobItems(jobId: string | undefined) {
  return useQuery({
    queryKey: ['job-items', jobId],
    queryFn: () => ipc.jobItems(jobId as string),
    enabled: jobId !== undefined,
  })
}

export function useJobAction() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (run: () => Promise<unknown>) => run(),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: ['queue'] })
      void qc.invalidateQueries({ queryKey: ['job-items'] })
    },
  })
}

// ---- App updates ----

const DAY_MS = 24 * 60 * 60 * 1000

export function useUpdateInfo() {
  return useQuery({ queryKey: ['update-info'], queryFn: ipc.updateInfo, staleTime: Infinity })
}

/** Looks for a newer version at launch and once a day, unless the user turned that off. */
export function useUpdateCheck() {
  const { data } = useUpdateInfo()
  const auto = data?.auto_check ?? false
  return useQuery({
    queryKey: ['update-check'],
    queryFn: ipc.checkForUpdate,
    enabled: auto,
    refetchInterval: auto ? DAY_MS : false,
    refetchIntervalInBackground: true,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    staleTime: Infinity,
    gcTime: Infinity,
    // Being offline is normal: stay quiet and try again tomorrow or when asked.
    retry: false,
    retryOnMount: false,
  })
}

export function useSetAutoCheck() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (on: boolean) => ipc.setUpdateAutoCheck(on),
    onSettled: () => qc.invalidateQueries({ queryKey: ['update-info'] }),
  })
}
