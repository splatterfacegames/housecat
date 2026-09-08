# L09-01 segmentation, alignment, and reference contract preparation

**Scope:** fixture and contract preparation only. This report does not change product behavior, invoke a native build, or resegment an existing project.

**Pinned evidence:** `e661f82e9ada9f43cbd478e4f362dfc41131b91d`, with packet blob `99d898b83942be78ee4bb35922062d01669c54f8`. Source observations below refer to that tree. The phrase “current result” in the corpus means a source-derived result from the documented algorithm; it is not a Rust/native run.

## Corpus and externally authored SRX fixture

[`corpus.json`](../../../tests/acceptance/competitive/segmentation/corpus.json) is a bilingual, synthetic boundary oracle. It has English/Japanese pairs for abbreviations, decimal numbers, quoted punctuation, paragraph boundaries, and inline-code markup. `expected` is the proposed product boundary; `current_core_source_derived` records the exact output obtained by tracing `Segmenter::segment` in the pinned source. It exposes two present behavior gaps:

| Fixture | Expected boundary | Current source-derived output | Consequence |
| --- | --- | --- | --- |
| `decimal-en-ja` source | `Version 3.14 is stable.` | `Version 3.14` / `is stable.` | A decimal’s terminal period is treated as an English sentence end when followed by whitespace. |
| `quoted-punctuation-en-ja` source | `“Ready?”` / `“Yes.”` | one segment | A closing quote prevents the whitespace look-ahead from recognizing `?` or `.`. |
| `quoted-punctuation-en-ja` target | `「準備はいい？」` / `「はい。」` | `「準備はいい？` / `」「はい。` / `」` | The CJK loop emits a boundary before the closing quote and strands it with the next/final segment. |

The external fixture is an unmodified copy of loomchild/segment’s `simple.srx`, a compact SRX 2.0 document written by Jarek Lipski. [`LOOMCHILD-NOTICE.md`](../../../tests/acceptance/competitive/segmentation/external/LOOMCHILD-NOTICE.md) preserves its source commit, Git blob, SHA-256, attribution, and MIT redistribution permission. It is an oracle for a future SRX implementation, never evidence of a HouseCat or competitor execution.

Reproduce the fixture-integrity check with only PowerShell/.NET XML and JSON facilities:

```powershell
& B:\housecat\.worktrees\attack-l09\tests\acceptance\competitive\segmentation\validate-fixtures.ps1
```

Recorded result on this slice: exit code `0`, stdout `segmentation fixtures: valid`. The command parses the JSON corpus, verifies every bilingual side has explicit expected and recorded boundaries, parses the SRX XML as SRX 2.0, checks the redistribution notice, and verifies the external file hash.

## Actual current paths and gaps

`crates/housecat-core/src/core/segmentation.rs` provides `SegmentationConfig` and `Segmenter::segment`. It first splits text on literal `\n\n`; then selects the CJK loop if more than 30% of characters are CJK, otherwise a character loop that recognizes `.`, `!`, and `?` only when followed by whitespace/end. Default abbreviations are a case-insensitive whole-word regex. The only `Segmenter::new` callers in the tree are its own unit tests. It has no SRX parser, rule importer, profile persistence, preview API, inline-code model, or import call site.

The core parser dispatch is `crates/housecat-core/src/parser/mod.rs:parse_file_by_format`. It returns parser-defined `ParsedFile { segments: Vec<ParsedSegment>, ... }`; `ParsedSegment` carries a string source/target, original ID, notes/context/properties, but no source range, segmentation profile, inline-code graph, or boundary provenance (`parser/common.rs`). Individual parsers choose their own units: for example `parser/script.rs` is per-line, `parser/json_i18n.rs` is per string/key, and bilingual XLIFF/SDLXLIFF parsers retain their file units. None routes through `Segmenter`.

Desktop import is `src-tauri/src/commands/file.rs:import_file`:

1. detect format and call the core parser dispatch;
2. create a new `ProjectFile`;
3. convert each existing `ParsedSegment`, in parser order, to `Segment::new` with a new UUID using `parsed_segment_to_model`;
4. bulk insert those rows.

