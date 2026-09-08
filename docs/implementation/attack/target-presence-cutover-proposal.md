# Target-presence persistence and service cutover proposal

Status: proposed packet split for root freeze. This document does not reserve a
schema version and does not authorize production changes.

Source baseline: `3a563f6` (`integration/attack-plan`), including the accepted
schema-2 DTOs in `crates/housecat-core/src/models/operation_v2.rs` and the
binding decisions in `docs/implementation/attack/packets/L02-05A.md`.

## Required outcome

The persisted target state is the pair `(target, target_present)` with one
invariant: `target_present = false` requires `target = ''`; a present target may
contain either empty or nonempty text. The text remains the only text authority.
Status, edit revision, PO/SDL/CSV syntax, metadata, and operation kind do not
infer current intent.

Every pre-cutover current row and every schema-1 snapshot lifts by text alone:

| Legacy text | Current state |
| --- | --- |
| empty | absent: `('', false)` |
| nonempty | present: `(text, true)` |

That rule also applies to old revision and draft rows. It must not inspect
status, revision, metadata, or format syntax. A presence-only edit is a real
edit: it advances `edit_revision`, records a revision, and journals distinct
before and after snapshots.

Schema-1 bytes remain immutable. Existing canonical request JSON, request
hashes, outcomes, `operation_changes.before_json` and `after_json`, and paused
dispatch request bytes must never be rewritten or augmented. Schema 1 still
interprets `{ "set": "" }` as the legacy clear operation. Schema 2 uses the
accepted `TargetChangeV2`: `Keep`, `Set(String)` (including present-empty), and
`Unset` (absent).

Present-empty must remain unreachable from production commands until the final
cutover gate described below. A database migration alone is not that gate.

## Source-backed persistence gaps

The fresh schema in `crates/housecat-core/src/db/schema.rs` currently stores only
`segments.target`, `segment_revisions.target_text`, and
`edit_drafts.latest_target`. The corresponding writers are split across:

- `crates/housecat-core/src/db/segment_repo.rs`: `create_segment`,
  `bulk_insert_segments`, `update_segment_target`,
  `update_segment_with_match`, and `row_to_segment`;
- `crates/housecat-core/src/db/operation_repo.rs`: live snapshot loading,
  revision-checked CAS, operation-change JSON, legacy revision insertion, and
  draft acknowledgement;
- `crates/housecat-core/src/db/revision_repo.rs`: public revision creation and
  loading; and
- raw SQL setup and corruption cases in core service/repository tests and the
  Tauri command tests.

Production imports converge on `SegmentRepository::bulk_insert_segments`, but
direct mutations do not converge on the durable edit service. Desktop
`commands/segment.rs`, desktop and headless find/replace, desktop and core
pretranslation, and headless MCP/CLI paths call the string-only repository
methods. Status-only, voice, note, staging, and attribution updates do not need
to set presence, but they must leave it untouched.

The raw SQL fixture sweep at this baseline includes
`crates/housecat-core/src/services/batch_edit.rs`,
`crates/housecat-core/src/db/character_card_repo.rs`,
`crates/housecat-core/src/db/project_backup.rs`,
`src-tauri/src/commands/batch_edit.rs`, and
`src-tauri/src/commands/edit.rs`, plus target updates in the core QA tests.
`crates/housecat-core/tests/fixtures/historical_v1.sql` and
`historical_v2.sql` are intentionally old inputs. These sites must either bind
the intended presence explicitly after the migration or remain unmodified
pre-migration fixtures. There is no separate production `INSERT INTO segments`
outside `segment_repo.rs` and the dynamic project-archive restore path at this
baseline.

No production creator of `edit_drafts` was found at this baseline;
`operation_repo.rs` currently only acknowledges/deletes or advances an existing
row. The table is still part of the persistence contract. The owner that adds
or wires draft creation must bind `latest_target_present` in the same statement
rather than relying on its default.

`project_backup.rs` dynamically dumps every column of `segments` and requires
every restored row to contain every current column. The archive manifest is
currently format 2. After a required presence column is added, old format-2
archives would fail the required-column check, while silently accepting a
missing field through a database default would convert nonempty targets to an
invalid absent state. Revision, draft, operation, and dispatch tables are not
members of the project archive; only `segments` needs archive conversion.

