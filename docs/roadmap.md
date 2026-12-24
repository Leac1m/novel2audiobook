# Product Roadmap

## EPUB-to-Audiobook Desktop Application

**Status:** Proposed implementation sequence based on the confirmed PRD\
**Version:** 1.0\
**Date:** 7 December 2026\
**Platforms:** Windows and Linux

> **Execution note (2026-12-07):** this roadmap is put into practice by
> `plan.md`, which breaks M0–M7 into session-sized tasks with dependencies
> and status. Track progress there, not in the checkboxes below. The stack
> is decided: Tauri 2 + React/TS + Rust core (ADR-001), so read the
> "implementation note" under M0 as historical.

------------------------------------------------------------------------

## 1. Roadmap principles

1.  Build a reliable end-to-end vertical slice before polishing every
    screen.
2.  Validate EPUB chapter mapping early; it is one of the product's
    highest-risk areas.
3.  Keep the converter independent from the webnovel scraper.
4.  Implement Piper behind an engine interface rather than scattering
    Piper-specific logic throughout the app.
5.  Save and validate each chapter independently so long conversions can
    recover.
6.  Treat MP3 chapter files as durable outputs; M4B is a later assembly
    step.
7.  Test Windows and Linux packaging before the project becomes too
    dependent on one platform.
8.  Avoid building a word processor, cloud service, or other unrequested
    scope.

## 2. Milestones at a glance

  -----------------------------------------------------------------------
  Milestone               Focus                   Exit condition
  ----------------------- ----------------------- -----------------------
  M0                      Technical validation    High-risk dependencies
                          and architecture        and packaging approach
                                                  validated

  M1                      Desktop foundation and  App launches on
                          persistent projects     Windows/Linux and can
                                                  create/reopen a project

  M2                      EPUB inspection and     EPUB can be imported,
                          chapter mapping         reviewed, corrected,
                                                  and saved

  M3                      Text extraction and     Selected chapter text
                          preview                 is cleanly extracted
                                                  and previewable

  M4                      Piper integration and   Managed/custom Piper
                          voice setup             can synthesize a test
                                                  successfully

  M5                      Reliable chapter        Sequential MP3
                          conversion              generation, progress,
                                                  failures, retry,
                                                  pause/resume/cancel

  M6                      M4B assembly and        Completed chapters can
                          metadata                be assembled into a
                                                  titled, chapterized M4B

  M7                      Hardening and release   Windows/Linux release
                          packaging               candidates pass
                                                  acceptance tests
  -----------------------------------------------------------------------

Milestones should be considered capability gates, not fixed calendar
estimates. Actual duration depends on technical validation, EPUB edge
cases, packaging, and available development time.

------------------------------------------------------------------------

## 3. Detailed milestones

### M0 --- Technical validation and architecture

**Goal:** Reduce the biggest technical risks before building the full
UI.

Tasks: - \[ \] Choose and document the desktop framework and
frontend/backend process model. - \[ \] Build a minimal proof of concept
that launches on Windows and Linux. - \[ \] Validate how the local
processing worker will communicate with the desktop UI. - \[ \] Test
EPUB parsing against representative EPUB 2 and EPUB 3 files. - \[ \]
Test spine, manifest, navigation/NCX, XHTML, and reading-order
resolution. - \[ \] Test Piper invocation on both operating systems. -
\[ \] Validate managed versus custom Piper runtime discovery. - \[ \]
Validate voice model discovery and sample synthesis. - \[ \] Test
FFmpeg/FFprobe availability and M4B chapter metadata support. - \[ \]
Review licensing and redistribution requirements for Piper
binaries/models and FFmpeg. - \[ \] Define project manifest and
persistent job-state schema. - \[ \] Create a small EPUB test corpus,
including malformed and unusual structures.

**Exit criteria:** - A documented technical architecture exists. - A
small EPUB can be parsed and its spine/navigation relationships
inspected. - Piper can synthesize a short sample on both target
platforms, or platform-specific blockers are documented. - A short audio
file can be inspected and an M4B proof of concept with chapter markers
is produced. - Packaging and dependency-distribution risks are
understood.

**Implementation note:** A candidate stack is Tauri 2 +
React/TypeScript + a packaged Python worker, SQLite, an EPUB parsing
library, Piper, and FFmpeg. This is a proposal to validate, not a
confirmed technology selection.

### M1 --- Desktop foundation and persistent projects

**Goal:** Establish the app shell, library, project lifecycle, and
persistence.

