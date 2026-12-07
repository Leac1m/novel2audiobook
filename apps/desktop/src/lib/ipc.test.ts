import { beforeEach, describe, expect, it, vi } from 'vitest'

// A plain function (not a vi.fn spy) so rejected values are not tracked as unhandled.
let impl: (command: string, args?: unknown) => Promise<unknown> = () => Promise.resolve(undefined)
const calls: [string, unknown][] = []
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: unknown) => {
    calls.push([command, args])
    return impl(command, args)
  },
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

import { IpcError, ipc } from './ipc'

describe('ipc', () => {
  beforeEach(() => {
    calls.length = 0
    impl = () => Promise.resolve(undefined)
  })

  it('passes typed arguments to the matching command', async () => {
    impl = () => Promise.resolve([])
    await expect(ipc.listBooks()).resolves.toEqual([])
    expect(calls.at(-1)).toEqual(['list_books', undefined])
    await ipc.importEpub('/tmp/a.epub')
    expect(calls.at(-1)).toEqual(['import_epub', { path: '/tmp/a.epub', allowDuplicate: false }])
  })

  it('turns a backend error into an IpcError with its code and message', async () => {
    impl = () =>
      Promise.reject({
        code: 'EPUB_INVALID_ARCHIVE',
        message: 'This file is not a valid EPUB.',
        detail: 'x',
        book_id: null,
        section_id: null,
        recoverable: false,
      })
    const err = await ipc.importEpub('/x').catch((e: unknown) => e)
    expect(err).toBeInstanceOf(IpcError)
    expect((err as IpcError).code).toBe('EPUB_INVALID_ARCHIVE')
    expect((err as IpcError).message).toBe('This file is not a valid EPUB.')
  })

  it('wraps unexpected failures without leaking raw text into the message', async () => {
    impl = () => Promise.reject('boom')
    const err = (await ipc.listBooks().catch((e: unknown) => e)) as IpcError
    expect(err.code).toBe('INTERNAL')
    expect(err.message).toBe('Something went wrong.')
    expect(err.dto.detail).toBe('boom')
  })
})
