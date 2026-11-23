# Current state and recovered lane

> **Update 2026-09-09 (root):** Wave A is three of four complete on
> `integration/attack-plan`. A1 (L02-05C) reviewed and integrated at `7053008`,
> bringing the schema-10 presence foundation with it — the branch must not
> reach `master` before the B6 gate. A2 (L14-03) integrated at `f5c0f05` with
> two recorded residuals (unjournaled link rows; destination-file policy). A3
> frozen at `bc8028f` after independent review with three root decisions
> recorded inline. A4 (L06-04B) is active: the 4,072-line engine was found
> untracked in an abandoned worktree, checkpointed as `ac56cd8`, and a worker
> is finishing it. Full workspace at `f5c0f05`: 866 Rust tests, 785 frontend.
> The rest of this document describes the state before that update.


Snapshot prepared September9,2026. Integration worktree: `B:\housecat\.worktrees\attack-integration`, branch `integration/attack-plan`. The root `B:\housecat` checkout is an older milestone and is not the active development tree. Consult [live STATUS](../implementation/attack/STATUS.md) for subsequent changes.

## Recovered L02-05C lane

The worker stopped because of an execution usage limit. Root inspected its worktree and preserved the entire interrupted service change in `46d8052` (`wip(edit): preserve interrupted V1 presence safety implementation`):437 insertions/94 deletions in batch_edit.rs. This is a recovery checkpoint, not accepted implementation.

- Worktree: `B:\housecat\.worktrees\attack-v1-presence-safety`.
- Branch: `attack/v1-presence-safety`, accepted foundation base20ef156.
- Binding task: [L02-05C](../implementation/attack/packets/L02-05C.md).
- Resumed worker: `l02_integrity` confirmed availability and ownership after restart.
- Root initial test session31187 exited101: four compile errors, comprising a pooled-connection borrow and three old Option-style test assertions after introducing OperationState.
- Log: `B:\housecat\artifacts\attack\v1-presence-recovery-01\initial-tests.log`.
- Next worker actions: fix those exact compile errors, add the packet's missing adversarial tests, finish semantics, commit, then return source ownership for root Cargo and independent review.
- Root command: `cargo test --locked --offline -p housecat-core services::batch_edit::tests` in that worktree, using the shared target only under the root Cargo lease.
- Do not integrate the WIP checkpoint or expose present-empty producers before the joint gate.

## Verified product progress

Native UI now has adaptive dock allocation, correctly measured virtual rows, compact narrow columns, standard Tab/Shift+Tab and native Enter activation. Completed recovery presentation fully dismisses. Both toolbar and Ctrl+K palette Undo were executed natively after dismissal, with independent SQLite comparisons proving the exact restoration and unchanged unrelated records. Safe recovery close also has native evidence.

Evidence: [keyboard/dismissal/Undo](../acceptance/competitive/2026-09-09-native-keyboard-and-dismissal.md), [compact columns](../acceptance/competitive/2026-09-09-native-compact-columns.md), [safe close/density](../acceptance/competitive/2026-09-09-native-close-and-density.md).

Limit: the narrow fixture still shows only two complete rows. Native IME, screen-reader, full zoom/theme/window matrix and measured rival productivity remain open. Actual Undo receipt application does not imply acknowledgement of the newly created Undo dispatch.

## Isolated storage foundation

Source through20ef156 received independent review after fixes for pre-bootstrap schema9 admission, exact presence declarations and preserving valid preexisting present-empty pairs. Corrected migration56/56 and desktop batch11/11 checks pass. Headless groups pass across their initial run and a targeted MCP catalogue correction; initial full core742/747 plus corrected migration results are not a claimed fresh full-suite pass.

See [foundation evidence](../acceptance/competitive/2026-09-09-target-presence-foundation.md). Foundation branch now also contains the test-only6bc3f61 MCP catalogue correction. Required service, parser, archive, adapter and frontend changes prevent standalone release.

## Active work and known blockers

| Work | Authoritative location | Remaining acceptance |
|---|---|---|
| V1 presence safety | attack-v1-presence-safety; L02-05C | Compile recovery, new-request/no-write checks, revision-before-projection tests, exact replay, independent review |
| DOCX target engine | attack-docx-target-engine; L06-04B | Canonical graph codec, source-derived shell identities, writer, coverage, output oracles, public wiring later |
| DOCX hash contract | attack-docx-contract-shells | Exact shell domains/ranges, SDT writing schedule, self-closing handling, projection context and independent transcript |
| DOCX fixture oracles | fixture27d6408 | Correct wrong-namespace false acceptance and remove verifier expected-value writes; root counterexample retained |
| Archive successor | proposal f93d60c and later corrections | Shared-card history authorization, registered FTS derived effects; final review, storage/version allocation and implementation |
| Current restore rollback | qa_terminology isolated lane | Reproduce changed child under unchanged parent; preserve rows/assets/journal; independent review and Rust tests |

No actual competitive observation has certified parity/superiority. The complete programme continues beyond these immediate foundations.
