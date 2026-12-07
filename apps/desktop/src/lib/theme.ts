import { create } from 'zustand'

export type ThemeChoice = 'system' | 'light' | 'dark'

const STORAGE_KEY = 'n2a.theme'

function systemPrefersDark(): boolean {
  return (
    typeof window !== 'undefined' &&
    window.matchMedia?.('(prefers-color-scheme: dark)').matches === true
  )
}

export function applyTheme(choice: ThemeChoice): void {
  const dark = choice === 'dark' || (choice === 'system' && systemPrefersDark())
  document.documentElement.classList.toggle('dark', dark)
}

function stored(): ThemeChoice {
  try {
    const v = localStorage.getItem(STORAGE_KEY)
    return v === 'light' || v === 'dark' || v === 'system' ? v : 'system'
  } catch {
    return 'system'
  }
}

interface ThemeState {
  choice: ThemeChoice
  setChoice: (c: ThemeChoice) => void
}

export const useTheme = create<ThemeState>((set) => ({
  choice: stored(),
  setChoice: (choice) => {
    try {
      localStorage.setItem(STORAGE_KEY, choice)
    } catch {
      /* storage may be unavailable; the choice still applies for this session */
    }
    applyTheme(choice)
    set({ choice })
  },
}))
