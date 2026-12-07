# V1 acceptance evidence (PRD §11)

Status key: **auto** = covered by an automated test, **cli** = checked through the `n2a` CLI,
**manual** = needs a person at a running app, **open** = not yet demonstrated.
Linux column reflects work done so far; the Windows column is empty until R4.

Two things hold for every row: the desktop UI has only been exercised in jsdom tests (the app
has not been driven in a real window), and real Piper synthesis has never run in this
project's test runs (all job tests use `fake-piper`).

| # | Criterion | Evidence | Linux | Windows |
|---|---|---|---|---|
| 1 | Import an EPUB, see title, cover and metadata | `crates/epub` unit tests and corpus; `LibraryPage.test.tsx`; `n2a import`/`show` on a real book (342 sections found) | auto, cli; window **manual** | open |
| 2 | Detect reading order and propose chapters | `crates/epub` detection tests (title/number rules, never from filenames); `crates/app/tests/large_book.rs` (3,000 chapters numbered 1 to 3000) | auto | open |
| 3 | Correct titles, numbers, order, boundaries | `crates/core` map-edit tests; `ChaptersTab.test.tsx`, `PreviewTab.test.tsx`; `n2a rename`. No drag-to-reorder (buttons and Alt+Arrow instead) | auto, cli | open |
| 4 | Select all, a range or individual chapters | `large_book.rs` range selection; `ChaptersTab.test.tsx`; `n2a select` | auto, cli | open |
| 5 | Decide which non-chapter sections to include | kind defaults and overrides in core tests; warnings panel in `ChaptersTab.test.tsx` | auto | open |
| 6 | Never synthesise unselected chapters | `convert.rs::unselected_chapters_are_never_sent_to_the_speech_engine` (ignored; needs FFmpeg) and `crates/jobs/tests/engine.rs` | auto | open |
| 7 | Preview cleaned text before TTS | one `PreparedText` path (ADR-021); `PreviewTab.test.tsx`; `n2a text` | auto, cli | open |
| 8 | Managed or custom Piper | `n2a runtime use`, refusal of a non-Piper binary (`speech_pipeline.rs`); `Voice.test.tsx`, `Setup.test.tsx`. The managed download has never run against the real release | auto; download **manual** | open |
| 9 | Browse voices, hear a sample, adjust supported settings | `Voice.test.tsx`; `n2a voices`, `n2a synth` with fake-piper. A real sample **manual** | auto | open |
| 10 | Test the actual selected settings | `test_section` path shares the job pipeline; `speech_pipeline.rs` | auto; listen **manual** | open |
| 11 | Sequential MP3 files with progress | `engine.rs`, `convert.rs` (ignored; needs FFmpeg); `QueuePage.test.tsx`; 3,000-section engine test | auto | open |
| 12 | A failed chapter is recorded and the book continues | `convert.rs::a_failing_chapter_does_not_stop_the_book` | auto | open |
| 13 | Retry failed chapters | `engine.rs` retry tests; `QueuePage.test.tsx` | auto | open |
| 14 | Pause, resume, cancel | `engine.rs`; `convert.rs::ctrl_c_pauses_and_running_again_continues`; `QueuePage.test.tsx` | auto | open |
| 15 | Finished files survive cancel, restart and recoverable errors | `recovery.rs`; `convert.rs` kill -9 test, missing-engine test, read-only folder test, disk-full unit test | auto | open |
| 16 | Resume without regenerating finished chapters | `convert.rs::kill_nine_during_a_chapter_then_run_again_resumes_without_regenerating` | auto | open |
| 17 | M4B with chapter markers and titles | `convert.rs::m4b_has_one_chapter_per_title_in_order_...` against real FFmpeg; `crates/audio` m4b unit tests | auto | open |
| 18 | MP3s remain if M4B assembly fails | same test (damaged input) and `ffmpeg_killed_during_the_m4b_build_...` | auto | open |
| 19 | Books, settings, maps and job state persist | `crates/store` tests; `choices_are_remembered_across_restarts` | auto | open |
| 20 | Runs on Windows and Linux | Linux builds and tests green. Windows has not been built or run (R4); CI runs `pnpm check` on both | Linux auto; Windows **open** | open |

## Not yet demonstrated

- Everything under "manual": a person has to run `pnpm dev` and walk the flows. Light and dark
  screenshots for the U tasks are also still owed.
- A listening check of real Piper output (ADR-005) and a real managed Piper/FFmpeg/voice download.
- All of Windows (R4).
- The multi-hour soak with real Piper.
