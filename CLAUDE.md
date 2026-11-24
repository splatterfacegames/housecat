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
npm run typecheck    # TypeScript validation (no emit)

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
crates/housecat-core        (lib, no tauri dependency) — THE LOGIC
    ├── models/     Data structures
    ├── db/         SQLite repository pattern
    ├── core/       TM engine, fuzzy matching, QA, segmentation
    ├── parser/     XLIFF, TMX, DOCX, PO, SRT, ...
    ├── git/        Version control via libgit2
    ├── mt/         DeepL, OpenAI, Ollama, LM Studio / OpenAI-compatible
    ├── crypto/     ChaCha20-Poly1305 encryption
    ├── services/   Orchestration shared by BOTH front ends
    ├── secrets.rs  OS credential store
    ├── events.rs   WatchEvent, emitted over a channel
    ├── watcher/    Filesystem + git watching
    ├── state.rs    AppState
    └── init.rs     initialize_database(Option<PathBuf>)

src-tauri                   (bin+lib "housecat") — DESKTOP SHELL
    ├── commands/   Tauri IPC handlers: thin wrappers over core
    └── watcher/    Forwards core WatchEvents to app_handle.emit
        └── FRONTEND (React in WebView) ←→ IPC Bridge
            ├── React Components (Views, Panels, Modals)
            ├── Zustand Stores (project, editor, tm, ui, settings)
            └── TailwindCSS (Google Blue theme)

crates/housecat-headless    (bin) — CLI + MCP SERVER
    ├── cli/        clap subcommands, JSON to stdout
    ├── mcp/        rmcp MCP server over stdio (26 tools)
    └── keys.rs     API key resolution: flag → env → credential store
