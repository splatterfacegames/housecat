# L05 terminology recognition contract v1 (proposal for L00 approval)

Status: preparation only. This document freezes no production API and contains no claim of a native HouseCat or rival-product run. It was prepared at `e661f82e9ada9f43cbd478e4f362dfc41131b91d`; the packet blob is `8bdaf9e2db6efa5f54d0de2a625f1ead617feb97`.

## Scope and acceptance fixtures

The proposed fixture corpus is [recognition-v1.json](../../../tests/acceptance/competitive/terminology/recognition-v1.json) and [recognition-concepts.tbx](../../../tests/acceptance/competitive/terminology/recognition-concepts.tbx). It is synthetic, and its provenance labels distinguish it from native and rival runs. Version 1.1 adds full-case-fold expansions, dotted-I behavior, reordered/combined marks, Japanese multi-token spans, and Latin identifiers adjacent to Japanese text.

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

## Proposed comparison and projection implementation

`to_lowercase()` is insufficient: it cannot represent full folding expansions such as `ß` → `ss`. The maintained candidate evaluated here is exactly `icu_casemap = "=2.3.0"` with compiled data and `icu_normalizer = "=2.3.0"` with `default-features = false, features = ["compiled_data"]`. Both publish Rust 1.88 and Unicode-3.0 licenses. ICU4X's primary [`CaseMapper::fold_string`](https://docs.rs/icu_casemap/2.3.0/icu_casemap/struct.CaseMapperBorrowed.html#method.fold_string) API is explicitly locale-independent and context-insensitive; `CaseMapper::new().fold_string` is therefore the **default** full-fold operation. Do not call `fold_turkic_string`: its separate Turkic mapping is not the default folding profile. [`ComposingNormalizer::new_nfc`](https://docs.rs/icu_normalizer/2.3.0/icu_normalizer/struct.ComposingNormalizer.html#method.new_nfc) supplies compiled NFC data.

The isolated `B:\housecat\artifacts\attack\l05-terms-algorithm` prototype pins those versions and successfully called these APIs. Its lockfile SHA-256 is `3acf582f344f778dda722f7c6564bd46c955785e62418adb51e4c1dfba3a9752`. It observed `e U+0301` → `é`, `a U+0315 U+0300` → `à U+0315`, `ß` → `ss`, and `U+0130` → `i U+0307`; the added synthetic fixtures make each result a future core test. This is API and fixture evidence, not a dependency adoption.

The proposed typed internal surface is:

```rust
pub const COMPARISON_PROFILE_ID: &str = "nfc-default-full-fold-v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GlossarySnapshotId(pub Uuid);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TermField {
    SourceTerm,
    SourceSynonym { index: usize },
    TargetTerm,
    TargetSynonym { index: usize },
    ForbiddenTerm { index: usize },
}

pub struct ComparisonText {
    pub bytes: String,                    // NFC then default full-fold output
    pub atoms: Vec<ProjectionAtom>,       // sorted and contiguous in bytes
}

pub struct ProjectionAtom {
    pub comparison: Range<usize>,         // half-open bytes in ComparisonText::bytes
    pub original: TextSpan,               // half-open bytes in the unmodified input
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecognitionError {
    EmptyTerm { entry_id: Uuid, field: TermField },
    InvalidLocale { locale: String },
    InvalidProjection { original: TextSpan },
    MatchSplitsProjectionAtom { comparison: Range<usize> },
    JapaneseTokenizerUnavailable { provenance: JaDictionaryProvenance, cause: String },
    JapaneseTokenization { provenance: JaDictionaryProvenance, cause: String },
    SnapshotProfileMismatch { snapshot: GlossarySnapshotId, expected: &'static str, actual: String },
}

pub struct GlossarySnapshot {
    pub id: GlossarySnapshotId,
    pub revision: u64,
    pub comparison_profile: String,
    pub entries: Arc<[GlossaryEntry]>,
}

pub struct TerminologyRecognizer {
    pub snapshot: Arc<GlossarySnapshot>,
    // NFC/full-fold implementation and a Japanese tokenizer are private;
    // callers receive only TerminologyRecognition or RecognitionError.
}
```

`ComparisonText` is built from original extended-grapheme atoms, retaining each atom's original UTF-8 start/end before NFC and full folding it. Every produced comparison byte maps to that atom's whole original span. A candidate is valid only when its comparison start and end are atom endpoints. This prevents a literal `s` match from landing inside `ß`'s `ss` expansion, or an `i` match from landing inside `U+0130`'s `i U+0307` expansion. On a reorder/composition, the emitted span is the minimal contiguous original span covering all contributing scalars; it may therefore include a reordered combining mark rather than inventing a non-contiguous wire span. A term and an input are prepared through the same pipeline, and matching uses only atom-aligned occurrences.

The prototype used `unicode-segmentation 1.12.0` only to exercise the atom idea. Before implementation, L00 must select and pin the production grapheme segmenter and add a property test that atomwise output equals whole-string `NFC → default-full-fold` for the supported Unicode version. This document does **not** claim that per-grapheme normalization is universally equivalent before that test passes. An inability to create a one-to-one projection is `InvalidProjection`, never a guessed scalar or UTF-16 offset.

