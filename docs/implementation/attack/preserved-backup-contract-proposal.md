# Preserved project backup contract proposal

Status: proposal for root freeze. This document does not allocate an archive
format number, a database schema version, or a migration. It does not authorize
production changes.

Source baseline: `4d4c383` (`integration/attack-plan`). The relevant sources are
`crates/housecat-core/src/db/project_backup.rs`,
`docs/implementation/attack/target-presence-cutover-proposal.md`, and the L06/L07
preserved-document proposals and DOCX engine.

## Required outcome

One root-assigned successor to project backup format 2 carries both changes:

1. every archived `segments` row contains the typed target-presence state that
   belongs to its sole target text; and
2. every persisted preserved DOCX document carries its immutable original
   package in addition to the ordinary `ProjectFile` input asset.

The manifest format selects the complete archive contract. It is not a feature
flag collection, and individual rows cannot opt into legacy interpretation by
omitting a new field. Format 2 remains readable through a dedicated legacy
decoder. New backups use only the successor format after root assigns it.

The successor format is a complete atomic snapshot of every row and asset in
its declared table set. It does **not** yet make the broader product claim that
all edit history is backed up: operation, operation-change, dispatch, segment
revision, and draft archive coverage remains an explicit unresolved full-goal
obligation described below.

## Existing format-2 constraints

The current format-2 implementation has these material properties:

- `ArchiveManifest` contains only `format`, `project_id`, and an asset list.
- An asset contains `table`, `row_id`, `member`, and `restored_path`; it has no
  kind, byte length, or content digest.
- The fixed table list includes `project_files` and `segments` but no preserved
  document table.
- Only `project_files` and `character_cards` may own assets. Asset identity is
  unique by `(table, row_id)`, so one project-file row cannot own both its input
  file and a preserved original.
- Restore accepts only manifest format 2 and requires an exact member count of
  one manifest, every fixed table member, and every declared asset.
- Restore rejects exact duplicate ZIP member names, bounds member count, row
  count, table and asset size, total expansion, and compression ratio, and uses
  bounded reads.
- Project-file assets must resolve beneath the project root. Portable restore
  extracts through an owned staging directory and uses a durable restore
  journal, no-replace publication, cleanup, and startup recovery.
- SQLite BLOBs are serialized as hex inside table JSON. Storing a DOCX package
  in a table would duplicate its bytes, can more than double its table footprint,
  and is incompatible with the 64 MiB per-table limit for a permitted 64 MiB
  DOCX input.

The current resource ceilings remain the starting ceilings for the successor:
4,096 archive members, 1,000,000 rows per table, 2,000,000 rows in aggregate,
4 MiB for the manifest, 64 MiB per table, 256 MiB per asset, 512 MiB total
expanded bytes, and an expanded-to-compressed ratio no greater than 200. The
DOCX engine applies its stricter package-specific limits after extraction.

## Version dispatch

Restore first reads `manifest.json` with the existing bounded reader and parses
only enough of a JSON object to obtain an integer `format`. It then dispatches
to one exact, version-specific decoder:

- format 2 uses `ArchiveManifestV2` and `ManifestAssetV2` matching the current
  four-field asset shape; and
- the root-assigned successor uses `ArchiveManifestNext`, `ManifestTableNext`,
  and `ManifestAssetNext` below.

Both decoders reject duplicate JSON fields, unknown fields, missing fields,
wrong types, non-integer versions, and trailing data. An unknown archive format
is unsupported. Restore never selects a version from a table column, asset
member, or the apparent presence of a field.

The two decoded versions enter a common validated restore plan only after the
format-2 presence conversion described below. The plan records whether hashes
were declared by the manifest and verified or merely observed during legacy
extraction; that internal distinction must not be serialized back into or used
to rewrite a format-2 archive.

## Successor manifest shape

Names below are contract names; the numeric value of `format` remains for root
to assign.

```text
ArchiveManifestNext {
    format: <root-assigned integer>,
    project_id: UUID string,
    tables: [ManifestTableNext],
    assets: [ManifestAssetNext],
}

ManifestTableNext {
    name: known table name,
    member: canonical member name,
    bytes: non-negative integer,
    rows: non-negative integer,
    sha256: 64 lowercase hexadecimal characters,
}

ManifestAssetNext {
    table: known owning table,
    row_id: nonempty canonical row identity,
    kind: ProjectFileSource | CharacterCardAvatar |
          PreservedDocumentOriginal,
    member: canonical member name,
    restored_path: canonical project-relative path,
    bytes: non-negative integer,
    sha256: 64 lowercase hexadecimal characters,
}
```