```

**The rule that keeps this honest:** anything that coordinates more than one
repository or engine belongs in `core::services`, called identically by the
Tauri command, the CLI, and the MCP tool. Do not reimplement an operation in a
front end — that duplication previously existed and the copies had silently
diverged into different behavior.

**stdout is a protocol.** The headless binary prints JSON on stdout and the MCP
server speaks JSON-RPC there. Nothing in `housecat-core` may `println!`;
diagnostics go to stderr.

### Core Concepts

**Dual TM System:**
- **Master TM**: User's career corpus, read-only in projects, protected from export
- **Project TM**: Per-project working memory, optionally exportable
- **Client TM**: Quarantined from client packages, clearly marked in match results

**Match Hierarchy:**
1. 102% (context before + after match)
2. 101% (context before match)
3. 100% exact (Master TM prioritized)
4. `exact_out_of_voice` — the same words from a different character or
   narrative phase, demoted rather than dropped
5. Fuzzy (75% default threshold)

**Voice model:** a character owns ordered *phases*; segments carry
`speaker_id` and `phase_id`, translation units carry portable
`voice_character_key` / `voice_phase_key`. `models::character::VoiceScope::compare`
is the single place that decides whether a unit is in voice — do not
reimplement that rule anywhere else. Two invariants that are easy to break:

- **Phase boundaries are never inferred.** `services::voice::mark_phase_boundary`
  is the only writer of `character_phase_boundaries`, and nothing may derive a
  boundary from segment text. There is a `no_heuristic_phase_detection` test.
- **Few-shot examples never fall back to unscoped units.** A voice-neutral
  example teaches neutral voice, which is the failure the feature exists to
  prevent; returning fewer examples is correct.

Voice is inert unless `ProjectSettings.voice.enabled` is set, and rows
predating it are all NULL, so existing projects match exactly as before. See
[MILESTONE-B-PLAN.md](MILESTONE-B-PLAN.md).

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
and `db/`, `parser/`, `git/`, `mt/`, `crypto/`, `models/` all live under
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

**Adding an operation:** new operations go in the action registry,
`crates/housecat-core/src/services/actions/` (the engine in `mod.rs`, the
actions one module per area beside it): one entry (id, title,
description, parameters, a function over a service) and the MCP tool, the
`housecat-headless do <action>` subcommand and the Slint palette entry are
generated from it. A write must honour `dry_run`, report `changed`, be safe to
repeat, and fail with an error and a `next` instruction; see `docs/agents.md`.
The steps below are the older, hand-written route, still used by everything
that predates the registry and by the React app's Tauri commands.

1. Put the logic in `crates/housecat-core/src/services/<name>.rs` if it
   orchestrates anything; otherwise the relevant core module
2. Add a thin handler in `src-tauri/src/commands/<module>.rs` that parses args,
   calls the service, and maps the error with `.map_err(|e| e.to_string())`
3. Register it in `src-tauri/src/main.rs` invoke_handler
4. Add a TypeScript binding in `src/lib/<module>Api.ts` (payloads are
   **snake_case** — the Rust structs have no `rename_all`)
5. Update the Zustand store if needed
6. Expose it headlessly too: a subcommand in `crates/housecat-headless/src/cli/`
   and, if an LLM should reach it, a tool in `src/mcp/server.rs`

**Adding a File Format Parser:**
1. Create parser in `crates/housecat-core/src/parser/`
2. Implement common traits from `parser/common.rs`
3. Add to the `FileFormat` model and the file import service

**Adding an MT Provider:**
1. Implement the `MtProvider` trait in `crates/housecat-core/src/mt/`
2. Add to the provider registry in `mt/provider.rs`

## Database

SQLite with FTS5 for concordance search. `SCHEMA_VERSION` in
`crates/housecat-core/src/db/schema.rs` is the authority for the current
number; do not trust a figure written in prose. Key tables:
- `translation_memories`, `translation_units` (TM system)
- `projects`, `segments` (Project data)
- `glossaries`, `glossary_entries` (Terminology)
- `characters`, `character_phases`, `character_aliases`, `project_characters`,
  `character_phase_boundaries` (Voice model)
- `tu_fts` (Full-text search virtual table)

Schema defined in `crates/housecat-core/src/db/schema.rs`. **`SCHEMA_SQL` is
the single DDL authority and is converged on every open** — tables and the
seed row, then every declared column a pre-existing table lacks (derived from
the DDL by a parser tested against SQLite itself), then indexes and triggers —
inside the same transaction as any pending data step. To add a table, column,
index or trigger: put it in `SCHEMA_SQL` and nothing else. There is no
migration arm to write. Columns SQLite cannot `ADD` on a legacy lineage are
reported by name on stderr, not fatal — the product is committed to opening
those databases.

`SCHEMA_VERSION` survives for two reasons only: to refuse a database written
by a newer build, and to key the ordered **data** steps that remain in
`migrations.rs` (burned-lineage card repair, dispatch-ledger validation,
presence backfill). Do not add a version number for DDL. Do not add an arm
for anything that is not a one-shot data change. (Decision: Jetha,
2026-09-08; implemented in L00-01.)

`master` is at schema 10 (target presence) since `integration/attack-plan`
was merged into it on 2026-11-24. A database opened by a current build cannot
be reopened by a build from before that merge.

The headless binary defaults to the **same database the desktop app uses**.
Pass `--db` when experimenting so you don't touch real user data.

## Active programme

The rival-parity programme is the current body of work. Read, in order:
`ATTACK_PLAN.md`, `docs/rival-parity/README.md`, `CURRENT_STATE.md`,
`EXECUTION.md`. Live coordinator state is `docs/implementation/attack/STATUS.md`.
Every slice is dispatched from a committed packet under
`docs/implementation/attack/packets/`; a lane name alone is not an assignment.
Interrupted work is committed as an explicit `wip(...)` checkpoint before
anyone repairs it — a 4,000-line engine was once found sitting untracked in an
abandoned worktree.

**Disk:** B: holds ~130 worktrees and several Cargo targets and has filled to
zero bytes mid-commit. Workers use a private `CARGO_TARGET_DIR`
(`B:\housecat\target-<slice>`). `debug/incremental` under any target is
always safe to delete; nothing else is, without checking what holds it.

**Worktree junctions:** a fresh worker worktree has no `node_modules`, and the
cheap fix is a directory junction into another worktree's. Removing that
worktree then **follows the junction and empties the target** — this has
already wiped the integration worktree's `node_modules` once, turning the next
`tsc`/`vitest` run into a wall of phantom "cannot find module" errors that look
like a code fault and are not. Delete the junction before removing the
worktree, or run `npm ci` afterwards. Note `cargo test -p housecat` also needs
`dist/` to exist at all, because `tauri::generate_context!` reads
`frontendDist` at compile time.

## Key Documentation

- **PRD.md**: Product requirements, philosophy, roadmap
- **TDD.md**: Technical design, API specs, security model
- **docs/implementation/**: Per-workstream implementation notes
- **docs/competitive/**, **docs/rival-parity/**: Competitor and parity analysis
- **docs/releasing.md**: Release process
