# HouseCat competitive implementation: multi-agent attack plan

Date: 2026-09-08. Execution baseline: merged master `41e233e95f0595028b342a74d7ec3ebab067aa3a`.
Status: **plan only; implementation lanes have not been launched by writing this document.**

## 1. Mission and evidence

Match the relevant product capabilities of all eleven assessed competitors, then demonstrate better outcomes on the declared competitive metrics. Deliver a complete desktop product and, where teamwork requires it, an optional on-premises service. HouseCat itself must not require a cloud product backend. User-selected cloud translation/LLM providers remain allowed.

The evidence inputs are [the competitive assessment](docs/competitive/README.md), its eleven linked reports, and [MATCH_PLAN.md](MATCH_PLAN.md). Those documents describe the September 6 baseline `890bdbee`, not the current product. This plan supersedes their execution order and lane assignments; it retains their capability scope and all 55 acceptance scenarios. Historical reports are preserved unchanged so gaps are not silently erased.

Current foundations worth keeping:

- Revision-checked editor writes and confirmation, retained conflicting drafts, native edit authority, queued-write tracking and guarded native handoff.
- Shared workbench, controls, icon set, Cmd/Ctrl+K, command-driven detach/return, and substantial compact-layout repairs.
- Hardened backup/restore and database migration paths; shared core with desktop, CLI and MCP adapters.
- Template preservation in several formats, Lua game-text workflows and spreadsheet ingestion.
- Latest merge validation: 468 frontend tests, 585 Rust tests, release checks, production build and GitHub Actions including packaging passed. These are historical validation results, not tests run by writing this plan.

Do not mark old P0 requirements complete merely because integration succeeded. Reimport still deletes segments; propagation undo still clears targets; terminology QA remains unwired; the inconsistency preview has an unsafe UTF-8 byte slice; shared TMX export still caps at 100,000 units and loses properties. Format delivery remains incomplete. Desktop voice/phase screens from the assessed version are absent even though the core survives. Native zoom, IME and docking gesture acceptance are incomplete.

## 2. What match and exceed mean

Maintain one ledger row per rival capability, edition, deployment mode and acceptance subcase. Do not collapse the scope to the five headline scenarios in each report. Required columns:

`requirement_id | rival/edition/version | source/date | user job | relevance | lane | dependency | baseline evidence | match criterion | exceed metric | current result | artifact | tested commit | reviewer`

Use explicit states: `unassessed`, `missing`, `partial`, `implemented-unverified`, `matched`, `exceeded`, `blocked-external`. Only independent observed evidence permits the last two success states. Missing rival access remains visible and prevents certification of that row.

- **Match:** the same user job succeeds with equivalent relevant semantics, accuracy, resource ownership and deliverable fidelity; no unresolved critical loss/corruption or permission defect. Optional cloud competitors benchmark workflow outcomes without imposing their hosting model on HouseCat.
- **Exceed:** predeclared measurements show a meaningful improvement against the relevant rival, while correctness and other required guardrails do not regress. A binary capability can match; it does not become superior by renaming it. Attach exceeding claims to measurable outcomes such as time, accuracy, recovery, cost or control.
- **Full programme completion:** every relevant capability row matched; every relevant metric family has the required rival comparisons and passes its predeclared superiority criterion. A win against one rival, or only in narrative localization, does not satisfy this objective. If a metric is at a ceiling, record parity and a separate measurable advantage instead of inventing a percentage win.
- **Scope decisions:** record adjacent marketplace/payment/network-size capabilities explicitly. Model the useful local job (vendor assignment, handoff, accounting/export) where possible. Do not silently exclude expensive or awkward features. The coordinator proposes exclusions and obtains a user decision for material reductions; pending exclusions remain in the denominator.

Benchmark families: file correctness; lost work/recovery; QA precision and recall; terminology/resource fidelity; blinded linguistic and voice quality; task time and interaction count; p50/p95/p99 latency; memory/disk/startup; accessibility; interoperability; team permissions/conflicts; offline independence/privacy; installation/upgrade reliability; total operating cost. Use fixed corpora and hardware, named editions, equal operator preparation, declared MT models/destinations, cold and warm runs, and repeat counts justified by variance. L01 registers thresholds before inspecting comparative outcomes. Performance wins must exceed measurement noise and meet absolute interactive budgets. Do not substitute test counts, feature counts or incompatible 101/102 match percentages for these measures.

