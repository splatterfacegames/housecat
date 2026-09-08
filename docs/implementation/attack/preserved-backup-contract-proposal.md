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
    generation: non-nil canonical UUID,
    member: canonical member name,
    restored_path: canonical project-relative path,
    bytes: non-negative integer,
    sha256: 64 lowercase hexadecimal characters,
}
```

The serialized representation uses explicit stable string values for `kind`.
Unknown kinds fail closed. `generation` identifies the immutable asset version.
`bytes` is the exact uncompressed byte count and `sha256` is the digest of the
exact uncompressed member bytes. The manifest is not self-hashed.

The table inventory is present so the decoder does not trust ZIP lookup or a
manifest claim alone. The version owns a fixed ordered set of tables. Every
required table occurs exactly once, no other table occurs, and each table has
its canonical member name `<table>.json`. The successor set is the format-2
set plus the root-frozen preserved-document identity table and stable-asset
catalog table. An empty required table is still represented by one table member
and one inventory entry.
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

Format 2 also has no stable-asset catalog table. Its extracted assets may be
measured into the in-memory restore plan, but restore does not invent durable
catalog rows or immutable generations. A restored legacy project remains
legacy until the separately journaled adoption protocol creates owned versions;
successor backup fails with `asset_snapshot_unavailable` until that completes.

The conversion creates no segment revisions, drafts, operations, operation
changes, or dispatches. It only lifts the archived current segment row into the
current target-state representation.

## Asset identity and completeness

Successor asset identity is the triple `(table, row_id, kind)`. The following
combinations are the only valid ones:

| Owning table | Kind | Required relationship |
| --- | --- | --- |
| `project_files` | `ProjectFileSource` | Exactly one for every archived project-file row; `restored_path` equals the archive projection of that row's `relative_path`. |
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
- `generation` equals the document epoch;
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

Every successor manifest asset also has exactly one row in the archived stable-
asset catalog table with the same identity triple, generation, storage path,
byte length, and digest; every archived catalog row has exactly one manifest
asset. The manifest is the ZIP inventory and the catalog row is the durable
application version. A disagreement is corruption, not a precedence choice.

## Stable asset versions

A database read transaction freezes database rows only. It does not freeze the
bytes of a ProjectFile input or avatar, and hashing the bytes produced by one
concurrent read would merely authenticate a possibly torn read to itself. The
successor format therefore depends on a shared stable-asset service; backup may
not read mutable application or external paths directly.

Every successor asset identity `(table, row_id, kind)` resolves to one committed
asset version with these typed values:

```text
AssetVersion {
    identity: (table, row_id, kind),
    generation: UUID,
    storage_relative_path: canonical project-owned relative path,
    bytes: u64,
    sha256: 32-byte digest,
}
```

The eventual schema location and migration number are deliberately unassigned,
but these values are required inputs to successor backup. A path, modification
time, or manifest hash computed during backup is not an asset version.

HouseCat writers use copy-on-write publication only:

1. write a create-new file at a new generation path, bounded by the asset
   profile while computing length and SHA-256;
2. fsync and reopen that file, verify the committed bytes, length, and digest;
3. take the asset catalog's exclusive mutation lease;
4. journal and atomically switch the owning row and `AssetVersion` to the new
   generation; and
5. retain the old immutable generation until every backup/read lease that can
   reference it has ended, then retire only the owned generation path.

No application export, avatar update, import replacement, or other writer may
truncate or rewrite a committed generation in place. A visible ProjectFile path
may be replaced atomically for user workflows, but its backup identity resolves
to the committed immutable generation. The initially imported ProjectFile
source remains a first-class `ProjectFileSource` version even after a preserved
DOCX original is added.

External inputs and avatars are adopted before they become successor assets.
Adoption opens the source under a platform or provider lease that excludes
writes for the complete read, records the same-handle file identity/version
before and after, copies into a create-new owned generation, and commits that
generation only after reopen verification. If the source provider cannot offer
an enforceable stable-read lease, if another writer already holds an
incompatible handle, or if identity/version changes, adoption returns
`asset_snapshot_unavailable`; it does not fall back to a one-pass self-hash.
The original external path may be retained as provenance, but archive identity
and bytes come only from the adopted owned version. Existing legacy assets must
complete this adoption step before a successor backup can be created.

Backup takes the asset catalog's shared snapshot lease, starts the database read
transaction, and captures every required `AssetVersion`. It opens the exact
generation paths while both are held. Each generation is copied into backup-
owned staging while hashing, and that hash and length must equal the values
committed before the backup began. Only those staged verified bytes feed the
manifest and ZIP. App writers either finish before this snapshot and expose the
new complete generation or wait until the snapshot releases; they cannot switch
the catalog midway. An external or bypass write to a committed generation is
tampering: the precommitted digest comparison aborts the backup. The archive
must never replace the expected version with the hash of bytes it happened to
read.

This protocol gives the backup a specific version of every asset rather than a
best-effort simultaneous wall-clock view. The database rows and captured asset
generation IDs form the snapshot boundary. Writers that affect both DB content
and an asset publish both through the same catalog/journal boundary.

Deterministic interleaving tests must include:

- pause backup after it has copied the first half of a source, attempt a
  same-length in-place rewrite, then resume: a compliant writer is blocked by
  the snapshot lease; a bypass writer changes the bytes from the precommitted
  digest and the backup fails without publication;
- pause an app writer after its new generation is durable but before the
  catalog switch: backup contains the complete old generation;
- pause backup after it captures the catalog and then complete an app writer:
  the writer waits, and a later backup contains the complete new generation;
  and
- attempt external adoption while a same-size external rewrite is active:
  stable-read lease acquisition or the same-handle version check fails, and no
  asset version or archive is published.

The oracle compares the archived bytes with the precommitted old or new digest.
It must never accept a third, self-consistent digest assembled by the
interleaving.

## DOCX unit-manifest and binding codec

The preserved engine at the source baseline exposes paragraphs and `w:t` spans,
but not the ordered text-and-opaque paragraph graph required by the product
projection. Successor backup support depends on the following version-1 engine
API and codec being implemented first. Backup must not approximate this data
from `DocxParagraph::span_ids` or the separate structure-notice list.

The preserved-document table decodes to this exact typed identity before any
binding is inspected:

```text
PreservedDocumentIdentityV1 {
    schema: "housecat.docx.preserved",
    version: 1,
    file_id: non-nil UUID,
    document_epoch: non-nil UUID,
    artifact_generation: the same UUID as document_epoch,
    artifact_relative_path: canonical generated path,
    package_bytes: u64,
    package_sha256: 32-byte digest,
    unit_manifest_sha256: 32-byte digest,
}
```

The database representation may use typed columns, but it must decode to these
values without defaults, aliases, or ignored fields. `file_id` is both the row
identity and foreign key to the owning DOCX ProjectFile. The matching
`PreservedDocumentOriginal` asset and stable-asset catalog row must agree with
the generation, path, bytes, and package digest.

The engine adds:

```text
DocxPreservedDocument::paragraph_manifests_v1()
    -> &[DocxParagraphManifestV1]

