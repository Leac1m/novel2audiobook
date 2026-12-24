# Design Direction

**Status:** Accepted direction (ADR-023). Implement it from task U1 onward.
**Date:** 7 December 2026
**Inputs:** [`PRD.md`](PRD.md) §7, [`architecture.md`](architecture.md) §11, Mobbin research (references in §12)

This document fixes the look, feel and interaction model of the desktop app.
Use it for any UI task. Where it conflicts with a shadcn/ui default, this
document wins. When a decision here proves wrong in use, update this file in
the same change as the code.

---

## 1. Concept: "The Bindery"

The app is a **quiet workshop for turning books into audiobooks**. It should
feel like a well-made library tool, not an AI toy and not a developer console.

* **Book-first:** covers, serif reading text and calm paper-like surfaces
  remind people they're working on a book.
* **Workshop-dense where the work happens:** the chapter table, queue and
  diagnostics are compact, precise and keyboard-friendly, like a good
  spreadsheet.
* **Calm during long jobs:** a 1,000-chapter conversion takes hours. Progress
  is always visible, and the copy keeps saying what is already safe.

Visual direction: warm neutral paper background, one ink-blue accent,
generous whitespace around content and tight density inside data views.
**Avoid** the neon gradients, glows, avatar-face voice cards and dark-only
"AI studio" look common in TTS products. That style suggests a cloud service,
which this app is not.

## 2. Design principles

1. **Show what will be spoken.** Any view that leads to synthesis can show
   the exact text, title and settings that Piper will receive (ADR-021).
   Never make the user guess.
2. **Detected vs edited is always visible.** Corrected values carry an
   "edited" marker and a one-click revert. Provenance (TOC entry, heading,
   source file) is one click away (PRD §7, EPUB-06).
3. **State is never conveyed by colour alone.** Every status is an icon, a
   label and a colour (completed, running, failed, pending, stale, excluded).
4. **Finished work is sacred, and the UI says so.** Destructive or overwriting
   actions (Regenerate, Re-detect, Remove book with outputs) always confirm
   and spell out what is kept and what is lost.
5. **Dense data, spacious reading.** Tables use compact rows and the reading
   view uses a book-like measure. Don't average the two.
6. **One primary action per view.** Each screen has one obvious next step
   (Import, Add to queue, Resume, Build M4B). Everything else is secondary
   or in a menu.
7. **Keyboard first, mouse friendly.** Every list and table can be operated
   without a mouse (§9).

## 3. App shell and navigation

```text
┌────────────────┬───────────────────────────────────────────────────────────┐
│ novel2audiobook│  Page header (breadcrumb · title · primary action)        │
│                ├───────────────────────────────────────────────────────────┤
│ ▤ Library      │                                             ┌───────────┐ │
│ ≡ Queue    (2) │                page content                 │ inspector │ │
│ ⚙ Settings     │                                             │ (optional)│ │
│                │                                             └───────────┘ │
│ ┌────────────┐ │                                                           │
│ │ Setup 3/4 ›│ │                                                           │
│ └────────────┘ │                                                           │
│ ┌────────────┐ │                                                           │
│ │ Converting │ │                                                           │
│ │ Ch 37/150 ⏸│ ├───────────────────────────────────────────────────────────┤
│ │ ━━━━░░ 25% │ │ ▶  Sample · lessac            0:07 ━━━━━○──────── 0:12  ✕ │
│ └────────────┘ │                                                           │
└────────────────┴───────────────────────────────────────────────────────────┘
```

* **Sidebar** (240 px, collapsible to a 56 px icon rail): Library, Queue (with
  a count badge of active jobs) and Settings. Its footer holds:
  * a **setup progress card** ("Setup 3 of 4") until first-run setup is done,
    which links to the checklist (§5.7);
  * the **conversion dock**: the current book's title, `Chapter 37/150`, a thin
    progress bar and a pause button. Clicking it opens the Queue. It is
    visible on every screen so long jobs are never out of sight.