## 3. Parallel execution model

There are **16 roles: L00 coordinator, fourteen delivery lanes L01-L14, and independent acceptance lane L15**. Run at most 17 agents including the root coordinator. The spare slot can run a bounded specialist or reviewer. Further specialist fan-out queues behind this limit; it does not bypass ownership rules.

Every lane gets a separate worktree and `attack/<lane>-<slice>` branch from the coordinator's current integration commit. Never develop against the older root checkout, historical `match-plan`, or a stale replay tip. On Windows, use native PowerShell file operations and absolute backslash paths such as `B:\housecat\.worktrees\attack-l02`. Keep databases, WebView profiles, build outputs and fixtures isolated from personal data and other lanes.

### Single-writer boundaries

L00 alone integrates changes to shared choke points: `schema.rs`, `migrations.rs`, common model/serde definitions, `services/mod.rs`, `parser/mod.rs`, Tauri command registration, central API bindings, workspace action registration, dependency manifests and lockfiles, CI entry points and shared store registration. It assigns migration numbers and reviews compatibility. Lane owners submit small integration patches or contract requests; they do not edit those files concurrently.

L02 owns `editorStore.ts` and the write/undo transaction infrastructure. L11 owns native editor components, keyboard handling and UI presentation. L04 owns TM resource services and repositories; L05 owns glossary resource services and repositories; L12 owns character/voice domain services. Other lanes consume their published interfaces. L13 owns repository synchronization; L14 owns backup/restore and release tooling. New directories listed below are proposed ownership boundaries, not claims that they already exist.

Independent means independently implementable and reviewable **after a small contract is frozen**, not that every feature can merge without dependencies. Before a contract exists, agents may inspect current source, acquire fixtures, reproduce defects and build acceptance harnesses. They must not invent incompatible local versions of shared contracts.

### Contracts frozen by L00 with the named owners

| Contract | Owners consulted | Required guarantees |
|---|---|---|
| Mutation and operation receipt | L02, L04, L10, L13 | Stable project/file/unit identity, actor, expected revision, idempotency key, before/after data, atomic failure, undo policy and durable acknowledgement |
| Preserved document and variants | L06, L07, L08, L09 | Original bytes/template, immutable unit IDs, inline-code graph, ordered plural/ICU variants, language/state/notes, format version, skeleton and package identity |
| Resource policy and matching | L04, L05, L12 | Master/project/client ownership, export restrictions, contexts, synonyms, provenance, pagination, cancellation and revision/version invalidation |
| QA and review transition | L03, L05, L10 | Structured issues/spans, stable rules, severity, overrides/attribution, locale, resource snapshot and atomic transition gate |
| UI/session commands | L11, L14, L02 | One command catalog, live enablement, keyboard ownership, native focus, dirty/conflict preservation and adapter parity |
| Team and automation boundary | L13, L02, L10 | Server-authorized actor/scope, conflict responses, replay-safe requests, local-only solo mode and explicit external destinations |

## 4. Independent lanes

Each lane delivers small semantic commits, focused tests for meaningful behavior, user-facing documentation where needed, a requirement-ledger update, and an evidence manifest containing commands, results, fixtures and exact commit IDs. No lane declares its own competitive acceptance complete.

### L00 — Coordination, contracts and integration

**Owns:** integration branch, contract specifications, schema allocation, shared wiring, lane registry and final acceptance ledger.

1. Import every source capability and all 55 scenarios into the ledger; assign exactly one accountable lane per requirement and supporting lanes where necessary.
2. Publish versioned contracts above; resolve one narrow cross-lane decision at a time. Preserve existing shared-library primitives and revision safety rather than rewriting them.
3. Integrate a lane's smallest coherent slice, run affected shared checks, and publish a new integration SHA. Route collisions back to the single owner.
4. Maintain separate completed, pending, failed and externally blocked lists. Do not hide removed UI surfaces or adapter discrepancies.

**Exit:** all lane outcomes reconcile on one tested tree; every claim links to independent evidence. L00 is a continuing role, not a one-time prerequisite.

### L01 — Competitive ledger, fixtures and measurement

**Owns:** `docs/competitive/` updates, `benchmarks/competitive/`, rival-generated fixture manifests. No product-code edits.
**Can start immediately.**

