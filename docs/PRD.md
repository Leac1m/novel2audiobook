# Product Requirements Document (PRD)

## EPUB-to-Audiobook Desktop Application

**Status:** Requirements baseline --- ready for technical design and
implementation planning\
**Version:** 1.0\
**Date:** 7 December 2026\
**Target platforms:** Windows and Linux\
**Initial audience:** Personal-first, public-ready\
**Product direction:** Independent EPUB converter, architected for
future scraper integration

------------------------------------------------------------------------

## 1. Product summary

Build a desktop application that converts EPUB novels into audiobooks
using text-to-speech (TTS). The application must inspect EPUB structure,
identify and map chapters accurately, let users review and correct that
mapping, prepare clean chapter text, generate audio chapter by chapter,
and assemble the results into a navigable M4B audiobook.

The first release is a standalone converter. It must not depend on the
existing webnovel scraper, but its architecture should make it possible
to add the scraper as an acquisition/input source in a later release.

The application is intended to solve a practical personal workflow first
while maintaining sound architecture, packaging, and usability so it can
be distributed to other users later. Avoid premature complexity and
features that are not needed for the first useful release.

## 2. Problem and opportunity

Many novels do not have official audiobook editions. Users may have EPUB
copies and want to listen to them instead of reading them. Existing
manual workflows can involve extracting text, cleaning it, splitting it
into chapters, running TTS, managing hundreds of audio files, and
combining those files into an audiobook.

This application should make that process reliable and repeatable,
particularly for long novels with hundreds or thousands of chapters.

## 3. Goals

1.  Convert a valid EPUB into separate audio files for selected
    chapters.
2.  Produce a consolidated M4B audiobook with meaningful chapter markers
    and titles.
3.  Correctly identify chapter content and displayed titles even when
    EPUB filenames, spine order, TOC entries, and visible chapter
    numbering differ.
4.  Give users control over chapter selection and non-chapter sections.
5.  Provide a text preview so extraction and cleanup problems can be
    caught before TTS.
6.  Support Piper as the initial TTS engine through a modular backend
    interface.
7.  Support both app-managed Piper installations and existing custom
    Piper installations.
8.  Make long conversions resilient: preserve completed work, continue
    after individual chapter failures, and support retry/resume.
9.  Support a persistent library and sequential queue of books.
10. Run on Windows and Linux.

## 4. Non-goals for V1

-   Building a full word processor or rich text editor.
-   Requiring or integrating the existing webnovel scraper.
-   Scraping or downloading novels from websites.
-   Cloud synchronization or account-based services.
-   Concurrent chapter synthesis as a default; initial processing is
    sequential.
-   Supporting every possible TTS engine at launch. Piper is the first
    engine; the interface should allow future engines.
-   Automatically rewriting, summarizing, or paraphrasing novel content.
-   Guaranteeing that every EPUB can be parsed perfectly without user
    review.

## 5. Target user and primary workflow

### Primary user

A person who has an EPUB novel and wants to create a listenable
audiobook, including novels that do not have official audiobook
editions.

### Main workflow

1.  Import an EPUB into the application.
2.  Inspect the book's metadata, cover, reading order, TOC, and content
    documents.
3.  Detect chapters and other sections.
4.  Review and manually correct detected chapter titles, numbering,
    order, and boundaries.
5.  Choose which chapters and non-chapter sections to include.
6.  Preview extracted and cleaned chapter text.
7.  Select a TTS engine, voice, and supported speech settings.
8.  Generate a short test from one selected chapter and listen to it.
9.  Add the book to the conversion queue and generate chapter audio
    sequentially.
10. Review and retry any failed chapters.
11. Assemble the generated chapter files into an M4B with chapter titles
    and markers.
12. Access the completed audiobook and retained chapter files from the
    library/output folder.

## 6. Functional requirements

Priority definitions: - **P0:** Required for a usable first release. -
**P1:** Important; implement in the first release if feasible after
P0. - **P2:** Later enhancement.

