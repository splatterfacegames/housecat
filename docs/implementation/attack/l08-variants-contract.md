# L08 plural, ICU, and typed-JSON identity contract

Preparation slice: L08-01. Base: `e661f82e9ada9f43cbd478e4f362dfc41131b91d`. Packet blob verified as `f11420df601c0813a7c8c1526194ed7e4c366a42`. This report records source inspection and synthetic-oracle validation on 2026-09-08. It does not report a native desktop run, a HouseCat product pass, or an external/rival run.

## Finding

Plural editing is currently unsafe and incomplete. A plural PO entry becomes one `Segment` whose visible `target` is empty while both actual translations are hidden in string metadata. A no-op export writes that empty target back to `msgstr[0]`; an ordinary editor edit changes plural form zero. There is no selector, identity, endpoint, or UI control for `msgstr[1]`.

The JSON adapter is also not a preservation adapter. It converts each non-string leaf to text at import, retains no source template, splits dots in keys on export, and rebuilds a new JSON object whose leaves are strings. Therefore numbers, booleans, null, arrays, and siblings of a Chrome-style `message` object are not schema-safe on no-op export.

## Current paths and observed projection

The paths below are source-derived evidence at the pinned base.

| Stage | PO path and behavior | JSON path and behavior |
| --- | --- | --- |
| Dispatch | `crates/housecat-core/src/parser/mod.rs`, `parse_file_by_format`, selects `PoParser`; `src-tauri/src/commands/file.rs`, `import_file`, calls that dispatch. | The same dispatch selects `JsonI18nParser`. |
| Parse | `crates/housecat-core/src/parser/po.rs`, `PoParser::parse_bytes` puts `msgid_plural`, `msgstr_0`, `msgstr_1`, flags, and references in `ParsedSegment.properties`; only ordinary `msgstr` becomes `ParsedSegment.target`. The header is excluded before the later language scan, so that scan cannot find the header. | `crates/housecat-core/src/parser/json_i18n.rs`, `flatten_json` converts every non-string leaf with `Value::to_string`; a Chrome-style object contributes only its `message` string. `parse_bytes` gives every extracted key an empty target and returns default file metadata. |
| Store | `src-tauri/src/commands/file.rs`, `parsed_segment_to_model`, copies `ParsedSegment.target` to `Segment.target` and properties to `SegmentMetadata.properties`. `Segment` has only one `target` and one `revision` in `crates/housecat-core/src/models/segment.rs`. | The same projection persists the flattened text as source and has no typed JSON document/template to persist. |
| UI/write | `src/components/editor/TargetEditor.tsx` accepts a single `Segment` and binds the one `editingTarget`; `src/stores/editorStore.ts` writes one segment target through `segmentApi`. | The same one-target editor has no typed-node guard or JSON-path selector. |
| Export | `src-tauri/src/commands/file.rs`, `model_to_parsed_segment` restores properties and `export_file` loads the PO source template. `PoParser::replace_msgstr` deliberately takes form 0 from `segment.target`, and forms 1+ only from `msgstr_N` metadata. Thus an imported all-plural entry has an empty form 0 on no-op export. | `JsonI18nParser::write_file` begins with a new object, selects `target` or `source`, splits IDs with `key.split('.')`, and calls `insert_nested`, which always writes `Value::String`. |
| Existing revision path | `crates/housecat-core/src/services/edit.rs`, `apply_edit`, canonicalizes an `EditSegmentRequest`, checks `expected_revision`, writes via CAS, records a durable operation, and returns `EditReceipt`. It has no variant ID. | The same segment-only write path applies. |

The PO parser's existing `template_export_uses_edited_target_for_plural_zero` test confirms its form-zero rule; it is not an independent proof that all plural forms are reachable. Retaining `msgstr_1` in `SegmentMetadata.properties` is preservation only and does not meet editable-variant reachability.

## Proposed shared representation

L00 directed the naming alignment with L06: a HouseCat `unit_id` is persistent, external structure has a typed `DocumentUnitKey`/`format_identity`, and each editable form has a persistent `variant_id` plus a separate selector. Full schema approval remains pending L00 review.

