# cafetran: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/cafetran.md). This page preserves all **40** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## cafetran-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Keyboard translation loop

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Keyboard translation loop | Keyboard access to concordance and numbered tag insertion; tags can be inserted using F3 or number then Esc. [Concordance](https://cafetran.freshdesk.com/support/solutions/articles/6000112368-concordance-search), [tags](https://cafetran.freshdesk.com/support/solutions/articles/6000108435-transfer-formatting-tags). | **Partial.** Confirm/navigation/TM insertion/tag shortcuts exist in `src/hooks/useKeyboardShortcuts.ts:89`, `:149`, `:199` and `src/components/editor/TargetEditor.tsx:167`. A concrete collision: Ctrl/Cmd+Shift+P opens propagation and returns at `useKeyboardShortcuts.ts:283`, making the later same-key history-back branch at `:377` unreachable in that path. Existing confirmation behavior test: `src/stores/editorStore.test.ts:15`; not run.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Autocomplete

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Autocomplete | Smart autocomplete is advertised; exact TM fragments are offered while typing and through F2 assembly. [Features](https://www.cafetran.com/), [exact fragments](https://cafetran.freshdesk.com/support/solutions/articles/6000088095-exact-fragments). | **Implemented, narrower candidate scope.** `src/components/editor/AutoComplete.tsx:150` loads matching glossary entries, `:177` builds suggestions from glossary and current whole-TM targets, `:227` handles arrows/Enter/Tab/Esc; integration is in `TargetEditor.tsx:255` and `:465`. The “history” source at `AutoComplete.tsx:166` is derived from current matches, not independent historical phrase recall. Popup/global key arbitration and IME behavior remain unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Fuzzy and subsegment reuse

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Fuzzy and subsegment reuse | Automatic context/exact, fuzzy, exact-fragment and fragment-hit results feed the Matchboard. [Matching](https://cafetran.freshdesk.com/support/solutions/articles/6000088050-segment-and-fragment-matching). | **Partial; dedicated fragment retrieval missing in inspected pipeline.** Whole-segment context/exact/fuzzy lookup is implemented in `crates/housecat-core/src/core/tm_engine.rs:99`, `:207`, `:258`. Autocomplete consumes those matches rather than requesting smaller source fragments (`AutoComplete.tsx:193`). This conclusion follows the engine and consuming UI, not just a keyword search. Manually creating glossary entries is not equivalent to automatic TM-fragment retrieval.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Concordance and large career memories

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Concordance and large career memories | Manual source/target concordance and automatic phrase hits; Total Recall selects document-relevant units into a working memory. [Concordance](https://cafetran.freshdesk.com/support/solutions/articles/6000112368-concordance-search), [Total Recall](https://cafetran.freshdesk.com/support/solutions/articles/6000052913-total-recall-as-a-storage-and-retrieval-memory-system). | **Partial.** Concordance exists in `tm_engine.rs:357`, with keyboard entry at `useKeyboardShortcuts.ts:458`. Fuzzy lookup accumulates batches then stops once the list exceeds 100,000 TUs (`tm_engine.rs:266`); it is not exhaustive for larger corpora. Shared TMX export requests only 100,000 TUs (`crates/housecat-core/src/services/tmx_io.rs:164`). Search recall, latency, and complete export at career-corpus scale need validation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology richness

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology richness | Multilingual tab-delimited glossaries support synonyms, alternate translations, properties, regex and word-part notation. [Glossaries](https://cafetran.freshdesk.com/support/solutions/articles/6000113541-multilingual-glossaries). | **Partial.** Bilingual entries model definitions, synonyms, forbidden forms and matching flags (`crates/housecat-core/src/models/glossary.rs:62`); persistence includes synonyms (`crates/housecat-core/src/db/glossary_repo.rs:121`). Active source matching checks only `source_term` and escapes it for word-boundary regex (`glossary_repo.rs:258`), so stored source synonyms and user regex patterns do not provide the rival's matching behavior here. Multilingual concept records are not established by the bilingual model.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Client bilingual files and packages

**Accountable rival lead:** L11. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Client bilingual files and packages | Supports SDLXLIFF, SDLPPX, TTX, MQXLIFF, TXML and XLIFF; SDLPPX can be returned as SDLRPX. Files must be segmented; the originating client tool produces the final native document. [External projects](https://cafetran.freshdesk.com/support/solutions/articles/6000166523-project-file-formats-created-in-other-tools). | **Partial.** XLIFF/SDLXLIFF dispatch exists (`crates/housecat-core/src/parser/mod.rs:54`, `:88`). Package import/return is **missing in inspected format model and dispatch** (`crates/housecat-core/src/models/project.rs:266`, `parser/mod.rs:79`). A Git text-extension classification for MQXLIFF is not a parser. Existing XLIFF round-trip test at `parser/roundtrip_tests.rs:285` does not prove rival metadata/package fidelity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Native documents and external editing

**Accountable rival lead:** L11. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Native documents and external editing | Advertises Office and other document formats; external-editor binding synchronizes the translation and can accept/advance on save. [Formats](https://www.cafetran.com/), [external editors](https://cafetran.freshdesk.com/support/solutions/articles/6000162841-target-segment-editors). | **Partial for documents; external-editor parity unverified.** HouseCat parses DOCX (`parser/mod.rs:58`), but its writer explicitly errors and suggests XLIFF (`crates/housecat-core/src/parser/docx.rs:177`). The canonical writer does not support DOCX/XLSX (`parser/mod.rs:88`). Reviewed `TargetEditor.tsx` uses an in-app textarea; external-editor binding was not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Workspace customization

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Workspace customization | Predefined reversible layouts and external-editor arrangements are documented; newer browser workflow describes a half-screen layout. [Layouts](https://cafetran.freshdesk.com/support/solutions/articles/6000115372-changing-window-layout), [browser workflow](https://cafetran.freshdesk.com/support/solutions/articles/6000262761-internet-resources-in-system-web-browser). | **Partial.** Persisted panel sizing/collapse operations exist (`src/stores/uiStore.ts:227`), and settings expose theme, fonts, whitespace and editor behavior (`src/types/settings.ts:3`). No configurable keymap appears in the inspected settings model/modal; shortcut handlers use literal combinations. Named workspace presets/detached-pane parity remains unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Research and clipboard workflow

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Research and clipboard workflow | Multiple selected web resources can be queried together; the system-browser clipboard workflow can import a copied translation, store it in TM and advance. [Research](https://cafetran.freshdesk.com/support/solutions/articles/6000110245-searching-internet-resources), [clipboard/browser](https://cafetran.freshdesk.com/support/solutions/articles/6000262761-internet-resources-in-system-web-browser). | **Unverified parity.** HouseCat has source and TM insertion at cursor (`TargetEditor.tsx:124`, `:146`) and a chat assistant (`src/components/chat/LLMChatPanel.tsx:125`). These are useful adjacent workflows, but do not establish a configurable multi-resource search or external clipboard accept/advance loop. Inspecting editor, shortcut and settings surfaces did not establish that integration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** MT and AI assistance

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

MT and AI assistance | Current CT Linguist documents six API providers, configurable prompts, glossary/context input, review/rephrase and 12.5 Autopilot. [AI services](https://cafetran.freshdesk.com/support/solutions/articles/6000266264-connection-to-ai-services). | **Implemented foundation; full workflow parity unverified.** Desktop commands dispatch DeepL/OpenAI/Ollama/OpenAI-compatible requests (`src-tauri/src/commands/mt.rs:14`, `:42`, `:65`, `:138`); LM Studio defaults to localhost (`crates/housecat-core/src/mt/openai_compat.rs:14`). Chat quick actions include analysis and explanation (`LLMChatPanel.tsx:156`). Local endpoints and optional cloud providers fit the requirement. Provider count alone does not establish better translation quality or equivalent supervised automation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** QA and correction

**Accountable rival lead:** L11. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

QA and correction | QA filters affected segments; tag checks and downloadable spelling dictionaries are documented. [QA](https://cafetran.freshdesk.com/support/solutions/articles/6000112731-check-errors). | **Implemented checks; spelling parity unverified.** `crates/housecat-core/src/core/qa_engine.rs:162` dispatches checks for tags, placeholders, numbers, spacing, punctuation, length and more; batch processing at `:50`. Native dictionary-backed spellcheck was not established by that engine. Quality, false positives, and efficient error correction need runtime review.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Each action must be independently reachable.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Repeat with target focus and autocomplete open: arrows navigate suggestions

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Esc dismisses it.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Repeat with Japanese IME composition so Enter commits composition without confirming translation.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-1-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L11. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Parent scenario:** cafetran-scenario-1

**Full parent wording:** **Reliable keyboard ownership and configurable shortcuts.** Create three segments, visit all three, focus the grid and invoke both propagation and history-back through their advertised bindings. Each action must be independently reachable. Repeat with target focus and autocomplete open: arrows navigate suggestions; Tab/Enter accept one suggestion without switching focus or confirming the segment unexpectedly; Esc dismisses it. Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent. Repeat with Japanese IME composition so Enter commits composition without confirming translation. The duplicate Shift+P branch is source-proven; autocomplete/IME conflicts are acceptance risks, not observed failures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Repeat with overlapping phrases, conflicting translations and tags.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-2-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L11. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Parent scenario:** cafetran-scenario-2

**Full parent wording:** **Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L11. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM.

**Parent scenario:** cafetran-scenario-3

**Full parent wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L11. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata.

**Parent scenario:** cafetran-scenario-3

**Full parent wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L11. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure.

**Parent scenario:** cafetran-scenario-3

**Full parent wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L11. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures.

**Parent scenario:** cafetran-scenario-3

**Full parent wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L11. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Passing a generic XLIFF unit test is insufficient.

**Parent scenario:** cafetran-scenario-3

**Full parent wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant.

**Parent scenario:** cafetran-scenario-4

**Full parent wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target.

**Parent scenario:** cafetran-scenario-4

**Full parent wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language.

**Parent scenario:** cafetran-scenario-4

**Full parent wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L11. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors.

**Parent scenario:** cafetran-scenario-4

**Full parent wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Current synonym persistence must not be mistaken for synonym matching.

**Parent scenario:** cafetran-scenario-4

**Full parent wording:** **Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

**Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings.

**Parent scenario:** cafetran-scenario-5

**Full parent wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L11. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Configure two research resources and query a selected term with one action.

**Parent scenario:** cafetran-scenario-5

**Full parent wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L11. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation.

**Parent scenario:** cafetran-scenario-5

**Full parent wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L11. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Keep this integration opt-in and preserve a fully offline workflow with local references.

**Parent scenario:** cafetran-scenario-5

**Full parent wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## cafetran-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L11. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Parent scenario:** cafetran-scenario-5

**Full parent wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

