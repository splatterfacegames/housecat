# L06 preserved-document and variant identity contract

Date: 2026-09-08. Preparation base: `e661f82e9ada9f43cbd478e4f362dfc41131b91d`; packet blob: `729259b6f9bef47cee6509c804adc8c373801e1d`. This report proposes the common contract and supplies independent SDLXLIFF acceptance fixtures. It makes no production or schema change. L00 has approved immutable source bytes, typed structural bindings, and rejection of bare-`mid`/positional fallback as principles; the full schema and dispatch remain unapproved.

## Decision

The preserved document is the serialization authority. It contains the exact imported bytes (or an immutable content-addressed blob), a digest, format/version, document epoch, ordered structural bindings, and the inline-code graph. Database segment/variant values are edits applied to those bindings; a writer never reconstructs a client document from flattened strings.

`unit_id` means HouseCat's persistent unit UUID. In the SDLXLIFF v1 compatibility slice it is the existing `Segment.id`. The external location is a typed `DocumentUnitKey`, never a database ID. For SDLXLIFF 1.2 its identity tuple is `(file original, trans-unit id, mrk mid)`; target language selects the singular target variant. A bare `mid`, an array position, or a delimiter-joined string is not an identity. Duplicate or missing members that make the tuple ambiguous make target editing unsupported.

`variant_id` is a persistent UUID and `selector` states its format meaning. Order is presentation only. The initial SDLXLIFF target is `Singular`; PO plural indexes and later ICU/JSON forms remain distinct variants. Every edit presents the unit ID, variant ID, expected variant revision, expected document epoch, canonical operation ID, and actor. The source/document epoch protects against applying an edit to a changed source when the target revision itself did not move.

For the first compatible stage, `Segment.target` and `Segment.revision` remain the sole stored authority for a singular/default variant. A `DocumentVariant` view derives from that row, and its variant revision aliases the segment revision. The manifest stores the stable variant UUID and structural binding but does not duplicate target text. Later non-singular variants need their own rows and revisions; the legacy `Segment.target` view is derived from `Singular`, or from PO index 0 for display only. All writes go through one document edit service.

Inline codes are part of the editable value. A plain target string is sufficient only when its binding declares no inline codes. The compatible representation is a text projection plus a derived, ordered code-placement graph. The edit request carries both (or an equivalent token stream); the service parses and validates the submitted graph before committing. It rejects missing, extra, duplicate, unbalanced, or wrongly paired code IDs. In the compatibility stage, `Segment.source` and `Segment.target` retain the annotated XML-fragment strings that the current parser produces. On import, the projector assigns every code occurrence a persistent UUID, retains its external XML `id`/`rid`, and records target-to-source and start-to-end relationships. On later reads it parses the annotated strings and resolves them through that stored binding to derive the graph and plain-text view. The annotated segment string remains canonical, so the graph is not a second mutable authority. An empty target yields an empty target graph and stays empty; source tokens are never copied into it.

Unknown extension nodes are safe when they remain opaque in the imported bytes and outside every patch span. HouseCat need not understand them to preserve them. If an edit requires interpreting, relocating, or regenerating an unknown construct, import/export returns an explicit unsupported result before creating or replacing an output.

## Current source path and observed loss

The current parse model in `crates/housecat-core/src/parser/common.rs` has `ParsedFile { segments, source_lang, target_lang, format, metadata }`. `FileMetadata.properties` is `HashMap<String, String>`, and `source_metadata` stores a Unicode `source_template` plus newline style. `ParsedSegment` exposes one optional string ID, one source string, one target string, one optional state, notes, context, maximum length, speaker, and string properties. It has no scoped structural identity, variant identity, target-language identity, inline graph, lock, or source/document revision.

The persistent model in `models/segment.rs` has a random UUID, sequential index, one source/target pair, internal status, lock, notes, revision, and `SegmentMetadata`. Metadata contains `original_id`, context/resname, maximum length, state qualifier, and string properties. `InlineTag` exists in the same model file but is not a field of `Segment` or `ParsedSegment`. `ProjectFile.metadata` is another `HashMap<String, String>` persisted in the `files.metadata` JSON column (`db/schema.rs`). Exact source content is therefore currently hidden inside a general string map rather than represented and validated as a document.

