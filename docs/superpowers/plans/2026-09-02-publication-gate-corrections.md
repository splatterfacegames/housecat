# Publication Gate Corrections Plan

> **For agentic workers:** implement each task with TDD in its isolated worktree. A scoped Sol review is required before integration. Any post-review source change invalidates that task's approval.

**Goal:** Resolve every Critical/Important finding from the final whole-branch review of `a6f0c21..dbcbb79`, integrate the independently reviewed fixes, rerun the complete matrix, and obtain a new whole-branch `Ready: YES` verdict before publication.

**Base:** `dbcbb79e8aee9e22dceb8551d1dc7aa5cc5eb9ec`, plus this plan commit.

**Architecture:** Six isolated Luna implementation branches prevent shared-worktree interference. Restore findings remain together because row admission, publication durability, recovery-state retirement, and owner-sentinel cleanup share one state machine. After scoped Sol approvals, merge the branches into `integration/devin-issues-2026-09-01`, resolve any cross-branch conflicts without weakening reviewed invariants, rerun the combined matrix, and dispatch a fresh Sol whole-branch reviewer.

## Global constraints

- Do not push, open or merge PRs, modify `master`, delete worktrees, or delete test artifacts from worker/reviewer tasks.
- Preserve the declared Rust 1.77 MSRV and target-gated macOS/Windows compilation.
- Diagnostics must never persist raw credentials, filesystem paths, source/target text, glossary content, prompt text, or remote response bodies.
- A durable mutation must not be reported as failed because of later optional reads or cleanup.
- Restore rejection limits must apply before attacker-controlled collections are fully materialized.
- Restore success becomes externally visible only after published data and required parent-directory metadata are crash-durable.
- Asynchronous frontend results and insertion shortcuts must prove ownership of the current segment/request at event time.
- Parser ambiguity on localization-bearing returned-root syntax fails closed; it must not silently omit content.

## Task 1 — persistent diagnostic privacy

**Owned surfaces:** `src/lib/api.ts`, backend diagnostic command/logging types, `src-tauri/src/resilience.rs`, `src-tauri/src/watcher/**`, MT provider error construction, backup/project command error presentation, and focused tests.

- Add a failing production-boundary test proving arbitrary backend errors containing paths/source/target/glossary/response-body sentinels cannot reach `record_backend_failure` or the persistent log.
- Replace unrestricted error forwarding with fixed operation/category codes and allowlisted opaque context. UI-visible errors may remain useful, but the persistent diagnostic envelope is independently redacted.
- Ensure watcher Info/Error logging uses opaque project identifiers or fixed categories, never project paths.
- Ensure MT provider errors never retain raw response bodies. Preserve status/provider classification without response content.
- Audit every changed diagnostic callsite for paths, text, credentials, prompts, and glossary data.

## Task 2 — hostile restore admission and crash-durable publication

**Owned surfaces:** `src-tauri/src/db/project_backup.rs` and focused restore fixtures/tests.

- Add a failing archive test whose JSON table exceeds `MAX_TABLE_ROWS` using tiny rows; prove rejection occurs during streaming/bounded deserialization before a full `Vec` is materialized.
- Apply per-table and aggregate row limits while decoding attacker-controlled archive JSON. Do not rely on the trusted writer's row check.
- Add durability probes/fault injection for extracted file sync, published directory sync, and destination-parent sync on same-device and cross-device paths.
- Retain journal/marker recovery state until the destination contents and relevant parent metadata are synced. Preserve no-replace and ownership invariants.
- Make owner-sentinel retirement incapable of converting a committed restore into a caller-visible failure. Either retire it before the final recoverability boundary or make post-success cleanup best-effort with fixed diagnostics; never remove all recovery state and then return failure.
- Preserve rollback, idempotent recovery, reservation/lock ownership, collision rejection, and Windows/macOS portability.

## Task 3 — TM/context request ownership and insertion safety

**Owned surfaces:** `EditorView`, `tmStore`, `editorStore`, `TargetEditor`, `useKeyboardShortcuts`, and focused component/store tests.