DocxParagraphManifestV1 {
    part_uri: canonical OPC member URI,
    paragraph_path: namespace-aware node path,
    items: [DocxParagraphItemV1],
}

DocxParagraphItemV1 =
    TextSlot {
        span_id,
        node_path,
        run_path: optional namespace-aware path,
        relationship_id: optional exact relationship ID,
        source: exact decoded XML text,
    }
  | OpaqueCode {
        code_id,
        node_path,
        kind: closed version-1 enum,
        payload_sha256,
    }
```

`span_id` retains the engine's current formula
`docx:v1:<package-sha256>:<part-uri>:<node-path>`. `code_id` uses the distinct
formula `docx-code:v1:<package-sha256>:<part-uri>:<node-path>`. All digest text
is lowercase hexadecimal. A display code number is assigned from item order and
is never a structural identity.

The closed version-1 opaque `kind` strings are:

```text
field
revision_insertion
revision_deletion
revision_move_from
revision_move_to
drawing
embedded_object
tab
positional_tab
line_break
page_break
column_break
carriage_return
no_break_hyphen
soft_hyphen
symbol
footnote_reference
footnote_marker
endnote_reference
endnote_marker
comment_reference
footnote_separator
footnote_continuation_separator
rendered_page_break
```

The engine emits only the outermost retained item for an opaque subtree or
complex-field range, so nested notices cannot create duplicate codes.
`payload_sha256` covers the exact original XML byte range represented by that
one item. Adding or splitting a kind requires a later graph version; an unknown
rendering construct cannot be assigned a generic fallback kind.

The mapping is exact: simple and in-paragraph complex fields map to `field`;
`w:ins`, `w:del`, `w:moveFrom`, and `w:moveTo` map to their four revision kinds;
`w:drawing` and `w:object` map to `drawing` and `embedded_object`; `w:tab` and
`w:ptab` map to `tab` and `positional_tab`; `w:br` maps by its exact `w:type` to
`line_break`, `page_break`, or `column_break`. `w:cr` is `carriage_return`;
`w:noBreakHyphen` is `no_break_hyphen`; `w:softHyphen` is `soft_hyphen`; and
`w:sym` is `symbol`. `w:footnoteReference` and `w:footnoteRef` are
`footnote_reference` and `footnote_marker`; their endnote equivalents map to
`endnote_reference` and `endnote_marker`. `w:commentReference` is
`comment_reference`; `w:separator` and `w:continuationSeparator` are
`footnote_separator` and `footnote_continuation_separator`; and
`w:lastRenderedPageBreak` is `rendered_page_break`. A complex field whose
retained range crosses a paragraph boundary is Unsupported in version 1.

There is one manifest unit for every `w:p` containing an editable text slot or
a supported opaque code, including empty or whitespace-only text slots. A
paragraph is not split into one unit per `w:t`. Part order is fixed as main
document, headers, footers, then footnotes; parts within a class use ascending
UTF-8 byte order of canonical part URI, and paragraphs/items use XML document
order. Unknown text-bearing or rendering constructs in an otherwise editable
paragraph are Unsupported, not omitted.

The canonical annotated source assigns one-based decimal display IDs in item
order. A text slot renders exactly as `<g id="N">TEXT</g>` and an opaque code as
`<x id="N"/>`, with no added whitespace. `TEXT` replaces `&`, `<`, `>`, and
carriage return with `&amp;`, `&lt;`, `&gt;`, and `&#xD;` respectively; every other
valid decoded XML character is literal UTF-8. Even a single text slot retains
its wrapper, so there is only one **source** codec. Literal tag-like source text
is escaped and cannot be mistaken for structure. The annotated source string is
a compatibility projection, while the engine graph and binding are the source
structure authority.