- Refresh official rival documentation and record edition/deployment distinctions for memoQ, Trados, CafeTran, OmegaT, Wordfast, Transit, Swordfish, Weblate, Phrase, Smartcat and Crowdin. Preserve dated originals and write new evidence separately.
- Expand the existing matrices into complete user-job coverage: editor, documents, packages, resources, QA, review, collaboration, automation, operations and cost.
- Acquire lawful rival-generated files, return packages and reference outputs; establish independently generated malformed/edge-case corpora. Never commit client secrets or licensed proprietary material without redistribution rights.
- Publish an executable runner and reproducible fixture manifests. Separate synthetic benchmark results from licensed native-product results.
- Register task timing, latency budgets, quality rubrics, practical effect thresholds and statistical methods before results. Track 1k/100k/1m TM units and 1k/100k segment workloads where meaningful.

**Match gate:** every source row and scenario has an owner and executable or explicitly manual acceptance procedure.
**Exceed gate:** credible comparative measurement exists across every metric family; L15 independently reproduces the results.

### L02 — No lost work, source reconciliation and exact undo

**Owns:** `services/edit.rs`, new `services/reconcile.rs`, operation/segment repositories and `src/stores/editorStore.ts`. Submit shared schema/API changes through L00.
**Starts immediately** on repros and existing edit contract; waits for document identity contract to merge full reconciliation.

- Replace single and batch delete/reinsert imports with transactional source reconciliation. Preserve IDs, targets, notes, locks, attribution and state for unchanged units; retain changed-source translations with explicit review status; keep deleted units recoverable. Handle reorder, split/merge and ambiguous identities explicitly.
- Store exact before/after values for propagation and bulk edits; undo must restore prior content/status and detect subsequent edits instead of clearing targets. Define durable restart and partial-failure behavior.
- Carry expected revisions through all mutation routes, including legacy target/status updates, reimport, pretranslation and review return. Preserve drafts through navigation, shutdown, crash recovery and native handoff.
- Expose a transaction participant for L04 confirmation-to-TM and L10 review transitions; do not move business logic into the UI.

**Match gate:** reorder A/B, modify B, add C and remove D; preserve A and all prior translator work. Missing/malformed input and injected database failures leave the existing project intact. Propagate over distinct drafts, undo, restart and compare exact state. Concurrent desktop/CLI/MCP edits produce conflicts without loss.
**Exceed target:** zero unrecovered edits in the fault corpus and demonstrably faster, clearer recovery than each applicable rival. Integrity must pass before dependent bulk/team features merge.

### L03 — Effective QA and offline language checks

**Owns:** `core/qa_engine.rs`, new `services/qa.rs`, QA rule definitions and lane-local fixtures. L11 integrates UI presentation.
**Starts immediately** with UTF-8 failure reproduction/fix; glossary and review interfaces are dependencies for full coverage.

- Remove unsafe byte slicing; validate multilingual strings and spans throughout QA.
- Execute preferred/missing/forbidden terminology rules with actual glossary context, synonyms and locale-sensitive matching from L05.
- Complete tag, placeholder, ICU, numeric/date/unit, length and consistency rules; respect intentional voice variation. Add installable offline spelling/language resources with explicit availability and licensing.
- Provide identical structured findings to desktop, CLI and MCP, with cancellation and project/rule-version ownership. Integrate blocking/warning policy with L02/L10 transitions.

**Match gate:** seeded positives/negatives across Japanese, RTL, combining characters and plural/ICU variants; enabled rules run, disabled rules do not; no panic; accepted overrides are attributed and auditable.
**Exceed target:** higher recall at a predeclared false-positive ceiling, plus lower correction time, against the relevant rival rule sets. Human adjudication resolves disputed findings.

### L04 — TM integrity, retrieval and confirm-to-reuse

**Owns:** `services/tmx_io.rs`, `tm_match.rs`, `tm_write.rs`, TM repository/engine and TMX parser. L02 owns editor-store changes.
**Starts immediately** on pagination, export policy and resource fixtures.

