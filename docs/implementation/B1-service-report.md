# B1 shared edit service foundation report

> Historical workstream report. The sections below describe the service author's checkpoint, not the final repository state. During the UI migration, the desktop normal save/confirmation adapter and frontend receipt handling landed. At the 2026-09-07 Claude handoff, the user requested semantic commits for the remaining CLI single-edit and MCP segment-update adapters. Durable draft recovery and global batch-writer migration remain incomplete; consult `IMPLEMENTATION_GUIDE_CLAUDE.md` and Git for final adapter verification.

**Status:** Core service foundation implemented. B1 remains incomplete until adapter routing, durable draft creation/recovery, frontend receipt handling, and existing batch-mutation migration are finished.

## Implemented scope

- Added shared operation types for revision tokens, operation and actor identity, explicit keep/set patches, a deterministic note-append intent, complete voice assignments, full segment snapshots, edit receipts, and applied/conflict/rejected outcomes.
- Added strict serde contracts for edit requests, patches, voice assignments, draft keys, snapshots, and receipts. Unknown request fields, invalid enums, and nested match/note data that would be silently discarded are rejected during deserialization.
- Added a connection-scoped operation repository. It reads exact snapshots without the legacy segment decoder's JSON fallbacks, performs revision-token conditional updates, writes operations and full before/after changes, links legacy target/match history to the operation and edit revision, and acknowledges only the matching pending draft operation/generation.
- Added `services::edit::apply_edit` with one `IMMEDIATE` transaction from read through commit. It provides canonical request identity, SHA-256 integrity, replay after response loss, operation-ID reuse rejection, durable conflicts/domain rejections, actor/input validation, lock policy, semantic no-op receipts, CAS updates, exact audit snapshots, compatibility history, and generation-safe draft acknowledgement. A public canonical-request serializer gives the future draft journal the exact bytes the acknowledgement verifies. Note appends carry only stable content/type intent; the service assigns the trusted actor, UUID, and timestamp inside the transaction after replay lookup, so retrying one operation ID keeps the same canonical identity.
- Added the crate-private planned-change primitive required by later B2/B3/B6 services so their computed snapshots can share one caller-owned transaction without reopening a pooled connection.
- Added file-backed operation integrity coverage for same-ID replay/reuse, deterministic append retry after an intervening note, restart recovery, stale and simultaneous writers, note lost-update prevention, injected late-history rollback, lock/unlock/no-op behavior, exact full snapshots including voice provenance, invalid voice assignments, draft acknowledgement races, revision bounds, strict request decoding, and malformed stored notes/match/voice/operation data.

## Independent review findings

Independent review found two data-integrity defects after the initial 11-test green run:

1. A draft acknowledgement matched only operation ID and generation. A matching status-only or semantic no-op request could therefore delete `latest_target` text that the operation never applied. The new rule also requires the exact canonical frozen request; exact-generation deletion additionally requires `latest_target` to equal the applied snapshot target. Otherwise the receipt advances the base revision, clears only the completed pending marker, and retains the target as `dirty`.
2. Legacy revision provenance was inferred from the resulting snapshot's retained `match_info`. A human target correction after MT could be mislabeled `mt`. Single edits now derive provenance from the current patch: target-only edits are human, while a newly supplied machine/TM match carries MT/import provenance. Planned operations carry an explicit legacy source type.

Both new regressions were temporarily run against the pre-fix behavior and failed for the intended reasons: the no-op acknowledgement removed the only draft row, and the human correction produced `source_type='mt'`. After restoring the fixes, the complete operation suite passed.

A later CLI review found that client-side note-array reconstruction generated a fresh note ID and timestamp on every retry, causing the same operation ID to have a different canonical request. The service now accepts an `append_note` intent and materializes its identity and timestamp only on first application. The focused regression was run with append materialization temporarily disabled and failed because no note was persisted; after restoring the implementation, a retry following an independently appended note replays the original receipt without duplicating or losing either note.

The service consumes the separately implemented schema-v6 migration and `synchronous=FULL`/immediate transaction foundation. It does not modify schema or migration files.

## Remaining B1 integration

- Desktop, CLI, and MCP single-edit adapters still need to deserialize the shared request and return the same `ApplyOutcome`. Existing direct target/status/note/lock/voice repository mutation entry points remain reachable until that routing lands.
- The desktop still needs durable draft creation/update/recovery, one in-flight operation per generation, same-ID retry after restart, and receipt-aware navigation/confirmation behavior. This foundation only implements the transaction-side acknowledgement rule.
- Existing sequential find/replace, pretranslation, propagation, confirmation, clear-all, reimport, and other batch paths still need service-owned atomic plans or gating under their later milestone owners.
- The separately implemented serialized `Segment` revision token is available to adapters; each adapter still needs to carry it through its edit contract and stale-write response handling.
- Cross-surface contract tests and frontend close/race tests remain required before B1 can be called complete.

## Verification

All commands run from `B:\housecat\.worktrees\match-plan` with `CARGO_TARGET_DIR=B:/housecat/target`.

| Command | Result |
| --- | --- |
| Two focused P1/P2 tests with the reviewed guards temporarily reverted | EXPECTED FAIL: unsafe no-op acknowledgement produced `QueryReturnedNoRows`; retained MT metadata produced `mt` instead of expected `human`. Production fixes were restored immediately afterward. |
| Focused deterministic append test with note materialization temporarily removed | EXPECTED FAIL: no note was persisted (`0` notes instead of `1`). Production implementation was restored immediately afterward. |
| `cargo test -p housecat-core --test operation_integrity -- --test-threads=1` | PASS after all restorations: 14 tests, 0 failures; existing warnings only. |
| `cargo test -p housecat-core --lib` | PASS: 334 tests, 0 failures; existing warnings only. |
| `git diff --check -- <owned B1 files>` | PASS. |

No native build, full workspace test, adapter edit, UI edit, schema edit, migration edit, or commit was performed in this workstream.
