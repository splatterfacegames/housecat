# B1 implementation brief: atomic edits, durable acknowledgement, and conflict detection

## Decision

B1 should introduce one operation gateway in `housecat-core` and route every existing target, status, note, lock, and voice edit through it. The gateway owns compare-and-swap validation, the segment write, history, operation idempotency, and the returned receipt in one SQLite transaction. Desktop, CLI, and MCP adapters deserialize the same request and serialize the same `ApplyOutcome`; they do not merge, retry with a new identifier, or write repositories directly.

The durable contract is:

1. An `Applied` response is sent only after SQLite commits the segment state, operation outcome, and audit snapshots.
2. A request carries the revision the caller actually edited. A different current revision produces `Conflict` and makes no segment change.
3. Repeating one `OperationId` with the byte-equivalent canonical request returns its stored outcome. Reusing the ID for a different request returns `operation_id_reused` and preserves the first outcome.
4. A failed statement or failed commit changes none of the segment, history, or operation records.
5. The UI keeps the latest local draft until the matching applied receipt is durable. An acknowledgement for an older draft generation cannot clear or overwrite newer typing.
6. Every operation change records full before and after snapshots for target, status, notes, locks, match metadata, and voice assignment. Later propagation, reimport, confirmation, and undo services consume this record rather than inventing parallel history.

Timestamps and the current target-only revision table cannot provide this contract: timestamps have second-level write paths and no conditional update, while revision rows are currently created after the segment update on a different pooled connection. Frontend-only serialization also cannot protect CLI, MCP, a second desktop process, or a retry after a lost response. A shared transactional gateway plus an explicit integer revision is the smallest design that covers all surfaces.

## Current behavior and exact gaps

This section records the implementation baseline before B1 changes. Connection
durability/transaction reservation and schema v6 have since landed; consult
`MATCH_PROGRESS.md` for current verification and remaining integration work.

### Database and repositories

- `crates/housecat-core/src/db/connection.rs:38-60` configures every file connection for WAL, `synchronous=NORMAL`, foreign keys, and a five-second busy timeout. `Database::transaction` at lines 104-114 starts a deferred transaction and exposes it as `&Connection`, but repositories own `&Database` and acquire their own pooled connections. Repository calls therefore cannot be composed by that helper. `synchronous=NORMAL` is also weaker than the promised acknowledgement durability after a power loss; B1 should use `FULL` for file databases.
- `crates/housecat-core/src/db/schema.rs:179-208` gives `segments` no revision/CAS column. `modified_at` and `modified_by` are audit metadata, not concurrency controls.
- `crates/housecat-core/src/db/segment_repo.rs:153-207` updates a segment and then calls `RevisionRepository::create_revision`. That repository obtains another connection, so the visible segment write can succeed while revision insertion fails. The update does not check affected-row count, expected revision, lock policy, operation identity, or actor identity.
- `update_segment_with_match` at lines 220-278 has the same split transaction. `set_segment_locked`, `set_segment_status`, note updates, and voice updates at lines 280-324 and 463-540 are independent autocommit writes. The note read/modify/write sequence can silently lose one concurrent note.
- `crates/housecat-core/src/db/revision_repo.rs:129-181` computes `MAX(version) + 1` and inserts later without a uniqueness constraint. Two connections can select the same version. Query errors are folded into version 1. A revision snapshots only target text and optional translation metadata, so it cannot restore or audit status, notes, locks, or voice.
- `crates/housecat-core/src/db/migrations.rs` correctly wraps each migration and its schema-version record in a transaction. It also creates a best-effort pre-migration snapshot. Existing migration tests already cover a frozen legacy fixture and fresh/migrated parity; B1 must extend those tests for the new operation schema rather than replace them.

### Shared services

- `crates/housecat-core/src/services/mod.rs` says cross-surface orchestration belongs in this module, but there is no edit or operation service.
- `crates/housecat-core/src/services/pretranslate.rs:178-316` updates the target/match and then locks the segment in a separate call. A target can persist while the requested lock fails, and a multi-segment run intentionally leaves partial results. Its eventual B3 batch semantics must use the B1 transaction primitive.
- `crates/housecat-core/src/services/voice.rs` delegates voice assignments to direct segment repository writes, so those changes do not participate in revision or operation history.
- `crates/housecat-core/src/services/tm_write.rs:1-11` explicitly separates segment confirmation from TM insertion. `add_segment_to_tm` derives useful context and voice data, but it loads and inserts through independent repositories. B6 must reuse that derivation inside a B1-owned transaction rather than joining two public autocommit functions.
- `crates/housecat-core/src/db/tm_repo.rs:120-164` inserts a translation unit and increments the TM entry count without an explicit transaction. There is no confirmation operation key or TU uniqueness rule, so retry-safe confirmation is not possible yet.