The serialized representation uses explicit stable string values for `kind`.
Unknown kinds fail closed. `bytes` is the exact uncompressed byte count and
`sha256` is the digest of the exact uncompressed member bytes. The manifest is
not self-hashed.

The table inventory is present so the decoder does not trust ZIP lookup or a
manifest claim alone. The version owns a fixed ordered set of tables. Every
required table occurs exactly once, no other table occurs, and each table has
its canonical member name `<table>.json`. The successor set is the format-2
set plus the root-frozen preserved-document identity table. An empty required
table is still represented by one table member and one inventory entry.
Each successor table row must also have exactly the root-frozen column set for
that table; required or unknown columns cannot be hidden by the runtime
database's defaults or ignored by a permissive row decoder.

The ZIP entry set is exactly:

```text
manifest.json
one member for every required table
one member for every declared asset
```

Directory entries and undeclared members are rejected. ZIP order has no
meaning.

## Typed target presence

The successor's `segments.json` requires `target_present` on every row. It must
be a JSON integer `0` or `1`, not a JSON boolean, string, real, null, or encoded
BLOB. The row must satisfy:

```text
target_present == 0  => target is the empty JSON string
target_present == 1  => target is any JSON string, including empty
```

`target` remains the only target-text authority. Status, revision, format,
parser metadata, operation kind, and DOCX bindings do not infer presence.
Missing presence, extra legacy aliases, invalid integer values, or an
absent/nonempty pair reject the whole successor archive before any database or
destination publication.

The restored insert binds `target` and `target_present` from the validated row
in one statement. It never relies on a database default. Cross-field database
checks or triggers remain a second independent guard.

## Exact format-2 conversion

Format 2 is accepted only under its exact historical shape. In particular:

- every segment row must contain the historical `target` field as a JSON
  string;
- every segment row must lack `target_present` and any equivalent new field;
- the decoder injects `target_present = 0` when `target == ""` and
  `target_present = 1` otherwise;
- the conversion occurs in memory before current required-column validation,
  ownership checks, collision checks, and insert construction; and
- parser metadata, status, revision values, and source-file syntax are copied
  unchanged and are never consulted by the conversion.

A format-2 row containing `target_present` is rejected rather than treated as
a partially upgraded archive. A successor row missing it is also rejected.
This makes a stripped field a corruption error instead of silently downgrading
a present-empty target to absent.

Format-2 assets retain their legacy identity and path rules. Their length and
digest are measured while bounded extraction stages the bytes, but because the
old manifest did not carry these values they are observed integrity data, not
manifest-declared evidence. Restore does not add the values to the old archive.

Format 2 has no preserved-document table or preserved-original asset. Restore
therefore creates neither. A DOCX input contained in a format-2 archive remains
a legacy project file; restore must not manufacture an import-time package
identity, unit manifest, or editable preserved binding from its visible input
asset.

The conversion creates no segment revisions, drafts, operations, operation
changes, or dispatches. It only lifts the archived current segment row into the
current target-state representation.

## Asset identity and completeness

Successor asset identity is the triple `(table, row_id, kind)`. The following
combinations are the only valid ones:

| Owning table | Kind | Required relationship |
| --- | --- | --- |
| `project_files` | `ProjectFileSource` | Exactly one for every archived project-file row; `restored_path` equals that row's normalized `relative_path`. |
| `character_cards` | `CharacterCardAvatar` | Exactly one when the archived row has an avatar and none when it does not. |
| preserved-document table | `PreservedDocumentOriginal` | Exactly one for every archived preserved-document row and none without such a row. |

The preserved-document row belongs to exactly one archived ProjectFile in the
same project. Its format, schema version, document epoch, relative artifact
path, package byte length, package SHA-256, and unit-manifest digest are all
required typed values. The owning ProjectFile remains in `project_files` and
still requires its `ProjectFileSource` asset. The preserved original is an
additional asset, never a replacement for the user's imported input. Even if
the two assets have identical bytes, both identities and both archive members
remain present.

For a preserved DOCX asset:

- `bytes` and `sha256` equal the preserved-document row;
- `restored_path` equals the row's generated artifact-relative path, such as
  `.housecat/preserved/docx/<file-id>/<document-epoch>.docx`;
- `member` is the canonical archive namespace
  `assets/preserved/docx/<file-id>/<document-epoch>.docx`; and
