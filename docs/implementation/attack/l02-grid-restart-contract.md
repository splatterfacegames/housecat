# L02-04 contract: atomic grid propagation and restart recovery

Status: evolving execution contract, reconciled through integration790f673. L02-04A/B/C packets supersede earlier proposal text. Schema/core and desktop wire are integrated; store and native restart delivery remain open. New production edits require the applicable root-frozen slice packet.

Original source inspection: integration through da5a667. The historical limitations below describe that baseline. Current source and acceptance: STATUS.md; accepted core608f91a integratedb370e0a; wire9a29815 integratedc8f7595 and registered790f673. Never implement a historical limitation as a desired constraint.

## User outcome

The grid action may select more than one donor group. For example, donor A supplies `ja-A` to blank targets B and C while donor X supplies `ja-X` to blank target Y. One click produces one durable operation. Either B, C, and Y all commit, or none commits. A later exact undo uses that one original operation ID and restores every changed target's complete prior editable snapshot while retaining monotonic revisions.

If the database commits but the desktop response is lost, reopening the application finds the exact operation and receipt. If the application stops after durably recording the request but before applying it, reopening finds the exact request and retries the same operation ID. It never substitutes a newly inferred grid plan or an older operation.

The schema/core can discover that state independently. The pinned shared host9e7e1e11209ab93a2dbb3af9da0d9ef75f7c0d51 now provides the native ownership lease. Desktop grid apply and read-only discovery are registered. Automatic recovery still requires its own session lifecycle, resume/ack adapters and native acceptance; these are not implemented by discovery alone.

## Original path and limitations (historical baseline)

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
- Native edit authority is not currently enforced by Rust. `src/lib/editorAuthority.ts` and `src/lib/nativeWorkspace.ts` keep renderer-local callbacks; `createNativeWorkspace` derives ownership from `boundHost.ownedPanelIds`. The commands in `src-tauri/src/commands/batch_edit.rs` receive only `State<AppState>` and inject `desktop:local`. At the pinned `tools-frontend-host-tauri` revision `2f7f0aedc6bde6215c0f6db99921a2f8357572f0`, `HostState` and `Registry` are private and the crate publicly exports only `init` and `host_codec`. Actor injection is attribution, not proof that the invoking native window currently owns `housecat.workspace`.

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

Bump `SCHEMA_VERSION` from 8 to 9 and add these objects through `crates/housecat-core/src/db/schema.rs` and `crates/housecat-core/src/db/migrations.rs`:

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

CREATE TABLE operation_dispatch_legacy (
    operation_id TEXT PRIMARY KEY,
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);