### Mutation surfaces

- Desktop commands in `src-tauri/src/commands/segment.rs:44-134` call `SegmentRepository` directly and return `Result<(), String>`. They accept no expected revision, operation ID, or actor. The desktop status parser silently maps an invalid value to Draft. Find/replace at lines 274-353 commits one segment at a time.
- `src-tauri/src/commands/revision.rs:128-171` exposes standalone revision creation with no corresponding segment mutation. The frontend invokes `create_segment_revision` and `restore_segment_revision`, but `src-tauri/src/main.rs` registers `create_revision` and no restore command. History restore is therefore neither atomic nor currently callable under the frontend names.
- CLI mutations in `crates/housecat-headless/src/cli/segment.rs:72-218` use the same direct repositories. The CLI also silently maps invalid status to Draft and find/replace may partially apply before an error.
- MCP `segment_update` in `crates/housecat-headless/src/mcp/server.rs:332-341,966-987` accepts only ID, target, and status. MCP find/replace at lines 989-1040 is another sequential direct-write loop. Unlike desktop and CLI, MCP rejects an unknown status, so the same invalid input has different outcomes by surface.
- Reimport in `src-tauri/src/commands/file.rs:198-280` parses before writing, which is good, but deletes old segments and inserts replacements in separate commits. Insertion failure loses the old rows and cascading history. New UUIDs also discard target, revisions, notes, locks, and voice. B2 owns this replacement, but B1 must leave a transaction API capable of wrapping it.

### Desktop draft lifecycle

- `src/hooks/useAutoSave.ts:16-50` starts saves from interval and blur without awaiting or coalescing them. `beforeunload` only checks `isDirty`; it neither recognizes an in-flight request nor durably journals a failed draft.
- `src/stores/editorStore.ts:401-441` catches save failures and resolves normally. Selection at lines 232-279 therefore navigates after a failed save. When a save succeeds, its callback clears `isDirty` and copies the captured target even if the user typed a newer target while the request was in flight.
- Confirmation at lines 443-491 continues after the swallowed save failure, so it can mark the old persisted target Reviewed, display the unsaved target as Reviewed locally, navigate away, and lose the draft.
- Local undo/redo at lines 997-1076 stores only target strings in memory. Propagation at lines 704-799 updates sequentially, treats requested IDs as locally updated even when their writes failed, and “undoes” by clearing targets instead of restoring exact prior state.
- `src/lib/api.ts:241-251` discards authoritative mutation results. `src/types/segment.ts` has no revision token.

## Shared Rust contract

Create `crates/housecat-core/src/models/operation.rs` with the plan vocabulary already fixed by `MATCH_PLAN.md` and the following concrete edit types:

```rust
#[serde(transparent)]
pub struct RevisionToken(pub i64);

#[serde(transparent)]
pub struct OperationId(pub uuid::Uuid);

#[serde(transparent)]
pub struct ActorId(pub String);

pub enum ApplyOutcome<T> {
    Applied { operation_id: OperationId, value: T },
    Conflict { entity_ids: Vec<uuid::Uuid> },
    Rejected { code: String, message: String },
}

pub enum FieldChange<T> {
    Keep,
    Set(T),
}

pub struct SegmentPatch {
    pub target: FieldChange<String>,
    pub status: FieldChange<SegmentStatus>,
    pub notes: FieldChange<Vec<SegmentNote>>,
    pub locked: FieldChange<bool>,
    pub match_info: FieldChange<Option<MatchInfo>>,
    pub voice: FieldChange<VoiceAssignment>,
}

pub struct EditSegmentRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub segment_id: uuid::Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatch,
    pub draft_key: Option<DraftKey>,
}

pub struct DraftKey {
    pub client_id: String,
    pub generation: i64,
}

pub struct SegmentSnapshot {
    pub segment_id: uuid::Uuid,
    pub revision: RevisionToken,
    pub target: String,
    pub status: SegmentStatus,
    pub notes: Vec<SegmentNote>,
    pub locked: bool,
    pub staged: bool,
    pub match_info: Option<MatchInfo>,
    pub voice: VoiceAssignment,
    pub modified_by: Option<String>,
}

pub struct EditReceipt {
    pub changed: bool,
    pub segment: SegmentSnapshot,
}
```