The same file’s `reimport_file` parses again, calls `SegmentRepository::delete_segments_by_file`, and bulk-inserts new UUID rows. It therefore bypasses `Segmenter` and loses the stable segment identities and target relationships a safe resegmentation flow would need. The Tauri registration is in `src-tauri/src/main.rs`. Headless import has the same bypass: `crates/housecat-headless/src/cli/file.rs` and MCP’s import route call the core parser dispatch directly. Git import paths in `src-tauri/src/commands/git.rs` call the same desktop parse helper.

`crates/housecat-core/src/services/tm_match.rs` does provide immediate preceding/following source strings in `TmMatchQuery`/`TmContext` for 101/102 matching. It has no alignment or reference-document request, repository, provenance model, or result type. Searches find no `services/alignment.rs`, `services/reference.rs`, `parser/srx.rs`, or SRX symbol. These absences are bounded source observations, not a claim about an uninspected extension or rival.

## Proposed L00/L02 contract

L00 should freeze the preserved-document contract before a schema or adapter change. The following is a proposal, not a local model definition.

```text
SegmentationProfile {
  profile_id: UUID, revision: u64, scope: Project | File,
  source_locale: Bcp47, mode: Sentence | Paragraph,
  srx_bytes_sha256: Option<[u8; 32]>, exceptions: ordered list,
  created_by, created_at
}

SegmentationPreviewRequest {
  file_id: UUID, expected_file_revision: i64,
  expected_profile_revision: Option<u64>, profile: SegmentationProfile,
  document_fingerprint: [u8; 32]
}

Boundary { source_byte_start: u64, source_byte_end: u64,
           inline_code_ids: ordered list<StableInlineCodeId> }

SegmentationPreview { document_fingerprint, profile_revision,
                      boundaries: ordered list<Boundary>, warnings }

ApplyResegmentationRequest {
  operation: OperationEnvelope,
  file_id: UUID, expected_file_revision: i64,
  preview_fingerprint: [u8; 32], profile_revision: u64,
  explicit_target_resolution: map<ProposedUnitId, TargetResolution>
}
```

`source_byte_*` is an immutable range into the preserved source/template bytes. UI adapters can translate it to scalar/grapheme positions, but persisted source locations must not depend on a UI’s UTF-16 offsets. A boundary is invalid if it cuts an inline-code node or makes paired inline codes structurally invalid. `document_fingerprint` is calculated over the preserved source and inline-code graph, so a stale preview cannot be applied to modified source.

`ApplyResegmentationRequest` must use L02’s canonical request identity, expected revision, durable receipt, before/after history, and atomic failure semantics. Proposed typed errors are `InvalidSrx { location, reason }`, `UnsupportedSrxFeature { feature }`, `LocaleRuleMissing`, `StaleFileRevision`, `StalePreview`, `InlineCodeBoundary`, `LockedSegment`, `AmbiguousMapping`, `TargetResolutionRequired`, and `OperationAlreadyApplied { receipt }`. Invalid/unsupported SRX must be actionable and must not fall back silently to a different profile.

### Stable mapping and recoverability

The current `Segment` UUID must remain the identity for an unchanged unit: same file, source byte range, inline-code graph, and source fingerprint. Do not use a display index, normalized text, or target text as identity.

For any changed boundary, create new active unit UUIDs and durable lineage edges rather than mutating/deleting the old units:

```text
SegmentLineageEdge {
  resegmentation_operation_id, predecessor_segment_id, successor_segment_id,
  relation: Unchanged | Split { ordinal } | Join { ordinal } | SourceChanged,
  predecessor_snapshot, source_range_before, source_range_after,
  target_resolution, created_at
}
```

On a split, each successor has the old segment as a predecessor. On a join, the successor has every joined segment as a predecessor in source order. The old rows, target/status/notes/locks/revisions, and inline snapshots stay recoverable in the operation history. A target may be copied only when the mapping is exact and policy permits it; otherwise the preview requires an explicit `TargetResolution` such as retain-as-candidate, distribute-by-user, leave-empty, or cancel. It must never concatenate/slice a human target automatically. Any lock, divergent target, or non-bijective alignment must surface in the preview and require an explicit resolution or abort.

This supports L02 reconciliation: unchanged units retain IDs; changed source gets a review-needed successor with a lineage link; deleted source is recoverable rather than destroyed. The same lineage must be available to L04 so context/reuse and TM provenance do not treat a derived target as an independently confirmed translation.

## Staged integration proposal

