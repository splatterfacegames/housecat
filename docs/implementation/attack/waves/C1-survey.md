# Wave C1 — what the code actually does, surveyed 2026-09-10

Three independent read-only surveys of `integration/attack-plan` at `ed5a453`,
one per lane, each required to cite `file:line` for every claim. This is the
evidence the C1 packets were frozen against. Where it contradicts a lane
summary or STATUS.md, the code wins.

Findings are recorded whether or not a packet addresses them, so that what is
*not* being fixed stays visible.

## L04 — TM

**Confirming a segment does not write to the translation memory.**
`services/tm_write.rs:329` `confirm_to_tm_in_tx` is complete: transactional on
the caller's transaction, policy-checked (project-type destination, linked,
not read-only), idempotent on `(tm, segment, revision)`, four provenance
properties, sixteen tests. It has **no caller** — the module says so at
`tm_write.rs:49`. The real confirm path (`commands/segment.rs:100-108`) sets a
status and stops. The lane requirement *"a rejected confirmation must not
create a learned unit"* is therefore vacuously true: no confirmation creates
one. → **L04-05 item 1**.

**Two match paths.** Desktop `find_tm_matches` (`commands/tm.rs:97-131`) does
not call `services::tm_match`; it builds `TmEngine`/`TmContext` by hand with
`voice: None` and a comment admitting it (`:126-127`). CLI and MCP use the
service. Voice-aware matching is unreachable from the editor. → **L04-05 item 4**.

**`import_bilingual_to_tm` is a desktop-only private copy**
(`commands/file.rs:575-648`) that chunks inserts 500 at a time, so a mid-import
failure leaves a partial memory; `tmx_io::import_tmx` is one transaction. Its
units are built with `TranslationUnit::new`, i.e. no context, so they can never
reach 101/102. → **L04-05 item 5**.

**Silent corpus truncation.** `get_tus_for_fuzzy` (`tm_repo.rs:310`) full-scans
and `tm_engine.rs:261-263` caps at 100,000 units in memory. Above that the
corpus is **silently truncated** — no index, no prefilter, no cancellation.
The lane's 1m-unit gate is incorrect by construction on the fuzzy tier. Not
addressed by L04-05; recorded as the lane's largest correctness gap.

**Claims in CLAUDE.md that the code does not implement:** "Client TM:
quarantined from client packages, clearly marked in match results" — there is
no `TmType::Client` (a client TM is a `Project` TM with a `client_id`),
`tm_source` is `None` at every construction site so nothing is ever marked, and
no quarantine exists anywhere. "Master TM prioritized" in the match hierarchy —
no TM type is consulted in ordering. Export protection covers Master only
(`tmx_io.rs:272`, `:280`), and that half is solid: refusal precedes any
artifact, proven at `tmx_io.rs:339`.

**Other:** `record_tu_usage` is never called, so `usage_count` — used in the
`ORDER BY` of both retrieval queries — is dead (→ L04-05 item 6). A 102% match
with a different preceding context is unreachable, because the SQL prefilter
requires a `context_prev_hash` match. `context_next` is never hashed. TMX
inline markup (`bpt`/`ept`/`ph`/`it`/`sub`) is silently flattened. MCP has no
TM CRUD but `list`; `tm add-segment` is CLI-only; desktop `create_tm` maps any
unknown type string to **Master** while the CLI maps it to **Project**.

Genuinely met: the 100,001-unit TMX round trip (proven in core *and* through
MCP with an independent `quick_xml` event count), the versioned
`x-housecat:unit-v1` property carrying context/voice/provenance, strict TMX
envelope validation, and atomic staged publication.

## L05 — terminology

**Three implementations of "does this term appear in this text", disagreeing.**

1. `core/terminology.rs` — the accepted recognizer. NFC + default full case
   fold, grapheme-atom projection, UniDic token boundaries for Japanese,
   synonyms and forbidden forms participating, spans in original UTF-8 bytes.
   14 tests plus an executed 18-case golden fixture. **Reached by QA alone.**
2. `models/glossary.rs:125` `matches_in` — `source_term` only, **synonyms
   ignored entirely**, `to_lowercase()` with no NFC, alphanumeric adjacency
   with no Japanese awareness. Its own test at `:342` asserts `猫` does *not*
   match `猫です` — precisely what the recognizer was built to fix. This is
   what `find_matching_terms`, `glossary match` and `glossary_match` all run.
3. `src/lib/glossaryMatching.ts:7` — a third implementation, `toLocaleLowerCase()`
   over UTF-16 indices, agreeing with neither.

→ **L05-03**, the whole packet.