### 6.1 Library and EPUB import

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  LIB-01                  P0                      Allow the user to
                                                  import an EPUB from the
                                                  local filesystem.

  LIB-02                  P0                      Display detected book
                                                  title and available
                                                  metadata after import.

  LIB-03                  P0                      Automatically extract
                                                  the EPUB cover and
                                                  metadata where
                                                  available.

  LIB-04                  P0                      Persist imported books
                                                  and project history
                                                  until the user removes
                                                  them.

  LIB-05                  P0                      Allow the user to
                                                  choose an output
                                                  directory.

  LIB-06                  P1                      Remember the last-used
                                                  output directory and
                                                  relevant conversion
                                                  preferences.

  LIB-07                  P1                      Detect duplicate
                                                  imports and avoid
                                                  silently overwriting
                                                  existing project data.
  -----------------------------------------------------------------------

Automatic cover and metadata extraction is the confirmed V1 direction.
Manual metadata editing/replacement is not yet a confirmed requirement.

### 6.2 EPUB analysis and chapter detection

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  EPUB-01                 P0                      Parse EPUB container
                                                  metadata, package
                                                  document, manifest,
                                                  spine, navigation
                                                  document/NCX where
                                                  present, and XHTML
                                                  content.

  EPUB-02                 P0                      Use EPUB reading order
                                                  and document
                                                  relationships rather
                                                  than assuming filenames
                                                  represent chapter
                                                  numbers.

  EPUB-03                 P0                      Detect chapter
                                                  boundaries and
                                                  displayed chapter
                                                  titles using available
                                                  TOC/navigation
                                                  information and content
                                                  structure.

  EPUB-04                 P0                      Present detected
                                                  chapters for user
                                                  review before
                                                  conversion.

  EPUB-05                 P0                      Allow manual correction
                                                  of chapter titles,
                                                  numbering, ordering,
                                                  and boundaries.

  EPUB-06                 P0                      Maintain a reliable
                                                  mapping between each
                                                  displayed chapter and
                                                  its source content
                                                  range.

  EPUB-07                 P0                      Detect non-chapter
                                                  sections where
                                                  possible, including
                                                  front matter,
                                                  prologues, epilogues,
                                                  acknowledgements,
                                                  author notes, and bonus
                                                  content.

  EPUB-08                 P0                      Let the user choose
                                                  which detected
                                                  non-chapter sections to
                                                  include.

  EPUB-09                 P1                      Warn about ambiguous,
                                                  empty, duplicated, or
                                                  suspicious chapter
                                                  mappings.

  EPUB-10                 P1                      Preserve a
                                                  user-corrected chapter
                                                  map in the project so
                                                  it survives restarts.
  -----------------------------------------------------------------------

**Important edge case:** An EPUB may contain hundreds of XHTML files
whose internal filenames do not correspond to the displayed chapter
numbers. For example, source files may represent Chapter 1 and Chapters
11--350, while the filename sequence is unrelated to the visible chapter
numbering. The application must not infer user-facing chapter titles or
numbers from filenames alone.

The parser should preserve source provenance for each chapter: source
document(s), relevant content boundaries, detected title, displayed
number, reading-order position, and any user corrections.

### 6.3 Chapter selection

  -----------------------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------------------
  CH-01                   P0                      Support selecting all detected
                                                  chapters.

  CH-02                   P0                      Support selecting a continuous
                                                  chapter range.

  CH-03                   P0                      Support selecting individual
                                                  chapters and arbitrary multiple
                                                  selections.

  CH-04                   P0                      Display the selected range clearly,
                                                  e.g. `Chapter 351 → Chapter 500`.

  CH-05                   P0                      Ensure that no chapter outside the
                                                  user's selection is sent to TTS.

  CH-06                   P0                      Allow the user to include or
                                                  exclude detected non-chapter
                                                  sections.

  CH-07                   P1                      Make it easy to select all, clear
                                                  selection, and invert selection.
  -----------------------------------------------------------------------------------

