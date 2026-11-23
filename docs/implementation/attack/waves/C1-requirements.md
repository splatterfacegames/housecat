# Wave C1 requirement digest
The 120 source requirements routed to L03, L04 and L05, quoted from
`docs/competitive/requirements.csv` with the routing proposal's lane. This is
a reading aid for the C1 packets: the CSV remains the authority, and a
routing proposal is not coordinator acceptance. `current result` is the
ledger's own recorded state, not an observation made here.

## L03 — QA correctness and offline language checks (31 requirements)

### cafetran-cap-11 — cafetran
- **User job:** QA and correction
- **Source wording:** QA and correction | QA filters affected segments; tag checks and downloadable spelling dictionaries are documented. [QA](https://cafetran.freshdesk.com/support/solutions/articles/6000112731-check-errors). | **Implemented checks; spelling parity unverified.** `crates/housecat-core/src/core/qa_engine.rs:162` dispatches checks for tags, placeholders, numbers, spacing, punctuation, length and more; batch processing at `:50`. Native dictionary-backed spellcheck was not established by that engine. Quality, false positives, and efficient error correction need runtime review.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-cap-2 — crowdin
- **User job:** Plural editing and ICU
- **Source wording:** Plural editing and ICU | The editor presents target-language plural variants using CLDR rules. ICU has documented syntax and QA validation. [Editor plural forms](https://support.crowdin.com/online-editor/#plural-forms), [ICU syntax](https://support.crowdin.com/icu-message-syntax/) | **Partial, material export risk.** PO plural source and existing targets are stored in properties (`crates/housecat-core/src/parser/po.rs:187`), while the editable segment target is a single string (`:215`). Export prefers existing `msgstr_N` properties (`:463`), so editing the ordinary target does not necessarily change an imported plural form. No plural-form editor was found. The MessageFormat QA implementation recognizes numeric Java placeholders (`crates/housecat-core/src/core/qa_engine.rs:532`), not a complete nested ICU AST.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-cap-9 — crowdin
- **User job:** QA checks and blocking policy
- **Source wording:** QA checks and blocking policy | Crowdin checks placeholders, tags, length, numbers, terminology and syntax; configurable errors block saving while warnings permit an override. ICU syntax checks include missing `other` and structural mismatch. [QA settings](https://support.crowdin.com/project-settings/qa-checks/) | **Partial.** Rule dispatch covers useful mechanical checks (`crates/housecat-core/src/core/qa_engine.rs:163`); tests exist at `:1099`. Terminology rules explicitly return `None` pending glossary context (`:188`). The ordinary target-update command does not call QA (`src-tauri/src/commands/segment.rs:44`). Thus mechanical QA exists, but terminology enforcement and consistent save/approval gating are not established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-2-1 — crowdin
- **User job:** Acceptance scenario 2
- **Source wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`.
- **Match criterion:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-2-3 — crowdin
- **User job:** Acceptance scenario 2
- **Source wording:** All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated.
- **Match criterion:** All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-2-4 — crowdin
- **User job:** Acceptance scenario 2
- **Source wording:** Omit `other`, break a brace and change a placeholder: errors must identify the affected branch.
- **Match criterion:** Omit `other`, break a brace and change a placeholder: errors must identify the affected branch.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-5-1 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism.
- **Match criterion:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-cap-5 — memoq
- **User job:** Automated QA and delivery control
- **Source wording:** Automated QA and delivery control | Desktop QA produces a browsable report; project managers can separate reports by translator. [Run QA](https://docs.memoq.com/current/en/Workspace/run-qa.html). Translation export is blocked for document errors. [Export](https://docs.memoq.com/current/en/Workspace/project-home-translations-tpro.html) | `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, placeholder, number, length and other checks; `:50` adds batch consistency. `src-tauri/src/commands/qa.rs:32` calls this engine. `commands/file.rs:461` exports without QA invocation. | **Partial**: real checks, but no equivalent delivery gate in the inspected export route. No glossary repository input appears in this batch QA path.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-cap-6 — memoq
- **User job:** Reviewer revisions and LQA
- **Source wording:** Reviewer revisions and LQA | Desktop supports attributed tracked edits, rejection with an LQA model, and certain exports containing markup. [Grid](https://docs.memoq.com/current/en/Workspace/the-grid.html) | `crates/housecat-core/src/db/revision_repo.rs:49` stores segment snapshots; `src/components/editor/SegmentHistoryPanel.tsx:380` compares revisions and `:509` restores one. Source search found no LQA or tracked-change acceptance workflow. | **Partial**: history/diff/restore exists; per-edit accept/reject and scored LQA are **missing in inspected surfaces**.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-3-1 — memoq
- **User job:** Acceptance scenario 3
- **Source wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences.
- **Match criterion:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-cap-6 — omegat
- **User job:** Offline spelling
- **Source wording:** Offline spelling | Built-in spellchecking with installable language dictionaries, custom dictionary location and correction/ignore/learn actions. [Spellchecker preferences](https://omegat.sourceforge.io/manual-standard/en/chapter.dialogs.preferences.html) | **Partial / platform behavior unverified.** `src/components/editor/TargetEditor.tsx:454` sets `spellCheck={true}`. No Hunspell integration or explicit target-language dictionary control was found in the inspected source. | Browser/webview spelling is not equivalent to a predictable offline language-specific CAT spellchecker.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-3-6 — omegat
- **User job:** Acceptance scenario 3
- **Source wording:** Toggle paragraph mode and check stable reconstruction on export.
- **Match criterion:** Toggle paragraph mode and check stable reconstruction on export.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-4-1 — omegat
- **User job:** Acceptance scenario 4
- **Source wording:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales.
- **Match criterion:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-4-2 — omegat
- **User job:** Acceptance scenario 4
- **Source wording:** Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries.
- **Match criterion:** Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-cap-6 — phrase
- **User job:** Mechanical QA and delivery gates
- **Source wording:** Mechanical QA and delivery gates | Instant/manual QA, terminology and spelling checks, custom source/target regex checks; mandatory QA can block completion, and instant QA issues prevent TM saving until resolved. [QA](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS) | **Partial.** Real numbers/placeholders/tags and batch consistency checks at `crates/housecat-core/src/core/qa_engine.rs:162` and `:50`; tests at `:1099` through `:1135`. But missing/forbidden terminology IDs return `None` at `:188`, and unknown/custom IDs fall through at `:190`. `QaProfile` has blocking fields at `crates/housecat-core/src/models/qa.rs:16`, while `src-tauri/src/commands/segment.rs:66` directly confirms to Reviewed and `src/stores/editorStore.ts:428` calls it without QA gating. A profile field is not enforcement.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-1-6 — phrase
- **User job:** Acceptance scenario 1
- **Source wording:** Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).
- **Match criterion:** Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-5-6 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)
- **Match criterion:** Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-cap-5 — smartcat
- **User job:** Blocking review on QA
- **Source wording:** Blocking review on QA | Project policy distinguishes mandatory correction from warnings. [QA guide](https://help.smartcat.com/quality-assurance/) | **Missing in confirmation path:** `src-tauri/src/commands/segment.rs:66` does not invoke QA before marking Reviewed; `src/stores/editorStore.ts:867` confirms segments in a loop. QA result display is insufficient evidence of a release gate.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-5-5 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** Also reopen a supported XLIFF deliverable to check inline tags and states.
- **Match criterion:** Also reopen a supported XLIFF deliverable to check inline tags and states.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-cap-2 — swordfish
- **User job:** XML inline tags and QA
- **Source wording:** XML inline tags and QA | Has project-wide inline-tag validation with a list of affected segments. [Tag QA](https://maxprograms.com/manuals/swordfish/en/checkTags.html) | **Partial:** `parser/xliff.rs:119` reconstructs selected 1.2 inline tags, but `:406` and `:418` serialize source/target as XML text, escaping embedded markup. `core/qa_engine.rs:368` checks missing tags by regex and string membership. Paths in this row have prefix `crates/housecat-core/src/`. | Tag-like strings surviving reparse are not proof that the returned document still contains actual inline elements. QA is not schema-aware validation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-1-2 — trados
- **User job:** Acceptance scenario 1
- **Source wording:** Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt.
- **Match criterion:** Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-cap-8 — transit
- **User job:** Review and QA
- **Source wording:** Review and QA | STAR documents desktop review mode, comments, segment history and synchronized error overview. [STAR-authored product profile](https://tam.proz.com/STAR) | **Partial.** Segment notes/status exist (`crates/housecat-core/src/db/segment_repo.rs:291`, `:301`), revision history/diffs have commands (`src-tauri/src/commands/revision.rs:53`, `:86`), and batch QA checks consistency (`crates/housecat-core/src/core/qa_engine.rs:50`). Dedicated review roles, acceptance gates and portable review handback are **unverified**. Generic QA explicitly leaves terminology rules to another context (`qa_engine.rs:188`); do not assume this batch path runs them.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-5-3 — transit
- **User job:** Acceptance scenario 5
- **Source wording:** Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running.
- **Match criterion:** Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### weblate-cap-7 — weblate
- **User job:** Software-specific QA
- **Source wording:** Software-specific QA | ICU MessageFormat validation checks syntax and placeholder compatibility; it is flag-driven and automatically enabled for ARB/Format.JS. [Checks](https://docs.weblate.org/en/latest/user/checks.html#icu-messageformat) | **Partial.** `crates/housecat-core/src/core/qa_engine.rs:173` dispatches generic, printf, and MessageFormat checks; `:475` handles printf tokens. The MessageFormat matcher at `:534` is a numeric-placeholder regular expression, not an ICU parser for nested plural/select expressions. Generic matching at `:25` cannot establish valid ICU grammar. Existing placeholder test `:1135` is useful but does not establish ICU support.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### weblate-scenario-2-1 — weblate
- **User job:** Acceptance scenario 2
- **Source wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array.
- **Match criterion:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### weblate-scenario-5-6 — weblate
- **User job:** Acceptance scenario 5
- **Source wording:** ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences.
- **Match criterion:** ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-2 — wordfast
- **User job:** Transcheck structural QA
- **Source wording:** Transcheck structural QA | Transcheck advertises numbers, punctuation and placeable checks. [Product](https://www.wordfast.com/products/wordfast_pro) | **Implemented, parity unverified.** `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, placeholder, number, punctuation, length and other rules; `:50` adds batch inconsistencies. `src-tauri/src/commands/qa.rs:32` runs project-wide QA. Inspected unit cases begin at `qa_engine.rs:1102`; not executed.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-4 — wordfast
- **User job:** Spelling, live QA and reports
- **Source wording:** Spelling, live QA and reports | Pro advertises real-time Transcheck including spelling and grammar; its help documents report generation. [Product](https://www.wordfast.com/products/wordfast_pro), [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `src/components/editor/TargetEditor.tsx:454` requests webview spellchecking. `src/components/qa/QAPanel.tsx:65` checks a saved segment by ID, with an effect at `:74`; this does not prove as-you-type checking of unsaved text. `src/components/qa/BatchQaDialog.tsx:278` shows batch results, but no report export action was found. No dictionary-based batch spelling or grammar rule appears in `qa_engine.rs:162`.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-1-2 — wordfast
- **User job:** Acceptance scenario 1
- **Source wording:** Run both segment and project QA.
- **Match criterion:** Run both segment and project QA.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-5-2 — wordfast
- **User job:** Acceptance scenario 5
- **Source wording:** Save and run project QA; require the same findings.
- **Match criterion:** Save and run project QA; require the same findings.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-5-4 — wordfast
- **User job:** Acceptance scenario 5
- **Source wording:** Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character.
- **Match criterion:** Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

## L04 — TM exchange, retrieval, policy and confirmation-to-reuse (44 requirements)

### cafetran-cap-3 — cafetran
- **User job:** Fuzzy and subsegment reuse
- **Source wording:** Fuzzy and subsegment reuse | Automatic context/exact, fuzzy, exact-fragment and fragment-hit results feed the Matchboard. [Matching](https://cafetran.freshdesk.com/support/solutions/articles/6000088050-segment-and-fragment-matching). | **Partial; dedicated fragment retrieval missing in inspected pipeline.** Whole-segment context/exact/fuzzy lookup is implemented in `crates/housecat-core/src/core/tm_engine.rs:99`, `:207`, `:258`. Autocomplete consumes those matches rather than requesting smaller source fragments (`AutoComplete.tsx:193`). This conclusion follows the engine and consuming UI, not just a keyword search. Manually creating glossary entries is not equivalent to automatic TM-fragment retrieval.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-cap-4 — cafetran
- **User job:** Concordance and large career memories
- **Source wording:** Concordance and large career memories | Manual source/target concordance and automatic phrase hits; Total Recall selects document-relevant units into a working memory. [Concordance](https://cafetran.freshdesk.com/support/solutions/articles/6000112368-concordance-search), [Total Recall](https://cafetran.freshdesk.com/support/solutions/articles/6000052913-total-recall-as-a-storage-and-retrieval-memory-system). | **Partial.** Concordance exists in `tm_engine.rs:357`, with keyboard entry at `useKeyboardShortcuts.ts:458`. Fuzzy lookup accumulates batches then stops once the list exceeds 100,000 TUs (`tm_engine.rs:266`); it is not exhaustive for larger corpora. Shared TMX export requests only 100,000 TUs (`crates/housecat-core/src/services/tmx_io.rs:164`). Search recall, latency, and complete export at career-corpus scale need validation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-2-1 — cafetran
- **User job:** Acceptance scenario 2
- **Source wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences.
- **Match criterion:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-2-2 — cafetran
- **User job:** Acceptance scenario 2
- **Source wording:** Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold.
- **Match criterion:** Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-2-3 — cafetran
- **User job:** Acceptance scenario 2
- **Source wording:** The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text.
- **Match criterion:** The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-2-5 — cafetran
- **User job:** Acceptance scenario 2
- **Source wording:** Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export.
- **Match criterion:** Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-5-3 — cafetran
- **User job:** Acceptance scenario 5
- **Source wording:** Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation.
- **Match criterion:** Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-cap-6 — crowdin
- **User job:** TM reuse and textual context
- **Source wording:** TM reuse and textual context | TM distinguishes perfect text/context matches, exact text with different context, and fuzzy matches. [Translation memory](https://support.crowdin.com/translation-memory/) | **Implemented** for local matching/concordance: `crates/housecat-core/src/services/tm_match.rs:263`, `:293`; context match types at `crates/housecat-core/src/models/segment.rs:237`. Tests cover matching requests and voice-scoped cases in `services/tm_match.rs:339` and `:547`. Exact score equivalence or better retrieval quality than Crowdin is **unverified**.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-5-8 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim.
- **Match criterion:** Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-5-9 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent.
- **Match criterion:** TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-cap-2 — memoq
- **User job:** TM lookup and context
- **Source wording:** TM lookup and context | Desktop TMs offer 101% text-flow **or ID** context, and 102% combining running text and identifiers. [New TM](https://docs.memoq.com/current/en/Workspace/new-translation-memory.html) | `crates/housecat-core/src/core/tm_engine.rs:99` implements context/exact/fuzzy lookup and `:357` concordance. `core/context.rs:23` uses both neighbors for 102%; `:49` preceding text for 101%. | **Proven implementation**, but matching percentages have different semantics; the same number does not establish parity. ID-context equivalence is **unverified**.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-cap-3 — memoq
- **User job:** TM portability and custody
- **Source wording:** TM portability and custody | Desktop TM creation supports custom fields and TMX migration. [New TM](https://docs.memoq.com/current/en/Workspace/new-translation-memory.html) | `crates/housecat-core/src/services/tmx_io.rs:96` imports just text/languages into new units; `:164` exports without a master/export-policy check; `:169` requests at most 100,000 units; `:188` emits empty properties. | **Partial**: text exchange exists, but context/voice metadata and large-corpus completeness are not preserved by this service. Claimed master protection is not established here.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-5-1 — memoq
- **User job:** Acceptance scenario 5
- **Source wording:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence.
- **Match criterion:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-5-4 — memoq
- **User job:** Acceptance scenario 5
- **Source wording:** The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).
- **Match criterion:** The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-cap-2 — omegat
- **User job:** TM reuse and concordance
- **Source wording:** TM reuse and concordance | Reference folders accept TMX and supported bilingual documents; project memory is `project_save.tmx`. [Project folder](https://omegat.sourceforge.io/manual-standard/en/chapter.project.folder.html) | **Implemented core; portability partial.** `crates/housecat-core/src/services/tmx_io.rs:64` imports; line 164 exports; `crates/housecat-core/src/db/tm_repo.rs:325` provides concordance. Export requests only 100,000 entries at `tmx_io.rs:174` and initializes empty TU properties at line 188. | Basic TMX existence does not establish complete career-memory migration or preservation of HouseCat-specific metadata.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-cap-3 — omegat
- **User job:** Fuzzy matches and context
- **Source wording:** Fuzzy matches and context | Fuzzy matching is advertised; alternate translations can depend on adjacent segments or identifiers. [Overview](https://omegat.org/), [filter options](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Implemented.** `crates/housecat-core/src/services/tm_match.rs:259` defines context-double, context-single, exact, out-of-voice and fuzzy ranking; line 285 resolves voice. | Explicit speaker/phase scoping is a plausible specialization. Numerical scores of 101/102 are HouseCat's semantics, not evidence of higher matching accuracy.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-2-1 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset.
- **Match criterion:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-2-2 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings.
- **Match criterion:** Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-cap-3 — phrase
- **User job:** TM and contextual matching
- **Source wording:** TM and contextual matching | Exact versus contextual matches; contextual matching can use neighboring segments or segment keys, chosen by import settings. Wrapper-tag asymmetry can downgrade exact matches. [TM context](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS) | **Implemented core; partial equivalence.** `crates/housecat-core/src/core/context.rs:23` and `:49` implement 102% for two neighbors and 101% for the preceding neighbor; `crates/housecat-core/src/services/tm_match.rs:263` integrates matching and `:293` concordance. These percentages are not the same semantics as Phrase's 101%. Key-based context and equivalent wrapper-tag scoring were not established. Existing context test assertion at `crates/housecat-core/src/core/tm_engine.rs:707` is evidence of intended behavior, not a test run.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-cap-4 — phrase
- **User job:** Batch reuse / pretranslation
- **Source wording:** Batch reuse / pretranslation | Applies TM, non-translatables and MT before linguist editing; configurable settings determine application. [Pretranslation](https://support.phrase.com/hc/en-us/articles/5709717749788-Pre-translation-TMS) | **Partial.** Shared service at `crates/housecat-core/src/services/pretranslate.rs:167` skips locked/already-translated segments and applies match policy. However, its `TmContext` sets both neighboring sources to `None` at `:231`, preventing the engine's neighbor-context tiers in this path. Classifier tests start at `:327`; they do not establish that real batch lookups supply context.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-3-1 — phrase
- **User job:** Acceptance scenario 3
- **Source wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors.
- **Match criterion:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-3-7 — phrase
- **User job:** Acceptance scenario 3
- **Source wording:** Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)
- **Match criterion:** Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-5-5 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** Existing statuses and history should be reused, but cannot by themselves preserve stage ownership.
- **Match criterion:** Existing statuses and history should be reused, but cannot by themselves preserve stage ownership.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-cap-2 — smartcat
- **User job:** TM lookup and concordance
- **Source wording:** TM lookup and concordance | TM suggestions and project-TM source/target concordance are exposed in the editor. [Resource guide](https://help.smartcat.com/managing-linguistic-resources-in-the-editor/), [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Implemented:** shared matching/concordance in `crates/housecat-core/src/services/tm_match.rs:263` and `:293`, engine fuzzy matching at `crates/housecat-core/src/core/tm_engine.rs:258`. Voice-sensitive matching tests at `services/tm_match.rs:473` show a narrower distinctive capability; they do not benchmark retrieval quality against Smartcat.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-1-1 — smartcat
- **User job:** Acceptance scenario 1
- **Source wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM.
- **Match criterion:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-1-3 — smartcat
- **User job:** Acceptance scenario 1
- **Source wording:** It must offer the saved translation without explicit TM insertion or TMX export/import.
- **Match criterion:** It must offer the saved translation without explicit TM insertion or TMX export/import.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-1-6 — smartcat
- **User job:** Acceptance scenario 1
- **Source wording:** Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).
- **Match criterion:** Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-cap-3 — swordfish
- **User job:** TMX interchange
- **Source wording:** TMX interchange | Documents importing TMX and exporting memories as TMX. [Guide](https://maxprograms.com/manuals/swordfish/en/swordfish.html) | **Partial:** `crates/housecat-core/src/services/tmx_io.rs:64` imports; `:164` exports. `parser/tmx.rs:152` chooses only the first sorted target language; `services/tmx_io.rs:174` caps extraction at 100,000 units and `:188` discards properties during export. | Useful bilingual exchange exists, but multilingual selection, metadata and completeness need qualification. No evidence here establishes Swordfish's own large-memory or metadata limits.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-cap-8 — swordfish
- **User job:** TM reuse, pretranslation, concordance
- **Source wording:** TM reuse, pretranslation, concordance | Documents per-segment match retrieval, accepting all exact matches and concordance search. [Matches](https://maxprograms.com/manuals/swordfish/en/tmMatches.html), [Guide](https://maxprograms.com/manuals/swordfish/en/swordfish.html) | **Implemented:** `crates/housecat-core/src/services/tm_match.rs:263` matches, `:293` searches concordance; `services/pretranslate.rs:167` runs project pretranslation. Settings at `:44` distinguish exact/fuzzy/MT application. | Real comparable workflow foundations. No measured recall, latency, corpus capacity or productivity advantage is established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-3-3 — swordfish
- **User job:** Acceptance scenario 3
- **Source wording:** Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error.
- **Match criterion:** Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-5-1 — swordfish
- **User job:** Acceptance scenario 5
- **Source wording:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties.
- **Match criterion:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-5-3 — swordfish
- **User job:** Acceptance scenario 5
- **Source wording:** Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties.
- **Match criterion:** Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-cap-5 — trados
- **User job:** TM/context reuse
- **Source wording:** TM/context reuse | Studio documents Context Matches and PerfectMatch as distinct concepts. [Official PerfectMatch course](https://www.trados.com/media/images/studio-level-2-working-with-perfectmatches_tcm234-234101.pdf). | `crates/housecat-core/src/core/tm_engine.rs:117` handles context matching and `:239` orders matches; `services/tm_match.rs:263` invokes the engine and `:293` provides concordance. | **Implemented** for local context/exact/fuzzy/concordance paths. HouseCat 101/102 scores must not be presented as equivalent to Studio PerfectMatch document reuse. No performance comparison was run.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-cap-6 — trados
- **User job:** Portable TM delivery
- **Source wording:** Portable TM delivery | Studio supports reusable translation memories as a core desktop resource. [TM getting-started guide](https://www.trados.com/support/getting-started-with-trados-studio/). | `crates/housecat-core/src/services/tmx_io.rs:64` imports TMX; `:164` exports, but requests at most 100,000 units and `:188` emits empty TU properties. | **Partial.** Basic TMX exchange exists; large-corpus completeness and portable context/voice metadata are gaps. The inspected export function contains no Master-TM export guard, so sovereignty promises require an enforcement audit.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-5-1 — trados
- **User job:** Acceptance scenario 5
- **Source wording:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates.
- **Match criterion:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-5-3 — trados
- **User job:** Acceptance scenario 5
- **Source wording:** Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written.
- **Match criterion:** Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-5-4 — trados
- **User job:** Acceptance scenario 5
- **Source wording:** Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.
- **Match criterion:** Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-cap-2 — transit
- **User job:** Reference corpus and context
- **Source wording:** Reference corpus and context | File-system reference files/folders retain structural and textual context; the older Feature Guide distinguishes this from the server TM container. [STAR Feature Guide, historical search excerpt](https://www.star-spain.com/sites/default/files/TransitNXT_FeatureGuide_ENG.pdf) | **Partial.** TU model stores preceding/following source, origin, metadata and voice keys (`crates/housecat-core/src/models/translation_unit.rs:11`); engine has context 101/102 matches (`crates/housecat-core/src/core/tm_engine.rs:117`). This does not establish a browsable, structurally complete bilingual reference corpus.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-cap-3 — transit
- **User job:** Concordance and reuse
- **Source wording:** Concordance and reuse | Source/target concordance and insertion of selected concordance text are documented in the 2024 SP16 editor article. [STAR Spain, 17 October 2024](https://www.star-spain.com/en/blog/transittermstar-nxt-tooltips/transit-nxt-what%E2%80%99s-new-sp16-part-1-transit-editor) | **Implemented** concordance through shared service (`crates/housecat-core/src/services/tm_match.rs:293`) and FTS5 query (`crates/housecat-core/src/db/tm_repo.rs:325`). **Unverified** parity in bidirectional exploration and jumping from a result to its original reference document.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-2-1 — transit
- **User job:** Acceptance scenario 2
- **Source wording:** **Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph.
- **Match criterion:** **Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-2-3 — transit
- **User job:** Acceptance scenario 2
- **Source wording:** The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.
- **Match criterion:** The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-5-1 — transit
- **User job:** Acceptance scenario 5
- **Source wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus.
- **Match criterion:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-7 — wordfast
- **User job:** TM leverage and concordance
- **Source wording:** TM leverage and concordance | Pro documents local/remote TMs, lookup and context matches. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented locally; remote multiuser parity unverified.** `crates/housecat-core/src/services/tm_match.rs:263` performs lookup and `:293` concordance; the hierarchy includes preceding/following context. Voice-specific ranking is tested in source at `core/tm_engine.rs:529`, but those tests were not run.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-8 — wordfast
- **User job:** TM portability and ownership
- **Source wording:** TM portability and ownership | Pro documents local TM import/export. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `crates/housecat-core/src/services/tmx_io.rs:64` imports TMX; `:164` exports it. Export fetches at most 100,000 units at `:170` and writes empty unit properties at `:188`. This path has no visible Master-TM/exportability check. Do not claim comprehensive TM preservation or enforced career-TM protection from the architectural description.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

## L05 — Multilingual terminology lifecycle and recognition (45 requirements)

### cafetran-cap-5 — cafetran
- **User job:** Terminology richness
- **Source wording:** Terminology richness | Multilingual tab-delimited glossaries support synonyms, alternate translations, properties, regex and word-part notation. [Glossaries](https://cafetran.freshdesk.com/support/solutions/articles/6000113541-multilingual-glossaries). | **Partial.** Bilingual entries model definitions, synonyms, forbidden forms and matching flags (`crates/housecat-core/src/models/glossary.rs:62`); persistence includes synonyms (`crates/housecat-core/src/db/glossary_repo.rs:121`). Active source matching checks only `source_term` and escapes it for word-boundary regex (`glossary_repo.rs:258`), so stored source synonyms and user regex patterns do not provide the rival's matching behavior here. Multilingual concept records are not established by the bilingual model.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-4-1 — cafetran
- **User job:** Acceptance scenario 4
- **Source wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant.
- **Match criterion:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-4-2 — cafetran
- **User job:** Acceptance scenario 4
- **Source wording:** Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target.
- **Match criterion:** Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-4-3 — cafetran
- **User job:** Acceptance scenario 4
- **Source wording:** Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language.
- **Match criterion:** Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-4-5 — cafetran
- **User job:** Acceptance scenario 4
- **Source wording:** Current synonym persistence must not be mistaken for synonym matching.
- **Match criterion:** Current synonym persistence must not be mistaken for synonym matching.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### cafetran-scenario-5-2 — cafetran
- **User job:** Acceptance scenario 5
- **Source wording:** Configure two research resources and query a selected term with one action.
- **Match criterion:** Configure two research resources and query a selected term with one action.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### crowdin-scenario-5-4 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings.
- **Match criterion:** Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-cap-4 — memoq
- **User job:** Terminology matching
- **Source wording:** Terminology matching | Desktop term entries have variants, per-term case options, exact/prefix/fuzzy/custom matching and target-side QA matching. Shared entries require modify permission. [Term entry](https://docs.memoq.com/current/en/Workspace/edit-term-base-entry.html) | `crates/housecat-core/src/models/glossary.rs:54` models definitions, synonyms, forbidden forms and status; `:125` matches the primary source term by substring or word boundary; `:171` checks forbidden target substrings. These functions do not consume source synonyms. | **Partial**: rich fields exceed the inspected matching behavior. Morphology and shared permissions are not established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-2-1 — memoq
- **User job:** Acceptance scenario 2
- **Source wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term.
- **Match criterion:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-2-3 — memoq
- **User job:** Acceptance scenario 2
- **Source wording:** Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report.
- **Match criterion:** Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### memoq-scenario-2-5 — memoq
- **User job:** Acceptance scenario 2
- **Source wording:** Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.
- **Match criterion:** Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-cap-4 — omegat
- **User job:** Terminology reuse and linguistic matching
- **Source wording:** Terminology reuse and linguistic matching | TSV/CSV/TBX 2 glossaries and a writable project glossary; inflected-form recognition advertised. [Glossaries](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html), [overview](https://omegat.org/) | **Partial.** `src-tauri/src/commands/glossary.rs:12` implements CRUD and line 103 lookup; `crates/housecat-core/src/db/glossary_repo.rs:254` uses lowercasing, regex word boundaries or substring matching. `crates/housecat-core/src/parser/tbx.rs:14` provides a parser, but the inspected glossary command surface has no bulk import/export endpoint. | Do not count a TBX parser as a usable glossary migration workflow. No morphology pipeline was established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-2-4 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments.
- **Match criterion:** Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-2-5 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior.
- **Match criterion:** Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### omegat-scenario-2-7 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.
- **Match criterion:** Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-cap-7 — phrase
- **User job:** Terminology assistance
- **Source wording:** Terminology assistance | CAT pane includes term-base suggestions and notes/usage metadata. QA can validate against the term base. [CAT pane](https://support.phrase.com/hc/en-us/articles/5709683926812-CAT-Pane-TMS), [QA](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS) | **Partial.** Glossary CRUD at `src-tauri/src/commands/glossary.rs:58` and pattern-aware highlighting at `src/components/editor/GlossaryHighlighter.tsx:231`. This is useful lookup support, but does not overcome the QA engine's explicit missing terminology implementation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-1-1 — phrase
- **User job:** Acceptance scenario 1
- **Source wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term.
- **Match criterion:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-1-2 — phrase
- **User job:** Acceptance scenario 1
- **Source wording:** Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`.
- **Match criterion:** Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-1-5 — phrase
- **User job:** Acceptance scenario 1
- **Source wording:** The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox.
- **Match criterion:** The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### phrase-scenario-5-1 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error.
- **Match criterion:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-cap-4 — smartcat
- **User job:** Terminology and mechanical QA
- **Source wording:** Terminology and mechanical QA | Automated checks cover terminology, spelling, punctuation, formatting and consistency; policy can ignore, warn, or require correction. [QA guide](https://help.smartcat.com/quality-assurance/) | **Partial:** `crates/housecat-core/src/core/qa_engine.rs:50` runs batch consistency; `:188` and `:189` return `None` for missing/forbidden terminology. `src-tauri/src/commands/qa.rs:13` constructs the engine without glossary context. Browser spellcheck is enabled at `src/components/editor/TargetEditor.tsx:454`, which does not establish language-aware batch spelling QA.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-2-1 — smartcat
- **User job:** Acceptance scenario 2
- **Source wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target.
- **Match criterion:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-2-2 — smartcat
- **User job:** Acceptance scenario 2
- **Source wording:** Configure terminology/tag errors as blocking.
- **Match criterion:** Configure terminology/tag errors as blocking.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-2-6 — smartcat
- **User job:** Acceptance scenario 2
- **Source wording:** Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.
- **Match criterion:** Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-4-1 — smartcat
- **User job:** Acceptance scenario 4
- **Source wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint.
- **Match criterion:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### smartcat-scenario-4-2 — smartcat
- **User job:** Acceptance scenario 4
- **Source wording:** Translate three segments, including one deliberately wrong term and one ambiguous sentence.
- **Match criterion:** Translate three segments, including one deliberately wrong term and one ambiguous sentence.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-cap-4 — swordfish
- **User job:** TBX terminology
- **Source wording:** TBX terminology | Imports TBX v2 and v3; whole-glossary export is TMX, while project operations include export of recognized terms as TBX. [Import](https://maxprograms.com/manuals/swordfish/en/importGlossary.html), [Export](https://maxprograms.com/manuals/swordfish/en/exportGlossary.html), [Projects](https://maxprograms.com/manuals/swordfish/en/projects.html) | **Partial import / missing TBX write:** `crates/housecat-core/src/parser/tbx.rs:44` accepts v2/v3 element names; `:86` takes the first two terms regardless of language, dropping POS/subject/notes. `:138` explicitly returns unsupported for writing. | A concept with two source synonyms can be misprojected as a bilingual pair. Do not describe either tool as lossless full-TBX round-trip based on these sources.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-4-1 — swordfish
- **User job:** Acceptance scenario 4
- **Source wording:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata.
- **Match criterion:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-4-3 — swordfish
- **User job:** Acceptance scenario 4
- **Source wording:** Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers.
- **Match criterion:** Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### swordfish-scenario-4-4 — swordfish
- **User job:** Acceptance scenario 4
- **Source wording:** Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.
- **Match criterion:** Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-cap-7 — trados
- **User job:** Terminology management
- **Source wording:** Terminology management | MultiTerm supplies multilingual termbases integrated with Studio; official training covers descriptive fields, synonyms and cross-references. [MultiTerm](https://www.trados.com/product/multiterm/), [terminology course](https://www.trados.com/media/jp/images/03-Terminology-JA_tcm241-169635.pdf). | `crates/housecat-core/src/models/glossary.rs:54` stores terms, definitions, examples, synonyms, forbidden forms and matching options; `src-tauri/src/commands/glossary.rs:103` exposes recognition. `parser/tbx.rs:169` contains a parser test. | **Partial.** Useful terminology model and recognition, but a TBX parser test does not establish complete UI import/export or multilingual concept-model parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-cap-8 — trados
- **User job:** QA and terminology verification
- **Source wording:** QA and terminology verification | Studio provides configurable QA Checker and Terminology Verifier, during or after translation. [Official QA course](https://www.trados.com/training/eLearning-trados-studio-level-2-qa-checker-and-term-verifier/). | `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, number, placeholder and text checks, but `:188` returns None for missing/forbidden terminology. `src-tauri/src/commands/qa.rs:31` loads segments and runs the engine without glossary context. | **Partial.** Non-terminology rules are real; the ordinary batch path does not implement the named terminology checks. Glossary data alone does not close this gap.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-3-1 — trados
- **User job:** Acceptance scenario 3
- **Source wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation.
- **Match criterion:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-3-3 — trados
- **User job:** Acceptance scenario 3
- **Source wording:** Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms.
- **Match criterion:** Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### trados-scenario-3-5 — trados
- **User job:** Acceptance scenario 3
- **Source wording:** The current ordinary engine dispatch returns no terminology findings.
- **Match criterion:** The current ordinary engine dispatch returns no terminology findings.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-cap-7 — transit
- **User job:** Terminology
- **Source wording:** Terminology | TermStar supports configurable record criteria/layouts, multimedia, and import/synchronization; edition entitlement still matters. [STAR Romania TermStar](https://star-romania.com/en/produse-star/termstar/) | **Partial.** Rich bilingual term pairs include definitions, examples, synonyms, forbidden forms and status (`crates/housecat-core/src/models/glossary.rs:51`); CRUD and matching IPC exist (`src-tauri/src/commands/glossary.rs:58`, `:103`). Matching is substring/word-boundary based (`models/glossary.rs:133`), not demonstrated linguistic morphology. No multimedia or configurable multilingual concept schema in the inspected model.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-3-1 — transit
- **User job:** Acceptance scenario 3
- **Source wording:** **Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation.
- **Match criterion:** **Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-4-1 — transit
- **User job:** Acceptance scenario 4
- **Source wording:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner.
- **Match criterion:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### transit-scenario-4-2 — transit
- **User job:** Acceptance scenario 4
- **Source wording:** Translate a source with an inflected term; run project QA and confirm the intended term rule fires.
- **Match criterion:** Translate a source with an inflected term; run project QA and confirm the intended term rule fires.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-3 — wordfast
- **User job:** Terminology QA and prohibited terms
- **Source wording:** Terminology QA and prohibited terms | Pro documents glossaries, blocklists and terminology consistency checks. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm), [Product](https://www.wordfast.com/products/wordfast_pro) | **Missing enforcement.** `crates/housecat-core/src/core/qa_engine.rs:188` and `:189` return `None` for missing and forbidden terminology. `src-tauri/src/commands/qa.rs:24` constructs the engine without glossary context. Stored forbidden terms do not make these checks operational.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-cap-6 — wordfast
- **User job:** Terminology authoring and recognition
- **Source wording:** Terminology authoring and recognition | Pro offers glossary editing, term insertion, search and synonyms. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented core, partial interoperability.** `src-tauri/src/commands/glossary.rs:58` adds entries and `:103` finds matching terms. `crates/housecat-core/src/db/glossary_repo.rs:228` implements matching with case-sensitive and exact-match branches. TBX parser presence alone does not establish a complete UI import/export workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-1-1 — wordfast
- **User job:** Acceptance scenario 1
- **Source wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`.
- **Match criterion:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-1-3 — wordfast
- **User job:** Acceptance scenario 1
- **Source wording:** Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third.
- **Match criterion:** Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-1-4 — wordfast
- **User job:** Acceptance scenario 1
- **Source wording:** Detach the glossary and require those glossary-specific warnings to disappear.
- **Match criterion:** Detach the glossary and require those glossary-specific warnings to disappear.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 

### wordfast-scenario-3-1 — wordfast
- **User job:** Acceptance scenario 3
- **Source wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary.
- **Match criterion:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary.
- **Exceed metric:** To be preregistered by L01/L15
- **Recorded result:** unassessed | **Dependency:** 