**The data model is a flat pair, not a concept model.** A glossary pins one
`source_lang`/`target_lang` (`schema.rs:111-112`); an entry pins one
`source_term`/`target_term` (`:130-131`). Synonyms and forbidden terms are JSON
blobs that cannot carry per-term status, definition or provenance. A third
language means a second, unrelated glossary. Not addressed by L05-03.

**TBX is a stub with no caller.** `parser/tbx.rs` takes the first two terms
**positionally** as source/target (`:93-102`), ignoring language, synonyms,
status, POS and subject; the writer returns `Unsupported` (`:146`).
`TbxParser` is never invoked outside its own unit test. No CSV or spreadsheet
exchange exists. The three-language concept fixture
`recognition-concepts.tbx` is never parsed by any test. Not addressed by L05-03.

**Status is inert beyond exclusion.** Only `Approved` is ever recognized;
`Pending`/`Deprecated`/`Forbidden` have no workflow, no reviewer, no history.
`project_glossary_links` is written by nothing outside archive restore — QA
reads `settings.glossary_ids` instead, so there are two independent selection
mechanisms. The add-term dialog cannot set status, synonyms, forbidden terms,
POS or case sensitivity.

**Dependency decisions are settled but not fully discharged.** Lindera 6.0.0 +
embedded UniDic 2.1.2 is a real pin (`Cargo.toml:41`) used *only* for Japanese
token-boundary alignment — explicitly **not** lemma or inflection matching.
`icu_segmenter` was evaluated and rejected (it splits `黒猫`, which would
falsely admit a standalone `猫`). Left open in the decision records and still
unevidenced: the UniDic NOTICE in distribution materials, the offline-build
provisioning step, and the workspace MSRV reconciliation.

## L03 — QA

**QA is not presence-aware.** `check_empty_target` (`qa_engine.rs:419`) decides
on `target.trim().is_empty()`, so a deliberately-empty target `("",1)` produces
the same blocking **Error "Translation is empty"** as a never-translated one
`("",0)`. The pair is loaded and strictly validated by `row_to_segment`, and
then ignored. The only `target_present` references in the entire QA tree are
two test helpers that write `seg.target_present = !target.is_empty()` — which
cannot express the case under test. This is the invariant Wave B spent itself
establishing. → **L03-04 item 1**.

**Three reachable panics** in the terminology issue projection
(`qa_engine.rs:211`, `:248`, `:257`) against a match gate that says "no panic".
→ **item 2**.

**Four cited latent defects.** `capitalization` emits a fixed `0..1` byte span
(`:994`) — mid-scalar for any multibyte cased initial. `leading_trailing_spaces`
compares whitespace **byte counts** (`:455-458`), so one ideographic space
against one ASCII space is a false positive for every Japanese target. Number
normalization strips both `,` and `.` (`:891`), conflating `1.5` with `15`.
The inconsistency check groups by lowercased source alone (`:299-302`), so two
characters who legitimately say the same line differently are reported as
inconsistent — the voice model exists precisely to distinguish them.
→ **items 3-6**.

**Fifteen of the 26 rules have no test at all**, and neither RTL nor ICU
plural/select is seeded anywhere despite both being named in the match gate.
→ **items 7-8**.

**Absent entirely, and not in this packet:** any spelling or grammar engine —
no hunspell, no LanguageTool, nothing. `QaCategory::Spelling` and
`ProjectSettings.spellcheck_enabled` are inert placeholders read by nothing;
the only real spellcheck is the browser's own on the target textarea. No
cancellation anywhere. No rule-version on any result. `block_on_error` /
`block_on_warning` are read by nothing, so no QA finding gates any status
transition. Issue overrides live in a module-level in-memory `Map` in
`QAPanel.tsx:20`, lost on reload, with no user, timestamp or persistence —
against a match gate requiring overrides be "attributed and auditable". No
false-positive measurement of any kind: the competitive fixture file
`qa-cases.json` holds two hand-written scenarios and is wired to no runner.

Genuinely met: the reported UTF-8 slicing failure is fixed and covered by four
Unicode tests; terminology rules run against a real validated glossary snapshot
with ICU-canonical locales; enabled/disabled gating works and is tested;
project and file scope rejection is enforced hard; and all three adapters
return structurally identical findings.

## The pattern across all three lanes

Each lane has a correct, well-tested core component that no user can reach:
`confirm_to_tm_in_tx` with sixteen tests and no caller, the terminology
recognizer with an executed golden fixture and one consumer, presence-aware
segment rows feeding a presence-blind QA engine. The work of C1 is mostly not
writing new engines. It is connecting the ones that already exist, and
deleting the naive copies that got wired up in their place.
