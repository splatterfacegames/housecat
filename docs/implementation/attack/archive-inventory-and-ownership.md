# Project archive inventory and ownership freeze input

Prepared against `9c4f5d2` on 2026-09-09. This is a proposed, concrete input to
the joint archive packet, not an archive version or schema allocation. The
checked-in database schema is still **9**; [L02-05B](packets/L02-05B.md) reserves
schema **10** for presence on its isolated cutover branch. That reservation does
not change `operation_dispatch_meta.installed_schema = 9`.

The successor project archive must preserve the complete attributable project
state, including history, rather than inherit format 2's omissions. A separate
lossless workspace backup preserves the whole installation, including history
which cannot safely be assigned to any one project. Neither is a permanent
exception to the full ATTACK_PLAN. Both require implementation and independent
restore evidence before being called complete.

## Sources and fixed boundaries

- [Current schema](../../../crates/housecat-core/src/db/schema.rs) (repository
  path: `crates/housecat-core/src/db/schema.rs`), migrations and connection
  initialization establish the table and provenance inventory below.
- `db/project_backup.rs::TABLES`, `augment_tables_from_project_settings`,
  `validate_archive_ownership`, `archive_row_key`, `existing_row_matches`, and
  restore-journal cleanup establish format 2's existing behavior.
- `services/edit.rs::CanonicalEditRequest` has no project field. Batch, grid,
  and undo canonical envelopes in `services/batch_edit.rs` have `project_id`.
- [Target presence](target-presence-cutover-proposal.md),
  [preserved backup](preserved-backup-contract-proposal.md), and
  [preserved identity](l06-preserved-document-contract.md) retain their exact
  target-state, asset, version-dispatch and source-verification invariants.

No project extraction may use `created_by`, actor name, timestamps, operation-ID
prefixes, file paths, array positions, or target text as an ownership guess.
`desktop:local` is an actor shared across projects, not a project identifier.
No restored operation ID is regenerated, and no V1 request, hash, outcome,
before/after JSON or retained request is augmented with presence or project ID.

## Complete current table inventory

There are **35 declared logical tables** in `SCHEMA_SQL`: 34 ordinary tables and
the `tu_fts` virtual table. Fresh SQLite FTS5 additionally materializes the four
shadow tables listed below. `P` denotes the requested project UUID. All selected
rows retain the exact version-owned column set and SQL value types, except the
explicit path/ownership projections identified here. All JSON strings inside
rows remain strings with their original bytes; parsing validates references but
does not normalize the stored payload.

`Include` means a required successor table member, even when its selected row
set is empty. `Workspace` means not exported as installation-global data by a
project archive; the lossless workspace backup still retains it. An unresolved
required reference **fails project backup**, rather than becoming an omitted
row or dangling reference in a purported complete archive.

