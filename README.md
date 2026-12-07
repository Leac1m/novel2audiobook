# novel2audiobook

A desktop application for Windows and Linux that converts EPUB novels into
audiobooks with Piper text-to-speech. It produces individual MP3 chapter files
and a chaptered M4B.

**Status:** planning finished; implementation has not started yet (see `docs/plan.md`).

## Documentation

| Document | Purpose |
|---|---|
| [`docs/PRD.md`](docs/PRD.md) | Product requirements and V1 acceptance criteria |
| [`docs/roadmap.md`](docs/roadmap.md) | Milestones M0–M7 and release strategy |
| [`docs/architecture.md`](docs/architecture.md) | Technical design: stack, crates, data model, pipelines |
| [`docs/design.md`](docs/design.md) | Design direction: look, layout, screens, copy, keyboard |
| [`docs/decisions.md`](docs/decisions.md) | Architecture decision records, resolving the PRD's open questions |
| [`docs/plan.md`](docs/plan.md) | Task backlog with dependencies and status |
| [`CLAUDE.md`](CLAUDE.md) | Working agreement for coding sessions |

## Stack

Tauri 2 · React + TypeScript · Rust core (Cargo workspace) · SQLite · Piper
(external process) · FFmpeg (external process).
