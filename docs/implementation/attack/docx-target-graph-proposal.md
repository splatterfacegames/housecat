# Preserved DOCX target graph proposal

Date: 2026-09-09
Status: proposal for L00 and independent review; no production or persistence
version is allocated by this document.

## Purpose and current boundary

The accepted DOCX source graph gives every translatable paragraph a stable
source manifest, but it deliberately does not define a target grammar. The
current `DocxPreservedDocument::write_edits` can replace addressed `w:t` text
only. `DocxParser` still flattens paragraphs into strings, its writer returns
`Unsupported`, and desktop and headless export still project database rows
through `ParsedFile`. Those paths cannot safely deliver reordered DOCX target
content.

This proposal defines the next executable contract. It preserves the immutable
package and source graph, permits target-language reordering of text, run style,
hyperlink, and supported point codes, and rejects structures the target writer
cannot represent. It does not turn the existing fixed-span patch into the
product contract. It allocates no database migration, project-backup format,
or public command version.

The accepted source-side invariants remain unchanged:

- the original package bytes, package SHA-256, document epoch, ordered
  paragraph manifests, and `housecat:docx-unit` bindings are immutable;
- source graph digests contain source structure and source text only;
- every segment ID is the durable mutation identity; package paths, source
  ordinals, span IDs, and code IDs are structural evidence;
- source coverage is a bijection across the complete file; and
- unknown rendered or text-bearing XML fails closed rather than disappearing.

## One target authority

After the target-presence cutover, the database pair
`(Segment.target, Segment.target_present)` is the sole target-content authority.
DOCX does not store a second editable target in segment properties or in the
preserved artifact row.

For a DOCX segment the pair has three forms:

```text
Absent:
    target_present = false
    target = ""

PresentEmpty:
    target_present = true
    target = ""

PresentGraph:
    target_present = true
    target = canonical nonempty DocxTargetFragmentV1 UTF-8
```

`target_present = false` with nonempty target bytes is invalid and fails before
projection, editing, backup, or export.

An absent segment passes through its original paragraph bytes. A present-empty
segment clears editable text while retaining its source structural skeleton in
source order. A present graph carries text and structural movement explicitly.
There is no source fallback for malformed present content. The empty string is
the only canonical spelling of `PresentEmpty`; a nonempty all-empty graph is a
different state because it may deliberately move structural items.

A successor project backup stores this pair byte-for-byte with the frozen
preserved DOCX asset, identity row, unit binding, current segment row fields,
and presence data required by the separately frozen successor format.
It does not add a separately editable decoded graph. Restore first verifies the
asset and complete source binding, regenerates the skeleton, and then validates
every present target before committing the staged project. Legacy backup
conversion cannot infer presence or DOCX structure beyond the separately
frozen target-presence and preserved-asset conversion rules.

Generic consumers must not inspect a target string to decide whether it is
plain text or an inline serialization. Projection dispatch is based only on a
verified file-format binding:

```text
project_target_content(
    format_binding: &VerifiedFormatBinding,
    state: TargetState,
) -> Result<TargetContentProjection, TargetProjectionError>

TargetState {
    target: String,
    target_present: bool,
}

VerifiedFormatBinding =
    Plain { format }
  | LegacyDocxPlain { file_id, legacy_import_identity }
  | Docx {
        file_id,
        preserved_identity: PreservedDocumentIdentity,
        unit: DecodedDocxUnitBindingV1,
        skeleton: VerifiedDocxTargetSkeletonV1,
    }

TargetContentProjection =
    PlainText {
        present: bool,
        text: String,
    }
  | DocxInline {
        present: bool,
        plain_text: String,
        nodes: [DocxTargetNodeV1],
        target_graph_sha256,
    }
```

`DocxInline` requires both the ProjectFile preserved-DOCX identity and the
segment's verified `housecat:docx-unit` binding. A string which resembles the
DOCX grammar in PO, JSON, SDLXLIFF, or an unbound segment remains ordinary
plain text. A malformed string in a DOCX-bound present target fails instead of
falling back to `PlainText`.

Existing imported DOCX projects can already contain user translations as plain
paragraph targets. They remain `LegacyDocxPlain`, project as exact plain text,
and are included in backup until an explicit conversion succeeds. The cutover
must never relabel their strings as `DocxInline`, reject them as malformed, or
overwrite them with source. A project file cannot mix legacy plain and V1
inline unit bindings.

The editor receives typed inline nodes and calls typed authoring operations.
Statistics, search, preview, and TM use `plain_text`. QA receives both plain
text and structured code/placement findings. Generic export dispatch selects
the DOCX verified writer from the typed binding and cannot route a DOCX target
through the string-only `ParsedFile` writer. TM and MT may store or compare the
derived plain text, but applying a suggestion is an authoring operation with an
explicit destination Run; the serialization itself is never translation text.

The DOCX plain-text projection concatenates decoded `<t>` content in target
order without trimming or Unicode normalization. Literal `<` and `&`, leading
and trailing whitespace, tabs, LF, CR, bidi controls, and combining characters
remain exact Unicode content. Absent and present-empty both project an empty
plain string, while `present` keeps their meaning distinct. This projection is
read-only and deterministic, so it cannot become a second authority.

For `Absent`, `DocxInline.nodes` is empty; the editor obtains source codes and
the authoring skeleton through a separate read-only source projection. For
`PresentEmpty`, `nodes` is the engine-derived structural-clear graph containing
all required containers, codes, and anchors with no Text nodes. For
`PresentGraph`, `nodes` is the decoded stored graph. Thus consumers do not need
to reinterpret the empty string, and the derived clear graph is never written
as a second target value.