```text
DocumentUnit {
  unit_id: Uuid,                         // persistent HouseCat unit/segment UUID
  file_id: Uuid,
  format_identity: DocumentUnitKey,      // reconciliation evidence, never a write key
  source: String,
  common_metadata: DocumentMetadata,     // context, flags, refs, notes, header/template refs
  source_epoch: RevisionToken,           // source/template/structure changes only
}

DocumentVariant {
  variant_id: Uuid,                      // persistent HouseCat identity
  unit_id: Uuid,
  selector: VariantSelector,
  display_order: u32,
  content: VariantContent,
  revision: RevisionToken,
}

VariantContent {
  text: String,
  inline_codes: Option<InlineCodeGraph>,
}

FileSnapshot {
  file_id: Uuid,
  snapshot_revision: RevisionToken,      // aggregate observation, not a target-write guard
}

VariantSelector =
  | Singular
  | PoPluralIndex { index: u32 }
  | IcuBranch { argument: String, selector: String }
  | JsonPointer { pointer: String }
```

`format_identity` is an immutable external-structure witness used by import/reconciliation, not by an edit request. For PO it is the typed gettext key `{ msgctxt, msgid, msgid_plural }`; it must not be reduced to a concatenated string because components can contain the delimiter. For XLIFF/SDLXLIFF, L06 will use a typed scope path. For JSON it is an RFC 6901 JSON Pointer with escaped tokens, not the current dot-delimited key convention.

PO `msgstr[N]` maps one-to-one to `PoPluralIndex { index: N }`; the parser must preserve absence separately from an empty translation. It must not synthesize index 0 for a sparse PO entry, or use index order as the identity. ICU branch selectors are reserved for an adapter that parses and validates ICU. Until then a raw ICU message is one string target (as in `icu-message.input.json`), not guessed branches. L03 owns ICU syntax diagnostics and must not be bypassed by this document model.

For inline formats, L06's projection uses `VariantContent { text, inline_codes }`; PO and JSON carry plain text with no inline-code graph, so their adapters remain compatible with a plain-string view. For compatibility, `Segment.target` remains a derived projection, not a second authority: it represents `Singular`, or `PoPluralIndex { index: 0 }` for legacy callers. Only the canonical variant service may write either backing state. A UI that stores plural form one only in `SegmentMetadata.properties` is invalid because it has no mutation identity, selection, receipt, conflict behavior, or history.

## Mutation and revision contract

```text
EditDocumentVariantRequest {
  operation_id: OperationId,
  actor_id: ActorId,
  file_id: Uuid,
  unit_id: Uuid,
  variant_id: Uuid,
  content: VariantContent,
  expected_variant_revision: RevisionToken,
  expected_source_epoch: RevisionToken,
  draft_key: Option<DraftKey>,
}

EditDocumentVariantReceipt {
  operation_id: OperationId,
  unit_id: Uuid,
  variant_id: Uuid,
  changed: bool,
  variant_revision: RevisionToken,
  source_epoch: RevisionToken,
  file_snapshot_revision: RevisionToken,
}
```

The canonical request fingerprint includes actor, kind, schema, `file_id`, `unit_id`, `variant_id`, both expected tokens, content, and draft key. It deliberately excludes `operation_id`: that is the durable idempotency lookup key, which rejects reuse when its stored fingerprint differs. This follows the existing operation receipt/idempotency model rather than adding an editor-only save path. A successful variant edit atomically changes only that variant's content, revision, history snapshot, and the aggregate file snapshot revision; it must not mutate a sibling target, increment `source_epoch`, or silently rebase a stale request. The durable receipt is the only acknowledgement that may advance a queued successor's expected variant revision.

The service must reject without mutation:

- `not_found` when the file or unit does not exist;
- `unknown_variant` and `variant_not_in_unit` when identity/scope does not match;
- `stale_variant_revision` or `stale_source_epoch` for CAS failure;
- `segment_locked`/`unit_locked` under the existing lock policy;
- `invalid_content` for NUL text or an inline-code graph invalid for the selected adapter; and
- `operation_id_reused` when an operation ID is bound to different canonical bytes.

`source_epoch` guards only source/template/reconciliation structure changes. Per-variant revisions allow concurrent form-zero and form-one edits without a false conflict: both requests may observe the same source epoch and independently advance only their own revisions. `file_snapshot_revision` changes after any committed file mutation so readers can observe a coherent aggregate, but it is not an expected-revision target-write guard. L00/L02 must decide exact database transaction placement, receipt tables, history serialization, and undo behavior before fields are added.