SDLXLIFF import in `parser/sdlxliff.rs::parse_sdlxliff` stores each `mrk@mid` as `ParsedSegment.id`, losing its containing `file` and `trans-unit` scope. Target association searches pending segments by bare `mid` and falls back to the last segment when no ID matches (lines 359-369). The parser reads `conf`, `origin`, `percent`, and sometimes `origin-system`, but never maps `locked`; the multi-`mrk` path omits `origin-system`. A `note` is appended only to `current_segment`, so the multi-`mrk` `pending_segments` path does not receive the unit note. Unknown attributes/nodes survive only incidentally in the source template.

The SDLXLIFF writer requires that template, then uses regular expressions to locate all `mrk mtype=seg` spans. It maps by bare `mid`, falls back by index, and rewrites both source and target inner content (lines 567-679). It silently exports source text when a target is empty (lines 625-629 and 668-672). Attribute updates search forward globally by attribute name rather than using a bound element (lines 680-704). These behaviors can alter a source or the wrong segment and cannot establish stable identity. The generic reconstruction path is unreachable when the required template is absent because the writer returns `InvalidFormat` first.

The desktop and shared projections differ:

| Boundary | State | Notes | Lock | properties | language/version/template |
|---|---|---|---|---|---|
| Desktop import, `src-tauri/src/commands/file.rs::parsed_segment_to_model` | copied to `state_qualifier` and `properties["state"]` | converted to model notes | not representable by `ParsedSegment` | copied | file properties/template persisted; parsed language is not stored as a typed field |
| Desktop export, `model_to_parsed_segment` / `parsed_file_from_database` | restored | restored | model lock is not projected to SDL metadata | copied | languages are `None`; version/languages survive only because the original template is patched |
| Shared core export, `parser/mod.rs::segments_to_parsed_file` (CLI/MCP/save-all) | hard-coded `None` | hard-coded empty | omitted | copied | languages are `None`; caller may pass file metadata/template |
| Headless CLI import, `housecat-headless/src/cli/file.rs::parsed_to_segments` | dropped | dropped | omitted | copied | file properties/template persisted |
| MCP import | uses the headless projection | uses the headless projection | omitted | copied | file properties/template persisted |

Desktop `export_file` explicitly recovers/persists a missing legacy template and includes SDLXLIFF in `format_needs_source_template`. CLI export and save-all use the shared projection; MCP `file_export` does too. Thus a direct parser test is not an import-database-export test, and desktop success does not prove adapter parity.

## Proposed wire-compatible v1 types

The Rust form below uses existing names and `Uuid`/`RevisionToken`. Struct fields are `snake_case`; every enum is explicitly internally tagged by `kind`; requests and receipts use `deny_unknown_fields`. TypeScript mirrors UUID/digest/base64 as `string` and revisions/epochs as safe integers.

