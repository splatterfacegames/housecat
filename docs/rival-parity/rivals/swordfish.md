# swordfish: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/swordfish.md). This page preserves all **32** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## swordfish-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** XLIFF version interchange

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

XLIFF version interchange | Advertises direct acceptance of XLIFF 1.0–2.2 and exchange with other CAT tools. [Product](https://maxprograms.com/products/swordfish.html) | **Partial:** `crates/housecat-core/src/parser/xliff.rs:350` detects the 2.x namespace; `:370` always writes version 1.2. `crates/housecat-core/src/parser/mod.rs:143` projects database segments with empty state/notes and `:150` omits language fields. | Reading 2.x text does not establish faithful 2.x return delivery. Preserve document identity, metadata and version before claiming parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** XML inline tags and QA

**Accountable rival lead:** L06. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

XML inline tags and QA | Has project-wide inline-tag validation with a list of affected segments. [Tag QA](https://maxprograms.com/manuals/swordfish/en/checkTags.html) | **Partial:** `parser/xliff.rs:119` reconstructs selected 1.2 inline tags, but `:406` and `:418` serialize source/target as XML text, escaping embedded markup. `core/qa_engine.rs:368` checks missing tags by regex and string membership. Paths in this row have prefix `crates/housecat-core/src/`. | Tag-like strings surviving reparse are not proof that the returned document still contains actual inline elements. QA is not schema-aware validation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TMX interchange

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TMX interchange | Documents importing TMX and exporting memories as TMX. [Guide](https://maxprograms.com/manuals/swordfish/en/swordfish.html) | **Partial:** `crates/housecat-core/src/services/tmx_io.rs:64` imports; `:164` exports. `parser/tmx.rs:152` chooses only the first sorted target language; `services/tmx_io.rs:174` caps extraction at 100,000 units and `:188` discards properties during export. | Useful bilingual exchange exists, but multilingual selection, metadata and completeness need qualification. No evidence here establishes Swordfish's own large-memory or metadata limits.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TBX terminology

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TBX terminology | Imports TBX v2 and v3; whole-glossary export is TMX, while project operations include export of recognized terms as TBX. [Import](https://maxprograms.com/manuals/swordfish/en/importGlossary.html), [Export](https://maxprograms.com/manuals/swordfish/en/exportGlossary.html), [Projects](https://maxprograms.com/manuals/swordfish/en/projects.html) | **Partial import / missing TBX write:** `crates/housecat-core/src/parser/tbx.rs:44` accepts v2/v3 element names; `:86` takes the first two terms regardless of language, dropping POS/subject/notes. `:138` explicitly returns unsupported for writing. | A concept with two source synonyms can be misprojected as a bilingual pair. Do not describe either tool as lossless full-TBX round-trip based on these sources.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** SRX segmentation

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

SRX segmentation | Bundles SRX rules and lets users select their own SRX file, with paragraph segmentation as an option. [Advanced settings](https://maxprograms.com/manuals/swordfish/en/advancedSettings.html) | **Missing SRX:** `crates/housecat-core/src/core/segmentation.rs:8` exposes language, abbreviation and length settings; `:41` implements punctuation/abbreviation segmentation. No SRX references found in `crates` or `src`. Existing basic, abbreviation and CJK tests are at `:249`, `:261`, `:271`. | Client-supplied segmentation rules cannot currently be adopted as a standard interchange artifact.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Generic XML, DITA and catalogs

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Generic XML, DITA and catalogs | Supports generic XML, DITA and DocBook; configurable translatable elements/attributes and OASIS catalog resolution. [Formats](https://maxprograms.com/manuals/swordfish/en/file_formats.html), [XML settings](https://maxprograms.com/manuals/swordfish/en/xmlFilterSettings.html) | **Missing generic XML:** `crates/housecat-core/src/parser/mod.rs:70` rejects generic XML except recognized Android strings files. No generic XML/DITA filter is registered in `:3`. | HouseCat cannot presently replace Swordfish for custom XML vocabulary workflows. Android/ResX support is a narrower capability.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Document-filter delivery breadth

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Document-filter delivery breadth | Lists Office, HTML, InDesign, MIF, subtitles and localization formats. [Formats](https://maxprograms.com/manuals/swordfish/en/file_formats.html) | **Partial:** `crates/housecat-core/src/parser/mod.rs:55` dispatches DOCX reading alongside JSON, PO, subtitles and others; `:88` has no DOCX writer and returns unsupported for unmatched formats. HTML source exists but is not registered here. | File-format names or parser files alone overstate delivery coverage; DOCX import does not produce a translated DOCX. Fidelity must be established format by format.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM reuse, pretranslation, concordance

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM reuse, pretranslation, concordance | Documents per-segment match retrieval, accepting all exact matches and concordance search. [Matches](https://maxprograms.com/manuals/swordfish/en/tmMatches.html), [Guide](https://maxprograms.com/manuals/swordfish/en/swordfish.html) | **Implemented:** `crates/housecat-core/src/services/tm_match.rs:263` matches, `:293` searches concordance; `services/pretranslate.rs:167` runs project pretranslation. Settings at `:44` distinguish exact/fuzzy/MT application. | Real comparable workflow foundations. No measured recall, latency, corpus capacity or productivity advantage is established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** On-premises shared memory

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

On-premises shared memory | Swordfish can connect to RemoteTM using server URL and credentials; RemoteTM is a separate server component. [Remote connection](https://maxprograms.com/manuals/swordfish/en/addRemoteMemory.html) | **Unverified equivalent:** `crates/housecat-core/src/init.rs:38` resolves a local database and `:71` opens it. Inspected match services use that database; no equivalent shared-memory server demonstrated. | HouseCat's local/on-premises deployment should not imply concurrent multi-user TM server functionality. Nor should Swordfish's optional server be mistaken for mandatory cloud use.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Cross-platform autonomy

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Cross-platform autonomy | Windows, Intel/Apple Silicon macOS and Linux installers; Linux tested on Ubuntu 24.04 LTS. Subscription keys keep packaged software usable after trial. Source published under EPL 1.0. [Downloads](https://www.maxprograms.com/products/swfishdownload.html), [Licenses](https://maxprograms.com/manuals/swordfish/en/credits.html) | **Implemented local storage / unverified platform readiness:** `crates/housecat-core/src/init.rs:51` stores `housecat.db` locally with startup backups at `:64`; `src-tauri/tauri.conf.json:34` requests all bundle targets. No install/upgrade tests performed on any OS. | Both have autonomy-oriented characteristics. A Tauri target setting is not evidence of signed, supported installers or reliable upgrades across platforms.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local AI and automation

**Accountable rival lead:** L06. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local AI and automation | Supports Ollama in a local network as well as external MT/AI providers. [Product](https://maxprograms.com/products/swordfish.html) | **Implemented foundations:** `crates/housecat-core/src/mt/mod.rs:3` registers DeepL, OpenAI, OpenAI-compatible and Ollama modules; `crates/housecat-headless/src/main.rs:41` exposes MCP alongside CLI commands. | Local AI is not a unique win. A shared-core CLI/MCP can be a useful HouseCat advantage for automating local workflows; no equivalent Swordfish interface was established by this review.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference.

**Parent scenario:** swordfish-scenario-1

**Full parent wording:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference. Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool. Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original. Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool.

**Parent scenario:** swordfish-scenario-1

**Full parent wording:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference. Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool. Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original. Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original.

**Parent scenario:** swordfish-scenario-1

**Full parent wording:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference. Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool. Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original. Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

**Parent scenario:** swordfish-scenario-1

**Full parent wording:** **Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference. Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool. Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original. Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run.

**Parent scenario:** swordfish-scenario-2

**Full parent wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Translate selected text and export native files.

**Parent scenario:** swordfish-scenario-2

**Full parent wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** L07. **Support:** L06,L08,L11.

**Dependencies:** preserved document and variants

**Exact source wording:**

Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting.

**Parent scenario:** swordfish-scenario-2

**Full parent wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work.

**Parent scenario:** swordfish-scenario-2

**Full parent wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Parent scenario:** swordfish-scenario-2

**Full parent wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases.

**Parent scenario:** swordfish-scenario-3

**Full parent wording:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases. Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules. Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error. Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules.

**Parent scenario:** swordfish-scenario-3

**Full parent wording:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases. Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules. Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error. Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error.

**Parent scenario:** swordfish-scenario-3

**Full parent wording:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases. Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules. Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error. Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

**Parent scenario:** swordfish-scenario-3

**Full parent wording:** **Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases. Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules. Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error. Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata.

**Parent scenario:** swordfish-scenario-4

**Full parent wording:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata. Select en→ja, import, inspect terms, export and re-import. Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers. Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Select en→ja, import, inspect terms, export and re-import.

**Parent scenario:** swordfish-scenario-4

**Full parent wording:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata. Select en→ja, import, inspect terms, export and re-import. Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers. Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers.

**Parent scenario:** swordfish-scenario-4

**Full parent wording:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata. Select en→ja, import, inspect terms, export and re-import. Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers. Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L06. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

**Parent scenario:** swordfish-scenario-4

**Full parent wording:** **Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata. Select en→ja, import, inspect terms, export and re-import. Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers. Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

**Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties.

**Parent scenario:** swordfish-scenario-5

**Full parent wording:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties. Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values. Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties. Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values.

**Parent scenario:** swordfish-scenario-5

**Full parent wording:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties. Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values. Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties. Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties.

**Parent scenario:** swordfish-scenario-5

**Full parent wording:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties. Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values. Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties. Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## swordfish-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L06. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

**Parent scenario:** swordfish-scenario-5

**Full parent wording:** **Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties. Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values. Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties. Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

