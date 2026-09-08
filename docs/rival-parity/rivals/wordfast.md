# wordfast: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/wordfast.md). This page preserves all **37** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## wordfast-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local/on-prem operation

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local/on-prem operation | Pro is standalone; local TMs are documented. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented locally; on-prem shared service unverified.** `crates/housecat-core/src/init.rs:37` opens a local SQLite database and supports an explicit database path. This does not establish safe multiuser database sharing or administrative deployment.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Transcheck structural QA

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Transcheck structural QA | Transcheck advertises numbers, punctuation and placeable checks. [Product](https://www.wordfast.com/products/wordfast_pro) | **Implemented, parity unverified.** `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, placeholder, number, punctuation, length and other rules; `:50` adds batch inconsistencies. `src-tauri/src/commands/qa.rs:32` runs project-wide QA. Inspected unit cases begin at `qa_engine.rs:1102`; not executed.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology QA and prohibited terms

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology QA and prohibited terms | Pro documents glossaries, blocklists and terminology consistency checks. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm), [Product](https://www.wordfast.com/products/wordfast_pro) | **Missing enforcement.** `crates/housecat-core/src/core/qa_engine.rs:188` and `:189` return `None` for missing and forbidden terminology. `src-tauri/src/commands/qa.rs:24` constructs the engine without glossary context. Stored forbidden terms do not make these checks operational.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Spelling, live QA and reports

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Spelling, live QA and reports | Pro advertises real-time Transcheck including spelling and grammar; its help documents report generation. [Product](https://www.wordfast.com/products/wordfast_pro), [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `src/components/editor/TargetEditor.tsx:454` requests webview spellchecking. `src/components/qa/QAPanel.tsx:65` checks a saved segment by ID, with an effect at `:74`; this does not prove as-you-type checking of unsaved text. `src/components/qa/BatchQaDialog.tsx:278` shows batch results, but no report export action was found. No dictionary-based batch spelling or grammar rule appears in `qa_engine.rs:162`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Editing and segment operations

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Editing and segment operations | Pro documents split/merge, source editing, locks, filters and history. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `src/components/editor/TargetEditor.tsx:430` is a textarea; `:81` inserts missing tags. `src-tauri/src/commands/segment.rs:44`, `:77`, `:114`, `:193`, `:275` implement target changes, locks, notes, search and replacement. No segment split/merge operation was found in these commands or the editor UI.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology authoring and recognition

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology authoring and recognition | Pro offers glossary editing, term insertion, search and synonyms. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented core, partial interoperability.** `src-tauri/src/commands/glossary.rs:58` adds entries and `:103` finds matching terms. `crates/housecat-core/src/db/glossary_repo.rs:228` implements matching with case-sensitive and exact-match branches. TBX parser presence alone does not establish a complete UI import/export workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM leverage and concordance

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM leverage and concordance | Pro documents local/remote TMs, lookup and context matches. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented locally; remote multiuser parity unverified.** `crates/housecat-core/src/services/tm_match.rs:263` performs lookup and `:293` concordance; the hierarchy includes preceding/following context. Voice-specific ranking is tested in source at `core/tm_engine.rs:529`, but those tests were not run.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM portability and ownership

**Accountable rival lead:** L10. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM portability and ownership | Pro documents local TM import/export. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Partial.** `crates/housecat-core/src/services/tmx_io.rs:64` imports TMX; `:164` exports it. Export fetches at most 100,000 units at `:170` and writes empty unit properties at `:188`. This path has no visible Master-TM/exportability check. Do not claim comprehensive TM preservation or enforced career-TM protection from the architectural description.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Native file filters and delivery

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Native file filters and delivery | Pro lists Office, InDesign, FrameMaker, HTML/XML and Windows PDF support. [Product](https://www.wordfast.com/products/wordfast_pro) | **Partial; major delivery gap.** `crates/housecat-core/src/parser/mod.rs:54` dispatches DOCX import and multiple localization/subtitle parsers, but `:88` has no DOCX writer, and `parser/docx.rs:177` explicitly rejects writing. XLSX/PPTX/IDML/PDF lack dispatch; generic XML explicitly fails at `parser/mod.rs:74`. `src-tauri/src/commands/file.rs:492` offers selected translated formats, not native DOCX output.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Package exchange

**Accountable rival lead:** L10. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Package exchange | Pro documents package import/export and SDL packages; multilingual packages are advertised. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm), [Product](https://www.wordfast.com/products/wordfast_pro) | **Missing.** Inspection of `src-tauri/src/commands/file.rs:45` and `crates/housecat-core/src/parser/mod.rs:54` shows ordinary file parsing, not GLP or SDLPPX handling. Searches found no package import/export service. SDLXLIFF support must not be represented as SDL package support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Review, preview and handoff

**Accountable rival lead:** L10. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Review, preview and handoff | Pro documents bilingual export/import, document previews and chained files. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Missing compared workflow.** `src-tauri/src/commands/file.rs:492` has no bilingual reviewer-document export; no corresponding reviewed-document import or Office/live document preview was found. A source/target grid and notes (`commands/segment.rs:114`) do not establish external review roundtripping.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-cap-12

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Optional MT

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Optional MT | Pro integrates multiple MT engines. [Product](https://www.wordfast.com/products/wordfast_pro) | **Implemented provider paths; comparative quality unverified.** `crates/housecat-core/src/mt/ollama.rs:20` defaults to a local endpoint and `:61` implements translation; `mt/openai_compat.rs:14` supplies an LM Studio endpoint. `mt/openai.rs:33` supports an alternate compatible server. These fit optional local or cloud MT without changing the local CAT storage requirement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Run both segment and project QA.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Detach the glossary and require those glossary-specific warnings to disappear.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-1-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L10. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Both UI and headless calls must agree.

**Parent scenario:** wordfast-scenario-1

**Full parent wording:** **Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX.

**Parent scenario:** wordfast-scenario-2

**Full parent wording:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX. Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption. Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats. Preserve unsupported content or explicitly reject the input before translation begins.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption.

**Parent scenario:** wordfast-scenario-2

**Full parent wording:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX. Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption. Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats. Preserve unsupported content or explicitly reject the input before translation begins.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats.

**Parent scenario:** wordfast-scenario-2

**Full parent wording:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX. Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption. Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats. Preserve unsupported content or explicitly reject the input before translation begins.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L10. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Preserve unsupported content or explicitly reject the input before translation begins.

**Parent scenario:** wordfast-scenario-2

**Full parent wording:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX. Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption. Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats. Preserve unsupported content or explicitly reject the input before translation begins.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import in HouseCat, translate, export a return package, and reopen in Pro.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Require file identities, tags, languages, target text and required resources to survive.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Repeat with an SDLPPX fixture and the documented return workflow.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Verify that unrelated local TMs are excluded.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L10. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Merely opening extracted XLIFF is a failing result for this gate.

**Parent scenario:** wordfast-scenario-3

**Full parent wording:** **Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport.

**Parent scenario:** wordfast-scenario-4

**Full parent wording:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport. Require exactly those two targets to change, stable segment IDs and preserved tags/comments. Separately split one sentence, merge it back, save/reopen and verify target text, ordering, history and native output. Require a documented conflict result if both the reviewer and translator changed the same segment.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Require exactly those two targets to change, stable segment IDs and preserved tags/comments.

**Parent scenario:** wordfast-scenario-4

**Full parent wording:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport. Require exactly those two targets to change, stable segment IDs and preserved tags/comments. Separately split one sentence, merge it back, save/reopen and verify target text, ordering, history and native output. Require a documented conflict result if both the reviewer and translator changed the same segment.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L13. **Support:** L02,L08,L10.

**Dependencies:** team and automation boundary

**Exact source wording:**

Separately split one sentence, merge it back, save/reopen and verify target text, ordering, history and native output.

**Parent scenario:** wordfast-scenario-4

**Full parent wording:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport. Require exactly those two targets to change, stable segment IDs and preserved tags/comments. Separately split one sentence, merge it back, save/reopen and verify target text, ordering, history and native output. Require a documented conflict result if both the reviewer and translator changed the same segment.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Require a documented conflict result if both the reviewer and translator changed the same segment.

**Parent scenario:** wordfast-scenario-4

**Full parent wording:** **Implement reviewer handoff and essential segment editing.** Export a fixture with ten segments, tags and notes to a reviewer-readable bilingual document; change two targets and add one comment externally, then reimport. Require exactly those two targets to change, stable segment IDs and preserved tags/comments. Separately split one sentence, merge it back, save/reopen and verify target text, ordering, history and native output. Require a documented conflict result if both the reviewer and translator changed the same segment.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce.

**Parent scenario:** wordfast-scenario-5

**Full parent wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Save and run project QA; require the same findings.

**Parent scenario:** wordfast-scenario-5

**Full parent wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear.

**Parent scenario:** wordfast-scenario-5

**Full parent wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character.

**Parent scenario:** wordfast-scenario-5

**Full parent wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## wordfast-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L10. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

This last risk is inferred from code, not a reproduced failure.

**Parent scenario:** wordfast-scenario-5

**Full parent wording:** **Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

