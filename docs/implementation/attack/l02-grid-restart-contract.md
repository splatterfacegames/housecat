# L02-04 contract: atomic grid propagation and restart recovery

Status: proposed contract only. No production or schema edit is authorized by this document.

Source inspected: `B:\housecat\.worktrees\attack-integration` with the accepted L02 store path integrated through `da5a667` and the L02-02 core types and service present in the integration tree. L02-03 remains binding. The current integration checkout contained unrelated work from other lanes; none of it is part of this proposal.

## User outcome

The grid action may select more than one donor group. For example, donor A supplies `ja-A` to blank targets B and C while donor X supplies `ja-X` to blank target Y. One click produces one durable operation. Either B, C, and Y all commit, or none commits. A later exact undo uses that one original operation ID and restores every changed target's complete prior editable snapshot while retaining monotonic revisions.

If the database commits but the desktop response is lost, reopening the application finds the exact operation and receipt. If the application stops after durably recording the request but before applying it, reopening finds the exact request and retries the same operation ID. It never substitutes a newly inferred grid plan or an older operation.

## Current path and limitations

The current grid path is:

`SegmentGrid.handleBatchPropagate` -> `useEditorStore.batchPropagate` -> one `segmentApi.updateTarget` call per target -> Tauri single-segment update -> edit service/repository -> locally predicted store publication.

`batchPropagate` groups loaded rows with `source.trim().toLowerCase()`, chooses the first unlocked row with a nonempty target as each donor, skips nonempty or locked peers, reserves target mutations, and then executes targets sequentially. It can commit an early group or target and fail a later one. Its result explicitly represents partial success. It does not use a durable aggregate operation ID, a canonical aggregate receipt, or exact undo.

The L02-02 core contract cannot represent this aggregate safely:

- `BatchEditIntent::Propagation` contains exactly one donor and one donor revision.
- `apply_segment_batch` requires every requested patch to set that donor's target and requires every target to match that donor's normalized source.
- `BatchEditReceipt` is a flat ordered target receipt. That is sufficient for exact undo, but the request has no way to bind different targets to different donors.
- `undo_segment_batch` accepts only an original `edit_segment_batch` schema-1 request. It must be extended deliberately before it can undo a new grid operation kind.
- `OperationRepository::find_operation` looks up only a known operation ID. The frontend loses its pending IDs and requests on a full process restart.
- `operations` contains only terminal outcomes. It has no pre-apply dispatch record or delivery acknowledgement. A latest-history heuristic cannot distinguish a lost response from an application stop before apply, and can incorrectly choose an older operation.
- The existing frontend `pendingPropagationOperation` and `pendingUndoOperation` make uncertain retry safe only while the JavaScript store remains alive.

## Frozen grid request and receipt

Do not extend the schema-1 single-donor request with optional fields. Add a separate operation kind and request so old canonical JSON and replay checks remain byte-for-byte compatible.

