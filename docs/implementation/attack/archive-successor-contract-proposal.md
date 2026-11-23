# Complete project archive successor: proposed freeze contract

Status: **proposal for root freeze**, originally prepared from integration
`68d36afe2acead6d7d48b4337fe28d62ec1769bc` and re-baselined on 2026-09-09 to
integration `6e95e7d` (schema 10 integrated; `SCHEMA_VERSION = 10`) after the
independent freeze review in
`docs/acceptance/competitive/2026-09-09-archive-contract-freeze-review.md`.
No archive number, schema number,
production table, public DTO or command is allocated by this document. Names
and records below are explicit candidates for the archive implementation, not
already accepted Rust/TypeScript interfaces. `NEXT` is a placeholder, not a
valid manifest value.

Read with [the integrated inventory](archive-inventory-and-ownership.md),
[L02-05B](packets/L02-05B.md), [the preserved backup proposal](preserved-backup-contract-proposal.md),
[L06 identity](l06-preserved-document-contract.md), and the target proposal
frozen by [L06-04B](packets/L06-04B.md). The inventory, presence packet and older
preserved contracts were unchanged between their reviewed versions and this
baseline. This proposal resolves their remaining joint-archive choices below;
root acceptance is still required for the proposed refinements.

The successor is a complete snapshot of attributable project state, resources,
history and owned assets. An unavailable dependency or ambiguous historical
owner yields an explicit failure, never an incomplete archive labeled complete.
A lossless workspace backup and explicit repair remain required ways to retain
unattributable bytes. DOCX source/target engines, other preserved formats,
complete restore usability and every rival obligation remain part of the goal.

## Identity decisions

Three identities must remain separate:

| Identity | Proposed representation | Meaning and lifetime |
|---|---|---|
| Logical asset | `(owner_table, owner_row_id, kind)` | The project file source, card avatar, or preserved original being referenced. Does not identify bytes by itself. |
| Immutable asset version | Logical identity plus non-nil UUID `generation`, exact `bytes`, SHA-256 | One committed immutable byte sequence. Replacing bytes always creates a generation; identical bytes under two identities still remain two assets. |
| Document epoch | Explicitly tagged `uuid` or `revision` value, selected by a registered format profile | Source/binding identity used by edit concurrency and source manifests. Target edits advance target revision, not document epoch. |

Candidate epoch JSON is exactly one of
`{"kind":"uuid","value":"<canonical UUID>"}` or
`{"kind":"revision","value":<nonnegative signed-64 integer>}`. Unknown kinds,
extra fields, null values, floating revisions and cross-kind equality reject.
The profile fixes which kind is legal; a parser never guesses it from a string.
This tagged archive envelope does not change existing operation request fields.

For **DOCX preserved v1**, retain the existing UUID epoch and the explicit
`artifact_generation == document_epoch` constraint. Preserve its raw UUID bytes
in the frozen source/unit/target digest transcripts, and retain the path
`.housecat/preserved/docx/<file-id>/<epoch-uuid>.docx`. This is a DOCX-v1 profile
rule, not a generic conversion between revisions and UUIDs.

The L06 SDLXLIFF proposal's numeric revision epoch is different. Its eventual
registered profile uses `revision` and a separately generated asset UUID; it
must not coerce revision `1` to a UUID or change V1 receipt serialization.
An unsupported preserved profile blocks that project's complete archive until
its verifier exists. Ordinary legacy files of every existing format still
archive their exact rows/metadata/source assets; they are not silently converted
to a newly preserved profile. Other formats remain required implementation work.

Proposed refinement to the older backup proposal: unique logical triples remain
the **current-asset cardinality** rule, while immutable version identity includes
generation. This permits retaining positively owned historical generations when
history still depends on them. There is exactly one current version for each
currently required logical asset. A historical version is not an additional
current source/avatar/original and cannot satisfy a missing current version.
This extension requires root approval; the older globally unique-triple rule
cannot express two retained generations of one logical asset.

## Candidate successor manifest and row encoding

The proposed manifest has exactly these fields:

```text
ProjectManifestNext {
  format: NEXT,
  archive_kind: "project",
  project_id: canonical non-nil UUID,
  snapshot_id: canonical non-nil UUID,
  created_at: RFC3339 UTC string,
  source_database_schema: positive integer,
  dispatch_lineage: { installed_schema: 9 },
  tables: [TableInventory],
  assets: [AssetInventory],
  projections: [RowProjection]
}
TableInventory { name, member, rows, bytes, sha256 }
AssetInventory {
  owner_table, owner_row_id, kind, generation,
  role: "current" | "historical",
  member, restored_path, bytes, sha256
}
RowProjection {
  table, row_key, field, reason,
  source_value, archive_value
}
```

`rows` and `bytes` are nonnegative JSON integers within the declared resource
caps, digests are exactly 64 lowercase hexadecimal characters, and asset kind
strings are exactly `project_file_source`, `character_card_avatar`, and
`preserved_document_original`. Additional asset kinds require an explicit
codec/version decision before a producer can persist them. An asset's digest
authenticates agreement with previously committed catalog bytes, not the human
identity of whoever supplied an archive; no digital-signature claim is made.

Manifest format selects the whole row codec and table set. Source DB schema is
provenance and an admission check, not permission to choose different fields
per row. The decoder accepts only a registered source-schema/row-codec mapping.
The presence foundation is schema 10; asset/provenance storage migrations are
separately root-owned and unnumbered here. The eventual successor must list its
actually supported source schemas before release.

Each table member is UTF-8 JSON with exactly `{ "name": TABLE, "rows": [...] }`.
Every row has the exact column set in the appendix or the separately frozen new
relation codec below. Required nullable columns remain present with JSON null.
SQL INTEGER is an exact signed-64 JSON integer, SQL REAL a finite JSON number,
SQL TEXT a strict UTF-8 JSON string, NULL null, and BLOB exactly
`{"blob":"<lowercase even-length hex>"}`. Do not pass integer row values
through JavaScript Number or convert booleans to integers. Each column's
registered SQLite type/nullability/domain is additionally validated. Invalid
UTF-8 TEXT fails project backup instead of passing through `from_utf8_lossy`.
The workspace snapshot retains the original database bytes for repair.

JSON envelopes reject duplicate/unknown/missing fields and trailing input.
Embedded history JSON remains a string, never decoded-and-reserialized as the
archive value. Escaping it in the outer JSON must round-trip its exact UTF-8
bytes, including whitespace and key order. Table digests cover the exact staged
member bytes; operation digests continue to cover their original request bytes.
Rows use deterministic primary/composite key order; table inventory uses the
fixed appendix order. ZIP entry order is irrelevant.

Each logical table has one `<name>.json` member and one inventory entry even
when empty. ZIP entries are exactly manifest, required tables and declared
asset members. No directories, duplicate/normalized-colliding names, undeclared
files or manifest-driven arbitrary table/column names are allowed.

## Inclusion, references and storage records

The successor includes the inventory's **29 project-content tables**, plus
candidate logical archive relations `preserved_documents`, `asset_versions`,
`operation_project_provenance`, `draft_source_contexts`, `asset_owner_events`,
and `asset_retention_references`. These logical member names do not allocate
physical DB tables. Root must freeze a lossless storage-to-archive mapping for
them; an implementation cannot serialize a partial in-memory approximation.

The inventory's extraction/joins, settings-plus-links union, complete history
and shared-resource closure are binding inputs. In particular, preserve every
selected revision, draft client/state, operation outcome, change ordinal,
pending/completed dispatch, acknowledgement timestamp and legacy marker. Do not
filter by current actor, live segment, changed-only outcome, active state or
`tm_type <> 'master'`. A required resource forbidden by the applicable backup/
export policy causes `archive_dependency_unavailable`; no settings ID is erased
to make backup succeed. Do not import another project's private rows to satisfy
a mixed-project style/example reference. Complete-workspace backup retains that
full graph under workspace authority.

The five installation tables (`mt_configs`, `app_settings`, `schema_version`,
`restore_journal`, `operation_dispatch_meta`) are not project-content members.
They remain mandatory workspace snapshot content. Embedded project settings,
including project provider configuration, remain exact confidential project
data; restore does not enable a provider or submit a draft.