Chapter selection must operate on the corrected chapter model, not on
raw filenames or assumed numeric sequences. If chapter numbering is
non-contiguous, the UI must make that clear.

### 6.4 Text extraction, cleanup, and preview

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  TXT-01                  P0                      Extract actual readable
                                                  text from the selected
                                                  EPUB content.

  TXT-02                  P0                      Remove HTML markup,
                                                  scripts, styles,
                                                  navigation elements,
                                                  TOC content, and
                                                  irrelevant
                                                  headers/footers where
                                                  identifiable.

  TXT-03                  P0                      Clean excessive
                                                  whitespace and spacing
                                                  around punctuation
                                                  without changing the
                                                  novel's wording
                                                  unnecessarily.

  TXT-04                  P0                      Preserve meaningful
                                                  paragraph breaks.

  TXT-05                  P0                      Preview cleaned text
                                                  per chapter before
                                                  conversion.

  TXT-06                  P0                      Allow the user to
                                                  inspect chapter text
                                                  without providing a
                                                  full editing interface.

  TXT-07                  P1                      Surface extraction
                                                  warnings, such as a
                                                  chapter that is
                                                  unexpectedly short or
                                                  empty.

  TXT-08                  P2                      Consider DOCX text
                                                  export in a later
                                                  release.
  -----------------------------------------------------------------------

**Confirmed workflow:** preview only in V1. The user does not want a
built-in word processor or an external Word editing round-trip in the
initial release. DOCX is the preferred export format if export is added
later, but export is not part of the confirmed V1 workflow.

Text cleanup must be conservative. Do not paraphrase, summarize,
silently omit narrative text, or otherwise alter the author's wording.
Cleanup should be deterministic and inspectable.

### 6.4a Pronunciation

*Added 2026-12-19 (ADR-024, user-confirmed).* Many target novels are
translations with romanised Chinese names, which English voices read as
English words. The user can control how names are spoken without changing
the book's text.

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  PRON-01                 P1                      Keep a pronunciation
                                                  list per book: a written
                                                  form and the spelling
                                                  the voice reads instead.

  PRON-02                 P1                      Suggest entries
                                                  automatically on import
                                                  for the book's Chinese
                                                  (pinyin) names, most
                                                  used first. Suggestions
                                                  apply by default.

  PRON-03                 P1                      Let the user edit,
                                                  ignore, add and remove
                                                  entries, and hear an
                                                  entry spoken with the
                                                  book's voice.

  PRON-04                 P1                      Never change the book's
                                                  text: the preview shows
                                                  the author's wording
                                                  and marks the names the
                                                  list changes.

  PRON-05                 P1                      Flag finished chapters
                                                  whose spoken text a
                                                  change affects as out of
                                                  date; never remake them
                                                  automatically.
  -----------------------------------------------------------------------

### 6.5 TTS engine and Piper management

  ----------------------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- ----------------------------------
  TTS-01                  P0                      Define a modular TTS engine
                                                  interface so the application is
                                                  not tightly coupled to Piper.

  TTS-02                  P0                      Implement Piper as the initial TTS
                                                  backend.

  TTS-03                  P0                      Support an app-managed Piper mode.

  TTS-04                  P0                      In managed mode, support Piper
                                                  installation/runtime setup and
                                                  voice
                                                  discovery/download/installation.

  TTS-05                  P0                      Support a custom Piper mode that
                                                  accepts an existing Piper
                                                  executable and voice-model
                                                  directory.

  TTS-06                  P0                      Use the same internal TTS
                                                  interface for managed and custom
                                                  Piper modes.

  TTS-07                  P0                      Provide a searchable voice
                                                  catalog.

  TTS-08                  P0                      Provide language filters and
                                                  useful voice/model information.

  TTS-09                  P0                      Allow managed voices to be
                                                  downloaded, installed, and
                                                  removed.

  TTS-10                  P0                      Support externally installed voice
                                                  models where compatible.

  TTS-11                  P0                      Allow users to play a voice sample
                                                  before conversion.

  TTS-12                  P1                      Detect missing or incompatible
                                                  runtime/model files and explain
                                                  the problem.
  ----------------------------------------------------------------------------------

