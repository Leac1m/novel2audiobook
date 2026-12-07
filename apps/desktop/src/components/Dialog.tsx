import { Dialog as D } from 'radix-ui'
import type { ReactNode } from 'react'

/** A modal with a title, a description and action buttons (design.md §6; 12 px radius). */
export function Modal({
  open,
  onOpenChange,
  title,
  description,
  children,
  actions,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description?: string
  children?: ReactNode
  actions: ReactNode
}) {
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal>
        <D.Overlay className="fixed inset-0 bg-foreground/30" />
        <D.Content className="fixed left-1/2 top-1/2 w-[min(32rem,90vw)] -translate-x-1/2 -translate-y-1/2 rounded-dialog border border-border bg-popover p-6 shadow-lg">
          <D.Title className="text-xl font-semibold">{title}</D.Title>
          {description ? (
            <D.Description className="mt-2 text-muted-foreground">{description}</D.Description>
          ) : (
            <D.Description className="sr-only">{title}</D.Description>
          )}
          {children && <div className="mt-4">{children}</div>}
          <div className="mt-6 flex justify-end gap-2">{actions}</div>
        </D.Content>
      </D.Portal>
    </D.Root>
  )
}