FTS state is derived, never a member. The registered derived effects at the
supported schema are exactly: `translation_units` INSERT/DELETE/UPDATE →
`tu_fts` (FTS5, `content='translation_units'`, `content_rowid='rowid'`)
through the triggers `tu_fts_insert`, `tu_fts_delete`, `tu_fts_update`
(`schema.rs` lines 64-83), whose definitions must match `SCHEMA_SQL` exactly on
the destination before the insertion transaction opens (fail closed
otherwise). Restore inserts content rows only and relies on these triggers; it
issues no `'rebuild'` and never writes `tu_fts` or its four shadow tables
directly. The rollback cascade enumerator treats writes by these three
triggers as registered derived effects that are neither journal-owned nor
conflicts, and the six `validate_*_target_presence_*` triggers installed by
migration 10 as registered non-writing constraints. Any other trigger on a
registered table is unknown and yields `restore_rollback_conflict`. After
publication and after every rollback, run
`INSERT INTO tu_fts(tu_fts) VALUES ('integrity-check')` under the exclusive
lease; failure is a restore failure, not a warning. Workspace snapshots retain
the shadow tables byte-for-byte and skip this step.

Unknown live user tables with unclassified ownership block a complete project
claim; the workspace path must retain them rather than drop them.

Candidate new relation fields, with exact codecs to freeze before storage use:

```text
preserved_documents row {
  record_id, file_id, project_id, role, format_profile,
  document_epoch, original_generation, artifact_relative_path,
  original_bytes, original_sha256, unit_manifest_sha256,
  source_binding_manifest
}
asset_versions row {
  owner_project_id, owner_table, owner_row_id, kind, generation,
  role, storage_relative_path, bytes, sha256
}
operation_project_provenance row {
  operation_id, decision_id, decision_sequence,
  supersedes_decision_id, classification,
  kind, request_schema, actor_id, request_sha256,
  document_context, evidence_origin, evidence_references, decided_by, decided_at
}
```

All fields are required; only `supersedes_decision_id` is nullable. IDs use
canonical non-nil UUIDs; `owner_row_id` is a canonical primary identity for its
closed owning table, not a display name. `document_epoch` is the tagged object
above. `source_binding_manifest` is a strict profile-versioned immutable source
manifest with ordered unit IDs/indices and structural bindings, **no target
text**. Candidate `format_profile` strings are `docx_preserved_v1` and
`sdlxliff12_preserved_v1`; the latter is reserved, not admitted until its source
and target verifiers are frozen. No unknown profile is silently treated as one
of them. The source package and manifest are stored once per document epoch;
current segment binding properties must agree with that manifest. Its exact
format-specific serialization/verifier must be frozen by the format owner;
backup may not invent SDL or DOCX binding fields. Retaining a manifest here
allows historical source identities to survive replacement of current rows.

`record_id` is a proposed immutable storage/archive UUID for that epoch record,
not a new public document or mutation identity. The stable document identity
remains `file_id`; uniqueness also covers `(file_id, document_epoch.kind,
document_epoch.value)`. `role` is `current` or `historical`, with at most one
current epoch per file. A preserved-original asset's `owner_row_id` names this
record UUID; its member/path still derives from the record's file and epoch.
This explicitly refines the older proposal's file-ID-only row key to retain
multiple epochs without overwriting old manifests. DOCX public identity fields,
epoch UUID bytes and digest formulas remain unchanged. Root must approve the
storage mapping before any producer persists such records.

A current epoch requires its live archived ProjectFile and full current segment
coverage. A retained historical epoch may have a deleted original file or units;
it requires positive retained project ownership and complete immutable source
manifest, not invented current ProjectFile/Segment rows. Its source verifier
must check the same profile's identities, order and digest against that retained
manifest and original package without requiring today's segment selection.
The exact retained-manifest verifier is a storage implementation prerequisite;
the current live-row source-coverage API alone is insufficient for this case.

`asset_versions` key is the logical triple plus generation. All currently
required triples have exactly one `current` row. An owner/generation appears
exactly once in the manifest and catalog projection with matching role, path,
length and hash. Distinct identities with identical bytes remain distinct
members. No content-based deduplication may collapse required identities.

Retained historical versions require positive project ownership and a declared
retention/source-history relationship; do not scan the filesystem for extra
versions. Include every such version retained by the authoritative catalog,
even when its original live owner row has been deleted. Its immutable owner
provenance and retained source manifest must survive deletion; if that proof is
missing, fail with `archive_history_asset_unavailable`. Current assets always
require their live owning row. GC cannot retire a generation while any retained
history, source epoch, draft, read lease or backup lease still requires it.
The final storage packet must implement these retention references, not merely
add a `historical` boolean to orphan paths. Existing history without preserved
artifact references remains exact existing history; never fabricate old epochs.
For ordinary source/avatar generations, the source manifest requirement means
their exact retained owner event and catalog proof below; do not require a DOCX
manifest for a PNG or plain source file.

Provenance `classification` is exactly `{kind:"project",project_id:UUID}` or
`{kind:"workspace_unscoped"}`; the latter is not a P project member. Origins are
`service`, `verified_legacy_evidence`, or `operator_attestation`, with an ordered
list of evidence IDs/digests and an audit trail. Per-operation decision sequence
is monotonic; supersession forms one acyclic chain. Service-generated scope is
immutable; contradictory witnesses require explicit corruption repair, not an
ordinary reassignment. Include the selected operation's complete relevant
decision trail without embedding other projects' database backups as evidence.
Opaque evidence references attest what was used; unavailable external evidence
must not be described as independently verified at restore time.

Candidate evidence-reference fields are exactly `evidence_id` (UUID),
`artifact_sha256` (digest) and `kind` (`prior_workspace_snapshot`,
`retained_scope_record`, or `operator_report`). They do not name executable
filesystem paths. `RowProjection.row_key` is the ordered JSON array of primary
key scalar values from the table codec (one UUID for ordinary ID tables).
Projection reasons are exactly `portable_project_root`, `portable_source_path`,
`portable_avatar_path`, `shared_card_owner`, and `portable_catalog_path`;
the validator rejects an otherwise plausible transformation under the wrong
reason or table/field combination.

### Discovering historical asset generations without guessing

The baseline's generic V1 **and accepted generic V2** edit/batch snapshots do
not themselves identify a document epoch or asset generation. Adding presence
does not add that evidence. Never extract an epoch from a target's text/code IDs,
a timestamp, current file metadata, operation ordering, or the current catalog
pointer. The same target string can occur under different source packages.

Proposed `document_context` is exactly one of:

```text
{ kind: "plain", references: [] }
{ kind: "legacy_unbound", references: [] }
{ kind: "preserved_pending", references: [PreservedReference] }
{ kind: "preserved", outcome_sha256, changes_sha256,
  references: [
    { project_id, file_id, preserved_record_id, document_epoch,
      original_generation, original_sha256, unit_manifest_sha256,
      phase: "before" | "after", segment_ids: [UUID] }
  ] }
```

These are proposed additive provenance fields, not additions to immutable V1/V2
request or receipt objects. `changes_sha256` covers a length-prefixed transcript
of all original operation-change rows in ordinal order, including SQL types,
null markers and raw before/after JSON bytes; `outcome_sha256` covers the exact
UTF-8 outcome string. Proposed transcript bytes are
`LP(UTF8("housecat.archive.operation-changes.v1")) || U64(row_count)` followed
by each row's fields in this exact order: `operation_id`, `ordinal`,
`entity_kind`, `entity_id`, `before_revision`, `after_revision`, `before_json`,
`after_json`. `U64` and signed `I64` are big-endian eight-byte integers;
`LP(bytes) = U64(byte_length) || bytes`. Encode each field as byte `0x00` for
SQL NULL, `0x01 || I64(value)` for INTEGER, or `0x02 || LP(UTF8(value))` for
TEXT. Reject other storage classes; preserve raw JSON text, do not canonicalize
it. Sort by the numeric ordinal and reject duplicate/gapped ordinals under the
operation kind's own history contract. This is a proposed sidecar-only digest,
not a replacement for an existing operation hash. Root freezes it with the
provenance packet before use. A pending operation has no outcome/changes yet: it uses a
separate exact `preserved_pending` variant with only the immutable reference
list; the terminal transaction records the complete successor decision and
hashes, retaining the pending evidence. No empty hash stands for unavailable
terminal data. `PreservedReference` means exactly the reference object spelled
out in the terminal variant above; both variants require a nonempty list,
duplicate-free full reference tuples and duplicate-free segment IDs. Never
infer an empty preserved context from missing provenance.

Before any public preserved-format writer is enabled, that writer must record
the verified format/source references in the same transaction as staging or
terminal mutation. Capture every source binding the request actually depended
on, including a donor or no-op recipient absent from changed-only history.
Before/after references permit an explicitly governed source conversion to
retain both epochs. A frozen future canonical document request may itself carry
these witnesses; only its registered typed decoder may extract them. The
generic V1/V2 kinds require the additive record. Restore verifies record-to-
request hash, outcome hash, complete change transcript and source-manifest
relationships before any reference selects an asset.

