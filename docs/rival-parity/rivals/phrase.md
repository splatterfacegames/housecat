# phrase: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/phrase.md). This page preserves all **43** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## phrase-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Desktop and disconnected operation

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Desktop and disconnected operation | Desktop editor can work offline, but TM, TB, MT and QA access is limited; preview requires connectivity. Desktop entered maintenance in October 2025, with critical/security fixes only. [Desktop](https://support.phrase.com/hc/en-us/articles/5709683873052-CAT-Desktop-Editor-TMS), [editor lifecycle](https://support.phrase.com/hc/en-us/articles/5709683847964-CAT-Editor-TMS) | **Implemented architecture; runtime offline acceptance unverified.** Local database initialization at `crates/housecat-core/src/init.rs:37`; local QA engine at `crates/housecat-core/src/core/qa_engine.rs:21`; local TM engine at `crates/housecat-core/src/core/tm_engine.rs:99`; Ollama defaults to localhost at `crates/housecat-core/src/mt/ollama.rs:20`. HouseCat does not need a hosted TMS architecture to close the gaps below.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Editor productivity

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Editor productivity | Filtering, find/replace, supported-language spellchecking, autocomplete, keyboard insertion of suggestions. [Editor](https://support.phrase.com/hc/en-us/articles/5709683847964-CAT-Editor-TMS), [CAT pane](https://support.phrase.com/hc/en-us/articles/5709683926812-CAT-Pane-TMS) | **Partial.** Regex search/replace with preview exists at `src/components/editor/FindReplaceDialog.tsx:35`; shortcuts at `src/hooks/useKeyboardShortcuts.ts:629`; target editor enables browser/webview spellcheck at `src/components/editor/TargetEditor.tsx:454`. That flag does not establish managed dictionaries, supported languages, or Phrase-equivalent autocomplete. Store tests cover match insertion and confirm/navigation at `src/stores/editorStore.test.ts:9` and `:15`, not the whole professional editing experience.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM and contextual matching

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM and contextual matching | Exact versus contextual matches; contextual matching can use neighboring segments or segment keys, chosen by import settings. Wrapper-tag asymmetry can downgrade exact matches. [TM context](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS) | **Implemented core; partial equivalence.** `crates/housecat-core/src/core/context.rs:23` and `:49` implement 102% for two neighbors and 101% for the preceding neighbor; `crates/housecat-core/src/services/tm_match.rs:263` integrates matching and `:293` concordance. These percentages are not the same semantics as Phrase's 101%. Key-based context and equivalent wrapper-tag scoring were not established. Existing context test assertion at `crates/housecat-core/src/core/tm_engine.rs:707` is evidence of intended behavior, not a test run.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Batch reuse / pretranslation

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Batch reuse / pretranslation | Applies TM, non-translatables and MT before linguist editing; configurable settings determine application. [Pretranslation](https://support.phrase.com/hc/en-us/articles/5709717749788-Pre-translation-TMS) | **Partial.** Shared service at `crates/housecat-core/src/services/pretranslate.rs:167` skips locked/already-translated segments and applies match policy. However, its `TmContext` sets both neighboring sources to `None` at `:231`, preventing the engine's neighbor-context tiers in this path. Classifier tests start at `:327`; they do not establish that real batch lookups supply context.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Repetition handling

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Repetition handling | Explicit repetition identity, automatic propagation, optional confirmation/locking, and per-instance exceptions; plural forms are excluded. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS) | **Partial, with concrete integrity risks.** `src/stores/editorStore.ts:664` identifies repeats by lowercasing and trimming source, without voice scope. Manual propagation at `:680` starts drafts; batch propagation at `:777` exists. Undo at `:735` clears targets instead of restoring previous targets/statuses. No equivalent persistent repetition exception is established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Mechanical QA and delivery gates

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Mechanical QA and delivery gates | Instant/manual QA, terminology and spelling checks, custom source/target regex checks; mandatory QA can block completion, and instant QA issues prevent TM saving until resolved. [QA](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS) | **Partial.** Real numbers/placeholders/tags and batch consistency checks at `crates/housecat-core/src/core/qa_engine.rs:162` and `:50`; tests at `:1099` through `:1135`. But missing/forbidden terminology IDs return `None` at `:188`, and unknown/custom IDs fall through at `:190`. `QaProfile` has blocking fields at `crates/housecat-core/src/models/qa.rs:16`, while `src-tauri/src/commands/segment.rs:66` directly confirms to Reviewed and `src/stores/editorStore.ts:428` calls it without QA gating. A profile field is not enforcement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology assistance

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology assistance | CAT pane includes term-base suggestions and notes/usage metadata. QA can validate against the term base. [CAT pane](https://support.phrase.com/hc/en-us/articles/5709683926812-CAT-Pane-TMS), [QA](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS) | **Partial.** Glossary CRUD at `src-tauri/src/commands/glossary.rs:58` and pattern-aware highlighting at `src/components/editor/GlossaryHighlighter.tsx:231`. This is useful lookup support, but does not overcome the QA engine's explicit missing terminology implementation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** In-context document preview

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

In-context document preview | Source/target preview with navigation in both directions; supported formats include HTML, Markdown and Word. Phrase explicitly says rendering is approximate and unsupported formats receive no preview. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS) | **Missing rendered document preview in inspected implementation.** Neighbor text is returned at `src-tauri/src/commands/segment.rs:91`; preview settings exist at `src-tauri/src/commands/settings.rs:14`, but searches of editor/components and commands found no mapped document renderer. `src/components/editor/SegmentHistoryPanel.tsx:155` previews revision text, not document layout.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Review stages and change comparison

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Review stages and change comparison | Ordered workflow stages with assigned linguists, stage-specific TMs and defined propagation; changes pane and export of workflow changes. Edited/confirmed later stages stop lower-stage propagation. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [tracking changes](https://support.phrase.com/hc/en-us/articles/5709684292764-Tracking-Changes-TMS) | **Partial.** Reviewed/Approved statuses at `crates/housecat-core/src/models/segment.rs:176`; revisions stored and listed at `crates/housecat-core/src/db/revision_repo.rs:130` and `:184`; history panel at `src/components/editor/SegmentHistoryPanel.tsx:7`. No separate stage versions, reviewer assignment, or review-stage propagation policy was found. Revision history is not a structured handoff workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Linguistic quality assessment

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Linguistic quality assessment | Human assessment profiles use MQM-based categories, weights, severity penalties and a pass/fail threshold; availability depends on plan. [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS) | **Missing structured LQA in inspected implementation.** Segment notes exist at `crates/housecat-core/src/models/segment.rs:273`, and QA severities at `crates/housecat-core/src/models/qa.rs:101`; neither supplies weighted human error annotations, review disputes or an LQA score/report.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Automation and continuous content

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Automation and continuous content | Templates, services and due-date schemes automate project creation; GitHub connector supports monitored content, with a separately documented beta connector. [Automation](https://support.phrase.com/hc/en-us/articles/5709631713820-Automation-TMS), [GitHub](https://support.phrase.com/hc/en-us/articles/5709656771356-GitHub-TMS) | **Partial; enterprise breadth is separate scope.** `crates/housecat-core/src/watcher/mod.rs:49` watches local project directories; MCP has project creation at `crates/housecat-headless/src/mcp/server.rs:843`, segment update at `:966`, and QA at `:1123`. This is genuine local automation capability, not proof of unattended end-to-end import/review/export orchestration, resumable jobs, or enterprise connector parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-cap-12

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Narrative context

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Narrative context | Phrase documents surrounding-text and key-based TM context; this does not establish an explicit character/phase voice model. [TM context](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS) | **Implemented specialized capability; competitive uniqueness unverified.** Explicit boundaries at `crates/housecat-core/src/services/voice.rs:475`, segment scope at `:938`, and scoped few-shot examples at `:980` support narrative translation. This is potentially differentiated, but repetition operations do not show the same scope protection. No claim that Phrase cannot approximate this through configuration is justified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term.

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`.

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Confirm through both desktop and headless entry points.

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason.

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox.

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-1-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Parent scenario:** phrase-scenario-1

**Full parent wording:** **Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation.

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Propagate from the first segment, select an already translated eligible destination, then undo.

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo.

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Inject a failed destination write: only successful writes may appear applied in UI.

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue.

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-2-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Parent scenario:** phrase-scenario-2

**Full parent wording:** **Protect repetition propagation and make undo exact.** In one local project create exact repeats, `US` versus `us`, the same line spoken by two characters/phases, a locked repeat, and a repeat with an existing reviewed translation. Propagate from the first segment, select an already translated eligible destination, then undo. Acceptance: explicit case/context identity policy; voice mismatches excluded by default; persistent exceptions; locked/approved content protected; exact previous target and status restored on undo. Inject a failed destination write: only successful writes may appear applied in UI. Current propagation updates local state for all requested destinations even when individual writes fail (`src/stores/editorStore.ts:701`), compounding the undo issue. Phrase's explicit exceptions and identity rules establish the practical comparison. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import a three-segment file whose middle segment matches one TU's neighbors.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Include first/last-segment boundaries.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Batch service currently supplies no neighbors despite core support.

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-3-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Parent scenario:** phrase-scenario-3

**Full parent wording:** **Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions.

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Edit one label, select each grid segment, and click each rendered label.

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets.

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Start with HTML/Markdown; add DOCX only with explicit fidelity limits.

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

The existing preview settings and neighbor text do not meet this scenario.

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-4-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Parent scenario:** phrase-scenario-4

**Full parent wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error.

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Translator subsequently changes a previously reviewed segment.

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score.

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

This can be a sequential local project/package workflow with no hosted accounts.

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Existing statuses and history should be reused, but cannot by themselves preserve stage ownership.

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## phrase-scenario-5-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Parent scenario:** phrase-scenario-5

**Full parent wording:** **Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

