# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

HouseCat is a desktop Computer-Assisted Translation (CAT) tool built with Tauri 2.0. It prioritizes translator sovereignty through local-first data storage and protection of proprietary translation memories.

**Tech Stack:**
- Frontend: React 19 + TypeScript 5 + TailwindCSS 4 + Zustand 5 + React Query 5
- Desktop: Tauri 2.0 (Rust backend, system webview)
- Backend: Rust with Tokio async runtime
- Database: SQLite with FTS5 full-text search
- Version Control: Embedded libgit2 (git2-rs)

## Development Commands

```bash
npm run dev          # Start Vite dev server
npm run build        # TypeScript compile + Vite build
npm run tauri:dev    # Launch Tauri development environment
npm run tauri:build  # Create production bundle
npm run lint         # ESLint over src and tests/e2e
npm run lint:fix     # Auto-fix linting issues
npm run typecheck    # TypeScript validation (no emit, both tsconfigs)
npm test             # Vitest unit suite
npm run test:e2e     # Vitest e2e suite (vitest.e2e.config.ts)

cargo check --workspace --all-targets   # Rust build (run from repo root)
cargo test --workspace                  # Rust test suite
cargo build --release -p housecat-headless   # CLI / MCP binary
```

`tauri.conf.json` has an intentionally empty `beforeDevCommand`, so `tauri dev`
does **not** start Vite. Run `npm run dev` first, wait for port 1420, then
`npm run tauri:dev`.

## Architecture

### High-Level Structure

The repo is a **cargo workspace with three members**. All logic lives in
`housecat-core`; the desktop shell and the headless binary are both thin
front ends over it.

```
crates/housecat-core     (lib, no tauri dependency) — THE LOGIC
    ├── models/          Data structures
    ├── db/              SQLite repository pattern, schema, migrations, backup
    ├── core/            TM engine, fuzzy, context, QA, segmentation,
    │                    terminology, diff, text analysis
    ├── parser/          XLIFF/SDLXLIFF, TMX, TBX, DOCX, XLSX, PO, SRT, VTT,
    │                    JSON, YAML, CSV, HTML, Markdown, RESX, Android XML,
    │                    .properties, Lua tables, script, SillyTavern
    ├── git/             Version control via libgit2 (repo, branch, commit, diff)
    ├── mt/              DeepL, OpenAI, Ollama, OpenAI-compatible (LM Studio)
    ├── character/       SillyTavern card ingest
    ├── services/        Orchestration shared by BOTH front ends
    ├── secrets.rs       OS credential store
    ├── events.rs        WatchEvent — currently unreferenced, see below
    ├── project_context.rs
    ├── resilience.rs    Panic hook and recovery
    ├── state.rs         AppState
    └── init.rs          initialize_database(Option<PathBuf>)

src-tauri                (bin+lib "housecat") — DESKTOP SHELL
    ├── commands/        Tauri IPC handlers: thin wrappers over core
    └── watcher/         Filesystem watching (notify) → app_handle.emit
        └── FRONTEND (React in WebView) ←→ IPC Bridge
            ├── React Components (Views, Panels, Modals)
            ├── Zustand Stores (project, editor, tm, ui, settings)
            └── TailwindCSS (Google Blue theme)

crates/housecat-headless (bin) — CLI + MCP SERVER
    ├── cli/             clap subcommands, JSON to stdout
    ├── mcp/             rmcp MCP server over stdio (41 tools in `tools()`)
    └── keys.rs          API key resolution: flag → env → credential store
```

**The rule that keeps this honest:** anything that coordinates more than one
repository or engine belongs in `core::services`, called identically by the
Tauri command, the CLI, and the MCP tool. Do not reimplement an operation in a
front end — that duplication previously existed and the copies had silently
diverged into different behavior.

**stdout is a protocol.** The headless binary prints JSON on stdout and the MCP
server speaks JSON-RPC there. Nothing in `housecat-core` may `println!`;
diagnostics go to stderr via `eprintln!` or `log`. The rule is restated at the
top of `housecat-core/src/lib.rs`.

**Watching is shell-owned, and `core::events` is currently dead code.**
`events.rs` defines `WatchEvent`, the `NEW_FILES_DETECTED` /
`GIT_STATUS_CHANGED` name constants and their payload structs, and its doc
comment describes core pushing events down a channel for a shell to drain.
Nothing references any of it. `src-tauri/src/watcher/mod.rs` runs `notify`
itself, declares its *own* `NewFilesDetected` struct, and emits the literal
string `"new-files-detected"` via `app_handle.emit`. No listener for that name
exists in `src/` today either, so the event currently goes nowhere — and that
duplicated payload struct is exactly the drift the rule above warns about.
Before touching this: it is unfinished migration, not an incidental bug. Wiring
the watcher through core, or deleting `events.rs`, is a deliberate decision —
don't do half of it in passing.

### Core Concepts

**Dual TM System:**
- **Master TM**: User's career corpus, read-only in projects, protected from export
- **Project TM**: Per-project working memory, optionally exportable
- **Client TM**: Quarantined from client packages, clearly marked in match results

**Match Hierarchy:**
1. 102% (context before + after match)
2. 101% (context before match)
3. 100% exact (Master TM prioritized)
4. `TmMatchType::ExactOutOfVoice` — the same words from a different character or
   narrative phase, demoted rather than dropped (`core/tm_engine.rs`)