Exact discovery algorithm:

1. Select P's operations using the inventory ownership protocol. For each,
   obtain references only from its registered immutable canonical document
   envelope or its verified additive `document_context`. Union by exact
   `(project_id,file_id,epoch-kind,epoch-value,original_generation)`.
2. Resolve each tuple to one retained preserved record and one catalog version;
   compare the original/package and unit-manifest digests, file/project,
   segment binding membership and before/after phase. Require the retained
   record's source coverage to regenerate from that exact package.
3. Include those generations as historical when they are not the current
   version. Keep the current generation independently because current rows need
   it. Identical hashes never permit substituting a different generation or
   epoch. Missing record, ownership, reference or generation yields
   `archive_history_asset_unavailable` before publication.
4. Apply the same registered-reference rule to retained drafts and source-
   conversion history. A retained catalog generation requiring archival must
   have explicit retention evidence; a file in a directory is not that evidence.
   Unknown reference-bearing history fails, rather than silently selecting only
   the current asset.

`plain` must be recorded from the verified plain binding at the original write.
`legacy_unbound` requires proven pre-preserved-protocol lineage or a verified
prior snapshot/conversion record establishing that no preserved binding was
recorded for this operation. It preserves the exact legacy bytes and selects
**no guessed historical generation**. It is not a claim that old source files
which were never retained can now be regenerated. Existing preserved-bound
history lacking such proof is unresolved, even if its target resembles plain
text. An operator's unsupported guess cannot manufacture a historical asset
association; keep that history in the lossless workspace path until explicit
evidence-based repair is possible. Historic source-regeneration gaps remain
visible full-goal obligations, not a silent backup success claim.

Concrete reference-oracle fixture to implement before freeze acceptance:
one file F in P has old epoch E1/generation G1/package digest H1, current
E2/G2/H2, and operation O with immutable request R, outcome U and changes C.
Use fixed distinct UUID literals for E1/E2/G1/G2 in non-DOCX profiles; DOCX v1
uses E1=G1 and E2=G2 as required by its profile. The test supplies literal
precomputed hashes for R/U/C and each immutable package/manifest.

For the first executable DOCX case, set P, Q, F, O, E1/G1, E2/G2 and absent G3
to canonical UUIDs `00000000-0000-4000-8000-000000000001` through
`00000000-0000-4000-8000-000000000007`, respectively. Both generations initially
contain the committed `tests/fixtures/docx-source-graph/source-graph.docx`
bytes, SHA-256
`33802c8e168de279427fe1fe1c3f873d0de88855e3ab8424bee1b5530a6cf918`.
Thus H1=H2 deliberately tests identity independently of content. Generate each
epoch's source manifest using the independent source-graph fixture oracle's
literal bindings with that epoch's UUID framing, and freeze the two expected
manifests before invoking the archive implementation. Insert a valid committed
V1 edit and a valid V2 presence-only edit using the respective operation
fixtures, retaining their original R/U/C byte fields and literal digest outputs;
each operation gets a verified E1/G1 context. Replace the current binding with
E2/G2. Assert the asset member set contains exactly the E1 and E2 preserved
originals plus separately required current source/avatar assets. Execute each
table mutation below on a fresh copy of this baseline, inspect staged/published
members and destination rows independently, and reopen every successful result.
The operation fixture owner must supply canonical valid receipts, not minimal
JSON envelopes that bypass operation validation.

| Mutation / fixture | Exact expected selection or failure |
|---|---|
| O's verified preserved context references E1/G1; current F references E2/G2 | Both original generations are archived, each once; restoring/reopening verifies O against G1 and current rows against G2. |
| Delete G1 while G2 remains; or change O's reference to an absent G3 with the same package hash | `archive_history_asset_unavailable`; G2 is never substituted and no archive is published. |
| Strip O's required context, or retain only its bare target text / current F metadata | Explicit history-reference failure; no inferred epoch. |
| Keep request hash but swap outcome U or omit one ordinal from C | Provenance/hash mismatch before asset selection; no partial archive. |
| Reference a retained record owned by Q or a different file with identical bytes | Ownership/binding mismatch, zero Q asset/history inclusion. |
| Proven legacy-unbound V1 O plus later converted current F at E2/G2 | O's exact original bytes retained; G2 included only as current, never asserted to be O's historical source. |
| Pending preserved dispatch becomes terminal during the snapshot boundary | Entire pre-terminal or post-terminal reference state, never pending context paired with a different terminal outcome. |

The asset/provenance owner must turn these into concrete package/database
fixtures and an independent expected inventory before the public preservation
cutover. This proposal does not claim that the currently missing historical
reference sidecars or retained-manifest verifier already exist.

### Draft identity and generation are independent source witnesses

An operation sidecar cannot bind a draft. `pending_operation_id` may be NULL,
and a pending operation for generation 7 does not bind the latest generation 8.
Proposed exact additional archive relation:

```text
draft_source_contexts row {
  client_id, project_id, segment_id, generation,
  file_id, base_revision, latest_target, latest_target_present,
  binding, captured_at
}
binding =
  { kind: "plain", source: AssetKey }
  | { kind: "preserved", reference: PreservedReference }
  | { kind: "legacy_unbound", evidence: [EvidenceReference] }
AssetKey = { owner_table, owner_row_id, kind, generation }
```

The primary identity is exactly `(client_id,project_id,segment_id,generation)`;
`client_id` uses the existing draft client's exact codec, not a newly invented
UUID conversion. Other IDs are canonical UUIDs; generation/base revision use
the draft model's nonnegative integer domain; text/presence use the successor
pair codec. Every field is required, with no NULL defaults. `captured_at` is an
RFC3339 UTC provenance timestamp, never binding evidence by itself.
`EvidenceReference` is the evidence-reference object already defined above;
legacy evidence must be nonempty and meet the same proven-lineage requirement.
A plain binding's asset must be that file's positively owned ordinary source
generation; a preserved reference must identify exactly this project/file/unit,
with `phase:"before"` and exactly `[segment_id]`. No operation/outcome hash is
required to express a draft that has never been staged as an operation.

This immutable row is written atomically with initial draft persistence and
every new generation, after checking the actual segment/file binding in that
transaction. For the current draft, compare all four key components,
`base_revision`, exact latest target bytes and presence to its context. Changing
any of those values requires a new generation/context; a state/error/pending
acknowledgement update alone does not rewrite the existing context. Existing
V1/V2 request, outcome and pending-request strings remain byte-identical.
Retained keys cannot be recycled after deletion: recreating a draft under the
same client/project/segment uses a generation greater than every retained one,
or the existing client lifecycle supplies a fresh client identity. Equal keys
are accepted only as exact idempotent context replays. Never overwrite an old
context to accommodate a reset generation counter.

Retain each context while it is the latest persisted draft generation, a pending
generation, or referenced by retained operation/conversion/deletion history.
The corresponding asset references and owner evidence are retained for the same
lifetime. A draft may therefore need two contexts: the current generation and
the older pending generation. Check the latter against `pending_generation` and
the exact decoded pending request, and, when present, its operation provenance;
compare target/base/source witnesses using that request kind's typed decoder.
Do not demand the current draft text match the older pending request. A dangling
pending ID remains an unresolved draft under the existing recovery contract;
it still needs its independently captured source context, without synthesizing
an operation or dispatch.

Source conversion retains the old context and writes any rebased replacement
as a new generation under the new epoch. It must never rebind old target bytes
silently. An unrebasable old draft remains retained and explicitly unavailable
for application until the format's conversion/recovery workflow resolves it.
Deleting its file/segment must preserve every retained context and its source
asset/owner evidence before the live FK cascade runs. If current draft rows are
removed by existing deletion semantics, retained conversion/deletion history
still selects the immutable contexts; restore does not invent live draft or
segment rows for those historical contexts. New retention records must not have
cascade-to-live-owner foreign keys that erase this evidence.

Extraction unions (a) the latest key of every selected live draft, (b) each
non-NULL pending-generation key, and (c) keys positively referenced by selected
retained histories. It resolves each exact key once, then joins its binding to
the exact catalog version/source manifest. A current-file lookup is only a
consistency check for a still-current binding, never a replacement for a missing
context. Missing, duplicate, cross-project, wrong-generation or conflicting
context fails `archive_draft_context_unavailable`. Pre-cutover drafts require
verified migration/adoption evidence; no implicit `legacy_unbound` default.