CREATE TABLE operation_dispatch_meta (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    installed_schema INTEGER NOT NULL CHECK (installed_schema = 9)
);
```

Do not alter the existing `operations` or `operation_changes` layouts. Migration 9 creates all three tables and the index in the same migration transaction, inserts every operation ID that already exists into `operation_dispatch_legacy`, and then inserts `(1, 9)` into `operation_dispatch_meta` before recording schema version 9. A fresh schema has an empty legacy table and the singleton installation row. A known schema-1 batch operation may lack a dispatch row only when its ID is in the migration snapshot. It remains available for strict terminal replay, latest-propagation discovery, and exact undo, but it is already considered delivered and is never returned as pending or acknowledged through the new ledger. A known batch operation created after migration 9 that has neither a matching dispatch row nor a legacy marker is corruption. These explicit markers avoid timestamp and SQLite `rowid` heuristics.

`operation_dispatch_meta` establishes migration provenance before SCHEMA_SQL can hide missing tables. For a recorded version below9, the migration atomically validates empty ledger state, snapshots existing operation IDs as legacy, installs the singleton and advances version. For a database already stamped9, a missing singleton is ambiguous even beside empty tables: fail admission without relabeling operations. Never infer legacy status from time, row order or missing dispatch metadata. With a valid singleton, only repairs that preserve independently established provenance are permitted, with backup before mutation; a missing recovery index is repairable, while missing legacy evidence beside existing operations is not assumed empty. L02-04A contains the exact admission and test rules; the former overstamped-v9 repair proposal is withdrawn.

Every direct propagation, grid propagation, and propagation undo follows this lifecycle in the core service, so desktop, CLI, and future MCP adapters cannot bypass it:

1. Canonicalize the request and open a short `TransactionBehavior::Immediate` staging transaction. Check `operations`, the legacy marker, and `operation_dispatches` in that order. An existing exact pending row is idempotent. An existing terminal operation must have either its exact completed dispatch or its legacy marker; pending-plus-terminal and unmarked terminal-without-dispatch are corruption. If no row exists, insert `operation_dispatches(state='pending')`. Although `IMMEDIATE` serializes writers, a uniqueness error still performs an exact reread and accepts only a pending row whose project, actor, kind, schema, hash, and canonical JSON all match byte for byte. Any mismatch is `operation_id_reused` and no data transaction starts.
2. Run the existing immediate data transaction. Terminal applied, conflict, or rejected outcomes insert the immutable `operations` row and any outcome-appropriate `operation_changes`, then conditionally complete the dispatch in that same transaction. The completion statement matches `operation_id`, `state='pending'`, project, actor, kind, schema, hash, and canonical request JSON and must affect exactly one row. Zero rows is corruption and rolls back the operation, journals, revision rows, and all segment changes. A database error also rolls back the data transaction and leaves the exact pending request.
3. Return the canonical outcome. After the store has validated and reconciled it, call `acknowledge_batch_operation`. Acknowledgement sets `acknowledged_at`; it does not delete operation history or remove exact undo availability. Repeated acknowledgement is idempotent.
4. A transport failure never acknowledges. `settleEditorWrites` continues to refuse handoff while an in-memory uncertain request has not been reconciled. A process restart uses the ledger instead of frontend memory.

Acknowledgement opens a transaction, loads a `completed` dispatch by operation/project/actor, and strictly revalidates its kind, schema, request JSON, checksum, terminal operation outcome, and outcome-specific history before changing the ledger. An `Applied` receipt must match every history row and complete before/after snapshot; `Conflict` and `Rejected` must have no change rows. It then runs an exact conditional update with `acknowledged_at = COALESCE(acknowledged_at, ?)` and requires exactly one matching completed row. A repeated acknowledgement returns the first stored timestamp. Pending, missing-terminal, corrupt, unknown-kind, and legacy-only operations cannot be acknowledged.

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
    /// A durable unacknowledged record owned by a newer application version.
    /// It is surfaced for upgrade/error handling and is never auto-replayed.
    Unsupported {
        operation_id: OperationId,
        kind: String,
        request_schema: u32,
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

pub struct ResumeBatchOperationRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub actor_id: ActorId,
}
```

`discover_batch_recovery` runs in one read transaction. It filters by the injected actor and declared project, strictly decodes every returned request/outcome, validates checksums and journals, and never rebuilds a receipt from current segments. Its batch auto-recovery whitelist is exactly `edit_segment_batch` schema 1, `edit_segment_grid_batch` schema 1, and `undo_segment_batch` schema 1. It chooses the exact decoder from kind and schema before parsing JSON. An unacknowledged unknown kind or schema is returned as `Unsupported`, keeps mutation authority closed, and is never decoded by structural resemblance, replayed, or acknowledged as a batch operation. Future operation kinds require their own recovery handler and authority contract.

Current rows are consulted only to derive/verify composite file identity and `Ready` versus `Conflicted`. A legacy project-wide direct request did not store target file IDs; discovery derives them only when the target still exists and otherwise returns `file_id=None` with a conflict. `latest_propagation` is the newest applied direct or grid propagation in the project; it does not fall back to an older propagation after a newer one was successfully undone. A successfully applied undo yields `Undone`. Before decoding an undo request, recovery and `undo_segment_batch` first match the original terminal operation kind and schema, then invoke that kind's exact request/history verifier; the existing direct schema-1 decoder is not reused for grid JSON.

Core pending replay is `resume_batch_operation(ResumeBatchOperationRequest)`. It reloads the immutable dispatch request by operation ID, project, and actor and dispatches only through the three-kind whitelist. The desktop never supplies a replacement request body for recovery. Desktop commands are `discover_batch_recovery`, `resume_batch_operation`, and `acknowledge_batch_operation`; request structs omit actor and the adapter injects `desktop:local`. The discovery response retains canonical actor fields as descriptive data in distinct recovery DTOs. Mutation request types omit actor and cannot accept a recovered actor-bearing request directly. Recovery mutation accepts an operation ID and reloads its authoritative stored request; it never trusts renderer actor fields. Browser calls explicitly report durable batch recovery unavailable.

### Native ownership gate