Tasks: - \[ \] Create the desktop application shell and navigation. - \[
\] Establish frontend/backend communication and typed request/response
contracts. - \[ \] Implement application settings storage. - \[ \]
Implement SQLite persistence for library/project/job records. - \[ \]
Define project manifest versioning and migration strategy. - \[ \]
Implement EPUB file import and basic validation. - \[ \] Display
detected title, author and available cover/metadata. - \[ \] Add
persistent Library view. - \[ \] Implement project open/reopen/remove
behavior. - \[ \] Implement output directory selection. - \[ \] Remember
output directory and basic user preferences. - \[ \] Add structured
logging and diagnostic identifiers.

**Exit criteria:** - User can import an EPUB, see its basic metadata,
and find it in the Library after restarting the app. - Invalid or
unsupported files produce understandable errors. - Project data is
stored predictably and can be reopened.

### M2 --- EPUB inspection and chapter mapping

**Goal:** Build a trustworthy, reviewable model of the book's structure.

Tasks: - \[ \] Parse EPUB container and package documents. - \[ \] Parse
manifest and spine in reading order. - \[ \] Parse EPUB 3 navigation and
EPUB 2 NCX where available. - \[ \] Resolve TOC links to actual content
documents and fragment targets. - \[ \] Inspect XHTML headings and
structural cues for chapter candidates. - \[ \] Build a chapter/section
detection pipeline that combines navigation and content evidence. - \[
\] Represent front matter, prologues, chapters, epilogues, author notes,
bonus content, and unknown sections where detectable. - \[ \] Build a
chapter review interface. - \[ \] Allow editing displayed title and
chapter number. - \[ \] Allow reordering chapters. - \[ \] Allow
correcting chapter boundaries/content ranges. - \[ \] Support
all/range/individual/multiple chapter selection. - \[ \] Allow
inclusion/exclusion of detected non-chapter sections. - \[ \] Save the
corrected chapter map to the project. - \[ \] Add warnings for
ambiguous, duplicated, empty, or suspicious mappings.

**Critical test cases:** - EPUB filenames that do not correspond to
displayed chapter numbers. - A TOC that links to fragments within one
XHTML file. - One chapter spanning multiple content files. - Multiple
chapters contained in one XHTML file. - Missing or incomplete TOC. -
EPUB with front matter and bonus material. - Non-contiguous chapter
numbering. - Duplicate chapter titles. - Navigation entries that do not
represent chapters.

**Exit criteria:** - User can inspect the proposed chapter structure,
correct it, choose sections, and save the mapping. - Reopening the
project restores the corrected structure and selection. - The app uses
corrected chapter mapping rather than filenames or assumed numbering.

### M3 --- Text extraction and preview

**Goal:** Produce accurate, clean chapter text without changing the
novel's wording.

Tasks: - \[ \] Extract text from the mapped XHTML content ranges. - \[
\] Remove markup, scripts, styles, navigation, TOC blocks, and
irrelevant page furniture. - \[ \] Normalize whitespace and spacing
around punctuation conservatively. - \[ \] Preserve paragraph breaks and
meaningful text structure. - \[ \] Avoid accidental duplication when
content documents or TOC targets overlap. - \[ \] Build a per-chapter
text preview. - \[ \] Add extraction warnings for empty, very short, or
suspicious output. - \[ \] Add test fixtures with expected extracted
text. - \[ \] Ensure preview reflects exactly the text passed to TTS.

**Exit criteria:** - User can select a chapter and inspect its cleaned
text. - Text extraction handles the test corpus without silently
dropping meaningful narrative content. - The app does not provide a full
word processor or editing workflow in this milestone.

### M4 --- Piper integration and voice setup

**Goal:** Make TTS configuration understandable and generate a valid
sample.

Tasks: - \[ \] Define the TTS engine interface and capability model. -
\[ \] Implement Piper adapter. - \[ \] Implement managed Piper runtime
setup. - \[ \] Implement custom Piper executable/model-directory
configuration. - \[ \] Add runtime and model validation/diagnostics. -
\[ \] Implement voice catalog search. - \[ \] Add language filters and
model descriptions/metadata. - \[ \] Implement managed voice download,
install, and removal. - \[ \] Support compatible external voice
models. - \[ \] Add voice sample playback. - \[ \] Implement speed
control. - \[ \] Implement volume/pitch only where supported. - \[ \]
Remember last-used voice and settings. - \[ \] Implement one-chapter
test generation using selected voice/settings. - \[ \] Ensure
unsupported controls are hidden or clearly disabled with explanation.

**Exit criteria:** - User can configure managed or custom Piper. - User
can choose a voice, hear a sample, and generate a test from a selected
chapter using the configured settings. - Runtime/model errors are
actionable.

### M5 --- Reliable chapter conversion and job manager