Executable counterexamples use client C, project P, file F and unit S: persist
generation 7 under E1/G1, then retain pending operation O7 and persist generation
8 under E2/G2. Archive must include both exact contexts and both originals.
Run separately with no pending operation at all on generation 8: E2/G2 remains
mandatory. Remove context 8, substitute context 7, change only generation 8's
presence, or replace its source reference with current E3/G3: each must fail
before publication even when all target strings are empty. Convert/delete F
after retaining context 7 in history: it and E1/G1 must survive without a live F.
Restore/reopen compares the exact contexts, pending request bytes and independent
expected asset set, then asserts no old draft was silently applied to E2/E3.

### Ordinary historical source/avatar retention has a concrete proof codec

An `asset_versions.role` or `owner_project_id` alone is not ownership/retention
proof. The following two additional proposed logical relations retain the
actual source of that claim, including deleted ordinary file/card owners:

```text
asset_owner_events row {
  event_id, project_id, owner_table, owner_row_id, sequence, previous_event_id,
  action, before_row, after_row, before_asset, after_asset,
  project_witness, retained_draft_keys, recorded_at, evidence_origin, evidence
}
asset_retention_references row {
  reference_id, project_id, asset, owner_event_id, anchor
}
anchor =
  { kind: "owner_event", event_id, phase: "before" | "after" }
  | { kind: "draft", client_id, project_id, segment_id, generation }
```

`asset` is exactly `AssetKey`. `before_asset`/`after_asset` are AssetKey or NULL
for actual nonexistence. `owner_table` is exactly `project_files` or
`character_cards`; kind is respectively `project_file_source` or
`character_card_avatar`. UUID IDs and nonnegative integer `sequence` are strict.
`previous_event_id` is NULL only for the initial event. `action` is exactly
`adopt`, `attach`, `replace`, `remove_asset`, `delete`, `share`, `update`, or
`transfer`; `recorded_at` is RFC3339 UTC. `transfer` is defined as
`before_row.project_id <> after_row.project_id` with the asset identity
unchanged and a `direct` witness on `after_row.project_id`; it is recorded by
the deleting service before `DELETE FROM projects` (today
`ProjectRepository::delete_project` rewrites `character_cards.project_id` to
another linked project before the cascade). The event belongs to the new
owner's chain: its `previous_event_id` is that project's latest event for this
owner (the new owner was a linked project, so a `share`/`adopt` event exists)
and its `sequence` continues that chain. The deleted project's chain gains no
event; it ends at its last event and is retained as evidence under the
survive-deletion rule, since that project can never be archived again.
`before_row`/`after_row` are exact typed row objects from the fixed column appendix
or NULL for actual nonexistence; embedded JSON fields remain raw TEXT strings.
No minimal `{id,project_id}` pseudo-row substitutes for the captured owner row.
`retained_draft_keys` contains duplicate-free exact draft context keys; `evidence`
contains the existing exact evidence-reference objects. `evidence_origin` is
`service`, `verified_legacy_evidence`, or `operator_attestation`, with empty
evidence permitted only for a verified service transaction. Legacy repair must
meet the existing evidence/attestation rules; an attestation is never described
as independently recovered source identity. All fields are present.

`project_witness` is exactly one of:
`{kind:"direct",project_id}` or
`{kind:"shared_card",project_id,link:{project_id,character_card_id},
before_present:bool,after_present:bool}`.
A direct witness must equal `after_row.project_id` when `after_row` is
non-NULL, otherwise `before_row.project_id`.
A shared-card witness must match a captured actual `project_character_cards`
membership in the same transaction; it is invalid for project files. Its project
must equal this event's `project_id`. Events are per project/owner, so P's member
contains its actual P witness and no other projects' membership lists. The share
row proves historical P access to this card, not
ownership of Q's other rows. Current shared-card reconciliation retains the
existing inventory rules. Historical owner snapshots are evidence members,
never instructions to insert a phantom live owner or Q project.
Membership booleans record the actual before/after link state, with at least
one true. A new share is false/true, revocation true/false, and continuing
access true/true. A `share` event with `after_present = true` at
`sequence > 0` must have as its immediate predecessor a `share` event with
`after_present = false`; this is the only allowed discontinuity of that
project's owner-row chain. A link that already exists when this relation is
introduced opens P's chain with `adopt` carrying a `shared_card` witness
`true/true` (the product currently has no link-grant command; links arise from
migration 3 and are removed by `unlink_character_card`).

Card revisions are not scoped by this chain. For a foreign-owned card,
`character_cards` and every `character_card_revisions` row are P members
exactly when a live `project_character_cards (P, card)` row exists in the
snapshot transaction (this is the product's own visibility rule:
`list_character_card_revisions` is unscoped). Avatar generations follow the
event chain: only generations anchored to events whose witness is P are P
members. If P history (`segment_revisions.character_card_id`,
`rework_requests.card_id`, `speaker_card_links.card_id`, or a retained P event)
names a foreign-owned card with no live P link, the complete project archive
fails `archive_dependency_unavailable`; no owner-row snapshot is inserted as a
live card and no Q row is imported to satisfy the FK.

> **Root decision 2026-09-09:** product-aligned revision visibility is frozen.
> The stricter interval rule would require scoping
> `list_character_card_revisions` and is a product change for a later packet,
> not a contract exception.

Under the asset catalog exclusive lease and one DB transaction, a producer
checks the live owner and its current committed asset, captures the complete
before row, performs the owner/version switch or deletion, captures the after
row, and appends the event and its retention references. `replace` requires
distinct old/new generations and non-NULL before/after rows; `delete` requires
the actual before row and NULL after row/asset; `adopt` records the actual initial
owner and stable adopted bytes; `share` records the validated membership change
without inventing a new asset generation. Capture before evidence prior to any
ON DELETE cascade. `attach` has an existing owner, NULL before asset and a new
after generation; `remove_asset` retains the owner, has a real before asset and
NULL after asset (for example clearing an avatar). Both record complete before/
after owner rows. `adopt` may initialize a pre-catalog live owner's first chain
only with verified stable-read evidence; it never invents a deleted predecessor.
`previous_event_id` forms the single per-project/owner acyclic chain;
consecutive before/after states agree exactly except for explicitly recorded
non-asset owner edits, which must be represented by an intervening `update`
or `transfer` event. An `update` keeps the asset identity fixed and records
only the actual changed owner row; a `transfer` is the only `update`-like
event permitted to change `project_id`. A newly shared P chain starts from the actual authorized
card/source state at sharing; do not pull Q's pre-share event chain into P.

Every current ordinary asset needs a retained adoption/transition event and a
reference anchored to its `after` phase, validated also against its live owner.
Every replaced or deleted generation is retained by a `before` reference to that
event for each proved project, with the full prior event chain. This contract
retains those historical events/assets for complete history; no implicit GC or
role change drops them. An additional ordinary-asset draft anchor must resolve
the exact immutable plain draft context and select its same AssetKey. These are
the only two admitted anchor variants for this relation. Preserved originals
remain selected by their separately defined document/draft/operation contexts.
All ordinary generations retained by owner transitions remain in full project
closure regardless of whether a generic V1/V2 receipt names a source generation;
do not invent an operation or document association to justify including them.
Adding another reference-bearing producer requires an explicit codec extension
before use, while every existing ordinary generation stays retained here.
Relation identity is `reference_id`, with an alternate unique key over the full
`(project_id,asset,owner_event_id,anchor)` typed tuple. Derive required owner-event
references independently from every non-NULL before/after asset in each retained
event; require exactly one matching reference for each such phase. An asset's
old `after` reference cannot hide a missing deletion `before` reference. Extra
references require one of the explicitly validated typed anchors above.
Sequence starts at zero, increments by one and has exactly one predecessor/
successor per project/owner; no missing middle event can be normalized away.

Validation starts with selected live owners and retained events whose verified
project witness is P, traverses previous events and all retained draft/anchor
keys, and requires the exact keyed catalog version for every referenced asset.
Compare full owner IDs/kinds/generations, event states, digest/length and project
witnesses. Each catalog historical version must have at least one validated
reference; each validated reference must resolve to one asset, including after
deletion. Reject cycles, forks, missing predecessor/anchor, impossible transitions,
unwitnessed P membership, and missing bytes. Digests detect inconsistency, not
authorship; ordinary untrusted archives still undergo the full structural/scope
validator. Legacy orphan files or catalog entries without events cannot be
adopted by guessed UUID/path/current owner. Complete project archive fails
`archive_history_asset_unavailable` until explicit evidence-based repair; the
lossless workspace path retains their bytes and diagnostics in the meantime.