## Required implementation sequence

1. L00/L06 freeze `DocumentUnitKey`, `DocumentVariant`, selector encoding, source epoch versus file snapshot revision, and migration ownership. L00 owns model/schema/parser-dispatch registration; L02 owns integration with the existing operation/draft/revision machinery.
2. PO import persists header language/template and common entry fields; it creates explicit variants for every parsed `msgstr[N]`, including translated form zero. The import fails explicitly if a supported PO construct cannot be represented; it may not hide a form as metadata.
3. The canonical variant service implements atomic edit, operation receipt, CAS, snapshot/history, and legacy `Segment.target` projection. A reimport maps existing units by typed PO identity and variants by selector; ambiguity is reported for reconciliation rather than matched by row position.
4. L08 may add a lane-local selector control only after that service exists. The control lists every actual selector and calls the variant request; L11 integrates the main editor surface.
5. JSON receives a separate typed-template adapter. It preserves the parsed `serde_json::Value` tree, extracts only format-profile-approved string leaves, and writes edits back through JSON Pointer. Number, boolean, null, and array nodes remain opaque typed data unless a future profile explicitly admits a string item; Chrome-object policy is explicit and must retain sibling fields.
6. L03 consumes the ordered variant API for plural/ICU QA. ICU parser/validator availability is currently unknown and must remain an explicit unsupported result rather than invented diagnostics.

## Fixture oracle and expected cases

Fixtures live in `tests/acceptance/competitive/variants/`; their provenance and invocation are in that directory's `README.md`.

| Case | Required product result | Current pinned result |
| --- | --- | --- |
| PO no-op | Output equals `po-all-forms.noop.expected.po`: header language, comment, context, references, fuzzy flag, sources, and both translations remain unchanged. | Fails by source inspection: form zero is imported as an empty `Segment.target` and written empty; form one remains hidden metadata. |
| PO edit `PoPluralIndex { index: 1 }` | With matching variant revision and source epoch, output equals `po-all-forms.edit-variant-1.expected.po`; only index 1 changes. Receipt names the same persistent `variant_id`. | Unreachable: no form-one selector or variant mutation API exists. Editing the one target would affect form zero. |
| JSON typed no-op | Output equals `json-typed.noop.expected.json`, retaining numeric, boolean, null, array, literal-dot key, and Chrome sibling types/shape. | Fails by source inspection: all non-strings become strings, dot keys nest, and Chrome description is dropped. |
| JSON `/title` edit | Output equals `json-typed.edit-title.expected.json`; only `/title` changes. | Unreachable safely: writer reconstructs every leaf and cannot preserve typed nodes. |
| Raw ICU string edit | Output equals `icu-message.edit.expected.json`; preserve the complete raw message as one string leaf. | No ICU model/parser or validation path exists; behavior is unverified and must not be advertised as ICU support. |

The independent standard-library fixture command was run from this worktree:

```text
python tests/acceptance/competitive/variants/validate_variants.py
exit code: 0
artifact: terminal output (PASS: po-noop, po-edit-variant-1, json-noop,
          json-edit-title, json-icu-message); no product export was generated
```

It compares fixture semantics and explicit changed fields; it does not invoke HouseCat. The case-specific command accepts a separately generated output path and is the later export oracle.

## Decisions and external gates

- **Directed, schema still pending:** persistent HouseCat unit/variant IDs, typed external identity, selector separate from identity, expected variant revision plus source epoch, aggregate file snapshot revision, and one canonical write authority. L06 has aligned its preserved-document contract with this vocabulary.
- **Still owned by L00/L02:** migration shape, foreign keys/indexes, operation/history receipt storage, variant-level CAS implementation, legacy projection compatibility, and exact undo/reimport transaction boundaries.
- **Still owned by L03:** ICU grammar, locales, selector rules, parser choice, and actionable errors. No external rival behavior has been inferred here.
- **Still owned by JSON adapter owner/L00:** which JSON profiles are supported, whether Chrome `message` is a leaf or a structured adapter, and whether string array items are allowed. Until defined, arrays are preserved opaque and non-editable.
- **Deferred acceptance:** a real Tauri import/edit/export observation, native UI reachability, and third-party PO/JSON consumer validation. No external tool was used in this preparation slice.

No production, schema, shared-library, manifest, or Cargo build changes were made by L08-01.