- Reproduce A-to-B selection races where A's late TM/context response arrives after B and where stale A matches remain visible immediately after navigation.
- Bind match/context requests to current project/file/segment identity plus a unique request token. Clear or mark prior results non-actionable synchronously on selection/filter/search replacement.
- Reject late responses unless their exact request and current selection still match.
- At button and shortcut event time, verify the match belongs to the current segment/request before inserting. `Ctrl/Cmd+R` must never save stale inserted content.
- Preserve valid keyboard ownership, editor dirty state, and normal match navigation.

## Task 4 — character create/import/speaker mutation barriers

**Owned surfaces:** `src/stores/characterStore.ts`, character store/view tests, and only directly required callers.

- Reproduce pre-mutation and mutation-overlap list loads for create, import, and speaker assignment.
- A durable create/import must return success and publish/reconcile its card even if a same-project load begins meanwhile; an older snapshot must not erase it.
- Advance/reconcile the shared mutation barrier for create, import, and speaker mutations. Speaker snapshots must not overwrite a newer committed mapping.
- Preserve save ownership, shared-card reconciliation, delete barriers, restore visibility, and project switching behavior.

## Task 5 — Lua chained-assignment fail-closed parsing

**Owned surfaces:** `src-tauri/src/parser/lua_table.rs` and parser tests.

- Add a failing regression for `t.ok = "A"; t.nested.value = "B"; return t` and equivalent returned-root chains.
- Distinguish irrelevant syntax from a localization-bearing unsupported chained left-hand side. Return a clear parser error instead of `Ok(None)` when the chain belongs to the returned root.
- Preserve supported dotted keys, numeric/string key identity, escapes, multiline input, comments, and exact source-byte round trips.

## Task 6 — toast replacement lifecycle

**Owned surfaces:** `src/components/ui/Toast.tsx` and toast tests.

- Reproduce same-duration dedupe replacement near the original timer expiry.
- Restart dismissal ownership/timer and reset exiting state when a deduped toast is replaced, while preventing duplicate visible items.
- Preserve stable announcement semantics and explicit dismiss behavior.

## Integration and final gates

1. Require each Luna branch to report exact base/head, RED/GREEN evidence, full affected suites, static checks, and artifacts.
2. Dispatch one scoped Sol review per branch. No branch with a Critical/Important finding may merge.
3. Merge approved branches into the integration branch. Resolve cross-branch conflicts, especially diagnostic privacy versus restore error handling, with both rulings intact.
4. Run frontend tests, typecheck, lint, build, release tests, Rust library/tests, Clippy with warnings denied, release-version validation, workflow action/secret audit, branch ancestry, diff/index/status checks.
5. Generate a new exact-SHA whole-branch package and dispatch a fresh Sol reviewer. Only `Spec: PASS`, `Quality: APPROVE`, `Ready: YES` permits push/PR/merge.

## Review rulings

Ruling: persistent diagnostics carry fixed redacted categories and opaque identifiers, not arbitrary display errors — cost if wrong: paths and customer translation/glossary content enter durable support logs.

Ruling: archive row limits are enforced while decoding, before attacker-sized collections are allocated — cost if wrong: a bounded ZIP can still exhaust several gigabytes of memory.

Ruling: restore recovery state retires only after content and parent metadata are synced, and optional sentinel cleanup cannot reverse reported success — cost if wrong: power loss leaves committed rows without files, or users retry an already-committed restore.

Ruling: TM/context results and insertion commands are owned by the exact current segment/request at completion and event time — cost if wrong: segment A's translation can be saved into segment B.

Ruling: all durable character mutations participate in list-snapshot invalidation/reconciliation — cost if wrong: successful creates/imports/mappings disappear and retries duplicate durable data.

Ruling: unsupported returned-root Lua assignment chains fail closed — cost if wrong: localization content is silently omitted from import/export.

Ruling: deduped toast replacement starts a new lifecycle — cost if wrong: a fresh error can disappear on the prior message's timer.