Proposed Rust types in `crates/housecat-core/src/models/batch_operation.rs`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationTarget {
    pub file_id: Uuid,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationGroup {
    pub donor_file_id: Uuid,
    pub donor_segment_id: Uuid,
    pub donor_expected_revision: RevisionToken,
    /// Exact raw source observed when the group was selected. The core, not
    /// the caller, derives the normalized comparison value from this text.
    pub donor_expected_source: String,
    pub targets: Vec<GridPropagationTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub project_id: Uuid,
    /// None is project-wide; Some(file) confines every donor and target.
    pub scope_file_id: Option<Uuid>,
    /// Caller order is canonical. Receipt order is group order, then target order.
    pub groups: Vec<GridPropagationGroup>,
}
```

The desktop request in `src-tauri/src/commands/batch_edit.rs` is the same shape minus `actor_id`; the adapter injects `ActorId("desktop:local")`. The Tauri command is `apply_grid_propagation_batch`. TypeScript mirrors the snake-case shape in `src/types/batchOperation.ts`, and `batchEditApi.applyGridPropagationBatch` uses silent invocation context with the request project ID. Unknown fields are rejected at the desktop and core serde boundaries. Revisions must be nonnegative Rust tokens and JavaScript safe integers.

The durable operation metadata is:

```text
kind = "edit_segment_grid_batch"
request_schema = 1
actor_id = "desktop:local" for the desktop adapter
```

Desktop wire example:

```json
{
  "operation_id": "11111111-1111-4111-8111-111111111111",
  "project_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "scope_file_id": null,
  "groups": [
    {
      "donor_file_id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
      "donor_segment_id": "aaaaaaaa-0000-4000-8000-000000000001",
      "donor_expected_revision": 4,
      "donor_expected_source": "Open file",
      "targets": [
        {
          "file_id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
          "segment_id": "aaaaaaaa-0000-4000-8000-000000000002",
          "expected_revision": 7
        }
      ]
    },
    {
      "donor_file_id": "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
      "donor_segment_id": "dddddddd-0000-4000-8000-000000000001",
      "donor_expected_revision": 2,
      "donor_expected_source": "Save file",
      "targets": [
        {
          "file_id": "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
          "segment_id": "dddddddd-0000-4000-8000-000000000002",
          "expected_revision": 3
        }
      ]
    }
  ]
}
```

The response remains the existing:

```ts
type BatchEditResponse = {
  operation_id: string;
  outcome:
    | { applied: { operation_id: string; value: BatchEditReceipt } }
    | { conflict: { entity_ids: string[] } }
    | { rejected: { code: string; message: string } };
};
```

`BatchEditReceipt` and `SegmentChangeReceipt` do not change. `changes` contains every requested target in canonical flattened order, including a no-op if a future compatible grid policy permits one. Donors are never receipt changes because the operation never mutates donors. Before/after snapshots come only from the transaction and are stored once as the canonical public outcome; replay and discovery deserialize that same stored outcome and never reconstruct it from live rows.

The TypeScript result returned by `batchPropagate` becomes:

```ts
interface GridPropagationResult {
  projectId: string;
  scopeFileId: string | null;
  operationId?: string;                 // present only for a durable applied result
  donorIdentities: SegmentIdentity[];
  targetIdentities: SegmentIdentity[];  // includes every receipt target
  propagated: number;                   // receipt entries with changed=true
  skipped: number;                      // fixed before dispatch; never a partial-failure count
  failed: number;                       // 0 or all requested targets
  operationToken: string;
  projectSessionToken: number;
}
```

`PropagationResult` and `GridPropagationResult` should implement a common internal undoable record containing project, scope, operation ID, target identities, operation token, and project-session ownership. `undoLastPropagation` continues to send one `UndoSegmentBatchRequest`; it does not loop over donor groups.

## Core validation and transaction policy

Add `apply_grid_propagation_batch` to `crates/housecat-core/src/services/batch_edit.rs`. It opens one `TransactionBehavior::Immediate` transaction for all groups and calls `apply_planned_changes` exactly once with the flattened target plan.

Validation is deterministic and occurs before the first segment update:

1. Validate the scoped actor and require at least one group and at least one target per group.
2. Reject negative revisions. Reject duplicate donors, duplicate targets across the entire request, any donor included as any target, and two donor groups whose core-normalized source is equal in the declared scope.
3. Load every donor and target through the existing `load_live_segment` join. Require `segments.project_id`, `segments.file_id`, and `project_files.project_id` to agree with the declared project, requested file IDs, and optional file scope.
4. Collect revision conflicts from every donor and target in canonical order and return one durable `Conflict` with zero row changes.
5. Require each donor's raw source to equal `donor_expected_source`. This closes the gap where source reconciliation changes source text without advancing the editable revision. Derive group normalization in the core with the existing schema-1 rule, `source.trim().to_lowercase()`; the frontend value is never accepted as a normalized authority.
6. Require the donor to be unlocked and to have a nonempty, NUL-free target. Require every target to be unlocked, currently empty, and core-normalization-equal to its donor. A target filled after grid selection becomes a revision conflict when its revision advanced; a malformed caller that selected an already nonempty target is rejected as `target_not_empty`.
7. Derive each target's after snapshot in the core: preserve all other editable fields, set `target` to that group's live donor target, and set `status` to `draft`.
8. Apply all planned changes, operation history rows, legacy revision rows, terminal operation outcome, and dispatch-ledger completion in the same transaction. An injected failure at any target or journal row rolls back all target changes and the terminal outcome; the already staged dispatch remains pending for exact retry.

Proposed stable rejection codes include `empty_grid`, `empty_group`, `duplicate_donor`, `duplicate_target`, `donor_is_target`, `duplicate_source_group`, `donor_not_found`, `target_not_found`, `donor_scope_mismatch`, `target_scope_mismatch`, `donor_source_changed`, `invalid_donor_target`, `donor_locked`, `segment_locked`, `target_not_empty`, and `source_mismatch`. Revision mismatches are `Conflict`, not rejection.

Same-operation replay requires exact canonical request JSON, actor, kind, schema, checksum, public outcome, and journal agreement. Reordering groups or targets changes request identity. Reusing the operation ID with any different request returns `operation_id_reused` without writes.

Extend `undo_segment_batch` to accept an applied original operation of either:

- `edit_segment_batch`, request schema 1; or
- `edit_segment_grid_batch`, request schema 1.

It strictly decodes the matching canonical request type, verifies project/actor/kind/schema/checksum/outcome/history, preflights every original receipt target against its `after` revision and complete editable state, and restores only `changed=true` targets. Any changed, missing, or out-of-scope original target conflicts or rejects the whole undo. Donor changes after propagation do not block undo because donors were read guards, not changed entities. Undo revisions remain monotonic and use the undo actor.

## Required restart ledger and migration

A schema migration is required for exact restart recovery. Merely listing `operations` is insufficient: that table has only terminal operations and the client-generated request identity is otherwise lost if the process stops before a terminal row is committed. Selecting the latest old operation would violate exact retry.

Bump `SCHEMA_VERSION` from 8 to 9 and add this table through `crates/housecat-core/src/db/schema.rs` and `crates/housecat-core/src/db/migrations.rs`:

```sql
CREATE TABLE operation_dispatches (
    operation_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'completed')),
    created_at TEXT NOT NULL,
    completed_at TEXT,
    acknowledged_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CHECK ((state = 'pending' AND completed_at IS NULL) OR
           (state = 'completed' AND completed_at IS NOT NULL))
);