## Exact boundaries after projection

Japanese exact terms are tokenized from the **original** source/target text before comparison. A Japanese phrase is valid when the projected original span starts at one UniDic token start and ends at a later token end; internal boundaries may cross consecutive tokens. Thus `犬です` matches the two-token original span `[0, 9)` in `犬です。`, while `猫` still cannot match inside the single `黒猫` token. The tokenizer does not create or consume comparison offsets.

For an exact form containing Latin letters, `LatinIdentifierBoundaryV1` runs on the original adjacent atoms rather than Lindera output. It rejects an adjacent underscore, decimal digit, or a scalar whose script extensions include Latin; it accepts adjacent Japanese script. Consequently `API` hits at `[3, 6)` in `猫APIを使う。`, but does not hit inside `猫APIsを使う。`. The production classifier must use pinned Unicode script data and treat a combining-mark atom as indivisible, so a match cannot end inside an accented Latin grapheme. This policy is intentionally separate from the Japanese lexer, avoiding the observed UniDic `A` / `P` / `I` artifact.

For a form with no Latin letters and a non-`ja` locale, retain the existing Unicode letter/number/underscore exact-boundary rule, evaluated on original atoms. `exact_match = false` bypasses boundary checks but still requires atom-aligned output matches so its reported original span is unambiguous.

## Japanese tokenizer initialization and provenance

If L00 accepts UniDic, one process-wide cache may lazily load one immutable embedded `Segmenter` and share it by `Arc`; each request remains bound to its passed immutable `GlossarySnapshot`. The cache must retain both success and failure rather than retrying a deterministic embedded-data failure per keystroke:

```rust
static JA_UNIDIC: OnceLock<Result<Arc<JapaneseTokenizer>, RecognitionError>> = OnceLock::new();

fn japanese_tokenizer() -> Result<Arc<JapaneseTokenizer>, RecognitionError> {
    JA_UNIDIC
        .get_or_init(|| JapaneseTokenizer::embedded_unidic(Mode::Normal).map(Arc::new))
        .clone()
}
```

`JapaneseTokenizer::embedded_unidic` is proposed HouseCat code, not an asserted Lindera API. It wraps the experimentally verified `load_dictionary("embedded://unidic")` and `Segmenter::new(Mode::Normal, dictionary, None)` calls and converts every load/segment failure to the typed errors above. A request needing Japanese exact matching returns that error without partial Japanese results; requests that do not need it do not initialize the cache. Snapshot identity plus `COMPARISON_PROFILE_ID` and dictionary provenance must be carried through highlight, suggestions, QA, CLI, and MCP so one snapshot cannot silently receive a different recognition profile.

```rust
pub struct JaDictionaryProvenance {
    pub tokenizer: &'static str,          // "lindera"
    pub tokenizer_version: &'static str,  // "6.0.0"
    pub mode: &'static str,               // "normal"
    pub dictionary: &'static str,         // "unidic-mecab-2.1.2"
    pub archive_sha256: &'static str,
    pub dictionary_format: u32,           // 2 in Lindera 6.0.0
}
```

The prototype's archive SHA-256 is `24ac75fe4e44d973b55e65847c35fa4aec2db7a41a07b49ca125146db9fc1189` (140,515,741 bytes); its Lindera build script also verifies MD5 `f4502a563e1da44747f61dcd2b269e35`. The primary [Lindera asset source](https://github.com/lindera/lindera/blob/682450257821200a567eaf472145ebecd442ec34/lindera-dictionary/src/assets.rs) supports `LINDERA_BUILD_DICTIONARY_CACHE_DIR`: seed `<cache>/6.0.0-fmt2/unidic-mecab-2.1.2.tar.gz`, verify the SHA-256 before build, retain the locked Cargo source cache, and run Cargo offline. Its existing MD5 check then accepts the already-present archive without downloading it. The release procedure must also record hashes of the generated embedded dictionary files; do not treat upstream MD5 alone as sufficient provenance.

The requested feature experiment **does not eliminate mmap**. With `lindera = { version = "=6.0.0", default-features = false, features = ["embed-unidic"] }`, `cargo tree -e features -i memmap2` still reached `lindera-dictionary/default -> mmap` through `lindera-unidic`'s ordinary `lindera-dictionary` dependency. The embedded loader itself uses `include_bytes!`, but the resolved dependency graph contains mmap support; L00 must accept that fact or select/fork a different packaging approach. The isolated release executable with ICU4X and that feature set measured 200,103,424 bytes, not a HouseCat package delta.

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
python -X utf8 -c "import json, pathlib; p=pathlib.Path(r'tests/acceptance/competitive/terminology/recognition-v1.json'); d=json.loads(p.read_text(encoding='utf-8')); assert d['fixture_version']=='1.1' and len(d['cases']) == 18; print(len(d['cases']))"
python -c "import xml.etree.ElementTree as E; E.parse(r'tests/acceptance/competitive/terminology/recognition-concepts.tbx'); print('well-formed')"
git diff --check
```

Expected exit code is zero; expected output is `18` and `well-formed` for the first two commands. Remaining external gates are the L00 boundary/tokenizer decision, projection conformance property test, and actual rival/native acceptance runs.