New preserved imports initially create absent targets. Any TM, MT, propagation,
CLI, MCP, or editor producer for those imports must call an authoring API and
persist its canonical result through the typed target edit operation. A
nonempty untagged target paired with a V1 `Docx` binding is
`MalformedTargetGraph`; a target paired with `LegacyDocxPlain` remains plain
because the typed binding, rather than string sniffing, establishes its state.

Legacy conversion is a separately frozen, file-atomic prerequisite. It must
acquire immutable original package bytes and establish complete source-unit
binding without a filename, paragraph ordinal, or first-match fallback. It then
converts every nonempty target through the authoring API. `OnlyWritableRun` is
automatic only when exactly one verified destination exists. Every other
segment requires a reviewed `ExactRun` or rich graph decision. Only after all
units and target states validate does one transaction install the preserved
identity, unit bindings, target graphs, and presence. If the original package,
source reconciliation, target presence, or placement is missing or ambiguous,
the entire file remains legacy and all user text remains unchanged. The
conversion packet must define its reconciliation evidence, backup round trip,
preview, cancellation, and receipt before the V1 binding can ship.
Until then, legacy targets remain available to the editor, TM, QA, search, and
backup as plain text, while faithful DOCX export reports a typed conversion
prerequisite. It never emits source-only output under a translated filename.

## Target skeleton derived from the original package

The source manifest's `run_path` and relationship ID are insufficient to
reconstruct nested run/hyperlink boundaries, fixed range markers, and raw
wrapper templates. The engine therefore derives a target skeleton from the
same strictly validated original XML:

```text
DocxPreservedDocument::target_skeletons_v1()
    -> Result<VerifiedDocxTargetSkeletonSetV1, DocxTargetError>

VerifiedDocxTargetSkeletonSetV1::unit(
    binding: &DecodedDocxUnitBindingV1,
) -> Result<&VerifiedDocxTargetSkeletonV1, DocxTargetError>

DocxTargetSkeletonV1 {
    part_uri,
    paragraph_path,
    source_graph_sha256,
    target_skeleton_sha256,
    containers: [DocxTargetContainerV1],
    text_templates: [DocxTargetTextTemplateV1],
    opaque_codes: [DocxTargetOpaqueV1],
    fixed_anchors: [DocxTargetAnchorV1],
    movement_zones: [DocxTargetMovementZoneV1],
    source_tree: [DocxSourceTargetNodeV1],
    capability: DocxTargetCapabilityV1,
}
```

All arrays use XML document order. One-based positions in the container,
opaque-code, and anchor catalogs are compact fragment references only. A
decoder immediately resolves them to the stable IDs below. Text-template and
movement-zone positions are not serialized. No ordinal is a mutation identity.

```text
DocxTargetContainerV1 {
    container_id: stable container ID defined below,
    node_path,
    kind: Hyperlink | Run | InlineSdt | SmartTag | CustomXml | Direction
        | BidiOverride,
    movement: Reorderable | FixedSemanticBoundary,
    relationship_id: optional exact ID (required for Hyperlink),
    source_parent: Paragraph | Container(container_id),
    movement_zone_id,
    open_payload_sha256,
    close_payload_sha256,
    fixed_prefix_payload_sha256,
}

DocxTargetTextTemplateV1 {
    span_id,
    source_run_id: exact Run container_id,
    shell_payload_sha256,
    source,
}

DocxTargetOpaqueV1 {
    code_id,
    kind: the accepted closed source enum,
    payload_sha256,
    placement: RunContent | ParagraphContent | FixedSourcePosition,
    source_parent_id: optional container_id,
    movement_zone_id: optional stable zone ID,
}

DocxTargetAnchorV1 {
    anchor_id: stable anchor ID defined below,
    node_path,
    kind,
    role: Singleton | Start(pair_id) | End(pair_id),
    source_parent_id: optional container_id,
    payload_sha256,
    placement: FixedSourcePosition,
}

DocxTargetMovementZoneV1 {
    movement_zone_id,
    source_parent: Paragraph | FixedSemanticContainer(container_id)
        | Run(container_id),
    left_boundary_id: optional anchor/code ID,
    right_boundary_id: optional anchor/code ID,
}

DocxSourceTargetNodeV1 =
    Container(container_id, [DocxSourceTargetNodeV1])
  | TextTemplate(span_id)
  | Opaque(code_id)
  | Anchor(anchor_id)
  | FixedTemplate(payload_sha256)

DocxTargetCapabilityV1 =
    Editable
  | LockedVisibleOpaque { codes: [(code_id, kind)] }
  | InvalidAnchorTopology { canonical_code }
```

Container and anchor IDs are respectively `docx-container:v1:` and
`docx-anchor:v1:` followed by lowercase hex SHA-256 of these transcripts:

```text
LP("HOUSECAT-DOCX-CONTAINER-ID") || U64(1) || LP(package digest raw 32 bytes) ||
LP(part URI UTF-8) || LP(node path UTF-8)

LP("HOUSECAT-DOCX-ANCHOR-ID") || U64(1) || LP(package digest raw 32 bytes) ||
LP(part URI UTF-8) || LP(node path UTF-8)
```

The framed identity prevents delimiter collisions while retaining package and
namespace-aware path binding.