The pinned host9e7e1e11209ab93a2dbb3af9da0d9ef75f7c0d51 exports WindowHostBinding and with_owned_panel. L02-04C consumes this API for grid apply and exposes read-only discovery. The separate recovery slice must add its recovering gate and native resume/ack before automatic replay can run. A renderer ownedPanelIds check alone cannot authorize native mutation.

The upstream lease is merged and pinned. Its public Rust shape is shown below; use the exported library type and error, not a HouseCat duplicate:

```rust
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowHostBinding {
    pub app_id: String,
    pub project_id: String,
    pub session_id: String,
    pub window_id: String,
    pub generation: u32,
}

pub fn with_owned_panel<R: tauri::Runtime, T>(
    window: &tauri::WebviewWindow<R>,
    binding: &WindowHostBinding,
    panel_id: &str,
    operation: impl FnOnce() -> T,
) -> Result<T, HostOwnershipError>;
```

The plugin performs the check against its private live registry, not against renderer state. It requires the invoking Tauri `window.label()` and current registry record to match all binding fields, checks the supplied app/project/session/window/generation binding, requires the requested panel in the record's owned panels, and rejects a pending transfer touching that panel. It holds the registry lock/lease across `operation`, so detach, return, session end, and window-destroy cleanup cannot transfer ownership while the database mutation runs. The closure must not invoke host exchange. HouseCat separately requires app_id housecat and the canonical request project, and supplies housecat.workspace as the actual registered panel. The generic upstream API does not hardcode HouseCat policy.

With the accepted dependency pinned, each HouseCat mutating batch command receives Tauri's injected `WebviewWindow` plus a desktop-only `WindowHostBinding`, moves both into `spawn_blocking`, and invokes the core service only inside `with_owned_panel(..., "housecat.workspace", ...)`. The binding is stripped before constructing core requests; `desktop:local` remains the core actor. Apply, grid apply, undo, pending resume, and acknowledgement all use the gate. L02-04C discovery is read-only and scoped by project plus trusted desktop actor; it has no ownership binding. The recovery lifecycle must prevent stale/foreign response reconciliation. Any additional read-authorization requirement must be frozen in that adapter packet rather than claimed from the current command. The existing renderer `canEditEditor`/`canSaveEditor` checks remain responsive UX guards and are rechecked before IPC; they do not replace the native check.

`src/lib/nativeWorkspace.ts` derives the wire binding only from the current `WindowHostSession.identity`, never from route parameters or project-store state:

```ts
type NativeWindowHostBinding = {
  app_id: string;
  project_id: string;
  session_id: string;
  window_id: string;
  generation: number;
};

interface NativeWorkspaceDomain {
  // Existing members omitted.
  recoverBatchOperations(
    projectId: string,
    binding: NativeWindowHostBinding,
    current: () => boolean,
  ): Promise<void>;
}
```

`createNativeWorkspace` adds a separate `recovered` flag. `connected`, `canEdit`, and `canSave` require it. Binding change, ownership loss, project transition, retry bootstrap, and disposal clear it. `hydrateSelection` still loads committed rows without edit authority. Only after `coordinator.acknowledgeReady()` has completed and the same `boundHost` owns `housecat.workspace` does the workspace call `recoverBatchOperations(host.identity.projectId, bindingFrom(host.identity), current)`. Success for all known records sets `recovered=true`; failure or `Unsupported` leaves it false and publishes an actionable recovery/upgrade error. Every await checks the captured host object, session/generation, project session token, and live ownership before state publication. This registration order gives the native plugin a current accepted owner while keeping application edit/save authority closed until recovery settles.

On desktop project open, after the host session is bound, `housecat.workspace` ownership is accepted, and project rows are loaded, but while the store's explicit `recovering` flag still denies editable authority, the editor store performs recovery for the captured project session:

1. Process unacknowledged records oldest first. Resume a `Pending` record by ID; the core reloads its exact stored request and operation ID. Reconcile a `Completed` record from its stored canonical outcome. Never infer replacement donors or targets from the reloaded grid.
2. Acknowledge a record only after response identity and receipt validation and session-safe reconciliation. A lost acknowledgement is harmless and repeats on the next open.
3. Loaded database rows remain the committed row authority after restart; recovery does not paste historical receipt snapshots over them. The receipt supplies operation identity, counts, target membership, and exact undo history.
4. Publish `lastPropagation` only for the recovered latest propagation when `undo_state=Ready`, the original project session still owns the open project, and all target composite identities match. `Conflicted` produces an actionable non-destructive message and no enabled undo. `Undone` clears matching undo UI. A late discovery result cannot mutate a replacement project/session or clear its error.
5. Keep native editing authority closed if host verification, discovery, strict decoding, pending replay, or acknowledgement fails. The user can retry recovery after the same current owner is reverified; the store retains the exact recovery record. Graceful close/handoff continues to fail while an in-memory uncertain operation is unresolved. An unexpected process stop is recoverable because schema 9 already holds the exact request; a later policy allowing graceful close in this state needs separate approval.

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
| Concurrent stage | Two connections stage the same ID concurrently, once identically and once with different canonical JSON | `IMMEDIATE` serialization plus exact reread yields one pending row; identical request is idempotent and mismatch rejects. No terminal or segment write occurs during staging. |
| Conditional completion | Delete/change the pending row or alter any canonical field immediately before terminal completion | The matching update affects zero rows and the entire data transaction rolls back, including targets, `operations`, changes, and revision rows. Pending-plus-terminal cannot be promoted during discovery. |
| Crash before apply | Stage request, close database before data transaction, reopen and discover | `Pending` returns exact canonical request and ID; retry applies once. |
| Lost applied response | Apply successfully but drop adapter response before acknowledgement, close/reopen | `Completed` returns the exact stored receipt; loaded rows match DB; acknowledgement is idempotent. |
| Strict acknowledgement | Ack a pending row; corrupt terminal metadata/outcome/history; ack a valid completed row twice with distinct clocks | Pending/corrupt cases reject. Valid repeat preserves and returns the first `acknowledged_at`; it never rewrites it. |
| Lost undo response | Undo successfully but drop response, close/reopen | Recovery reports the original as `Undone`; UI does not re-enable it; restored rows remain exact. |
| Normal restart undo | Apply, reconcile and acknowledge, close/reopen | Latest propagation is still `Ready` and can be undone by its original ID. |
| Recovery corruption | Alter dispatch hash/JSON/state, terminal metadata/outcome, or journal row | Discovery fails closed with zero writes and no reconstructed receipt. |
| Pre-v9 compatibility | Migrate a v8 database containing direct applied/conflict/rejected operations | Every old ID is marked legacy; valid terminal replay/latest/undo still work, but none is pending or acknowledgeable. |
| Post-v9 missing dispatch | Delete the dispatch for a new known batch operation without adding a legacy marker | Replay, discovery, acknowledgement, and undo fail as corruption; the operation is not treated as pre-v9. |
| Missing v9 provenance / repairable index | Open a v9-stamped fixture without its installation singleton, and a valid-v9 fixture with only the recovery index missing | Missing singleton fails admission without promoting any operation to legacy; missing index is repaired after backup while preserving every legacy ID. Malformed or ambiguous states fail; valid reopening is idempotent. |
| Unknown future kind | Seed an unacknowledged dispatch with an unknown kind or known kind/new schema | Discovery returns `Unsupported`; no structural decode, replay, acknowledgement, or batch publication occurs and edit authority stays closed. |
| Actor/project isolation | Seed other actor and project operations | Desktop discovery returns only `desktop:local` records for the declared project. |
| Queue ordering | Pending donor save -> grid batch -> later target save | Grid request uses only acknowledged predecessor revisions/targets; later save starts after the one shared barrier and wins publication. |
| Native owner/session loss | Forge a renderer binding; invoke from another Tauri window; begin a panel transfer before or during resume; replace project before response | The plugin denies stale/foreign/non-owner bindings, serializes transfer against an active mutation lease, and no stale row/error/undo publication reaches the replacement session. A renderer-only `ownedPanelIds` assertion cannot make this pass. |
| Discovery before lifecycle integration | Invoke registered read-only discovery with a durable pending dispatch | Exact pending/completed/unsupported records are returned without database mutation. This command does not implement a recovering UI gate or certify automatic resume/ack; the subsequent lifecycle packet must establish those guarantees. |
| Draft during await | Edit a selected target draft while grid response is pending | Canonical row and revision advance from receipt; live draft text and dirty state remain. |
| Browser | Call grid apply or recovery without Tauri | Explicit durable-operation-unavailable result and zero speculative publication. |