The application should not assume that all users have Piper installed.
Managed mode should provide a guided path, while custom mode should
avoid interfering with an existing installation.

### 6.6 Speech controls and test generation

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  VOICE-01                P0                      Provide a TTS voice
                                                  selector.

  VOICE-02                P0                      Provide speech speed
                                                  control.

  VOICE-03                P0                      Provide volume and
                                                  pitch controls where
                                                  supported by the
                                                  selected engine/voice.

  VOICE-04                P0                      Make controls
                                                  capability-aware;
                                                  unsupported settings
                                                  must not appear as
                                                  functional controls.

  VOICE-05                P0                      Remember the last-used
                                                  voice and speech
                                                  settings.

  VOICE-06                P0                      Generate a test using
                                                  the actual selected
                                                  voice and settings.

  VOICE-07                P0                      Limit test generation
                                                  to one selected chapter
                                                  or an explicitly
                                                  selected sample from
                                                  it.

  VOICE-08                P0                      Allow the user to
                                                  listen to the test
                                                  before starting the
                                                  full job.
  -----------------------------------------------------------------------

The test is intended to validate pronunciation, voice choice, and speed
before the user commits to a long conversion.

### 6.7 Audio generation and job management

  --------------------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- --------------------------------
  JOB-01                  P0                      Generate one chapter at a time,
                                                  sequentially, in the initial
                                                  release.

  JOB-02                  P0                      Save each chapter's audio as
                                                  soon as that chapter completes.

  JOB-03                  P0                      Show current chapter and overall
                                                  progress,
                                                  e.g. `Chapter 37/150 — 24.7%`.

  JOB-04                  P1                      Estimate remaining time when
                                                  reliable timing data is
                                                  available.

  JOB-05                  P0                      Continue to the next chapter
                                                  when an individual chapter
                                                  fails.

  JOB-06                  P0                      Record the failed chapter and a
                                                  useful error reason.

  JOB-07                  P0                      Preserve all successfully
                                                  generated chapter audio after
                                                  failure or interruption.

  JOB-08                  P0                      Provide a failed-chapter list
                                                  and individual retry.

  JOB-09                  P0                      Resume from the next unfinished
                                                  chapter without regenerating
                                                  completed chapters.

  JOB-10                  P0                      Persist job state so it survives
                                                  application restart.

  JOB-11                  P0                      Support pausing and resuming
                                                  conversion.

  JOB-12                  P0                      Support cancelling the current
                                                  job without deleting completed
                                                  audio.

  JOB-13                  P1                      Support stopping the queue after
                                                  the current book.

  JOB-14                  P1                      Support reordering queued books.

  JOB-15                  P0                      Log job events and errors with
                                                  enough context to diagnose
                                                  failures.
  --------------------------------------------------------------------------------

**Confirmed failure policy:** continue automatically. A failed chapter
is recorded and the next chapter is processed. Users can retry failed
chapters later.

**Confirmed job controls:** pause, resume, cancel the current job, and
retry failed chapters.

The user confirmed the four controls above. Queue stopping, queue
reordering, and a configurable shutdown prompt were offered but were not
explicitly confirmed; treat them as future or open-scope items rather
than V1 commitments.

### 6.8 Queue

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  QUEUE-01                P0                      Allow multiple books to
                                                  be added to a
                                                  conversion queue.

  QUEUE-02                P0                      Process queued books
                                                  sequentially.

  QUEUE-03                P0                      Display queue order and
                                                  each book's status.

  QUEUE-04                P0                      Keep a book's progress
                                                  and recovery state
                                                  independent of other
                                                  books.
  -----------------------------------------------------------------------

A failure in one chapter must not corrupt the queue or prevent later
chapters in that book from being processed. A book-level fatal error may
require the application to mark that book as blocked and continue
according to a clearly defined queue policy; exact policy needs
technical design.

