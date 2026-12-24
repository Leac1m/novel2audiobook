import { Link } from 'react-router'
import { useUpdateCheck } from '../lib/queries'
import { useUpdateUi } from '../lib/update-store'

/** "Version 0.2.0 is available" in the sidebar; nothing when the app is up to date. */
export function UpdateCard() {
  const { data } = useUpdateCheck()
  const phase = useUpdateUi((s) => s.phase)
  if (!data) return null
  const hint = {
    idle: 'See what changed and update',
    downloading: 'Downloading…',
    ready: 'Ready. Restart to update',
    installing: 'Installing…',
  }[phase]
  return (
    <Link
      to="/settings?section=About"
      className="block rounded-card border border-border bg-background p-3 text-sm hover:bg-muted"
    >
      <div className="font-medium">Version {data.version} is available</div>
      <div className="text-xs text-muted-foreground">{hint}</div>
    </Link>
  )
}