CREATE INDEX idx_operation_dispatches_recovery
    ON operation_dispatches(project_id, actor_id, acknowledged_at, created_at, operation_id);
```

Do not alter the existing `operations` or `operation_changes` layouts. Existing databases migrate with an empty dispatch ledger; their prior terminal propagation history remains discoverable from `operations`, while no pre-upgrade request is falsely labeled unacknowledged.

Every direct propagation, grid propagation, and propagation undo follows this lifecycle in the core service, so desktop, CLI, and future MCP adapters cannot bypass it:

1. Canonicalize the request and commit an `operation_dispatches(state='pending')` row in a short transaction before the data transaction. An existing exact pending row is idempotent. The same ID with different metadata or JSON is rejected.
2. Run the existing immediate data transaction. Terminal applied, conflict, or rejected outcomes insert the immutable `operations` row and set the matching dispatch row to `completed` in that same transaction. A database error rolls back the data transaction and leaves the exact pending request.
3. Return the canonical outcome. After the store has validated and reconciled it, call `acknowledge_batch_operation`. Acknowledgement sets `acknowledged_at`; it does not delete operation history or remove exact undo availability. Repeated acknowledgement is idempotent.
4. A transport failure never acknowledges. `settleEditorWrites` continues to refuse handoff while an in-memory uncertain request has not been reconciled. A process restart uses the ledger instead of frontend memory.

Add repository methods in `crates/housecat-core/src/db/operation_repo.rs` to stage/verify a dispatch, mark it completed within the terminal transaction, acknowledge it with project-and-actor checks, list unacknowledged dispatches in `(created_at, operation_id)` order, and enumerate the latest propagation/undo history. All stored JSON and hashes use the same strict canonical verification as operation replay. Corrupt or mismatched dispatch/operation pairs are hard errors, never silently skipped.

## Discovery API and restart behavior

Proposed core request and response:

```rust
pub struct DiscoverBatchRecoveryRequest {
    pub project_id: Uuid,
    pub actor_id: ActorId,
}

pub struct BatchRecoveryState {
    pub unacknowledged: Vec<RecoverableBatchOperation>,
    pub latest_propagation: Option<RecoveredPropagation>,
}

pub enum RecoverableBatchOperation {
    Pending {
        operation_id: OperationId,
        request: RecoverableBatchRequest,
    },
    Completed {
        operation_id: OperationId,
        request: RecoverableBatchRequest,
        outcome: ApplyOutcome<BatchEditReceipt>,
    },
}