### 6.9 Audio output and M4B assembly

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  OUT-01                  P0                      Produce individual MP3
                                                  files for generated
                                                  chapters.

  OUT-02                  P0                      Produce a consolidated
                                                  M4B audiobook from
                                                  completed chapter
                                                  audio.

  OUT-03                  P0                      Add M4B chapter
                                                  markers.

  OUT-04                  P0                      Use meaningful chapter
                                                  titles in M4B
                                                  metadata/markers, not
                                                  generic chapter numbers
                                                  where titles are
                                                  available.

  OUT-05                  P0                      Retain individual MP3
                                                  files if M4B assembly
                                                  fails.

  OUT-06                  P0                      Allow the user to
                                                  choose the output
                                                  directory.

  OUT-07                  P0                      Use actual
                                                  displayed/corrected
                                                  chapter titles for
                                                  filenames rather than
                                                  EPUB internal
                                                  filenames.

  OUT-08                  P0                      Sanitize filenames for
                                                  the target operating
                                                  system while retaining
                                                  readable titles.

  OUT-09                  P0                      Avoid filename
                                                  collisions when titles
                                                  repeat.

  OUT-10                  P0                      Remember the last-used
                                                  output directory.

  OUT-11                  P0                      Extract available cover
                                                  and book metadata for
                                                  audiobook metadata
                                                  where practical.
  -----------------------------------------------------------------------

**Confirmed output formats:** individual MP3 chapter files and a
consolidated M4B. If M4B assembly fails, the MP3 files must remain
available.

A proposed output layout (subject to final technical design):

``` text
Audiobooks/
└── <Book Title>/
    ├── <Book Title>.m4b
    ├── chapters/
    │   ├── 001 - <Displayed Chapter Title>.mp3
    │   └── 002 - <Displayed Chapter Title>.mp3
    ├── project.json
    └── logs/
        └── conversion.log
```

The persisted project manifest should be the source of truth for chapter
ordering, generated file locations, job state, settings, failures, and
retry/resume behavior.

### 6.10 Audio quality

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  QUALITY-01              P0                      Provide a balanced
                                                  default audio-quality
                                                  preset.

  QUALITY-02              P1                      Provide named presets
                                                  such as Standard, High,
                                                  and Custom.

  QUALITY-03              P1                      Allow advanced output
                                                  settings when supported
                                                  by the audio pipeline.
  -----------------------------------------------------------------------

**Confirmed direction:** balanced quality. The exact codec, bitrate,
sample rate, and preset definitions should be selected and documented
during technical design after testing Piper output and M4B
compatibility.

### 6.11 Settings and persistence

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  SET-01                  P0                      Persist imported
                                                  book/project history.

  SET-02                  P0                      Remember last-used
                                                  voice.

  SET-03                  P0                      Remember last-used
                                                  speech speed and other
                                                  supported speech
                                                  settings.

  SET-04                  P0                      Remember output format
                                                  preference.

  SET-05                  P0                      Remember output
                                                  directory.

  SET-06                  P0                      Persist corrected
                                                  chapter mapping and
                                                  selected chapters.

  SET-07                  P0                      Persist conversion
                                                  progress and
                                                  completed/failed
                                                  chapter states.
  -----------------------------------------------------------------------

### 6.12 Errors, diagnostics, and logs

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------
  ERR-01                  P0                      Display understandable
                                                  error messages.

  ERR-02                  P0                      Identify the affected
                                                  book and chapter when
                                                  applicable.

  ERR-03                  P0                      Include the reason or
                                                  actionable diagnostic
                                                  detail where available.

  ERR-04                  P0                      Maintain application
                                                  and conversion logs.

  ERR-05                  P1                      Provide a way to open
                                                  or export logs for
                                                  troubleshooting.

  ERR-06                  P0                      Distinguish recoverable
                                                  chapter errors from
                                                  fatal project/runtime
                                                  errors.
  -----------------------------------------------------------------------

### 6.13 App updates

