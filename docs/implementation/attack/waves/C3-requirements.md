# Wave C3 requirement digest — Source lifecycle

Quoted from the requirements ledger. The CSV remains the authority and a
routing proposal is not coordinator acceptance.

## L02 — No lost work, source reconciliation, exact Undo (34 requirements)

### cafetran-scenario-1-1 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings.
- **Match criterion:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings.

### cafetran-scenario-1-8 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.
- **Match criterion:** The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

### cafetran-scenario-2-4 — cafetran
- **User job:** Acceptance scenario 2
- **Source wording:** Repeat with overlapping phrases, conflicting translations and tags.
- **Match criterion:** Repeat with overlapping phrases, conflicting translations and tags.

### crowdin-cap-4 — crowdin
- **User job:** Source update preservation
- **Source wording:** Source update preservation | Updating a source file presents modified strings, lets the manager retain selected translations and optionally approvals, and records revisions that can be restored. [File management](https://support.crowdin.com/file-management/#updating-source-files) | **Missing** for safe incremental reconciliation. Single reimport deletes old segment rows and creates fresh ones (`src-tauri/src/commands/file.rs:242`). Batch reimport deletes segments and file entries before checking whether the source exists or parses (`:358`). Neither path shown merges existing database translations by stable key. This can lose unexported work; it is an implementation inference, not a reproduced incident.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-scenario-1-1 — crowdin
- **User job:** Acceptance scenario 1
- **Source wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source.
- **Match criterion:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source.

### crowdin-scenario-1-2 — crowdin
- **User job:** Acceptance scenario 1
- **Source wording:** Reimport through single-file and batch paths.
- **Match criterion:** Reimport through single-file and batch paths.

### crowdin-scenario-4-4 — crowdin
- **User job:** Acceptance scenario 4
- **Source wording:** Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations.
- **Match criterion:** Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations.

### crowdin-scenario-5-18 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness.
- **Match criterion:** HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness.

### memoq-scenario-3-5 — memoq
- **User job:** Acceptance scenario 3
- **Source wording:** Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag.
- **Match criterion:** Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag.

### omegat-scenario-2-3 — omegat
- **User job:** Acceptance scenario 2
- **Source wording:** Reimport into a clean HouseCat database and an OmegaT project.
- **Match criterion:** Reimport into a clean HouseCat database and an OmegaT project.

### omegat-scenario-3-5 — omegat
- **User job:** Acceptance scenario 3
- **Source wording:** Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project.
- **Match criterion:** Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project.

### omegat-scenario-3-7 — omegat
- **User job:** Acceptance scenario 3
- **Source wording:** Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows.
- **Match criterion:** Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows.

### omegat-scenario-5-2 — omegat
- **User job:** Acceptance scenario 5
- **Source wording:** Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport.
- **Match criterion:** Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport.

### phrase-scenario-2-1 — phrase
- **User job:** Acceptance scenario 2
- **Source wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation.
- **Match criterion:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation.

### phrase-scenario-2-2 — phrase
- **User job:** Acceptance scenario 2
- **Source wording:** Propagate from the first segment, select an already translated eligible destination, then undo.
- **Match criterion:** Propagate from the first segment, select an already translated eligible destination, then undo.

### phrase-scenario-2-3 — phrase
- **User job:** Acceptance scenario 2
- **Source wording:** Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo.
- **Match criterion:** Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo.

### phrase-scenario-2-5 — phrase
- **User job:** Acceptance scenario 2
- **Source wording:** Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue.
- **Match criterion:** Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue.

### phrase-scenario-5-3 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score.
- **Match criterion:** Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score.

### smartcat-scenario-3-5 — smartcat
- **User job:** Acceptance scenario 3
- **Source wording:** Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite.
- **Match criterion:** Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite.

### smartcat-scenario-3-7 — smartcat
- **User job:** Acceptance scenario 3
- **Source wording:** Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).
- **Match criterion:** Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

### trados-scenario-2-3 — trados
- **User job:** Acceptance scenario 2
- **Source wording:** Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation.
- **Match criterion:** Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation.

### trados-scenario-4-1 — trados
- **User job:** Acceptance scenario 4
- **Source wording:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes.
- **Match criterion:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes.

### trados-scenario-4-2 — trados
- **User job:** Acceptance scenario 4
- **Source wording:** Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally.
- **Match criterion:** Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally.

### trados-scenario-4-3 — trados
- **User job:** Acceptance scenario 4
- **Source wording:** Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments.
- **Match criterion:** Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments.

### transit-scenario-2-2 — transit
- **User job:** Acceptance scenario 2
- **Source wording:** Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality.
- **Match criterion:** Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality.

### transit-scenario-3-2 — transit
- **User job:** Acceptance scenario 3
- **Source wording:** Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit.
- **Match criterion:** Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit.