* **Mini player bar** (bottom, 56 px): appears only when audio is loaded
  (voice sample, test generation, a chapter MP3, an M4B chapter). It has
  play/pause, a scrubber, the time, a label saying what is playing, and close.
  There is one global audio element, so starting another sample replaces the
  current one.
* **Page header:** breadcrumb (`Library / The Wandering Inn`), page title, and
  one primary button on the right.
* **Inspector:** a right-side panel (320–360 px, resizable) for details of the
  focused item. It collapses into a toggleable sheet below a 1,280 px window
  width.
* **Window:** the minimum is 1,024 × 680. Design for 1,280 × 800 and check at
  1,600 × 1,000.

## 4. Visual language

### 4.1 Colour tokens

These are CSS variables in OKLCH, mapped onto shadcn's token names.
**Contrast is verified by `src/styles/contrast.test.ts` (WCAG AA: 4.5:1 for text,
3:1 for UI). U1 darkened the light `--success` and `--warning` and lightened the dark
`--muted-foreground` so every text pair passes; change a token only together with that test.**

| Token | Light | Dark | Use |
|---|---|---|---|
| `--background` | `oklch(0.985 0.004 85)` warm paper | `oklch(0.18 0.006 60)` warm charcoal | app background |
| `--card` / `--popover` | `oklch(1 0 0)` | `oklch(0.22 0.006 60)` | raised surfaces |
| `--muted` | `oklch(0.96 0.006 85)` | `oklch(0.25 0.006 60)` | table header, hover, wells |
| `--border` | `oklch(0.90 0.008 85)` | `oklch(0.31 0.008 60)` | hairlines |
| `--foreground` | `oklch(0.22 0.01 60)` | `oklch(0.93 0.008 85)` | body text |
| `--muted-foreground` | `oklch(0.50 0.01 60)` | `oklch(0.70 0.01 85)` | secondary text |
| `--primary` (ink) | `oklch(0.45 0.13 262)` | `oklch(0.72 0.12 262)` | primary buttons, selection, focus ring, **running** state |
| `--success` | `oklch(0.45 0.13 150)` | `oklch(0.72 0.14 150)` | completed |
| `--warning` | `oklch(0.50 0.13 70)` | `oklch(0.80 0.14 75)` | stale, warnings, interrupted |
| `--destructive` | `oklch(0.55 0.19 27)` | `oklch(0.68 0.18 27)` | failed, destructive actions |
| `--selection` | `oklch(0.45 0.13 262 / 0.08)` | `oklch(0.72 0.12 262 / 0.14)` | selected table rows |

* Light and dark themes are equals. The default follows the OS (Tauri window
  theme), with a manual override in Settings.
* The accent is used sparingly: primary button, focus, selection, progress
  and the "running" state. Large accent-coloured areas are not allowed.
* Covers carry their own colour. Chrome around covers stays neutral.

### 4.2 Typography

All fonts are bundled locally through `@fontsource/*`, with no network
fonts, because this is an offline desktop app.

| Role | Font | Notes |
|---|---|---|
| UI | **Inter** (variable) | `font-feature-settings: "cv11", "ss01"`, tabular numbers (`tnum`) in tables, progress and timings |
| Book content | **Literata** (variable) | reading preview, book titles on detail pages, chapter titles in the preview |
| Paths, IDs, logs | **JetBrains Mono** | diagnostics, file paths, error details |

**Type scale** (px / line height): 12/16 caption · **13/20 table and dense
UI** · **14/20 default UI** · 16/24 emphasis · 20/28 section title · 24/32
page title · 32/40 book title (Literata). The reading view is Literata
18/30 with a 66-character measure and adjustable size (16–22) in the preview
toolbar.

### 4.3 Space, shape, depth

* 4 px grid. Common gaps are 4, 8, 12, 16, 24 and 32. Page padding is 24
  (32 at 1,600 px and above).
* Radius: 6 px for controls, 8 px for cards and popovers, 12 px for dialogs.
  Covers get 4 px radius plus a 1 px inner border so pale covers stay visible
  on the paper background.