- Export every eligible unit without truncation; preserve context/voice/provenance metadata and enforce resource policy inside the shared service before writing artifacts.
- Implement transactional confirm-to-TM under explicit project write policy, idempotent retries, revision-safe updates and provenance. A rejected confirmation must not create a learned unit.
- Add calibrated fuzzy/context retrieval, fragment suggestions, concordance, filtering, deduplication and large-resource cancellation/indexing. Do not equate HouseCat scores to rival PerfectMatch/reference semantics.
- Use L09 alignment/reference input and L12 voice context without weakening ordinary translation reuse.

**Match gate:** 100,001+ unit round trip retains all declared fields; forbidden export fails through every adapter without creating an artifact. Confirm/retry/restart retrieves exactly the intended unit without duplicates. Benchmark 1m-unit retrieval with correctness and latency checks.
**Exceed target:** better useful suggestion recall and time-to-correct-translation under fixed memory/latency budgets, including wrong-voice avoidance measured separately.

### L05 — Multilingual terminology lifecycle

**Owns:** glossary repository/services, TBX parser/writer, glossary matching module and terminology-specific components.
**Starts immediately** with corpus and service work; common concept/schema contract goes through L00.

- Model multilingual concepts, preferred/admitted/forbidden terms, synonyms, definitions, subject fields, case/morphology policies and provenance.
- Deliver TBX import/export and practical spreadsheet exchange with declared dialect support, unsupported-field preservation and explicit conflict handling.
- Use the same recognition semantics for highlighting, autocomplete, QA and MT context. Stored synonyms must actively participate in matching.
- Add resource editing, bulk maintenance, validation and scoped client/master/project policies.

**Match gate:** independent TBX consumer round trips preserve the supported concept model; multilingual positive/negative recognition fixtures agree across adapters and QA.
**Exceed target:** lower terminology miss and false-positive rates and faster maintenance tasks than relevant rival workflows.

### L06 — Bilingual formats and client-package handback

**Owns:** XLIFF/SDLXLIFF parsers, new `parser/packages/` and `services/packages.rs`. Proposes preserved-document contract; L00 integrates common parser dispatch.
**Starts immediately** on fixture acquisition and contract design.

- Preserve XLIFF 1.2/2.x and SDLXLIFF versions, inline-code relationships, segmentation, IDs, languages, states, locks, comments, extension metadata and skeletons.
- Deliver client-generated package open/edit/return workflows for Trados, memoQ, Wordfast, Transit and other formats identified by L01. Track each proprietary format separately; unsupported internals remain explicit blockers.
- Preserve untouched ZIP members and package/resource identity, quarantine client resources according to policy, validate archive bounds/paths, and support no-op round trips.
- Never substitute generic XLIFF export for proof of a native return-package workflow.

**Match gate:** original applications accept HouseCat-produced return packages and generate correct native targets; no-op and single-edit jobs preserve all unrelated content. Independent XML/package validation is required.
**Exceed target:** shorter safe handoff time and clearer actionable incompatibility diagnostics with no fidelity regression.

### L07 — Office, publishing and general document delivery

**Owns:** DOCX/XLSX/HTML parsers and new Office/OpenDocument/publishing/XML/PDF adapters, excluding L06 bilingual and L08 software formats.
**Starts immediately** on format inventory/fixtures; adapter implementation follows L06/L00 document contract.

- Implement faithful DOCX and XLSX target writing, preserving styles, formulas, sheets, fields, hyperlinks, headers/footers, notes and nontranslatable objects. Replace reconstructed-sheet export where original-workbook delivery is promised.
- Cover OpenDocument, HTML, generic XML and publishing formats required by the rival ledger. Separate native-editable delivery from extraction-only support.
- Define PDF/OCR and layout limitations honestly; deliver the relevant supported user job with appropriate local engines, rather than promising arbitrary perfect reconstruction.
- Provide local preview/document context and bidirectional segment anchors consumed by L11. Make desktop and headless dispatch use the same services.

**Match gate:** native applications open delivered artifacts without repair; structural/content comparison proves unrelated objects unchanged. Every advertised import/export format has a real target-generation job.
**Exceed target:** better delivery fidelity or lower correction/preview-navigation time on difficult documents, without hiding unsupported formats.

### L08 — Software/game resources, plurals and ICU

**Owns:** JSON, YAML, PO, Android XML, RESX, properties, Lua, CSV/script and subtitle/Markdown adapters; new variant services and variant-editor components.
**Starts immediately** on preservation repros; plural/variant integration follows the common contract.