- the bounded DOCX parser accepts the staged bytes and the regenerated unit
  manifest agrees with the row and the strictly decoded per-segment DOCX
  bindings before publication.

No manifest asset may reference an absent row, a row outside the archived
project ownership graph, or a row of an incompatible format. Every row that
requires an asset must have exactly one matching identity. Asset members,
restored paths, and identity triples are independently unique.

## Paths and collision rules

`restored_path` is always relative to the selected restored project root. It is
UTF-8 with `/` separators and has no empty, `.`, or `..` component, absolute or
drive/UNC prefix, backslash, NUL, or platform device-name component. Components
with a trailing space or dot are rejected. The implementation also rejects
paths that collide under the destination platform's normalization and
case-folding rules, even when their manifest strings differ.

Portable restore replaces only the archived project's root `path` with the
user-selected destination. Project-file and preserved-document rows keep their
validated project-relative paths, and avatar paths are resolved to the
validated asset beneath that destination. No archive-controlled absolute path
is copied into a restored asset row.

The archive member is derived from the validated identity and restored path;
it is not an independent extraction instruction. An exact mismatch between the
derived and declared member is invalid. All ZIP names must use the same
canonical slash form.

Before archive creation, every source asset is a regular file. Its canonical
path must remain beneath the canonical project root. The exception currently
made for an external avatar is normalized into an owned project-relative
`avatars/...` path in the archive projection without deleting or moving the
live input. Preserved originals must already reside beneath the generated
`.housecat/preserved/...` subtree. Symlinks, junctions, reparse points, and
other aliases that escape or obscure ownership are rejected.

Restore creates parents only beneath its fresh, owned staging root, opens each
output with create-new semantics, and does not follow archive-created links.
After joining a path, it verifies the nearest existing canonical parent is
beneath that staging root. It performs the equivalent containment check again
after publication against the selected project root.

The validator rejects:

- duplicate raw ZIP names and names that collide after slash/path/platform
  normalization;
- a central-directory/local-header name mismatch, encryption, link-like entry,
  unsupported ZIP extension, or an entry whose declared and actual byte counts
  differ;
- duplicate table names, table members, asset triples, asset members, or
  restored paths;
- any table or row ID collision with unrelated live data under the current
  ownership/reconciliation policy; and
- an existing restore destination or a destination that aliases the archive,
  database, staging area, or an existing project root.

Member, row, aggregate, ratio, and actual streamed-byte limits are checked with
overflow-safe arithmetic before allocation and again while reading. Hash and
length comparison happens on the bytes written to the staging file, not on a
pre-read path that can later change.

## Backup snapshot and publication

Backup uses one database read transaction to select the complete version-owned
table set and asset identities. Before releasing that transaction it opens and
stages every required asset into an owned temporary snapshot with bounded copy,
computes SHA-256 and byte length from the staged stream, and verifies preserved
artifacts against their database identity. A missing, changed, unowned, or
unreadable required asset aborts the backup.

Tables are serialized once to bounded staged bytes. The exact serialized bytes,
row counts, and asset snapshot bytes produce the manifest inventory. The final
ZIP is then written from those staged bytes; it does not reopen live project
paths. The completed temporary archive is reopened through the same strict
successor validator and all member hashes, lengths, names, counts, and semantic
relationships are checked before publication.

Publication keeps the current no-clobber contract: fsync the archive and its
parent, publish without replacing an existing destination, fsync the
destination parent, and delete only temporary paths carrying the operation's
ownership token. Any failure leaves a preexisting destination byte-for-byte
untouched and exposes no partially written backup.

## Restore transaction, rollback, and recovery

Restore retains the current owned marker, staging directory, destination
reservation, restore journal, database transaction, durability barrier,
no-replace publication, and startup recovery design. The successor adds its
new table and asset rows to those same mechanisms; it does not create a second
DOCX-specific restore transaction.

Before durable mutation, restore performs all of the following:

1. strictly decode the selected manifest version;
2. validate the exact normalized ZIP entry set and all declared limits;
3. read, hash, length-check, and strictly decode every table;
4. apply only the format-2 target-presence lift when applicable;
5. validate types, required columns, ownership, foreign keys, table/row IDs,
   asset cardinality, paths, manifest relationships, and live collisions;
6. extract every asset with create-new semantics into the owned staging tree,
   checking actual bytes and SHA-256 while writing; and
7. parse and verify each preserved DOCX package and its unit bindings.