This source codec does not define target admissibility and does not require a
translation to retain source run order. The unit-manifest digest deliberately
contains no target string, target code order, or target-presence value. Backup
stores the segment's target text and typed presence exactly as current state;
it does not reinterpret a valid future target through the source codec.

Editable DOCX delivery depends on a separate richer target-codec contract. That
contract must define stable inline identity coverage, which codes are required
exactly once, paired-code balance and nesting, movement/anchoring rules for each
opaque kind, legal movement of style and hyperlink boundaries, allocation of
translated text across retained Word runs, and present-empty behavior. It must
produce a writer plan with an independent output oracle. The current engine's
addressed `w:t` replacement API may support a deliberately restricted pilot,
but that pilot cannot be described as the full translation capability and its
fixed-run constraints cannot become the backup wire contract.

Each persisted segment has exactly one property named `housecat:docx-unit`.
Its value is strict UTF-8 JSON with this exact versioned shape:

```json
{"schema":"housecat.docx.unit","version":1,"document_epoch":"123e4567-e89b-12d3-a456-426614174000","package_sha256":"0000000000000000000000000000000000000000000000000000000000000000","part_uri":"word/document.xml","paragraph_path":"<namespace-aware path>","source_graph_sha256":"0000000000000000000000000000000000000000000000000000000000000000"}
```

The decoder requires exactly those seven fields and rejects duplicates,
unknowns, missing values, wrong types, a noncanonical lowercase hyphenated UUID,
a noncanonical digest, unsafe/noncanonical part URI, or an unrecognized schema
or version. The document epoch and every segment ID are non-nil UUIDs. JSON byte
spelling and object field order are not digest authority; the decoder first
produces the typed binding.

`source_graph_sha256` is SHA-256 over the following unambiguous binary
transcript. `LP(x)` is an unsigned 64-bit big-endian byte length followed by the
UTF-8 or raw bytes of `x`; `U64` is big-endian. Optional values are one byte
`0`, or byte `1` followed by `LP(value)`.

