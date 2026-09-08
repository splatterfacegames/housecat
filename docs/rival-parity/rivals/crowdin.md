# crowdin: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/crowdin.md). This page preserves all **51** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## crowdin-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Software/game file exchange

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Software/game file exchange | Supports mobile, software and subtitle formats; normally exports the source format. Custom parsers can be supplied through apps or a separately scoped service. [Supported formats](https://support.crowdin.com/supported-formats/) | **Partial.** The actual dispatch supports JSON, YAML, Android XML, PO, RESX, properties, CSV, generic scripts, subtitles and XLIFF: `crates/housecat-core/src/parser/mod.rs:55`; write dispatch starts at `:88`. Generic XML is rejected except Android; a file-format enum or an import dialog is not proof of support. Escaping round-trip fixtures exist at `crates/housecat-core/src/parser/roundtrip_tests.rs:47`. Native game-engine-specific pipelines remain unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Plural editing and ICU

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Plural editing and ICU | The editor presents target-language plural variants using CLDR rules. ICU has documented syntax and QA validation. [Editor plural forms](https://support.crowdin.com/online-editor/#plural-forms), [ICU syntax](https://support.crowdin.com/icu-message-syntax/) | **Partial, material export risk.** PO plural source and existing targets are stored in properties (`crates/housecat-core/src/parser/po.rs:187`), while the editable segment target is a single string (`:215`). Export prefers existing `msgstr_N` properties (`:463`), so editing the ordinary target does not necessarily change an imported plural form. No plural-form editor was found. The MessageFormat QA implementation recognizes numeric Java placeholders (`crates/housecat-core/src/core/qa_engine.rs:532`), not a complete nested ICU AST.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Screenshots and visual context

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Screenshots and visual context | Screenshots are tagged to strings and shown in editor context. Tagging can be manual or automatic; screenshot replacement can preserve relevant tags. [Screenshots](https://support.crowdin.com/screenshots/) | **Missing** for screenshot attachment/tagging/preview. The model has text notes and general metadata (`crates/housecat-core/src/models/segment.rs:35`, `:311`), but no identified screenshot entity, image-region association, or editor surface. Generic properties are storage potential, not an implemented visual-context workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Source update preservation

**Accountable rival lead:** L08. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Source update preservation | Updating a source file presents modified strings, lets the manager retain selected translations and optionally approvals, and records revisions that can be restored. [File management](https://support.crowdin.com/file-management/#updating-source-files) | **Missing** for safe incremental reconciliation. Single reimport deletes old segment rows and creates fresh ones (`src-tauri/src/commands/file.rs:242`). Batch reimport deletes segments and file entries before checking whether the source exists or parses (`:358`). Neither path shown merges existing database translations by stable key. This can lose unexported work; it is an implementation inference, not a reproduced incident.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Repository automation and branches

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Repository automation and branches | GitHub integration synchronizes sources/translations, creates service branches and translation PRs, and offers configurable synchronization. The official GitHub Action is an alternative integration route. [GitHub integration](https://support.crowdin.com/github-integration/) | **Partial.** Local checkpoints, history, branches and segment diffs are exposed in `crates/housecat-headless/src/cli/git.rs:14`. File import/export is scriptable (`crates/housecat-headless/src/cli/file.rs:124`). No end-to-end remote sync, target path mapping, PR delivery, retry or continuous-localization orchestrator was found in the inspected Git implementation. Local Git capability is not repository automation parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** TM reuse and textual context

**Accountable rival lead:** L08. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM reuse and textual context | TM distinguishes perfect text/context matches, exact text with different context, and fuzzy matches. [Translation memory](https://support.crowdin.com/translation-memory/) | **Implemented** for local matching/concordance: `crates/housecat-core/src/services/tm_match.rs:263`, `:293`; context match types at `crates/housecat-core/src/models/segment.rs:237`. Tests cover matching requests and voice-scoped cases in `services/tm_match.rs:339` and `:547`. Exact score equivalence or better retrieval quality than Crowdin is **unverified**.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Game narrative and speaker context

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Game narrative and speaker context | Crowdin provides string context, screenshots and terminology resources. These documents do not establish a built-in equivalent to HouseCat's explicit ordered character phases. [Editor](https://support.crowdin.com/online-editor/), [Screenshots](https://support.crowdin.com/screenshots/) | **Implemented** for explicit speaker/phase scope and scoped examples: `crates/housecat-core/src/services/voice.rs:475`, `:938`, `:980`; the no-heuristic-phase test begins at `:1296`. A VTT speaker-import integration test is at `crates/housecat-headless/src/cli/file.rs:416`. This is a potentially valuable game workflow specialization; comparative translation quality is **unverified**, and Crowdin apps/custom context may cover some needs.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Review, assignments and approval authority

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Review, assignments and approval authority | Standard Crowdin separates translators from proofreaders: translators cannot approve, proofreaders can. **Enterprise** adds configurable workflows with step-specific assignees, permissions and target languages. [Roles](https://support.crowdin.com/roles/), [Enterprise workflows](https://support.crowdin.com/enterprise/workflows/) | **Partial.** Reviewed/approved statuses exist (`crates/housecat-core/src/models/segment.rs:173`; editor controls at `src/components/editor/StatusIndicator.tsx:49`). The write command accepts a status and directly updates the repository (`src-tauri/src/commands/segment.rs:44`). An authenticated role/assignment/approval transition service was not found. Status labels do not establish independent review authority or an Enterprise-style workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** QA checks and blocking policy

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

QA checks and blocking policy | Crowdin checks placeholders, tags, length, numbers, terminology and syntax; configurable errors block saving while warnings permit an override. ICU syntax checks include missing `other` and structural mismatch. [QA settings](https://support.crowdin.com/project-settings/qa-checks/) | **Partial.** Rule dispatch covers useful mechanical checks (`crates/housecat-core/src/core/qa_engine.rs:163`); tests exist at `:1099`. Terminology rules explicitly return `None` pending glossary context (`:188`). The ordinary target-update command does not call QA (`src-tauri/src/commands/segment.rs:44`). Thus mechanical QA exists, but terminology enforcement and consistent save/approval gating are not established.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Per-string UI length constraints

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Per-string UI length constraints | Crowdin exposes a maximum length on each string and surfaces length failures through QA. [QA settings](https://support.crowdin.com/project-settings/qa-checks/) | **Partial.** `SegmentMetadata` carries `max_length` and `size_unit` (`crates/housecat-core/src/models/segment.rs:319`), and `check_max_length` exists (`core/qa_engine.rs:661`). End-to-end authoring/import preservation of these limits across all software formats and actual pixel-layout fitting remain **unverified**. The shown check counts Unicode scalar values and does not consult `size_unit`; font-aware pixel validation is missing from that path.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local operation and optional MT

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local operation and optional MT | Crowdin's documented editor is online; offline translation downloads files for use on a translator's machine. These are distinct from operating the full management platform locally. [Introduction](https://support.crowdin.com/introduction/) | **Implemented** local database foundation: `crates/housecat-core/src/init.rs:34` resolves a local SQLite path and startup backups. Local Ollama defaults to localhost (`mt/ollama.rs:20`); OpenAI-compatible servers support local deployments (`mt/openai_compat.rs:14`). **Unverified:** a supported multiuser on-prem server deployment, installer administration, and a complete no-egress runtime audit. Optional cloud MT does not imply permission to move project/TM storage to a hosted service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source.

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Reimport through single-file and batch paths.

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

A must retain its translation, review state, identity and note

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

B must retain a visible previous translation with an explicit review decision

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

C must be new.

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Repeat with malformed input and a missing file: the existing project must remain intact.

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-1-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Parent scenario:** crowdin-scenario-1

**Full parent wording:** **P0: Transactional source reconciliation.** Import a keyed PO file with strings A and B; translate and approve both in HouseCat without exporting, add a note to A, then reorder the source, add C and change B's source. Reimport through single-file and batch paths. A must retain its translation, review state, identity and note; B must retain a visible previous translation with an explicit review decision; C must be new. Repeat with malformed input and a missing file: the existing project must remain intact. Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

**P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`.

**Parent scenario:** crowdin-scenario-2

**Full parent wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Edit every form through the UI, save, reopen and export.

**Parent scenario:** crowdin-scenario-2

**Full parent wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated.

**Parent scenario:** crowdin-scenario-2

**Full parent wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Omit `other`, break a brace and change a placeholder: errors must identify the affected branch.

**Parent scenario:** crowdin-scenario-2

**Full parent wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L08. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

This specifically catches stale PO properties overriding the edited target.

**Parent scenario:** crowdin-scenario-2

**Full parent wording:** **P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

**P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles.

**Parent scenario:** crowdin-scenario-3

**Full parent wording:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles. Selecting either segment must highlight only its region; package/reopen the project offline and retain the association. Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair. Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L08. **Proposed primary:** L06. **Support:** L02,L07,L10.

**Dependencies:** preserved document and variants

**Exact source wording:**

Selecting either segment must highlight only its region; package/reopen the project offline and retain the association.

**Parent scenario:** crowdin-scenario-3

**Full parent wording:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles. Selecting either segment must highlight only its region; package/reopen the project offline and retain the association. Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair. Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair.

**Parent scenario:** crowdin-scenario-3

**Full parent wording:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles. Selecting either segment must highlight only its region; package/reopen the project offline and retain the association. Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair. Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

**Parent scenario:** crowdin-scenario-3

**Full parent wording:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles. Selecting either segment must highlight only its region; package/reopen the project offline and retain the association. Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair. Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L08. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

**P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch.

**Parent scenario:** crowdin-scenario-4

**Full parent wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch. Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact. A second unchanged run must produce no diff. Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations. Existing CLI commands are useful building blocks; a hosted connector is optional.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact.

**Parent scenario:** crowdin-scenario-4

**Full parent wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch. Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact. A second unchanged run must produce no diff. Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations. Existing CLI commands are useful building blocks; a hosted connector is optional.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L08. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

A second unchanged run must produce no diff.

**Parent scenario:** crowdin-scenario-4

**Full parent wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch. Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact. A second unchanged run must produce no diff. Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations. Existing CLI commands are useful building blocks; a hosted connector is optional.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L08. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations.

**Parent scenario:** crowdin-scenario-4

**Full parent wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch. Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact. A second unchanged run must produce no diff. Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations. Existing CLI commands are useful building blocks; a hosted connector is optional.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Existing CLI commands are useful building blocks; a hosted connector is optional.

**Parent scenario:** crowdin-scenario-4

**Full parent wording:** **P1: Repeatable repository delivery.** On an on-prem Git remote, configure source/target patterns for two languages and one feature branch. Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact. A second unchanged run must produce no diff. Test a merge conflict and interrupted run: preserve both sides, report actionable errors, and resume without duplicating keys or dropping translations. Existing CLI commands are useful building blocks; a hosted connector is optional.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

**P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

The translator must not self-approve when separation is configured.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L05. **Support:** L03,L04,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

For a solo workflow, the same quality gate should work without requiring a server.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Potential advantages are conditional.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L04. **Support:** L02,L05,L12.

**Dependencies:** resource policy and matching

**Exact source wording:**

TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Deployment differences should not distort prioritization.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-12

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Its offline file exchange does not demonstrate self-hosting.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-13

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-14

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L13. **Support:** L02,L08,L10.

**Dependencies:** team and automation boundary

**Exact source wording:**

HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-15

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-16

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-17

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Public docs are not hands-on confirmation.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-18

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## crowdin-scenario-5-19

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L08. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Parent scenario:** crowdin-scenario-5

**Full parent wording:** **P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