Concrete ordinary-asset oracle: adopt P's file F with A1 containing literal UTF-8
`old source`, replace it with A2 containing `new source`, then delete F. Retain
all three events and both catalog generations, with no live F. P's archive must
contain both asset members and both before-reference proofs; restore/reopen must
retain them without recreating F. Repeat for P's card K with two independently
valid fixture PNG byte arrays, then deletion; preserve both avatars and full
card rows in the event chain. Repeat with Q's shared card and a witnessed P link:
include only that card evidence/assets and P witness, never Q's project/history.
Delete one predecessor, change the source/card ID, forge P membership, drop the
historical reference, or keep only a role flag: each mutation rejects. Removing
one old file/PNG while leaving a current equal-hash generation also rejects;
no content-identity substitution and no directory sweep repairs it implicitly.

## Project history classification and V1 bytes

Run inventory SQL H1-H12 inside the same pinned read snapshot as all content,
then the strict kind/schema-specific validators. Candidate projection is not
canonical validation. SHA-256, UUID/type checks, duplicate-free headers,
column/canonical equality and the complete selected outcome/history checks all
precede publication. Extend only the exact V2 supported pairs after their
decoders land; schema 10 alone does not expand the operation-version set.

For baseline V1 single edits, the live segment can prove P. Their canonical
request has no project field. Deleted-segment/not-found operations without
independent provenance can remain genuinely unscoped. Batch/grid/undo project
envelopes plus dispatch witnesses must agree. Rejected requests may attempt to
name foreign targets or originals; those IDs are not authority to export the
foreign objects/history. Applied undo must close to its P-owned original receipt
and complete changed subset. Missing current target rows do not erase history.

Proposed decision algorithm for each operation/dispatch identity:

1. Collect only registered typed ownership witnesses and any validated additive
   provenance. Do not inspect arbitrary UUID-looking fields or actor names.
2. Conflicting project witnesses yield `archive_scope_conflict`; unsupported or
   malformed records yield their explicit diagnostics, not a made-up owner.
3. Exactly one proved P selects all its terminal/dispatch/history/provenance
   rows. Exactly one proved Q excludes Q's history without decoding unrelated
   Q outcome payloads. A genuinely unscoped record triggers
   `archive_scope_unknown` for every complete project export it cannot be proven
   unrelated to. Never assign it to every P.
4. A validated explicit `workspace_unscoped` decision keeps the entire record in
   workspace backup. This is an auditable scope classification, not deletion or
   a claim that historical project ownership was recovered.
5. A draft pending operation may not yet exist in either journal. Preserve the
   exact draft as unresolved; do not synthesize a dispatch or auto-replay it.

New accepted/staged operations record additive project provenance atomically
with the first durable record. Capture verified segment project scope before a
concurrent deletion; missing-segment requests without scope are explicitly
workspace-unscoped. No receipt/canonical request is rewritten, no ID is changed,
and no pending-generation condition is relaxed. A provenance relation must
support pending-before-terminal lifetime and survive entity/project deletion;
root owns the physical schema and integrity design outside L02-05B. The
relation therefore carries no foreign key to `operations`. Today
`ProjectRepository::delete_project` deletes the terminal `operations` rows of
the project's dispatches (and `operation_changes` by cascade) before deleting
the project, so "workspace snapshot retains all original bytes" is not true of
projects deleted before that changes.

> **Root decision 2026-09-09:** (i) `delete_project` changes to retain
> operation bytes — an L02 service change with no schema change, assigned to
> Wave B1 and required before the B6 gate; (ii) deletions that occurred before
> that change lost their bytes, and provenance for them is
> `verified_legacy_evidence` at best. The inventory's intent (424-425) stands;
> the current code is the defect. Shared-card ownership transfer on deletion
> uses the `transfer` action.

Repair starts from a verified immutable workspace backup, is a separately
authorized local workspace-owner action, and presents the exact evidence and
decision before committing. Verified prior backups/tombstones may prove scope;
operator attribution is recorded as an attestation. Preserve superseded evidence
and all original bytes. If no defensible classification exists, keep complete
project backup unavailable and keep the workspace backup path usable. Provider
traffic, operation replay, acknowledgement and deletion are not repair defaults.

## Paths, asset snapshot and publication

Apply the preserved-backup proposal's path rules and ceilings: 4,096 members,
1,000,000 rows/table, 2,000,000 aggregate rows, 4 MiB manifest, 64 MiB/table,
256 MiB/asset, 512 MiB expanded total and maximum ratio 200. These are current
bounded-profile limits, not permission to truncate complete history. Over-limit
projects fail explicitly until a root-frozen streaming/sharded profile exists.
Inner DOCX limits remain stricter. Count historical assets and new records too.

Current source/avatar member namespaces are proposed as
`assets/project-files/<id>/<generation>/source` and
`assets/character-cards/<id>/<generation>/avatar`; DOCX originals retain
`assets/preserved/docx/<file-id>/<epoch>.docx`. Adding generation to the first
two older proposed member paths is an explicit companion amendment for multiple
retained generations. Restored current paths retain
`files/by-id/<id>/<generation>/source.<known-extension>` and
`avatars/by-id/<id>/<generation>/avatar.<validated-extension>`.
Historical versions use their same immutable generation-derived namespace,
never overwrite a current source/avatar, and are accessible through the catalog.

Every path is canonical project-relative UTF-8 with `/`, no traversal, empty
components, control characters, ADS colon, drive/UNC prefix, backslash, forbidden
portable characters, trailing dot/space or reserved device component. Reject
symlink/junction/reparse/alias escape. Proposed portable collision comparison is
NFC plus full Unicode case-fold, checked component-wise and combined with actual
destination alias/containment checks. Root must pin the implementation's Unicode
data version before release. This comparison rejects collisions; it does not
rename or normalize stored filenames. Generated UUID namespaces avoid ordinary
display-name collisions. All joins and open handles stay beneath owned roots.

Row projections are limited to project root, project-file source path, card
avatar path, explicitly shared card canonical owner, and catalog storage path.
Each record identifies its exact row key/field and carries the exact source and
archive SQL values. Recompute the allowed archive value from typed identity;
never execute a manifest-specified arbitrary transformation. Preserve display
names, settings, targets, history and operation IDs. A shared Q-owned card may
be projected to P only when the inventory's sharing proof holds; source owner Q
remains recorded. Never copy Q's project to satisfy its FK or update an existing
Q-owned shared card during reconciliation. Destination-root mapping is a new
restore-plan projection, not mutation of the original archive.

Backup algorithm:

1. Acquire/check the shared workspace admission lease defined below, then the
   cross-process asset catalog shared snapshot lease, then start the DB read
   snapshot; use this order for every participating writer. Settle or
   reject active restore/adoption journals that affect the captured project.
2. Compute full content/history/reference closure and capture committed exact
   asset-version descriptors. No mutation or legacy adoption occurs implicitly
   inside the read-only backup. Missing adoption yields
   `asset_snapshot_unavailable` with a separate actionable adoption path.
3. Open captured immutable generation paths while protected; copy to owned
   staging with bounded reads, hashing and fsync. Compare against **precommitted**
   length/hash. A new hash of whatever bytes were read is not a substitute.
4. Verify format source coverage and, where the bound target profile requires
   it, target coverage over the captured DB rows. Serialize rows once to bounded
   staged members, then calculate inventories and allowed projections.
5. Release the snapshot after all referenced bytes and rows are independently
   owned by staging. Build ZIP solely from staging. Reopen through the complete
   successor validator, check every relationship, hash, count and limit.
6. Fsync and publish no-replace, then fsync the destination parent. On failure
   clean only owned temporaries; an existing destination remains byte-identical.

Catalog writers hold admission through their work, stage create-new generations,
fsync/reopen/verify, acquire the exclusive catalog lease, and journal the atomic
DB-owner/version switch. Keep
old generations until all retention/reader leases end. No compliant writer
rewrites committed bytes in place. External adoption must obtain an enforceable
stable-read provider lease and same-handle identity/version checks; unavailable
or bypass-modified sources fail. Define provider support concretely in the asset
implementation packet; advisory locking alone is not proof against bypass writes.

## Presence, legacy formats and document validation

Successor `segments.target_present`, `segment_revisions.target_present`, and
`edit_drafts.latest_target_present` are required JSON integers 0 or 1. Their
respective text fields must be JSON strings; false requires empty text, true
permits empty or nonempty. Bind both values in each inserted row. Neither
status, source syntax, model defaults nor metadata may infer successor intent.
Presence-only revisions and draft generations are retained exactly.