5. Fuzzy (75% default threshold)

**Voice model:** a character owns ordered *phases*; segments carry
`speaker_id` and `phase_id`, translation units carry portable
`voice_character_key` / `voice_phase_key`. `models::character::VoiceScope::compare`
is the single place that decides whether a unit is in voice — do not
reimplement that rule anywhere else. Two invariants that are easy to break:

- **Phase boundaries are never inferred.** `services::voice::mark_phase_boundary`
  is the only production caller of `VoiceRepository::upsert_boundary`, and
  nothing may derive a boundary from segment text. There is a
  `no_heuristic_phase_detection` test in `services/voice.rs`.
- **Few-shot examples never fall back to unscoped units.** A voice-neutral
  example teaches neutral voice, which is the failure the feature exists to
  prevent; returning fewer examples is correct.

Voice is inert unless `ProjectSettings.voice.enabled` is set, and rows
predating it are all NULL, so existing projects match exactly as before.

### Frontend Organization

```
src/
├── components/      Organized by feature (editor, tm, glossary, git, qa, characters)
├── stores/          Zustand stores with devtools
├── hooks/           Custom hooks (useKeyboardShortcuts, useAutoSave, useTmLookup)
├── lib/             API bindings calling Tauri IPC (projectApi, segmentApi, tmApi)
├── contexts/        React contexts
├── styles/          Global CSS
├── test/            Test setup and helpers
└── types/           Centralized TypeScript definitions
```

**TypeScript Path Aliases:**
- `@/*` → `src/*`
- `@components/*`, `@hooks/*`, `@stores/*`, `@lib/*`, `@types/*`

### Backend Organization

See the workspace layout above. Note that `core/` (the TM engine and friends)
and `db/`, `parser/`, `git/`, `mt/`, `models/` all live under
`crates/housecat-core/src/` — not under `src-tauri/src/`, which now contains
only `commands/` and `watcher/`.

### Data Flow Example (Segment Translation)

```
User types in TargetEditor
→ editorStore updated (optimistic)
→ Debounced IPC: update_segment_target()
→ Rust: segment_repo.update()
→ SQLite transaction
→ Response to frontend
```

## Extending the Codebase

**Adding an operation:**
1. Put the logic in `crates/housecat-core/src/services/<name>.rs` if it
   orchestrates anything; otherwise the relevant core module
2. Add a thin handler in `src-tauri/src/commands/<module>.rs` that parses args,
   calls the service, and maps the error with `.map_err(|e| e.to_string())`
3. Register it in `src-tauri/src/main.rs` invoke_handler
4. Add a TypeScript binding in `src/lib/<module>Api.ts`. Payloads are
   **snake_case by default** — but check the struct: several IPC payloads carry
   `#[serde(rename_all = "camelCase")]` (`commands/mt.rs`, `settings.rs`,
   `tm.rs`), so match the struct rather than assuming
5. Update the Zustand store if needed
6. Expose it headlessly too: a subcommand in `crates/housecat-headless/src/cli/`
   and, if an LLM should reach it, a tool in
   `crates/housecat-headless/src/mcp/server.rs` — both the `tools()` catalogue
   and the dispatch match arm

**Adding a File Format Parser:**
1. Create parser in `crates/housecat-core/src/parser/`
2. Implement common traits from `parser/common.rs`
3. Add to the `FileFormat` model and the file import service

**Adding an MT Provider:**
1. Implement the `MtProvider` trait in `crates/housecat-core/src/mt/`
2. Add to the provider registry in `mt/provider.rs`

## Database

SQLite with FTS5 for concordance search, currently at **schema version 9**
(`SCHEMA_VERSION` in `db/schema.rs`). Key tables:
- `translation_memories`, `translation_units`, `project_tm_links` (TM system)
- `projects`, `project_files`, `segments`, `segment_revisions`, `clients` (Project data)
- `glossaries`, `glossary_entries`, `project_glossary_links` (Terminology)
- `characters`, `character_phases`, `character_aliases`, `project_characters`,
  `character_phase_boundaries`, `voice_profiles` (Voice model)
- `character_cards`, `character_card_revisions`, `speaker_card_links`,
  `rework_requests` (Character cards)
- `operations`, `operation_dispatches`, `operation_changes`, `edit_drafts`
  (Batch edit / undo)
- `restore_journal`, `app_settings`, `mt_configs`, `translation_prompts`
- `tu_fts` (FTS5 virtual table)

Schema defined in `crates/housecat-core/src/db/schema.rs`, migrations in
`migrations.rs`. The idiom: full DDL goes in **both** `SCHEMA_SQL` (fresh
databases) and an idempotent migration arm (existing ones), with every `ALTER`
guarded by a `pragma_table_info` existence check. Indexing uses hash-based
lookups for exact matches and context matching.

The headless binary defaults to the **same database the desktop app uses**.
Pass `--db` (or set `HOUSECAT_DB`) when experimenting so you don't touch real
user data.

## Key Documentation

- **PRD.md**: Product requirements, philosophy, roadmap
- **TDD.md**: Technical design, API specs, security model
- **docs/implementation/**: Per-workstream implementation notes
- **docs/competitive/**, **docs/rival-parity/**: Competitor and parity analysis
- **docs/releasing.md**: Release process