All database rows, including typed presence and preserved-document identity,
are inserted in one immediate transaction with foreign keys enabled. The
restore-journal record belongs to that same transaction. A row, constraint, or
collision failure rolls back every inserted row. No restored ProjectFile may
become visible without its required source asset and, where declared, its
verified preserved original in the owned staging tree.

After the database durability barrier, the owned staging tree is published to
the reserved destination with no-replace semantics. The journal state and
project path continue to identify whether startup recovery must finish
publication or roll back the exact inserted rows and owned filesystem tree.
Recovery never deletes an unowned destination and never guesses completion
from a partially present DOCX artifact.

Failure injection must cover extraction, hash validation, DOCX validation,
row insertion, commit, durability barrier, promotion/copy, destination fsync,
marker retirement, and cleanup. Every terminal failure or recovery result is
one of:

- no database rows and no owned published project;
- the complete validated database snapshot and complete validated project
  asset tree; or
- a durable journal/marker that deterministically reaches one of those states.

## Unresolved full-goal history obligation

The current project archive omits at least `segment_revisions`, `edit_drafts`,
`operations`, `operation_changes`, and `operation_dispatches`. The target-
presence migration adds state to revision and draft rows, and schema-1/schema-2
operation JSON has strict immutable version semantics. This proposal neither
adds those tables to the successor table set nor fabricates their rows during
restore.

Their omission means this successor preserves the current segment state and
all declared project assets atomically, but it does not preserve complete undo,
operation retry/recovery, revision, or durable draft history. That is an
unresolved full-goal obligation. A later root-frozen contract must decide the
project ownership boundary for those tables, exact V1/V2 JSON preservation,
operation ID collision and reconciliation rules, and restore behavior. Until
then:

- no restore path may synthesize revision, draft, operation, change, or
  dispatch history from the current segment rows;
- no documentation or receipt may claim that backup/restore preserved full
  editing history; and
- adding any of those tables requires another archive-format decision unless
  root includes their exact contract before assigning this successor version.

## Required tests

Format-2 compatibility tests:

- empty target becomes `("", false)` and nonempty target becomes
  `(text, true)` using text alone;
- a format-2 segment containing `target_present`, or a missing/non-string
  target, is rejected with zero publication;
- a format-2 DOCX restores only its original ProjectFile asset and never gains
  a fabricated preserved-document row;
- existing format-2 project-file and avatar path conversion remains exact; and
- byte-for-byte fixture archives remain unchanged by restore.

Successor presence tests:

- absent-empty, present-empty, and present-nonempty rows round-trip exactly;
- missing, wrong-type, non-boolean-integer, and inconsistent presence fail;
- a mixed archive cannot downgrade individual rows; and
- failure leaves destination sentinels and live database rows unchanged.

Successor DOCX and asset tests:

- backup includes both the ProjectFile source and preserved original with
  distinct `(table,row,kind)`, members, and restored paths;
- close/reopen after restore regenerates the identical DOCX unit-manifest
  digest and can perform the engine's byte-identical no-op and exact addressed
  target edit;
- renamed or deleted external import paths do not affect the owned assets;
- missing, swapped, truncated, extended, hash-mismatched, stale-epoch, or
  binding-mismatched preserved artifacts reject before publication;
- duplicate raw and normalized ZIP names, asset triples, members, paths, and
  table inventory entries reject; and
- source and preserved assets with identical contents are both retained.

Atomicity and limit tests:

- every backup and restore failure checkpoint has the all-or-nothing outcomes
  specified above, including restart recovery;
- exact member/table/asset/aggregate size and row boundaries pass, boundary
  plus one fails, arithmetic overflow fails, and declared/actual size mismatch
  fails;
- unsafe compression ratios, traversal, absolute paths, symlink/reparse escape,
  case-fold collisions, reserved names, and central/local name mismatch fail;
- an existing destination and every live table/row identity collision remain
  untouched; and
- independent ZIP and SHA-256 tooling confirms the exact manifest inventory
  and every member digest and byte count.

## Freeze decisions

Root needs to freeze these together before production work begins:

1. the successor manifest number and exact version-specific table list;
2. the preserved-document table and column names used by the asset relationship;
3. the three stable asset-kind wire strings and canonical member namespaces;
4. the portable relative-path and collision policy;
5. whether the unresolved history tables join this successor before its number
   is assigned or require a later archive format; and
6. ownership of the single `project_backup.rs` implementation packet so target
   presence and DOCX do not introduce competing decoders or restore paths.