* Depth: hairline borders first. Shadows only on overlays (popover, dialog,
  bulk action bar) and covers (a subtle `0 1px 2px` plus a soft 8 px blur).
* Density: **table rows are 36 px** (compact) and 44 px in comfortable mode
  (a Settings toggle). List rows elsewhere are 44–56 px.

### 4.4 Iconography and motion

* `lucide-react` (the shadcn default), 16 px in dense UI and 20 px in
  navigation, with a 1.75 stroke.
* **Status set** (icon + label, always together):

| State | Icon | Colour |
|---|---|---|
| Pending | `Circle` (outline) | muted |
| Running | `Loader2` spinning (static ring under reduced motion) | primary |
| Completed | `CheckCircle2` | success |
| Failed | `XCircle` | destructive |
| Stale | `RefreshCcwDot` | warning |
| Paused / Interrupted | `PauseCircle` | warning |
| Excluded | `MinusCircle` | muted, row text at 60% opacity |
| Edited (value marker) | `PencilLine` 12 px dot | primary |

* **Motion:** 120–180 ms ease-out for hover, press and panel transitions.
  Progress bars animate width smoothly. There are no decorative animations or
  page-transition flourishes. Respect `prefers-reduced-motion` (disable the
  spinners' rotation and the slide-ins).

## 5. Screens

### 5.1 Library (`/library`)

* **Grid of covers** (the default) with a grid/list toggle in the header. Card:
  2:3 cover, title (2 lines, then clamped), author, and a **status line**:
  `Not started` · `Reviewing` · `Converting 37/150` · `Done · 14 h 32 m` ·
  `3 failed`. Active books show a thin progress bar under the cover.
* **List view:** a table with Title, Author, Chapters, Selected, Status,
  Imported and Output.
* **Primary action:** `Import EPUB`. The whole page is a drop target, and
  dragging a file over it shows a full-page dashed outline with "Drop EPUB to
  import".
* **Empty state:** a centred illustration-free panel with a large book icon,
  "Your library is empty", one sentence ("Import an EPUB to review its
  chapters and turn it into an audiobook.") and the Import button.
* **Duplicate import:** a dialog with "This book is already in your library"
  showing both entries side by side, with the buttons "Open existing" (primary)
  and "Import as copy".

### 5.2 Book page (`/book/:id`)

**Header:** a 96 px cover, the title in Literata 32, author, then metadata
chips (language, publisher, EPUB 2/3, N sections). On the right is the primary
action, which depends on the book's state: `Review chapters` → `Add to queue`
→ `Pause` / `Resume` → `Build M4B` → `Open folder`.

Below the header is a **readiness strip**, a horizontal 4-step indicator that
doubles as tab navigation:

```text
 ✓ Chapters reviewed ── ✓ Voice chosen ── ◐ Converting 37/150 ── ○ Audiobook
```

**Tabs:** Overview · Chapters · Preview · Voice · Output. Overview shows a
summary (description, detection summary with warnings count, selection
summary, last activity) and is the landing tab only until the chapters have
been opened once. After that, Chapters is the default.

### 5.3 Chapters tab: the core screen

```text
┌ Toolbar ─────────────────────────────────────────────────────────────────────┐
│ [Search titles…] [Kind ▾] [Warnings ▾] [Status ▾]     Selected: Ch 351 → Ch 500 · 150 · 3 gaps ▾ │
├──┬─────┬──────┬─────────────────────────────┬───────────┬────────┬────┬───────┤
│☑ │  #  │ No.  │ Title                       │ Kind      │ Chars  │ ⚠  │ Audio │
├──┼─────┼──────┼─────────────────────────────┼───────────┼────────┼────┼───────┤
│☑ │ 012 │ 11 ✎ │ Chapter 11: The Long Road ✎ │ Chapter   │ 18,204 │    │ ✓     │
│☐ │ 013 │  —   │ Author's Note               │ AuthorNote│    902 │    │ —     │  (excluded, dimmed)
└──┴─────┴──────┴─────────────────────────────┴───────────┴────────┴────┴───────┘
            ┌──────────────────────────────────────────────────────────────┐
            │ 3 selected · Include · Exclude · Set kind ▾ · Renumber… · ✕ │   ← floating bulk bar
            └──────────────────────────────────────────────────────────────┘
```

* A **virtualised table** (TanStack Table + TanStack Virtual) with a sticky
  header and tabular numbers. Columns: checkbox, order, number, title, kind,
  characters, warnings, audio status. Column widths can be resized; the order
  is fixed.
* **The checkbox means "included in the conversion"**, which is how CH-01…06
  map to the UI. Row *highlight* (for bulk actions) is separate: click or
  Shift-click a row to highlight it, and use the checkbox column only to
  include or exclude. The bulk bar acts on highlighted rows.
* **Inline edit:** double-click or press Enter on number, title or kind. Title
  and number are text inputs; kind is a select. Esc cancels, Enter commits.
  Edited cells show the `PencilLine` marker; hovering it shows "Detected:
  *Chapter 11 – The Long Road*" with a Revert button.
* **Selection summary** (toolbar, right): a live string from the backend
  (`Chapter 351 → Chapter 500 · 150 sections · numbering gaps: 3`). Its
  popover has Select all, None, Invert, a **range picker** (From and To
  comboboxes of displayed chapter labels), and toggles by kind (include all
  Author's Notes, and so on).
* **Reordering:** a drag handle on hover, plus Alt+↑/↓. When the order differs
  from reading order, a persistent warning chip appears: "Custom order —
  differs from reading order · Reset".
* **Warnings:** a ⚠ count per row; the Warnings filter shows only rows with
  warnings. The toolbar shows a summary chip ("7 warnings") that opens a
  grouped list (duplicates, gaps, empty, mismatched titles).
* **Inspector** (focused row): effective vs detected values with revert links,
  evidence (TOC label and depth, heading text, source file and fragment shown
  in mono and labelled "source document, not used for numbering"), warnings
  with explanations, character count, audio status, and "Open in Preview".
* **Re-detect** lives in the header's overflow menu. Its confirmation dialog
  lists the edits that will be lost.

### 5.4 Preview tab: reading view and boundary editor

* **Left:** a compact chapter list (only the selected sections, with a toggle
  to show all), showing the current section and status icons.
* **Centre:** the reading view. Literata 18/30 at a 66-character measure,
  centred on a paper surface. It renders `PreparedText` exactly:
  * `Title` → Literata 24, semibold, with a small caption above it: "Spoken
    title".
  * `Paragraph` → text with a 1 em gap between paragraphs, no indent.
  * `SceneBreak` → a centred `⁂` with the label "pause" in caption style.
* **Paragraph gutter:** a faint 2 px bar to the left of each block that turns
  accent-coloured on hover. In **Boundary mode** (a toggle in the toolbar,
  shortcut `B`), hovering a gutter shows a `⊕ Start section here` affordance,
  and section starts show a full-width divider with the section title and a
  `Merge with previous` button. The reading view is the boundary editor, so
  there is no separate screen.
* **Toolbar:** text size, Boundary mode, character count, text warnings
  (empty, very short, very long), and **"Test this chapter"**, which runs a
  test generation and loads the result into the mini player.
* The view is read-only: no caret and no editable text (PRD TXT-06). Text can
  be selected for copying.

### 5.5 Voice tab and voice studio

There is one component in two places: the book's Voice tab (choose a voice
and settings for this book) and Settings → Voices (manage catalog and
installs).

```text
┌ Filters: [Search voices…] [Language ▾] [Quality ▾] [Installed only ◻] ─────┐
│ ▶  lessac      English (US)   medium  · 63 MB   ✓ Installed       [Use]    │
│ ▶  ryan        English (US)   high    · 114 MB  [Download]  Model card ↗   │
│ ▶  alba        English (GB)   medium  · 63 MB   [Download]  Model card ↗   │
└────────────────────────────────────────────────────────────────────────────┘
                                              ┌ Selected voice ───────────────┐
                                              │ lessac · English (US) · medium│
                                              │ Speed        ━━━━○━━ 1.00×     │
                                              │ Volume       ━━━○━━━ 0 dB      │
                                              │ Sentence gap ━━○━━━━ 0.2 s     │
                                              │ (Pitch isn't supported by      │
                                              │  Piper voices)                 │
                                              │ ┌ Test ─────────────────────┐ │
                                              │ │ Chapter 12 · first 1,000  │ │
                                              │ │ characters ▾ [Generate]   │ │
                                              │ └───────────────────────────┘ │
                                              └───────────────────────────────┘
```

* **Voice rows, not cards.** Each row has a play button (sample), a monogram
  tile (the first letter of the voice name on a neutral tint; no faces), the
  name, language with region, a quality badge, size, install state and actions.
  The row with a playing sample shows a small animated level meter.
* **Language filter:** defaults to the book's language (from the EPUB
  metadata), with recently used languages listed first.
* **Download:** an inline progress bar replaces the button, with cancel. The
  model card link is always visible before download (licences vary per voice,
  ADR-018).
* **Controls panel:** rendered only from `Capabilities`. Unsupported controls
  aren't shown as disabled sliders; at most there's one muted explanatory line
  (VOICE-04). A "Reset to defaults" link.
* **Test card:** source picker (the current chapter by default; first N
  characters or a paragraph range), a Generate button, and a result row with
  a waveform-style scrubber that plays in the mini player.
* **Piper mode** (Settings → Voices, top section): a segmented control,
  `Managed` / `Custom`. Managed shows install status, version and
  Install/Repair. Custom shows file pickers for the executable and voice
  directories, with live validation rows (✓ executable found · ✓ legacy CLI
  detected · ✓ 3 voices found).

### 5.6 Queue (`/queue`)

* **Current job hero card** (top): the book cover thumbnail and title; a large
  progress bar; `Chapter 37 of 150 · 24.7%` in tabular numbers; the current
  chapter title; `About 3 h 10 m left` (only once the ETA is reliable; "Estimating…"
  until then). A **stage line** for the current chapter (`Preparing text →
  Synthesising → Encoding → Verifying`) with the active stage highlighted.
  Buttons: `Pause` (secondary) and `Cancel` (ghost, confirmed).
* **Tabs:** All · Active · Failed · Completed, each with counts.
* **Queue list:** rows of order, cover, title, status (icon + label), progress
  (`37/150`), voice and actions (⋯ menu: Resume, Cancel, Open book, Move
  up/down (P1)). There's a `Stop after current book` toggle in the header (P1).
* **Failures:** a book with failed chapters shows a "Completed with errors"
  callout: "3 chapters failed. Your other 147 chapters are saved." There's a
  `Retry failed` primary button and an expandable list of chapter, reason (in
  plain words) and a details disclosure (mono stderr tail), plus per-row Retry.
* **Interrupted banner** (top of the Queue and Library after restart, warning
  tone): "Conversion of *The Wandering Inn* was interrupted at Chapter 37. All
  36 finished chapters are saved." with `Resume` and `Dismiss` buttons.
* **Queue paused by a runtime problem:** a destructive-tone banner that names
  the problem and the fix: "Piper couldn't be found at /opt/piper/piper. The
  queue is paused; no work was lost." with `Open Piper settings` and
  `Resume`.
* **Blocked book:** a row status of `Blocked` with the reason inline and a
  `Fix` action that deep-links to the relevant setting.

### 5.7 First-run setup checklist

This is the landing page while setup is incomplete. Afterwards it is reachable
from Settings and the sidebar card disappears.

```text
Get ready to make audiobooks                                   3 of 4 complete ━━━━━━━░░
 ✓ Output folder            ~/Audiobooks                                     [Change]
 ✓ Audio tools (FFmpeg)     System ffmpeg 8.0.1 detected                     [Details]
 ✓ Text-to-speech (Piper)   Managed · 2023.11.14-2                           [Manage]
 ○ Choose a voice           Download at least one voice to continue        [Browse voices]
```

* Each row has a status icon, a title, one line of current state, and one
  action. Rows can be expanded inline for options (for example "Use my own
  Piper installation").
* Rows complete as you go, with a brief check animation. When everything is
  done, the next step is "Import your first EPUB".

### 5.8 Output tab

* **Summary card:** M4B status (`Not built` · `Building… 62%` · `Built 14 h 32 m
  · 812 MB` · `Build failed`), with `Build M4B` / `Rebuild`, `Open folder` and
  `Play` (opens it in the system player).
* **Chapter files list:** file name (mono), duration, size, status (completed
  or stale), and Play in the mini player. Stale rows offer `Regenerate`;
  selecting several shows a bulk `Regenerate selected` button with a
  confirmation that names the files to be replaced.
* A failed build shows an error callout: "Building the M4B failed. Your MP3
  chapter files are untouched." with the reason and `Try again`.

### 5.9 Settings (`/settings`)

Sections in a left sub-nav: **General** (theme, density, output root, announce
titles default), **Voices** (§5.5), **Audio** (quality preset; Custom is P1),
**Diagnostics**, **About**.

* **Diagnostics:** status rows for Piper, FFmpeg, ffprobe, data folder and
  logs (✓/✕ + version + path in mono), plus `Open logs folder` and `Copy
  diagnostics` (toast: "Diagnostics copied, paths and versions only").

* **About:** the version, `Check for updates`, the automatic-check checkbox (which
  says what is sent), and, when there is a newer version, a card with its notes
  as plain text and one action at a time: `Download update` → progress with
  Cancel → `Restart and update`. During a conversion the last step asks first.
* **Update available elsewhere:** one small card in the sidebar footer that links
  here. Never a dialog, a toast or a badge that has to be dismissed.

## 6. Components (shadcn/ui mapping)

| Need | Component |
|---|---|
| Shell | `Sidebar` (collapsible), `Resizable` panels for the inspector, `Breadcrumb` |
| Data | `Table` + TanStack Table/Virtual, `Checkbox`, `Badge` (kinds, quality), `Tooltip`, `HoverCard` (detected value) |
| Bulk actions | a custom floating bar built on `Card` + `Button` + `DropdownMenu` |
| Filters | `Input`, `Popover` + `Command` (combobox), `ToggleGroup`, `Select` |
| Progress | `Progress`, a custom `StageLine`, `Skeleton` for loading |
| Feedback | `Sonner` toasts (low-stakes confirmations), `Alert` (banners, callouts), `AlertDialog` (destructive confirms) |
| Forms | `Slider` (speech controls), `Switch`, `RadioGroup`, `Label`, plus Tauri dialog for file and folder pickers |
| Navigation | `Tabs` (book page), a custom `ReadinessStrip`, `Command` palette (`Ctrl+K`: jump to book, chapter, setting) |

Build app-specific components in `src/components/` (`StatusBadge`,
`EditedMarker`, `CoverImage`, `MiniPlayer`, `ConversionDock`, `StageLine`,
`ReadinessStrip`, `SelectionSummary`, `VoiceRow`). Every status display goes
through `StatusBadge`, so icon, colour and label stay consistent.

## 7. Copy and voice

The tone is **plain, calm, specific**. It is written for a reader, not an
engineer.

* Say what happened, what is safe and what to do next, in that order:
  "Chapter 38 couldn't be converted (Piper stopped unexpectedly). The other
  chapters are fine. **Retry chapter**".
* Use numbers rather than adjectives: "3 chapters failed", not "Some chapters
  failed".
* Use the reader's words: chapter, voice, audiobook, folder. Avoid spine,
  manifest, NCX, ONNX, PCM and stderr in primary text; they're fine in
  details disclosures and diagnostics.
* Buttons are verbs: `Import EPUB`, `Add to queue`, `Retry failed`, `Build M4B`.
  Avoid "OK", "Submit" and "Yes" in dialogs; name the action
  (`Discard edits and re-detect`).
* Empty states have one sentence and one action, and no jokes.
* Every user-facing error comes from `AppErrorDto.message`. Its `detail` lives
  behind a `Details` disclosure in mono, with a `Copy` button.

## 8. Feedback patterns

| Situation | Pattern |
|---|---|
| Saved edit, installed voice, copied diagnostics | toast (auto-dismiss after 4 s) |
| A long operation the user started (download, test generation, M4B build) | inline progress in place of the triggering button; never a blocking modal |
| Conversion progress | conversion dock (global) and the Queue hero card |
| Recoverable problems on a page | inline `Alert` callout next to the affected content |
| Queue-level runtime problem, interrupted job | page-top banner on Library and Queue |
| Destructive or overwriting action | `AlertDialog` that lists what is kept and lost, with the named action button in the destructive style |
| Loading lists | skeleton rows (not spinners) after 150 ms |

## 9. Keyboard and accessibility

* **Global:** `Ctrl+O` import · `Ctrl+K` command palette · `Ctrl+1/2/3`
  Library/Queue/Settings · `Space` (when the mini player has focus)
  play/pause.
* **Chapters table:** `↑/↓` or `J/K` move focus · `Shift+↑/↓` extend highlight
  · `X` toggle included · `Enter` edit cell · `Esc` cancel ·
  `Alt+↑/↓` move row · `Ctrl+A` highlight all · `/` focus search · `I` toggle
  inspector.
* **Preview:** `B` Boundary mode · `[` / `]` previous/next section · `T` test
  this chapter.
* A visible focus ring on everything (2 px primary, 2 px offset). Roving
  tabindex in tables and lists. Status always has text. Hit targets are at
  least 32 px in dense UI and 40 px elsewhere. Screen-reader live regions
  announce job state changes (completed, failed, paused) but not every
  percentage tick.

## 10. Do and don't

| Do | Don't |
|---|---|
| Neutral chrome, colourful covers | Gradients, glows, glassmorphism |
| Monogram tiles for voices | Stock-photo or AI faces for voices |
| Status as icon + label + colour | Colour-only dots |
| Inline progress and banners | Blocking modals during long work |
| Show the spoken text exactly | Re-format or "beautify" text in the preview beyond `PreparedText` |
| Disable with an explanation, or hide unsupported controls | Show sliders that do nothing |
| Confirm with specifics ("Replaces 4 MP3 files") | Generic "Are you sure?" |

## 11. Implementation notes

* Tokens live in `apps/desktop/src/styles/tokens.css` as CSS variables, wired
  into Tailwind v4's `@theme`. shadcn components consume them unchanged.
* Covers are served through the asset protocol. Use `CoverImage` with a
  neutral placeholder (book icon on `--muted`) for books without covers.
* The mini player is a single `<audio>` element in a Zustand store
  (`src` and label); components call `play(src, label)`.
* The chapters table must stay at 60 fps with 3,000 rows. Measure in U3 with
  the generated large fixture.
* **Screenshots:** each UI task attaches light and dark screenshots of the
  changed screens to its notes or PR, so drift from this document is visible
  in review.

## 12. Research references (Mobbin)

The patterns below informed this direction. They are references for structure,
not designs to copy.

* **Library grid and view toggle:**
  [Apple Music albums grid](https://mobbin.com/screens/5d3db7ca-e68a-4678-9eb5-b0da5c7d7568?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (quiet cover grid),
  [Literal shelf](https://mobbin.com/screens/44de31f1-da87-4ec0-b54d-8384c510e5ec?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (book covers on paper with titles and authors),
  [SoundCloud library](https://mobbin.com/screens/cf774a52-aa05-40c2-9ccb-69e300d5230f?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) and
  [NotebookLM](https://mobbin.com/screens/78bb5866-1d24-46ff-be30-a35cbdce7a8d?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (grid/list toggle).
* **Book header and persistent player:**
  [Spotify audiobook detail](https://mobbin.com/screens/2841bd13-3b86-451b-a3d3-1e922f80340f?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (cover, title, one primary action, chapter rows) and the
  [Spotify audiobooks page](https://mobbin.com/screens/fd3a6dc1-98fb-422a-8d9f-2a0c07635516?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (bottom player bar).
* **Dense table, bulk selection, inspector:**
  [ClickUp floating bulk bar](https://mobbin.com/screens/e9639493-e0a6-46c9-93d1-d3189cbdc3c7?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Aboard selection actions](https://mobbin.com/screens/fec738b5-e2ca-4201-8bba-af471c7fabeb?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Twenty side panel for selected records](https://mobbin.com/screens/c961d1ac-e9bd-4f83-bede-c863f49d3f8e?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Pipedrive bulk-edit panel](https://mobbin.com/screens/1c70f25d-7816-4204-a257-c5c4309dcb0c?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Notion table selection](https://mobbin.com/screens/f49ef73e-f5ea-4da3-b785-f9c768aaca1b?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Deel filter chips](https://mobbin.com/screens/3bc65840-9e16-4227-82fa-6068da77bf1b?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp).
* **Reading view and chapter list:**
  [ElevenLabs chapters editor](https://mobbin.com/screens/00e04563-419d-4061-9645-bd238d9f3e39?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (chapter list on the left, a paragraph gutter, playback bar) and the
  [Amazon Kindle sample reader](https://mobbin.com/screens/374186a9-1431-4480-8386-7c40754f5959?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (serif measure and spacing).
* **Voice selection:**
  [Krea voice rows](https://mobbin.com/screens/c5951fe9-7f13-46ab-a83b-8b95d79ce08e?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (play button, tags, preview),
  [Hume voice picker](https://mobbin.com/screens/be8226cb-1a77-4d30-98ca-102ab71af488?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (rows with language and accent),
  [Descript voice samples](https://mobbin.com/screens/7ec87f71-905e-42b3-bf48-64b791c7f520?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (waveform scrubbers),
  [Vapi voice library](https://mobbin.com/screens/e6b35dd6-dcef-4aa8-bb46-5afc091e5ed8?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) and
  [Magnific voices](https://mobbin.com/screens/20305bc8-303f-46b1-83a6-9977373bec3c?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (filter dropdowns above the list).
  Counter-examples for the "don't" column: [Higgsfield](https://mobbin.com/screens/ec231074-6fb8-4a95-932f-74b1e5fc34a6?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) and [PlayAI](https://mobbin.com/screens/a47ec495-248e-46ae-af1e-beb7eb92ae96?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (neon "AI studio" styling).
* **Queue, progress, failures:**
  [Klaviyo "completed with errors"](https://mobbin.com/screens/0bcc5375-69fe-4eda-91f6-8b28ca3a5e8b?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [AirOps stage checklist with progress](https://mobbin.com/screens/eb7dfcde-15f6-4a4d-a133-0d10ab331a9f?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Relevance AI queue tabs](https://mobbin.com/screens/d9aa6f58-01f6-41b3-915a-1f26168a9074?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [Gumloop task list with status filters](https://mobbin.com/screens/f65590b4-be93-42d7-9de6-960f6e5ddcc6?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp),
  [OpenAI batch detail with timeline](https://mobbin.com/screens/012bdbf4-f102-496c-95bd-81f4e4fec126?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp).
* **Setup checklist:**
  [Klaviyo readiness checklist](https://mobbin.com/screens/f767c0be-0aef-48e6-80fd-4167300f15fc?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (status, description, one action per row, progress count),
  [HoneyBook step list](https://mobbin.com/screens/92570251-40d6-464c-9433-ad24a60f68fe?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (sidebar setup-progress card),
  [Searchable setup steps](https://mobbin.com/screens/f8a617d6-f0e4-4e2e-8dfc-d1169da5bf14?utm_source=claude-code&utm_medium=ai-assistant&utm_source_platform=mcp) (detected state plus recommended action).