`VoiceAssignment` must include `speaker_raw`, `speaker_id`, `speaker_source`, `phase_id`, and `phase_source` as one value so provenance pairs cannot be updated independently. `FieldChange` avoids treating “leave unchanged” and “clear a nullable value” as the same JSON value. Every public request rejects an empty patch and malformed enum instead of applying an implicit default.

`ActorId` is set by the trusted adapter. Until authentication exists, use stable surface-scoped values such as `desktop:<installation-id>`, `cli:<configured-id>`, and `mcp:<session-id>`; do not accept an arbitrary MCP actor string as trusted provenance.

Create `crates/housecat-core/src/services/edit.rs` as the only public segment edit API:

```rust
pub fn apply_edit(
    db: &Database,
    request: &EditSegmentRequest,
) -> Result<ApplyOutcome<EditReceipt>, EditServiceError>;
```

The module should also expose a crate-private transaction primitive for later core services:

```rust
pub(crate) fn apply_planned_changes(
    tx: &rusqlite::Transaction<'_>,
    operation: &OperationEnvelope,
    changes: &[PlannedSegmentChange],
) -> Result<ApplyOutcome<Vec<SegmentSnapshot>>, EditServiceError>;
```

`PlannedSegmentChange` contains an expected revision and a complete computed after-snapshot. It is crate-private so frontends cannot bypass service policy. B3 can use it for atomic propagation; B2 can use the transaction and journal repositories for archive/insert changes; B6 can combine a status change with one TM insertion.

## Schema version 6

Add the same objects to the fresh schema and the v5-to-v6 migration:

```sql
ALTER TABLE segments
    ADD COLUMN edit_revision INTEGER NOT NULL DEFAULT 0 CHECK (edit_revision >= 0);

CREATE TABLE operations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL,
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    outcome_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    committed_at TEXT NOT NULL
);

CREATE TABLE operation_changes (
    operation_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    before_revision INTEGER,
    after_revision INTEGER,
    before_json TEXT,
    after_json TEXT,
    PRIMARY KEY (operation_id, ordinal),
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);

ALTER TABLE segment_revisions ADD COLUMN operation_id TEXT;
ALTER TABLE segment_revisions ADD COLUMN edit_revision INTEGER;
CREATE UNIQUE INDEX idx_segment_revision_version_unique
    ON segment_revisions(segment_id, version);
CREATE INDEX idx_segment_revision_operation
    ON segment_revisions(operation_id);

CREATE TABLE edit_drafts (
    client_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL,
    generation INTEGER NOT NULL,
    latest_target TEXT NOT NULL,
    pending_operation_id TEXT,
    pending_generation INTEGER,
    pending_request_json TEXT,
    state TEXT NOT NULL CHECK (state IN ('dirty', 'pending', 'failed', 'conflict')),
    error_code TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (client_id, segment_id)
);
```

Do not add a foreign key from `edit_drafts.segment_id` to `segments`: a destructive reimport or concurrent deletion must leave recoverable draft text rather than cascade-delete it. B2 resolves or reanchors such a draft explicitly.

Store canonical request JSON as well as its SHA-256. Idempotency compares the stored canonical bytes, not only the digest. The canonical payload includes operation kind, actor, entity, expected revision, and patch; it excludes only the operation ID that keys the row. Stored outcome JSON is the exact serialized `ApplyOutcome`, which makes duplicate success, conflict, and rejection stable across restart.

Before creating the unique legacy revision index, the migration must query duplicate `(segment_id, version)` groups and fail with an actionable migration error. It must not delete or renumber user history. The existing pre-migration backup then remains the recovery artifact. Existing revision rows retain null operation/revision links; new service-created target revisions always fill both fields.

Use `TransactionBehavior::Immediate` for operation application and change `Database::transaction` (or add a sibling API) to pass `&Transaction` explicitly. Add a connection-scoped repository layer whose functions accept `&Connection` or `&Transaction`; no function participating in one operation may reacquire a pooled connection. Change file database durability to `PRAGMA synchronous=FULL`. Keep the one-connection in-memory test configuration.

## Apply algorithm

`apply_edit` performs these steps in one immediate transaction:

1. Serialize the versioned request canonically and look up `operations.id`.
2. If the ID exists and canonical request bytes match, deserialize and return the stored outcome without touching any entity. If they differ, return `Rejected { code: "operation_id_reused", ... }`; never overwrite the first record.
3. Load the full segment snapshot. Persist and return `not_found` if it does not exist.
4. Compare `segments.edit_revision` with `expected_revision`. On mismatch, persist `Conflict` with the segment ID and make no entity/history change.
5. Validate the patch and lock/status policy. At minimum, preserve the current UI rule that a locked segment rejects target, status, and match changes; an explicit unlock is allowed as its own operation. Notes and voice assignments remain independently editable unless their owning workflow defines a stricter rule. Persist stable rejection codes.
6. Compute the complete after-snapshot. A semantic no-op is stored as `Applied { changed: false }`, leaves the revision unchanged, and creates no change/history row.
7. For a change, issue `UPDATE segments ... edit_revision = edit_revision + 1 WHERE id = ? AND edit_revision = ?` and require exactly one affected row. A zero-row update becomes `Conflict` rather than success.
8. Insert the operation and exact outcome, then one `operation_changes` row with the full before/after JSON and tokens. If target or translation metadata changed, insert the legacy `segment_revisions` compatibility row on this same transaction, using a checked `MAX(version) + 1`; the immediate transaction and unique index prevent duplicates.
9. When `draft_key` is present and the operation applied, compare the stored draft generation with the request generation. Delete the row only when they match. If the row has newer typing, update its base revision from the receipt, clear the completed pending request, and leave its latest target in `dirty` state. An older acknowledgement can therefore never delete a newer draft.
10. Commit, then return the outcome. A SQLite error before or during commit returns `EditServiceError`; it is never translated to `Applied`. The draft remains available for retry.

Conflicts and domain rejections are committed outcomes. Infrastructure errors are not, because a rolled-back operation ID must be safe to retry. A same-ID retry after an ambiguous transport loss either finds the committed outcome or executes the rolled-back request once.

## Adapter and UI changes owned by B1

Desktop, CLI, and MCP should call `EditService::apply_edit` and expose identical snake-case response data and error codes. Require `operation_id` and `expected_revision` in automation-facing CLI/MCP mutation requests. The interactive desktop generates a UUID per draft generation. A CLI may generate an ID only when omitted, but it must print the generated ID and returned revision so a caller can retry safely. Unknown statuses are rejected consistently on all three surfaces.

Remove standalone revision creation from mutation APIs. Revision listing remains a read API. Restore becomes a B3 operation built from an exact stored snapshot and expected current revisions; it is not a direct `segment_revisions` write.

Add `revision` to the serialized segment model and make update APIs return `ApplyOutcome<EditReceipt>`. The desktop store uses this state machine:

```text
clean -> dirty (journal latest draft)
dirty -> pending (freeze request, base revision, and operation ID)
pending + Applied, no newer typing -> clean and adopt receipt
pending + Applied, newer typing -> adopt new base revision; keep newer draft dirty
pending + Conflict/Rejected/error -> retain draft as conflict/failed
```

`saveSegment` must reject or return a non-applied outcome to its caller; it must not swallow failure. Selection and confirmation wait for an applied receipt for the relevant draft generation before navigating or changing local status. Interval and blur autosaves share one in-flight promise and operation ID. A completion callback may update the persisted base snapshot but never replace a newer `editingTarget` or clear its dirty flag.

The desktop journals draft text and a monotonic generation in `edit_drafts` on a short debounce and flushes the journal before navigation or native close. Typing during a pending save increments `generation` while retaining the frozen request as `pending_request_json` and its `pending_generation`. If the journal flush itself fails, close/navigation is blocked with the draft still in memory and a visible error. On startup, the editor loads its client-scoped drafts; a pending request is retried with the same operation ID before a later generation is submitted. This covers response loss and close-during-save without storing confidential target text in webview local storage.

Existing sequential replace, pretranslation, propagation, “confirm all,” and clear-all paths must not keep direct public repository writes. During B1, target/status/lock/note/voice single edits move to `apply_edit`. Batch paths either construct one service-owned plan with per-segment expected revisions or remain disabled behind their owning B2/B3/B6 gate until migrated. They must not silently retain partial autocommit behavior after B1 claims the edit gate.

## Regression matrix

Add database integration coverage in `crates/housecat-core/tests/operation_integrity.rs`:

| Scenario | Setup and action | Required result |
| --- | --- | --- |
| Two stale editors | A and B read revision 0. A applies target/status; B applies a different patch with expected revision 0. | A is revision 1. B receives `Conflict`; A's full snapshot is unchanged. |
| Note lost-update | Two requests append different notes from the same token. | Exactly one applies; the other conflicts and cannot replace the first note array. |
| Mid-operation failure | Install a test trigger that aborts the history/change insert after the segment update. | Service returns an infrastructure error; segment, revision, operation, and draft rows remain at their before state. |
| Duplicate retry | Submit the same operation ID and request twice, then the same ID with a changed payload. | First two responses are byte-equivalent and create one change/revision. Third is `operation_id_reused` and changes nothing. |
| Lost response and restart | Apply to a file database, discard the response, reopen, and retry the same request. | Stored `Applied` is returned; segment, operation, and history exist exactly once. |
| Concurrent writers | Run two pooled connections with the same expected revision. | One conditional update succeeds, one conflicts, and revision versions remain unique. |
| Full snapshot | Change target while notes, lock, match metadata, and voice are populated. | Operation change JSON contains exact before/after values for every required field, including unchanged ones. |
| Locked edit | Apply a content edit to a locked segment, then an explicit unlock operation. | Content edit is a stable rejection with no write; unlock applies and increments revision once. |
| Semantic no-op | Submit a new operation whose patch equals current state. | Stored applied outcome has `changed=false`, token is unchanged, and no change/revision row is added. |
| Ack durability | Receive `Applied`, destroy all handles, and reopen the file database. | Returned snapshot and operation outcome are present; no WAL-only acknowledged state is lost under the configured durability contract. |

Extend migration tests with a populated v5 database containing segment state and legacy revisions. After migration, all original values and revision rows must compare equal, every segment starts at revision 0, and operation/draft tables are empty. Compare schema and behavior against a fresh v6 database. A fixture with duplicate legacy revision versions must abort migration without modifying the source file and must leave the pre-migration backup available.

Add adapter contract tests that submit the same valid, stale, malformed-status, duplicate-ID, and reused-ID requests through desktop command helpers, CLI, and MCP and compare decoded `ApplyOutcome` values. These are service contract tests, not three copies of repository behavior.

Add frontend regression tests for:

- failed save retains target, dirty state, journaled draft, and current selection;
- confirmation does not run after a failed or conflicting save;
- typing B while save A is pending lets A update the persisted base but leaves B visible and dirty;
- blur and interval share one pending operation instead of starting two writes;
- a close while pending rehydrates the draft and retries the same ID;
- an applied response lost in transport clears the draft after same-ID recovery;
- conflict presents persisted and draft values and never silently replaces either.

## Dependency ownership

| Phase | Owns | Must consume from B1 |
| --- | --- | --- |
| B1 | `models/operation.rs`, `services/edit.rs`, `db/operation_repo.rs`, schema/migration v6, connection-scoped CAS/history helpers, draft journal, adapter outcome contract, and single-edit UI state | Complete operation identity, transaction, snapshot, revision, and acknowledgement semantics |
| B2 | Parse/preview/reimport identity matching, archive/insert policy, preservation of target/history/notes/locks/voice | One immediate transaction, operation journal, entity snapshots, and expected-revision checks; it must not delete before a separately committed insert |
| B3 | Propagation planning, eligibility rules, bulk replace/MT/restore, and undo conflict UX | Crate-private planned-change application and durable `operation_changes`; undo swaps exact snapshots only when every current revision equals the recorded after revision |
| B6 | QA-gated confirmation, selected writable TM resolution, TU provenance, and repeat-confirm behavior | Operation envelope and transaction. Confirmation changes status and inserts/deduplicates the TU in the same transaction; project-readonly Master links remain ineligible |

B1 should not implement reimport matching, propagation eligibility, undo policy, or confirm-to-TM rules. It must provide the primitives those phases need and prevent their eventual implementations from reopening pooled connections inside an operation.

## Implementation order and gate

1. Add v6 schema/migration, connection-scoped repositories, immediate transaction support, and `synchronous=FULL`; prove fresh/migrated parity first.
2. Add operation models/repository and the edit service; pass atomicity, stale-write, restart, and idempotency integration tests.
3. Route desktop, CLI, and MCP single mutations through the service and remove standalone revision mutation.
4. Add the desktop draft journal/state machine, then migrate or gate existing batch write paths that bypass it.
5. Run the cross-surface contract and frontend race/close tests, followed by the normal Rust and frontend suites.

B1 is complete only when an acknowledged edit survives reopen, an injected failure leaves no partial state, a stale writer cannot overwrite, a same-ID retry is exactly once, and pending/newer desktop text remains recoverable through save failure and close. Passing repository CRUD tests or returning a success toast does not satisfy this gate.
