# Final Whole-Branch Corrections Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to execute this plan task-by-task with Luna implementation and Sol review.

**Goal:** Close the six Important findings from the final whole-branch review of `origin/master..7017482`, then rerun the exact-SHA matrix and merge the reviewed integration branch into GitHub `master`.

**Architecture:** Repair each defect at its owning boundary. Database startup decides whether a compatibility repair requires a durable snapshot; platform FFI remains Rust 1.77-compatible. MT requests share one end-to-end glossary schema and use a glossary content generation/current-match snapshot for ownership. Character saves treat the committed card as final and optional derived reads as best-effort. Global-delete tombstones become generation-scoped stale-load barriers rather than session-permanent exclusions.

**Tech Stack:** Rust 1.77 / Tauri / rusqlite / ZIP, React / TypeScript / Zustand, Vitest / Testing Library, Cargo test / Clippy, GitHub CLI.

**Reviewed base:** `70174821f6807984f926d103142751a6577ca81c`

## Global constraints

- Strict red-green TDD for every task. Record exact RED and GREEN commands/results in the task report.
- Preserve every existing integrated ancestry and all previously approved behavior.
- Use Rust 1.77-compatible syntax on every target-specific branch.
- No raw credential, filesystem path, source/target text, or glossary content in diagnostics.
- No push, PR, merge, `master` mutation, root-checkout mutation, or worktree deletion during Tasks 1-4.
- One Luna implementer and one fresh Sol reviewer per task; do not run concurrent writers.

---

### Task 1: Durable Legacy-v3 Repair Backup and Rust 1.77 macOS FFI

**Files:**
- Modify: `src-tauri/src/db/connection.rs`
- Modify: `src-tauri/src/db/migrations.rs`
- Modify: `src-tauri/src/db/project_backup.rs`
- Modify: relevant Rust tests in those modules

**Interfaces:**
- Consumes: schema classifier/legacy-card repair predicate, `create_migration_backup`, file-backed database path, macOS `renameatx_np` declaration.
- Produces: one read-only `requires_legacy_character_card_repair` predicate used before mutation; a durable backup for current-version v3 repair; Rust 1.77-compatible macOS FFI.

- [ ] Add a file-backed legacy-v3 fixture that reports `SCHEMA_VERSION`, requires card-table reconstruction, and asserts the `.bak-v3` snapshot exists and contains the untouched legacy schema/data before repair.
- [ ] Add a current canonical-v3 fixture proving no unnecessary migration backup is created.
- [ ] Run the focused migration tests and record RED: the legacy-v3 repair currently mutates without a snapshot.
- [ ] Centralize a read-only repair predicate/classifier. `Database::new` and `migrate_with_backup` must create a durable backup whenever either `current < SCHEMA_VERSION` or a same-version compatibility repair will mutate file-backed data. Never infer this only from the numeric version.
- [ ] Change the macOS declaration from Rust-1.82-only `unsafe extern "C"` syntax to Rust 1.77-compatible `extern "C"`; retain `unsafe` at the call site and the atomic no-replace semantics.
- [ ] Verify with focused migration tests, full Rust library tests, Clippy `-D warnings`, and a Rust 1.77 parse/check for the macOS-gated declaration (cross-target parse or a minimal compile fixture if the target is unavailable).
- [ ] Commit: `fix: back up legacy repairs and preserve rust 1.77`

---

### Task 2: End-to-End Ollama Glossary Hints and Live Glossary Ownership

**Files:**
- Modify: `src/components/mt/MTPanel.tsx`
- Modify: `src/components/mt/MTPanel.test.tsx`
- Modify: `src/lib/api.ts`
- Modify: `src/stores/glossaryStore.ts`
- Modify: `src-tauri/src/commands/mt.rs`
- Modify: Rust MT command/provider tests as needed

**Interfaces:**
- Consumes: exact `GlossaryHint { source, target, notes? }`, glossary CRUD/import mutation generation, `translate_with_ollama`.
- Produces: Ollama request plumbing with exact hints; a monotonic glossary content revision/current-match snapshot participating in accepted-result ownership.