The full restart tests must close every `Database` handle before reopening the file. A frontend mock that retains Zustand memory is not restart evidence. L15 should independently run the partial-failure, crash-before-apply, lost-response, exact-undo, authority, and stale-session cases.

## Ordered implementation slices

Each slice needs a committed L00 packet pinned to the then-current integration SHA.

1. **L02-04A — schema-9 ledger and compatibility boundary.** L00 owns the reserved `SCHEMA_VERSION = 9` and `db/schema.rs`/`db/migrations.rs` patch; L02 owns `db/operation_repo.rs` after that pin. Add dispatch, legacy-marker, and installation-meta tables, the index, legacy snapshot, exact compatibility classifier/repair, serialized stage, conditional completion, strict acknowledgement, and repository tests. Freeze the v9 migration before another lane can claim version 9. No frontend changes.
2. **L02-04B — atomic grid core and generalized exact undo.** Own `models/batch_operation.rs`, `services/batch_edit.rs`, their module exports, and core tests. Add the separate grid kind/request, one flattened transaction, dispatch lifecycle for direct/grid/undo, kind-first schema-1 verification, and exact undo support for both original kinds. Do not add adapters yet.
3. **L02-04C — grid wire plus read-only discovery.** Own `src-tauri/src/commands/batch_edit.rs`, `src/types/batchOperation.ts`, `src/lib/batchEditApi.ts`, their tests, and a shared wire fixture. Add grid apply and recovery types, but register only grid apply and read-only discovery as the bounded wire slice using the accepted native ownership verifier for grid apply. Discovery reports pending/completed/unsupported state; it does not resume or acknowledge. Root owns `commands/mod.rs` and `main.rs` registration.
4. **L02-04D — atomic grid store migration.** Own `src/stores/editorStore.ts` and `.test.ts`. Replace per-target `batchPropagate` with one grouped durable request, receipt publication, shared pending authority, and common exact undo record. Preserve current direct propagation behavior and the accepted L02-03 adversarial suite. This slice does not claim restart replay.
5. **L02-04E — native mutation lease adoption.** The upstream WindowHostBinding/with_owned_panel implementation is merged and pinned at9e7e1e11209ab93a2dbb3af9da0d9ef75f7c0d51. Grid apply uses it. Remaining work: retrofit direct apply and undo, then separately add resume/ack, using the actual Tauri-injected window and housecat.workspace. Retain native two-window, pending-transfer, stale-session and lock-duration acceptance; never introduce a duplicate ownership registry.
6. **L02-04F — authoritative restart resume and acknowledgement.** Add core `resume_batch_operation`, native-gated resume/ack commands, and store recovery after a current owner is registered but before `recovering` releases edit/save authority. L02 owns core/store/API recovery state; L11 owns host lifecycle/UI integration; root supplies central registrations. Prove real close/reopen pending replay, completed reconciliation, first-ack preservation, unknown-kind refusal, and exact undo. The discovery-only fallback remains the behavior until slice E is pinned.
7. **L02-04G — cross-adapter publication, if separately authorized.** Reuse the same core request with an adapter-specific authoritative actor/scope policy in headless CLI/MCP. Unknown future repository operations require their own replay contract. Do not claim cross-adapter parity from desktop tests alone.

Do not combine slices 1 and 4, 2 and 6, or 5 and 6: the durable ledger must exist before callers rely on restart recovery, the grid transaction must pass independently before the frontend stops using the legacy loop, and native ownership must be accepted upstream before any pending operation can replay on project open.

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
- L00 owns the reserved schema-9 patch and central module/command registrations and freezes operation kinds, request schemas, rejection codes, and migration order.
- The shared-host owner owns the `tools-frontend-host-tauri` registry lease API; HouseCat pins the accepted revision. L11 owns `SegmentGrid.tsx` presentation and host lifecycle integration.
- L15 owns independent integrity acceptance.
- No new dependency is required. Use existing serde, rusqlite, SHA-256, UUID, and operation-envelope machinery.

Stop and return to L00 if the chosen source normalizer changes, target overwrite policy changes, another lane changes schema 9, operation history gains a different delivery ledger, or native authority cannot remain closed through project-open recovery. Keep the discovery-only fallback if the upstream lease is unavailable. Do not weaken the aggregate into separate donor transactions, infer a replacement request after restart, accept caller actor identity, treat actor injection as authorization, reconstruct receipts from live rows, auto-replay an unknown kind/schema, or claim the lane complete without the real restart oracle.