Format 2 uses its exact historical manifest/table decoder. It contains no
preserved-document/version catalog, operation/draft/revision history or new
provenance, and its manifest records no source schema. Two format-2
populations exist: archives written at schema 9 or earlier carry no
`target_present` column, and archives written by the integrated schema-10
producer carry it on every `segments` row because that producer dumps every
live column. Format 2 `segments` rows therefore either all carry
`target_present` or none do; a mixed table rejects. Without the column, lift
current text: empty ⇒ `("",0)`, nonempty ⇒ `(text,1)`. With the column,
validate the exact successor pair codec (integer 0/1; `0` requires empty text)
and insert it unchanged; present-empty `("",1)` rows written at schema 10 are
real user state and are never lifted to absent. Format 2 never carries
`segment_revisions` or `edit_drafts`, so no other presence column is admitted.
A successor row omitting presence rejects. Keep old archive bytes immutable; invent no history,
asset generation or preserved binding. Restore reports the historical format's
limited contents explicitly. A format-2 restored project must separately adopt
assets and establish complete attributable current history before successor
backup; legacy format admission is not proof of complete backup history.

Legacy plain DOCX remains exact plain target text with explicit legacy file
binding; no string sniffing or inferred graph conversion. For preserved DOCX v1,
check asset/catalog/identity equality, then use
`verify_docx_source_coverage_v1` over the complete file, followed by the
`verify_docx_target_coverage_v1` contract frozen in L06-04B for every current
bound target. Unknown/invalid present graphs reject before restore activation;
they never fall back to source or get treated as absent. Absence and present-empty
remain distinct. Source manifest order is **not** target grammar. Historical
source epochs use their retained original source manifests; historical V1/V2
operation JSON keeps its own immutable decoder and is not rewritten through the
current DOCX graph. Do not demand an old receipt fit a later document epoch.

An existing target string is never decoded using a different format/profile
merely because it resembles markup. Verification is selected by persisted,
verified file/source binding. Other preserved profiles need their own registered
complete verifier before admission; unsupported cases stay visible and retained
by workspace backup. This does not authorize narrower native format claims.

## Restore and destination provenance

Read manifest version with bounded duplicate-safe parsing, dispatch exactly,
validate the entire entry set, decode/hash all tables and assets, compute scope
and reference closure, apply only allowed legacy/path projections, and check all
live collisions before durable publication. Stage into a fresh owned directory
using create-new files and verified parent containment. Validate every document
binding and current target against the staged immutable source.

Initialize/migrate the destination independently using its supported schema.
Under schema 10, `operation_dispatch_meta` must still be the valid installation
singleton with **installed_schema 9**. Source `dispatch_lineage` is checked
evidence, not an insert/update instruction. A missing/malformed destination
marker is corruption requiring the normal authorized repair path; restore must
not fabricate it or invoke migration 9 classification on imported operations.

Within one IMMEDIATE transaction, recheck identities and insert in declared
dependency order with FK/semantic constraints enabled. Project/file/segment/
operation/draft collisions reject; shared resources reconcile only on complete
exact row plus asset identity and alternate-key agreement under the allowed
projection. Alternate keys checked include the inventory's list (character
keys, phase keys, alias normalized keys, phase-boundary uniqueness, rework's
open-request uniqueness) plus `segment_revisions (segment_id, version)`
(`idx_sr_segment_version_unique`, installed by migration 8). No renumbering or
history merge. Extend composite-key row tracking
and fingerprint-safe rollback for every included table; reconciled shared rows
are never rollback-owned rows.

### Cross-process admission and cascade-aware recovery

The preceding transaction is permitted only under a workspace-wide native
admission barrier. Proposed first implementation deliberately uses one coarse
cross-process gate for the installation, including shared resources; it does
not infer that unrelated-project operations are safe during restore. This is
an implementation boundary to freeze, not a new public command or schema.
Every supported process, background worker and service entry point must use it.
An in-process mutex, UI disabled state, or a startup-only journal check is
insufficient. The packet must implement a crash-released OS lock keyed to the
canonical installation identity, plus a durable local admission record containing
`workspace_id`, opaque UUID `ready_epoch`, and a pending restore ID or NULL.
The record and journal have one transactional durability boundary; their physical
storage and migration remain root-owned and unallocated here.
Initial admission-record creation is an explicit installation migration under
the exclusive gate after checking all pre-existing recovery journals; a normal
entry point never invents a ready record to bypass missing evidence. The record
is installation-owned: exclude it from project archive content, preserve it in
workspace snapshots, and map it through destination-owned recovery rather than
executing an archived installation's pending/ready state.

Ordinary operations take a shared admission lease **before** reading any project,
resource, operation ledger, draft or asset, check the durable pending state while
holding it, and keep the lease through their complete DB/asset use. This includes
project listing/opening, hydration, search/preview/export/backup, draft save,
mutation, resume/replay, acknowledgement and shared-card/TM writes. No DB pool or
cached session grants an exemption. A streaming read retains its lease through
the stream, or copies all required immutable bytes into independently owned
memory/staging before releasing it. New user work carries the ready epoch under
which its owner/selection was admitted; a changed epoch requires rehydration and
normal ownership/binding checks before retry, never silent acknowledgement.

Restore takes the exclusive admission lease, drains earlier shared leases, then
the exclusive asset-catalog lease, then the DB transaction. The universal order
is admission gate, asset catalog lease, DB snapshot/transaction, and the backup
algorithm above already follows it. No queued acknowledgement or active
hydration may cross that boundary. In the insertion transaction persist the
destination-owned journal and pending admission state along with all imported
rows. Keep both exclusive leases after DB commit, across staging promotion,
file/parent fsync and complete reopened row/asset verification. Only after that
verification may a final durable transaction mark the journal complete, clear
pending admission and replace `ready_epoch` with a fresh UUID. Release leases
after the final durability barrier. Pending state is never cleared merely because
the owner process exits or a rename succeeds.

If a process crashes, the OS lock releases but the durable pending state remains.
Every new or already-running process must check that state inside its admission
lease, refuse ordinary reads/writes/acks, release the shared lease and route to
exclusive recovery. It may not read imported rows first and then discover the
journal. Exactly one recovery owner takes the same exclusive gate/catalog locks,
validates the journal and staged/promoted bytes, and completes publication or
safe rollback before publishing a new ready epoch. Missing/malformed/conflicting
admission/journal evidence fails closed. Only minimal recovery status and explicit
retry/repair controls are available while blocked; these cannot expose imported
content or bypass the exclusive recovery path. Do not indefinitely hold a shared
lease while waiting for recovery, which would deadlock its exclusive acquisition.
Opening a second window/process, pooled connection or restored provider worker
does not make partially published data observable or actionable. Recovery status
and the actual blocked reason remain accessible; a crashed owner is not a
permanent unrecoverable lock.

Rollback is **graph ownership**, not just a fingerprint on the row being
deleted. The journal records exact composite identities and complete inserted
row fingerprints, reconciled/non-owned rows, and the actual FK/trigger cascade
graph for every registered table. Under the exclusive gate and one IMMEDIATE
transaction, enumerate the transitive effects of each planned DELETE, including
ON DELETE CASCADE, SET NULL/DEFAULT and trigger writes. Every affected row must
be journal-owned, still match its inserted fingerprint, and have no new inbound
dependent row outside the journal. Recheck the full graph in that transaction
before any deletion. Reconciled shared rows are never delete/update-owned.
Delete owned children explicitly in dependency order and recheck parents before
deletion; do not rely on a parent cascade to dispose of unchecked children.
Unknown triggers/dependencies or a changed/new dependent cause
`restore_rollback_conflict`: roll back the cleanup transaction, retain all rows,
assets and the journal, keep admission blocked, and expose the explicit repair
path. Partial deletion followed by discovering a conflict is forbidden.

Scope: this retain-all rule governs journals written under the admission
record. A `restore_journal` row with no admission record (format-2 restores,
including those interrupted before this gate existed) is recovered under
L14-03's survivor-preserving semantics: parents with surviving dependents and
their journal entries are retained and reported, all other restore-owned rows
and files are removed in one transaction, and successor recovery never re-runs
cleanup over the retained survivors.

> **Root decision:** L14-03's survivor-preserving semantics govern any
> `restore_journal` row with no admission record, including format-2 restores
> interrupted before this gate existed. The successor retain-all rule governs
> only journals written under the admission record. The two never apply to the
> same journal. Recorded by root 2026-09-09 as a cross-packet decision binding
> on L14-03 and B3.

