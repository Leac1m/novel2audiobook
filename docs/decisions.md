# Decision Log (ADRs)

Each entry records one decision, why it was made and its status. Statuses are
**Accepted**, **Superseded by ADR-nnn** and **Proposed**. "User-confirmed"
means the product owner chose it explicitly. Everything else is an engineering
default that can be revisited with evidence. To change a decision, add a new
ADR that supersedes the old one; don't rewrite history.

This log resolves every item in PRD §13 "Open decisions".

| PRD §13 open item | Resolved by |
|---|---|
| Desktop framework / packaging | ADR-001 |
| MP3 presets and M4B profile | ADR-005 |
| Manual metadata / cover editing | ADR-011 |
| Project/output folder structure | ADR-003, ADR-012 |
| App closed during conversion | ADR-007 |
| Queue behaviour after book-fatal error | ADR-008 |
| Queue reorder / stop-after-current in V1 | ADR-009 |
| Log export from the UI | ADR-010 |
| DOCX export | ADR-022 |
| Piper distribution, voice catalog, licensing | ADR-002, ADR-006, ADR-018 |

---

### ADR-001: Tauri 2 + React/TypeScript + a Rust core, with no Python worker

*Accepted. User-confirmed, 2026-12-07.*
All processing (EPUB, chapter mapping, text, job orchestration, SQLite,
process control of Piper and FFmpeg) runs in a Rust Cargo workspace linked
directly into the Tauri app. The PRD's packaged Python worker was rejected:
it would mean shipping a frozen interpreter per OS, maintaining a separate IPC
protocol, and writing code in three languages. Piper and FFmpeg run as
external processes either way, so Python bought little. Trade-off: Rust lacks
EbookLib, so we parse the EPUB with `zip` + `roxmltree` + `scraper`, which is
manageable given the standards-based design in architecture §5.

### ADR-002: Managed Piper uses the legacy rhasspy/piper 2023.11.14-2 binaries

*Accepted. User-confirmed, 2026-12-07.*
`rhasspy/piper` was archived in October 2025. Its successor, `piper1-gpl`
(GPL-3.0), ships mainly as a Python package. The legacy release has prebuilt,
MIT-licensed executables for Windows x64 and Linux x64/arm64 and needs no
Python. Managed mode downloads those binaries, pinned by SHA-256. Custom mode
accepts either a legacy or a `piper1-gpl` executable; the adapter detects the
CLI dialect. Risk: the archived build gets no fixes. Mitigation: the
`TtsEngine` trait lets a `piper1-gpl` managed mode (an app-managed venv) be
added later without touching callers.

### ADR-003: SQLite is the source of truth; `project.json` is a snapshot

