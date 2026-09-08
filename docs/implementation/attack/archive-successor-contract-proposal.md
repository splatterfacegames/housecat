# Complete project archive successor: proposed freeze contract

Status: **proposal for root freeze**, prepared from integration
`68d36afe2acead6d7d48b4337fe28d62ec1769bc`. No archive number, schema number,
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
and `operation_project_provenance`. These logical member names do not allocate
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
data; restore does not enable a provider or submit a draft. FTS virtual/shadow
tables are derived on project restore and retained in workspace snapshots.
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
root owns the physical schema and integrity design outside L02-05B.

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

1. Acquire the cross-process asset catalog shared snapshot lease, then start the
   DB read snapshot; use this order for every participating writer. Settle or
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

Catalog writers stage create-new generations, fsync/reopen/verify, acquire the
exclusive catalog lease, and journal the atomic DB-owner/version switch. Keep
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
presence column, preserved-document/version catalog, operation/draft/revision
history or new provenance. Lift only archived current segment text: empty to
absent, nonempty to present. Reject a format-2 row carrying presence and a
successor row omitting it. Keep old archive bytes immutable; invent no history,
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
projection. No renumbering or history merge. Extend composite-key row tracking
and fingerprint-safe rollback for every included table; reconciled shared rows
are never rollback-owned rows.

Insert terminal operations and complete history, exact legacy markers and exact
pending/completed/acknowledged dispatches together. Validate every supported
operation/dispatch pair, including acknowledged work, at both predecessor and
current supported DB schema. Never turn missing dispatches into newly classified
legacy operations. Pending rows remain pending; completed/ack times remain exact;
no restored draft is acknowledged because its text happens to match.

The same transaction records the destination-owned restore journal. After the
database durability barrier, promote staging with no-replace semantics, fsync,
and retire markers only when completion is durable. Startup recovery ends in
either complete validated rows/assets, no inserted rows/owned destination, or a
durable marker/journal that deterministically reaches one of those states.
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

## Failure and roundtrip oracles for the implementation packet

All negative cases require no archive/project publication, unchanged destination
sentinels and unchanged unrelated rows/assets. Where failure is injected after
DB commit, the durable restore journal must prove the specified all-or-nothing
restart outcome rather than pretending no transaction ever committed.

| Case | Required independent observation |
|---|---|
| Absent `("",0)`, present-empty `("",1)`, present-text `("x",1)` in current rows/revisions/drafts | Backup/restore/reopen returns exact pairs and generations/revisions; V1 bytes remain unchanged. |
| Missing presence; JSON true/"1"/1.0/null; absent/nonempty pair | Strict successor rejects, zero published result. Format 2 never accepts presence injection. |
| Original V1 request/hash/outcome/changes/paused dispatch before and after restore | SHA-256 of each original byte field matches; V1 clear/replay remains V1 and cross-version ID reuse rejects. |
| Acknowledged terminal deleted, dispatch identity altered, or legacy/dispatch overlap under schema 10 | Restore/startup fails ledger integrity; singleton remains installed_schema 9, no compatibility blessing. |
| P/Q histories, orphan single edit, not-found request, rejected P undo naming Q | P never receives Q history; unscoped fails complete project export; workspace snapshot retains all original bytes. |
| Scope-repair attestation or verified prior backup | Exact additive audit trail, unchanged operation bytes; source of certainty reported honestly. Contradiction cannot be overwritten silently. |
| Current source and preserved original have identical bytes | Two logical assets/members/catalog entries remain. Missing either is rejected. |
| Different generation with same bytes; same generation with changed bytes; epoch kind changed | Correct distinct identities retained; illegal generation reuse/hash or profile epoch mismatch rejected. Numeric epoch is never compared to UUID by coercion. |
| Required historical generation after current source replacement/deletion | Historical bytes/source manifest retained via positive catalog/history ownership; no directory sweep or phantom current owner. Missing proof/asset is explicit failure. |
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
tables, based on current schema 9 plus L02-05B's three presence additions.
They are field sets, not physical SQLite column order. Root must freeze the
three new relation codecs above alongside them. Runtime `SELECT *`/PRAGMA must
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

Approve or amend the generation-aware manifest/catalog refinement, the tagged
epoch/profile rule, retained source-manifest relationship, exact successor row
sets, allowed reversible projections and additive scope decisions. Assign the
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