The asset cleanup graph follows the same rule: remove only owned staged/promoted
generations with unchanged fingerprints and no surviving references/read leases;
never remove a current or historical asset needed by a preserved conflicting row.
Restoring an unchanged project_file fingerprint does not authorize deleting a
changed segment beneath it. This conflict rule is required even though compliant
writers cannot run through the gate: it covers external damage, bypass writes
and fault-injection evidence against successor journals. Pre-gate journals are
L14-03's, per the scope above. No unsupported bypass write is
silently discarded as an assumed impossible event.

Executable barrier fixture: restore a project with file F, child segment S,
pending dispatch D and an original asset absent from its final path. Pause after
the insertion/journal/admission commit, before promotion. From a second process
and an already-open first-process pool, attempt project list/open, S read/search,
asset export, target write, draft save, D replay and D acknowledgement. Every
attempt must wait or return the explicit recovery-blocked result; no restored
row/text is returned, no request is sent and no DB field or ack timestamp changes.
Resume promotion and verify files plus row hashes; only after the final ready
epoch commit may new hydrated work succeed. Repeat with a crash at the pause and
between rename/fsync/final commit: a second process must recover under exclusive
admission before exposing any rows. Crash after the final commit is already
published and must not replay operations during journal housekeeping.

For rollback, inject a promotion failure while paused. First run with unchanged
insertions: recovery removes exactly its complete inserted graph and owned files,
preserving shared sentinels, then reopens admission. In separate deliberately
bypassed fixtures mutate S only (leave F byte-identical), insert a new child of F,
or add a non-owned dependent through an allowed FK. Recovery must return
`restore_rollback_conflict`, preserve F and every dependent's exact bytes, perform
no partial cleanup, retain assets/journal, and keep ordinary admission closed.
Repeat with a SET NULL dependency and the registered `tu_fts_delete` trigger
effect (a journaled `translation_units` row whose deletion must fire the
external-content FTS delete and pass `integrity-check`, and whose shadow-table
writes must not be reported as a conflict). These cases
must inspect DB rows, dispatch timestamps and filesystem bytes independently;
checking a journal boolean or successful rename alone is insufficient.

Insert terminal operations and complete history, exact legacy markers and exact
pending/completed/acknowledged dispatches together. Before activation, run the
ledger checks that migration 9 and current-version admission apply
(`validate_dispatch_ledger_data`-equivalent: dispatch/terminal identity and
hash equality, timestamp/state agreement, legacy/dispatch exclusivity, no
unmarked known batch operation) plus the migration-10 presence checks over the
restored rows, on the destination at its actual installed schema; a
destination at any other supported schema runs that schema's own checks. This
is what "validated at schema 9 and schema 10" means; a single database is never
validated at two schemas. Never turn missing dispatches into newly classified
legacy operations. Pending rows remain pending; completed/ack times remain exact;
no restored draft is acknowledged because its text happens to match.

The insertion transaction records the destination-owned restore journal. After the
database durability barrier, promote staging with no-replace semantics, fsync,
and retire markers only when completion is durable. Startup recovery ends in
either complete validated rows/assets, no inserted rows/owned destination, or a
durable marker/journal for safe automatic completion or an explicit rollback
conflict requiring repair under the closed admission barrier. Conflicted bytes
are retained; the contract does not promise automatic deletion of later edits.
Fingerprint checks protect later edits; no archive-controlled path authorizes
deleting an unrelated live file. Restoring history is not execution permission:
normal exact-ID, actor/project and actual native-owner checks still govern later
resume/undo, and backup restore itself sends no provider request.

## Required lossless workspace fallback

A workspace snapshot is a separate required contract/implementation with its
own root-assigned version later. Candidate descriptors are `workspace_id`,
`snapshot_id`, source schema, exact SQLite snapshot member/length/hash, complete
owned asset/version inventory, journal descriptors, path-mapping records and
explicit unresolved-provider diagnostics. Project-only authority cannot request
it. It preserves every DB table (including unknown tables and unscoped history),
settings/encrypted credentials, FTS state, provenance and all required owned
assets. Never attach those bytes to a P project archive.

Use the SQLite online backup API or a proven equivalent consistent snapshot
under the same stable-asset boundary; copying only the main DB while WAL writes
continue is invalid. Capture owned journal/staging files needed for recovery.
If a required legacy/external asset cannot be captured stably, report failure
and retain the verified DB snapshot as explicitly incomplete diagnostic evidence;
do not call it the lossless workspace backup. No silent global exclusions.

Restore into a fresh isolated workspace. Validate exact DB bytes and assets
before activation; archived absolute paths, tokens and journals cannot execute
against another installation. Keep an immutable source copy and produce a
destination-owned mapping/recovery plan. Unresolved journals stay quarantined
with their bytes preserved until an explicit owned-path recovery step is valid.
Do not enable credentials/providers or replay operations merely by opening a
backup. Full bytes and usable recovery each require evidence. The ambiguous-V1
repair workflow above depends on this real fallback, not an unimplemented offer.
When ordinary admission is blocked, an explicit recovery-owned workspace
snapshot may run under the exclusive admission/catalog leases and capture the
pending journal, DB and all owned staged/promoted bytes coherently. This is the
repair evidence path, not an ordinary backup call bypassing the barrier; it
does not clear pending state or execute restored operations.

## Failure and roundtrip oracles for the implementation packet

All negative cases require no archive/project publication, unchanged destination
sentinels and unchanged unrelated rows/assets. Where failure is injected after
DB commit, the durable restore journal must prove the specified all-or-nothing
restart outcome rather than pretending no transaction ever committed.

| Case | Required independent observation |
|---|---|
| Absent `("",0)`, present-empty `("",1)`, present-text `("x",1)` in current rows/revisions/drafts | Backup/restore/reopen returns exact pairs and generations/revisions; V1 bytes remain unchanged. |
| Missing presence in a successor row; JSON true/"1"/1.0/null; absent/nonempty pair; mixed presence within a format-2 `segments` table | Strict successor rejects, zero published result. Format 2 accepts the column only as an exact pair on every row; a schema-10-produced format-2 archive with a present-empty segment restores it as `("",1)`. |
| Original V1 request/hash/outcome/changes/paused dispatch before and after restore | SHA-256 of each original byte field matches; V1 clear/replay remains V1 and cross-version ID reuse rejects. |
| Acknowledged terminal deleted, dispatch identity altered, or legacy/dispatch overlap under schema 10 | Restore/startup fails ledger integrity; singleton remains installed_schema 9, no compatibility blessing. |
| P/Q histories, orphan single edit, not-found request, rejected P undo naming Q | P never receives Q history; unscoped fails complete project export; workspace snapshot retains all original bytes. |
| Scope-repair attestation or verified prior backup | Exact additive audit trail, unchanged operation bytes; source of certainty reported honestly. Contradiction cannot be overwritten silently. |
| Current source and preserved original have identical bytes | Two logical assets/members/catalog entries remain. Missing either is rejected. |
| Different generation with same bytes; same generation with changed bytes; epoch kind changed | Correct distinct identities retained; illegal generation reuse/hash or profile epoch mismatch rejected. Numeric epoch is never compared to UUID by coercion. |
| Required historical generation after current source replacement/deletion | Historical bytes/source manifest retained via positive catalog/history ownership; no directory sweep or phantom current owner. Missing proof/asset is explicit failure. |
| Draft latest generation 8, pending generation 7, or NULL pending ID | Resolve exact independent contexts; archive every bound generation. Missing/substituted context or presence-only mismatch rejects; conversion/deletion retains old evidence. |
| Ordinary source/avatar replacement, removal and owner deletion | Exact owner-event chain and per-phase retention references retain all old bytes. Missing tombstone/reference, forged sharing or reused generation rejects. |
| Pause after restore DB commit; second process reads/writes/replays/acks | Durable admission prevents all ordinary access through asset promotion and recovery; dispatch timestamps and provider-send count stay unchanged. |
| Rollback of a successor journal with unchanged file parent but changed/new segment child; a journaled `translation_units` row under the registered `tu_fts_delete` effect | Full cascade graph detects the segment conflict before any deletion; rows/assets/journal survive and admission remains blocked for explicit repair. The FTS trigger write is a registered derived effect, not a conflict, and `integrity-check` passes after rollback. A pre-gate (format-2) journal follows L14-03 instead. |
| Writer pauses before catalog switch; backup pauses halfway through copy; bypass rewrite | Entire committed old/new generation or explicit failure, never a self-hashed mixed version. Independent expected precommitted hashes decide. |
| Bound DOCX reordered valid target vs malformed present graph; legacy plain text resembling grammar | Registered target verifier accepts the valid graph, rejects malformed bound content, and preserves legacy plain text exactly. Full source coverage precedes both. |
| Missing prompt/card/voice dependency; foreign semantic reference; master-resource denial | No removal from settings/arrays, no unrelated project inclusion, explicit dependency failure. Workspace fallback preserves the complete authorized graph. |
| Alternate-key collision, shared card ownership/path projection, composite rollback | No changed live shared row; exact insert fingerprints determine cleanup; source owner/path evidence is retained. |
| Duplicate ZIP/JSON names, unsafe paths/ADS, normalized aliases, overflow and every cap+1 | Reject before allocation/publication; boundary cases pass without truncation. |
| Extraction/hash/validation/insert/commit/fsync/promotion/cleanup crash | Independently inspect SQLite plus owned filesystem after restart; complete state, absent state or recoverable journal only. |
| Workspace WAL activity, unknown tables, credentials and pending restore paths | Consistent full DB/assets; no other-installation overwrites or path execution; raw unscoped bytes survive. |