```text
LP("HOUSECAT-DOCX-SOURCE-GRAPH") || U64(1) ||
LP(package_sha256 raw 32 bytes) || LP(part_uri UTF-8) ||
LP(paragraph_path UTF-8) || U64(item_count) ||
for each item in order:
  TextSlot:
    byte 1 || LP(span_id UTF-8) || LP(node_path UTF-8) ||
    optional(run_path) || optional(relationship_id) || LP(source UTF-8)
  OpaqueCode:
    byte 2 || LP(code_id UTF-8) || LP(node_path UTF-8) ||
    LP(canonical kind string UTF-8) || LP(payload_sha256 raw 32 bytes)
```

The preserved-document row's `unit_manifest_sha256` is SHA-256 over:

```text
LP("HOUSECAT-DOCX-UNIT-MANIFEST") || U64(1) ||
LP(document_epoch raw UUID 16 bytes) ||
LP(package_sha256 raw 32 bytes) || U64(unit_count) ||
for each unit in manifest order:
  LP(segment_id raw UUID 16 bytes) || U64(segment_index) ||
  LP(part_uri UTF-8) || LP(paragraph_path UTF-8) ||
  LP(source_graph_sha256 raw 32 bytes)
```

`LP` also surrounds fixed-width raw values so the codec has one framing rule.
The domain string and version are included exactly as shown. No locale sorting,
JSON serialization, platform newline, path separator, or map iteration enters
either digest.

The sole source-binding coverage gate is a fallible core API:

```text
verify_docx_source_coverage_v1(
    document: &DocxPreservedDocument,
    identity: &PreservedDocumentIdentity,
    segments: &[Segment],
) -> Result<VerifiedDocxSourceCoverageV1, PreservedDocumentError>
```

It strictly decodes every binding, checks artifact generation/epoch/package
digest, regenerates the ordered paragraph manifests, and requires a bijection:
every engine unit occurs once, every segment occurs once, all segment IDs and
indices match the ordered unit-manifest transcript, and no duplicate, missing,
or extra part/path exists. It requires each source graph digest and the stored
`Segment.source` canonical annotated rendering to equal the regenerated graph,
then recomputes the complete `unit_manifest_sha256`. It validates target text
only as the already typed `(target, target_present)` database state; it does not
apply the source item order as a target grammar.

The return type contains references or owned verified handles to the exact
document, identity, bindings, and source manifests. Successor backup validation
accepts `VerifiedDocxSourceCoverageV1`; it does not accept raw segment
properties or independently recompute a subset of the checks. Backup also
requires the preserved artifact's `AssetVersion` hash/length to equal the
preserved-document identity before calling the verifier. DOCX export must first
pass this source gate, then invoke the separately frozen target codec to obtain
a verified edit plan.

This API is a production dependency of successor DOCX backup/restore. The
current paragraph/span API is insufficient, and allocating the archive version
before the item enum, canonical annotated rendering, strict binding decoder,
digest transcript, and complete source-coverage verifier exist would freeze an
archive that cannot be validated. This dependency does not authorize full DOCX
editing until the richer target codec is separately frozen and implemented.

## Paths and collision rules

`restored_path` is always relative to the selected restored project root. It is
UTF-8 with `/` separators and has no empty, `.`, or `..` component, absolute or
drive/UNC prefix, or backslash. Every component rejects Unicode/ASCII control
characters U+0000 through U+001F and U+007F and the portable forbidden
characters `<`, `>`, `:`, `"`, `|`, `?`, and `*`. The colon rule applies to
every component; `folder/report.txt:payload` is invalid and can never name an
NTFS alternate data stream.

A component with a trailing space or dot is invalid. After ASCII
case-folding and removal of a suffix beginning at the first dot, the names
`CON`, `PRN`, `AUX`, `NUL`, `COM1` through `COM9`, and `LPT1` through `LPT9`
are invalid. Thus `con.txt` and `Lpt1.log` are also rejected. The implementation
rejects paths that collide under the destination platform's Unicode
normalization and case-folding rules even when their manifest strings differ.

Portable restore replaces only the archived project's root `path` with the
user-selected destination. Project-file and preserved-document rows keep their
validated project-relative paths, and avatar paths are resolved to the
validated asset beneath that destination. No archive-controlled absolute path
is copied into a restored asset row.

