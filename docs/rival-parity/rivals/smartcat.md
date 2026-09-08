# smartcat: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/smartcat.md). This page preserves all **44** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## smartcat-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Bilingual CAT editing

**Accountable rival lead:** L12. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Bilingual CAT editing | Editor combines source/target segments, resource matches, confirmation, QA, comments and revision tabs. [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Implemented, runtime unverified:** editor view and confirmation store paths at `src/components/views/EditorView.tsx:190` and `src/stores/editorStore.ts:429`. Existing `src/stores/editorStore.test.ts:15` mocks confirmation and tests navigation; it does not establish a complete backend workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM lookup and concordance

**Accountable rival lead:** L12. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM lookup and concordance | TM suggestions and project-TM source/target concordance are exposed in the editor. [Resource guide](https://help.smartcat.com/managing-linguistic-resources-in-the-editor/), [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Implemented:** shared matching/concordance in `crates/housecat-core/src/services/tm_match.rs:263` and `:293`, engine fuzzy matching at `crates/housecat-core/src/core/tm_engine.rs:258`. Voice-sensitive matching tests at `services/tm_match.rs:473` show a narrower distinctive capability; they do not benchmark retrieval quality against Smartcat.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Learning from confirmed work

**Accountable rival lead:** L12. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Learning from confirmed work | Confirmation writes to the selected writable TM; one writable TM is allowed per language pair, and changing it affects subsequent confirmations. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/) | **Missing automatic path:** `src-tauri/src/commands/segment.rs:66` updates Reviewed status only. `crates/housecat-core/src/services/tm_write.rs:3` explicitly records the absence of automatic confirm-to-TM; `:106` provides explicit segment-to-TM insertion. A capable lookup engine cannot compensate for a memory that does not automatically learn approved work.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology and mechanical QA

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology and mechanical QA | Automated checks cover terminology, spelling, punctuation, formatting and consistency; policy can ignore, warn, or require correction. [QA guide](https://help.smartcat.com/quality-assurance/) | **Partial:** `crates/housecat-core/src/core/qa_engine.rs:50` runs batch consistency; `:188` and `:189` return `None` for missing/forbidden terminology. `src-tauri/src/commands/qa.rs:13` constructs the engine without glossary context. Browser spellcheck is enabled at `src/components/editor/TargetEditor.tsx:454`, which does not establish language-aware batch spelling QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Blocking review on QA

**Accountable rival lead:** L12. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Blocking review on QA | Project policy distinguishes mandatory correction from warnings. [QA guide](https://help.smartcat.com/quality-assurance/) | **Missing in confirmation path:** `src-tauri/src/commands/segment.rs:66` does not invoke QA before marking Reviewed; `src/stores/editorStore.ts:867` confirms segments in a loop. QA result display is insufficient evidence of a release gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** MT/AI configuration

**Accountable rival lead:** L12. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

MT/AI configuration | Profiles select TMs, glossaries, and prioritized engines by language pair; fallback is configurable. Style instructions live in LLM presets. Profiles currently cannot be combined with a project template at creation. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/) | **Partial:** DeepL, OpenAI, Ollama, and compatible endpoints have concrete commands (`src-tauri/src/commands/mt.rs:14`, `:42`, `:65`, `:138`). Custom batch prompts and project/character context exist in `src/lib/batchTranslationApi.ts:274` and `:409`. This does not establish a reusable, language-pair-specific asset/engine/fallback profile. Basic DeepL/Ollama requests have empty glossary hints (`commands/mt.rs:35`, `:80`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** AI-assisted review

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

AI-assisted review | A Reviewer Coworker can be assigned a Review task, suggest corrections, confirm segments, and expose changes in Revisions. This is documented workflow, not independent proof of accuracy or labor savings. [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/) | **Partial building blocks, dedicated reviewer unverified:** translation revisions store prompt/source metadata (`crates/housecat-core/src/db/revision_repo.rs:94`, `:130`); batch code generates translations (`src/lib/batchTranslationApi.ts:267`). No assigned reviewer stage, reviewer acceptance workflow, or quality measurement was established. Translation/chat access alone does not establish reviewer parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Human handoff and permissions

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Human handoff and permissions | Managers configure stages/deadlines and assign document segment ranges; split assignments prevent editing other assignees' ranges. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/) | **Partial:** status enums (`crates/housecat-core/src/models/segment.rs:173`), locking (`src-tauri/src/commands/segment.rs:77`) and Git checkpoints (`src-tauri/src/commands/git.rs:75`) exist. The inspected project/segment schema (`crates/housecat-core/src/db/schema.rs:141`, `:179`) and commands do not establish stage owners, identity-based range permissions, or concurrent reviewer handoff.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Comments and revision evidence

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Comments and revision evidence | Segment/document comments support communication; the editor exposes who changed text and when. [Comments](https://help.smartcat.com/interact-with-comments/), [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Partial:** notes persist through `src-tauri/src/commands/segment.rs:114`; revision creation occurs on changed target text (`crates/housecat-core/src/db/segment_repo.rs:193`). `SegmentNote` has optional author (`models/segment.rs:275`), but the add-note command supplies no user identity. Authenticated discussion, notifications and reviewer accountability are not established by these fields.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Working across documents

**Accountable rival lead:** L12. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Working across documents | Multi-document mode provides combined views and cross-document filters, search and replace. [Multi-document mode](https://help.smartcat.com/multi-documents-work-mode-in-editor/) | **Partial:** project search/replace exists (`src-tauri/src/commands/segment.rs:193`, `:275`), while the editor loads one file's segments (`src/stores/editorStore.ts:168`). No unified multi-file editor was established. A project-wide search endpoint is not the same interaction.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Import, translation and deliverable

**Accountable rival lead:** L12. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Import, translation and deliverable | DOCX/XLSX/PPTX, XLIFF, subtitle and other format workflows are documented; Smartcat explicitly cautions that complex Office documents may need post-processing. [Formats](https://help.smartcat.com/supported-file-formats/) | **Partial:** actual dispatch, not format enums, controls support (`crates/housecat-core/src/parser/mod.rs:54`, `:88`). DOCX can be read but has no shared write arm; XLSX/PPTX lack parse arms and reach Unsupported. Existing PO/XLIFF/subtitle roundtrip tests (`parser/roundtrip_tests.rs:48`, `:137`, `:285`) establish intended coverage, not executed success or Office parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-cap-12

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local operation and control of assets

**Accountable rival lead:** L12. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local operation and control of assets | Reviewed documentation describes a hosted workspace and uploaded documents; no on-premise distribution was verified. [File workflow](https://help.smartcat.com/how-to-translate-a-file/) | **Implemented local foundation; protection claims limited:** local SQLite initialization at `crates/housecat-core/src/init.rs:37` and optional providers in `mt/mod.rs:3`. However, `services/tmx_io.rs:164` exports a TM without a visible Master/allow-export check and caps selection at 100,000 units. Local storage must not be presented as proof of enforced export protection or complete backup portability.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM.

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Translate and confirm “Open the door.”, then open a second file containing that source.

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

It must offer the saved translation without explicit TM insertion or TMX export/import.

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry.

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Current failure mechanism is the status-only confirmation command.

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-1-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L12. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Parent scenario:** smartcat-scenario-1

**Full parent wording:** **Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Configure terminology/tag errors as blocking.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Add a warning-only rule to prove severity is respected.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-2-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Parent scenario:** smartcat-scenario-2

**Full parent wording:** **Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage.

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

A must be unable to modify B's assigned range

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

C must see changes, return a segment with an attributable comment, and approve the correction without losing history.

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Reopen the project to verify durable attribution.

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite.

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators.

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-3-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L12. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Parent scenario:** smartcat-scenario-3

**Full parent wording:** **Make translator-to-reviewer handoff attributable and enforceable.** On an on-premises project, assign translator A segments 1–10, translator B 11–20, and reviewer C the review stage. A must be unable to modify B's assigned range; C must see changes, return a segment with an attributable comment, and approve the correction without losing history. Reopen the project to verify durable attribution. Test simultaneous changes to the same segment and require a visible conflict rather than silent overwrite. Git branches may support a deliberate asynchronous implementation, but stage ownership and acceptance must remain understandable to translators. Smartcat documents range restrictions and staged tasks; it does not prove conflict semantics beyond that. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint.

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Translate three segments, including one deliberately wrong term and one ambiguous sentence.

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval.

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch.

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Persist the profile and decisions across restarts.

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-4-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Parent scenario:** smartcat-scenario-4

**Full parent wording:** **Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences.

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable.

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects.

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Add XLSX/PPTX only after the first promised format completes this loop.

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Also reopen a supported XLIFF deliverable to check inline tags and states.

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Smartcat documents Office support with caveats

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## smartcat-scenario-5-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L12. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Parent scenario:** smartcat-scenario-5

**Full parent wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