| Current table | Successor project disposition and exact ownership extraction | References / restore identity |
|---|---|---|
| `projects` | Include exactly `id = P`. | UUID; `client_id`; preserve settings/stats, project root gets only the declared portable path projection. Existing project ID is a collision. |
| `project_files` | Include `project_id = P`. | UUID; owning project; exactly one source asset per file, plus any separately declared preserved original. |
| `segments` | Include `project_id = P`; require its file's `project_id = P`. | UUID; file/project, speaker/phase and declared metadata bindings; preserve every current field and explicit presence after schema 10. |
| `project_tm_links` | Include every row `project_id = P`, including links not currently selected in settings. | `(project_id, tm_id)`; do not fabricate missing links from settings. |
| `translation_memories` | Include IDs in the union of P's link rows and strictly decoded `projects.settings.tm_ids`. Include required TMs referenced by selected style-reference data. | UUID, `client_id`; eligibility follows the export/backup policy below, not a silent `tm_type <> 'master'` filter. |
| `translation_units` | Include all rows whose `tm_id` is selected; no fixed result limit or active-only filter. | UUID, TM; retain voice keys, provenance, metadata and counts. Resolve any declared voice-key dependency without importing another project's segments. |
| `project_glossary_links` | Include every row `project_id = P`. | `(project_id, glossary_id)`; retain priority. |
| `glossaries` | Include union of link IDs and strictly decoded `settings.glossary_ids`. | UUID, client. Missing configured resource is a failure, not removal from settings. |
| `glossary_entries` | Include all rows of selected glossaries, including pending/deprecated/forbidden. | UUID, glossary; preserve all terminology metadata. |
| `clients` | Include IDs referenced by P and selected TMs/glossaries. | UUID; shared-row exact reconciliation only; unrelated clients stay private. |
| `voice_profiles` | Include rows whose IDs occur in P's embedded `settings.voice_profiles`, when a catalog row exists. The embedded profile is still the exact settings value, not replaced by the catalog value. | UUID; embedded-only profiles are valid self-contained values and do not require invented catalog rows. Unreferenced catalog profiles are workspace data. |
| `style_references` | Include rows whose strictly decoded `project_ids` contains P. Follow all their declared TM dependencies. | UUID; mixed-project reference arrays require the explicit shared-reference policy below. Never silently rewrite their arrays. |
| `character_cards` | Include P-owned cards; cards linked by P; cards used by P's speaker links, rework requests, selected segment revisions, and selected prompt dependencies. Include required cards from the prompt-parent closure. | UUID, original owner project, avatar. Foreign-owned shared cards require the explicit portability projection below. |
| `project_character_cards` | Include only `project_id = P`. | `(project_id, character_card_id)`; do not pull other projects' link rows. |
| `character_card_revisions` | Include every revision of selected cards, not only current or referenced revision. | `(card_id, revision)`; exact payload and note; rework's `card_revision` must resolve. |
| `speaker_card_links` | Include `project_id = P`. | `(project_id, speaker)`; card closure. |
| `rework_requests` | Include `project_id = P`, all states. | UUID; segment must be P-owned, exact card/revision; no reset of pending/in-progress/done/dismissed. |
| `characters` | Include IDs in P's `project_characters`, P-scoped aliases and boundaries, P segments' speaker/phase references, and required selected TU voice-key references. Also include historical voice IDs in P-owned operation snapshots. | UUID and globally unique `key`; shared exact reconciliation on both identities. No other projects' unit rows are implied. |
| `character_phases` | Include all phases of selected characters, plus explicitly referenced historical phases; close the corresponding character set. | UUID and `(character_id,key)`; preserve raw card JSON, specs and default-phase links. Example-segment references have the policy below. |
| `character_aliases` | Include `project_id = P` plus global (`project_id IS NULL`) aliases of selected characters. | UUID and `coalesce(project_id,'') + alias_normalized` unique index semantics; do not include Q-scoped aliases. |
| `project_characters` | Include `project_id = P`. | `(project_id, character_id)`; default phase must belong to that character. |
| `character_phase_boundaries` | Include `project_id = P`; require file and character/phase consistency. | UUID and `(file_id,character_id,from_idx)`; preserve `from_segment_id` even when legitimately dangling after reimport. |
| `translation_prompts` | Include prompts referenced by selected segment revisions and their complete recursive `parent_id` closure, including soft-deleted versions; close their `character_card_ids`. | UUID and parent graph; preserve prompt text, version and JSON arrays. Unreferenced global prompt library is workspace data. |
| `segment_revisions` | Include rows joined through `segments.id` with `segments.project_id = P`. | UUID, segment; preserve version, presence, prompt/card, `operation_id` and `edit_revision`. Referenced operations must agree with P's history selection. |
| `edit_drafts` | Include `project_id = P`, every client and state. | `(client_id,segment_id)`; preserve complete pending identity/generation/request and presence. No owner-client rebinding or automatic submission during restore. |
| `operations` | Include every terminal operation positively attributed to P by the history protocol below, including rejected, conflict, no-op and acknowledged work. | Global operation UUID; raw request/hash/outcome and timestamps; no segment-live inner join for batch history. |
| `operation_changes` | Include **all ordinals** of every selected terminal operation. | `(operation_id,ordinal)`; exact raw snapshots/revisions. No join to current segments: deleted-target audit rows remain. |
| `operation_dispatches` | Include `project_id = P` after matching canonical ownership; both pending/completed and all acknowledgement states. | `operation_id`; terminal equality and timestamp/provenance checks; pending need not have an `operations` row. |
| `operation_dispatch_legacy` | Include rows whose operation is selected, verbatim. | `operation_id`; historical pre-v9 membership, mutually exclusive with dispatch membership. Never synthesize it for missing dispatches. |
| `operation_dispatch_meta` | Workspace; project archive carries validated lineage evidence, not an insertable singleton table member. | Destination startup/migration owns singleton `1, installed_schema=9`; validate before/after restore. Never change it to 10 or reclassify restored history. |
| `mt_configs` | Workspace; do not export installation-wide encrypted credentials/configs as project-owned rows. | UUID; P's embedded provider config is already in P's settings and must be handled under an explicit confidential-project-backup policy, not silently redacted or enabled. |
| `app_settings` | Workspace. | Global string key; project restore must not replace another installation's preferences or credentials. |
| `schema_version` | Workspace; project manifest records source schema and chosen row codec, not source version rows to insert. | Integer version; destination migrations own its ladder. |
| `restore_journal` | Workspace recovery state, not project content. A pending journal affecting P must settle or make project backup unavailable. | `restore_id`; destination restore creates its own owned journal. Never replay archived absolute paths/tokens as authority. |
| `tu_fts` | Derived, not a project member; rebuild/verify from restored `translation_units` through the supported FTS route. | SQLite rowids are not portable TU identity. Workspace SQLite snapshot retains it. |
| `tu_fts_data`, `tu_fts_idx`, `tu_fts_docsize`, `tu_fts_config` | Derived FTS5 shadow tables, not project members. All four exist in the fresh baseline. | Owned by SQLite FTS5, never manually merged. Workspace snapshot retains them. |