*Accepted.*
Two writable sources of truth would drift. `library.db` holds all state;
`project.json` in each book's output folder is rewritten atomically after
every change, as a human-readable recovery aid and the basis of a future
export/import. Startup reconciliation checks the database against files on
disk. This adjusts the PRD §6.9 wording ("manifest should be the source of
truth"): the database plays that role, and the manifest mirrors it.

### ADR-004: Chapter boundaries are block positions

*Accepted.*
All sections are half-open ranges over `(spine_index, block_index)` produced
by a versioned linearizer. One model then covers fragment-based TOCs, several
chapters in one file, one chapter across several files, and manual boundary
edits. Sections can't overlap by construction, which rules out duplicated text
(roadmap M3). Boundary fingerprints allow re-resolution when the linearizer
version changes.

### ADR-005: Standard preset is 64 kbps mono MP3 plus 64 kbps AAC; M4B is built by stream copy

*Accepted. Revisit after T0.3 listening tests.*
Piper produces mono speech at around 22.05 kHz, and 64 kbps mono is
transparent enough for speech while keeping a 1,000-chapter book manageable.
Each chapter is encoded twice from the same WAV: to MP3 (the user-facing
output) and to AAC in `.n2a/aac/` (the M4B source). M4B assembly then becomes
a fast, lossless stream-copy concat that can be rebuilt any time without
re-synthesis, and it avoids an MP3→AAC lossy-to-lossy transcode. The cost is
about twice the working storage, which is acceptable. The High preset is MP3
128k / AAC 96k. A Custom preset is P1.

### ADR-006: FFmpeg comes from system, custom or managed download, not the installer

*Accepted. T0.3 picks the build source.*
The resolution order is custom path, then PATH, then a managed LGPL static
build downloaded on demand with a pinned checksum. This keeps the installer
small and defers redistribution questions; a bundled build can be added at
M8 if testers find setup hard.

### ADR-007: Interrupted conversions are never resumed automatically

*Accepted.*
On the next launch an interrupted job is shown as **Paused (interrupted)**
with a banner and a Resume button. Closing the app during a conversion asks
for confirmation (progress is always saved). Resuming automatically could
surprise users by hogging the CPU at startup.

### ADR-008: Queue failure policy has three error classes

*Accepted.*
Chapter-recoverable errors mark the item Failed and continue. Book-fatal
errors mark the job Blocked and move on to the next book. Runtime-fatal errors
(Piper or FFmpeg missing, voice missing, disk full) pause the whole queue,
because every later book would fail the same way. Three consecutive chapter
failures with the same error signature escalate to runtime-fatal. See
architecture §8.4.

### ADR-009: Queue reorder and stop-after-current-book are P1 in V1

*Accepted.*
Both are cheap once the queue exists (task U6b). They are scheduled after
every P0 task and can be cut without affecting acceptance criteria. The
"shutdown when done" prompt is out of V1 scope.

### ADR-010: Logs are opened, not exported

*Accepted.*
Settings → Diagnostics has "Open logs folder" and "Copy diagnostics" (a
redacted text summary). A zip export bundle is post-V1.

### ADR-011: No manual metadata or cover editing in V1

*Accepted.*
Metadata and cover are extracted automatically (PRD-confirmed). Editing is
post-V1. The M4B uses the extracted values.

### ADR-012: Output layout is fixed and only the root is configurable

*Accepted.*
`<root>/<Book Title>/{<Book Title>.m4b, chapters/, project.json, logs/, .n2a/}`
as described in architecture §3. Users choose the root (remembered globally
and overridable per book). Custom naming templates are post-V1.

### ADR-013: Pause takes effect immediately

*Accepted.*
Pause kills the current chapter's synthesis and discards the partial output.
Resume restarts that chapter. Chapters typically take minutes, so waiting for
the current one to finish would feel unresponsive. Stop-after-current-book
(ADR-009) covers the gentler case.

### ADR-014: Each chapter begins by speaking its displayed title

*Accepted.*
Narration starts with the effective (possibly user-corrected) title. A
matching heading at the start of the content is dropped so the title isn't
read twice. A per-book setting, `announce_titles` (default on), turns this
off.

### ADR-015: Default inclusion depends on section kind

*Accepted.*
Included by default: Chapter, Prologue, Interlude, Epilogue, Afterword, Bonus.
Excluded by default: FrontMatter, Toc, Copyright, Dedication, BackMatter,
AuthorNote, Unknown, and any `linear="no"` spine item. The user can change any
of these (EPUB-08, CH-06).

### ADR-016: Conversion runs on one worker thread with blocking process IO

*Accepted.*
Sequential conversion needs no async machinery. A dedicated thread receives
commands over a channel and emits events through an `EventSink` trait, which
keeps `n2a-jobs` free of Tauri and testable from the CLI.
`tauri-plugin-single-instance` guards the database.

### ADR-017: Use ts-rs for TypeScript bindings

*Accepted.*
ts-rs is mature, has a small surface area and works without Tauri-specific
macros. The bindings are generated by a test or task and committed, and CI
fails if they're out of date. `tauri-specta` was considered; switch only if it
removes real boilerplate.

### ADR-018: Voice catalog comes from Hugging Face `rhasspy/piper-voices`

*Accepted.*
The catalog is `voices.json`, with a snapshot bundled for offline use and an
ETag refresh. Downloads are verified by size and MD5 from the catalog. Each
voice has its own licence (it follows the training dataset), so the UI links
to the voice's `MODEL_CARD` before download. The app doesn't redistribute
voices; it downloads them on the user's request.

### ADR-019: Detection patterns are English first and data-driven

*Accepted.*
Title and kind patterns live in a table, so other languages can be added
without touching the algorithm. CJK `第N章` numbering is included from the
start because web-novel EPUBs use it often.

### ADR-020: Stale audio is flagged, never regenerated automatically

*Accepted.*
Each completed item stores a `text_hash`. When a chapter-map edit or a
cleaner version bump changes it, the item is flagged **Stale** in the UI. Only
an explicit Regenerate overwrites it (PRD §9.5).

### ADR-021: One `PreparedText` value feeds both the preview and TTS

*Accepted.*
The preview and synthesis consume the same structure from one function, so
they can't diverge (roadmap M3). Cleanup rules are versioned
(`CLEANER_VERSION`).

### ADR-024: Pronunciation lists respell names for the voice; the book text is never changed

*Accepted, 2026-12-19. User-confirmed.*
Piper's English voices read romanised Chinese names as English words ("Long
Chen" as *long chen*, "Zhou" as *zhoo*, "Qi" as *kai*). The fix is a
per-book **pronunciation list**: written forms (`Long Chen`) and the spellings
the voice reads instead (`Loong Chun`). This brings forward the roadmap's
post-V1 "pronunciation dictionaries" item.

* **Respelling, not phonemes.** The bundled Piper ignores eSpeak's `[[…]]`
  phoneme markup (it spells the letters out), so an ordinary-letters
  respelling is the only input that works. It also works for any future
  engine (`docs/spikes/pronunciation.md`).
* **The author's text is untouched.** `PreparedText` stays exactly as
  extracted and is what the preview shows (ADR-021 holds: one function
  produces it). `Lexicon::speak` makes a *spoken copy* just before synthesis.
  The preview marks matched names using the same `Lexicon::matches`.
* **Suggestions are automatic.** On import, a deterministic detector
  (`SUGGESTER_VERSION`) finds the book's pinyin names and proposes respellings.
  They apply by default; the user edits, ignores or adds entries. The book is
  its own dictionary: a word counts as English when the book also uses it in
  lowercase, so nothing is bundled and it works the same on Windows and Linux.
* **Staleness follows from the hash.** `text_hash` is computed over the spoken
  copy, so changing an entry flags exactly the chapters whose spoken text
  changed (ADR-020); nothing is regenerated automatically.
* **Not cloud TTS.** Cloud voices (ElevenLabs, Gemini) were sampled and read
  names somewhat better but still guess, at roughly $120–250 per book. Cloud
  services remain a V1 non-goal.

### ADR-025: The app updates itself from signed GitHub releases

*Accepted, 2026-12-24. User-requested.*
Installed copies find new versions through `latest.json`, a file attached to
each GitHub release, and install them with Tauri's updater plugin.

* **Publishing is the switch.** The address points at GitHub's *latest*
  release, which leaves out drafts and pre-releases. CI only ever makes a
  draft, so a person decides when users get an update.
* **Signed packages, and the signature names the version.** Every package is
  signed with a key kept outside the repository; the public half is in
  `tauri.conf.json`. `requireSignedVersion` also stops an old, validly signed
  release from being offered as a new one. Losing the key means installed
  copies can never update again, so it must be backed up (`releasing.md`).
* **`n2a-app` does the network part, the plugin only verifies and installs.**
  The check and the resumable download reuse `n2a-fetch`, because the plugin's
  own download starts again after a stall (the AppImage is about 90 MB). It
  also gives the CLI `n2a update check`. Installing has no CLI command: it
  replaces the desktop app and only makes sense from inside it.
* **Checking is automatic, everything else is asked for.** The app checks at
  launch and once a day (it can be turned off). A failed automatic check stays quiet
  outside Settings → About. Download and install are separate clicks, so a
  download can run beside a conversion.
* **An update stops a running conversion only with agreement**, exactly like
  quitting: the current chapter is made again later, and the job waits in the
  queue as interrupted (ADR-007).
* **Not Windows code signing.** This key is unrelated to an Authenticode
  certificate; the first manual install still shows SmartScreen.

### ADR-023: Design direction is "The Bindery"

*Accepted, 2026-12-07.*
The UI follows `design.md`: a calm, book-first workshop look, with warm
neutral paper surfaces, one ink-blue accent, Literata for book content and
Inter for UI, dense keyboard-driven tables, and a persistent conversion dock
and mini player. Light and dark themes are equals. This was chosen over the
neon "AI studio" style common in TTS products, which suggests a cloud
service and works against the app's main promise: trustworthy, long-running
local work. The research references are listed in `design.md` §12.

### ADR-022: DOCX export is post-V1

*Accepted.*
This matches the PRD (TXT-08, P2). It is not scheduled.