Run and hyperlink start/end spelling, run properties, paragraph properties,
and other noneditable fixed fragments remain private immutable byte ranges.
The public hashes let a verifier prove it selected the same templates without
exposing a mutable byte representation. Source text templates identify
verified `w:t` shells and their source Runs; they are immutable writer
resources, not exact-once target tokens. Every source graph text slot and
opaque code occurs exactly once in `source_tree`. Every rendered paragraph
child is either represented by a container, source text template, opaque code,
fixed anchor, or a fixed template range. Skeleton construction rejects
overlap, gaps in rendered coverage, duplicate XML identities, unmatched
relationship IDs, and ranges that cannot be classified.

The container enum is a closed admission list matching the accepted paragraph
grammar. An inline SDT includes its exact `sdtPr`, `sdtEndPr`, and `sdtContent`
shell; CustomXml includes its property shell. SmartTag, direction, and bidi
wrappers retain their complete attributes. These semantic boundaries keep
their source parent and boundary position while their admitted child Runs may
reorder inside them. Empty `proofErr` and the accepted custom-XML range markers
are fixed anchors, with their exact type/ID topology validated. Any admitted
source wrapper that the skeleton cannot assign to a typed container, anchor,
opaque payload, or fixed template makes the unit noneditable; it is never
flattened away.

A writable `w:t` shell admits its exact namespace-qualified element name and
the closed attribute set required by the accepted source parser. `xml:space`
is the only attribute whose value the target writer may derive from target
text; any other text-node attribute or child that lacks an explicit frozen rule
locks that Run. Multiple source text templates in one Run must have compatible
shells after excluding the derived `xml:space` value. Otherwise that Run is not
writable until a later target node can select an exact shell. This prevents a
deterministic-looking “first shell” choice from dropping semantics.

`FixedSourcePosition` means the node remains in its original gap between
movable source nodes. Version 1 never moves bookmark, comment, permission, or
tracked-move range boundaries. Moving a bookmark boundary can change a
cross-reference target; moving a comment boundary changes the commented scope;
moving a permission boundary changes the protected region; and moving a move
range changes tracked-change semantics. Each pair must have exact source IDs,
unique endpoints, valid nesting, and source order. Runs may reorder only within
the zones delimited by these anchors and fixed-position opaque codes. Zone IDs
are derived from namespace-aware parent identity plus exact left and right
boundary identities; they are not positional mutation IDs. A target edit that
crosses a boundary is `UnsupportedMovement`. Crossing, unmatched, or ambiguous
source pairs keep absent byte-exact export available but make target editing
unsupported.

The stable zone ID is `docx-zone:v1:` followed by lowercase hex SHA-256 of
`LP("HOUSECAT-DOCX-MOVEMENT-ZONE") || U64(1) || LP(package digest raw) ||
LP(part URI) || LP(paragraph path) || LP(parent node path) || optional(left
boundary node path) || optional(right boundary node path)`. It is regenerated
from the source package; neither a target nor a database caller supplies it.

The target skeleton is derived data. It is regenerated from the immutable
package and is not written to segment properties. Its digest may be cached only
with strict package SHA, document epoch, and source graph witnesses; a cache
miss or mismatch regenerates or fails, never substitutes a partial catalog.

## Canonical target fragment

`DocxTargetFragmentV1` is a UTF-8 XML fragment with four unnamespaced element
forms:

```xml
<c id="1"><c id="2"><t>Bonjour </t><x id="3"/><t>monde</t></c></c>
<a id="1"/>
```

In this example catalog entry `c:1` is a Hyperlink and `c:2` is its Run.

- `<c id="N">...</c>` references one container catalog entry.
- `<t>TEXT</t>` is translated text allocated to its enclosing Run.
- `<x id="N"/>` references one opaque-code entry.
- `<a id="N"/>` references one fixed-anchor entry.

The container, opaque-code, and anchor index spaces are separate. `N` is
one-based ASCII decimal without a sign, leading zero, whitespace, or overflow.
`c`, `x`, and `a` have exactly one double-quoted `id` attribute. `t` has no
attributes or children and is legal only directly inside a Run container. A
Run without at least one verified source text template cannot contain `t`.
There is no namespace, extra attribute, comment, processing instruction,
CDATA section, or child form beyond the grammar. DOCTYPE and entity
declarations are forbidden. Only predefined XML entities and valid numeric
character references are accepted during parsing.

Canonical serialization adds no whitespace. It escapes text `&`, `<`, `>`, and
carriage return as `&amp;`, `&lt;`, `&gt;`, and `&#xD;`; every other valid XML
character is literal UTF-8. `<t>` and `<c>` always use separate start and end
tags, including when empty. `<x>` and `<a>` always use `/>`. Adjacent `t`
nodes in one Run are merged by the canonicalizer. The decoder re-encodes the
typed graph and requires byte equality, so alternate quotes, entity spellings,
attribute order, adjacent text spellings, or tag spellings cannot create two
durable encodings of the same graph.

The implementation parses the fragment under an internal synthetic namespace
root and recognizes that root by depth, expanded name, and namespace. A user
element named `root` is never skipped. XML characters, expanded names,
attributes, comments, processing instructions, entity references, input bytes,
nodes, nesting, and decoded text are bounded before allocation using the same
strict principles as the preserved package parser. No resolver or network I/O
exists.

The pure codec boundary is:

```text
DocxTargetCodecLimitsV1 {
    max_fragment_bytes: u64,
    max_nodes: u64,
    max_depth: u32,
    max_decoded_text_bytes: u64,
}

decode_docx_target_fragment_v1(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    fragment: &[u8],
    limits: &DocxTargetCodecLimitsV1,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError>

encode_docx_target_fragment_v1(
    graph: &VerifiedDocxTargetGraphV1,
) -> CanonicalDocxTargetFragmentV1

project_docx_target_v1(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    state: &TargetState,
    limits: &DocxTargetCodecLimitsV1,
) -> Result<TargetContentProjection, DocxTargetError>
```

The verified skeleton set and verified target graph have private constructors.
The decoder reserves and checks byte, node, depth, reference-table, and decoded
text budgets before allocation. The implementation packet must freeze concrete
hard caps which do not exceed the corresponding preserved-engine allocation
budgets without a separate resource analysis, and test every boundary;
adapters cannot raise them from user input.

## Multiplicity, pairing, nesting, and movement

Decoding produces typed nodes containing stable IDs, not ordinals:

```text
DocxTargetNodeV1 =
    Container {
        container_id,
        kind,
        children: [DocxTargetNodeV1],
    }
  | Text {
        destination_run_id,
        text,
    }
  | OpaqueCode {
        code_id,
        kind,
    }
  | FixedAnchor {
        anchor_id,
        role,
    }
```

`destination_run_id` is filled from the enclosing decoded Run and must equal
that parent when a draft is validated. It makes placement explicit to callers
which flatten or transform a typed tree; it is not serialized as another
attribute.

Validation is atomic and applies these rules:

1. Every skeleton container, opaque code, and exposed anchor occurs exactly
   once. Unknown, duplicate, missing, cross-kind, and cross-unit references
   fail. Every source text template remains covered by the immutable skeleton,
   but target text is not an exact-once source-slot reference.
2. Parentage must match the closed namespace-aware container grammar. Hyperlinks
   never nest. Runs never nest and are the only containers that contain target
   text and RunContent codes. Fixed semantic containers keep their source
   parent and position; only their admitted children may reorder inside them.
   No source wrapper is treated as transparent merely because it contains a
   Run.
3. A verified writable Run may contain zero or more target text chunks. The
   translation can merge the whole phrase into one Run, split it around codes,
   redistribute it among Runs/styles, and reorder those Runs. The enclosing Run
   selects the output formatting template. Source span IDs remain audit and
   skeleton identities; they do not prescribe target word division or order.
4. Run containers may reorder at paragraph level, within a fixed semantic
   container, or within a Hyperlink. They may enter or leave a Hyperlink only
   under the same semantic parent, which moves the hyperlink boundary without
   changing or fabricating its relationship ID. A Hyperlink must contain at
   least one Run in an edited graph; an empty source Hyperlink remains a fixed
   template instead of an editable container.
5. `RunContent` opaque codes occur inside a Run. `ParagraphContent` codes occur
   at paragraph level. `FixedSourcePosition` codes and anchors remain in their
   recorded source gap. Placement comes from actual source ancestry and cannot
   be weakened by the opaque kind name alone.
6. A movable node keeps its skeleton `movement_zone_id`. Reordering is legal
   only among nodes in the same zone. Entering or leaving a Hyperlink is legal
   only when source and destination are in the same anchor-delimited paragraph
   zone; it cannot carry a Run across an anchor or fixed-position opaque code.
7. Paired anchors retain the same start/end identity, occur once each, start
   before end, and remain at their source positions. Reversed, unmatched,
   duplicated, crossing, or ambiguous pairs make target editing unsupported.
   Movable content cannot cross an anchor boundary.
8. Raw opaque payload and template hashes must still equal the imported package
   ranges. Target content never supplies replacement XML, relationship IDs,
   run properties, drawing data, field instructions, or object bytes.
9. A graph may reorder all movable nodes subject to these structural rules.
   There is no comparison against source item order and no positional fallback.

These rules permit Japanese, Arabic, and other target-language reordering while
retaining every imported identity. They do not promise arbitrary Word XML
rewriting: unsupported movement returns a precise error before publication.

The accepted source graph treats revisions, drawings, objects, and several
other admitted structures as opaque. Some can contain visible source-language
text that no target Text node owns, including insertion or move-to payloads and
text boxes. Skeleton construction must inspect every admitted opaque subtree
with a closed namespace-aware classifier. The classifier distinguishes a
closed no-language-text code such as a tab, break, symbol, reference, or a
verified image with no text-bearing metadata
from exposed language text and from an unknown structure. Visible language
text outside exposed source slots, or an unknown case, produces
`DocxTargetCapabilityV1::LockedVisibleOpaque`; an unknown case also locks, it
does not assume non-text.

Absent no-op export remains byte-identical. Every present state for a locked
paragraph, including present-empty and present-identical, returns
`UnsupportedVisibleOpaque`; recording it as translated would claim delivery of
text the editor cannot expose. This is a preservation capability, not
translation delivery. A document with visible text locked in
an opaque structure cannot be claimed as editable DOCX parity or native DOCX
delivery. Full delivery requires a later source-graph version that exposes the
nested text and its semantic boundaries, followed by target-graph and native
acceptance work. The writer must never approximate it by copying visible source
text into an edited target, deleting it, or replacing it with a regular
expression. Deletion and move-from payloads remain exact as tracked history;
their visibility semantics still require native verification.

## Typed authoring API

Callers never concatenate tags. The core authoring API returns a canonical
target state suitable for the checked edit service:

```text
DocxTargetIntentV1 =
    Unset
  | Clear
  | Graph(DocxTargetGraphDraftV1)

DocxTargetGraphDraftV1 {
    roots: [DocxTargetDraftNodeV1],
}

DocxTargetDraftNodeV1 =
    Container {
        container_id,
        children: [DocxTargetDraftNodeV1],
    }
  | Text {
        destination_run_id,
        text,
    }
  | OpaqueCode { code_id }
  | FixedAnchor { anchor_id }

DocxTargetAuthoringContextV1 {
    segment_id,
    expected_segment_revision,
    document_epoch,
    source_graph_sha256,
    target_skeleton_sha256,
}

author_docx_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    intent: DocxTargetIntentV1,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError>

CanonicalDocxTargetStateV1 {
    target,
    target_present,
    plain_text,
    target_graph_sha256,
}
```

`Unset` returns `("", false)` for every source capability. For an `Editable`
unit, `Clear` returns `("", true)` and the structural clear plan described
above, while `Graph` validates stable identities, placement, and pairing,
canonicalizes the fragment, and returns `(fragment, true)`. Clear and Graph
reject locked capabilities before producing a mutation request.

Plain-string producers use an explicit placement API:

```text
DocxPlainTextPlacementV1 =
    OnlyWritableRun
  | ExactRun { run_id }

author_docx_plain_target_v1(
    context,
    skeleton,
    text,
    placement: DocxPlainTextPlacementV1,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError>
```

`OnlyWritableRun` succeeds only when exactly one Run backed by a verified text
template can accept text. `ExactRun` assigns the complete string to that Run.
Both operations emit all required containers, codes, and anchors in their
source structural positions and leave other Runs text-empty. There is no
“first Run” heuristic. A producer without enough placement information
receives `AmbiguousTextPlacement` and performs no edit. Rich editor operations
may author arbitrary Text nodes within writable Runs, including redistribution
and reordering which a plain-string producer cannot express.

The segment mutation request carries segment UUID, expected revision,
document epoch, source graph digest, operation ID, actor ID, and the canonical
target state. The service revalidates the binding and canonical graph inside
the same transaction as the revision-checked edit. Reuse of an operation ID
with a different graph, presence, epoch, actor, or segment follows the existing
`operation_id_reused` contract. A semantically identical canonical state is a
changed-false operation; setting absent empty to present empty is a real change
and increments the revision.

Draft and recovery records must retain the complete target pair plus document
epoch and source graph witness. A draft created against another epoch is a
conflict and is never replayed into the replacement document. The preserved
backup contract's unresolved operation, operation-change, segment-revision,
and draft-history obligation remains unresolved here; this proposal does not
invent restore history or claim it is archived.

## Digests and authority

The immutable source digest remains exactly the accepted source transcript. It
never includes target text, target presence, target order, or revision.

The skeleton digest is also source-only authority: it commits to the catalog,
templates, boundaries, and capabilities derived from the immutable imported
package. It never changes when a translator edits a target. The target graph
digest is target-state evidence: it commits to one segment's presence and
canonical target against that source skeleton. Neither digest replaces the
database target pair, document epoch, or optimistic revision guard.

The target skeleton digest detects a mismatched derived catalog. It is SHA-256
over this binary transcript, using the accepted `LP`, optional-value, and
big-endian `U64` framing and raw 32-byte digests. `optional(x)` is byte `0`, or
byte `1` followed by `LP(x)`. Enum bytes below are part of this codec and must
not be inferred from Rust discriminants.

```text
LP("HOUSECAT-DOCX-TARGET-SKELETON") || U64(1) ||
LP(package_sha256 raw 32 bytes) || LP(source_graph_sha256 raw 32 bytes) ||
LP(part_uri UTF-8) || LP(paragraph_path UTF-8) ||
U64(container_count) || for each container in document order:
  LP(container_id UTF-8) || LP(node_path UTF-8) ||
  byte(kind: Hyperlink=1, Run=2, InlineSdt=3, SmartTag=4, CustomXml=5,
       Direction=6, BidiOverride=7) ||
  byte(movement: Reorderable=1, FixedSemanticBoundary=2) ||
  optional(relationship_id UTF-8) ||
  byte(parent: Paragraph=1, Container=2) || optional(parent container ID UTF-8) ||
  LP(movement_zone_id UTF-8) ||
  LP(open_payload_sha256 raw 32 bytes) ||
  LP(close_payload_sha256 raw 32 bytes) ||
  LP(fixed_prefix_payload_sha256 raw 32 bytes) ||
U64(text_template_count) || for each template in document order:
  LP(span_id UTF-8) || LP(source_run_id UTF-8) ||
  LP(shell_payload_sha256 raw 32 bytes) || LP(source UTF-8) ||
U64(opaque_count) || for each opaque code in document order:
  LP(code_id UTF-8) || LP(canonical source kind UTF-8) ||
  LP(payload_sha256 raw 32 bytes) ||
  byte(placement: RunContent=1, ParagraphContent=2, FixedSourcePosition=3) ||
  optional(source_parent_id UTF-8) || optional(movement_zone_id UTF-8) ||
U64(anchor_count) || for each anchor in document order:
  LP(anchor_id UTF-8) || LP(node_path UTF-8) || LP(canonical kind UTF-8) ||
  byte(role: Singleton=1, Start=2, End=3) || optional(pair_id UTF-8) ||
  optional(source_parent_id UTF-8) ||
  LP(payload_sha256 raw 32 bytes) || byte(FixedSourcePosition=1) ||
U64(zone_count) || for each movement zone in document order:
  LP(movement_zone_id UTF-8) ||
  byte(parent: Paragraph=1, FixedSemanticContainer=2, Run=3) ||
  optional(parent ID UTF-8) ||
  optional(left boundary ID UTF-8) || optional(right boundary ID UTF-8) ||
U64(source_tree_root_count) || each source_tree root recursively:
  Container: byte 1 || LP(container_id UTF-8) || U64(child_count) || children
  TextTemplate: byte 2 || LP(span_id UTF-8)
  Opaque: byte 3 || LP(code_id UTF-8)
  Anchor: byte 4 || LP(anchor_id UTF-8)
  FixedTemplate: byte 5 || LP(payload_sha256 raw 32 bytes) ||
capability:
  Editable: byte 1
  LockedVisibleOpaque: byte 2 || U64(code_count) || for each in document order:
    LP(code_id UTF-8) || LP(kind UTF-8)
  InvalidAnchorTopology: byte 3 || LP(canonical diagnostic code UTF-8)
```

