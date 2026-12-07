import { open } from '@tauri-apps/plugin-dialog'

/** Ask for an EPUB file. Returns null when the user cancels. */
export async function pickEpub(): Promise<string | null> {
  const picked = await open({
    multiple: false,
    filters: [{ name: 'EPUB books', extensions: ['epub'] }],
  })
  return typeof picked === 'string' ? picked : null
}

/** Ask for a folder. Returns null when the user cancels. */
export async function pickFolder(title: string): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false, title })
  return typeof picked === 'string' ? picked : null
}

/** Ask for any file (for example a program). Returns null when the user cancels. */
export async function pickFile(title: string): Promise<string | null> {
  const picked = await open({ multiple: false, directory: false, title })
  return typeof picked === 'string' ? picked : null
}
