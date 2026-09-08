# omegat: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/omegat.md). This page preserves all **38** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## omegat-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local independence and source availability

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local independence and source availability | Free open-source desktop CAT; published source downloads. [Overview](https://omegat.org/), [downloads](https://omegat.org/download) | **Implemented architecture; offline behavior unverified.** `crates/housecat-core/src/init.rs:37` initializes a local DB, defaulting to `housecat.db` at line 51; `crates/housecat-core/Cargo.toml:6` declares AGPL-3.0-or-later. | Local-first alone is parity territory. A manifest license declaration is not an audit of release licensing or reproducible builds.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM reuse and concordance

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM reuse and concordance | Reference folders accept TMX and supported bilingual documents; project memory is `project_save.tmx`. [Project folder](https://omegat.sourceforge.io/manual-standard/en/chapter.project.folder.html) | **Implemented core; portability partial.** `crates/housecat-core/src/services/tmx_io.rs:64` imports; line 164 exports; `crates/housecat-core/src/db/tm_repo.rs:325` provides concordance. Export requests only 100,000 entries at `tmx_io.rs:174` and initializes empty TU properties at line 188. | Basic TMX existence does not establish complete career-memory migration or preservation of HouseCat-specific metadata.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Fuzzy matches and context

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Fuzzy matches and context | Fuzzy matching is advertised; alternate translations can depend on adjacent segments or identifiers. [Overview](https://omegat.org/), [filter options](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Implemented.** `crates/housecat-core/src/services/tm_match.rs:259` defines context-double, context-single, exact, out-of-voice and fuzzy ranking; line 285 resolves voice. | Explicit speaker/phase scoping is a plausible specialization. Numerical scores of 101/102 are HouseCat's semantics, not evidence of higher matching accuracy.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Terminology reuse and linguistic matching

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Terminology reuse and linguistic matching | TSV/CSV/TBX 2 glossaries and a writable project glossary; inflected-form recognition advertised. [Glossaries](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html), [overview](https://omegat.org/) | **Partial.** `src-tauri/src/commands/glossary.rs:12` implements CRUD and line 103 lookup; `crates/housecat-core/src/db/glossary_repo.rs:254` uses lowercasing, regex word boundaries or substring matching. `crates/housecat-core/src/parser/tbx.rs:14` provides a parser, but the inspected glossary command surface has no bulk import/export endpoint. | Do not count a TBX parser as a usable glossary migration workflow. No morphology pipeline was established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Configurable sentence segmentation

**Accountable rival lead:** L09. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Configurable sentence segmentation | Sentence/paragraph modes and editable global/project regex rules. [Segmentation](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial engine; integrated workflow unverified.** `crates/housecat-core/src/core/segmentation.rs:41` constructs a segmenter; line 65 segments; English and CJK tests occur at lines 249 and 271. Repository search found `Segmenter::new` only in this module's tests. | An engine on disk does not establish import-time segmentation or translator-editable rules. No SRX interchange path was found; no claim is made here that OmegaT's documented rule editor itself guarantees SRX interchange.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Offline spelling

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Offline spelling | Built-in spellchecking with installable language dictionaries, custom dictionary location and correction/ignore/learn actions. [Spellchecker preferences](https://omegat.sourceforge.io/manual-standard/en/chapter.dialogs.preferences.html) | **Partial / platform behavior unverified.** `src/components/editor/TargetEditor.tsx:454` sets `spellCheck={true}`. No Hunspell integration or explicit target-language dictionary control was found in the inspected source. | Browser/webview spelling is not equivalent to a predictable offline language-specific CAT spellchecker.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** RTL and mixed-direction editing

**Accountable rival lead:** L09. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

RTL and mixed-direction editing | RTL support, insertion of bidi controls and optional visualization of those controls. [Overview](https://omegat.org/), [directional formatting](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial primitives; editor unverified.** `crates/housecat-core/src/models/language.rs:116` detects RTL and line 218 tests it. `src/components/modals/SettingsModal.tsx:520` exposes a bidi-display setting; `TargetEditor.tsx:439` contains the textarea. Search found no UI `dir`/RTL wiring. | Unicode storage and detection do not prove correct caret movement, punctuation placement or language-direction rendering.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Deliverable formats

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Deliverable formats | Advertises Office Word/Excel/PowerPoint, ODF, HTML and other formats; manual describes format-specific extraction controls. [Overview](https://omegat.org/), [filters](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial; major writers missing.** `crates/housecat-core/src/parser/mod.rs:54` dispatches imports, including DOCX; line 88 dispatches writes but lacks DOCX/XLSX/PPTX/ODF/HTML cases. Unsupported formats return errors. `parser/roundtrip_tests.rs:47` onward supplies tests for several localization formats. | The ability to import DOCX is insufficient to accept a Word delivery job. Do not infer usable formats from filenames, enums, Git LFS patterns or dormant parser files.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Team work and local history

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Team work and local history | Git/SVN team projects synchronize project TM and writable glossary and handle conflicts. [Team workflow](https://omegat.sourceforge.io/manual-standard/en/chapter.how.to.html) | **Partial.** `crates/housecat-core/src/git/branch.rs:62` merges local branches; `git/commit.rs:126` supports rollback. No equivalent remote TM/glossary synchronization protocol was established in the inspected Git API. | Local Git history is useful but is not proof of safe multi-translator collaboration. An on-premises Git server remains compatible with the product scope.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Desktop portability

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Desktop portability | Published Windows, macOS and Linux packages, plus cross-platform Java package. [Downloads](https://omegat.org/download) | **Unverified release parity.** `src-tauri/tauri.conf.json:32` enables bundles for all targets; platform sections begin at lines 45, 50 and 57. | Configuration intent does not prove installable, signed, offline-capable packages or consistent editor behavior on three operating systems.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup.

**Parent scenario:** omegat-scenario-1

**Full parent wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Import, translate every exposed unit, export, and open each in its native application.

**Parent scenario:** omegat-scenario-1

**Full parent wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable.

**Parent scenario:** omegat-scenario-1

**Full parent wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Run the same fixture set in OmegaT with explicitly selected filter options.

**Parent scenario:** omegat-scenario-1

**Full parent wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Parent scenario:** omegat-scenario-1

**Full parent wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Reimport into a clean HouseCat database and an OmegaT project.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Owner backup and client delivery policies must be separately specified.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-2-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L09. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Parent scenario:** omegat-scenario-2

**Full parent wording:** **P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Smith arrived.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Record default segment boundaries.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Toggle paragraph mode and check stable reconstruction on export.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-3-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L09. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Parent scenario:** omegat-scenario-3

**Full parent wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

**P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales.

**Parent scenario:** omegat-scenario-4

**Full parent wording:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries.

**Parent scenario:** omegat-scenario-4

**Full parent wording:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser.

**Parent scenario:** omegat-scenario-4

**Full parent wording:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L09. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

**Parent scenario:** omegat-scenario-4

**Full parent wording:** **P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control.

**Parent scenario:** omegat-scenario-5

**Full parent wording:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control. Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport. Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order. Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport.

**Parent scenario:** omegat-scenario-5

**Full parent wording:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control. Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport. Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order. Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order.

**Parent scenario:** omegat-scenario-5

**Full parent wording:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control. Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport. Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order. Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## omegat-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L09. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

**Parent scenario:** omegat-scenario-5

**Full parent wording:** **P1 — Establish a real RTL editing contract.** Create English-to-Arabic and English-to-Hebrew projects containing parentheses, Latin product names, digits, an inline tag and an explicit bidi control. Check source/target direction independently; navigate/select/delete around mixed runs, insert tags, undo, copy/paste and export/reimport. Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order. Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