- [ ] Add a real frontend→API→command contract regression proving Ollama receives source/target/notes hints, plus an adversarial provider prompt assertion through the production command path.
- [ ] Add completed-result regressions for editing a matched target, editing notes, deleting a matched term, and adding/importing a newly matching term. Each mutation must synchronously disable the old result and shortcut insertion; a subsequent translation must use fresh matches.
- [ ] Run focused frontend/Rust tests and record RED: Ollama drops hints and glossary mutations retain ownership.
- [ ] Extend TypeScript API and Rust command signatures so Ollama accepts optional hints and passes them into `TranslationRequest.glossary_hints`.
- [ ] Add a monotonic glossary content revision to the glossary store. Advance it on every successful glossary entry mutation/import that can affect matching. Include it in the MT base identity and refetch/recompute exact current matches before ownership can be granted. Never validate current ownership against only the request-time hint ref.
- [ ] Preserve optional lookup failure behavior as silent/diagnostic and prevent a failed refresh from authorizing stale hints.
- [ ] Verify focused MT/glossary tests, full frontend, Rust MT tests, typecheck, and lint.
- [ ] Commit: `fix: bind ollama and mt ownership to live glossary`

---

### Task 3: Treat Character Save Persistence as Final

**Files:**
- Modify: `src-tauri/src/commands/character.rs`
- Modify: `src-tauri/src/db/character_repo.rs` only if a transactional result shape is needed
- Modify: `src/stores/characterStore.ts`
- Modify: `src/stores/characterStore.test.ts`
- Modify: `src/components/characters/CharacterCardEditor.tsx` only if return typing changes

**Interfaces:**
- Consumes: durable card save/revision transaction, optional stale-segment query, optional revision refresh.
- Produces: a command/store contract that cannot report save failure after persistence succeeded.

- [ ] Add a backend regression injecting/faking stale-segment read failure after save and prove the command still returns the saved card with an explicitly unavailable/empty derived stale result, or move the derived query outside the save success contract.
- [ ] Add a store regression where `characterApi.save` succeeds and `listRevisions` fails. Assert the saved card is published, dirty-edit callers receive success once, no duplicate save is triggered, and revision refresh is best-effort.
- [ ] Run focused tests and record RED.
- [ ] Make the backend stale query and frontend revision refresh independent best-effort steps after durable save. Preserve real save failures as errors; do not hide transaction failures.
- [ ] Verify character Rust tests, character store/component tests, full frontend, typecheck, and Clippy.
- [ ] Commit: `fix: keep character saves successful after persistence`

---

### Task 4: Replace Permanent Card Tombstones with Stale-Load Barriers

**Files:**
- Modify: `src/stores/characterStore.ts`
- Modify: `src/stores/characterStore.test.ts`
- Modify: restore caller/store integration only if an explicit restore notification is required

**Interfaces:**
- Consumes: `projectGeneration`, in-flight `loadCards` generation, successful global deletion, backend truth after restore.
- Produces: deletion barriers that filter only loads begun before the successful delete; later fresh loads can show a restored same-ID card.

- [ ] Add deferred regression: load B captures shared card X, global delete succeeds, captured load finishes and must not resurrect X.
- [ ] Add restore regression: after successful global deletion, a later fresh load returns same-ID X (representing restored backend data) and X must appear with its mappings/state.
- [ ] Add A→B→A and unrelated-card preservation coverage; run focused tests and record RED for the restore case.
- [ ] Replace the session-lifetime `deletedCardIds` list with a per-card deletion barrier/epoch. A load captures its generation/start epoch; only responses older than or concurrent with the deletion are filtered. A fresh load begun after deletion trusts backend truth and retires the barrier safely.
- [ ] Preserve delayed unlink semantics and global-delete settled-cache reconciliation.
- [ ] Verify focused/full frontend, typecheck, and lint.
- [ ] Commit: `fix: let restored cards clear stale delete barriers`

---

### Task 5: Combined Matrix, Final Whole-Branch Review, and GitHub Merge

- [ ] Run the full exact-SHA matrix: Vitest, typecheck, lint, build, release tests/validator, Rust lib/tests, Clippy `-D warnings`, workflow YAML/action-pin/Apple-secret audit, diff/unmerged/status/ancestry checks.
- [ ] Generate a fresh `origin/master..HEAD` review package and dispatch a fresh Sol whole-branch reviewer. Merge requires `Spec: PASS`, `Quality: APPROVE`, `Ready: YES` with no Critical/Important findings.
- [ ] Fetch `origin` and ensure GitHub `master` has not advanced incompatibly. Push `integration/devin-issues-2026-09-01`, create a PR to GitHub `master`, wait for required checks, and merge using an allowed method.
- [ ] Fetch `origin` and prove `origin/master` contains the exact reviewed head. Do not alter local GitLab-tracking `master` or `B:\housecat` checkout.