- Preserve nested JSON schemas, arrays, non-string values, comments where supported, encodings, escaping, newline conventions and untranslated values.
- Make every plural/ICU branch editable and independently addressable, with locale-aware validation. Preserving a hidden plural value is not editable plural support.
- Harden Lua/game-table and subtitle delivery; preserve timing, speaker tags and metadata. Expose screenshot/context anchors through L12 interfaces.
- Define source identity for L02 reconciliation and L13 repository updates; translations must survive ordinary upstream changes.

**Match gate:** executable application/game fixture loads exported resources; all plural/ICU branches behave correctly in their locale; independent parsers and no-op comparisons retain schema and nontranslatable data.
**Exceed target:** faster resource-update resolution and fewer runtime localization defects than applicable software-localization rivals.

### L09 — Segmentation, alignment and reference documents

**Owns:** `core/segmentation.rs`, new `services/alignment.rs`, `services/reference.rs`, SRX interchange and associated standalone UI modules.
**Starts immediately** on corpus/rules; persistent segment changes depend on L02 and document contract.

- Integrate configurable segmentation/SRX with import; support preview, exceptions, locale-specific rules, join/split and safe resegmentation without losing translation relationships.
- Add bilingual alignment with correction, confidence and provenance; ingest reference documents/corpora and expose aligned/contextual reuse to L04.
- Support document-context and reference reuse as actual workflows rather than relabeling segment context scores.

**Match gate:** externally generated SRX fixtures produce expected boundaries; human-corrected alignment survives export/import; split/join/resegmentation preserves recoverable history, inline codes and stable mappings.
**Exceed target:** less correction time and higher useful reference reuse on identical document corpora.

### L10 — Review, LQA and project production workflow

**Owns:** new `services/review.rs`, `services/analysis.rs`, review/LQA/report components and fixtures. Uses L02 transactions and L03 QA; L00 owns schema registration.
**Starts immediately** with state-machine, review-artifact and acceptance design.

- Deliver attributed assignments, translate/review/approve/reject transitions, comments, tracked changes, conflict-safe bilingual external review export/import and reviewer return reconciliation.
- Implement LQA categories/severity/scoring, adjudication, audit trail and effective permission/QA gates. Revision history alone does not satisfy review.
- Add analysis/statistics, repetitions and match bands, progress/work estimates, reusable job templates and delivery checks. Support local vendor handoff and accounting exports where identified by L01.

**Match gate:** translator and reviewer complete a real return cycle while another segment changes locally; conflicts are explicit, approvals/attribution survive, and rejected or unauthorized transitions cannot bypass policy through CLI/MCP.
**Exceed target:** reduced review-cycle time and higher defect detection with controlled reviewer agreement and no loss of accountability.

### L11 — Adversarial native UI and translator productivity

**Owns:** editor/workspace views, native keyboard/focus handling, presentation components and CSS. L02 remains sole editor-store owner; L14 owns generic shared-library changes.
**Starts immediately** against current native app; later integrates lane-provided controls.

- Run a skeptical visual and interaction audit at 1024x768 and larger windows, 100/150/200% scaling, dark/light modes and long translated labels. Measure icon/button/toolbar space and visible working rows; verify resizing does not waste the viewport or clip content.
- Keep Cmd/Ctrl+K, menus, context menus and shortcuts on one live command catalog. Validate collisions, discoverability, selection/focus, disabled reasons and keyboard-only detached-window recovery.
- Verify actual Japanese IME composition, RTL caret/selection, grapheme-safe editing, screen readers and accessible focus/contrast. Synthetic key events do not prove IME correctness.
- Deliver search/replace, filtering, tag insertion, autocomplete, preview/research navigation and large-file virtualization without losing drafts or disrupting typing.
- Integrate voice, variants, review and terminology screens only through their lane contracts; keep product UI free of implementation jargon.

**Match gate:** independent users finish benchmark jobs keyboard-only and with assistive technology in the installed native app. No obscured text, overlap, oversized icons, unusable layouts or lost focus in the defined matrix; actual drag/overflow routes also work.
**Exceed target:** faster task completion and fewer actions/errors than relevant rival editors, with equal or better readability/accessibility. Attractive screenshots alone do not pass.

### L12 — Narrative context, visual context and controlled AI

