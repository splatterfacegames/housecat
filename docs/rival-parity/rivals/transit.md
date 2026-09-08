# transit: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/transit.md). This page preserves all **30** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## transit-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local deployment

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local deployment | Standalone, LAN shared-resource, host/client, and Terminal Server installation patterns are documented; server licensing applies to relevant network configurations. Historical architecture, not a present OS compatibility guarantee. [SP9 Product Guide, pp. 11–15](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Implemented, local desktop storage.** SQLite file database, WAL, connection pool: `crates/housecat-core/src/db/connection.rs:37`. **Unverified** as a concurrent multiuser on-prem server; sharing a SQLite file is not equivalent to a supported server product.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Reference corpus and context

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Reference corpus and context | File-system reference files/folders retain structural and textual context; the older Feature Guide distinguishes this from the server TM container. [STAR Feature Guide, historical search excerpt](https://www.star-spain.com/sites/default/files/TransitNXT_FeatureGuide_ENG.pdf) | **Partial.** TU model stores preceding/following source, origin, metadata and voice keys (`crates/housecat-core/src/models/translation_unit.rs:11`); engine has context 101/102 matches (`crates/housecat-core/src/core/tm_engine.rs:117`). This does not establish a browsable, structurally complete bilingual reference corpus.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Concordance and reuse

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Concordance and reuse | Source/target concordance and insertion of selected concordance text are documented in the 2024 SP16 editor article. [STAR Spain, 17 October 2024](https://www.star-spain.com/en/blog/transittermstar-nxt-tooltips/transit-nxt-what%E2%80%99s-new-sp16-part-1-transit-editor) | **Implemented** concordance through shared service (`crates/housecat-core/src/services/tm_match.rs:293`) and FTS5 query (`crates/housecat-core/src/db/tm_repo.rs:325`). **Unverified** parity in bidirectional exploration and jumping from a result to its original reference document.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Reference preparation and selective distribution

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Reference preparation and selective distribution | Alignment projects and Professional reference/translation extracts are documented; context-based pretranslation is marked CLM-dependent in the historical matrix. [SP9 Product Guide, pp. 7–8](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Partial.** TMX import exists (`crates/housecat-core/src/services/tmx_io.rs:64`), but project commands expose creation/statistics/pretranslation, not an alignment or reference-extract workflow (`src-tauri/src/commands/project.rs:17`, `:259`). Alignment/extract support is **unverified** beyond that inspected surface.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Document filters and delivery

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Document filters and delivery | Current STAR documents DITA, XML, FrameMaker, InDesign and XLIFF; actual filter licenses and format versions require confirmation. [STAR Deutschland, July 2025](https://www.star-deutschland.net/transit-nxt-das-unterschaetzte-cat-tool-das-profis-ueberzeugt/) | **Missing** native DOCX output: `crates/housecat-core/src/parser/docx.rs:177` returns Unsupported; canonical writer also omits DOCX (`crates/housecat-core/src/parser/mod.rs:87`). Import extracts paragraph text (`docx.rs:35`). XLSX/PPTX/DTP are not supported by the inspected canonical parser dispatch (`parser/mod.rs:55`). **Implemented** selected localization/subtitle writers; tests cover PO/JSON/properties/SRT/VTT (`parser/roundtrip_tests.rs:48`, `:72`, `:95`, `:137`, `:166`), not office-layout fidelity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Layout context and preview

**Accountable rival lead:** L09. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Layout context and preview | STAR explicitly documents in-context preview and variant comparison. This is a feature claim, not proof every document renders perfectly. [STAR Deutschland, July 2025](https://www.star-deutschland.net/transit-nxt-das-unterschaetzte-cat-tool-das-profis-ueberzeugt/) | **Partial / unverified.** Virtual bilingual segment grid exists (`src/components/editor/SegmentGrid.tsx:632`), but the inspected DOCX path flattens text (`crates/housecat-core/src/parser/docx.rs:35`). No evidence here establishes synchronized native-layout preview.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology | TermStar supports configurable record criteria/layouts, multimedia, and import/synchronization; edition entitlement still matters. [STAR Romania TermStar](https://star-romania.com/en/produse-star/termstar/) | **Partial.** Rich bilingual term pairs include definitions, examples, synonyms, forbidden forms and status (`crates/housecat-core/src/models/glossary.rs:51`); CRUD and matching IPC exist (`src-tauri/src/commands/glossary.rs:58`, `:103`). Matching is substring/word-boundary based (`models/glossary.rs:133`), not demonstrated linguistic morphology. No multimedia or configurable multilingual concept schema in the inspected model.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Review and QA

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Review and QA | STAR documents desktop review mode, comments, segment history and synchronized error overview. [STAR-authored product profile](https://tam.proz.com/STAR) | **Partial.** Segment notes/status exist (`crates/housecat-core/src/db/segment_repo.rs:291`, `:301`), revision history/diffs have commands (`src-tauri/src/commands/revision.rs:53`, `:86`), and batch QA checks consistency (`crates/housecat-core/src/core/qa_engine.rs:50`). Dedicated review roles, acceptance gates and portable review handback are **unverified**. Generic QA explicitly leaves terminology rules to another context (`qa_engine.rs:188`); do not assume this batch path runs them.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Project packages

**Accountable rival lead:** L09. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Project packages | Professional creates/distributes projects; Freelance Pro and Professional process PPF, memoQ, SDLPPX and XLIFF according to STAR America. SP18 additionally documents Phrase MXLIFF. [Professional](https://www.transitnxt.net/product/transit-nxt-professional/), [Freelance Pro](https://www.transitnxt.net/product/transit-nxt-freelance-pro/), [SP18](https://www.star-deutschland.net/transit-nxt-service-pack-18-smarte-funktionen-fuer-uebersetzungsworkflows-jetzt-verfuegbar/) | **Missing in inspected dispatch**: no PPF/TPF/SDLPPX container handling (`crates/housecat-core/src/parser/mod.rs:55`, `:87`). SDLXLIFF support is present but is not SDLPPX/SDLRPX package interoperability. Project CRUD/pretranslation commands do not establish packing, recipient assignment or handback merging (`src-tauri/src/commands/project.rs:17`).

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Multilingual and large projects

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Multilingual and large projects | Professional is positioned for multilingual project creation/distribution. Historical guide limits target-language creation differently by edition and offers server TM containers. Neither is a throughput benchmark. [Professional product](https://www.transitnxt.net/product/transit-nxt-professional/), [SP9 guide, pp. 7, 10](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Partial; scale unverified.** Project has one `target_lang` (`crates/housecat-core/src/models/project.rs:22`); grid virtualizes rows (`src/components/editor/SegmentGrid.tsx:632`) but store loads all segments (`src/stores/editorStore.ts:168`). TMX export requests at most 100,000 TUs once (`crates/housecat-core/src/services/tmx_io.rs:169`), a concrete corpus-export limitation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Optional MT

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Optional MT | Transit editor MT can be enabled/disabled with data-send confirmation options; newer SP18 documentation adds glossary/terminology controls. MT is not required for local CAT use. [STAR MT instructions, 2018-era](https://www.star-ts.com/transit/using-machine-translation-with-star-transit/), [SP18](https://www.star-deutschland.net/transit-nxt-service-pack-18-smarte-funktionen-fuer-uebersetzungsworkflows-jetzt-verfuegbar/) | **Implemented local-provider foundations.** Ollama defaults to localhost (`crates/housecat-core/src/mt/ollama.rs:20`); LM Studio endpoint exists (`crates/housecat-core/src/mt/openai_compat.rs:14`). Cloud providers also exist. Actual endpoint configuration determines data egress; this review does not certify air-gapped operation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original.

**Parent scenario:** transit-scenario-1

**Full parent wording:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original. Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss. Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers. Current DOCX writer fails before that comparison can happen.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss.

**Parent scenario:** transit-scenario-1

**Full parent wording:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original. Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss. Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers. Current DOCX writer fails before that comparison can happen.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers.

**Parent scenario:** transit-scenario-1

**Full parent wording:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original. Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss. Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers. Current DOCX writer fails before that comparison can happen.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Current DOCX writer fails before that comparison can happen.

**Parent scenario:** transit-scenario-1

**Full parent wording:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original. Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss. Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers. Current DOCX writer fails before that comparison can happen.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph.

**Parent scenario:** transit-scenario-2

**Full parent wording:** **Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph. Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality. The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality.

**Parent scenario:** transit-scenario-2

**Full parent wording:** **Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph. Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality. The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.

**Parent scenario:** transit-scenario-2

**Full parent wording:** **Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph. Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality. The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation.

**Parent scenario:** transit-scenario-3

**Full parent wording:** **Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation. Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit. Passing raw SDLXLIFF parsing is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit.

**Parent scenario:** transit-scenario-3

**Full parent wording:** **Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation. Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit. Passing raw SDLXLIFF parsing is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Passing raw SDLXLIFF parsing is insufficient.

**Parent scenario:** transit-scenario-3

**Full parent wording:** **Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation. Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit. Passing raw SDLXLIFF parsing is insufficient.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner.

**Parent scenario:** transit-scenario-4

**Full parent wording:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner. Translate a source with an inflected term; run project QA and confirm the intended term rule fires. Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state. Existing term-pair fields and revision commands cover only part of this scenario.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Translate a source with an inflected term; run project QA and confirm the intended term rule fires.

**Parent scenario:** transit-scenario-4

**Full parent wording:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner. Translate a source with an inflected term; run project QA and confirm the intended term rule fires. Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state. Existing term-pair fields and revision commands cover only part of this scenario.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state.

**Parent scenario:** transit-scenario-4

**Full parent wording:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner. Translate a source with an inflected term; run project QA and confirm the intended term rule fires. Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state. Existing term-pair fields and revision commands cover only part of this scenario.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Existing term-pair fields and revision commands cover only part of this scenario.

**Parent scenario:** transit-scenario-4

**Full parent wording:** **Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner. Translate a source with an inflected term; run project QA and confirm the intended term rule fires. Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state. Existing term-pair fields and revision commands cover only part of this scenario.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus.

**Parent scenario:** transit-scenario-5

**Full parent wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts.

**Parent scenario:** transit-scenario-5

**Full parent wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running.

**Parent scenario:** transit-scenario-5

**Full parent wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Add two local-network users only once a supported concurrency architecture exists.

**Parent scenario:** transit-scenario-5

**Full parent wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## transit-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Virtual scrolling alone cannot satisfy this test.

**Parent scenario:** transit-scenario-5

**Full parent wording:** **Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