**Goal:** Convert selected chapters into durable MP3 files and recover
safely from interruptions.

Tasks: - \[ \] Define job and chapter state machines. - \[ \] Implement
sequential chapter processing. - \[ \] Generate one chapter at a time. -
\[ \] Save each completed chapter immediately. - \[ \] Use temporary
files and validation before marking output complete. - \[ \] Implement
MP3 encoding using the selected balanced-quality defaults. - \[ \]
Display current chapter, completed/total count, and percentage. - \[ \]
Capture per-chapter duration and estimate remaining time when
meaningful. - \[ \] Implement automatic continuation after chapter-level
failures. - \[ \] Record failure reason and diagnostic context. - \[ \]
Implement failed-chapter list. - \[ \] Implement retry of individual
failed chapters. - \[ \] Implement pause and resume. - \[ \] Implement
cancellation that preserves completed audio. - \[ \] Persist progress
after every chapter/state transition. - \[ \] Implement restart recovery
and reconciliation between manifest/database and files on disk. - \[ \]
Implement sequential multi-book queue. - \[ \] Add safeguards against
overwriting valid output. - \[ \] Test long-running jobs and simulated
interruptions.

**Exit criteria:** - A selected chapter range can be converted into
individual MP3 files. - Progress is accurate and persisted. - A failed
chapter does not stop later chapters. - Failed chapters can be
retried. - Pause/resume/cancel work as specified. - Restarting the app
does not cause completed chapters to be regenerated. - Multiple books
are queued and processed sequentially.

### M6 --- M4B assembly and audiobook metadata

**Goal:** Turn completed chapter files into a navigable audiobook.

Tasks: - \[ \] Define the M4B encoding/profile strategy. - \[ \] Build
ordered chapter input from the corrected chapter map. - \[ \] Assemble
MP3 chapter audio into M4B using the chosen audio pipeline. - \[ \]
Write chapter markers and meaningful chapter titles. - \[ \] Apply
available book metadata and extracted cover where supported. - \[ \]
Validate duration, chapter count, ordering, and playback
compatibility. - \[ \] Preserve MP3 files if M4B assembly fails. - \[ \]
Allow M4B assembly to be retried without re-running TTS. - \[ \] Ensure
filenames use displayed/corrected chapter titles with safe numbering and
collision handling.

**Exit criteria:** - A completed conversion can produce an M4B with
chapter markers/titles in the correct order. - Individual MP3 files
remain intact after M4B assembly failure. - M4B assembly can be repeated
from existing chapter audio without re-synthesizing.

### M7 --- Hardening, cross-platform testing, and release

**Goal:** Deliver a reliable Windows/Linux desktop application.

Tasks: - \[ \] Run end-to-end tests using the EPUB test corpus. - \[ \]
Test large books and long conversion sessions. - \[ \] Test unusual
chapter mappings and manual corrections. - \[ \] Test malformed EPUB
handling and archive path safety. - \[ \] Test disk-full and permission
errors. - \[ \] Test missing Piper executable/model files. - \[ \] Test
interrupted TTS and interrupted M4B assembly. - \[ \] Test application
restart during queued and active jobs. - \[ \] Test Windows and Linux
path/filename behavior. - \[ \] Verify packaging of required runtimes
and dependencies. - \[ \] Review licenses and third-party notices. - \[
\] Add first-run setup guidance and troubleshooting. - \[ \] Add
user-facing logs/diagnostics access. - \[ \] Prepare versioned
installers/packages for both platforms. - \[ \] Complete PRD acceptance
checklist.

**Exit criteria:** - The V1 acceptance criteria in `PRD.md` pass on
supported Windows and Linux environments. - Known limitations are
documented. - A user can install the app, import an EPUB, configure TTS,
convert a book, recover from chapter failures, and produce an M4B.

------------------------------------------------------------------------

## 4. Suggested implementation order

The following order minimizes the risk of building a polished interface
around an unreliable processing core:

1.  EPUB parsing and chapter mapping proof of concept.
2.  Correctable chapter model and project persistence.
3.  Text extraction and preview.
4.  Piper proof of concept and TTS abstraction.
5.  One-chapter test generation.
6.  Sequential MP3 conversion.
7.  Job persistence, recovery, retries, and controls.
8.  M4B assembly and metadata.
9.  Full UI polish and onboarding.
10. Windows/Linux packaging and release hardening.

A basic desktop shell can be created early, but the chapter parser and
audio pipeline should be validated before committing to detailed UI
behavior.

## 5. Testing strategy

### 5.1 EPUB test corpus

Maintain a small, version-controlled collection of test EPUBs (respect
copyright and redistribution permissions) or generated fixtures that
cover:

