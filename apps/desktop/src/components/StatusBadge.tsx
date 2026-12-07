import {
  CheckCircle2,
  Circle,
  Loader2,
  MinusCircle,
  PauseCircle,
  RefreshCcwDot,
  XCircle,
  type LucideIcon,
} from 'lucide-react'
import { cn } from '../lib/utils'

export type Status =
  'pending' | 'running' | 'completed' | 'failed' | 'stale' | 'paused' | 'excluded'

const CONFIG: Record<Status, { icon: LucideIcon; label: string; className: string }> = {
  pending: { icon: Circle, label: 'Pending', className: 'text-muted-foreground' },
  running: { icon: Loader2, label: 'Running', className: 'text-primary' },
  completed: { icon: CheckCircle2, label: 'Completed', className: 'text-success' },
  failed: { icon: XCircle, label: 'Failed', className: 'text-destructive' },
  stale: { icon: RefreshCcwDot, label: 'Out of date', className: 'text-warning' },
  paused: { icon: PauseCircle, label: 'Paused', className: 'text-warning' },
  excluded: { icon: MinusCircle, label: 'Excluded', className: 'text-muted-foreground' },
}

/** Every status is an icon, a label and a colour; never colour alone (design.md §2.3). */
export function StatusBadge({
  status,
  label,
  className,
}: {
  status: Status
  label?: string
  className?: string
}) {
  const { icon: Icon, label: defaultLabel, className: tone } = CONFIG[status]
  return (
    <span
      className={cn('inline-flex items-center gap-1.5 text-[13px] leading-5', tone, className)}
      data-status={status}
    >
      <Icon
        className={cn('size-4', status === 'running' && 'spin')}
        strokeWidth={1.75}
        aria-hidden="true"
      />
      <span>{label ?? defaultLabel}</span>
    </span>
  )
}