*Added 2026-12-24 (ADR-025, user-requested).*

  -----------------------------------------------------------------------
  ID                      Priority                Requirement
  ----------------------- ----------------------- -----------------------

  UPD-01                  P1                      Tell the user when a
                                                  newer version has been
                                                  published, with what
                                                  changed.

  UPD-02                  P1                      Download and install it
                                                  from inside the app, and
                                                  only when the user asks.

  UPD-03                  P1                      Never install a package
                                                  that is not signed by
                                                  the project for exactly
                                                  that version.

  UPD-04                  P1                      Never interrupt a
                                                  conversion without the
                                                  user's agreement; keep
                                                  all finished work.

  UPD-05                  P1                      Let the user turn the
                                                  automatic check off.
  -----------------------------------------------------------------------

## 7. User experience and application areas

The full desktop interface should make the workflow understandable
without exposing implementation complexity.

Suggested primary areas:

1.  **Library** --- imported books, project status, and recent activity.
2.  **Book inspection** --- metadata, cover, detected structure, and
    chapter mapping.
3.  **Chapter selection** --- all/range/individual selection and
    non-chapter section inclusion.
4.  **Text preview** --- cleaned text for the selected chapter.
5.  **Voice studio** --- Piper mode, voice catalog, speech settings, and
    sample playback.
6.  **Conversion manager** --- queue, current progress,
    pause/resume/cancel, and failures.
7.  **Audiobook output** --- completed M4B, individual chapter files,
    and output location.
8.  **Settings** --- runtime configuration, managed/custom Piper,
    defaults, and diagnostics.

The UI should clearly distinguish: - detected values from user-corrected
values; - selected chapters from excluded chapters; - completed,
in-progress, failed, and pending chapters; - managed Piper resources
from custom installation paths.

## 8. Architecture requirements

### 8.1 Architectural principles

-   Keep the converter independent from the existing scraper in V1.
-   Use clear boundaries between UI, EPUB processing, chapter mapping,
    text preparation, TTS, audio processing, persistence, and job
    orchestration.
-   Make TTS engines replaceable through a stable interface.
-   Treat the chapter map and project manifest as durable data, not
    transient UI state.
-   Make chapter-level output atomic where practical: a
    partial/incomplete file must not be mistaken for a completed
    chapter.
-   Design for restart and recovery.
-   Avoid unnecessary microservices or cloud dependencies for a local
    desktop product.

### 8.2 Logical components

  -----------------------------------------------------------------------
  Component                           Responsibility
  ----------------------------------- -----------------------------------
  Desktop UI                          Library, import, inspection,
                                      selection, preview, voice setup,
                                      queue, progress, and settings

  Application/service layer           Coordinates user actions and domain
                                      workflows

  EPUB parser                         Reads EPUB metadata, manifest,
                                      spine, navigation, and XHTML

  Chapter detector                    Proposes chapter and section
                                      boundaries/titles

  Chapter editor/model                Stores detected and user-corrected
                                      chapter mapping

  Selection service                   Resolves all/range/individual
                                      selections and section inclusion

  Text extractor/cleaner              Extracts readable text and performs
                                      conservative cleanup

  TTS interface                       Common contract for synthesis
                                      engines

  Piper adapter                       Invokes managed or custom Piper
                                      runtime

  Voice catalog/manager               Discovers, downloads, installs, and
                                      removes managed voices

  Audio processor                     Validates, normalizes/encodes as
                                      configured, and prepares chapter
                                      audio

  M4B builder                         Concatenates/assembles audio and
                                      writes chapter metadata/markers

  Job orchestrator                    Queue, sequential execution,
                                      pause/resume/cancel, retries, and
                                      recovery

  Persistence layer                   Library, settings, chapter maps,
                                      manifests, jobs, and history

  Logging/diagnostics                 Structured errors and diagnostic
                                      logs
  -----------------------------------------------------------------------

### 8.3 Technology direction (superseded)

