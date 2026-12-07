// TanStack Query hooks: server state lives here, UI-only state lives in Zustand.
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { ChapterEditDto } from '../bindings/ChapterEditDto'
import type { SelectionOpDto } from '../bindings/SelectionOpDto'
import { ipc } from './ipc'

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
    onSuccess: () => qc.invalidateQueries({ queryKey: ['output-root'] }),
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