SQLite's catalog, indexes, triggers and optional statistics are installation
schema/derived state, not project row members. A live database may also retain
recognized legacy-lineage or unrecognized extension tables. Enumerate
`sqlite_schema` at backup time; an unknown table cannot silently join the fixed
project codec or disappear from a lossless workspace snapshot. A table that
could hold unclassified project content blocks the complete-project claim until
its codec/ownership is declared. Historical repair fixture tables are not new
members of the current schema.

## Reference closure and shared-resource rules

The table above defines a least fixed-point closure, not a one-pass dump.
Strictly decode each relevant reference-bearing JSON value first. Missing,
duplicate/ambiguous typed identities or malformed reference arrays fail before
publication. Preserve unrelated opaque JSON properties exactly. Do not follow a
UUID-looking arbitrary string as a relationship.

1. TM/glossary settings and relation tables are **both** preserved. Current
   format 2 rewrites settings and filters out master TMs; that is historical
   behavior, not authority for the successor to remove resources. For a required
   master/shared/restricted resource, apply the governing backup/export policy.
   If redistribution is forbidden or another project's private data would be
   exposed, return `archive_dependency_unavailable`. A separately labeled
   dependency-bearing handoff may remain useful but is not a complete backup.
   Workspace backup must preserve the original bytes under its local backup
   authority; it must not turn into a resource-export bypass.
2. Do not recursively archive another project because `style_references.project_ids`
   or `character_phases.example_segment_ids` mentions it. P-local references
   must resolve; documented historical anchors may remain dangling with their
   exact value. A live foreign-project semantic dependency must be explicitly
   declared unavailable, causing the complete project backup to fail until an
   authorized portable representation exists. Do not strip array entries,
   rewrite referenced IDs, or label missing behavior complete. Workspace backup
   preserves the full graph without this privacy ambiguity.
3. A card owned by Q but explicitly shared with P can be copied as a shared
   resource, without Q's project/content. Freeze the format-2-style portable
   ownership projection explicitly: archived/restored `character_cards.project_id`
   becomes P, while a manifest-recorded projection record retains original
   owner Q and source identity/digest. Its UUID, payload, revisions and avatar
   bytes remain exact. Existing Q-owned rows may reconcile only when exact
   shared semantics and owned asset version match; never update their owner.
   If this projection is not approved, fail rather than import Q to satisfy an
   FK. The manifest's projection-record codec is a required joint-packet input.