The live source locator and archive/restored identity are distinct fields. A
live locator may have an absolute platform root (including a Windows drive
prefix), but no descendant path component may contain a colon or another
forbidden character. On Windows, opening a source includes an explicit
base-file/no-alternate-stream check; a drive-designator colon is the sole colon
exception and is not a component. The live locator is never serialized as
`member` or used as an implicit `restored_path`.

Every successor asset uses a deterministic immutable-generation path derived
from typed row identity and the committed generation, not from `file_name()` or
a basename fallback. A legacy live relative path remains provenance and is
rewritten only in the archived row projection:

```text
ProjectFileSource:       files/by-id/<project-file-uuid>/<generation-uuid>/source.<known-format-extension>
CharacterCardAvatar:    avatars/by-id/<card-uuid>/<generation-uuid>/avatar.<validated-extension>
Preserved DOCX original:.housecat/preserved/docx/<file-uuid>/<epoch-uuid>.docx
```

The archived table row is rewritten to that exact generated restored path where
its schema stores the asset path; the live database row is unchanged by backup.
Original display names and external locators remain separate provenance fields
when their owning schema supports them. Two external files named `report.docx`
therefore retain distinct row identities and bytes and cannot collapse through
a basename collision.

Archive member names are generated independently from source locators and are
fixed by asset identity:

```text
ProjectFileSource:       assets/project-files/<project-file-uuid>/source
CharacterCardAvatar:    assets/character-cards/<card-uuid>/avatar
Preserved DOCX original:assets/preserved/docx/<file-uuid>/<epoch-uuid>.docx
```

The manifest-declared names must equal these generated names byte for byte.

The archive member is derived from the validated identity and kind; it is not an
independent extraction instruction and does not reuse the restored path. An
exact mismatch between the derived and declared member is invalid. All ZIP
names must use the same canonical slash form.

Before archive creation, every committed asset generation is a regular file and
its canonical path remains beneath the canonical project-owned asset root. An
external input or avatar is read only during the stable adoption protocol; the
successor backup reads its adopted generation, not the external locator. The
archive projection may use the generated `files/by-id/...` or
`avatars/by-id/...` path without deleting or moving the live external file.
Preserved originals must already reside beneath the generated
`.housecat/preserved/...` subtree. Symlinks, junctions, reparse points,
alternate data streams, and other aliases that escape or obscure ownership are
rejected.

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
7. parse and verify each preserved DOCX package and its complete source-unit
   bindings without imposing source order as target grammar.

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
  digest and can perform the engine's byte-identical no-op; a separate target-
  codec acceptance test is required before claiming addressed translation
  delivery or legal inline movement;
- renamed or deleted external import paths do not affect the owned assets;
- missing, swapped, truncated, extended, hash-mismatched, stale-epoch, or
  binding-mismatched preserved artifacts reject before publication;
- duplicate raw and normalized ZIP names, asset triples, members, paths, and
  table inventory entries reject; and
- source and preserved assets with identical contents are both retained.

Stable-version and path tests:

- the four deterministic writer/external interleavings in the stable-version
  section prove old-or-new bytes or explicit failure, never a third digest;
- a manifest or stored relative path containing `folder/report.txt:payload`
  fails on every platform before ZIP lookup or filesystem creation;
- on NTFS, create a regular `report.txt` plus its `report.txt:payload` stream:
  adopting/backing up the base file yields only the base-file bytes, while
  selecting the ADS path fails and emits neither asset nor archive;
- each forbidden character, control, trailing-dot/space name, and reserved
  device name fails as a source projection, archive member component, and
  restored path component; and
- two external inputs with the same basename receive different UUID-derived
  restored paths and member identities without overwriting either byte stream.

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
5. the stable-asset catalog storage location, the application writer lease and
   journal owner, and which supported source providers can supply an enforceable
   stable-read lease for initial adoption;
6. the exact DOCX opaque-kind list, annotated source codec, digest transcript,
   and `verify_docx_source_coverage_v1` ownership/API described above;
7. whether the unresolved history tables join this successor before its number
   is assigned or require a later archive format; and
8. ownership of the single `project_backup.rs` implementation packet so target
   presence and DOCX do not introduce competing decoders or restore paths.