```rust
pub struct PreservedDocumentV1 {
    pub schema_version: u16,                 // exactly 1
    pub document_id: Uuid,                   // stable ProjectFile document identity
    pub document_epoch: RevisionToken,       // increments when source/bindings change
    pub format: PreservedFormatV1,
    pub original: PreservedPayloadV1,
    pub units: Vec<DocumentUnitBindingV1>,   // source document order
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreservedFormatV1 {
    SdlXliff12 { version: String },
    Xliff12 { version: String },
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreservedPayloadV1 {
    InlineBase64 { bytes_base64: String, sha256: String, byte_len: u64 },
    Blob { blob_id: Uuid, sha256: String, byte_len: u64 },
}

pub struct DocumentUnitBindingV1 {
    pub unit_id: Uuid,                       // existing Segment.id in first slice
    pub format_identity: DocumentUnitKeyV1,
    pub source_anchor: XmlContentAnchorV1,
    pub variants: Vec<DocumentVariantBindingV1>,
    pub source_codes: InlineCodeGraphV1,
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocumentUnitKeyV1 {
    SdlXliff12 {
        file_original: String,
        trans_unit_id: String,
        mrk_mid: String,
    },
    Xliff12 {
        file_original: String,
        trans_unit_id: String,
        mrk_mid: Option<String>,
    },
}

pub struct DocumentVariantBindingV1 {
    pub variant_id: Uuid,
    pub selector: VariantSelectorV1,
    pub display_order: u32,
    pub target_lang: Option<String>,
    pub target_anchor: XmlContentAnchorV1,
    pub target_codes: InlineCodeGraphV1,
    pub backing: VariantBackingV1,
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VariantSelectorV1 {
    Singular,
    PoPluralIndex { index: u32 },
    IcuBranch { argument: String, selector: String },
    JsonPointer { pointer: String },
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VariantBackingV1 {
    SegmentTarget { segment_id: Uuid },
    VariantRow { variant_id: Uuid },
}

pub struct XmlContentAnchorV1 {
    pub inner_start: u64,                    // byte offsets into exact original bytes
    pub inner_end: u64,
    pub original_fragment_sha256: String,
}

pub struct InlineCodeGraphV1 {
    pub tokens: Vec<InlineTokenV1>,
}

pub struct InlineCodeIdentityV1 {
    pub code_id: Uuid,                       // HouseCat identity for this occurrence
    pub format_code_id: Option<String>,      // exact XLIFF id/rid or format equivalent
    pub source_code_id: Option<Uuid>,        // target code's source counterpart
    pub pair_code_id: Option<Uuid>,          // paired start/end counterpart
}

#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InlineTokenV1 {
    Text { value: String },
    Start { code: InlineCodeIdentityV1, name: String, attributes: Vec<(String, String)> },
    End { code_id: Uuid, name: String },
    Standalone { code: InlineCodeIdentityV1, name: String, attributes: Vec<(String, String)> },
    PairStart { code: InlineCodeIdentityV1, name: String, attributes: Vec<(String, String)> },
    PairEnd { code: InlineCodeIdentityV1, name: String, attributes: Vec<(String, String)> },
}

pub struct DocumentVariantEditV1 {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub unit_id: Uuid,
    pub variant_id: Uuid,
    pub expected_variant_revision: RevisionToken,
    pub expected_document_epoch: RevisionToken,
    pub content: VariantContentV1,
}

pub struct VariantContentV1 {
    pub text: String,
    pub inline_codes: InlineCodeGraphV1,
}

pub struct DocumentVariantReceiptV1 {
    pub operation_id: OperationId,
    pub unit_id: Uuid,
    pub variant_id: Uuid,
    pub changed: bool,
    pub variant_revision: RevisionToken,
    pub document_epoch: RevisionToken,
}
```

```ts
type VariantSelectorV1 =
  | { kind: 'singular' }
  | { kind: 'po_plural_index'; index: number }
  | { kind: 'icu_branch'; argument: string; selector: string }
  | { kind: 'json_pointer'; pointer: string };

type InlineTokenV1 =
  | { kind: 'text'; value: string }
  | { kind: 'start'; code: InlineCodeIdentityV1; name: string; attributes: [string, string][] }
  | { kind: 'end'; code_id: string; name: string }
  | { kind: 'standalone'; code: InlineCodeIdentityV1; name: string; attributes: [string, string][] }
  | { kind: 'pair_start'; code: InlineCodeIdentityV1; name: string; attributes: [string, string][] }
  | { kind: 'pair_end'; code: InlineCodeIdentityV1; name: string; attributes: [string, string][] };

interface InlineCodeIdentityV1 {
  code_id: string;
  format_code_id: string | null;
  source_code_id: string | null;
  pair_code_id: string | null;
}

interface InlineCodeGraphV1 { tokens: InlineTokenV1[] }

interface DocumentVariantEditV1 {
  operation_id: string;
  unit_id: string;
  variant_id: string;
  expected_variant_revision: number;
  expected_document_epoch: number;
  content: { text: string; inline_codes: InlineCodeGraphV1 };
}

interface DocumentVariantReceiptV1 {
  operation_id: string;
  unit_id: string;
  variant_id: string;
  changed: boolean;
  variant_revision: number;
  document_epoch: number;
}
```

`display_order`, document byte offsets, and XPath-like anchors are never mutation identities. JSON Pointer uses RFC 6901 escaping; array values are not editable until that adapter declares a string-item policy. `IcuBranch` is reserved until an ICU adapter parses and validates it. SDLXLIFF v1 admits exactly one `Singular` target variant per scoped `mrk`/language binding.

The import projection adds a `format_identity` and parsed inline graph to each `ParsedSegment`; it does not replace the legacy optional `id` immediately. After `Segment::new` assigns `unit_id`, import binds the parsed identity to that UUID and creates a persistent `variant_id`. The exported `ParsedFile` receives the preserved document explicitly. A reserved serialized value in `ProjectFile.metadata` can bridge the first migration, but it is an implementation detail with one decoder/version check; writers must not read several ad hoc property keys as competing authorities. Original bytes should move to a blob column/store before large package support.

## Operations, errors, and output transaction

