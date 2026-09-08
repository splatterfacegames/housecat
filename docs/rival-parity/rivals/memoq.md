# memoq: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/memoq.md). This page preserves all **35** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## memoq-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Professional editing

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Professional editing | Desktop editor offers automatic saving, locking, insertion shortcuts and tracked revisions. [Grid](https://docs.memoq.com/current/en/Workspace/the-grid.html) | `src/components/editor/TargetEditor.tsx:84` inserts missing tags; `:172` confirms; `:232` toggles locks; `:430` uses a textarea with browser spellcheck. No interaction, IME, accessibility or recovery trial performed. | **Partial**: concrete editing tools; professional ergonomics and durability unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM lookup and context

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM lookup and context | Desktop TMs offer 101% text-flow **or ID** context, and 102% combining running text and identifiers. [New TM](https://docs.memoq.com/current/en/Workspace/new-translation-memory.html) | `crates/housecat-core/src/core/tm_engine.rs:99` implements context/exact/fuzzy lookup and `:357` concordance. `core/context.rs:23` uses both neighbors for 102%; `:49` preceding text for 101%. | **Proven implementation**, but matching percentages have different semantics; the same number does not establish parity. ID-context equivalence is **unverified**.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM portability and custody

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM portability and custody | Desktop TM creation supports custom fields and TMX migration. [New TM](https://docs.memoq.com/current/en/Workspace/new-translation-memory.html) | `crates/housecat-core/src/services/tmx_io.rs:96` imports just text/languages into new units; `:164` exports without a master/export-policy check; `:169` requests at most 100,000 units; `:188` emits empty properties. | **Partial**: text exchange exists, but context/voice metadata and large-corpus completeness are not preserved by this service. Claimed master protection is not established here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology matching

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology matching | Desktop term entries have variants, per-term case options, exact/prefix/fuzzy/custom matching and target-side QA matching. Shared entries require modify permission. [Term entry](https://docs.memoq.com/current/en/Workspace/edit-term-base-entry.html) | `crates/housecat-core/src/models/glossary.rs:54` models definitions, synonyms, forbidden forms and status; `:125` matches the primary source term by substring or word boundary; `:171` checks forbidden target substrings. These functions do not consume source synonyms. | **Partial**: rich fields exceed the inspected matching behavior. Morphology and shared permissions are not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Automated QA and delivery control

**Accountable rival lead:** L06. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Automated QA and delivery control | Desktop QA produces a browsable report; project managers can separate reports by translator. [Run QA](https://docs.memoq.com/current/en/Workspace/run-qa.html). Translation export is blocked for document errors. [Export](https://docs.memoq.com/current/en/Workspace/project-home-translations-tpro.html) | `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, placeholder, number, length and other checks; `:50` adds batch consistency. `src-tauri/src/commands/qa.rs:32` calls this engine. `commands/file.rs:461` exports without QA invocation. | **Partial**: real checks, but no equivalent delivery gate in the inspected export route. No glossary repository input appears in this batch QA path.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Reviewer revisions and LQA

**Accountable rival lead:** L06. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Reviewer revisions and LQA | Desktop supports attributed tracked edits, rejection with an LQA model, and certain exports containing markup. [Grid](https://docs.memoq.com/current/en/Workspace/the-grid.html) | `crates/housecat-core/src/db/revision_repo.rs:49` stores segment snapshots; `src/components/editor/SegmentHistoryPanel.tsx:380` compares revisions and `:509` restores one. Source search found no LQA or tracked-change acceptance workflow. | **Partial**: history/diff/restore exists; per-edit accept/reject and scored LQA are **missing in inspected surfaces**.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Office and game spreadsheets

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Office and game spreadsheets | Desktop imports configurable bilingual Excel/CSV with comments and context IDs. Multi-target combined export requires project-manager licensing. [Spreadsheet filter](https://docs.memoq.com/current/en/Workspace/multilingual-excel-and-delimit.html) | `crates/housecat-core/src/parser/mod.rs:61` dispatches DOCX import but no XLSX import; `:99` has no DOCX/XLSX writer. `parser/csv.rs:54` provides source/target/ID/speaker/context/length columns. `models/project.rs:22` has one target language. | **Partial**: CSV foundation; XLSX and DOCX delivery **missing** in canonical dispatch. Do not attribute multi-target PM features to standalone translator pro.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Bilingual and package handoff

**Accountable rival lead:** L06. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Bilingual and package handoff | Translator pro supports bilingual RTF/Word/XLIFF, memoQ XLIFF exchange, and package/server task context. [Projects and export](https://docs.memoq.com/current/en/Workspace/project-home-translations-tpro.html) | `src-tauri/src/commands/file.rs:493` writes XLIFF/SDLXLIFF. `crates/housecat-core/src/parser/mod.rs:157` projects segments with `state: None`, empty notes and no languages. No memoQ package importer/returner found; an `mqxliff` Git extension entry is not format support. | **Partial**: generic bilingual output; native memoQ handoff **missing/unverified**, with metadata loss visible in the projection.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Narrative/game context

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Narrative/game context | memoQ documents game workflows, content updates and MT integrations, but inspected sources do not establish a native character-phase model. [Game localization](https://www.memoq.com/solutions/game-localization/) | `crates/housecat-core/src/services/voice.rs:475` creates explicit phase boundaries; `:980` retrieves scoped examples; `core/tm_engine.rs:177` demotes out-of-scope exact matches. Tests at `:633` and `:679` exercise disabling voice and leaving context matches untouched. | **Proven implementation** for inspected scope rules; relative translation quality is **unverified**. Context matches intentionally bypass voice checks.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Continuous updates and teams

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Continuous updates and teams | TMS Content Connector automates watch-folder import/export and changed strings; it is a server module, not a standalone translator pro entitlement. [Game localization](https://www.memoq.com/solutions/game-localization/) | `crates/housecat-core/src/watcher/mod.rs:49` watches project files; `git/repo.rs:408` stages changes; `src-tauri/src/commands/file.rs:200` reimports. No equivalent assignment/permission/conflict workflow was established. | **Partial** for local updates; TMS team parity **unverified**. Git operations alone do not prove multiuser CAT coordination.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract.

**Parent scenario:** memoq-scenario-1

**Full parent wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments.

**Parent scenario:** memoq-scenario-1

**Full parent wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives.

**Parent scenario:** memoq-scenario-1

**Full parent wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Unsupported metadata must produce a specific preflight result.

**Parent scenario:** memoq-scenario-1

**Full parent wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Parent scenario:** memoq-scenario-1

**Full parent wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term.

**Parent scenario:** memoq-scenario-2

**Full parent wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring.

**Parent scenario:** memoq-scenario-2

**Full parent wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report.

**Parent scenario:** memoq-scenario-2

**Full parent wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

A configured error gate must block delivery until issues are fixed or explicitly resolved.

**Parent scenario:** memoq-scenario-2

**Full parent wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Parent scenario:** memoq-scenario-2

**Full parent wording:** **Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

**Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

It must return safely.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

This is a source-derived failure prediction, not a reproduced test result.

**Parent scenario:** memoq-scenario-3

**Full parent wording:** **Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another.

**Parent scenario:** memoq-scenario-4

**Full parent wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another. Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work. Preserve this across restart and an offline handoff. Existing snapshot restoration cannot express that workflow. Team coordination can be on-premises or file-based; a hosted service is not required.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work.

**Parent scenario:** memoq-scenario-4

**Full parent wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another. Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work. Preserve this across restart and an offline handoff. Existing snapshot restoration cannot express that workflow. Team coordination can be on-premises or file-based; a hosted service is not required.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Preserve this across restart and an offline handoff.

**Parent scenario:** memoq-scenario-4

**Full parent wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another. Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work. Preserve this across restart and an offline handoff. Existing snapshot restoration cannot express that workflow. Team coordination can be on-premises or file-based; a hosted service is not required.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Existing snapshot restoration cannot express that workflow.

**Parent scenario:** memoq-scenario-4

**Full parent wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another. Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work. Preserve this across restart and an offline handoff. Existing snapshot restoration cannot express that workflow. Team coordination can be on-premises or file-based; a hosted service is not required.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Team coordination can be on-premises or file-based; a hosted service is not required.

**Parent scenario:** memoq-scenario-4

**Full parent wording:** **Provide an actual reviewer return loop.** Translator completes ten segments; reviewer edits two, rejects one with an error category/severity and annotates another. Translator sees attributed changes, accepts one edit, rejects another, resolves the issue and returns the file without losing other work. Preserve this across restart and an offline handoff. Existing snapshot restoration cannot express that workflow. Team coordination can be on-premises or file-based; a hosted service is not required.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence.

**Parent scenario:** memoq-scenario-5

**Full parent wording:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence. Then request export of a non-exportable master through every desktop/headless route: reject before file creation. Confirm imported metadata still produces the intended match ordering. The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Then request export of a non-exportable master through every desktop/headless route: reject before file creation.

**Parent scenario:** memoq-scenario-5

**Full parent wording:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence. Then request export of a non-exportable master through every desktop/headless route: reject before file creation. Confirm imported metadata still produces the intended match ordering. The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Confirm imported metadata still produces the intended match ordering.

**Parent scenario:** memoq-scenario-5

**Full parent wording:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence. Then request export of a non-exportable master through every desktop/headless route: reject before file creation. Confirm imported metadata still produces the intended match ordering. The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## memoq-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

**Parent scenario:** memoq-scenario-5

**Full parent wording:** **Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence. Then request export of a non-exportable master through every desktop/headless route: reject before file creation. Confirm imported metadata still produces the intended match ordering. The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