4. An applied history snapshot's speaker/phase IDs join the reference closure.
   A rejected request's arbitrary attempted IDs do not grant authority to export
   the referenced entities. Likewise, an undo request rejected for a foreign or
   missing original preserves its exact request but must not pull that original
   history into P. Applied undo's original must be P-owned, selected, and exact.
5. Prompt parents, default phases and revision/card dependencies require cycle,
   duplicate and missing-reference handling under their model contracts. Do not
   rely on `ON DELETE SET NULL` to repair an incomplete archive. References that
   are explicitly optional/historical remain optional/historical, not invented
   rows. Orphan durable drafts remain exact retained drafts and visibly require
   reconciliation; restore must not invent their deleted segment or auto-send.

## Executable history extraction

The following SQL runs on a pinned SQLite read snapshot with JSON1 available.
It creates **TEMP views only**; these names are not proposed application tables
or migrations. `:project_id` is a bound canonical UUID, never interpolated SQL.
The views intentionally classify the baseline's four known schema-1 kinds.
Add the exact supported schema-2 pairs only when their decoders and services
land; schema 10 by itself does not authorize V2 history interpretation.

SQL JSON extraction is a candidate/witness tool, **not** a canonical decoder.
Before trusting a witness, validate typed non-nil UUIDs, actor/kind/schema column
agreement, duplicate-free header fields and exact request SHA-256. The SQL
guards below prevent malformed JSON from crashing projection but do not bless
duplicate fields, wrong hashes or canonical mismatches. Strict version-specific
request/outcome/history validation is mandatory for selected P records. Proven
foreign records need only sufficient valid ownership witnesses to exclude them;
their unrelated malformed outcomes need not be decoded. An unsupported record
without a separately frozen ownership envelope remains unclassified and blocks
complete project extraction; never guess from an arbitrary `project_id` field.

```sql
-- H1: baseline record/header views. Run once on the read connection.
CREATE TEMP VIEW archive_history_records AS
SELECT 'operation' AS record_type, id AS operation_id, kind, actor_id,
       request_schema, request_sha256, request_json, NULL AS column_project_id
FROM operations
UNION ALL
SELECT 'dispatch', operation_id, kind, actor_id, request_schema,
       request_sha256, request_json, project_id
FROM operation_dispatches;

CREATE TEMP VIEW archive_history_json AS
SELECT *, CASE WHEN typeof(request_json) = 'text' AND json_valid(request_json)
  THEN CASE WHEN json_type(request_json, '$') = 'object'
    THEN request_json ELSE '{}' END
  ELSE '{}' END AS safe_json
FROM archive_history_records;

CREATE TEMP VIEW archive_history_headers AS
SELECT *, json_extract(safe_json, '$.project_id') AS canonical_project_id,
          json_extract(safe_json, '$.segment_id') AS canonical_segment_id,
          json_extract(safe_json, '$.original_operation_id') AS original_id,
          (json_type(safe_json, '$.kind') = 'text'
           AND json_extract(safe_json, '$.kind') = kind
           AND json_type(safe_json, '$.actor_id') = 'text'
           AND json_extract(safe_json, '$.actor_id') = actor_id
           AND json_type(safe_json, '$.request_schema') = 'integer'
           AND json_extract(safe_json, '$.request_schema') = request_schema)
            AS header_matches
FROM archive_history_json;

CREATE TEMP VIEW archive_history_witnesses AS
SELECT operation_id, canonical_project_id AS project_id,
       record_type || ':canonical_project' AS witness
FROM archive_history_headers
WHERE header_matches = 1 AND request_schema = 1
  AND kind IN ('edit_segment_batch', 'edit_segment_grid_batch',
               'undo_segment_batch')
  AND json_type(safe_json, '$.project_id') = 'text'
UNION ALL
SELECT operation_id, column_project_id, 'dispatch:column_project'
FROM archive_history_headers
WHERE record_type = 'dispatch'
UNION ALL
SELECT h.operation_id, s.project_id, 'single:live_segment'
FROM archive_history_headers h
JOIN segments s ON s.id = h.canonical_segment_id
WHERE h.record_type = 'operation' AND h.header_matches = 1
  AND h.kind = 'edit_segment' AND h.request_schema = 1
  AND json_type(h.safe_json, '$.segment_id') = 'text';

CREATE TEMP VIEW archive_history_owners AS
SELECT operation_id, MIN(project_id) AS project_id,
       COUNT(DISTINCT project_id) AS owner_count
FROM archive_history_witnesses
GROUP BY operation_id;
```