The skeleton packet must freeze the complete canonical strings for source
opaque kinds, anchor kinds, and diagnostic codes and publish transcript bytes
plus a digest from an independent oracle before persistence or public use.
Container and `w:t` shell payload hashes are themselves SHA-256 over
`LP(domain) || U64(1) || LP(each exact immutable raw XML range in writer order)`;
their domain strings and range ordering are part of that same packet. This
prevents a public implementation from treating a partially specified private
template as digest authority.

The per-segment target graph digest is fully defined as:

```text
LP("HOUSECAT-DOCX-TARGET-GRAPH") || U64(1) ||
LP(document_epoch raw UUID 16 bytes) ||
LP(segment_id raw UUID 16 bytes) ||
LP(source_graph_sha256 raw 32 bytes) ||
LP(target_skeleton_sha256 raw 32 bytes) ||
byte(target_present: 0 or 1) ||
LP(canonical Segment.target UTF-8)
```

It is derived evidence for receipts, caches, export plans, and tests. It is not
a second editable field and is recomputed from the authoritative pair. Segment
revision is an optimistic-concurrency guard and is intentionally outside the
content digest; an export snapshot records it separately. Package SHA binds the
skeleton and source graph. Output package SHA binds the produced artifact and
does not replace any source or target digest.

## Complete file verification and export snapshot

The existing proposed source gate remains the first dependency. Target
verification accepts only its unforgeable result:

```text
DocxSegmentTargetSnapshotV1 {
    segment_id,
    segment_index,
    segment_revision,
    target,
    target_present,
}

verify_docx_target_coverage_v1(
    source: &VerifiedDocxSourceCoverageV1,
    snapshots: &[DocxSegmentTargetSnapshotV1],
) -> Result<VerifiedDocxTargetCoverageV1, DocxTargetError>
```

It requires one snapshot for every source-bound segment and no other snapshot;
the same file, project, document epoch, package digest, segment ID/index, unit
binding, source graph, and target skeleton must agree. Every present graph is
decoded against only its own unit catalog, so a reference cannot escape to
another segment. Every absence, present-empty state, canonical graph, derived
plain text, target digest, and segment revision is retained in manifest order.

Export obtains these rows under a file-scoped export lease shared with every
target/document replacement writer. The lease prevents a target edit,
reimport, epoch replacement, artifact replacement, or file deletion from
committing between snapshot verification and publication. Implementations that
cannot make all writers honor the lease must hold a database transaction or use
an equivalent generation CAS through atomic publication; a pre-publish
revision recheck without exclusion has a race and is insufficient.

```text
prepare_docx_export_v1(
    lease: &DocxExportLease,
    source: VerifiedDocxSourceCoverageV1,
    targets: VerifiedDocxTargetCoverageV1,
) -> Result<VerifiedDocxWritePlanV1, DocxTargetError>

render_docx_export_v1(
    document: &DocxPreservedDocument,
    plan: &VerifiedDocxWritePlanV1,
    staged_destination: &Path,
) -> Result<DocxStagedOutputV1, DocxTargetError>

publish_docx_export_v1(
    lease: &DocxExportLease,
    staged: DocxStagedOutputV1,
    destination: &Path,
) -> Result<DocxExportReceiptV1, DocxTargetError>
```

The plan and staged output have private fields. They cannot be constructed from
raw strings, `ParsedFile`, or a subset of segments. The receipt includes file
ID, document epoch, ordered `(segment_id, segment_revision,
target_graph_sha256)` witnesses, source package SHA, output package SHA, byte
length, changed paragraph count, and `changed`.

## Writer behavior

For an absent unit the writer copies its complete original paragraph range. For
present-empty it retains the source container/code/anchor tree and exact raw
payloads, emits no target text, and changes only the necessary text-tag
ranges. For a present graph it renders the verified target tree:

- paragraph properties and fixed template ranges remain exact;
- each container uses the original namespace-aware wrapper, run properties,
  relationship ID, and other immutable template bytes identified by the
  skeleton;
- text is XML-escaped and allocated to its enclosing Run through a verified
  source `w:t` shell template;
- every opaque payload and fixed anchor is copied from its exact original byte
  range; and
- no target string is interpreted as XML markup for the output package.

A Run's target text can have fewer or more chunks than its source `w:t` nodes.
The writer uses one of that Run's verified source shells and may clone that
shell when code interleaving requires another target text node. It copies the
shell's namespace spelling and fixed attributes, changes only its escaped text,
and derives `xml:space` deterministically from the exact target text. A Run with
no verified source text shell cannot receive target text. The writer does not
synthesize arbitrary prefixes, properties, relationships, fields, or objects.

