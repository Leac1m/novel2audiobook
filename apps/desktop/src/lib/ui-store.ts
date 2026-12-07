import { create } from 'zustand'

/** UI-only preferences (server state lives in TanStack Query). */
interface UiState {
  /** Reading view text size in px. */
  readingSize: number
  setReadingSize: (n: number) => void
}

export const useUi = create<UiState>((set) => ({
  readingSize: 18,
  setReadingSize: (n) => set({ readingSize: Math.min(28, Math.max(14, n)) }),
}))