**Owns:** character/voice services and repositories, voice-specific stores/API modules, character/phase screens, MT providers/prompts, screenshot/context services and AI evaluation fixtures.
**Starts immediately** with reachable-surface audit and restoration design; shared registrations go through L00.

- Restore accessible desktop character/voice management, explicit phase boundaries, attribution and timeline workflows using the preserved core and current character-card model. Audit every voice API binding against registered native commands; reconcile the two domains deliberately.
- Provide screenshots, strings-to-image anchors, contextual previews, source references and game-dialogue navigation; do not require cloud storage for assets.
- Integrate consistent character/phase/terminology context into local and optional cloud MT, interactive assistance and batch jobs. Support cancellation, bounded retries, provider error recovery and explicit destination selection.
- Preserve credentials in the OS store, redact diagnostics and maintain client-resource boundaries. Version prompts/models and retain provenance; human edits survive late responses.

**Match gate:** native users create a character/phase, attribute lines, translate, revise a card, review stale lines and export without inaccessible controls or silent context loss. Provider failures/cancellation and offline operation have reproducible fixtures.
**Exceed target:** blinded linguists find fewer wrong-voice/terminology errors and lower post-edit effort at declared cost/latency, without a general translation-quality regression. LLM judgments alone are insufficient.

### L13 — On-premises collaboration, repository lifecycle and automation

**Owns:** new on-premises service boundary, repository synchronization services, CLI/MCP command modules, automation/plugin APIs. Central entry points go through L00.
**Starts immediately** on local repository fixtures and protocol design; writable collaboration waits for L02/L10 contracts.

- Deliver pull/update/translate/commit/push and upstream conflict resolution for software localization using L02 reconciliation. Add reproducible jobs, hooks/connectors and explicit retries/idempotency.
- Provide optional authenticated on-premises projects, assignment/resource permissions, simultaneous-edit conflict handling and review workflow integration. Solo desktop remains fully usable without this service.
- Authorize writes on the service, not by trusting client UI state; never treat a shared SQLite file as a multiuser server.
- Ensure meaningful new domain capabilities are usable through desktop, CLI and MCP as appropriate. Keep business rules in shared services; publish versioned automation contracts and safe extension boundaries.

**Match gate:** two users and a local bare Git origin complete updates/review/delivery, with concurrent changes, disconnects and retries; no silent overwrite or permission bypass. Run the solo product with network access denied.
**Exceed target:** shorter update-to-delivery time, easier recovery and lower measured on-premises operating cost with equivalent governance.

### L14 — Shared-library delivery, installation and operations

**Owns:** shared frontend library worktree/PRs, backup/restore implementation, release/checksum/signing helper scripts, installer/onboarding documentation and operations fixtures. L00 integrates HouseCat manifests/locks/CI registration.
**Starts immediately** on clean installations and operations testing.

- Upstream every genuinely reusable UI/host/control improvement from the lanes to `jethac/tools-frontend-stack` through a focused PR with a second-app fixture where relevant. Keep translation semantics in HouseCat.
- Merge reviewed upstream changes, then have L00 update both npm and Cargo pins/lockfiles and validate the installed consumer. Do not leave permanent local forks or claim an unmerged shared PR is delivered. Existing separately owned upstream PRs stay outside this lane unless explicitly reassigned.
- Verify Windows/macOS/Linux install, upgrade, database migrations, backup/restore, corruption/disk-full recovery, uninstall policy and clean-machine operation. Maintain Rust/MSRV and native plugin permissions.
- Complete local onboarding, resource acquisition, help, diagnostics and supportable backup procedures. Audit account/license/network requirements against the local-product constraint.

**Match gate:** signed/package acceptance where distribution requires it, supported OS install/upgrade/rollback fixtures, restored-project equivalence and user-data preservation. Reusable changes work in HouseCat and an independent library consumer.
**Exceed target:** lower setup/recovery time, reduced operational burden and predictable costs demonstrated on clean systems.

### L15 — Independent adversarial acceptance and rival certification

**Owns:** `tests/acceptance/`, independent verification scripts and `docs/acceptance/competitive/`. No implementation ownership of the code it certifies.
**Starts immediately** with baseline defect reproduction and fixture review; remains active throughout integration.