The `MIN` is not a choice between conflicting owners. It is usable **only** when
`owner_count = 1` and every relevant witness passed validation. A dispatch
column alone cannot override a malformed or contradictory known canonical
envelope. The next queries are mandatory preflight diagnostics, not optional
logging followed by continued export.

```sql
-- H2: known header corruption/unsupported kinds; strict validator supplies
-- finer diagnostics (including hash/UUID/duplicate-field failures).
SELECT record_type, operation_id, kind, request_schema
FROM archive_history_headers
WHERE header_matches IS NOT 1
   OR request_schema <> 1
   OR kind NOT IN ('edit_segment', 'edit_segment_batch',
                  'edit_segment_grid_batch', 'undo_segment_batch')
   OR (record_type = 'dispatch' AND kind = 'edit_segment')
   OR (kind = 'edit_segment' AND
       json_type(safe_json, '$.segment_id') IS NOT 'text')
   OR (kind <> 'edit_segment' AND
       json_type(safe_json, '$.project_id') IS NOT 'text');

-- H3: conflicting witnesses (even if one points outside the requested P).
SELECT operation_id, project_id, owner_count
FROM archive_history_owners WHERE owner_count <> 1;

-- H4: genuinely unscoped *otherwise valid* baseline single edits.
-- Includes valid rejected/not-found requests and history after segment deletion.
SELECT h.operation_id, h.canonical_segment_id, o.request_json,
       o.request_sha256, o.outcome_json
FROM archive_history_headers h
JOIN operations o ON o.id = h.operation_id
LEFT JOIN archive_history_owners a ON a.operation_id = h.operation_id
WHERE h.record_type = 'operation' AND h.header_matches = 1
  AND h.kind = 'edit_segment' AND h.request_schema = 1
  AND json_type(h.safe_json, '$.segment_id') = 'text'
  AND a.operation_id IS NULL
ORDER BY h.operation_id;

-- H5: exhaustive unclassified operation/dispatch identity diagnostic.
SELECT DISTINCT h.operation_id
FROM archive_history_records h
LEFT JOIN archive_history_owners a ON a.operation_id = h.operation_id
WHERE a.operation_id IS NULL
ORDER BY h.operation_id;
```

H4 is not proof that a row is legitimate rather than corrupt: that label applies
only after its original V1 request/hash/outcome/history validation succeeds.
Conversely, H4 being empty does not clear H2/H3/H5. Unresolved H2 records cannot
be admitted solely because the dispatch-column witness supplies an owner.

After preflight succeeds (or every non-P record is positively proven unrelated),
the following are the exact history row extractions. Do not add an actor filter,
`acknowledged_at IS NULL`, a live-segment join to batch/undo, or a changed-only
filter. All queries use the same read transaction as current rows and assets.

