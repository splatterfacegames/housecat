# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

HouseCat is a desktop Computer-Assisted Translation (CAT) tool built on jethaForge's Slint shell. It prioritizes translator sovereignty through local-first data storage and protection of proprietary translation memories.

**Tech Stack:**
- Desktop: Slint (jethaForge's shell, `crates/housecat-slint`), Rust
- Backend: Rust with Tokio async runtime
- Database: SQLite with FTS5 full-text search
- Version Control: Embedded libgit2 (git2-rs)

The React + Tauri app was removed on 2026-11-25 once every Ship journey had
its Slint screen; see docs/slint-port.md.

## Development Commands

```bash
cargo test --workspace                  # core and headless (run from repo root)
cargo clippy --workspace --all-targets
cargo build --release -p housecat-headless   # CLI / MCP binary

# The desktop app is its own cargo workspace (see docs/slint-port.md):
cargo test  --manifest-path crates/housecat-slint/Cargo.toml
cargo build --manifest-path crates/housecat-slint/Cargo.toml
housecat-slint --selftest <empty dir> [journey ids]   # the journey self-test
```

## Architecture

### High-Level Structure

The repo is a **cargo workspace with two members**, plus the desktop app in
its own workspace. All logic lives in `housecat-core`; the desktop app and the
headless binary are both thin front ends over it.

```
crates/housecat-core        (lib) - THE LOGIC
    models/ db/ core/ parser/ git/ mt/ crypto/
    services/   Orchestration shared by every front end
    services/actions/   The action registry: MCP tools, `do` subcommands
                        and the palette are generated from it
    secrets.rs  OS credential store

crates/housecat-headless    (bin) - CLI + MCP SERVER
crates/housecat-slint       (bin, own workspace) - DESKTOP APP on jethaForge's
                            Slint shell; `--selftest` drives it through the
                            journeys
```

**The rule that keeps this honest:** anything that coordinates more than one
repository or engine belongs in `core::services`, called identically by the
desktop app, the CLI, and the MCP tool. Do not reimplement an operation in a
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

## Extending the Codebase

**Adding an operation:** new operations go in the action registry,
`crates/housecat-core/src/services/actions/` (the engine in `mod.rs`, the
actions one module per area beside it): one entry (id, title,
description, parameters, a function over a service) and the MCP tool, the
`housecat-headless do <action>` subcommand and the Slint palette entry are
generated from it. A write must honour `dry_run`, report `changed`, be safe to
repeat, and fail with an error and a `next` instruction; see `docs/agents.md`.
A screen in `crates/housecat-slint` calls actions (`Workspace::action`) or
core services; it holds no logic of its own. Add self-test steps for every
journey a screen serves (`src/selftest.rs`).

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
worktree.

## Key Documentation

- **PRD.md**: Product requirements, philosophy, roadmap
- **TDD.md**: Technical design, API specs, security model
- **docs/implementation/**: Per-workstream implementation notes
- **docs/competitive/**, **docs/rival-parity/**: Competitor and parity analysis
- **docs/releasing.md**: Release process