If every unit is absent, output bytes equal the original package exactly. For
`Editable` units, the same exact-byte no-op applies when all present states
verify to a render tree whose text, order, parentage, and raw nodes equal the
source tree. A
present-identical target can therefore record translation intent without
rewriting the DOCX. Edited output may have different ZIP container metadata,
but untouched member payload hashes, untouched paragraph ranges, opaque
payload hashes, relationship parts, media, styles, headers, footers, notes,
and embedded objects must remain exact.

Equality uses an engine-derived canonical source target graph: within each Run,
adjacent source text templates are concatenated only when no opaque code or
anchor separates them; containers, codes, anchors, and movement zones retain
their source identity and order. This is a comparison oracle, not another
stored target. It lets a canonical target omit source span boundaries while
still proving that copying the original paragraph bytes is correct.

Rendering occurs in a temporary file beside the destination. Before publish,
the engine reopens the ZIP with the bounded strict parser, checks member
inventory, XML well-formedness, expected changed paragraph trees, exact
untouched ranges and member hashes, relationship targets, code multiplicity,
and output size. An independent XML/OPC oracle checks the same target tree from
the staged bytes without calling the production decoder. Only then does the
lease-guarded atomic replacement occur. Any validation, flush, reopen, lease,
revision, or rename failure leaves an existing destination sentinel unchanged.

Reimporting an edited output is a new immutable document epoch with new package
and source identities. The export path never mutates the source artifact or
rebases its stored IDs to the output package.

## Failure model

`DocxTargetError` is a typed, stable internal enum whose public adapters map to
machine-readable codes. At minimum it distinguishes:

```text
MalformedTargetGraph
NonCanonicalTargetGraph
InvalidXmlCharacter
TargetLimitExceeded
UnknownReference
ReferenceKindMismatch
DuplicateReference
MissingReference
InvalidContainerParent
UnbalancedContainer
UnbalancedAnchorPair
UnsupportedAnchorTopology
UnsupportedMovement
UnsupportedVisibleOpaque
AmbiguousTextPlacement
LegacyOriginalUnavailable
LegacySourceReconciliationFailed
LegacyPlacementRequired
SourceCoverageMismatch
TargetCoverageMismatch
WrongFile | WrongUnit
StaleDocumentEpoch
StaleSourceGraph
StaleTargetSkeleton
StaleSegmentRevision
OperationIdReused
ExportLeaseLost
OutputValidationFailed
Io
```

Unknown versions and fields fail. No error path normalizes a present target to
absent, falls back to source, drops a code, chooses a positional segment, edits
only the references it recognizes, publishes a partial package, or changes the
database target. Batch authoring and file export validate every unit before the
first write. Error diagnostics include safe file/unit/path and expected/actual
witnesses, but never embed opaque object bytes or uncontrolled full documents.

## Independent implementation slices

The following slices are independently reviewable but must land in dependency
order. Shared choke points and version allocation remain L00-owned.

1. **Skeleton and capability inventory.** Extend only the preserved DOCX engine
   with private byte ranges and public typed catalogs. Freeze the complete
   skeleton transcript, placement classes, fixed-anchor list, visible-opaque
   classifier, limits, and independent digest oracle. Do not add a writer.
2. **Pure target codec.** Implement the fragment parser, canonical encoder,
   stable-ID resolution, multiplicity, parentage, pairing, movement validation,
   typed content projection, target digest, and property-based/fuzz tests. It
   takes a skeleton value and has no database or filesystem access. Projection
   tests prove dispatch uses a verified format binding rather than target-text
   sniffing.
3. **Authoring.** Add typed graph editing operations and explicit plain-text
   placement. Test Japanese and RTL reorder, style and hyperlink movement,
   present-empty, undo inputs, MT ambiguity, and stale authoring context. Keep
   public adapters unwired.
4. **Source and target coverage plus persistence.** After L00 freezes the
   preserved-document and target-presence storage APIs, implement strict unit
   binding decode, complete source coverage, target snapshot verification,
   close/reopen behavior, revision/epoch guards, stable asset linkage, and
   successor backup/restore validation. Allocate no version in a lane commit.
5. **Legacy project conversion.** Inventory real legacy DOCX rows and freeze the
   typed legacy binding, original-package acquisition, complete source
   reconciliation evidence, per-segment placement decisions, preview, atomic
   commit/cancel, receipt, and backup behavior. Test duplicate paragraph text,
   renamed/missing source files, multiple styled Runs, exact whitespace, empty
   legacy targets, and cancellation after the last validation. No target is
   decoded or discarded during conversion.
6. **Writer engine.** Implement paragraph template rendering, exact no-op,
   staged validation, atomic publication, output receipts, and independent
   OPC/XML oracle fixtures. Keep it callable only with verified coverage and a
   file lease.
7. **Desktop and headless delivery.** Wire the same core typed projection,
   authoring, and export APIs into desktop, CLI, and MCP after target presence
   and operation versions are available. Remove DOCX from generic `ParsedFile`
   export dispatch. Test editor, TM, QA, search, preview, and generic export
   consumers; real database reload; unset/clear/graph edits; conflict/retry;
   destination sentinel; and adapter parity.