```sql
-- H6: all terminal single edits attributable to P.
SELECT o.* FROM operations o
JOIN archive_history_owners a ON a.operation_id = o.id
WHERE a.owner_count = 1 AND a.project_id = :project_id
  AND o.kind = 'edit_segment' AND o.request_schema = 1
ORDER BY o.created_at, o.id;

-- H7: terminal direct/grid propagation, including no-op/conflict/rejected.
SELECT o.* FROM operations o
JOIN archive_history_owners a ON a.operation_id = o.id
WHERE a.owner_count = 1 AND a.project_id = :project_id
  AND o.kind IN ('edit_segment_batch', 'edit_segment_grid_batch')
  AND o.request_schema = 1
ORDER BY o.created_at, o.id;

-- H8: terminal undo; original-ID references do not select foreign operations.
SELECT o.* FROM operations o
JOIN archive_history_owners a ON a.operation_id = o.id
WHERE a.owner_count = 1 AND a.project_id = :project_id
  AND o.kind = 'undo_segment_batch' AND o.request_schema = 1
ORDER BY o.created_at, o.id;

-- H9: every history ordinal for the selected terminal set H6 UNION H7 UNION H8.
SELECT c.* FROM operation_changes c
JOIN operations o ON o.id = c.operation_id
JOIN archive_history_owners a ON a.operation_id = o.id
WHERE a.owner_count = 1 AND a.project_id = :project_id
ORDER BY c.operation_id, c.ordinal;

-- H10: pending AND completed; acknowledged AND unacknowledged.
SELECT d.* FROM operation_dispatches d
JOIN archive_history_owners a ON a.operation_id = d.operation_id
WHERE d.project_id = :project_id
  AND a.owner_count = 1 AND a.project_id = :project_id
ORDER BY d.created_at, d.operation_id;

-- H11: exact pre-v9 provenance for selected terminal operations.
SELECT l.* FROM operation_dispatch_legacy l
JOIN operations o ON o.id = l.operation_id
JOIN archive_history_owners a ON a.operation_id = o.id
WHERE a.owner_count = 1 AND a.project_id = :project_id
ORDER BY l.operation_id;

-- H12: current-row revision/draft history; no active-client/state filter.
SELECT r.* FROM segment_revisions r
JOIN segments s ON s.id = r.segment_id
WHERE s.project_id = :project_id
ORDER BY r.segment_id, r.version, r.id;

SELECT d.* FROM edit_drafts d
WHERE d.project_id = :project_id
ORDER BY d.client_id, d.segment_id;
```

Additional required consistency checks before creating the archive:

- Every selected batch terminal belongs to exactly one of dispatch or legacy
  provenance; every selected legacy marker has its selected terminal parent.
  Completed dispatch equals its terminal request/identity/hash and valid state;
  pending dispatch has no terminal row and has no completion/ack timestamp.
- Every non-null `segment_revisions.operation_id` resolves to selected exact
  history. An unexplained dangling reference is corruption; do not synthesize
  an operation. Public legacy revisions with a null operation ID stay null.
- A draft's `pending_operation_id` may legitimately name an unsubmitted request
  absent from both journals. Preserve that exact draft and mark it unresolved;
  do not fabricate a pending dispatch. If a journal row exists, its immutable
  request/actor/version and project must agree. A draft alone is not permission
  to rewrite or attribute an otherwise unscoped historical operation.
- Applied undo requires its original's selected receipt and complete changed
  subset; a rejected foreign/missing-original request does not. Do not traverse
  arbitrary attempted IDs inside rejected patches for resource/history closure.
- Unknown future kind/schema handling needs an explicit supported archive
  ownership envelope and opaque-retention policy before these finite queries
  are extended. Unsupported is not permission to omit bytes or auto-resume.

## Ambiguous legacy history: fail closed and preserve a way out

V1 single-edit canonical JSON and `operation_changes` snapshots contain no
project/file identity. Once the segment is gone, the missing information may
be mathematically unrecoverable from this database. A rejected `not_found`
request may never have belonged to any project. No heuristic can honestly
recover that provenance.

Recommended project-backup result:

1. If an operation has contradictory scope, return `archive_scope_conflict`.
   If a valid historical operation has no provable scope, return
   `archive_scope_unknown`. If it is malformed, use corruption/unsupported
   diagnostics instead. Publish no archive and leave any destination unchanged.
2. A truly unscoped record blocks the **complete** project archive for every P
   it cannot be proven unrelated to. Do not distribute that record to all
   projects or attach the whole workspace's private journal to one project.
   A counts-only project-facing diagnostic can direct the workspace owner to
   the local repair tool; detailed raw history stays in the privileged local
   workspace context.