1. **L00/L06 contract:** add preserved bytes, immutable extracted-block IDs, inline-code graph, file revision, and source-coordinate policy. Decide whether only monolingual extraction blocks are SRX-segmented; presegmented bilingual XLIFF/SDLXLIFF units should retain their imported boundaries unless a user asks for resegmentation.
2. **L09 read-only SRX/profile service:** parse and validate SRX under a declared supported subset, preserve bytes/hash/provenance, resolve BCP-47 mapping deterministically, and offer a preview against corpus fixtures. No project rows change.
3. **New-import adapter:** after a parser produces a segmentable extraction block, call the frozen service and persist boundary provenance/inline graph. Existing parser-native boundaries stay intact. Desktop, CLI, MCP, and Git import must use the same core service; no shell-specific segmentation.
4. **L02 transaction:** replace delete/reinsert reimport with reconciliation and add the atomic resegmentation operation, receipt, lineage, and restart recovery. There is no automatic resegmentation of pre-existing project files when profiles change.
5. **Alignment/reference services:** accept a source/target document pair with document fingerprints, ordered paragraph/block anchors, candidate links, confidence, algorithm/version, and provenance. Human corrections are separate durable operations and never auto-confirmed TM entries. `ReferenceLookupQuery` to L04 should return source/target excerpts, alignment IDs/confidence, document identity, locator, and provenance separately from `TmMatch`; it must not relabel context score as reference reuse.

## Acceptance cases and unresolved L00 decisions

Success cases are the five corpus categories, externally authored SRX XML validation, profile preview with no mutation, an unchanged-unit reimport retaining its UUID, a split retaining predecessor snapshots, and a join that cannot overwrite two different translated targets without an explicit resolution. Failure cases are malformed SRX, a requested locale with no rule, a stale preview, a boundary through an inline code, a locked/divergent target, and a crash/restart after the operation receipt is durable but before publication.

L00 needs to decide:

1. The canonical preserved-document/inline-code representation and whether stored coordinate ranges are byte offsets or a different immutable source-coordinate system.
2. Whether source-target language pairs share a profile or have independent profiles; this changes alignment and resegmentation semantics.
3. The permitted SRX regex dialect/subset and explicit treatment of unsupported constructs, so user-provided rules cannot vary by platform.
4. Whether existing parser-native bilingual boundaries are immutable by default (recommended) and which format families provide segmentable monolingual extraction blocks.
5. Retention/lifecycle rules for inactive predecessor segments and `SegmentLineageEdge`, including export’s treatment of a non-bijective mapping.

No alignment or reference-document implementation is present in this slice. External/native product behavior, rival behavior, and SRX runtime results remain open gates.

## L09-02 observed core-boundary repair

The L09-01 decimal entry was a source-derived mistake, not a baseline defect. A real untouched-core observation ran 'cargo test --locked -p housecat-core l09_baseline_decimal_observation -- --nocapture' and passed 1 test: 'Version 3.14 is stable. Price is 2.50.' produced 'Version 3.14 is stable.' and 'Price is 2.50.'. The existing Western loop does not split the decimal because the dot is followed by '1'. The historical 'current_core_source_derived' field remains in the corpus for provenance; 'observations.l09-02-baseline-decimal' records the correction.

L09-02 replaces the CJK-percentage branch with a scalar-safe unified boundary loop. It preserves terminal punctuation clusters and attached straight/curly/Japanese quotes or closing brackets with their preceding unit; recognizes CJK terminal punctuation in mixed text; treats an ASCII stop before CJK text as a boundary when the configured locale is Japanese, Chinese, or Korean; accepts LF and CRLF blank paragraphs; and leaves 'min_segment_length'/'max_segment_length' advisory so neither can silently discard a nonempty unit. Literal markup remains opaque string text; this implementation does not claim an inline-code graph or generic tag safety.

Observed after repair: 'cargo test --locked -p housecat-core core::segmentation -- --nocapture' passed 11 tests, including the bilingual JSON corpus, quote/bracket and repeated-punctuation cases, configured abbreviations, decimals, sparse Japanese, CRLF paragraphs, disabled/empty/astral/combining input, advisory size limits, deterministic scalar conservation, and the unchanged word/character count tests. 'git diff --check' passed. Cargo used the assigned warmed 'B:\housecat\target-replay' target and was released immediately after the terminal run.