### weblate-cap-3 — weblate
- **User job:** Merge conflict handling
- **Source wording:** Merge conflict handling | Weblate documents conflict recovery, repository locking during review, and reset/reapply recovery. Squash-merging its commits can disrupt synchronization; external conflict resolution may still be needed. [Continuous localization](https://docs.weblate.org/en/latest/admin/continuous.html) | **Partial.** `crates/housecat-core/src/git/branch.rs:62` performs a merge, but `:91` returns `MergeResult::Conflict` when the index has conflicts. No corresponding semantic conflict-resolution workflow was found. The existing `:153` merge test exercises the happy path, not divergent translation resolution.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-scenario-4-1 — weblate
- **User job:** Acceptance scenario 4
- **Source wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key.
- **Match criterion:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key.

### weblate-scenario-4-3 — weblate
- **User job:** Acceptance scenario 4
- **Source wording:** Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers.
- **Match criterion:** Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers.

### weblate-scenario-4-4 — weblate
- **User job:** Acceptance scenario 4
- **Source wording:** A CLI merge returning `Conflict` alone fails this gate.
- **Match criterion:** A CLI merge returning `Conflict` alone fails this gate.

### weblate-scenario-4-5 — weblate
- **User job:** Acceptance scenario 4
- **Source wording:** Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.
- **Match criterion:** Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

### wordfast-scenario-4-1 — wordfast
- **User job:** Acceptance scenario 4
- **Source wording:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport.
- **Match criterion:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport.

### wordfast-scenario-4-4 — wordfast
- **User job:** Acceptance scenario 4
- **Source wording:** Require a documented conflict result if both the reviewer and translator changed the same segment.
- **Match criterion:** Require a documented conflict result if both the reviewer and translator changed the same segment.

### wordfast-scenario-5-1 — wordfast
- **User job:** Acceptance scenario 5
- **Source wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce.
- **Match criterion:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce.

## L09 — Segmentation, alignment and reference reuse (28 requirements)

### cafetran-scenario-1-4 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly
- **Match criterion:** Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly

### crowdin-scenario-4-1 — crowdin
- **User job:** Acceptance scenario 4
- **Source wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch.
- **Match criterion:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch.

### memoq-scenario-3-3 — memoq
- **User job:** Acceptance scenario 3
- **Source wording:** Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled.
- **Match criterion:** Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled.

### memoq-scenario-4-1 — memoq
- **User job:** Acceptance scenario 4
- **Source wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another.
- **Match criterion:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another.

### omegat-cap-5 — omegat
- **User job:** Configurable sentence segmentation
- **Source wording:** Configurable sentence segmentation | Sentence/paragraph modes and editable global/project regex rules. [Segmentation](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial engine; integrated workflow unverified.** `crates/housecat-core/src/core/segmentation.rs:41` constructs a segmenter; line 65 segments; English and CJK tests occur at lines 249 and 271. Repository search found `Segmenter::new` only in this module's tests. | An engine on disk does not establish import-time segmentation or translator-editable rules. No SRX interchange path was found; no claim is made here that OmegaT's documented rule editor itself guarantees SRX interchange.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-cap-7 — omegat
- **User job:** RTL and mixed-direction editing
- **Source wording:** RTL and mixed-direction editing | RTL support, insertion of bidi controls and optional visualization of those controls. [Overview](https://omegat.org/), [directional formatting](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial primitives; editor unverified.** `crates/housecat-core/src/models/language.rs:116` detects RTL and line 218 tests it. `src/components/modals/SettingsModal.tsx:520` exposes a bidi-display setting; `TargetEditor.tsx:439` contains the textarea. Search found no UI `dir`/RTL wiring. | Unicode storage and detection do not prove correct caret movement, punctuation placement or language-direction rendering.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-scenario-3-4 — omegat
- **User job:** Acceptance scenario 3
- **Source wording:** Record default segment boundaries.
- **Match criterion:** Record default segment boundaries.

### omegat-scenario-5-1 — omegat
- **User job:** Acceptance scenario 5
- **Source wording:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control.
- **Match criterion:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control.

### phrase-scenario-3-2 — phrase
- **User job:** Acceptance scenario 3
- **Source wording:** Import a three-segment file whose middle segment matches one TU's neighbors.
- **Match criterion:** Import a three-segment file whose middle segment matches one TU's neighbors.

### phrase-scenario-3-5 — phrase
- **User job:** Acceptance scenario 3
- **Source wording:** Include first/last-segment boundaries.
- **Match criterion:** Include first/last-segment boundaries.

### phrase-scenario-4-2 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** Edit one label, select each grid segment, and click each rendered label.
- **Match criterion:** Edit one label, select each grid segment, and click each rendered label.

### phrase-scenario-5-2 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** Translator subsequently changes a previously reviewed segment.
- **Match criterion:** Translator subsequently changes a previously reviewed segment.

### smartcat-scenario-2-3 — smartcat
- **User job:** Acceptance scenario 2
- **Source wording:** Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation.
- **Match criterion:** Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation.

### smartcat-scenario-3-1 — smartcat
- **User job:** Acceptance scenario 3
- **Source wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage.
- **Match criterion:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage.

### smartcat-scenario-3-3 — smartcat
- **User job:** Acceptance scenario 3
- **Source wording:** C must see changes, return a segment with an attributable comment, and approve the correction without losing history.
- **Match criterion:** C must see changes, return a segment with an attributable comment, and approve the correction without losing history.

### swordfish-cap-5 — swordfish
- **User job:** SRX segmentation
- **Source wording:** SRX segmentation | Bundles SRX rules and lets users select their own SRX file, with paragraph segmentation as an option. [Advanced settings](https://maxprograms.com/manuals/swordfish/en/advancedSettings.html) | **Missing SRX:** `crates/housecat-core/src/core/segmentation.rs:8` exposes language, abbreviation and length settings; `:41` implements punctuation/abbreviation segmentation. No SRX references found in `crates` or `src`. Existing basic, abbreviation and CJK tests are at `:249`, `:261`, `:271`. | Client-supplied segmentation rules cannot currently be adopted as a standard interchange artifact.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-scenario-1-1 — swordfish
- **User job:** Acceptance scenario 1
- **Source wording:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference.
- **Match criterion:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference.

### swordfish-scenario-1-4 — swordfish
- **User job:** Acceptance scenario 1
- **Source wording:** Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.
- **Match criterion:** Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

### swordfish-scenario-3-1 — swordfish
- **User job:** Acceptance scenario 3
- **Source wording:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases.
- **Match criterion:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases.

### swordfish-scenario-3-2 — swordfish
- **User job:** Acceptance scenario 3
- **Source wording:** Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules.
- **Match criterion:** Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules.

### swordfish-scenario-3-4 — swordfish
- **User job:** Acceptance scenario 3
- **Source wording:** Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.
- **Match criterion:** Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

### swordfish-scenario-5-2 — swordfish
- **User job:** Acceptance scenario 5
- **Source wording:** Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values.
- **Match criterion:** Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values.

### trados-cap-4 — trados
- **User job:** Confirmation, locks, comments and language metadata
- **Source wording:** Confirmation, locks, comments and language metadata | Studio supports translated/confirmed state and review with tracked changes/comments. [Workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf), [review training](https://www.trados.com/training/elearning/). | `src-tauri/src/commands/file.rs:145` derives status from nonempty target without mapping parsed state, notes or locked metadata; `crates/housecat-core/src/parser/mod.rs:143` exports `state: None`, empty notes and no source/target languages. | **Partial.** HouseCat has internal statuses, but professional exchange loses metadata at the projection boundary. Lock preservation is unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-6 — weblate
- **User job:** Source-language baseline and key lifecycle
- **Source wording:** Source-language baseline and key lifecycle | Monolingual localization uses a complete base-language file; developer changes can be imported through VCS or API. [Formats](https://docs.weblate.org/en/latest/formats.html#bilingual-and-monolingual-formats), [Integration](https://docs.weblate.org/en/latest/devel/integration.html) | **Partial / lifecycle unverified.** `crates/housecat-core/src/parser/json_i18n.rs:104` treats each imported value as source with an empty target. `crates/housecat-core/src/parser/mod.rs:140` preserves original IDs and metadata on conversion. No inspected source/locale-pair reconciliation pipeline establishes automatic new-key, changed-source, and obsolete-key handling across a repository. Importing a resource file alone does not establish that workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### wordfast-cap-5 — wordfast
- **User job:** Editing and segment operations
- **Source wording:** Editing and segment operations | Pro documents split/merge, source editing, locks, filters and history. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `src/components/editor/TargetEditor.tsx:430` is a textarea; `:81` inserts missing tags. `src-tauri/src/commands/segment.rs:44`, `:77`, `:114`, `:193`, `:275` implement target changes, locks, notes, search and replacement. No segment split/merge operation was found in these commands or the editor UI.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### wordfast-scenario-3-3 — wordfast
- **User job:** Acceptance scenario 3
- **Source wording:** Require file identities, tags, languages, target text and required resources to survive.
- **Match criterion:** Require file identities, tags, languages, target text and required resources to survive.

### wordfast-scenario-4-2 — wordfast
- **User job:** Acceptance scenario 4
- **Source wording:** Require exactly those two targets to change, stable segment IDs and preserved tags/comments.
- **Match criterion:** Require exactly those two targets to change, stable segment IDs and preserved tags/comments.

### wordfast-scenario-5-3 — wordfast
- **User job:** Acceptance scenario 5
- **Source wording:** Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear.
- **Match criterion:** Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear.
