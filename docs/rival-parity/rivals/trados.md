# trados: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/trados.md). This page preserves all **33** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## trados-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Original-format deliverables

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Original-format deliverables | Desktop supports more than 50 file types; its documented workflow generates a final translated document with Save Target As. [Formats](https://www.trados.com/ecosystem/languages-and-file-types/), [workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf). | `crates/housecat-core/src/parser/docx.rs:177` explicitly returns Unsupported for DOCX writing; `parser/mod.rs:88` dispatches supported writers and rejects others. | **Partial.** DOCX text extraction is not DOCX translation delivery. Office/DTP parity cannot be claimed.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** SDLXLIFF integrity

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

SDLXLIFF integrity | Studio's project/return-package workflow exchanges its bilingual translation work and resources. [Official package walkthrough](https://www.trados.com/jp/blog/using-project-return-packages/). | `crates/housecat-core/src/parser/sdlxliff.rs:524` creates a new XML document; `:595` onward writes source/target through `BytesText`, so markup stored in segment strings becomes escaped text. `parser/mod.rs:57` selects `new()`, not a preserving original-file workflow. | **Partial.** Import/export exists, but preservation of skeletons, inline XML, SDL extensions and Studio reopenability is not demonstrated. A `.sdlxliff` extension alone is not interoperability.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** SDLPPX/SDLRPX packages

**Accountable rival lead:** L06. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

SDLPPX/SDLRPX packages | Studio opens project packages and creates/opens return packages; packaging is an established handoff workflow. [Official walkthrough](https://www.trados.com/jp/blog/using-project-return-packages/). | `crates/housecat-core/src/parser/mod.rs:54` and `src-tauri/src/commands/file.rs:492` enumerate file handling. Searches for `sdlppx`, `sdlrpx`, `sdltm` in `crates` and `src` found no handlers. | **Missing in inspected source.** Package contents, identity and return reconciliation need explicit implementation. Native SDLTM ingestion is also absent; TMX exchange is a separate route.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Confirmation, locks, comments and language metadata

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Confirmation, locks, comments and language metadata | Studio supports translated/confirmed state and review with tracked changes/comments. [Workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf), [review training](https://www.trados.com/training/elearning/). | `src-tauri/src/commands/file.rs:145` derives status from nonempty target without mapping parsed state, notes or locked metadata; `crates/housecat-core/src/parser/mod.rs:143` exports `state: None`, empty notes and no source/target languages. | **Partial.** HouseCat has internal statuses, but professional exchange loses metadata at the projection boundary. Lock preservation is unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM/context reuse

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM/context reuse | Studio documents Context Matches and PerfectMatch as distinct concepts. [Official PerfectMatch course](https://www.trados.com/media/images/studio-level-2-working-with-perfectmatches_tcm234-234101.pdf). | `crates/housecat-core/src/core/tm_engine.rs:117` handles context matching and `:239` orders matches; `services/tm_match.rs:263` invokes the engine and `:293` provides concordance. | **Implemented** for local context/exact/fuzzy/concordance paths. HouseCat 101/102 scores must not be presented as equivalent to Studio PerfectMatch document reuse. No performance comparison was run.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Portable TM delivery

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Portable TM delivery | Studio supports reusable translation memories as a core desktop resource. [TM getting-started guide](https://www.trados.com/support/getting-started-with-trados-studio/). | `crates/housecat-core/src/services/tmx_io.rs:64` imports TMX; `:164` exports, but requests at most 100,000 units and `:188` emits empty TU properties. | **Partial.** Basic TMX exchange exists; large-corpus completeness and portable context/voice metadata are gaps. The inspected export function contains no Master-TM export guard, so sovereignty promises require an enforcement audit.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology management

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology management | MultiTerm supplies multilingual termbases integrated with Studio; official training covers descriptive fields, synonyms and cross-references. [MultiTerm](https://www.trados.com/product/multiterm/), [terminology course](https://www.trados.com/media/jp/images/03-Terminology-JA_tcm241-169635.pdf). | `crates/housecat-core/src/models/glossary.rs:54` stores terms, definitions, examples, synonyms, forbidden forms and matching options; `src-tauri/src/commands/glossary.rs:103` exposes recognition. `parser/tbx.rs:169` contains a parser test. | **Partial.** Useful terminology model and recognition, but a TBX parser test does not establish complete UI import/export or multilingual concept-model parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** QA and terminology verification

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

QA and terminology verification | Studio provides configurable QA Checker and Terminology Verifier, during or after translation. [Official QA course](https://www.trados.com/training/eLearning-trados-studio-level-2-qa-checker-and-term-verifier/). | `crates/housecat-core/src/core/qa_engine.rs:162` dispatches tag, number, placeholder and text checks, but `:188` returns None for missing/forbidden terminology. `src-tauri/src/commands/qa.rs:31` loads segments and runs the engine without glossary context. | **Partial.** Non-terminology rules are real; the ordinary batch path does not implement the named terminology checks. Glossary data alone does not close this gap.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Editor ergonomics and preview

**Accountable rival lead:** L06. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Editor ergonomics and preview | Desktop has QuickPlace tag insertion, confirm-to-TM and translation preview/native view. [Official workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf). | `src/components/editor/TargetEditor.tsx:81` inserts missing tags and `:214` handles F8; `SegmentHistoryPanel.tsx:489` provides history/restoration. | **Partial; preview unverified.** Useful editing controls exist. The inspected editor evidence does not establish rendered document preview, accessibility, IME correctness or large-file smoothness.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Professional review delivery

**Accountable rival lead:** L06. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Professional review delivery | Studio training explicitly covers review with tracked changes and comments inside and outside Studio. [Official review training](https://www.trados.com/training/elearning/). | `crates/housecat-core/src/models/segment.rs:273` models notes and `:176` onward has review statuses; `src/components/editor/SegmentHistoryPanel.tsx:517` restores revisions. Shared file projection drops notes/state (`parser/mod.rs:143`). Searches found no bilingual external-review export/import implementation. | **Partial.** Internal history is useful but is not reviewer-visible tracked changes or a reconciled external-review deliverable.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** On-premises collaboration

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

On-premises collaboration | GroupShare adds centralized assets, permissions and project visibility; these belong to the server product. [GroupShare](https://www.trados.com/product/groupshare). | `crates/housecat-core/src/init.rs:71` opens the local database; desktop/core separation and local persistence do not establish role-based shared-server workflows. | **Unverified/missing server workflow.** Relevant only if HouseCat targets on-premises teams. Standalone local operation is not an advantage over Studio by itself.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects.

**Parent scenario:** trados-scenario-1

**Full parent wording:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt.

**Parent scenario:** trados-scenario-1

**Full parent wording:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Repeat with each format advertised for both import and export.

**Parent scenario:** trados-scenario-1

**Full parent wording:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Currently DOCX export is explicitly unsupported.

**Parent scenario:** trados-scenario-1

**Full parent wording:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources.

**Parent scenario:** trados-scenario-2

**Full parent wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio.

**Parent scenario:** trados-scenario-2

**Full parent wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation.

**Parent scenario:** trados-scenario-2

**Full parent wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Include no-op import/export as a separate invariant.

**Parent scenario:** trados-scenario-2

**Full parent wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

This is prospective acceptance, not a test performed here.

**Parent scenario:** trados-scenario-2

**Full parent wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation.

**Parent scenario:** trados-scenario-3

**Full parent wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Seed missing, forbidden, valid and irrelevant-source examples.

**Parent scenario:** trados-scenario-3

**Full parent wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms.

**Parent scenario:** trados-scenario-3

**Full parent wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Verify disabling a rule disables its findings.

**Parent scenario:** trados-scenario-3

**Full parent wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

The current ordinary engine dispatch returns no terminology findings.

**Parent scenario:** trados-scenario-3

**Full parent wording:** **Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes.

**Parent scenario:** trados-scenario-4

**Full parent wording:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes. Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally. Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments. Existing revision history should remain available throughout.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally.

**Parent scenario:** trados-scenario-4

**Full parent wording:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes. Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally. Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments. Existing revision history should remain available throughout.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments.

**Parent scenario:** trados-scenario-4

**Full parent wording:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes. Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally. Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments. Existing revision history should remain available throughout.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Existing revision history should remain available throughout.

**Parent scenario:** trados-scenario-4

**Full parent wording:** **Review handoff and reconciliation.** Export a bilingual review artifact carrying stable segment IDs, comments, states and tracked target changes. Have a reviewer edit two targets, reject one translation and comment on another; reimport while a different segment has been edited locally. Require explicit conflict handling, no silent overwrites, preserved reviewer attribution and final exportable approvals/comments. Existing revision history should remain available throughout.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates.

**Parent scenario:** trados-scenario-5

**Full parent wording:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates. Export/import and assert exact unit counts and declared metadata fidelity. Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written. Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Export/import and assert exact unit counts and declared metadata fidelity.

**Parent scenario:** trados-scenario-5

**Full parent wording:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates. Export/import and assert exact unit counts and declared metadata fidelity. Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written. Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written.

**Parent scenario:** trados-scenario-5

**Full parent wording:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates. Export/import and assert exact unit counts and declared metadata fidelity. Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written. Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## trados-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

**Parent scenario:** trados-scenario-5

**Full parent wording:** **Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates. Export/import and assert exact unit counts and declared metadata fidelity. Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written. Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