-   EPUB 2 and EPUB 3.
-   Complete, incomplete, and missing TOC/navigation.
-   Mismatched filenames and displayed chapter numbering.
-   Fragment-based chapter links.
-   Multiple chapters in one XHTML document.
-   One chapter spanning multiple XHTML documents.
-   Front matter, prologue, epilogue, author notes, and bonus chapters.
-   Duplicate titles and non-contiguous numbering.
-   Empty and malformed XHTML.
-   Very long chapters and unusual paragraph formatting.

### 5.2 Unit tests

-   EPUB path and manifest resolution.
-   Spine reading-order resolution.
-   Navigation/TOC target resolution.
-   Chapter boundary detection.
-   Manual correction persistence.
-   Selection resolution (all, range, individual, mixed).
-   Non-chapter section inclusion.
-   Text cleanup and paragraph preservation.
-   Filename sanitization and collision handling.
-   Job state transitions.
-   Resume/retry decisions.
-   M4B chapter metadata generation.

### 5.3 Integration tests

-   EPUB import → chapter mapping → preview.
-   Piper setup → voice selection → sample generation.
-   Selected chapter → MP3 output.
-   Multi-chapter conversion with one simulated failure.
-   Retry failed chapter without regenerating successful chapters.
-   Pause/resume/cancel.
-   Application restart and recovery.
-   MP3 set → M4B assembly.
-   M4B failure while MP3 files remain intact.

### 5.4 Manual acceptance tests

Run the same core workflow on Windows and Linux: - Import an EPUB. -
Correct at least one detected chapter. - Select a non-default chapter
range and an individual chapter. - Exclude or include a detected
non-chapter section. - Preview text. - Generate and listen to a test. -
Convert the selection. - Simulate or induce one chapter failure. -
Confirm automatic continuation and retry. - Pause, resume, and cancel a
job. - Restart and confirm recovery. - Assemble M4B and inspect chapter
navigation.

## 6. Release strategy

### Internal alpha

-   EPUB import and chapter mapping.
-   Text preview.
-   Piper sample generation.
-   Basic MP3 chapter generation.
-   Used to validate core architecture and real-world EPUB behavior.

### Feature-complete beta

-   Persistent library and queue.
-   Managed/custom Piper.
-   Manual chapter correction and flexible selection.
-   Robust recovery, pause/resume/cancel, and retry.
-   M4B assembly and chapter markers.
-   Windows/Linux packaging for practical testing.

### V1 release

-   All P0 requirements and acceptance criteria satisfied.
-   Known issues documented.
-   Setup, troubleshooting, and user guidance available.
-   No scraper dependency.

## 7. Definition of done for a feature

A feature is not complete merely because the happy path works. It should
include: - Clear user-facing behavior. - Input validation and
understandable error handling. - Persistence where the feature affects
project state. - Tests for normal, edge, and failure cases. -
Logging/diagnostic context where relevant. - Windows/Linux compatibility
when platform-specific behavior is involved. - Documentation for
configuration and known limitations.

## 8. Post-V1 opportunities

These are intentionally outside the V1 critical path:

-   Integrate the user's webnovel-scraper fork as an additional content
    acquisition source.
-   Add more TTS engines through the existing engine interface.
-   Add DOCX export of extracted chapter text.
-   Add optional manual cover and audiobook metadata editing.
-   Add configurable queue ordering and queue-stop behavior if not
    included in V1.
-   Add more advanced audio processing or quality presets.
-   Add text substitution rules beyond pronunciation. (Per-book
    pronunciation lists moved into V1 on 2026-12-19: PRD §6.4a, ADR-024.)
-   Add optional concurrency after profiling and ensuring resource
    stability.
-   Add portable project export/import or backup tools.

------------------------------------------------------------------------

## Appendix A: Confirmed scope reminders

-   V1 is an independent EPUB-to-audiobook converter.
-   Future scraper integration is an architectural consideration, not a
    V1 dependency.
-   The user's scraper is their fork; the user personally implemented
    its chapter-range feature.
-   No full word processor or Word editing round-trip in V1.
-   Text preview is required.
-   Chapter selection supports all, range, and individual/multiple
    selections.
-   Chapter detection can be manually corrected.
-   Non-chapter sections are detected and user-selectable.
-   Piper supports both managed and custom installation modes.
-   Conversion is sequential.
-   Chapter failures are recorded and processing continues
    automatically.
-   Confirmed job controls: pause, resume, cancel current job, retry
    failed chapters.
-   Output includes individual MP3s and a consolidated M4B.
-   Preserve MP3s if M4B assembly fails.