> **Resolved 2026-12-07:** the stack is Tauri 2 + React/TypeScript + a
> Rust core, with **no Python worker** (ADR-001). Managed Piper uses the
> legacy MIT binaries (ADR-002). See `architecture.md` and `decisions.md`.
> The original proposal is kept below for history.

A viable implementation candidate is:

-   **Desktop shell:** Tauri 2.
-   **Frontend:** React + TypeScript.
-   **UI styling/components:** Tailwind CSS and a component library such
    as shadcn/ui.
-   **Local processing layer:** Python service/worker, packaged with the
    desktop application.
-   **EPUB processing:** a maintained EPUB parsing library plus robust
    XML/HTML parsing (for example, EbookLib and lxml, subject to
    compatibility testing).
-   **TTS:** Piper behind an adapter interface.
-   **Audio tooling:** FFmpeg/FFprobe for encoding, inspection, and M4B
    assembly, subject to validating chapter metadata support.
-   **Persistence:** SQLite for structured project/job state;
    project-local manifest for portable recovery metadata where
    appropriate.

This is a recommended starting point, not a settled technology choice.
Before implementation, validate Windows/Linux packaging, Python runtime
distribution, Piper binary/model licensing and distribution, FFmpeg
availability/licensing implications, and communication between the UI
and worker.

### 8.4 Future scraper integration

The existing webnovel scraper is the user's fork, and the user
personally implemented its chapter-range feature. It is not a V1
dependency.

Future integration should treat the scraper as an additional content
acquisition/input provider. It should pass a normalized book/chapter
representation into the converter pipeline rather than coupling the TTS
and audio subsystems to scraper internals.

The standalone EPUB import path must remain fully functional if the
scraper is unavailable.

## 9. Reliability, data integrity, and recovery

1.  A chapter is complete only after synthesis and output validation
    succeed.
2.  Write to a temporary output file and promote it to the final
    filename only after successful validation, where practical.
3.  Persist completion state after each chapter.
4.  On restart, reconcile the project manifest/database with files on
    disk.
5.  Do not overwrite valid completed audio without explicit user action.
6.  Retry only failed or incomplete chapters by default.
7.  A failed M4B assembly must not delete or invalidate MP3 chapter
    files.
8.  Cancellation must preserve completed chapter files and a resumable
    project state.
9.  Logs should include timestamps, job/project identifiers, chapter
    identity, stage, and error details.
10. Treat EPUB files as untrusted input: avoid executing embedded
    scripts or external content, validate paths, and protect against
    archive path traversal.

## 10. Cross-platform requirements

-   Support Windows and Linux.
-   Use platform-safe filenames and path handling.
-   Avoid assumptions about shell commands, executable locations, or
    directory conventions.
-   Provide clear setup/diagnostics for Piper and audio tooling.
-   Test packaging and runtime discovery on both target operating
    systems.
-   Keep user data and generated output in predictable, user-accessible
    locations.

## 11. Acceptance criteria for V1

V1 is acceptable when all of the following are demonstrated:

1.  A user can import an EPUB and see its detected title and available
    cover/metadata.
2.  The app detects a book's reading order and proposes chapter
    titles/boundaries.
3.  The user can manually correct chapter titles, numbering, ordering,
    and boundaries.
4.  The user can select all chapters, a range, or individual chapters.
5.  The user can decide which detected non-chapter sections to include.
6.  The app never synthesizes unselected chapters.
7.  The user can preview cleaned text for a chapter before TTS.
8.  The user can configure managed Piper or a custom Piper installation.
9.  The user can browse/select a voice, hear a sample, and adjust
    supported speech settings.
10. The user can generate and listen to a test using the actual selected
    settings.
11. The app generates individual MP3 chapter files sequentially and
    displays useful progress.
12. If a chapter fails, the app records the error and continues to the
    next chapter.
13. The user can retry failed chapters.
14. The user can pause, resume, and cancel a job.
15. Completed chapter files survive cancellation, application restart,
    and recoverable errors.
16. The app resumes from unfinished work without regenerating completed
    chapters.
17. The app can assemble completed chapter audio into an M4B with
    meaningful chapter markers/titles.
