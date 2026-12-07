import { create } from 'zustand'

export interface LiveProgress {
  jobId: string
  bookId: string
  itemIndex: number
  total: number
  currentTitle: string
  percent: number
  etaSeconds: number | null
}

/** Live values pushed by backend events (UI-only state; the lists themselves are server state). */
interface JobsUi {
  progress: Record<string, LiveProgress>
  /** Download progress by task name; null means the size is unknown. */
  tasks: Record<string, number | null>
  /** The whole queue is stopped; this is the plain-language reason. */
  queuePaused: string | null
  setProgress: (p: LiveProgress) => void
  setTask: (name: string, percent: number | null) => void
  clearTask: (name: string) => void
  setQueuePaused: (reason: string | null) => void
}

export const useJobsUi = create<JobsUi>((set) => ({
  progress: {},
  tasks: {},
  queuePaused: null,
  setProgress: (p) => set((s) => ({ progress: { ...s.progress, [p.jobId]: p } })),
  setTask: (name, percent) => set((s) => ({ tasks: { ...s.tasks, [name]: percent } })),
  clearTask: (name) =>
    set((s) => {
      const { [name]: _gone, ...rest } = s.tasks
      void _gone
      return { tasks: rest }
    }),
  setQueuePaused: (queuePaused) => set({ queuePaused }),
}))