The edit request participates in the existing canonical operation journal. Canonical request identity includes schema version, operation kind, actor, unit ID, variant ID, both expected revisions, and the complete content/token graph. A replay of the same operation returns the durable receipt. Reuse with different content returns `operation_id_reused`. The transaction verifies document/variant ownership, lock, document epoch, target revision, binding digest, and inline graph before changing the canonical target and revision.

Expected structured error codes are:

| Code | Meaning and required effect |
|---|---|
| `unknown_unit` / `unknown_variant` / `variant_not_in_unit` | Identity mismatch; no write. |
| `locked` | The bound SDL segment is locked; no write. |
| `stale_variant_revision` | Target changed since the caller read it; return current identity/revision without rebasing. |
| `stale_document_epoch` | Source document or bindings changed; no target write. |
| `ambiguous_format_identity` / `missing_binding` | Structural identity is unsafe; document remains preserved but editing/export is explicitly unsupported. |
| `inline_code_mismatch` | Missing/extra/duplicate/unbalanced code or broken pair; no write. |
| `unsupported_encoding` / `unsupported_construct` | Exact preservation or requested mutation cannot be guaranteed. |
| `source_blob_missing` / `source_digest_mismatch` | The serialization authority is absent/corrupt; no output. |
| `output_validation_failed` | Independent reparse/binding validation failed; destination is absent or unchanged. |

Export reads one consistent snapshot of the preserved document, unit bindings, and variant revisions. With no edited variants it writes the exact imported bytes. With the one allowed edit it verifies the anchor digest, renders a validated target fragment, and replaces only `target_anchor.inner_start..inner_end`; it never rewrites source content. It writes to a sibling temporary file, flushes it, reparses and validates the declared bindings/code graph, then atomically replaces the destination. Any error removes the temporary artifact and leaves an existing destination byte-identical.

An empty target stays empty. It is not replaced with source text. State, lock, notes, language, skeleton, namespace/extensions, and package identity remain byte-preserved unless a later explicitly mapped operation owns a precise binding for them.

## SDLXLIFF acceptance fixture and oracle

`tests/acceptance/competitive/bilingual/manifest.json` records provenance, SHA-256 values, exact expectations, commands, and the external gate. The original is synthetic and redistributable under the repository license. It uses the standard XLIFF 1.2 namespace and the SDL namespace shape already present in HouseCat tests, plus a clearly synthetic `fixture:` namespace for opaque preservation. Its extension semantics are deliberately unknown; a pass proves only that HouseCat did not erase or rewrite them.

The fixture contains one trans-unit with `mrk` IDs `m1` and `m2`; target order is `m2`, then `m1`. It has `g` and `x` inline codes, a locked approved segment, an unlocked translated segment, a note, `en-US`/`ja-JP`, skeleton reference, SDL context/origin/percentage data, and opaque namespaced data. The expected single-edit artifact changes only unlocked target key `(client/source/readme.txt, tu-alpha, m2, ja-JP)` and retains its `x@id=ph-user` code.

The independent oracle uses Python standard-library `xml.etree.ElementTree`, not HouseCat. It verifies the fixture contract, detects duplicate target identities, compares namespace-aware element/attribute/text/tail/comment trees, proves the checked-in expected document differs only at the selected target, and requires candidate bytes to equal the exact expected artifact.

```powershell
python tests/acceptance/competitive/bilingual/sdlxliff_oracle.py fixture tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.sdlxliff
python tests/acceptance/competitive/bilingual/sdlxliff_oracle.py noop tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.sdlxliff <HOUSECAT_NOOP_EXPORT>
python tests/acceptance/competitive/bilingual/sdlxliff_oracle.py single-edit tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.sdlxliff <HOUSECAT_EDIT_EXPORT> --expected tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.single-edit.sdlxliff
```

Fixture self-check and exact-input no-op plumbing pass. They are not HouseCat runtime results. The present public writer has not been executed here because this packet forbids production work and L00 controls the Cargo lease. A licensed Trados installation was unavailable. Native reopen, package reconciliation, and target generation remain mandatory external gates and are not reported as success.

Preparation validation on Windows with Python 3.11.9:

| Command | Exit | Result |
|---|---:|---|
| `python .../sdlxliff_oracle.py fixture .../sdlxliff-preserved-v1.sdlxliff` | 0 | Fixture structure and identity/code invariants pass; original SHA-256 is `43dc47c...e09a58`. |
| `python .../sdlxliff_oracle.py noop ORIGINAL ORIGINAL` | 0 | Exact-byte and namespace-aware XML comparison pass as an oracle plumbing check. |
| `python .../sdlxliff_oracle.py single-edit ORIGINAL EXPECTED --expected EXPECTED` | 0 | Expected edit differs only in the selected target bytes/tree; output SHA-256 is `1dd8a249...9b32`. |
| `python .../sdlxliff_oracle.py single-edit ORIGINAL ORIGINAL --expected EXPECTED` | 1 | Negative control rejects the unedited candidate with `single-edit output differs from the exact expected artifact`. |
| Python standard-library JSON/SHA-256 manifest check | 0 | Both declared fixture hashes match their files. |

## Recommended follow-up slices after contract approval

1. **L06-02A, parser-only and no schema:** inside `parser/sdlxliff.rs`, add a private exact-UTF-8 preservation plan, typed SDLXLIFF identity extraction, duplicate/missing identity rejection, byte anchors/digests, and inline graph parsing. A direct parser no-op writes the original bytes exactly. Keep target edits disabled through the public database path. This is independently testable against the fixture without touching common schema or dispatch.
2. **L00-PD1, persistence/import prerequisite:** add common versioned preservation/identity types and structured outcomes, allocate manifest/blob storage, assign persistent `variant_id`s, and attach parsed bindings to the UUIDs created by `Segment::new`. Keep legacy `ParsedSegment.id` during migration but require `format_identity` for preserved SDLXLIFF export. Import state, notes, and lock consistently across desktop, CLI, and MCP. L00 owns these model/schema/migration/shared registration changes.
3. **L06-02B, first public edit/export:** replace regex/global attribute mutation with bound byte-range patching and atomic validated output. No-op copies original bytes; the first edit path changes only one unlocked target. Remove positional fallback and empty-target source synthesis.
4. Exercise import -> persisted database -> export from desktop, CLI, and MCP against the independent oracle. Add missing-template/digest, duplicate identity, lock, stale document epoch, stale variant revision, malformed inline graph, absent/existing destination, and injected output-failure cases.
5. Run the artifact through a licensed supported Trados Studio release. Record exact version/edition, reopen/repair result, target generation, and artifacts. Only then proceed to SDLPPX/SDLRPX package support and additional XLIFF versions.

## Concrete success and failure cases

- No edits: exported bytes equal the imported SHA-256 exactly.
- Edit `m2`: only its target inner byte range differs; source, `m1`, target order, inline IDs, lock/conf/origin/percent, note, languages, skeleton, and opaque nodes are exact.
- Attempt to edit `m1`: `locked`, no database change, no output artifact/replacement.
- Duplicate `mid` under the same scoped tuple, missing trans-unit ID, or target without a uniquely matching source: explicit `ambiguous_format_identity`/`missing_binding`; no positional guess.
- Deleted/mismatched inline `ph-user`, malformed target fragment, or broken pair: `inline_code_mismatch`; target/revision unchanged.
- Reimport/source change between read and edit: `stale_document_epoch`, even if variant revision still matches.
- Missing/corrupt preserved bytes or changed bound fragment digest: explicit preservation error; existing destination unchanged.
- Unknown extension metadata outside the edit span: preserved without interpretation. An operation requiring its interpretation is `unsupported_construct`.

## L00 decisions still required

- Allocate persisted manifest/blob storage and migration ownership. Keeping large base64 originals indefinitely inside `files.metadata` is compatible for a narrow fixture but unsuitable for package-sized artifacts.
- Freeze whether `VariantContentV1 { text, inline_codes }` is the shared edit field or an equivalent token-stream newtype. A raw `String` cannot carry the required inline relationship contract safely.
- Freeze document epoch storage and whether it uses the existing revision scalar type or a dedicated typed newtype with the same wire representation.
- Freeze the adapter-neutral expansion of `DocumentUnitKeyV1` after L07/L08/L09 supply DOCX, PO/JSON/ICU, and segmentation keys. Those additions must not weaken the strict SDLXLIFF tuple or introduce positional mutation identity.
- Decide whether initial unsupported preservation rejects import entirely or admits a read-only preserved document. Either result must be explicit before translation work starts.

Package containers, XLIFF 2.x, review state mutation, tracked changes, original-document generation, and rival package behavior are outside this first slice. They remain required later and cannot be inferred from the synthetic fixture.