- Read actual diffs and challenge lane claims. Reproduce failures through installed product and public adapters, using independent parsers/native applications rather than only HouseCat's own round-trip reader.
- Audit all 55 original scenarios plus expanded capability rows. Verify each multi-part scenario in full; splitting it across agents does not remove any clause.
- Test crash/restart, failed writes, stale async results, conflicting actors, malformed artifacts, network loss, zoom, IME, RTL and real window interactions on isolated data.
- Repeat measurements on the final integrated commit, assess practical/significant improvements and issue a rival-by-rival verdict with explicit evidence gaps.

**Exit:** every acceptance row independently signed off or explicitly failed/blocked. L15 can reject a slice and route a specific reproducer to its owner; it cannot declare missing work out of scope.

## 5. Rival accountability map

The named lead owns the complete rival checklist; support lanes own their respective implementation. L01 imports all five numbered scenarios from each report verbatim into the evidence ledger and maps each subcase, preserving the original report IDs. The table below is a routing summary, not a reduced scope.

| Rival | Accountable lead | Supporting lanes | Decisive jobs |
|---|---|---|---|
| memoQ | L06 | L03-L05, L07, L10, L12-L13 | Client packages/native outputs; game spreadsheets; terminology/QA; reviewer handoff; governed TM |
| Trados | L06 | L04-L05, L07, L10 | DOCX delivery; SDLXLIFF/SDLPPX/SDLRPX; inline/state fidelity; terminology; external review |
| CafeTran | L11 | L04-L07, L09, L12 | Keyboard/research workflow; fragment reuse; packages; terminology; configurable multilingual UI |
| OmegaT | L09 | L04-L08, L11, L14 | Offline resource/document delivery; SRX; spelling/RTL; portable resources; clean installation |
| Wordfast | L10 | L03-L07, L09, L11-L12 | Transcheck; native/package delivery; translation/review/context workflow |
| Transit | L09 | L04-L07, L10-L11, L13 | Reference-document reuse; native/package handoff; terminology/review; production scale |
| Swordfish | L06 | L04-L05, L07, L09 | XLIFF/XML fidelity; TBX/TMX/SRX; native deliverables and portable resources |
| Weblate | L13 | L02-L03, L08, L10 | Editable plurals; resource schema preservation; upstream sync; conflicts; reviewer authority |
| Phrase | L10 | L02-L04, L11-L13 | QA/confirmation; exact undo; confirm-to-reuse; visual context; governed review |
| Smartcat | L12 | L03-L07, L10, L13 | Confirm-to-TM; terminology QA; review; controlled AI; end-to-end delivery |
| Crowdin | L08 | L02-L03, L10, L12-L13 | Non-destructive updates; plurals/ICU; screenshots; repository automation; approval gates |

## 6. Launch waves and merge dependencies

### Wave 0: establish contracts and baseline

Launch L00, L01 and L15 immediately. L02 reproduces reimport/undo failures; L03 reproduces QA failures; L04 reproduces export truncation/policy failures; L11 audits native layout and commands; L12 inventories missing voice surfaces; L14 checks clean install/offline constraints. L05-L10 and L13 can collect fixtures and propose their narrow contracts concurrently. Do not rerun the entire expensive build matrix for documentation-only work.

First coordinator outputs: lane/file ownership registry, requirement ledger skeleton, preserved-document and mutation contract v1, allocated schema changes, test corpus locations and integration commands. Reuse existing contracts wherever adequate.

### Wave 1: trust and usable foundations

Merge small P0 fixes first: UTF-8 QA, export completeness/policy, exact undo and transactional reimport. In parallel merge independent UI repairs, shared-library fixes, voice reachability repairs, terminology semantics and format-preservation slices after their contracts are frozen.

Required gate before bulk workflows expand: L15 proves no lost work under failed imports/writes and undo/restart; resource policy is enforced through all adapters. A failing integrity gate blocks dependent merges, not unrelated fixture/research work.

### Wave 2: complete translator jobs

- L04 confirm-to-TM integrates with L02 transactions and L03 policy.
- L06/L07/L08 deliver formats/packages/variants using the shared preserved-document model.
- L09 contributes segmentation/alignment/reference retrieval; L05 supplies terminology to L03/L04/L12.
- L10 adds complete review transitions and external return; L11 presents the resulting workflows; L12 adds narrative and visual context.

