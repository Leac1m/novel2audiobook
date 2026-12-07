import { HashRouter, Navigate, Route, Routes } from 'react-router'
import { Toaster } from 'sonner'
import { BookPage, TabPlaceholder, BOOK_TABS } from './features/book/BookPage'
import { PreviewTab } from './features/preview/PreviewTab'
import { ChaptersTab } from './features/chapters/ChaptersTab'
import { LibraryPage } from './features/library/LibraryPage'
import { QueuePage } from './features/queue/QueuePage'
import { SettingsPage } from './features/settings/SettingsPage'
import { AppShell } from './layout/AppShell'

export function AppRoutes() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<Navigate to="/library" replace />} />
        <Route path="library" element={<LibraryPage />} />
        <Route path="queue" element={<QueuePage />} />
        <Route path="settings" element={<SettingsPage />} />
        <Route path="book/:id" element={<BookPage />}>
          <Route index element={<Navigate to="overview" replace />} />
          {BOOK_TABS.map((t) => (
            <Route
              key={t}
              path={t}
              element={
                t === 'chapters' ? (
                  <ChaptersTab />
                ) : t === 'preview' ? (
                  <PreviewTab />
                ) : (
                  <TabPlaceholder name={t} />
                )
              }
            />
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
