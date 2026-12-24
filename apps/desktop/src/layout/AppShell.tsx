import { BookMarked, ListMusic, PanelLeftClose, PanelLeftOpen, Settings } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { NavLink, Outlet, useNavigate } from 'react-router'
import { ConversionDock } from '../components/ConversionDock'
import { ErrorBoundary } from '../components/ErrorBoundary'
import { MiniPlayer } from '../components/MiniPlayer'
import { SetupProgressCard } from '../components/SetupProgressCard'
import { UpdateCard } from '../components/UpdateCard'
import { Modal } from '../components/Dialog'
import { Button } from '../components/ui/button'
import { useBackendSync } from '../lib/backend-sync'
import { ipc } from '../lib/ipc'
import { cn } from '../lib/utils'

const NAV = [
  { to: '/library', label: 'Library', icon: BookMarked, key: '1' },
  { to: '/queue', label: 'Queue', icon: ListMusic, key: '2' },
  { to: '/settings', label: 'Settings', icon: Settings, key: '3' },
] as const

/** Sidebar, page area and the bottom player (design.md §3). */
export function AppShell() {
  const [collapsed, setCollapsed] = useState(false)
  const navigate = useNavigate()
  const [confirmQuit, setConfirmQuit] = useState(false)
  const askQuit = useCallback(() => setConfirmQuit(true), [])
  useBackendSync(askQuit)

  // Ctrl/Cmd+1..3 switch between the main areas.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return
      const item = NAV.find((n) => n.key === e.key)
      if (item) {
        e.preventDefault()
        void navigate(item.to)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [navigate])

  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <div className="flex min-h-0 flex-1">
        <aside
          className={cn(
            'flex shrink-0 flex-col border-r border-border bg-card transition-[width] duration-150 ease-out',
            collapsed ? 'w-14' : 'w-60',
          )}
          aria-label="Main"
        >
          <div className="flex h-14 items-center justify-between px-4">
            {!collapsed && (
              <span className="font-serif text-[15px] font-semibold">novel2audiobook</span>
            )}
            <button
              type="button"
              className="inline-flex size-8 items-center justify-center rounded-control text-muted-foreground hover:bg-muted"
              aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
              onClick={() => setCollapsed((c) => !c)}
            >
              {collapsed ? (
                <PanelLeftOpen className="size-5" />
              ) : (
                <PanelLeftClose className="size-5" />
              )}
            </button>
          </div>
          <nav className="flex flex-col gap-1 px-2">
            {NAV.map(({ to, label, icon: Icon }) => (
              <NavLink
                key={to}
                to={to}
                title={collapsed ? label : undefined}
                className={({ isActive }) =>
                  cn(
                    'flex h-10 items-center gap-3 rounded-control px-3 text-sm',
                    isActive
                      ? 'bg-selection font-medium text-primary'
                      : 'text-foreground hover:bg-muted',
                  )
                }
              >
                <Icon className="size-5 shrink-0" strokeWidth={1.75} aria-hidden="true" />
                {!collapsed && <span>{label}</span>}
              </NavLink>
            ))}
          </nav>
          <div className="mt-auto flex flex-col gap-2 p-2">
            <SetupProgressCard />
            <UpdateCard />
            <ConversionDock />
          </div>
        </aside>
        <main className="min-w-0 flex-1 overflow-auto">
          <ErrorBoundary>
            <Outlet />
          </ErrorBoundary>
        </main>
      </div>
      <MiniPlayer />
      <Modal
        open={confirmQuit}
        onOpenChange={setConfirmQuit}
        title="Quit while converting?"
        description="The chapter being made now will be stopped and made again later. Finished chapters are saved, and you can resume from the queue."
        actions={
          <>
            <Button variant="outline" onClick={() => setConfirmQuit(false)}>
              Keep converting
            </Button>
            <Button variant="destructive" onClick={() => void ipc.quitApp()}>
              Quit
            </Button>
          </>
        }
      />
    </div>
  )
}