Deliver vertical jobs: create -> import -> translate -> confirm/reuse -> QA -> review -> native/package export -> reopen in the original application. A backend-only feature is not accepted as a desktop product capability.

### Wave 3: teams, automation and scale

L13 merges writable collaboration after L02/L10 authority and state contracts pass. Integrate repository updates with L08 format identities and L02 reconciliation. L04/L09 optimize retrieval, L11 large-file interaction, L12 controlled AI and L14 supported operations. All performance changes retain correctness and recovery gates.

### Wave 4: match, then exceed

L15 certifies matched rows on the integrated product. L01 runs preregistered comparative measurements; implementation lanes address measured deficits. Repeat until all relevant capability and metric gates pass. Prepare honestly scoped intermediate releases, but never relabel them full completion.

External dependencies (licensed rival installs/package generators, native Office/publishing applications, supported OS machines, signing access and qualified linguists) get named blockers and owners. Prepare code/fixtures while waiting; missing access prevents the affected claim, not unrelated progress. No calendar promise until the first measured slices establish throughput and external-access lead times.

## 7. Integration, review and progress protocol

Each agent receives this assignment template:

```text
Lane and slice:
Integration base SHA / worktree:
Requirement and scenario IDs:
Owned files / forbidden shared files:
Published contract versions / dependencies:
Concrete deliverable and non-goals for this slice:
Match acceptance and exceed measurement:
Focused checks and native/manual evidence required:
Shared-library candidate and PR dependency:
Return: semantic commits, exact diff, evidence manifest, risks and remaining work.
Do not self-certify, overwrite another lane, drop tests, or shrink the ledger.
```

1. A lane submits a reviewable slice with tests appropriate to its behavioral risks. Include partial failure, concurrency and external compatibility checks where relevant; avoid tests that merely mirror implementation.
2. L15 or a separate qualified reviewer examines the diff and independently checks the acceptance behavior. The implementation author is not the only reviewer for integrity, formats or permissions.
3. L00 merges/replays the reviewed commits, applies centralized registration/migration/dependency patches, and records the resulting integration SHA. Resolve conflicts semantically, never by choosing an entire side blindly.
4. Run typecheck/lint, affected frontend/core tests and relevant adapter tests. At milestone/final merges run clean install, complete frontend/Rust suites, release checks, build/package and supported platform gates. Repeat native acceptance when affected behavior or shared-library pins change.
5. Publish one concise progress entry per accepted slice: changed user behavior, requirement coverage, tested SHA, evidence, regressions, open dependencies and next slice. Source-inspected, automated, native-observed and rival-verified evidence are separate labels.

A green unit suite cannot waive an unresolved native defect. A passed parser test cannot waive rival reopen failure. Preserve failures as reproducible fixtures and return them to the owning lane. Never log credentials, operate on personal translator databases, or silently replace user work to make a test pass.

## 8. Completion checklist

- [ ] L01: all eleven reports, 55 scenarios and full capability matrices traced to current evidence.
- [ ] L02: transactional reimport, exact undo, durable drafts and cross-adapter conflict safety.
- [ ] L03-L05: effective multilingual QA, complete governed TM/TBX exchange, terminology lifecycle and atomic confirm-to-reuse.
- [ ] L06-L09: faithful formats/packages, editable variants, native target delivery, SRX/alignment/reference jobs.
- [ ] L10: attributed review/LQA, external handback, analysis and production workflow.
- [ ] L11: adversarial native UI, CmdK, keyboard/IME/RTL/accessibility and large-project acceptance.
- [ ] L12: restored desktop voice/phase surfaces, visual context and independently demonstrated AI/voice benefits.
- [ ] L13: conflict-safe repository workflows, optional governed on-premises teams and automation parity.
- [ ] L14: reusable changes merged upstream and adopted; verified supported-platform operations and offline independence.
- [ ] L15: independent rival-by-rival match certification on the delivered tree.
- [ ] L01/L15: predeclared exceed criteria satisfied across all relevant comparative metric families; costs and limitations published.
- [ ] L00: final integrated source, documentation, dependency pins, artifacts and evidence agree; no unowned/hidden blockers.

Until every applicable item is supported by evidence, report the actual matched/exceeded rows and remaining gaps. Do not report one invented overall completion percentage.