3. Offer a lossless workspace backup, then explicit ownership repair. Neither
   deleting the operation nor downgrading to format 2 is a remedy. A current-
   state-only handoff must be labeled incomplete and cannot satisfy this backup
   gate. Ordinary translation need not be disabled merely by an unavailable
   complete-project export when normal startup's integrity checks pass.

The lossless workspace backup is an actual required production packet, not the
existing project archive under a different label. Use SQLite's online backup
API (or an equally proven consistent checkpoint protocol), never an unsynchronized
copy of the main DB while WAL writes continue. Preserve every user table,
unknown/legacy table, operation byte field, catalog generation, application
setting and encrypted credential value, plus all required project and workspace
assets. Hold the stable-asset snapshot/catalog boundary while capturing DB rows
and exact generations. Include non-catalog legacy assets only through a proven
stable-adoption/snapshot provider; unavailable assets cause explicit failure,
not a silently partial backup. Full-workspace authority is required; project
access alone does not authorize reading other projects or installation secrets.

Restore that snapshot to an isolated workspace identity/destination, never merge
it into an unrelated live workspace or overwrite its credentials. Preserve an
immutable source snapshot and verify table counts/digests and all assets before
activation. Archived restore-journal paths, leases and tokens cannot authorize
filesystem operations on another machine. Use a validated workspace-path
mapping/recovery plan; quarantine unresolved journals and preserve their exact
original bytes until an explicit recovery step can act on owned paths. Batch
pending work remains pending until normal exact-ID, actor/project and actual
native-owner recovery checks allow it; backup restore itself sends no provider
requests and acknowledges no operation. Lossless bytes and fully usable restored
behavior both need acceptance tests; bytes alone do not complete this obligation.

## Additive provenance and explicit repair

Propose a new separately allocated provenance relation (logical name
`operation_project_provenance`; no DDL or version reserved here) whose records
bind operation ID, project ID or an explicit `workspace_unscoped` classification,
kind/schema/actor, exact request SHA-256, evidence origin, and audit identity/time.
Future accepted/staged operations record project provenance in the **same
transaction** as the first durable operation/dispatch; it must survive segment
and project deletion. The service/native authority supplies scope, not a
renderer inference. For single edits, capture the verified segment's project
before deletion can race the write. A missing-segment request with no provable
project is explicitly workspace-scoped; do not invent P just to make backup pass.
V1 request/receipt serialization is unchanged by this sidecar.

For a staged operation the provenance may precede the terminal `operations`
row, so a terminal-only FK cannot express the whole lifetime. Freeze the exact
relation/journal constraint and lifecycle with the operation-service owner. The
record cannot be reassigned by ID reuse, and a project deletion must not cascade
away scope evidence or immutable operation bytes. Provenance is not a new grant
to execute old operations; actual invocation authority remains unchanged.

Repair is a separate local workspace-owner action with an immutable source
backup and an inspectable evidence report. It may use a verified prior DB backup,
import/reconciliation tombstone, exact retained request with independent scope,
or an explicit human attribution decision. Store the decision/evidence origin
as such; do not label a human classification historical proof. Contradictory
existing witnesses require a corruption repair workflow, not a last-writer-wins
override. An irreducibly unscoped record may be explicitly classified
`workspace_unscoped`, retaining all bytes in workspace backup and recording why
it is not part of a particular project's history. If no justified classification
can be made, complete project export stays unavailable; no destructive shortcut.

The archive codec must include provenance for all selected operation/dispatch
IDs once this relation exists and validate it against the unmodified witnesses.
Only an explicit provenance-aware query revision may use those records to clear
H4/H5; do not edit the baseline views above to consult an imaginary existing
column. Repairs are auditable/additive; corrected classifications retain their
superseded evidence trail rather than silently overwriting it.

## Collision, insertion and restart contract

Project, file, segment, operation, draft and project-local relation identities
are not merged or renumbered. Any existing collision rejects the entire project
restore, even if a terminal operation's raw request happens to match. This is
restoration, not invocation of its idempotent mutation endpoint. Recheck under
the immediate insert transaction after read-only preflight.

