import { HashRouter, Navigate, Route, Routes } from 'react-router'
import { Toaster } from 'sonner'
import { BookPage, TabPlaceholder, BOOK_TABS } from './features/book/BookPage'
import { PreviewTab } from './features/preview/PreviewTab'
import { SetupPage } from './features/setup/SetupPage'
import { isReady } from './features/setup/steps'
import { useSetup } from './lib/queries'
import { OutputTab } from './features/output/OutputTab'
import { VoiceTab } from './features/voice/VoiceTab'
import { ChaptersTab } from './features/chapters/ChaptersTab'
import { LibraryPage } from './features/library/LibraryPage'
import { QueuePage } from './features/queue/QueuePage'
import { SettingsPage } from './features/settings/SettingsPage'
import { AppShell } from './layout/AppShell'

const TAB_ELEMENTS: Partial<Record<(typeof BOOK_TABS)[number], React.ReactElement>> = {
  chapters: <ChaptersTab />,
  preview: <PreviewTab />,
  voice: <VoiceTab />,
  output: <OutputTab />,
}

/** First run lands on the setup checklist; afterwards (or if the check fails) on the library. */
function Landing() {
  const { data, isPending } = useSetup()
  if (isPending) return null
  return <Navigate to={data && !isReady(data) ? '/setup' : '/library'} replace />
}

export function AppRoutes() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<Landing />} />
        <Route path="setup" element={<SetupPage />} />
        <Route path="library" element={<LibraryPage />} />
        <Route path="queue" element={<QueuePage />} />
        <Route path="settings" element={<SettingsPage />} />
        <Route path="book/:id" element={<BookPage />}>
          <Route index element={<Navigate to="overview" replace />} />
          {BOOK_TABS.map((t) => (
            <Route key={t} path={t} element={TAB_ELEMENTS[t] ?? <TabPlaceholder name={t} />} />
          ))}
        </Route>
        <Route path="*" element={<Navigate to="/library" replace />} />
      </Route>
    </Routes>
  )
}

export default function App() {
  return (
    <HashRouter>
      <AppRoutes />
      <Toaster position="bottom-right" />
    </HashRouter>
  )
}