8. **Native acceptance.** Open no-op and reordered outputs in supported Word
   versions and an independent consumer. Verify displayed target, styles,
   hyperlinks, fields, headers/footers/footnotes, drawings, objects, comments,
   tracked-change diagnostics, repair prompts, and return reopen. Record exact
   application/version/OS and generated artifacts. Synthetic ZIP/XML tests do
   not establish native acceptance. Rows with visible text locked inside an
   opaque subtree are recorded as unsupported capability evidence and cannot
   count toward editable DOCX parity.

## Required fixtures and tests

The skeleton and codec corpus includes independently authored fixtures for:

- a paragraph with plain/bold/italic runs reordered in Japanese and Arabic;
- one hyperlink spanning multiple styled runs, with runs moved into and out of
  its boundary while the relationship remains exact;
- multiple `w:t` slots in one Run, empty slots, whitespace preservation, tabs,
  line/page/column breaks, symbols, note/comment references, fields, drawings,
  embedded objects, and rendered page breaks;
- headers, footers, tables, footnotes, SDTs, paragraph/run properties, paired
  bookmarks/comments/permissions, fixed anchors, and an opaque-only paragraph;
- Japanese and RTL Run reorder inside fixed-anchor zones, plus attempted Run
  movement across bookmark, comment, permission, and tracked-move boundaries;
  the former succeeds and the latter fails while raw marker IDs, order, and
  payload bytes remain exact;
- tracked insert/delete/move payloads with visible text and a source graph that
  cannot safely edit them, plus a drawing text box and another admitted opaque
  subtree with visible text; absence is byte-exact, while clear, identical, and
  edited present states all return `UnsupportedVisibleOpaque`;
- missing, duplicate, wrong-kind, cross-unit, zero, signed, leading-zero, and
  overflowing references; missing/extra containers and codes; bad parents;
  nested hyperlinks/runs; reversed/crossing pairs; movement across fixed
  anchors; malformed XML, DTD, undefined entities, invalid characters,
  comments, PI, CDATA, and synthetic-root collisions; and
- graph byte/item/depth, XML node/depth, expanded ZIP, member count, duplicate
  member, unsafe path, CRC, encryption, ZIP64, and compression-ratio limits.

The anchor fixtures contain the real OOXML pairs, rather than synthetic code
labels: `w:bookmarkStart`/`w:bookmarkEnd` with matching `w:id` and bookmark
name; `w:commentRangeStart`/`w:commentRangeEnd` plus the matching comment
reference; `w:permStart`/`w:permEnd`; and
`w:moveFromRangeStart`/`w:moveFromRangeEnd` and
`w:moveToRangeStart`/`w:moveToRangeEnd`. Each fixture places at least two styled
Runs inside a range and one Run outside. Reversing the two inside Runs succeeds.
Moving the outside Run across either endpoint fails before rendering. Duplicate
IDs, missing endpoints, crossed ranges, and a boundary nested at a different
OOXML parent also lock editing. The independent oracle compares the raw marker
elements, IDs, relationship/reference nodes, and document order to the source.

The persistence/export corpus covers absent, present-empty, present-identical,
present reordered, and malformed present states through import, edit receipt,
draft, close/reopen, revision conflict, epoch replacement, source/template
mismatch, project backup/restore, desktop, CLI, and MCP. It includes a
deterministic edit/export interleaving proving the file lease prevents a target
revision or document epoch from changing between snapshot and atomic publish.

Typed consumer tests also prove that:

- literal `<`, `&`, CR, tabs, bidi controls, combining characters, and leading
  and trailing whitespace round-trip as text exactly;
- a non-DOCX target which resembles the fragment grammar remains plain text;
- a legacy DOCX plain target, including text that resembles the fragment
  grammar, remains exact plain text through close/reopen and backup/restore;
- a malformed DOCX-bound target fails rather than becoming plain text;
- absent and present-empty both have empty plain text but distinct presence;
- TM stores or matches derived plain text and must use an explicit Run placement
  to apply it, while QA receives both plain text and structural findings; and
- no desktop, headless, CLI, MCP, or generic export path sends a DOCX target to
  the string-only `ParsedFile` writer.

Writer oracles assert:

- exact original package bytes for complete absence and structural no-op;
- exact expected target text and container/code tree for single and multi-unit
  edits;
- exact hashes for every untouched member, paragraph range, code payload,
  relationship part, style, media, embedded object, header/footer, and note;
- independent XML/OPC rejection of every malformed output mutation; and
- destination sentinel preservation for every validation and I/O failure.

## Freeze gates and unresolved obligations

Before implementation, L00 and independent review must freeze:

- the exact skeleton catalog and byte transcript, including the complete fixed
  anchor and placement classification;
- the canonical fragment grammar and whether each movement class is sufficient
  for the accepted native fixture corpus;
- the target-presence, operation, revision, draft, export-lease, and preserved
  artifact interfaces;
- the typed legacy DOCX state and file-atomic conversion/reconciliation contract
  that preserves every existing plain target;
- ownership and version allocation for database, backup, common models,
  commands, and dispatch; and
- the licensed native Word acceptance matrix.

Visible text in opaque revisions, drawings, text boxes, objects, or any other
unexposed subtree is unresolved full-goal scope. Preserving such content in an
absent no-op is not translation delivery, and no acceptance report may count
those documents as editable DOCX parity. Operation, revision, dispatch, and
draft archive history remains an explicit full-goal backup obligation. Package
return formats outside ordinary DOCX, PDF layout reconstruction, and
proprietary client package handback remain separately tracked. This proposal
establishes a safe target graph and writer path only after its freeze gates and
implementation slices pass independent review.
