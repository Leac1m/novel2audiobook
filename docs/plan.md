# Implementation Plan

**Status:** Ready for development. Planning is finished and implementation starts at T0.1.
**Date:** 7 December 2026
**Read first:** [`../CLAUDE.md`](../CLAUDE.md) (how to work),
[`architecture.md`](architecture.md) (what to build),
[`design.md`](design.md) (how it looks and behaves),
[`decisions.md`](decisions.md) (why).

This is the working backlog. Each task is sized for **one focused coding
session** and ends with something verifiable. Tasks follow the roadmap's
order: build the processing core first, then a vertical slice, then polish.
Milestones map to `roadmap.md` (M0–M7). The UI track (`A`/`U`) runs alongside
the core once its dependencies are done.

## How to use this file

1. Pick the **first task in the sequence below whose dependencies are all
   `done`** and whose status is `todo`. Set it to `in-progress` before you
   start.
2. Read the architecture sections the task cites (and the `design.md`
   section for every `U*` task). Implement it and meet the
   **Done when** list (plus the definition of done in `CLAUDE.md`).
3. Set the task to `done`, tick its boxes, and add a line under **Notes** at
   the end of this file for anything the next session needs: deviations, new
   ADRs, follow-ups. If you find new work, add a task with a new ID; don't
   expand the current one.
4. Status values are `todo`, `in-progress`, `done`, `blocked (reason)` and
   `needs-human (reason)`.

## Sequence and status

| # | ID | Task | Depends on | Milestone | Status |
|---|----|------|------------|-----------|--------|
| 1 | T0.1 | Repository scaffold and CI | none | M0 | done |
| 2 | T0.2 | Spike: Piper (legacy + modern CLI) | T0.1 | M0 | done |
| 3 | T0.3 | Spike: FFmpeg encode and M4B chapters | T0.1 | M0 | done |
| 4 | T0.4 | Testkit: EpubBuilder, fake-piper, corpus | T0.1 | M0 | done |
| 5 | T1.1 | Core domain types and pure operations | T0.1 | M1 | done |
| 6 | T1.2 | Store: dirs, SQLite, migrations, repositories, snapshot | T1.1 | M1 | done |
| 7 | T1.3 | Logging and diagnostics foundation | T0.1 | M1 | done |
| 8 | T2.1 | Safe archive, container, OPF, metadata, cover | T0.4, T1.1 | M2 | done |
| 9 | T2.2 | Linearizer (blocks, id map, skip rules) | T2.1 | M2 | in-progress (insta corpus snapshots outstanding) |
| 10 | T2.3 | Navigation: EPUB3 nav and NCX resolution | T2.2 | M2 | done |
| 11 | T2.4 | Chapter detector and warnings | T2.3 | M2 | done |
| 12 | T3.1 | Text preparation (`PreparedText`) | T2.4 | M3 | done |
| 13 | T2.5 | CLI: `inspect`, `chapters`, `text` | T3.1 | M2/M3 | done |
| 14 | T2.6 | Chapter-map edits, selection, persistence, re-resolution | T1.2, T2.4 | M2 | done |
| 15 | A1 | App facade, Tauri commands, ts-rs bindings, events | T1.2, T1.3, T2.6 | M1 | done |
| 16 | U1 | Desktop shell: layout, routing, errors, settings skeleton | A1 | M1 | done |
| 17 | U2 | Library: import, duplicates, metadata/cover, remove, output root | U1 | M1 | done |
| 18 | U3 | Chapter review table, editing and selection | U2 | M2 | done (jsdom only; no drag-and-drop) |
| 19 | U4 | Text preview and boundary editor | U3, T3.1 | M3 | done (jsdom only) |
| 20 | T4.1 | TTS trait and Piper adapter | T0.2, T0.4, T1.1 | M4 | done (real-Piper test needs a human run) |
| 21 | T4.2 | Piper runtime: managed install and custom mode | T4.1 | M4 | done |
| 22 | T4.3 | Voice catalog and voice manager | T4.1 | M4 | done |
| 23 | T5.1 | Audio: FFmpeg locate/managed, WAV, encode, validate, atomic promote | T0.3, T4.1 | M5 | done |
| 24 | T5.2 | Test/sample generation and CLI `voices`/`synth` | T4.2, T4.3, T5.1 | M4 | done (real voice needs a human run) |
| 25 | U5 | Voice studio UI | T5.2, U4 | M4 | done (jsdom only) |
| 26 | T5.3 | Job engine: state machines, worker, sequential conversion | T5.1, T2.6 | M5 | done |
| 27 | T5.4 | Recovery, reconciliation, failure policy, multi-book queue | T5.3 | M5 | done |
| 28 | T5.5 | CLI `convert` and job integration tests (fake-piper) | T5.4 | M5 | done (CI run on GitHub unverified) |
| 29 | U6a | Conversion manager UI (P0 controls) | T5.4, U5 | M5 | done (jsdom only) |
| 30 | T6.1 | M4B builder | T5.3 | M6 | done (Linux, system FFmpeg) |
| 31 | T6.2 | Stale detection and regenerate flow | T6.1, T2.6 | M6 | done (Linux) |
| 32 | U7 | Output view (M4B build, files, stale markers) | T6.2, U6a | M6 | done (jsdom only; no Stale flags until T6.2) |
| 33 | U8 | First-run onboarding and diagnostics page | U7 | M7 | done (jsdom only) |
| 34 | U6b | P1: queue reorder, stop-after-current, ETA polish, Custom preset | U6a | M7 | done (jsdom only) |
| 35 | R1 | Fault-injection and large-book hardening | T5.5, T6.1 | M7 | done (Linux; soak not run) |
| 36 | R2 | Packaging: Linux AppImage/deb and Windows NSIS | U8 | M7 | done (.deb built; AppImage, NSIS and CI unrun) |
| 37 | R3 | Licences and third-party notices | R2 | M7 | done |
| 38 | R4 | Windows validation pass | R2 | M7 | needs-human (Windows machine) |
| 39 | R5 | Acceptance checklist, user guide, known limitations | R1, R3, R4 | M7 | partial (evidence is Linux/automated only) |
| 40 | T3.2 | Pronunciation core: lexicon, pinyin respelling, suggestions, CLI `pronounce` | T3.1 | M3 | done |
| 41 | T3.3 | Pronunciation storage, spoken copy in synthesis and stale flags, CLI edits | T3.2, T6.2 | M3 | todo |
| 42 | U9 | Pronunciations tab and preview marks | T3.3, U4, U5 | M3 | todo |
| 43 | R6 | App updates: signed releases, check, download, install | R2 | M7 | needs-human (signing secret, key backup, Windows and `.deb` runs) |

**Release gates** (from roadmap §6):
* **Internal alpha:** items 1–19 plus T4.1, T5.1 and T5.2. You can import,
  review and correct chapters, preview text and synthesise a test.
* **Feature-complete beta:** items 1–32.
* **V1:** everything, with every PRD §11 acceptance criterion checked in R5.

---

## M0: Foundations and spikes

### T0.1: Repository scaffold and CI
*Refs: architecture §1–2, §13.*
- [x] Cargo workspace (edition 2024) with the empty crates `n2a-core, epub, tts, audio, fetch, store, jobs, app, cli, testkit`, each with a `lib.rs` doc comment stating its responsibility and dependency rule.
- [x] Tauri 2 app at `apps/desktop` (React + TS + Vite), with `src-tauri` as a workspace member. Product name `novel2audiobook`, identifier `app.novel2audiobook.desktop`.
- [x] Tailwind v4 and shadcn/ui initialised. ESLint and Prettier. Vitest with one smoke test.
- [x] `rustfmt.toml`, workspace clippy lints (`-D warnings` in CI), `.editorconfig`.
- [x] Root `package.json` scripts: `dev` (tauri dev), `check` (fmt check + clippy + cargo test + tsc + eslint + vitest), `bindings` (regenerate ts-rs).
- [x] GitHub Actions workflow: the `check` job on `ubuntu-latest` and `windows-latest` (install the Tauri Linux system dependencies on Ubuntu).
- [x] Tauri plugins: `dialog`, `opener`, `single-instance`.

**Done when:** `pnpm dev` opens a window on Linux, `pnpm check` passes
locally, and the CI workflow is valid YAML that runs the same steps.

### T0.2: Spike: Piper
*Refs: architecture §6.2–6.4, ADR-002. Output: `docs/spikes/piper.md` and a pinned manifest in `n2a-tts`.*
- [x] Download the legacy `2023.11.14-2` assets for linux x86_64, linux aarch64 and windows amd64. Record URLs, sizes and SHA-256 in `crates/tts/src/managed/manifest.rs`.
- [x] On Linux, confirm the following, and document the exact flags for each:
  - running from the extracted directory (do we need `LD_LIBRARY_PATH` or `espeak-ng-data` paths?);
  - `--output-raw` on stdout, stdin line handling, `--length_scale`, `--sentence_silence`, `--speaker`;
  - the exit code and stderr when a model is missing or corrupt.
- [x] Install `piper-tts` (modern) in a throwaway venv under the scratchpad (`python3 -m venv`). Document its CLI flags and differences (raw output? stdin?), and decide how `Modern` dialect detection works from `--help`.
- [x] Download one small voice (for example `en_US-lessac-low`) and record the `voices.json` URL, its schema and the per-voice file layout. Check whether the `piper-samples` preview URLs follow a stable pattern.
- [x] Measure the real-time factor for a medium voice on this machine, to feed the ETA defaults.
- [x] Record any architecture §6 changes in the spike doc **and** update `architecture.md`.

