import { create } from 'zustand'

/** The one global audio source (design.md §3): starting another replaces the current one. */
interface AudioState {
  src: string | null
  label: string
  play: (src: string, label: string) => void
  close: () => void
}

export const useAudio = create<AudioState>((set) => ({
  src: null,
  label: '',
  play: (src, label) => set({ src, label }),
  close: () => set({ src: null, label: '' }),
}))