Shared clients/TMs/TUs/glossaries/entries/profiles/cards/card revisions/characters/
phases/prompts may reconcile only through a declared shared-resource rule with
the complete exact row and asset-version identity. Check alternate unique keys,
not only primary IDs: character keys, phase keys, alias normalized keys,
phase-boundary uniqueness and rework's open-request uniqueness all matter.
Never modify a shared live row or alias to force compatibility. Unknown
reference-bearing metadata or unavailable asset version causes explicit failure.

Extend `archive_row_key`, exact-row comparison and restore-journal cleanup for
all composite keys: card revisions; project-resource/card/character links;
speaker links; `(operation_id,ordinal)` changes; and `(client_id,segment_id)`
drafts. Journal exact inserted rows and owned files only. Reconciled shared rows
must not be deleted during rollback/restart cleanup. Recheck full fingerprints
before cleanup so a later unrelated edit is not removed as stale restore work.

Insert in explicit dependency order with FK checks enabled, not alphabetical
table order: shared parents and prompt ancestry; project; file/card/voice
dependencies; segments; operation rows; changes/provenance/revisions/drafts/
dispatches and remaining links. Handle documented cycles with a validated
transaction plan, not disabled integrity. Non-FK historical references receive
the semantic checks above. Destination installation meta must already be
valid; final ledger validation covers restored completed/acknowledged and
pre-v9 operations at schema 9 **and schema 10** before activation. No migration
may turn omitted dispatch history into newly blessed legacy membership.

Preserved-document identities and stable-asset catalogs are **new, not current**
tables. Their exact row sets join the successor inventory when root freezes
their schema. Each selected file still requires its source asset, each declared
preserved document its additional original, and each manifest asset exactly one
matching catalog identity/generation/path/length/digest. History/resource closure
must also close required avatars and other declared assets. DOCX source coverage
is a backup dependency; DOCX target grammar is a separate export/edit dependency.

## Acceptance and packet handoff

Preparation validation used Python with `-B`, standard-library `sqlite3`, the
literal current `SCHEMA_SQL`, and the SQL blocks in this document. All 39 fresh
physical tables were accounted for; all five TEMP views and twelve diagnostic/
extraction statements executed. Synthetic ownership-envelope cases checked
P/Q separation, an unscoped single edit, deleted-segment change ordinals,
acknowledged and pending dispatches, legacy membership, a P undo naming Q's
original, a contradictory dispatch/canonical project, and malformed JSON.
They passed. These deliberately minimal envelopes are not full service
canonical fixtures and do not prove archive, replay, migration or product
behavior. No Cargo, production build, database migration or application write
was performed.

Required concrete fixtures include P and Q, all four known operation kinds,
terminal no-op/conflict/rejected/applied outcomes, pending/completed/acknowledged
dispatches, pre-v9 operations, deleted-segment changes, a valid unscoped single
edit, a truly unscoped not-found edit, an applied undo and a rejected undo naming
Q's original. Prove no Q history or segment is emitted, no P outcome/ordinal is
lost, and every unclassified record has an explicit non-success path. Mutate
one canonical/column scope witness, hash, provenance marker, original receipt,
reference and collision key; each must fail without publication.

Archive/restore must retain exact V1 byte fields and complete V2 presence states,
all selected resources and their reference closure, immutable assets, draft
generations, and original acknowledgement times. Cover fresh/legacy/current
schema admission, format-2 conversion, owned cleanup after every failure phase,
restore/reopen followed by exact-ID replay/undo, and independent ZIP/SQLite/hash
inspection. A full-workspace fixture must retain unscoped and unknown-table
bytes while preventing archived paths/credentials from activating in the wrong
workspace. Project-only restore tests cannot prove this fallback.

Root can now freeze: (a) the table/closure and collision policy above; (b) explicit
shared-card projection and mixed-project dependency failures; (c) the provenance
record/repair codec and workspace-backup ownership; and (d) asset-table names and
the single successor manifest. L02-05B storage work remains independent and
release-gated; asset service and DOCX source verification can proceed alongside
the single archive implementation owner. No archive number is assigned here,
and complete backup, all formats and all rival obligations remain required.