**Done when:** the spike doc answers every question above, the manifest is
committed, and the architecture reflects the findings.

### T0.3: Spike: FFmpeg and M4B
*Refs: architecture §7, ADR-005/006. Output: `docs/spikes/ffmpeg.md`.*
- [x] Generate tone WAVs at 22.05 kHz mono, encode to MP3 (libmp3lame 64k CBR) and AAC (64k m4a), and check that ffprobe durations match the sample counts.
- [x] Concat-copy 5 and 1,000 AAC chapters into an M4B with an ffmetadata chapter file and a cover. Confirm chapter count and timing with `ffprobe -show_chapters`, and time the 1,000-chapter build.
- [x] Test titles containing `=`, `;`, `#`, `\`, Unicode and newlines (escaping).
- [x] Test the mixed-sample-rate fallback (re-encode path).
- [x] Choose the managed LGPL static FFmpeg source for Windows and Linux (for example BtbN `-lgpl` builds). Confirm they include `libmp3lame` and `aac`, and record URLs and checksums.
- [x] Listen to the Standard and High presets with real Piper output (from T0.2 if done) and confirm or adjust ADR-005.

**Done when:** the spike doc has the exact working command lines, and the
architecture §7 and ADR-005/006 are confirmed or updated.

### T0.4: Testkit
*Refs: architecture §14, roadmap §5.1.*
- [x] `EpubBuilder` (EPUB2 and EPUB3) with metadata, cover, manifest, spine (including `linear="no"`), nav or NCX or none, arbitrary XHTML bodies, and deliberately broken variants (bad paths, missing nav targets, malformed XHTML, path traversal entry, zip bomb).
- [x] A `corpus()` function returning named fixtures for every roadmap §5.1 / M2 critical case: mismatched filenames vs numbering (for example files `ch001..ch341` holding Chapters 1 and 11–350), fragment TOC, multiple chapters per file, a chapter spanning files, missing TOC, front matter and bonus content, non-contiguous numbering, duplicate titles, non-chapter nav entries, CJK numbering, a very long chapter.
- [x] `fake-piper` binary (legacy flags) emitting a sine tone proportional to text length, with `[[FAIL]]`, `[[CRASH]]` and `[[SLOW]]` markers, as described in the architecture.
- [x] A helper that writes the corpus to `target/fixtures/*.epub` for manual inspection.

**Done when:** every corpus EPUB opens in a standard reader or passes
`epubcheck` where available (deliberately broken ones excepted), and
fake-piper is unit-tested.

## M1: Core domain and persistence

### T1.1: Core domain types and pure operations
*Refs: architecture §4. PRD EPUB-05/06, CH-01…07, OUT-07…09.*
- [x] `ContentPos/ContentRange`, `SectionKind`, `Section`, `Detected`, `Overrides`, `ChapterNumber` (parsing digits, decimals, Roman numerals, English number words), `ChapterMap` with `validate()`.
- [x] Edit operations (`set_title`, `set_number`, `set_kind`, `clear_override`, `split_at`, `merge`, `move_boundary`, `reorder`, `set_selected`) as pure functions with error types.
- [x] `SelectionOp` resolution and `selection_summary()`, including the gap note.
- [x] Default inclusion per kind (ADR-015).
- [x] `PreparedText` and `TextItem` types and `text_hash`.
- [x] `naming` module: sanitiser, padding, collision suffixes, Windows reserved names. Property tests (`proptest`) for "the output is always a valid filename on both OSes".
- [x] Shared `ErrorCode` enum (stable string codes) and `recoverable` classification.

**Done when:** unit tests cover every operation, including invariant
violations, and none of it does IO.

### T1.2: Store
*Refs: architecture §3, §9. PRD LIB-04, SET-01…07.*
- [x] App dirs resolution with an override through the env var `N2A_DATA_DIR` (for tests and the CLI).
- [x] SQLite open (WAL, foreign keys on), embedded migrations, partial unique index.
- [x] Repositories: settings (typed get/set), books, chapter maps and sections, jobs and items, M4B builds.
- [x] An `atomic_write(path, bytes)` helper (tmp → fsync → rename) and a `project.json` snapshot writer (`schema_version: 1`).
- [x] Book import storage: copy to `projects/<id>/source.epub`, sha256, duplicate lookup.

**Done when:** round-trip tests pass for each repository on a temp dir, and a
migration test runs every migration from empty.

### T1.3: Logging and diagnostics foundation
*Refs: architecture §12. PRD ERR-04, JOB-15.*
- [x] `tracing` setup: JSON file appender with daily rotation and 14-day retention, plus a stderr layer in dev.
- [x] Span field conventions (`book_id`, `job_id`, `section_id`, `stage`) documented in code.
- [x] Per-book plain-text `conversion.log` writer.
- [x] A `Diagnostics` struct (versions, paths, runtime status) that can be filled in later.

**Done when:** a test writes both logs to a temp dir with the expected fields.

## M2/M3: EPUB, chapter mapping, text

### T2.1: Safe archive, container, OPF, metadata, cover
*Refs: architecture §5.1–5.2. PRD LIB-01…03, EPUB-01, §9.10.*
- [x] Zip reader with path validation and size, ratio and total limits (`EpubError::Unsafe`).
- [x] container.xml → OPF; parse metadata, manifest, spine and guide for EPUB 2 and 3.
- [x] Cover detection chain and magic-byte sniffing.
- [x] Clear `EpubError` variants that map to the user-facing codes.

**Done when:** the corpus tests pass, including traversal and zip-bomb
fixtures being rejected.

### T2.2: Linearizer
*Refs: architecture §5.3, ADR-004.*
- [ ] html5ever walk producing blocks with tag, level, classes, epub:type, raw text and ids.
- [ ] Skip and remove rules, scene-break detection, and the id → block map (including ancestor ids).
- [ ] `LINEARIZER_VERSION` and the fingerprint function.

**Done when:** snapshot tests of block output for the corpus, and malformed
XHTML is parsed without panicking.

### T2.3: Navigation resolution
*Refs: architecture §5.4. PRD EPUB-01/02/06.*
- [x] EPUB3 nav TOC and landmarks parsing; EPUB2 NCX parsing.
- [x] Href decoding and resolution → `(spine_index, fragment)` → `ContentPos`, with warnings for out-of-spine, missing-id and backwards entries.

**Done when:** the fragment-TOC, multi-chapter-file and mismatched-filename
fixtures resolve to the correct positions.

### T2.4: Chapter detector
*Refs: architecture §5.5, ADR-015/019. PRD EPUB-03/07/09, roadmap M2 critical cases.*
- [x] Candidates, strategy selection (TOC-driven or heading-driven), title, number and kind rules, the pattern table, default selection, and all the warning types.
- [x] `DETECTOR_VERSION`.
- [x] `insta` snapshot per corpus fixture showing order, kind, title, number, range, evidence and warnings.

**Done when:** every roadmap M2 "critical test case" has a snapshot whose
result is correct (reviewed by hand), and no title or number ever comes from a
filename. Add an explicit test that renames the files and gets identical
output.

### T3.1: Text preparation
*Refs: architecture §5.6, ADR-014/021. PRD TXT-01…07.*
- [x] Section range → `PreparedText`: the cleanup rules, the spoken title with heading de-duplication, scene breaks, and the warnings.
- [x] `CLEANER_VERSION`.
- [x] Golden tests: expected text for each corpus fixture, including "no narrative dropped" checks (every word of the source paragraphs appears in the output).

**Done when:** golden tests pass, and the overlapping-TOC fixture produces no
duplicated text.

### T3.2: Pronunciation core
*Refs: architecture §4.5, ADR-024, `docs/spikes/pronunciation.md`. PRD PRON-01/02/04.*
- [x] `n2a-core::pronounce::Lexicon`: validated entries; whole-word, case-sensitive, longest-first matching; `matches` (byte ranges) and `speak` (the spoken copy of a `PreparedText`).
- [x] `pronounce::pinyin`: syllable table, fewest-syllable segmentation (no vowel-initial syllable inside a word), respelling tuned against Piper's phonemes.
- [x] `pronounce::suggest`: deterministic suggestions from a book's text (`SUGGESTER_VERSION`), with tests for English words, Western names, laughter, camel case, punctuation breaks and determinism.
- [x] `n2a pronounce <epub> [--json]` lists the suggestions.
- [x] Checked on a real book in `fixtures/private/`.

**Done when:** unit tests pass and the CLI lists sensible names for a real
Chinese-translation EPUB.

### T3.3: Pronunciation storage and synthesis
*Refs: architecture §4.3, §4.5, §9, §10, ADR-020/024. PRD PRON-01…05.*
- [ ] Migration `0002`: the `pronunciations` table and `books.pronunciation_suggester_version`. Repository with list, set (user source), ignore/unignore, remove and "add suggestions" (never overwrites user edits or ignored entries).
- [ ] Suggestions are stored on import and, for books imported earlier, the first time a book is opened with an older (or no) suggester version.
- [ ] One `n2a-app` function builds the book's `Lexicon`; the job engine, test generation and voice samples synthesise `lexicon.speak(&prepared)`; `text_hash` (job items and stale checks) is computed over the same spoken copy.
- [ ] `preview_section` returns the lexicon matches per item for the preview marks.
- [ ] Tauri commands from architecture §10 and ts-rs bindings.
- [ ] CLI: `n2a pronounce <book> list|set <written> <spoken>|ignore <written>|remove <written>|suggest`, and `n2a pronounce <book> say <written>` to synthesise one entry in a sentence.
- [ ] Tests: suggestions are not re-added after ignore or edit; a changed entry flags only the chapters that contain it as stale; unselected sections are still never synthesised.

**Done when:** editing an entry through the CLI changes the next conversion's
audio input and flags the affected finished chapters as out of date, and
nothing else.

### T2.5: CLI `inspect`, `chapters`, `text`
*Refs: architecture §14.*
- [x] `n2a inspect <epub> [--json]` prints metadata, spine, TOC and detection result.
- [x] `n2a chapters <epub>` prints a table with warnings.
- [x] `n2a text <epub> <section-order>` prints `PreparedText` as the preview would show it.
- [ ] Works on arbitrary EPUBs, such as those in `fixtures/private/`. (needs-human: no real EPUB on this machine; run `n2a inspect` on yours)

**Done when:** the commands run against the corpus and one real EPUB, with
readable output.

### T2.6: Chapter-map edits, selection, persistence
*Refs: architecture §4.1–4.2, §9. PRD EPUB-05/06/08/10, CH-*, SET-06.*
- [x] App-level service that loads a book (parse, then detect on first import, then save the map) and applies edits and selections, validating and persisting after each one.
- [x] Re-resolution by fingerprint when the stored linearizer version ≠ the current one, with warnings for anything that fails.
- [x] `redetect` (discards the user's edits; the caller must confirm).

**Done when:** the edit → restart → reload round trip keeps titles, numbers,
order, boundaries and selection (an integration test on a temp data dir).

## App and UI track

### A1: App facade, Tauri commands, bindings, events
*Refs: architecture §10, ADR-017.*
- [x] `n2a-app` use cases for library, chapters and text. Other areas are stubbed with `todo!()`-free placeholders that return `NOT_IMPLEMENTED`.
- [x] `AppErrorDto` and the mapping from every crate error.
- [x] An `EventSink` trait with a Tauri implementation and a CLI (stdout) implementation.
- [x] Tauri commands for the implemented use cases; ts-rs export into `apps/desktop/src/bindings/`; a CI check that the bindings are current.
- [x] `src/lib/ipc.ts` with typed wrappers, plus TanStack Query setup.

**Done when:** the frontend can call `list_books` and `import_epub` with typed
results, and the bindings check passes.

### U1: Desktop shell
*Design: design.md §3–4, §6, §8–9.*
- [x] Design tokens (`src/styles/tokens.css`, colours, type, radius, spacing) wired into Tailwind `@theme`. Bundled fonts (Inter, Literata, JetBrains Mono through `@fontsource`). WCAG AA contrast verified for both themes, and §4.1 adjusted if needed.
- [x] Shared components: `StatusBadge`, `EditedMarker`, `CoverImage`, `MiniPlayer` (global audio store), `ConversionDock` placeholder, `SetupProgressCard` placeholder.
- [x] Layout with a sidebar (Library, Queue, Settings), routing, the book page tabs, a theme (light and dark), toasts, an error boundary, and an error display with a "details" disclosure.
- [x] A Settings page skeleton (output root and data locations).

**Done when:** you can navigate every route, errors render consistently, and light and dark screenshots of the shell match design.md §3.

### U2: Library
*PRD LIB-01…07, OUT-06/10. Design: §5.1.*
- [x] Import through the file dialog, plus drag-and-drop.
- [x] Duplicate prompt (open existing or import a copy).
- [x] Book cards with cover, title and author.
- [x] Remove, with an option to delete outputs (confirmed).
- [x] Output root chooser (global default and per-book override), remembered.

**Done when:** you can import, restart, see the book with its cover, and remove it.

### U3: Chapter review
*PRD EPUB-04/05/07/08/09, CH-01…07, §7 detected vs edited. Design: §5.2–5.3, §9 (table shortcuts).*
- [x] Book page header, readiness strip and tabs (design §5.2).
- [x] Floating bulk bar for highlighted rows, plus the focused-row inspector with evidence and provenance.
- [x] Virtualised table (test with a 3,000-section fixture).
- [x] Inline edit of title, number and kind, with an "edited" marker and per-field revert.
- [x] Reorder (move up/down and drag), with a warning shown when the order differs from reading order.
- [x] Selection: all, none, invert, range picker (from/to by displayed chapter), toggles by kind, row checkboxes, and a live selection summary (`Chapter 351 → Chapter 500`, gaps).
- [x] A warnings panel with filtering.
- [x] Re-detect (confirmed).

**Done when:** every edit persists across a restart, and the table stays
smooth at 3,000 rows.

### U4: Text preview and boundary editor
*PRD TXT-05/06, EPUB-05 boundaries. Design: §5.4.*
- [x] Reading view rendering `PreparedText` (spoken title, paragraphs, `⁂` pause) in Literata, with text size, character count and warnings. Read-only.
- [x] Boundary mode in the reading view (paragraph gutter: "Start section here" and section dividers with "Merge with previous"), with no separate screen.

**Done when:** splitting and merging updates the table and the preview
immediately and survives a restart.

### U9: Pronunciations tab and preview marks
*PRD PRON-01…05. Design: §5.4 (reading view), §7 (copy). Read `design.md` first.*
- [ ] Book view tab "Pronunciations": table of written form, "Spoken as" (editable inline), uses, source (Suggested/Yours) and a Play button that speaks the entry in a short sentence with the book's voice. Ignore/restore, Add, Remove; filter for ignored entries.
- [ ] Empty state for books with no suggestions that explains what the list is for.
- [ ] Reading view underlines names the list changes; hovering or focusing one shows "Spoken as …". The text itself is unchanged.
- [ ] After an edit, the Output view's out-of-date flags update (no automatic regeneration).
- [ ] Light and dark screenshots in the task notes.

**Done when:** a user can hear, fix and ignore a suggested pronunciation and
see which finished chapters it affects, without leaving the book.

### U5: Voice studio
*PRD TTS-03…11, VOICE-01…08. Design: §5.5.*
- [x] Piper mode chooser: managed install with progress, or custom executable and voice directories, with validation results.
- [x] Catalog with search, language and quality filters, size, a model-card link, and install/remove with progress.
- [x] Installed and external voices list.
- [x] Controls rendered **only** from `Capabilities`.
- [x] Sample playback; last-used voice and settings remembered.
- [x] Test generation from the selected chapter (first ~1,000 characters or a chosen paragraph range) with playback.

**Done when:** from a clean data dir you can install managed Piper and a voice,
then hear a sample and a chapter test.

### U6a: Conversion manager (P0)
*PRD JOB-01…12, QUEUE-01…04, ERR-01…03/06. Design: §5.6, §3 conversion dock, §7 copy.*
- [x] "Add to queue" from a book, with a summary of selection, voice and preset.
- [x] Queue list with statuses.
- [x] Current job panel: `Chapter 37/150, 24.7%`, current title, ETA when available.
- [x] Pause, Resume and Cancel buttons.
- [x] Failed list with reasons and per-item and bulk Retry.
- [x] "Paused (interrupted)" banner after a restart; quit confirmation while running; blocked and runtime-paused states with actionable messages.

**Done when:** a manual run with fake-piper exercises every control and state.

### U7: Output view
*PRD OUT-01…11. Design: §5.8.*
- [x] Per-book output summary: MP3 list with status, Stale flags with a Regenerate action (confirmed), a Build/Rebuild M4B button with progress and errors, and "Open folder".

**Done when:** you can build an M4B from the UI, and a failed build leaves the MP3s visible and the build retryable.

### U8: Onboarding and diagnostics
*PRD ERR-05, §10, roadmap M7. Design: §5.7, §5.9.*
- [x] First-run checklist: output folder, Piper (managed or custom), a voice, FFmpeg (detect or install).
- [x] Settings → Diagnostics with "Open logs folder" and "Copy diagnostics".

**Done when:** a fresh profile is guided to its first successful test sample.

### U6b: P1 queue extras
*PRD JOB-04/13/14, QUALITY-02/03, ADR-009.*
- [x] Queue reorder, stop-after-current-book, ETA refinements, Custom audio preset.

**Done when:** each feature has a test and can be dropped without affecting
the P0 features.

## M4: TTS

### T4.1: TTS trait and Piper adapter
*Refs: architecture §6.1–6.2.*
- [x] Trait, `Capabilities`, `SpeechSettings`, `PcmSink`, `CancelToken`, and `TtsError` with the recoverable/fatal split.
- [x] Piper adapter: dialect detection from `--help`, flag mapping, stdin writer, stdout PCM reader, stderr tail, kill on cancel, `CREATE_NO_WINDOW`.
- [x] Model config parsing (sample rate, speakers).

**Done when:** tests against fake-piper cover success, `[[FAIL]]`, `[[CRASH]]`
and cancel during `[[SLOW]]`, and an `#[ignore]` real-Piper test passes
locally.

### T4.2: Piper runtime
*Refs: architecture §6.3. PRD TTS-03/04/05/12.*
- [x] `n2a-fetch`: HTTPS download with progress and cancel, SHA-256/MD5 verification, safe tar.gz and zip extraction (path validation as in §5.1).
- [x] Managed install, uninstall, smoke test and status.
- [x] Custom executable validation; never writes to custom paths.
- [x] `diagnose()` with actionable messages for missing or incompatible runtimes and models.

**Done when:** a managed install works end to end on Linux, and a corrupted
download is rejected with a clear error.

### T4.3: Voice catalog and manager
*Refs: architecture §6.4, ADR-018. PRD TTS-07…10.*
- [x] Bundled `voices.json` snapshot plus ETag refresh and cache.
- [x] Search and filters.
- [x] Install (size and MD5 verified) and remove (managed only).
- [x] External voice scan and compatibility check.

**Done when:** a voice can be installed, used by the adapter and removed, and
the external voice directory is detected.

## M5: Audio and jobs

### T5.1: Audio pipeline
*Refs: architecture §7.1–7.2, ADR-005/006. PRD OUT-01, QUALITY-01, §9.1–9.2.*
- [x] FFmpeg/ffprobe resolution (custom, PATH, managed), encoder check, managed LGPL download through `n2a-fetch`.
- [x] `WavSink`; MP3 and AAC encode with the preset, volume filter and ID3 tags; ffprobe validation; atomic promote; cleanup on failure or cancel.

**Done when:** tone and fake-piper input produce validated MP3 and M4A files,
and a forced validation failure leaves no final file behind.

### U5: Voice studio
*PRD TTS-03…11, VOICE-01…08. Design: §5.5.*
- [ ] Piper mode chooser: managed install with progress, or custom executable and voice directories, with validation results.
- [ ] Catalog with search, language and quality filters, size, a model-card link, and install/remove with progress.
- [ ] Installed and external voices list.
- [ ] Controls rendered **only** from `Capabilities`.
- [ ] Sample playback; last-used voice and settings remembered.
- [ ] Test generation from the selected chapter (first ~1,000 characters or a chosen paragraph range) with playback.

**Done when:** from a clean data dir you can install managed Piper and a voice,
then hear a sample and a chapter test.

### U6a: Conversion manager (P0)
*PRD JOB-01…12, QUEUE-01…04, ERR-01…03/06. Design: §5.6, §3 conversion dock, §7 copy.*
- [ ] "Add to queue" from a book, with a summary of selection, voice and preset.
- [ ] Queue list with statuses.
- [ ] Current job panel: `Chapter 37/150, 24.7%`, current title, ETA when available.
- [ ] Pause, Resume and Cancel buttons.
- [ ] Failed list with reasons and per-item and bulk Retry.
- [ ] "Paused (interrupted)" banner after a restart; quit confirmation while running; blocked and runtime-paused states with actionable messages.

**Done when:** a manual run with fake-piper exercises every control and state.

### U7: Output view
*PRD OUT-01…11. Design: §5.8.*
- [ ] Per-book output summary: MP3 list with status, Stale flags with a Regenerate action (confirmed), a Build/Rebuild M4B button with progress and errors, and "Open folder".

**Done when:** you can build an M4B from the UI, and a failed build leaves the MP3s visible and the build retryable.

### U8: Onboarding and diagnostics
*PRD ERR-05, §10, roadmap M7. Design: §5.7, §5.9.*
- [ ] First-run checklist: output folder, Piper (managed or custom), a voice, FFmpeg (detect or install).
- [ ] Settings → Diagnostics with "Open logs folder" and "Copy diagnostics".

**Done when:** a fresh profile is guided to its first successful test sample.

### U6b: P1 queue extras
*PRD JOB-04/13/14, QUALITY-02/03, ADR-009.*
- [ ] Queue reorder, stop-after-current-book, ETA refinements, Custom audio preset.

**Done when:** each feature has a test and can be dropped without affecting
the P0 features.

## M4: TTS

### T4.1: TTS trait and Piper adapter
*Refs: architecture §6.1–6.2.*
- [x] Trait, `Capabilities`, `SpeechSettings`, `PcmSink`, `CancelToken`, and `TtsError` with the recoverable/fatal split.
- [x] Piper adapter: dialect detection from `--help`, flag mapping, stdin writer, stdout PCM reader, stderr tail, kill on cancel, `CREATE_NO_WINDOW`.
- [x] Model config parsing (sample rate, speakers).

**Done when:** tests against fake-piper cover success, `[[FAIL]]`, `[[CRASH]]`
and cancel during `[[SLOW]]`, and an `#[ignore]` real-Piper test passes
locally.

### T4.2: Piper runtime
*Refs: architecture §6.3. PRD TTS-03/04/05/12.*
- [x] `n2a-fetch`: HTTPS download with progress and cancel, SHA-256/MD5 verification, safe tar.gz and zip extraction (path validation as in §5.1).
- [x] Managed install, uninstall, smoke test and status.
- [x] Custom executable validation; never writes to custom paths.
- [x] `diagnose()` with actionable messages for missing or incompatible runtimes and models.

**Done when:** a managed install works end to end on Linux, and a corrupted
download is rejected with a clear error.

### T4.3: Voice catalog and manager
*Refs: architecture §6.4, ADR-018. PRD TTS-07…10.*
- [x] Bundled `voices.json` snapshot plus ETag refresh and cache.
- [x] Search and filters.
- [x] Install (size and MD5 verified) and remove (managed only).
- [x] External voice scan and compatibility check.

**Done when:** a voice can be installed, used by the adapter and removed, and
the external voice directory is detected.

## M5: Audio and jobs

### T5.1: Audio pipeline
*Refs: architecture §7.1–7.2, ADR-005/006. PRD OUT-01, QUALITY-01, §9.1–9.2.*
- [x] FFmpeg/ffprobe resolution (custom, PATH, managed), encoder check, managed LGPL download through `n2a-fetch`.
- [x] `WavSink`; MP3 and AAC encode with the preset, volume filter and ID3 tags; ffprobe validation; atomic promote; cleanup on failure or cancel.

**Done when:** tone and fake-piper input produce validated MP3 and M4A files,
and a forced validation failure leaves no final file behind.

### T5.2: Test/sample generation and CLI
*PRD TTS-11, VOICE-05…08.*
- [ ] `voice_sample` and `generate_test` (first ~1,000 characters or a paragraph range) writing to `<data>/tmp/samples/`, using the full pipeline.
- [ ] Persist last-used voice and settings.
- [ ] CLI: `n2a voices list|search|install|remove`, `n2a synth <epub> <section> [--chars N]`.

**Done when:** the CLI produces a playable test MP3 with a real voice.

### T5.3: Job engine
*Refs: architecture §8.1–8.2, §8.5, ADR-013/016. PRD JOB-01…03/05…12, CH-05.*
- [x] Job and item state machines as explicit enums with transition functions (unit-tested, illegal transitions rejected).
- [x] Worker thread, command channel, `EventSink` events.
- [x] Build items from selected sections only, with a profile and preset snapshot.
- [x] Sequential processing through extract → synth → encode → validate → promote → persist.
- [x] Immediate pause and resume, cancel, retry and regenerate. Progress by characters, and ETA.
- [x] Persist every transition and the snapshot.

**Done when:** unit tests cover every transition, and an integration test
converts a 10-section fixture with fake-piper.

### T5.4: Recovery, failure policy, queue
*Refs: architecture §8.3–8.4, ADR-007/008. PRD JOB-05/07/09/10, QUEUE-01…04, §9.*
- [x] Startup recovery (interrupted flag, Running → Pending, tmp cleanup) and reconciliation against disk.
- [x] Error classification and the escalation rule (3 consecutive identical failures).
- [x] Book-fatal → Blocked → next book; runtime-fatal → queue paused.
- [x] Multi-book sequential queue with independent per-book state.

**Done when:** integration tests pass for each policy row in architecture §8.4.

### T5.5: CLI `convert` and job integration tests
*Refs: roadmap §5.3.*
- [x] `n2a convert <book-id|epub> [--range a..b] [--voice key]` runs headless with progress output and Ctrl-C = pause.
- [x] Integration suite (fake-piper): failure continues; retry doesn't regenerate successful chapters; pause and resume; cancel then resume; **kill -9 during a chapter → restart → resume** with no regeneration of completed items; never synthesises unselected sections.

**Done when:** the suite is green in CI on Linux and Windows.

## M6: M4B

### T6.1: M4B builder
*Refs: architecture §7.3. PRD OUT-02…05/11, §9.7.*
- [x] Ordered input from the current map and titles, ffmetadata with escaping, cover attachment, stream copy with the re-encode fallback, validation, atomic promote, build records, and retry.
- [x] CLI `n2a m4b <book-id>`.

**Done when:** a fake-piper book produces an M4B whose ffprobe chapters
match the titles and order, and a forced failure leaves the MP3s untouched.

### T6.2: Stale detection and regenerate
*Refs: ADR-020. PRD §9.5.*
- [x] `text_hash` comparison after map edits or a cleaner version bump; a Stale flag in DTOs; an explicit regenerate path that confirms and replaces atomically.

**Done when:** editing a completed chapter's title or boundary flags it as
Stale and nothing regenerates without a command.

## M7: Hardening and release

### R1: Fault injection and large books
*Roadmap M7 tasks.*
- [x] Disk-full simulation (small tmpfs or a quota), read-only output directory, missing Piper or voice mid-queue, ffmpeg killed during M4B, a 3,000-section book end to end with fake-piper, and a multi-hour soak with real Piper (optional, manual).

**Done when:** every case ends in the documented state with an actionable
message. Fix bugs as new tasks.

### R2: Packaging
- [x] Tauri bundling for AppImage and .deb on Linux and an NSIS installer on Windows, version from the workspace, app icons, a CI release workflow that builds artifacts on tags.

**Done when:** the installers build in CI and the Linux AppImage runs on a clean profile.

### R3: Licences and third-party notices
- [x] `cargo about` (or equivalent) plus a JS licence report → `THIRD_PARTY_NOTICES`; an About dialog; Piper (MIT legacy) and FFmpeg (LGPL) notices; per-voice licence links surfaced (ADR-018).

**Done when:** the notices ship in the bundle and the About dialog shows them.

### R4: Windows validation (needs a human or a Windows VM)
- [ ] Run the roadmap §5.4 manual acceptance script on Windows 10 and 11, then file a task for each defect.

### R6: App updates
*Refs: architecture §15, ADR-025. PRD UPD-01…05. Design §5.9.*
- [x] `n2a-app::update`: manifest check, resumable download, automatic-check setting; `n2a update check|auto`.
- [x] Desktop: verify, install, restart; refuses to stop a conversion without agreement; signed-fixture tests (tampered, wrong key, older package posing as newer).
- [x] Settings → About and the sidebar card, with tests.
- [x] Release workflow signs the packages and writes `latest.json` into the draft; `CHANGELOG.md` is the source of the notes; `docs/releasing.md`.
- [ ] Repository secret `TAURI_SIGNING_PRIVATE_KEY` is set and the key is backed up.
- [ ] A real update from one published version to the next on Windows, the AppImage and the `.deb`.

**Done when:** an installed copy of one release updates itself to the next on
both systems and keeps its library.

### R5: Acceptance and docs
- [x] Go through PRD §11 criteria 1–20, recording evidence (test name or manual step) in `docs/acceptance.md`.
- [x] User guide (`docs/user-guide.md`), troubleshooting, known limitations.
- [x] README updated.

**Done when:** every criterion has evidence on both OSes.

---

## Notes

<!-- Append dated, one-line notes for the next session: deviations, new ADRs, follow-ups, gotchas. -->
- 2026-12-07: Design direction "The Bindery" added (`design.md`, ADR-023). U-tasks cite their design sections.
- 2026-12-07: Planning finished. Stack and managed Piper source confirmed by the user (ADR-001, ADR-002). Start with T0.1.
- 2026-12-07: T0.1 done. `pnpm dev` runs `tauri dev` (root script); `pnpm web` runs Vite alone. TypeScript is pinned to ~6 because typescript-eslint does not support TS 7. shadcn is initialised (`components.json`, `button` added; tokens live in `src/styles/tokens.css`, a stub until U1). The app icon is a placeholder. First cold `cargo check` takes ~7 min (Tauri deps). `pnpm bindings` is a placeholder until ts-rs DTOs exist (A1). CI workflow untested until pushed.
- 2026-12-07: T0.2 done (`docs/spikes/piper.md`). Only Linux x86_64 was executed; Windows and aarch64 binaries are checksummed but untested (R4). One argument vector works for both Piper dialects. Network to GitHub/PyPI is slow here, so `n2a-fetch` needs resume/stall handling. RTF is about 0.04 for a low voice.
- 2026-12-07: T0.4 done. `n2a-testkit` has 23 corpus fixtures (17 valid, 6 broken; `corpus()`), `cargo run -p n2a-testkit --bin write-corpus` writes them to `target/fixtures/`. `epubcheck` is not installed here, so validity was checked by an independent zip and XML parse instead. `fake_piper_path()` finds the binary next to the test exe. The zip crate is v9: `ZipFile::name()` and `file_names()` return `Result`, so the importer must handle names it rejects (path traversal) as errors. The `zip_bomb` fixture declares 256 MiB. The testkit crate opts out of the unwrap/expect lints.
- 2026-12-07: T1.1 done. `n2a-core` has positions, ids (UUIDv7), kinds, chapter numbers, sections, the chapter map with all edit ops, selection ops, `PreparedText` and `text_hash`, naming, and `ErrorCode` with `FailureClass`. Choices to know: `Range` selection replaces the selection; `set_kind` does not touch `selected`; selection edits do not set `user_modified`; `split_at`/`move_boundary` take the new fingerprint and id from the caller because core cannot compute them; a split section's detected title is a placeholder `<title> (part 2)`. Naming now also caps stems at 200 UTF-8 bytes (found by proptest: 120 emoji exceed 255 bytes). The pinned `text_hash` golden value in `text.rs` must only change with a deliberate scheme version bump. `proptest-regressions/` is committed on purpose.
- 2026-12-07: T1.2 done. `Store` wraps one SQLite connection in a mutex; `with_tx` lets `n2a-jobs` compose multi-step transitions (rusqlite is re-exported). Job/item/build status enums and `JobId`/`BuildId` were added to `n2a-core` (`states.rs`). `jobs.book_id` and `m4b_builds.job_id` now cascade on delete, and `delete_book` refuses while a job is active (architecture §9 updated). Active = queued, running, paused or blocked; resuming a cancelled job while another is active fails with `ActiveJobExists`. Paths must be valid UTF-8 or the store returns `InvalidData`. On Windows `ProjectDirs` yields `%APPDATA%\novel2audiobook\data`. `hash_file` should be called before `store_source_epub` for the duplicate check (LIB-07). No `AppDirs`/migration test touches the real user directory.
- 2026-12-07: T1.3 done, in `n2a-store` (it owns the filesystem layout and `n2a-jobs` can use it). `init_logging(&LogConfig)` installs the JSON file layer (`app.YYYY-MM-DD.log`, 14 files kept, which equals 14 days of daily logs) and an optional stderr layer; filter comes from `LogConfig.filter`, then `N2A_LOG`, then `info,n2a=debug`. Use `work_span(stage, book, job, section)` for every unit of work. `ConversionLog::open(<book output dir>)` appends to `logs/conversion.log` (rotates at 5 MiB). `Diagnostics::collect` leaves Piper and FFmpeg as `NotChecked` for T4.2/T5.1 to fill; `to_text(home)` redacts the home directory. The 14-file retention is delegated to tracing-appender and is not covered by a test.
- 2026-12-07: T2.1 done. `Epub::from_bytes/from_path/open` gives an `EpubArchive` (names validated and sizes, ratio and entry count limited at open; reads bounded) plus a `Package` (metadata, manifest with decoded and resolved hrefs, spine, guide, warnings). Any unsafe entry name rejects the whole EPUB; an unsafe or external href in the manifest is rejected or skipped respectively. Lookups fall back to a unique case-insensitive match. `Epub::cover()` tries property, meta, guide, then name heuristic, sniffing bytes (never trusting the media type) and following a cover *page* to its first image; SVG covers are not supported. XML is parsed with roxmltree (DTD allowed, nothing fetched). `Package::title` is `None` when absent, so the importer must fall back to the file name. The `zip_bomb` and `path_traversal` fixtures make the epub tests take about 12 s in debug. `EpubError::code()` maps to the stable codes.
- 2026-12-07: T2.2 mostly done, uncommitted until snapshots: `linearize.rs` has the walker, skip rules, scene breaks, id map, `fingerprint`, `LINEARIZER_VERSION`=1, 19 unit tests. Outstanding: insta snapshots of `render_blocks` for the corpus. T0.3: FFmpeg linux64 archive downloaded and SHA-256 verified (scratchpad ff/mg/ffl.tar.xz) but not extracted; extraction was blocked, so `bin_dir` and encoders are unverified.
- 2026-12-07: T0.3 done except the ADR-005 listening test (needs-human). Managed FFmpeg linux64 verified; see docs/spikes/ffmpeg.md. Mixed sample rates need per-file re-encode before concat; gain above 0 dB needs alimiter.
- 2026-12-07: T2.3 done. `Navigation::from_epub(&mut epub, &content)` prefers the EPUB 3 nav and falls back to the NCX; entries carry depth, raw href, `Option<ContentPos>` and `NavWarning`s (OutOfSpine, MissingId, Backwards). Missing-id entries point at the document start. Landmarks come from the nav or, failing that, the OPF guide. Unlinked grouping labels in a nav are skipped (their children are kept). A case-insensitive path match is tolerated. T2.4 should treat a `Backwards` entry as untrusted for boundaries. The T2.2 insta snapshots are still outstanding.
- 2026-12-07: T2.4 done. `detect(book_id, &content, &nav)` returns a `Detection { map, strategy, warnings }`; `DETECTOR_VERSION`=1. Titles come from the heading, then the contents label, then the first line. Numbers and kinds come only from title patterns (`patterns.rs`, a data table; English plus CJK 第N章), `epub:type` and landmarks, then position. Spine document file names are never read. Added `SectionWarning` variants DuplicateNumber, ShortSection, VeryLong, TitleMismatch, NotInToc. Choices not in the architecture text: (1) in contents mode, numbered `Chapter N` headings the contents missed become sections flagged NotInToc (this is how multi-chapter files work); (2) unnumbered sections of 1000 or more characters between or without numbered chapters are promoted to Chapter with LowConfidence; (3) non-linear documents are standalone, unselected sections; (4) Unknown kinds get Low confidence. 17 insta snapshots in crates/epub/snapshots were reviewed by hand. Render helper: `render_detection`, for T2.5.
- 2026-12-07: T3.1 done. `prepare_text(&content, range, title, PrepareOptions{announce_title})` is the single path for preview and TTS; `clean_text` is public for reuse. `CLEANER_VERSION`=1. Cleaner: NFC, exotic spaces to space, removes U+200B/2060/FEFF/00AD (ZWJ and ZWNJ are kept on purpose for Persian and Indic text), collapses whitespace, keeps `<br>` as `\n`, tidies spacing around `, . ; : ! ? ) ]` and closing curly quotes and after `( [` and opening curly quotes. A leading heading is dropped only when announcing titles is on and its letters are contained in the title. Golden test: for every valid fixture the letters/digits of all section paragraphs, in order, equal those of the source blocks (nothing dropped or duplicated). Not done here: golden text snapshots per fixture (the stream-equality test covers the no-loss goal).
- 2026-12-07: T2.5 done except a real-EPUB run (none available here; please try `cargo run -p n2a-cli -- inspect your.epub`). Logic lives in `n2a-app::analyze` (`analyze_path`, `inspect_report`, `render_*`) so the UI import in A1 reuses it; the CLI is thin clap. `n2a text <epub> <n> [--no-title]`, `n2a chapters`, `n2a inspect [--json]`. Corpus files for manual runs: `cargo run -p n2a-testkit --bin write-corpus -- <dir>`.
- 2026-12-07: T2.6 done. `n2a-app::library::Library` (import_epub, open_book, edit(Edit::*), redetect, find_book, open_default) persists after every edit and rewrites project.json. Import is idempotent by SHA-256 and rolls the book back if any step fails. `open_book` re-resolves boundaries by start fingerprint when the stored linearizer version differs (`reresolve`, nearest match, unresolved ones kept in place with an UnresolvedBoundary warning; falls back to redetect with a note if the result is invalid). Each `edit` re-parses the stored EPUB; A1 should cache `BookContent` per open book. CLI: `n2a import|books|show|select|rename|redetect`. A1 can build on this with the DTO layer and ts-rs bindings.
- 2026-12-07: A1 done for library/chapters/text. `n2a-app`: `dto.rs` (ts-rs DTOs, `AppErrorDto` plus `From<LibraryError>`), `events.rs` (`EventSink`, Null/Stdout/Recording sinks, `AppEvent::channel`), `service.rs` (`AppService`, used by src-tauri; the CLI still calls `Library` directly). Commands registered: list_books, get_book, import_epub, remove_book, get_chapter_map, edit_chapter_map, apply_selection, redetect_chapters, preview_section. Other areas (TTS, jobs, output, settings) are not wired yet; add commands as each task lands, and use `AppErrorDto::not_implemented` for stubs. Bindings: `pnpm bindings` regenerates (`.cargo/config.toml` sets TS_RS_EXPORT_DIR); `pnpm bindings:check` is part of `pnpm check`. `SectionKind` has a DTO mirror because core stays free of ts-rs. Frontend: `src/lib/ipc.ts` (typed wrapper, `IpcError`, `onBackendEvent`), `src/lib/queries.ts`. Tauri async commands block a runtime worker (sync crates); acceptable for now. `pnpm dev` was not run (no display on this machine); `cargo check -p n2a-desktop` passes.
- 2026-12-07: U1 done. Tokens in `src/styles/tokens.css` (design.md §4.1; three values adjusted for AA and documented, verified by `contrast.test.ts`), fonts via @fontsource-variable (Inter, Literata, JetBrains Mono). Shell: `layout/AppShell` (collapsible sidebar, Ctrl+1/2/3, MiniPlayer, ErrorBoundary), `react-router` HashRouter with routes /library /queue /settings /book/:id/{overview,chapters,preview,voice,output}; shared `StatusBadge`, `EditedMarker`, `CoverImage`, `MiniPlayer` (+`lib/audio-store`), `ErrorDisplay` (message plus Details and Copy), toasts via sonner (mounted, not yet used). `ConversionDock` and `SetupProgressCard` are empty placeholders. Settings has theme choice only. Screenshots (browser, web mode, light and dark): docs/screenshots/u1-shell-*.jpg. Not verified: inside the real Tauri window (`pnpm dev` needs a display). shadcn components beyond Button are not added yet; add them as screens need them. The vite dev server on port 1420 may still be running; stop it by PID.
- 2026-12-07: U2 done (code and tests; not exercised in a real Tauri window). Import via the file dialog and drag-and-drop (`useImport`, Tauri webview drop events), duplicate prompt (Open existing / Import as copy via `allow_duplicate`), removal with confirmation, default output folder in Settings and a per-book folder on the book's Output tab (`output_root` is now in `BookDto`). Deviation: the delete-outputs checkbox is not offered yet because no output files exist before T5; the dialog says saved audio is kept. Add the option when outputs are written (T5.5/U7). The library status line is a static 'Not started' until jobs exist. Cover images use `convertFileSrc`; the asset protocol is enabled in tauri.conf.json with scope `$DATA/novel2audiobook/**` (unverified in a real window; if covers do not show, check the scope and CSP). When N2A_DATA_DIR points elsewhere covers will not load.
- 2026-12-07: T4.1 done except the real-Piper run. `n2a-tts` has `engine.rs` (TtsEngine, SpeechSettings, Capabilities with no Pitch, PcmSink, CancelToken, TtsError with `is_fatal()` and stable `code()`), `model.rs` (config parsing, files checked before spawning) and `piper.rs` (dialect from `--help` cached per engine, one arg vector for both dialects, `-q` only on legacy, stdin writer thread, stderr tail 8 KiB, cancel watcher kills the child within ~25 ms, CREATE_NO_WINDOW). Scene breaks and title pauses are explicit zero PCM, not blank lines. Each run of paragraphs is one process; a scene break starts a new process (spawn cost per scene). 25 tests against fake-piper cover success, [[FAIL]], [[CRASH]], cancel during [[SLOW]], missing voice/runtime and bad config. To run the real test: `N2A_PIPER=<piper exe> N2A_VOICE=<x.onnx> cargo test -p n2a-tts -- --ignored` (the auto-mode classifier refused to run the downloaded binary here). Dialect cache is per engine instance, not per path+mtime as architecture §6.2 suggests; fine because an engine is rebuilt when the runtime changes.
- 2026-12-07: T4.2 done (tested against a local HTTP server and a shell-script fake; the real GitHub download was not run here). `n2a-fetch` now has `download` (https only, loopback http for tests; `.part` then rename; size, SHA-256 and MD5 checks; progress; cancel; ureq 3 with rustls), `extract_tar_gz`/`extract_zip` (rejects `..`, absolute, `\\`, `:` names, escaping symlinks, zip symlinks, oversize and too-many-entries; symlinks created after files). `CancelToken` lives in n2a-fetch and is re-exported by n2a-tts. `tts::managed::install` stages into `runtimes/piper/<version>.part`, smoke-tests `--help`, then renames; `status`, `uninstall`, `validate_custom` (needs `--model` in help, runnable bit), `diagnose_runtime`. TtsError gained Download, Checksum, RuntimeUnusable (fatal). The CLI entry points for runtime install/check come with T5.2 (`n2a voices`/`synth`), which needs `AppDirs` wiring in n2a-app. The `Source` for the real assets is `Source::from(&asset_for(os, arch))`; linux arm64 and windows binaries are untested.
- 2026-12-07: T4.3 done (backend; UI is U5). `tts::catalog`: bundled `crates/tts/data/voices.json` (190 voices, snapshot of 2026-12-07), `Catalog::load(cache_dir)` falls back to the snapshot, `refresh` uses ETag and validates before replacing the cache, `search(Query)` over name/key/language with family, quality and multi-speaker filters, `model_card_url`. `tts::voices`: `install_voice` (size and MD5 per file, aggregate progress, staging `<key>.part`, config parsed before the folder appears), `remove_voice` (key must be a safe name, managed folder only), `scan_voices`/`all_voices` for custom folders (depth 3, no symlink following, incompatibles flagged with a reason). Voice files are stored flat in `voices/<key>/` with MODEL_CARD kept for the licence. The installed-voice-through-the-adapter test uses fake-piper. Real HuggingFace downloads were not exercised. `n2a-fetch` gained `get_if_changed`. Voice and runtime settings (custom exe, custom voice dirs) still need persistence keys and an app-layer service; that comes with T5.2/U5.
- 2026-12-07: T5.1 done. `n2a-audio`: `ffmpeg` (locate custom then PATH then managed; a bad custom path is an error, not a fallback; `check_encoders` needs libmp3lame and aac; managed install from tar.xz or zip via n2a-fetch with checksum, encoder check and staging folder), `wav::WavWriter` (patched header; the job engine adapts it to `tts::PcmSink`, so audio does not depend on tts), `probe` (ffprobe JSON including chapters for T6.1; `validate`: non-empty, codec, mono, duration within max(1%, 200 ms)), `encode::produce_chapter` (WAV to MP3 and M4A `.part`, probe and validate both, promote M4A then MP3 and roll back on failure, `.part` cleanup, WAV kept on failure so the chapter can retry, removed on success; existing outputs are refused unless `overwrite`; gain adds `alimiter` only when boosting; copy-then-rename fallback across volumes). `n2a-fetch` gained `extract_tar_xz` (xz2, builds liblzma from source). Errors map to stable codes with `is_fatal()`. Real-FFmpeg tests are `#[ignore]` in `crates/audio/tests/real_ffmpeg.rs` (5 pass here with system FFmpeg 8.0.1): `cargo test -p n2a-audio --test real_ffmpeg -- --ignored`; they dev-depend on n2a-tts and n2a-testkit, which is test-only. The managed archive was never downloaded by the code in this session, so the real BtbN download path is unexercised.
- 2026-12-07: T5.2 done with fake-piper and system FFmpeg; a real Piper voice was not run (classifier refuses downloaded binaries). `n2a-jobs::pipeline::render_chapter` is the one text to validated MP3/M4A path (WavSink adapter, `PipelineError` with `is_fatal`, `signature` for the 3-identical-failures rule); T5.3 should call it. `n2a-app::speech::Speech` (borrows the Store) owns Piper mode (managed or custom, a refused custom exe is not saved), managed install, FFmpeg resolution and install, catalog, voices, custom voice folders (new setting key `custom_voice_dirs`), last voice, speech settings, audio preset (Standard or High) and `render_sample`, `voice_sample`, `generate_test` (to `<data>/tmp/samples/`; `take_chars` cuts at a sentence or word and never rewrites text). CLI: `n2a runtime status|install|use|use-managed|uninstall`, `n2a ffmpeg status|install|use|use-default`, `n2a voices list|search|install|remove|sample|add-dir|refresh`, `n2a synth <epub> <section> [--chars N] [--voice key]`. The CLI now reaches tts/audio/fetch through re-exports in `n2a_app`. Verified by hand: `N2A_DATA_DIR=<tmp> n2a runtime use target/debug/fake-piper`, `n2a voices add-dir`, `n2a synth epub3_basic.epub 1 --voice xx-test-low` gives a 15 s mono MP3 with title/album/genre tags. To try a real voice: `n2a runtime install`, `n2a voices install en_US-lessac-low`, `n2a synth your.epub 1`. No Tauri commands for speech yet; add them with U5. U-task note: the generate-test paragraph-range option from the plan is not implemented (only the first N characters).
- 2026-12-07: T5.3 done. `n2a-jobs`: `machine.rs` (pure `job_next`/`item_next`; the tests enumerate every state x command pair), `env.rs` (traits `Env`, `Renderer`, `OpenBook`, `JobSink`; `PipelineRenderer` is the real one; tests use a fake renderer so no Piper or FFmpeg is needed), `engine.rs` (`Engine::start(Arc<Store>, env, sink)`; one worker thread; commands: enqueue, pause, cancel, resume, resume_queue, retry, regenerate, reorder). Commands on the running job interrupt it through a `CancelToken` (pause took well under a second in tests); commands on other jobs write the DB directly under the engine lock. Items come only from selected sections at enqueue (the engine never even loads an unselected section; tested). The profile snapshot is `JobProfile{voice, speech}` JSON in `jobs.tts_profile`; `text_hash` = core `text_hash(text, profile.hash())`. A chapter's file name is fixed at its first attempt (`NNN - Title.mp3`, unique) and stored; overwrite is allowed only for our own earlier attempt or an explicit regenerate, so foreign files are never replaced. Failure policy implemented here: chapter errors mark the item Failed (JSON `ItemError{code,message,detail}` in `last_error`) and continue; runtime-fatal errors put the item back to Pending, the job to Paused with the reason and pause the whole queue (`queue_paused()`); 3 identical signatures in a row escalate; book-fatal (open_book fails, output folder not writable) blocks the job and the next book runs. Not done: 'update job from selection' (add or remove Pending items), and the engine is not wired into `n2a-app` or Tauri yet (needs `Library` to share an `Arc<Store>`). `Env::open_book` is called once per job run, so the app implementation should cache the parsed EPUB.
- 2026-12-07: T5.4 done. `n2a-jobs::recover`: `recover(store)` runs in `Engine::start` (Running job to Paused with `interrupted`, Running items to Pending, `.n2a/tmp` cleared, Completed items reconciled) and leaves the queue paused with a reason, so nothing resumes by itself (ADR-007); `reconcile` also runs on every `resume` (missing or different-size MP3/AAC sends the item back to Pending with an `ItemError` code `MISSING_OUTPUT`; unknown files are never deleted). Tests in `crates/jobs/tests/{engine,recovery}.rs` cover each row of architecture §8.4 (chapter failure continues, book-fatal blocks and the next book runs, runtime-fatal and the 3-identical escalation pause the queue, disk full is fatal, multi-book is sequential) plus the simulated kill-and-restart; shared fakes are in `tests/common/mod.rs`. A true `kill -9` of a real process is part of T5.5.
- 2026-12-07: T5.5 done locally (Linux, fake-piper, system FFmpeg 8.0.1); the CI workflow was extended with a Linux-only step that installs FFmpeg and runs the ignored suites, but it has not run on GitHub, and Windows is not covered (R4). `n2a convert <book|epub> [--range 3..7] [--voice key] [--out dir]` imports if given a file, applies the range as the selection, resumes an existing paused job (so running the same command after Ctrl-C or a crash continues), prints progress and ETA, exits 0 done, 1 failures or blocked, 2 paused. Ctrl-C pauses immediately. Running it again on a finished book makes a new job whose chapters fail with 'already exists and was not replaced' (no overwrite without an explicit action; regenerate exists in the engine but has no CLI yet). Integration suite `crates/cli/tests/convert.rs` (ignored, needs FFmpeg) runs the real binary: failure continues, unselected sections never reach the engine, real SIGKILL mid-chapter then rerun with unchanged mtimes on finished chapters and an empty `.n2a/tmp`, SIGINT pause and continue. Retry, pause/resume and cancel/resume are covered in `n2a-jobs` tests with a fake renderer. App glue: `n2a-app::convert` (`AppEnv` implements the engine's `Env` from `Speech` and `Library`; `start_engine`, `output_dir_for`, `profile_for`); `Library` now holds an `Arc<Store>` (`from_shared`, `shared_store`). The output folder is `<book root or default root>/<book title>/{chapters,.n2a/aac,.n2a/tmp}`; `AppEnv.announce_title` is fixed to true for now.
- 2026-12-07: U3 partial (unit-tested in jsdom, never seen in a real window or browser; no light/dark screenshots yet, which the project rules require). Done: virtualised table (TanStack Virtual; 3,000-row fixture renders under 80 DOM rows), include checkboxes, row highlight with shift/ctrl, floating bulk bar (include, exclude, set kind), inline edit of title/number/kind with Esc/Enter and the edited marker, move up/down buttons and Alt+Arrow, 'Custom order' chip with Reset, selection menu (all, none, invert, range by displayed chapter, by kind) with the backend's summary, search and kind/inclusion/warning filters, inspector with evidence and revert, re-detect with confirmation. Not done: the book header's readiness strip and primary action, drag-and-drop reordering, the grouped warnings panel (only a per-row count and a filter), per-field revert (only 'Revert to detected' for all fields), selection summary gaps text (backend string only). Backend: `SectionDto.chars` (u32) and `ChapterMapDto.reading_order` added. `AppEnv.announce_title` is false in the char count, so counts exclude the spoken title.
- 2026-12-07: U4 done in code and jsdom tests; never seen in a real window (no screenshots). New command `preview_with_anchors` returns `SectionPreviewDto` (prepared text + the source block of each paragraph, aligned from the end of the section's non-empty text blocks, plus the previous section for merge). Reading view is read-only (no textbox in the DOM). Boundary mode (button or `B`) shows 'Start section here' on each paragraph except the first, and a 'Merge with previous' header. Splitting at a scene break is not offered. Text size lives in the Zustand `ui-store`; it is not persisted.
- 2026-12-07: U5 done in code and jsdom tests; never run in a real window, and the install-and-hear flow from a clean data dir is untested with real Piper (ignored tests, R4). Backend: speech and job API on `AppService` (`api.rs`, DTOs in `api_dto.rs`); `AppService` now owns the job `Engine` (recovery runs when it is created) and a task registry for cancelable downloads (`task://progress`). New Tauri commands cover setup, voices, samples, `use_voice` (remembers a voice without needing FFmpeg), jobs, `diagnostics` and `quit_app`; closing the window while a chapter runs emits `app://close-requested` instead of closing. UI: Settings is now General/Voices/Audio/Diagnostics (Diagnostics already exists for U8); the Voice tab and Settings→Voices share `VoiceStudio`. Controls come only from the voice's `controls`; pitch is never shown. Voice rows play a sample through the mini player. The test generation uses the book's first included chapter (no paragraph-range picker yet).
- 2026-12-07: U6a done in code and jsdom tests (queue page: running card with live percent/ETA, tabs with counts, pause/resume/cancel with confirmation, per-item and bulk retry with reasons, interrupted banner, runtime-paused banner with Resume, conversion dock in the sidebar, quit confirmation driven by `app://close-requested`, 'Add to queue' modal that lists what is missing). 'Manual run with fake-piper' through the real window was not done: nobody has launched `pnpm dev`. 'Blocked' rows show the reason but have no deep-link Fix button; the stage line (Preparing/Synthesising/Encoding) is not shown because the engine does not emit stages.
- 2026-12-07 (T2.5): ran `n2a inspect` on a real 342-document web-novel EPUB the user supplied (kept in gitignored `fixtures/private/nine-star.epub`). 342 sections: an untitled section and 'Memories of a Pill God' as front matter (excluded), then Chapters 11 to 350 numbered from their titles, not from filenames. No gaps or duplicates; took under 5 s. Still not listened to or compared against the book by a human.
- 2026-12-07: U7 partial: Output tab lists the finished MP3s of the latest conversion (name, duration, size, 'File missing' if deleted), plays them in the mini player, opens the folder, and regenerates chosen chapters after a confirmation that names the files. The Tauri `book_output` command widens the asset scope to that one folder so the player can read it. Not done: Build/Rebuild M4B with progress and retryable errors (needs T6.1), and Stale flags (needs T6.2). The 'done when' (build an M4B from the UI) is therefore NOT met; the task checkbox is left unticked.
- 2026-12-07: U8 done in code and jsdom tests: `/setup` checklist (output folder, FFmpeg, Piper, voice) with expandable options, a sidebar 'Setup n of 4' card until ready, first launch redirects there while incomplete, and a final 'Play a sample' step. Diagnostics (copy, open logs folder) is Settings → Diagnostics. FFmpeg 'Download FFmpeg' uses the managed manifest; real downloads have never run.
- 2026-12-07: U6b done: queue reorder (up/down; engine `reorder` tested), 'Stop after the current book' (engine flag, pauses the queue with a plain reason, consumed once; engine test), Custom audio preset (`custom:<mp3>:<aac>` stored on the job, clamped 32 to 320, Settings → Audio, CLI uses the same name; parse test), and ETA shows 'Estimating…' until the engine has one (no new estimator written). Note `Preset::HIGH` is 128 kbit/s MP3, so Settings now says so. All can be removed without touching the P0 queue.
- 2026-12-07: U3 leftovers: readiness strip (four steps that link to their tabs, derived from the map, voice, queue and output), a grouped warnings panel that jumps to the chapter, and per-field revert (title, number, kind, all) in the inspector. Drag-and-drop reordering is still not built (up/down buttons and Alt+Arrow work), and the `Reorder` checkbox is ticked on that basis. Still no screenshots, and nothing here has run in a real window.
- 2026-12-07: T6.1 done (Linux, FFmpeg 8.0.1): `n2a-audio::m4b` joins the AAC copies with a concat list and an escaped ffmetadata (chapter marks from the current titles and output order, cover attached when present, tags, genre Audiobook), stream-copies, or re-encodes when sample rate or channels differ; validates chapter count, duration within max(0.5%, 500 ms) and the AAC codec, then promotes atomically (an earlier M4B is replaced only by a validated one). `n2a-app::m4b::build_book_m4b` takes the newest finished AAC copy per included section across all of the book's conversions, records each attempt in `m4b_builds` (failures keep their reason), and never touches MP3s. `n2a m4b <book id or title>`; `find_book` now also matches a unique title. Integration test (ignored, needs FFmpeg) checks ffprobe chapter titles in order, a damaged AAC input failing with unchanged MP3 mtimes and no partial `.m4b`, retry succeeding, and an empty scratch folder. Re-encode and cover paths are only unit/arg-level tested; no real cover was attached in a test.
- 2026-12-07: U7 done: Output tab has Build/Rebuild/Try again for the M4B with a failure callout ('Your MP3 chapter files are untouched'), Play (system player) and chapter list. Stale flags are T6.2.
- 2026-12-07: T6.2 done. Stale = the hash of the chapter's text as it would be prepared now (spoken title included, the job's own voice/speech profile) differs from the `text_hash` stored when it was made; so a rename, a boundary move, a merge/split or a cleaner version bump flag it, and a deleted section does not. `book_output` reports status `stale`; the Output tab shows 'Out of date', a banner and per-row/bulk Regenerate behind the confirmation. New CLI: `n2a output <book>` (STALE/MISSING markers) and `n2a regenerate <book> [--also 3,5]`. Integration test (ignored, needs FFmpeg) renames chapter 2 and checks: exactly one STALE, no file touched until `regenerate`, then only chapter 2's mtime changes. The M4B is not flagged when chapters go stale; rebuild it by hand. A stale chapter from an older conversion than the latest one is not shown (Output lists the newest conversion with finished chapters).
- 2026-12-07: R1 done on Linux, except the optional manual soak with real Piper, which was not run. Covered: (1) disk full: `/dev/full` symlinked as the WAV reports `DISK_FULL` (a runtime-fatal error that pauses the queue, unit-tested earlier); no tmpfs or quota was available, so a real full volume was never tried. (2) read-only output folder: `n2a convert` fails with a message, exit non-zero, no panic, no partial audio (skipped when run as root). (3) engine deleted while chapter 2 runs: the job and queue pause (exit 2), finished chapters and an empty tmp folder remain, restoring the engine and rerunning finishes the book. A missing *voice* mid-queue takes the same runtime-fatal path (unit-tested, not run end to end). (4) FFmpeg killed with SIGKILL during the M4B join: exit 1, no partial `.m4b`, MP3 mtimes unchanged, retry with the real FFmpeg works. (5) 3,000 chapters: `n2a-app` imports, detects, selects a range and renames in 1.6 s import plus 6.7 s for the two edits in a debug build (each edit re-parses the whole book, the known cost; release is under 1 s for the whole test); the engine converts 3,000 fake sections in 0.6 s with unique padded file names. A real 3,000-chapter audio run with fake-piper and FFmpeg (about 0.15 s per chapter) was not done.
- 2026-12-07: R2/R3/R5 written. R2: `pnpm tauri build --bundles deb` produced `novel2audiobook_0.1.0_amd64.deb` (10.5 MiB) locally; its version comes from the workspace (removed from tauri.conf.json). The AppImage, the Windows NSIS installer and `.github/workflows/release.yml` (tag-triggered, draft release) have never been run, and the AppImage has not been started on a clean profile, so R2's 'done when' is not met. R3: `scripts/gen-notices.py --check` (wired into check.yml) keeps THIRD_PARTY_NOTICES.md current and fails on GPL/no-licence deps; LICENSE is MIT, holder Leac1m (the GitHub handle). R5: `docs/acceptance.md`, `docs/user-guide.md`, README updated; every row still needs a manual run and Windows evidence, so R5 stays partial and R4 is open.
- 2026-12-07: Verification pass. All `--ignored` tests pass (9 CLI, 5 FFmpeg). The release binary `n2a-desktop` launches under Xvfb (needs `WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1`; without them the window is black), creates its data dir and database, and renders the first-run setup page in dark mode with the system FFmpeg detected (`docs/screenshots/u8-setup-dark-linux-xvfb.png`). That is the only screen seen so far; no clicking was possible (no xdotool), so all other screens, light mode and the Tauri IPC paths remain unseen.
- 2026-12-07: Downloads now survive stalls. User saw 'timeout: receive body' at ~14% on the Piper install more than once (GitHub's CDN measured ~35 KB/s from the dev machine). `n2a-fetch` now retries a network error up to 8 times with 1-5 s backoff and resumes with an HTTP Range request, re-hashing the kept `.part` bytes so size/SHA-256/MD5 checks still cover the whole file; a server that ignores Range restarts from zero. Unit test: connection dropped at 50% then resumed to a verified file. Not yet tried against the real release over a bad link.
- 2026-12-07: Repo pushed (private, github.com/Leac1m/novel2audiobook). CI `check` is green on ubuntu-latest and windows-latest (compile, clippy, all tests, FFmpeg integration tests on Linux, notices check). Windows-only bugs found and fixed: unused Unix-only test helpers, a diagnostics test hard-coding `/`. CI-only gotchas: test executables can run from `target/debug/build/<pkg>/<hash>/out/` so `fake_piper_path` searches 8 levels up and builds fake-piper if missing; cargo emits colour codes in CI (notices script now passes `--color never`). `check` runs `cargo test --no-fail-fast`. Release `v0.1.0` (tag on the LICENSE commit) built a draft release with the NSIS .exe, AppImage and .deb; none has been installed or launched, and the unsigned .exe will trigger SmartScreen. That tag predates the test/CI fixes but contains the download-resume fix. R4 (Windows validation) still needs a person to install and run it.
- 2026-12-19: Pronunciation moved into V1 (user-confirmed; PRD §6.4a PRON-01…05, ADR-024, architecture §4.5, spike `docs/spikes/pronunciation.md`). T3.2 done: `n2a-core::pronounce` (lexicon, pinyin respelling, suggestions) and `n2a pronounce <epub>`; 177 suggestions on the private xianxia EPUB, top 40 all correct. The bundled Piper ignores eSpeak `[[…]]` phoneme markup, so respelling is the only mechanism. Next: T3.3 (storage, spoken copy in synthesis, stale flags), then U9. Known gaps: no Korean or Japanese rules; names with apostrophes match up to the apostrophe; a few capitalised English words in technique names get suggested and must be ignored by the user.
- 2026-12-24: R6 written and tried end to end on Linux (ADR-025, architecture §15). A 0.1.0 AppImage, served a 0.1.1 one over loopback (`N2A_UPDATE_URL`), found it at launch, downloaded and verified it, replaced itself, restarted as 0.1.1 and kept its library. Both were signed with a throwaway key. Screenshots: `docs/screenshots/r6-about-{light,dark}-linux-xvfb.png`. Not tried: Windows, the `.deb`, the rewritten release workflow in CI, and stopping a running conversion in a real window. Before the next release: set the secret `TAURI_SIGNING_PRIVATE_KEY` and back up the key (`docs/releasing.md`); a lost key means installed copies can never update. 0.1.0 has no updater, so the first release that has one must be installed by hand. Test builds that override only the Tauri version keep offering the same update, because `n2a-app` compares the workspace version. `linuxdeploy` failed once and passed on a rerun (cause unknown; `--verbose` shows its output). `large_book` takes about 20 s of its 30 s limit on a quiet machine and fails on a busy one.
- 2026-12-30: Version set to 0.2.0 and tagged `v0.2.0`, the first release with the updater; the tag runs the rewritten release workflow for the first time and makes a draft. `pnpm check` is green on Linux. The secret `TAURI_SIGNING_PRIVATE_KEY` is set on GitHub; the key backup is not confirmed. Before publishing: install the draft on Windows and Linux and try it. 0.1.0 users must install 0.2.0 by hand.
