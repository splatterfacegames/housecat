# L05 terminology recognition contract v1 (proposal for L00 approval)

Status: preparation only. This document freezes no production API and contains no claim of a native HouseCat or rival-product run. It was prepared at `e661f82e9ada9f43cbd478e4f362dfc41131b91d`; the packet blob is `8bdaf9e2db6efa5f54d0de2a625f1ead617feb97`.

## Scope and acceptance fixtures

The proposed fixture corpus is [recognition-v1.json](../../../tests/acceptance/competitive/terminology/recognition-v1.json) and [recognition-concepts.tbx](../../../tests/acceptance/competitive/terminology/recognition-concepts.tbx). It is synthetic, and its provenance labels distinguish it from native and rival runs. It covers canonical and source-synonym triggers, preferred and admitted target forms, explicit forbidden forms, irrelevant source, longer-word and case rejection, Japanese lexical boundaries, and a decomposed combining-mark span.

The intended rule is deliberately asymmetric:

| Stored field | Recognition effect |
| --- | --- |
| `source_term` | Canonical source trigger. |
| `source_synonyms` | Additional source triggers for the same entry. |
| `target_term` | Preferred target form and insertion/QA suggestion. |
| `target_synonyms` | Admitted target forms. They satisfy missing-terminology QA but are never forbidden merely by being alternates. |
| `forbidden_terms` | The only target forms that cause forbidden-terminology QA. |
| `case_sensitive` | Applies to every source trigger and every target form in the entry. |
| `exact_match` | `true` uses the locale/script boundary policy; `false` preserves the existing substring behavior. |

An entry-specific QA finding requires an active source trigger. A global blocklist that can report a forbidden word with no source trigger is a different future rule category, not a side effect of this one. If source text triggers an entry and its target has a forbidden form but no preferred/admitted form, emit both `missing_terminology` and `forbidden_terminology`; this is the existing Wordfast scenario's required outcome.

## Actual entry map and current behavior

| Layer | Actual path and symbol | Current behavior / gap |
| --- | --- | --- |
| Native model | `crates/housecat-core/src/models/glossary.rs`, `GlossaryEntry`, `matches_in`, `check_forbidden` | Persists canonical/source synonym/target synonym/forbidden fields and booleans. `matches_in` only searches `source_term`; `check_forbidden` lowercases and does unconstrained substring search. Its `TermMatch.start/end` are undocumented `usize` offsets. |
| Native repository | `crates/housecat-core/src/db/glossary_repo.rs`, `GlossaryRepository::find_matching_entries` | Loads approved rows and filters with `entry.matches_in`, returning only entries rather than the actual source spans or source form. |
| Desktop command | `src-tauri/src/commands/glossary.rs`, `find_matching_terms` | Passes text and glossary IDs to that entry-only repository call. |
| Frontend adapter | `src/lib/api.ts`, `glossaryApi.findMatchingTerms` | Invokes `find_matching_terms` and returns entries, so it cannot transfer native spans or matched synonym identity. |
| Highlighting | `src/hooks/useGlossaryHighlight.ts`, `useGlossaryHighlight`; `src/components/editor/SegmentRow.tsx`; `src/components/editor/GlossaryHighlighter.tsx`, `findTermMatches` | `SegmentRow` passes glossary entries to `SourceText`, which independently rescans only `entry.source_term` with JS UTF-16 indices. It has a different case and boundary implementation from Rust and never sees a source synonym hit. `SourcePanel.tsx` currently renders `TagRenderer` directly. |
| Target suggestion | `src/components/editor/AutoComplete.tsx` | Independently fetches the same entry-only response and constructs glossary suggestions from `target_term`; it has no matched form/span identity. |
| QA | `crates/housecat-core/src/core/qa_engine.rs`, `QaEngine::check_rule`; `src-tauri/src/commands/qa.rs`, `run_qa_check`/`run_batch_qa`; `crates/housecat-headless/src/cli/qa.rs` | Both terminology rule IDs explicitly return `None`; desktop and headless construct `QaEngine` without glossary context. |
| QA span wire shape | `crates/housecat-core/src/models/qa.rs`, `TextSpan` / `QaIssue`; `src/types/qa.ts` | The existing JSON shape is `{start: usize, end: usize}` under nullable `source_span`/`target_span`, but neither file states its unit. This contract makes native units UTF-8 bytes. |
| TBX projection | `crates/housecat-core/src/parser/common.rs`, `ParsedTermbase`/`ParsedTermEntry`; `crates/housecat-core/src/parser/tbx.rs`, `TbxParser` | The model only has one source/target pair plus POS/definition/subject/notes. The parser takes the first two encountered terms, does not retain synonym/status/concept/language-selection semantics, has no observed import command caller, and its writer returns `Unsupported`. The TBX fixture is therefore a future concept-preservation oracle, not a passing parser claim. |