No tests/builds were run for this proposal. These are required future oracle
cases, not observed product outcomes or newly accepted public API signatures.

## Fixed existing-row column appendix

These are proposed exact successor columns for the 29 current project-content
tables, taken from the integrated schema 10 (`schema.rs` at `6e95e7d`),
which includes the three presence columns `segments.target_present`,
`segment_revisions.target_present` and `edit_drafts.latest_target_present`.
They are field sets, not physical SQLite column order. Root must freeze the
six new relation codecs above/below alongside them. Runtime `SELECT *`/PRAGMA must
not silently change this version's archive contract when later DB fields arrive.

| Table | Exact fields |
|---|---|
| `translation_memories` | `id`, `name`, `description`, `tm_type`, `source_lang`, `target_lang`, `created_at`, `modified_at`, `entry_count`, `client_id` |
| `translation_units` | `id`, `tm_id`, `source_lang`, `target_lang`, `source`, `target`, `source_normalized`, `source_hash`, `context_prev`, `context_next`, `context_prev_hash`, `created_at`, `modified_at`, `last_used_at`, `usage_count`, `created_by`, `origin`, `quality`, `metadata`, `voice_character_key`, `voice_phase_key` |
| `glossaries` | `id`, `name`, `description`, `source_lang`, `target_lang`, `created_at`, `modified_at`, `entry_count`, `subject`, `client_id` |
| `glossary_entries` | `id`, `glossary_id`, `source_term`, `target_term`, `pos`, `status`, `source_definition`, `target_definition`, `source_example`, `target_example`, `forbidden_terms`, `source_synonyms`, `target_synonyms`, `subject`, `notes`, `case_sensitive`, `exact_match`, `created_at`, `modified_at` |
| `projects` | `id`, `name`, `source_lang`, `target_lang`, `created_at`, `modified_at`, `path`, `settings`, `stats`, `client_id` |
| `project_files` | `id`, `project_id`, `filename`, `format`, `relative_path`, `imported_at`, `modified_at`, `stats`, `metadata` |
| `segments` | `id`, `file_id`, `project_id`, `idx`, `source`, `target`, `status`, `locked`, `staged`, `match_info`, `notes`, `metadata`, `created_at`, `modified_at`, `modified_by`, `speaker_raw`, `speaker_id`, `speaker_source`, `phase_id`, `phase_source`, `edit_revision`, `target_present` |
| `clients` | `id`, `name`, `email`, `notes`, `created_at`, `rate_per_word`, `currency` |
| `voice_profiles` | `id`, `name`, `description`, `tone_keywords`, `formality`, `audience`, `style_guidelines`, `examples`, `preferred_terms`, `avoided_terms`, `grammatical_person`, `voice_preference`, `created_at`, `modified_at` |
| `character_cards` | `id`, `project_id`, `name`, `data`, `avatar_path`, `revision`, `created_at`, `modified_at` |
| `project_character_cards` | `project_id`, `character_card_id` |
| `character_card_revisions` | `card_id`, `revision`, `data`, `note`, `created_at` |
| `speaker_card_links` | `project_id`, `speaker`, `card_id` |
| `rework_requests` | `id`, `project_id`, `segment_id`, `card_id`, `card_revision`, `status`, `assignee`, `note`, `created_at`, `resolved_at` |
| `style_references` | `id`, `name`, `description`, `project_ids`, `tm_ids`, `max_examples`, `created_at` |
| `project_tm_links` | `project_id`, `tm_id`, `priority`, `read_only` |
| `project_glossary_links` | `project_id`, `glossary_id`, `priority` |
| `characters` | `id`, `key`, `name`, `series`, `description`, `is_placeholder`, `default_phase_id`, `notes`, `created_at`, `updated_at` |
| `character_phases` | `id`, `character_id`, `key`, `phase_index`, `name`, `description`, `card_format`, `card_json`, `voice_spec`, `example_segment_ids`, `legacy_file_id`, `created_at`, `updated_at` |
| `character_aliases` | `id`, `character_id`, `project_id`, `alias`, `alias_normalized`, `created_at` |
| `project_characters` | `project_id`, `character_id`, `default_phase_id` |
| `character_phase_boundaries` | `id`, `project_id`, `file_id`, `character_id`, `phase_id`, `from_idx`, `from_segment_id`, `note`, `decided_by`, `created_at` |
| `translation_prompts` | `id`, `name`, `version`, `model_target`, `system_prompt`, `user_template`, `character_card_ids`, `parent_id`, `is_deleted`, `created_at`, `updated_at` |
| `segment_revisions` | `id`, `segment_id`, `version`, `target_text`, `source_type`, `character_card_id`, `prompt_id`, `notes`, `created_at`, `created_by`, `operation_id`, `edit_revision`, `target_present` |
| `operations` | `id`, `kind`, `actor_id`, `request_schema`, `request_sha256`, `request_json`, `outcome_json`, `created_at`, `committed_at` |
| `operation_changes` | `operation_id`, `ordinal`, `entity_kind`, `entity_id`, `before_revision`, `after_revision`, `before_json`, `after_json` |
| `edit_drafts` | `client_id`, `project_id`, `segment_id`, `base_revision`, `generation`, `latest_target`, `pending_operation_id`, `pending_generation`, `pending_request_json`, `state`, `error_code`, `updated_at`, `latest_target_present` |
| `operation_dispatches` | `operation_id`, `project_id`, `kind`, `actor_id`, `request_schema`, `request_sha256`, `request_json`, `state`, `created_at`, `completed_at`, `acknowledged_at` |
| `operation_dispatch_legacy` | `operation_id` |

## Root freeze and executable packet boundaries

> **Frozen by root 2026-09-09** after independent review
> (`docs/acceptance/competitive/2026-09-09-archive-contract-freeze-review.md`)
> found four blockers and six amendments, all applied above with three root
> decisions recorded inline (B2 precedence, B3 revision visibility, M1
> operation bytes). Frozen subject to one assignment the contract cannot make
> for itself: **no share-grant producer exists in the product** — only
> migration 3 creates `project_character_cards` links and `unlink_character_card`
> removes them — so the `share false/true` event has no writer. The B3
> implementation packet must assign that producer; the contract is internally
> consistent without it but the product is not complete without it. Archive
> number and physical storage are allocated in the B3 packet, not here.


Approve or amend the generation-aware manifest/catalog refinement, the tagged
epoch/profile rule, retained source-manifest relationship, exact successor row
sets, allowed reversible projections and additive scope decisions. Assign the
exact draft-context/ordinary-asset event and reference codecs, and the shared
admission/exclusive-publication plus cascade-ownership protocol to their storage
and recovery owners in the same freeze. These are acceptance prerequisites, not
optional later hardening. Assign the
archive number and physical asset/provenance storage only in root's packet;
schema 10 remains L02-05B's reserved presence migration.

Dispatch asset/catalog/journal implementation and source-binding verification
against these frozen interfaces while L02 storage progresses. Give one owner
the successor project archive/restore path and complete history closure, with a
separate explicit workspace-snapshot/repair packet. DOCX target verification can
consume the accepted pure target engine when it lands; generic storage/assets
do not wait for native DOCX delivery. Release requires the combined archive,
presence, adapters and recovery gate. No partial storage success, unsupported
format, incomplete workspace fallback or missing historical scope is a permanent
exception to the full product/competitive objective.
