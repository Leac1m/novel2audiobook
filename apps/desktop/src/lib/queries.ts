// TanStack Query hooks: server state lives here, UI-only state lives in Zustand.
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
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
    mutationFn: (path: string) => ipc.importEpub(path),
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