Rust calls the flag `exact_match`, while the frontend type calls it `match_type` (`exact` or `contains`). `src/lib/api.ts` already maps those names at the IPC boundary. The proposed recognition wire must retain that mapping and add a contract test; it does not add schema fields.

## Proposed core API

Business logic belongs in `housecat-core`, with adapters obtaining a versioned glossary snapshot from L05's repository/service. The core recognizer must be the only matcher used by desktop highlighting, target suggestion, QA, CLI, and MCP.

```rust
pub struct TerminologyRecognitionRequest<'a> {
    pub source: &'a str,
    pub target: Option<&'a str>,
    pub source_locale: &'a str,
    pub target_locale: &'a str,
    pub entries: &'a [GlossaryEntry], // ordered snapshot; approved entries only
}

pub struct TerminologyRecognition {
    pub source_hits: Vec<SourceTermHit>,
    pub target_hits: Vec<TargetTermHit>,
}

pub struct SourceTermHit {
    pub entry_id: Uuid,
    pub source_form: SourceForm, // Canonical | Synonym { index }
    pub matched_text: String,
    pub source_span: TextSpan,
}

pub struct TargetTermHit {
    pub entry_id: Uuid,
    pub target_form: TargetForm, // Preferred | AdmittedSynonym { index } | Forbidden { index }
    pub matched_text: String,
    pub target_span: TextSpan,
}
```

`TextSpan { start, end }` is half-open UTF-8 byte offsets into the original source or target. It must start/end on Unicode scalar boundaries, satisfy `start <= end <= text.len()`, and is never an index into normalized or lowercased temporary text. The React adapter derives UTF-16 offsets by counting `encode_utf16()` units in the original prefix; it must reject an invalid byte boundary rather than cast it. The fixture records both representations, including Japanese and the decomposed `Café` input.

The core returns every valid occurrence, sorted by start offset, descending matched-form byte length, then stable `entry_id`/form order. Rendering may select non-overlapping source hits using that order; QA must evaluate the complete set. Empty canonical terms, empty synonym/target/forbidden values, invalid locale identifiers, and impossible input-span mappings return a typed recognition error (`EmptyTerm`, `InvalidLocale`, `InvalidSpanBoundary`) before a caller publishes a partial result. The write/import path needs a separate L05 validation decision for legacy malformed rows.

Comparison normalizes both sides to NFC and applies case folding only when `case_sensitive == false`; it maps the normalized candidate back to an original byte span before emitting. `exact_match == false` intentionally remains substring matching, as approved by L00. `exact_match == true` uses the locale/script policy below for source and target forms alike.

## Boundary policy requiring L00 approval

The current Rust and frontend matchers treat every Unicode letter/number/underscore as a word constituent. That rejects `猫` in `猫です` because the following Hiragana is a Unicode letter, while the existing Rust test already rejects the `猫` inside `黒猫`. Neither result is an adequate generic Japanese rule.

Proposed `BoundaryPolicy::LocaleLexicalV1`:

1. For Latin, Cyrillic, Greek, and digit/underscore identifiers, require no adjacent Unicode letter, number, or underscore; `border` therefore does not match `borderland`.
2. For `ja`, use the same offline lexical segmentation implementation in Rust and every adapter: a hit is exact only when its span is a whole Japanese lexical token. The fixtures require `猫` to match `猫です` and reject the `猫` within `黒猫`.
3. Do not substitute browser `Intl.Segmenter` for native behavior. L00 must select or approve the on-device tokenizer/lexicon and its version, then L05/L03 add cross-adapter tests. Until then, Japanese matching is a defined implementation gate, not a claim of linguistic parity.

This policy is intentionally narrower than morphology/inflection support. Regex or word-part matching is not silently inferred from `exact_match=false`; it requires a separately typed, previewable configuration and malformed-pattern error contract.

## QA projection and wire compatibility

L03 can project recognition into the current `QaIssue` shape as follows:

| Condition after a source hit | Rule ID | `source_span` | `target_span` | Suggestion |
| --- | --- | --- | --- | --- |
| No preferred or admitted target form | `missing_terminology` | Trigger span | `None` | `target_term` |
| Explicit forbidden target form | `forbidden_terminology` | Trigger span | Forbidden-form span | `target_term` |
| Preferred or admitted target form and no forbidden form | none | — | — | — |

For durable identity and UI wording, L00/L03 should add an optional, backward-compatible `TerminologyIssueDetail` to `QaIssue`: `entry_id`, source-form discriminator, target-form discriminator, preferred target, and glossary snapshot/version. Existing `QaIssue` fields alone cannot tell a client which term or resource version produced an otherwise identical message. This addendum is a shared-model change owned by L00, not an L05 edit.

Desktop, CLI, and MCP must pass the same selected glossary snapshot and locale pair into recognition. QA only executes a terminology rule when that rule is enabled. Highlighting uses `source_hits`; suggestions use source hits and each entry's preferred target; QA uses source and target hits. No caller may re-match text locally.

## TBX concept implications

The TBX fixture represents one concept across English, Japanese, and French. It distinguishes the English source synonym, Japanese admitted synonym, and Japanese forbidden form. Current `ParsedTermEntry` cannot represent that information, and current `TbxParser` may turn two English terms into a false en→en pair because it chooses positional terms. L00 should keep this recognition work schema-free and route future concept/schema/parser changes through its preserved-resource contract. Unsupported language variants and term-note metadata must be reported, not silently discarded.

## Staged implementation after approval

1. L00 freezes the request/result/error types, locale/tokenizer selection, snapshot identity, and optional QA issue detail with L03/L05.
2. L05 adds the pure core recognizer and public golden-fixture tests, then changes `find_matching_terms` to return recognition results rather than entry-only matches.
3. L00 owns IPC registration and TypeScript wire mapping. The frontend deletes its independent scanner and converts byte spans to UTF-16 once before rendering.
4. L03 injects the selected snapshot into both segment and batch QA, projects the exact two terminology rule outcomes, and exercises desktop/headless parity.
5. L05 verifies TBX import/export against a separately approved resource-concept contract; it does not claim this fixture currently parses losslessly.

## Independent fixture validation

From the worktree root, these standard-library checks validate fixture syntax only. They are not native or rival runs.

```powershell
python -X utf8 -c "import json, pathlib; p=pathlib.Path(r'tests/acceptance/competitive/terminology/recognition-v1.json'); d=json.loads(p.read_text(encoding='utf-8')); assert d['fixture_version']=='1.0' and len(d['cases']) == 11; print(len(d['cases']))"
python -c "import xml.etree.ElementTree as E; E.parse(r'tests/acceptance/competitive/terminology/recognition-concepts.tbx'); print('well-formed')"
git diff --check
```

Expected exit code is zero; expected output is `11` and `well-formed` for the first two commands. Remaining external gates are the L00 boundary/tokenizer decision and actual rival/native acceptance runs.