18. MP3 chapter files remain available if M4B assembly fails.
19. Imported books, settings, corrected chapter maps, and job state
    persist.
20. The application runs on Windows and Linux.

## 12. Risks and mitigations

  -----------------------------------------------------------------------
  Risk                    Impact                  Mitigation
  ----------------------- ----------------------- -----------------------
  EPUB structures vary    Incorrect chapter       Use standards-based
  widely                  detection or text       parsing, review UI,
                          extraction              manual correction, and
                                                  a test corpus

  TOC does not match      Wrong                   Resolve navigation
  reading order           chapter-to-content      targets against
                          mapping                 manifest/spine and
                                                  retain source
                                                  provenance

  Displayed numbering     Incorrect output        Never infer displayed
  differs from filenames  names/order             numbering from
                                                  filenames alone

  TTS runtime/model setup Poor first-run          Managed and custom
  is difficult            experience              modes, diagnostics,
                                                  clear setup flow

  Long jobs are           Lost work               Per-chapter
  interrupted                                     persistence, atomic
                                                  outputs, restart
                                                  recovery

  One malformed chapter   Incomplete audiobook    Isolate chapter
  breaks a job                                    failures and continue
                                                  automatically

  M4B assembly fails      User cannot obtain      Preserve MP3s and allow
                          consolidated audiobook  M4B rebuild without
                                                  re-synthesis

  Cross-platform          Installation failures   Test packaging early on
  dependencies differ                             Windows and Linux

  Large novels create     Storage exhaustion      Estimate output size
  heavy disk usage                                where possible, report
                                                  disk errors clearly,
                                                  never silently delete
                                                  work
  -----------------------------------------------------------------------

## 13. Open decisions before or during implementation

> **Resolved 2026-12-07:** every item below has a decision recorded in
> `decisions.md` (see the mapping table at the top of that file).

These are not yet confirmed and should be resolved during technical
design or product implementation:

-   Final desktop framework and frontend/backend packaging strategy.
-   Exact MP3 encoding presets and M4B audio profile.
-   Whether users can manually edit audiobook metadata/replace the
    extracted cover.
-   Exact project/output folder structure and whether users can
    customize it.
-   App behavior when closed during a running conversion (resume
    automatically, prompt on next launch, or another policy).
-   Queue behavior after a book-level fatal error.
-   Whether queue reorder/stop-after-current-book controls are included
    in V1.
-   Whether logs can be exported from the UI.
-   Whether DOCX export is added in a later release.
-   Exact Piper distribution, voice catalog source, licensing, and
    update strategy.

------------------------------------------------------------------------

## Appendix A: Confirmed product decisions

  -----------------------------------------------------------------------
  Area                                Decision
  ----------------------------------- -----------------------------------
  Product scope                       Independent EPUB converter in V1;
                                      future scraper integration

  Audience                            Personal-first, public-ready

  TTS runtime                         Managed Piper and custom Piper
                                      installations

  Voice selection                     Searchable catalog, language
                                      filters, model information, managed
                                      voice download/install/remove,
                                      external voices, sample playback

  Speech controls                     Speed, volume, pitch where
                                      supported; capability-aware

  Output formats                      Individual MP3s and consolidated
                                      M4B

  Audio quality                       Balanced

  Cover/metadata                      Automatic extraction

  Library                             Persistent

  Queue                               Multiple books, processed
                                      sequentially

  Chapter processing                  Sequential

  Chapter selection                   All, range, and individual/multiple
                                      selection

  Chapter detection correction        Manual correction of title,
                                      numbering, ordering, and boundaries

  Non-chapter content                 Detect and let user choose what to
                                      include

  Text workflow                       In-app preview; no full editor or
                                      Word round-trip in V1

  Preferred future text export        DOCX

  Chapter failure behavior            Continue automatically, record
                                      failure, retry later

  Confirmed job controls              Pause, resume, cancel current job,
                                      retry failed chapters
  -----------------------------------------------------------------------
