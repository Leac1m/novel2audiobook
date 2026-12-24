import { create } from 'zustand'
import { ipc } from './ipc'
import { useJobsUi } from './jobs-store'

/** Progress name of the package download, as in `n2a_app::update::DOWNLOAD_TASK`. */
export const UPDATE_TASK = 'app-update'

type Phase = 'idle' | 'downloading' | 'ready' | 'installing'

/** Where the update is, kept outside the pages so leaving Settings does not lose it. */
interface UpdateUi {
  phase: Phase
  /** The version that was downloaded. */
  version: string | null
  error: unknown
  download: (version: string) => Promise<void>
  install: (stopConversion: boolean) => Promise<void>
}

export const useUpdateUi = create<UpdateUi>((set) => ({
  phase: 'idle',
  version: null,
  error: null,
  download: async (version) => {
    set({ phase: 'downloading', version, error: null })
    useJobsUi.getState().setTask(UPDATE_TASK, null)
    try {
      await ipc.downloadUpdate()
      set({ phase: 'ready' })
    } catch (error) {
      const cancelled = (error as { code?: string }).code === 'CANCELLED'
      set({ phase: 'idle', version: null, error: cancelled ? null : error })
    } finally {
      useJobsUi.getState().clearTask(UPDATE_TASK)
    }
  },
  install: async (stopConversion) => {
    set({ phase: 'installing', error: null })
    try {
      // The app restarts when this succeeds, so the phase stays "installing".
      await ipc.installUpdate(stopConversion)
    } catch (error) {
      set({ phase: 'ready', error })
    }
  },
}))
