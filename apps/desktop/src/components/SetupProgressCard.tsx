import { Link } from 'react-router'
import { stepsFor } from '../features/setup/steps'
import { useSetup } from '../lib/queries'

/** "Setup 3 of 4" with a link to the checklist; gone once everything is ready. */
export function SetupProgressCard() {
  const { data } = useSetup()
  if (!data) return null
  const steps = stepsFor(data)
  const done = steps.filter((s) => s.done).length
  if (done === steps.length) return null
  return (
    <Link
      to="/setup"
      className="block rounded-card border border-border bg-background p-3 text-sm hover:bg-muted"
    >
      <div className="font-medium">
        Setup {done} of {steps.length}
      </div>
      <div className="text-xs text-muted-foreground">Finish getting ready to convert</div>
    </Link>
  )
}
