import type { ReactNode } from 'react'
import { Link } from 'react-router'

export interface Crumb {
  label: string
  to?: string
}

/** Breadcrumb, title and one primary action (design.md §3). */
export function PageHeader({
  crumbs = [],
  title,
  action,
}: {
  crumbs?: Crumb[]
  title: string
  action?: ReactNode
}) {
  return (
    <header className="flex items-end justify-between gap-4 px-6 pb-4 pt-6">
      <div className="min-w-0">
        {crumbs.length > 0 && (
          <nav aria-label="Breadcrumb" className="mb-1 text-xs text-muted-foreground">
            {crumbs.map((c, i) => (
              <span key={c.label}>
                {i > 0 && <span aria-hidden="true"> / </span>}
                {c.to ? (
                  <Link to={c.to} className="hover:text-foreground hover:underline">
                    {c.label}
                  </Link>
                ) : (
                  c.label
                )}
              </span>
            ))}
          </nav>
        )}
        <h1 className="truncate text-2xl font-semibold leading-8">{title}</h1>
      </div>
      {action}
    </header>
  )
}