`operation_changes` is intentionally opaque JSON. It cannot gain a presence
column or be mass-converted because its parent operation's `(kind,
request_schema)` selects the snapshot decoder.

## DDL and migration contract

Root assigns the migration number when freezing the packet. The migration and
fresh schema add these columns:

```sql
segments.target_present INTEGER NOT NULL DEFAULT 0
    CHECK (target_present IN (0, 1))
segment_revisions.target_present INTEGER NOT NULL DEFAULT 0
    CHECK (target_present IN (0, 1))
edit_drafts.latest_target_present INTEGER NOT NULL DEFAULT 0
    CHECK (latest_target_present IN (0, 1))
```

Do not add a cross-column check in the initial `ALTER TABLE` statement. With
`DEFAULT 0`, SQLite evaluates an added constraint against existing rows;
`CHECK (target_present = 1 OR target = '')` would reject every legacy nonempty
target before the backfill can run.

Use one `IMMEDIATE` migration transaction:

1. Add each boolean column with only the local `IN (0, 1)` check.
2. Backfill `segments.target_present = CASE WHEN target <> '' THEN 1 ELSE 0 END`.
3. Backfill `segment_revisions.target_present` from `target_text` by the same
   rule.
4. Backfill `edit_drafts.latest_target_present` from `latest_target` by the same
   rule.
5. Install named `BEFORE INSERT` and `BEFORE UPDATE OF target,target_present`
   validation triggers on `segments` that abort when
   `NEW.target_present = 0 AND NEW.target <> ''`. Install equivalent triggers
   for the revision and draft text/presence pairs.
6. Validate all three tables with explicit type/value and cross-field queries,
   then publish the schema-version row as the last step.

`SCHEMA_SQL` is replayed against an existing database before migrations run, as
`db/connection.rs::initialize` and the comments around the revision indexes
make explicit. It therefore must not contain triggers that reference the new
columns: on a predecessor table those columns do not yet exist. Fresh table
definitions instead include the local boolean check and the table-level
`CHECK (target_present = 1 OR target = '')` (and its revision/draft equivalents).
The migration installs equivalent validation triggers for existing tables.
Fresh file-backed databases subsequently traverse the migration ladder and get
the triggers too; in-memory databases are protected by their table check even
though `Database::in_memory` does not run migrations. Rebuilding `segments` to
force identical DDL is not recommended because it would have to preserve its
foreign keys, indexes, and cascade relationships.

The migration must classify each added column and named trigger before mutation.
An absent column follows the add/backfill path. A preexisting column or trigger
is accepted only if its declared shape is exact and all rows satisfy the typed
boolean and cross-field invariant; an incompatible same-named object fails
closed instead of being hidden by `IF NOT EXISTS`.

The triggers validate; they never infer or repair. An inference trigger would
turn an old clear into present-empty or erase present-empty during an unrelated
update. An old insert that supplies a nonempty target but omits presence must
fail. An old update from absent to nonempty that omits presence must also fail.
An old update from present to empty would otherwise retain `true`, so all target
updates still have to write both values explicitly.

A file-backed database already stamped at the new current version must have the
exact columns and validation triggers. Missing or altered target-presence
objects are corruption and fail closed; the normal current-version
compatibility-repair path must not silently add or bless them. Only a database
below the new version runs this migration.

Migration tests must prove that malformed existing values fail and the entire
transaction rolls back, including the schema-version publication. A hash or
byte comparison over every preexisting `operations`, `operation_changes`, and
`operation_dispatches` JSON/hash field must prove those tables are untouched.
The historical v1/v2 SQL fixtures remain pre-migration inputs and must not be
edited to include new columns.

## Model and repository cutover

`models/segment.rs` gains required `target_present: bool`, checked state access,
and explicit `set_target_state(TargetState)`. `Segment::new` creates absent
state. `Segment::is_translated` becomes the product presence predicate; word
counts and text QA continue to inspect text. Deserialization rejects
`target_present = false` with nonempty target. Do not add a serde default that
would make a new wire segment silently accept an ambiguous old shape.

During the persistence staging packet only, existing string-based constructors
and repository methods may be retained as clearly named legacy bridges. They
must map empty to absent and nonempty to present and atomically write both
columns. This makes the migrated application safe before any present-empty
state exists. These bridges are removed or made inaccessible at the final
exposure gate; otherwise a later clear or find/replace could reinterpret an
intentional empty target.

Initial import is the only normal target-bearing write that need not create an
operation/revision record. After creation, desktop, headless, find/replace, MT,
pretranslation, propagation, clear, and editor mutations route through a V2
durable single or batch service with an operation ID. They must not use the
explicit repository state setter as an unjournaled shortcut. The setter remains
an internal transaction primitive for the operation service and controlled
restore/import paths.

`segment_repo.rs` must:

- select and strictly parse `target_present` in every row loader;
- bind both fields in create and bulk insert;
- provide an explicit target-state update and make every target writer update
  both columns in one statement; and
- leave presence unchanged in status, note, lock, staging, voice, and other
  non-target updates.

`revision_repo.rs` adds presence to `SegmentRevision`, to all selects, and to
revision creation. A temporary schema-1 creation wrapper derives presence from
text. Schema-2 callers pass the exact state.

`operation_repo.rs` keeps distinct typed paths rather than projecting through
one lossy snapshot type:

- `load_segment_snapshot_v1` projects a live row only when it is
  schema-1-representable; present-empty returns the stable service error
  `legacy_state_unrepresentable`;
- `load_segment_snapshot_v2` requires and returns the exact pair;
- schema-1 and schema-2 CAS functions write target and presence together;
- operation-change insertion serializes the caller's V1 or V2 snapshot exactly
  once and stores that exact shape; and
- revision insertion accepts the corresponding state without deriving V2
  presence from text.

The database table for `operation_changes` remains unchanged. The parent
operation version is the only decoder authority.

Draft acknowledgement becomes versioned. `acknowledge_draft_v1` compares the
legacy-derived state and is unavailable for present-empty. The V2 path compares
both `latest_target` and `latest_target_present` with the applied state. A local
presence-only change therefore increments the draft generation and cannot be
discarded merely because its text equals the acknowledged text. Existing
operation ID, generation, canonical request, and base-revision conditions stay
intact. Status or metadata changes do not rewrite draft presence.

## Exact V1 and V2 service behavior

Do not add presence to any type in `models/operation.rs`. Keep all schema-1
canonical serializers and strict decoders as owned V1 code. Add parallel
schema-2 service serializers around the accepted types in `operation_v2.rs`.
Dispatch on the stored parent `(kind, request_schema)` before decoding request,
outcome, or history; never infer a version from whether `target_present` is
present in child JSON.

For a retry, lookup by operation ID precedes live-state validation. Validate the
stored record under its stored schema, then compare the incoming kind, schema,
actor, canonical request bytes, and hash. A different version or request under
the same ID is `operation_id_reused`. An exact V1 retry returns the original V1
outcome bytes/shape even after the current row has become present-empty.

New V1 operations retain their old planner and result shape. Before any write,
every required live before-state must be representable in V1. Encountering a
present-empty row returns `legacy_state_unrepresentable` with zero segment,
revision, operation, history, or dispatch writes. This is a representational
guard, not a broad denial of old undo.

Historical behavior is version-specific:

- V1 snapshots lift empty to absent and nonempty to present for comparison and
  restoration. Their stored JSON stays unchanged.
- Valid V1 undo remains exact. It restores that lifted state and checks revision
  plus the complete lifted editable state.
- V2 undo may name a V1 or V2 original operation. It validates the original
  under the original schema and records a V2 undo receipt/history.
- V1 undo may name only a V1 original. Naming a V2 original is rejected with
  zero writes.
- Paused V1 dispatches resume with their original canonical bytes, planner, and
  V1 outcome. A legitimate intervening presence-only V2 edit advances revision
  and causes the normal conflict. A live unrepresentable state at an unchanged
  revision is corruption and fails closed.

V2 single edit, batch edit, grid propagation, undo, replay, dispatch completion,
acknowledgement, and discovery use required V2 snapshots throughout. V2
`Set("")` changes absent-empty into present-empty and therefore journals and
increments revision. V2 `Unset` changes present-empty into absent-empty. A
second identical state is a successful no-op while still producing the
canonical durable outcome required by the existing operation contract.

Grid propagation under schema 2 requires a present, nonempty donor and fills
only absent recipients. Present-empty recipients are protected. Eligibility,
revision preflight, operation insertion, change history, legacy revision rows,
dispatch completion, and receipt persistence remain one transaction. The V1
grid planner continues its historical text-emptiness behavior for V1 replay and
paused V1 dispatch.

## Operation admission and recovery

The dispatch-ledger admission checks in `db/migrations.rs` and candidate
selection in `db/operation_repo.rs` currently enumerate only schema 1 for
`edit_segment_batch`, `edit_segment_grid_batch`, and `undo_segment_batch`.
Extend the exact supported-pair set to the same three kinds at schema 1 or 2
only when the V2 service decoders land. Schema 3 remains unsupported; unknown
future kinds retain the existing non-auto-replay policy.

The current startup code gates dispatch-ledger classification on literal schema
version 9 in both `requires_compatibility_mutation` and `migrate_transaction`.
Raising the schema ceiling must not make a later-current database skip ledger
admission. Keep mutation/legacy-classification limited to the proven v9 lineage,
but run read-only validation of all supported dispatch/operation pairs after
every migration and on every applicable current or later schema open. A
new-current database with a missing terminal operation, contradictory completed
or acknowledged dispatch, mismatched column/canonical identity, or bad checksum
must fail before recovery returns an empty success.

For each supported pair, admission must continue to require JSON object type,
typed canonical `kind`, `request_schema`, `actor_id`, and `project_id`, exact
column equality, exact SHA-256, and terminal operation/dispatch equality.
Candidate selection must use both persisted column and canonical witnesses so
a one-column tamper is reported to the owning actor/project rather than omitted.
Project relevance is established from the lightweight canonical/dispatch
witnesses before full outcome/history decoding, preserving isolation from
malformed rows that both witnesses establish belong to another project.

Recovery wire must be explicitly versioned (for example, distinct V1 and V2
variants in the existing tagged recovery result). Do not use an untagged union,
serde default, or optional `target_present`. A V1 recovery response retains its
existing exact public shape. A V2 response always includes required presence in
all receipt snapshots. Acknowledged completed dispatches remain part of ledger
integrity validation even when they are omitted from the actionable recovery
list.

The adapter boundary also chooses the version explicitly. Preserve the existing
`apply_segment_edit`, `apply_segment_batch`, `undo_segment_batch`,
`apply_grid_propagation_batch`, and schema-1 discovery commands unchanged. Add
the separate Tauri commands `apply_segment_edit_v2`,
`apply_segment_batch_v2`, `undo_segment_batch_v2`,
`apply_grid_propagation_batch_v2`, and `discover_batch_recovery_v2`. Their core
counterparts are `apply_edit_v2`, `apply_segment_batch_v2`,
`undo_segment_batch_v2`, `apply_grid_propagation_batch_v2`, and
`discover_batch_recovery_v2`; recovery may call a private version-dispatched
resume helper. The selected function fixes schema 2 before canonicalization. Do
not reinterpret an overlapping Keep/Set request body by its fields. The new V2
discovery endpoint returns an explicitly tagged V1-or-V2 recovery union so a new
client can recover paused work created by either application version.

The store records `request_schema`, the exact request object, operation ID, and
the selected command with each uncertain mutation. A schema-1 uncertain retry
continues through the schema-1 command with the identical bytes/identity even
after the UI begins creating schema-2 requests. Reusing that operation ID for a
new schema-2 request reaches the core lookup and returns
`operation_id_reused`; the adapter must not translate or replace the stored V1
request. Native authority and current project/session checks apply again before
either version is dispatched or resumed.

Single-edit schema-2 operations need the same stored-version replay rule even
though they do not use the batch dispatch ledger. Existing schema-1 single-edit
canonical JSON and outcomes remain byte-identical.

For a new V1 batch/grid/undo ID, the live-state representability check belongs
inside the same `IMMEDIATE` transaction as `stage_operation`, before the pending
dispatch INSERT. It covers every donor/target and the original-operation schema
needed by that request. An unrepresentable new request therefore leaves no
pending dispatch.

Make the internal stage result explicit (`Terminal(outcome)`, `Pending`, or
`Absent`) instead of the current `Option`, which conflates a matching pending
dispatch with no dispatch and relies on a duplicate INSERT reread. Only the
`Absent` branch runs `preflight_new_v1(&Transaction, &CanonicalKnownRequest)` and
then inserts. `Pending` goes directly to the data transaction. Schema-2 staging
uses the same state machine without the legacy representability projection.

For an already staged V1 dispatch, read and compare every expected revision
before attempting the V1 state projection. If a V2 presence edit happened after
staging, its required revision increment produces the ordinary durable Conflict
outcome and completes the dispatch. Only a matching revision with an
unrepresentable live pair is corruption and fails closed. This ordering avoids
turning a legitimate stage/data interleaving into a permanently pending
`legacy_state_unrepresentable` error.

## Backup and restore compatibility

Target presence and L06 preserved-artifact work require one root-frozen archive
manifest contract. This proposal does not allocate a manifest version. The
recommended shared contract increments the format from current format 2 to the
next root-assigned version, and new backups include `segments.target_present`
because the dynamic dumper exports the full row. New restore accepts:

- format 2 only as legacy: every segment row must lack `target_present`, and the
  decoder injects it from target emptiness before the current required-column
  and collision checks; and
- the next root-frozen format only as explicit: every segment row must contain
  an integer boolean and satisfy the cross-field invariant, alongside any L06
  preserved-artifact fields required by that same manifest.

Reject a format-2 row that supplies the new field and a next-format row that
omits it. The manifest version, rather than a per-row guess, prevents a stripped
field from silently downgrading a present-empty target. The conversion occurs
before `existing_row_matches`, and restored inserts bind the converted/current
field. Format-specific parser metadata is copied unchanged and is never
consulted. Root must freeze the joint L02/L06 manifest before the persistence
owner edits `project_backup.rs` or archive fixtures.

Tests cover format-2 empty/nonempty restoration, next-format absent/
present-empty/present-nonempty roundtrip, missing/wrong-type/non-boolean/
inconsistent fields, and rollback on a mixed or invalid archive. Because
revision, draft, and operation tables are not archived, the restore converter
must not invent those rows.

## Parser, writer, and predicate semantics

`ParsedSegment` eventually carries explicit presence, but imported legacy text
lifts by emptiness: nonempty target is present; every empty parsed target is
absent even if PO, SDLXLIFF, XLIFF, or CSV metadata proves an empty target syntax
was present. That syntax remains roundtrip metadata, not edit intent.

Shared model-to-parser projection preserves the exact current pair. Writers
that choose between source fallback and target use presence, so JSON writes
`""` for present-empty and writes the source value for absent. The desktop git
checkpoint path must carry the pair instead of reducing targets to `&str`.
Format structure continues to come from existing format metadata.

Named predicate rules for the cutover are:

- product translated/untranslated state and recipient eligibility use
  `target_present`;
- propagation and pretranslation donors require nonempty target text;
- propagation and pretranslation recipients must be absent, so present-empty is
  protected;
- target word/character counts and QA content checks remain text-based;
- TM write admission continues to require nonempty target text; and
- find/replace skips absent targets and preserves presence when replacement
  turns a present nonempty target into present-empty.

No production path may assign `Segment.target` without also assigning or
preserving presence. The final source sweep includes core, Tauri, headless, and
all test fixtures for raw `INSERT INTO segments`, `UPDATE segments SET target`,
`Segment { ... }`, and direct `.target = ...` mutations.

## Proposed packets and ownership

These are semantic packets. Root assigns numbers/owners and may stage their
commits on a cutover branch. Files listed in a later packet are not edited by an
earlier parallel worker.

| Packet | Hard dependency | May run alongside |
| --- | --- | --- |
| Persistence bridge | accepted L02-05A model + root-frozen joint L02/L06 archive manifest | none; it freezes storage APIs |
| V2 durable services | persistence bridge | core parser lane after repository API freeze |
| Core parser/export/consumers | persistence bridge | V2 services |
| Desktop writers/exports | persistence + V2 service APIs + parser API | headless lane |
| Headless writers/exports | persistence + V2 service APIs + parser API | desktop lane |
| Frontend/store exposure | accepted L02-04D result + desktop wire + V2 recovery wire | none on owned store files |
| Final gate | every preceding packet | none |

### Persistence bridge (serial foundation after L02-05A)

Own:

- `crates/housecat-core/src/db/schema.rs`
- `crates/housecat-core/src/db/migrations.rs`
- `crates/housecat-core/src/models/segment.rs`
- `crates/housecat-core/src/db/segment_repo.rs`
- `crates/housecat-core/src/db/revision_repo.rs`
- `crates/housecat-core/src/db/operation_repo.rs`
- `crates/housecat-core/src/db/project_backup.rs`
- `src/types/segment.contract.json` solely as the Rust model's exact shared
  shape fixture
- their private database/archive tests and migration fixtures
- test-only raw segment INSERT/UPDATE setup in
  `services/batch_edit.rs`, `services/edit.rs`, `db/character_card_repo.rs`,
  core QA tests, `src-tauri/src/commands/batch_edit.rs`, and
  `src-tauri/src/commands/edit.rs`, under a test-section-only handoff from the
  later service/desktop owners

Deliver the migration, strict current-row model, legacy-to-next-format archive
bridge, and legacy-compatible repository methods that always write derived
presence. Keep schema-2 service entry points unavailable. This packet must pass
fresh database, every historical migration, backup/restore, and existing
schema-1 edit/batch tests before any dependent packet starts. Its backup portion
waits for the shared L02/L06 manifest freeze; it does not claim a format number.

Raw fixtures are corrected in this foundation, not deferred to the final audit:
nonempty rows bind presence true, legacy empty rows bind false, and corruption
tests state the deliberately invalid pair they exercise. The production portions
of service and Tauri files remain untouched; their owners receive the files only
after this immutable fixture commit.

This commit is safe to stage because no present-empty producer exists and all
existing target writers receive legacy derivation at the repository boundary.
It must not be released separately from the final cutover because those bridges
cannot preserve present-empty intent once it becomes producible.

### V2 durable services (serial after the persistence bridge)

Own:

- `crates/housecat-core/src/services/edit.rs`
- `crates/housecat-core/src/services/batch_edit.rs`
- additive V2 operation/recovery types in
  `crates/housecat-core/src/models/batch_operation.rs`
- the now-versioned operation repository/admission sections in
  `db/operation_repo.rs` and `db/migrations.rs` under an explicit handoff from
  the persistence owner
- static service fixtures under `tests/fixtures/target-state/`

Deliver strict V1/V2 decoder dispatch, V2 transactions, cross-version undo,
replay, dispatch, acknowledgement, and discovery. Keep V2 functions out of
desktop/headless registration. This packet owns no parser, exporter, UI, or
command changes.

### Core parser/export and semantic consumers (parallel after persistence)

Own:

- `crates/housecat-core/src/parser/common.rs` and `parser/mod.rs`
- every parser/writer module that constructs `ParsedSegment` or falls back from
  empty target text, especially `json_i18n.rs`
- `crates/housecat-core/src/services/pretranslate.rs`, `tm_write.rs`, and other
  core target predicates
- core QA/statistics code that currently conflates emptiness with presence
- parser/export and predicate tests

Deliver the import lift, lossless projection, JSON present-empty output, and the
predicate rules above. Preserve format metadata. This packet does not touch
repositories, durable operations, adapters, or frontend code.

### Desktop writers and exports (parallel after persistence and V2 services)

Own:

- `src-tauri/src/commands/file.rs`, `git.rs`, `segment.rs`, `edit.rs`,
  `batch_edit.rs`, `project.rs`, and their focused tests
- desktop command registration and Rust wire conversion assigned by root

Move checked edits/batches to schema 2, make direct target changes explicit,
carry presence through imports/exports and git checkpoints, and preserve native
authority/session checks. Clear uses `Unset`; setting an empty translation uses
`Set("")`. Find/replace and MT/pretranslation follow the named rules. This
packet must not expose a command until its implementation no longer calls a
legacy string-only repository bridge.

The wire change is additive: this owner adds the `*_v2` commands and retains the
old command implementations as schema 1. Root registers V2 commands only at the
combined gate. No existing command is rebound to a V2 decoder.

### Headless writers and exports (parallel after persistence and V2 services)

Own:

- `crates/housecat-headless/src/cli/file.rs` and `cli/segment.rs`
- `crates/housecat-headless/src/mcp/server.rs`
- headless contract and roundtrip tests

Add an explicit unset operation instead of overloading empty text. Schema-2
`Set("")` remains intentional empty. Import/export and find/replace carry the
pair. JSON output and MCP/CLI reads include required presence once this packet
joins the exposure gate.

### Frontend/store exposure (last, after the active L02-04D work is merged)

Own:

- `src/types/segment.ts`, `src/types/operation.ts`, and exact JSON contracts
- `src/lib/api.ts`, `src/lib/batchTranslationApi.ts`, and segment status helpers
- `src/stores/editorStore.ts`, grid/editor UI, and focused tests

Preserve L02-04D native ownership, grouped queue, uncertain-operation recovery,
and save-during-flush semantics. Draft/history entries store the complete target
state, so absent-empty to present-empty is dirty, saveable, undoable, and
redoable. Clear-all emits `Unset`; an explicit intentional-empty action emits
`Set("")`. V2 receipts and recovery remain version-tagged. No cached renderer
identity becomes authority.

This packet starts from whatever L02-04D implementation root accepts; this
proposal does not treat the currently reviewed D branch as integrated or
duplicate its changes.

### Final cutover audit and gate

Root integrates the packets as one release gate after all dependencies pass.
At the gate:

1. Register/expose V2 commands and types.
2. Remove or restrict every production legacy string-only target writer.
3. Run a repository-wide source audit for raw target INSERT/UPDATE and direct
   struct/field assignments; update fixtures to state their intended presence.
4. Run migration, core, desktop, headless, TypeScript, workspace, and real
   restart/recovery suites from the combined tree.
5. Only then expose the intentional-empty control and count present-empty as
   translated product state.

The core parser lane can run alongside the adapter lanes once the persistence
types stabilize. Desktop, headless, and frontend own disjoint files and can run
in parallel after the V2 service API freezes. The frontend packet waits for the
active L02-04D store/native-workspace work to land and rebases onto it rather
than duplicating its queue or ownership logic.

## Required verification

The persistence packet needs real database tests for:

- fresh schema and every historical schema fixture;
- empty/nonempty backfill in segments, revisions, and drafts using text only;
- BLOB or other non-text values in `target`, `target_text`, and `latest_target`,
  including empty-looking values, rejected by explicit `typeof(...) = 'text'`
  validation;
- all three cross-field constraints on insert and update;
- atomic rollback and byte-identical V1 operation/dispatch/history data;
- every repository target writer, presence-preserving non-target writes, and
  presence-only revision increments; and
- project backup format-2 conversion and exact next-format roundtrip under the
  shared L02/L06 manifest.

The service packet needs real close/reopen tests for:

- exact V1 replay before and after migration, including unchanged canonical
  request/hash/outcome/history bytes;
- V1 clear, V1 undo of legacy empty/nonempty, paused V1 dispatch, and a V1
  request blocked by live present-empty with zero writes;
- V2 Keep, Set nonempty, Set empty, Unset, no-op, conflict, rollback, and exact
  receipt/history;
- V2 undo of V1 and V2, V1 rejection of V2 original, and exact revision/state
  preflight for every target;
- multi-donor grid atomicity, nonempty donor enforcement, absent-only fill, and
  present-empty protection;
- exact-ID retry across schemas and `operation_id_reused` on any kind/schema/
  request/actor mismatch;
- pending/completed/acknowledged discovery for both versions and missing,
  extra, null, wrong-type, cross-field-invalid, wrong-hash, and mismatched
  parent/history corruption;
- schema-2 presence injected into a V1 request/outcome/history object and
  schema-2 snapshots with missing presence, both rejected without
  normalization; and
- schema-3 and unknown-kind non-auto-replay behavior plus foreign-project
  corruption isolation.

Migration/recovery tests also close and reopen a database stamped at the new
current schema after tampering an acknowledged dispatch or deleting its terminal
operation; startup must report corruption rather than skipping v9-ledger
admission because the schema ceiling moved. A deterministic staged-V1 test
pauses after the pending dispatch commit, applies a V2 presence-only edit, then
resumes V1 and proves a durable normal Conflict. Its companion proves an
unrepresentable new V1 request writes no pending dispatch at all.

The combined gate needs end-to-end tests for absent and all present states
through import, edit, autosave/draft, propagation, undo/redo, close/reopen,
recovery after a lost response, normal export, git checkpoint export, project
backup/restore, CLI, and MCP. The decisive JSON case is source `"Save"`:
absent exports `"Save"`, while present-empty exports `""` after restart and
after exact undo/redo.

No packet may claim target-presence delivery from DTO, migration, JSON writer,
or UI tests alone. The feature is complete only at the combined gate.
