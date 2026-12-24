# novel2audiobook

A desktop application for Windows and Linux that converts EPUB novels into
audiobooks with Piper text-to-speech. It produces individual MP3 chapter files
and a chaptered M4B.

**Status:** feature-complete on Linux and untested on Windows. The desktop UI has only been checked in automated tests, not driven by hand yet. See `docs/acceptance.md` for what is and is not demonstrated, `docs/user-guide.md` to use it, and `docs/plan.md` for task status.

## Documentation

| Document | Purpose |
|---|---|
| [`docs/PRD.md`](docs/PRD.md) | Product requirements and V1 acceptance criteria |
| [`docs/roadmap.md`](docs/roadmap.md) | Milestones M0–M7 and release strategy |
| [`docs/architecture.md`](docs/architecture.md) | Technical design: stack, crates, data model, pipelines |
| [`docs/design.md`](docs/design.md) | Design direction: look, layout, screens, copy, keyboard |
| [`docs/decisions.md`](docs/decisions.md) | Architecture decision records, resolving the PRD's open questions |
| [`docs/plan.md`](docs/plan.md) | Task backlog with dependencies and status |
| [`docs/acceptance.md`](docs/acceptance.md) | V1 criteria with evidence and open items |
| [`docs/user-guide.md`](docs/user-guide.md) | Using the app, troubleshooting, known limitations |
| [`docs/releasing.md`](docs/releasing.md) | Making a release and shipping it as an app update |
| [`CHANGELOG.md`](CHANGELOG.md) | What changed for users, shown in the app when it updates |
| [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) | Licences of dependencies and downloaded tools |
| [`CLAUDE.md`](CLAUDE.md) | Working agreement for coding sessions |

## Stack

Tauri 2 · React + TypeScript · Rust core (Cargo workspace) · SQLite · Piper
(external process) · FFmpeg (external process).
