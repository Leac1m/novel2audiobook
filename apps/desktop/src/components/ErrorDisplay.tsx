import { Check, Copy } from 'lucide-react'
import { useState } from 'react'
import type { AppErrorDto } from '../bindings/AppErrorDto'
import { IpcError } from '../lib/ipc'

/** Turns anything thrown into an `AppErrorDto`. */
export function toAppError(e: unknown): AppErrorDto {
  if (e instanceof IpcError) return e.dto
  return {
    code: 'INTERNAL',
    message: 'Something went wrong.',
    detail: e instanceof Error ? (e.stack ?? e.message) : String(e),
    book_id: null,
    section_id: null,
    recoverable: true,
  }
}

/** One error presentation everywhere: plain message first, diagnostics behind “Details”. */
export function ErrorDisplay({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const dto = toAppError(error)
  const [copied, setCopied] = useState(false)
  const text = `${dto.code}\n${dto.message}${dto.detail ? `\n\n${dto.detail}` : ''}`
  return (
    <div role="alert" className="rounded-card border border-destructive/40 bg-card p-4">
      <p className="font-medium text-destructive">{dto.message}</p>
      {onRetry && dto.recoverable && (
        <button
          type="button"
          className="mt-2 text-sm text-primary underline underline-offset-2"
          onClick={onRetry}
        >
          Try again
        </button>
      )}
      <details className="mt-3 text-sm">
        <summary className="cursor-pointer text-muted-foreground">Details</summary>
        <pre className="mt-2 max-h-48 overflow-auto whitespace-pre-wrap rounded-control bg-muted p-3 font-mono text-xs">
          {text}
        </pre>
        <button
          type="button"
          className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground hover:text-foreground"
          onClick={() => {
            void navigator.clipboard?.writeText(text).then(() => setCopied(true))
          }}
        >
          {copied ? <Check className="size-3" /> : <Copy className="size-3" />}
          {copied ? 'Copied' : 'Copy'}
        </button>
      </details>
    </div>
  )
}
