import type { Status } from '../../components/StatusBadge'

export function jobBadge(status: string): { status: Status; label: string } {
  switch (status) {
    case 'queued':
      return { status: 'pending', label: 'Waiting' }
    case 'running':
      return { status: 'running', label: 'Converting' }
    case 'paused':
      return { status: 'paused', label: 'Paused' }
    case 'completed':
      return { status: 'completed', label: 'Completed' }
    case 'completed_with_failures':
      return { status: 'failed', label: 'Completed with errors' }
    case 'cancelled':
      return { status: 'excluded', label: 'Cancelled' }
    case 'blocked':
      return { status: 'failed', label: 'Blocked' }
    default:
      return { status: 'pending', label: status }
  }
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return 'Estimating…'
  if (seconds < 60) return 'Less than a minute left'
  const h = Math.floor(seconds / 3600)
  const m = Math.round((seconds % 3600) / 60)
  return h > 0 ? `About ${h} h ${m} min left` : `About ${m} min left`
}

export const isActive = (s: string) => ['queued', 'running', 'paused', 'blocked'].includes(s)
