# novel2audiobook: working agreement

A Windows/Linux desktop app that converts EPUB novels into MP3 chapter files
and a chaptered M4B using Piper TTS. Stack: **Tauri 2 + React/TypeScript + a
Rust core workspace**. Piper and FFmpeg run as external processes.

## Start of every session

1. Read `docs/plan.md`. Take the first task in the sequence table whose
   dependencies are `done` (or the task the user names) and mark it
   `in-progress`.
2. Read the `architecture.md` sections that task cites. Check `decisions.md`
   before changing any behaviour an ADR covers.
3. At the end: tick the task's checkboxes, set its status, and append a dated
   line to **Notes** in `plan.md` covering anything the next session must know.

Document map: `docs/PRD.md` (requirements, with IDs such as `EPUB-05`) →
`docs/architecture.md` (the technical design) → `docs/design.md` (UI/UX
direction: read it before any `U*` task) → `docs/decisions.md` (ADRs) →
`docs/plan.md` (backlog and status) → `docs/spikes/` (M0 findings).
`docs/roadmap.md` is the higher-level milestone view.

## Hard rules

- **No Claude or AI attribution anywhere**: commits (no `Co-Authored-By`), PRs, code comments, docs, release notes.
- **Never derive chapter titles or numbers from EPUB filenames** (PRD §6.2). Add a test whenever detection logic changes.
- **Never send unselected sections to TTS** (CH-05). Never overwrite completed audio without an explicit user action (PRD §9.5).
- **Never alter the author's wording.** Text cleanup is whitespace and spacing only, deterministic and versioned (`CLEANER_VERSION`).
- **Preview and TTS share one `PreparedText` code path.**
- **EPUBs are untrusted.** Read zip entries in memory, validate paths, never render EPUB HTML in the webview, never fetch external resources.
- **Atomic outputs:** write `*.part` in `.n2a/tmp/`, validate with ffprobe, then rename. A partial file must never look complete.
- **SQLite (`library.db`) is the source of truth.** `project.json` is a snapshot.
- **Respect the crate dependency rules** in architecture §2. Only `apps/desktop/src-tauri` depends on Tauri. Crate APIs are synchronous.
- **Every backend capability gets a `n2a` CLI entry point** so it can be verified without the UI.
- Don't add scope the PRD marks as a non-goal (word processor, scraping, cloud, concurrent synthesis, metadata editing in V1).
- If a design must change, update `architecture.md` and add or supersede an ADR **in the same change**.

## Commands

The scaffold is created in T0.1; update this section if the scripts change.

```bash
pnpm install             # frontend deps
pnpm dev                 # run the desktop app (tauri dev)
pnpm check               # fmt check + clippy -D warnings + cargo test + tsc + eslint + vitest
pnpm bindings            # regenerate ts-rs bindings into apps/desktop/src/bindings/
cargo test -p n2a-epub   # one crate
cargo test -- --ignored  # real Piper/FFmpeg tests (needs N2A_PIPER, N2A_VOICE env vars)
cargo run -p n2a-cli -- inspect path/to/book.epub
```

Environment for tests and the CLI: `N2A_DATA_DIR` overrides the app data
directory. Put real EPUBs in `fixtures/private/` (gitignored, copyrighted
material). Generated fixtures come from `n2a-testkit`.

## Conventions

- **Rust:** edition 2024, `thiserror` in library crates, `anyhow` only in the CLI and Tauri binaries. No `unwrap()`/`expect()` outside tests unless an invariant comment explains it. `tracing` spans carry `book_id`, `job_id`, `section_id` and `stage`.
- **Errors** reaching the UI are `AppErrorDto { code, message, detail, … }`. `code` is a stable SCREAMING_SNAKE string and `message` is plain user-facing text.
- **Versioned algorithms:** bump `LINEARIZER_VERSION`, `DETECTOR_VERSION` or `CLEANER_VERSION` when their output changes, and explain any `insta` snapshot changes in the commit message.
- **UI design:** follow `docs/design.md`. Use tokens from `src/styles/tokens.css` (no hard-coded colours), show every status through `StatusBadge` (icon + label + colour), use the copy rules in §7, and attach light and dark screenshots to the task notes.
- **Frontend:** call the backend only through `src/lib/ipc.ts`, use generated types from `src/bindings/` (never hand-edit them), keep server state in TanStack Query and UI-only state in Zustand, use shadcn/ui components, and render no raw HTML from books.
- **Paths:** `PathBuf` only, no shell invocation, `.exe` on Windows, `CREATE_NO_WINDOW` for child processes.
- **Tests:** unit tests next to the code, integration tests in `crates/*/tests/`, fake-piper for job tests, `#[ignore]` for tests that need real runtimes.
- **Commits:** Conventional Commits (`feat(epub): …`), one plan task per commit where practical, referencing the task ID (for example `T2.4`).

## Definition of done (per task)

The happy path works, inputs are validated, errors are understandable, state
that matters is persisted, normal, edge and failure cases are tested, logging
has context, nothing is Windows-hostile, `pnpm check` is green, and
`plan.md` is updated.