pub enum RecoverableBatchRequest {
    Direct(BatchSegmentEditRequest),
    Grid(GridPropagationRequest),
    Undo(UndoSegmentBatchRequest),
}

pub struct RecoveredPropagation {
    pub operation_id: OperationId,
    pub kind: RecoveredPropagationKind,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    pub donors: Vec<RecoveredSegmentIdentity>,
    pub targets: Vec<RecoveredSegmentIdentity>,
    pub receipt: BatchEditReceipt,
    pub undo_state: RecoveredUndoState,
}

pub struct RecoveredSegmentIdentity {
    pub project_id: Uuid,
    /// Always present for schema-1 grid requests. A missing/deleted target from
    /// a legacy project-wide direct request has no durably stored file ID.
    pub file_id: Option<Uuid>,
    pub segment_id: Uuid,
}

pub enum RecoveredUndoState {
    Ready,
    Conflicted { entity_ids: Vec<Uuid> },
    Undone { undo_operation_id: OperationId },
}
```

`discover_batch_recovery` runs in one read transaction. It filters by the injected actor and declared project, strictly decodes every returned request/outcome, validates checksums and journals, and never rebuilds a receipt from current segments. Current rows are consulted only to derive/verify composite file identity and `Ready` versus `Conflicted`. A legacy project-wide direct request did not store target file IDs; discovery derives them only when the target still exists and otherwise returns `file_id=None` with a conflict. `latest_propagation` is the newest applied direct or grid propagation in the project; it does not fall back to an older propagation after a newer one was successfully undone. A successfully applied undo yields `Undone`.

Desktop commands are `discover_batch_recovery` and `acknowledge_batch_operation`; request structs omit actor and the adapter injects `desktop:local`. The discovery response adapter removes actor fields from nested requests before serialization. Browser calls explicitly report durable batch recovery unavailable.

On desktop project open, after project rows are loaded but before editable native authority is released, the editor store performs recovery for the captured project session:

1. Process unacknowledged records oldest first. Retry a `Pending` record with its exact stored request and operation ID. Reconcile a `Completed` record from its stored canonical outcome. Never infer replacement donors or targets from the reloaded grid.
2. Acknowledge a record only after response identity and receipt validation and session-safe reconciliation. A lost acknowledgement is harmless and repeats on the next open.
3. Loaded database rows remain the committed row authority after restart; recovery does not paste historical receipt snapshots over them. The receipt supplies operation identity, counts, target membership, and exact undo history.
4. Publish `lastPropagation` only for the recovered latest propagation when `undo_state=Ready`, the original project session still owns the open project, and all target composite identities match. `Conflicted` produces an actionable non-destructive message and no enabled undo. `Undone` clears matching undo UI. A late discovery result cannot mutate a replacement project/session or clear its error.
5. Keep native editing authority closed if discovery, strict decoding, or pending replay fails. The user can retry recovery; the store retains the exact recovery record. Graceful close/handoff continues to fail while an in-memory uncertain operation is unresolved. An unexpected process stop is recoverable because schema 9 already holds the exact request; a later policy allowing graceful close in this state needs separate approval.

Normal acknowledged propagation is still returned as `latest_propagation` after restart, so exact undo is durable beyond the toast lifetime. `acknowledged_at` records response reconciliation; it does not mean the propagation is no longer undoable.

## Store queue and publication contract

Replace the implementation of `editorStore.batchPropagate`; do not call `segmentApi.updateTarget` from this action.

- Compute the deterministic donor groups and skipped count synchronously from active rows in the current project/file scope. Preserve current donor selection: in each group of more than one row, use the first loaded active, unlocked row with a nonempty target. Preserve current overwrite policy: other nonempty rows and locked peers are skipped, and only empty unlocked peers become targets. A multi-row group with no donor contributes its full row count to `skipped`; a singleton contributes zero, matching the current action. The chosen donor is not counted as propagated or skipped. If the complete plan has no targets, return without creating a durable request.
- Freeze every donor and target composite identity before yielding. Register target and lock mutation keys for all donors and targets into one `enqueueGroupedMutation` barrier, capture every predecessor tail, and reserve all target publication versions before awaiting predecessors.
- After predecessors settle, revalidate project session, file scope, native `canEditEditor` and `canSaveEditor` authority, identities, locks, donor raw source, group normalization, empty targets, and revisions. Only this queue's acknowledged predecessor writes may advance donor/target revisions or donor target baselines. External changes become core conflicts.
- Construct one canonical `GridPropagationRequest` after predecessor acknowledgement and persist it through the dispatch lifecycle before data mutation. A duplicate click while the request has never dispatched is not a retry. A genuinely uncertain request retries only its exact operation ID and frozen JSON.
- Treat direct propagation, grid propagation, and undo pending states as one overlapping mutation authority. A conflicting new mutation cannot bypass an uncertain record; normal later saves queue behind an in-flight grid barrier.
- On `Applied`, merge only receipt `after` snapshots into exact loaded target identities still owned by the original project session and target mutation versions. Preserve a newer current draft when it differs from the receipt `before.target`. Do not synthesize status, revisions, counts, or a partial subset.
- On `Conflict`, `Rejected`, malformed response, or transport error, make no speculative target changes. `failed` is either zero or the number of requested targets; the UI no longer reports “partially completed.” Error publication is gated to the invocation's current project session.
- The grid operation produces one durable undoable record. A stale toast or toolbar completion cannot undo a newer direct or grid propagation.

`SegmentGrid.tsx` is owned by L11. L02 should publish the result and an undo callback contract; L11 or a coordinator patch changes the toast wording from partial-success semantics and adds the exact-ID undo action. L02 must not silently edit this component under editor-store ownership.

## Required failing and acceptance tests

Preserve pre-fix evidence before implementation.

| Test | Fixture/action | Required oracle |
|---|---|---|
| Old partial grid failure | Two donor groups with B/C/Y targets; inject failure on Y after an earlier `updateTarget` | Current code leaves at least one earlier target changed. New core operation leaves B/C/Y and operation history all unchanged except the durable pending dispatch. |
| One transaction across donors | Apply A -> B,C and X -> Y | One operation ID, one applied receipt ordered B,C,Y, three history rows, donors unchanged. |
| Donor revision conflict | Advance X after request capture | One conflict naming X; B/C/Y unchanged and no change rows. |
| Donor source-only change | Change A source without advancing editable revision | Whole request rejected `donor_source_changed`; no target changes. |
| Normalization mismatch | Put one target in a group whose source differs after core normalization | Whole request rejected `source_mismatch`; no target changes. Include Unicode case expansion and composed/decomposed text to pin the schema-1 normalizer rather than assuming JavaScript and Rust agree. |
| Duplicate/cross-role IDs | Duplicate Y, use A as another group's target, duplicate normalized donor group | Stable rejection code and zero writes. |
| Exact rich undo | B/C/Y have distinct statuses, notes, staged, match, voice, lock state; propagate, close/reopen, undo by original ID | Every changed editable field equals its original snapshot, donors unchanged, revisions increase monotonically. |
| Whole undo conflict | Edit any original receipt target after grid apply | Undo conflicts as a whole and restores none. |
| SQL failure | Trigger failure on the second group's update and separately on a later history insert | No segment or terminal operation row commits; exact dispatch remains pending for retry. |
| Exact replay | Retry same ID/request, then same ID with reordered groups or changed donor/target | Same request returns byte-equivalent canonical public outcome; changed request returns `operation_id_reused`. |
| Crash before apply | Stage request, close database before data transaction, reopen and discover | `Pending` returns exact canonical request and ID; retry applies once. |
| Lost applied response | Apply successfully but drop adapter response before acknowledgement, close/reopen | `Completed` returns the exact stored receipt; loaded rows match DB; acknowledgement is idempotent. |
| Lost undo response | Undo successfully but drop response, close/reopen | Recovery reports the original as `Undone`; UI does not re-enable it; restored rows remain exact. |
| Normal restart undo | Apply, reconcile and acknowledge, close/reopen | Latest propagation is still `Ready` and can be undone by its original ID. |
| Recovery corruption | Alter dispatch hash/JSON/state, terminal metadata/outcome, or journal row | Discovery fails closed with zero writes and no reconstructed receipt. |
| Actor/project isolation | Seed other actor and project operations | Desktop discovery returns only `desktop:local` records for the declared project. |
| Queue ordering | Pending donor save -> grid batch -> later target save | Grid request uses only acknowledged predecessor revisions/targets; later save starts after the one shared barrier and wins publication. |
| Authority/session loss | Revoke native authority or replace project before dispatch/response/discovery | No unauthorized dispatch; no stale row/error/undo publication into the replacement session. |
| Draft during await | Edit a selected target draft while grid response is pending | Canonical row and revision advance from receipt; live draft text and dirty state remain. |
| Browser | Call grid apply or recovery without Tauri | Explicit durable-operation-unavailable result and zero speculative publication. |

The full restart tests must close every `Database` handle before reopening the file. A frontend mock that retains Zustand memory is not restart evidence. L15 should independently run the partial-failure, crash-before-apply, lost-response, exact-undo, authority, and stale-session cases.

## Ordered implementation slices

Each slice needs a committed L00 packet pinned to the then-current integration SHA.

1. **L02-04A — schema-9 dispatch ledger and repository lifecycle.** Own `db/schema.rs`, `db/migrations.rs`, and `db/operation_repo.rs` plus migration/repository tests. Add the table, strict stage/complete/ack/list operations, upgrade and compatibility fingerprints, rollback fixture, and pre-v9 open fixture. No frontend changes.
2. **L02-04B — atomic grid core and generalized exact undo.** Own `models/batch_operation.rs`, `services/batch_edit.rs`, their module exports, and core tests. Add the grid request, one-transaction service, dispatch lifecycle for direct/grid/undo, and strict undo/replay support for both original kinds. Do not add adapters yet.
3. **L02-04C — desktop and TypeScript wire.** Own `src-tauri/src/commands/batch_edit.rs`, `src/types/batchOperation.ts`, `src/lib/batchEditApi.ts`, their tests, and a shared wire fixture. Add grid apply, recovery, and acknowledgement adapters with injected actor. Root owns `commands/mod.rs` and `main.rs` registration.
4. **L02-04D — grid store migration.** Own `src/stores/editorStore.ts` and `.test.ts`. Replace per-target `batchPropagate` with one grouped durable request, receipt publication, shared pending authority, and common exact undo record. Preserve current direct propagation behavior and the accepted L02-03 adversarial suite.
5. **L02-04E — project-open recovery and visible undo.** Core discovery must already be accepted. Wire session-owned recovery before native editing authority is released. L02 owns store/API recovery state; L11 owns `SegmentGrid.tsx` toast/action text and host focus/authority integration; root supplies cross-owner registration glue. Prove a real close/reopen recovery and exact undo.
6. **L02-04F — cross-adapter publication, if separately authorized.** Reuse the same core request and actor policy in headless CLI/MCP. Do not claim cross-adapter parity from desktop tests alone.

Do not combine slices 1 and 4 or 2 and 5: the durable store must exist before callers rely on restart recovery, and the core transaction must pass independently before the frontend stops using the legacy loop.

## Verification commands for implementation packets

Run only after the relevant packet and Cargo lease are granted:

```powershell
cargo test -p housecat-core services::batch_edit::tests --target-dir B:\housecat\target-replay
cargo test -p housecat-core db::migrations::tests --target-dir B:\housecat\target-replay
cargo test --manifest-path src-tauri\Cargo.toml commands::batch_edit::tests --target-dir B:\housecat\target-replay
npm run typecheck
npm test -- --run src\stores\editorStore.test.ts src\lib\batchEditApi.test.ts
git diff --check
```

Record nonzero selected-test counts and exact exit codes. The native restart acceptance uses an isolated temporary project database, intentionally drops the first response/acknowledgement, closes all handles, reopens, discovers, retries or reconciles, and undoes. Browser tests and frontend mocks supplement that result but cannot replace it.

## Ownership and stop conditions

- L02 owns the core batch/recovery services, operation repository changes, batch API/types, and editor-store behavior described above.
- L00 owns the schema-version and central module/command registration patches and freezes operation kinds, request schemas, rejection codes, and migration order.
- L11 owns `SegmentGrid.tsx` presentation and native authority/focus integration.
- L15 owns independent integrity acceptance.
- No new dependency is required. Use existing serde, rusqlite, SHA-256, UUID, and operation-envelope machinery.

Stop and return to L00 if the chosen source normalizer changes, target overwrite policy changes, another lane changes schema 9, operation history gains a different delivery ledger, or native authority cannot remain closed through project-open recovery. Do not weaken the aggregate into separate donor transactions, infer a replacement request after restart, accept caller actor identity, reconstruct receipts from live rows, or claim the lane complete without the real restart oracle.
