# HouseCat competitive implementation: multi-agent attack plan

Date: 2026-09-08. Execution baseline: merged master `41e233e95f0595028b342a74d7ec3ebab067aa3a`.
Status: **execution underway in `integration/attack-plan`; individual assignments and acceptance state are tracked in [STATUS.md](docs/implementation/attack/STATUS.md).**

**Execution reading order:** sections 1-3 establish constraints; section 4 assigns ownership; sections 5-8 define acceptance; sections 9-13 provide the model policy, required context packet, source map, initial work slices and dispatch/check commands. A lane description alone is not a sufficient assignment for a cheaper execution model.

The complete Markdown execution set is [docs/rival-parity/README.md](docs/rival-parity/README.md), with16 lane plans,11 full rival checklists, dependency ordering, current recovery state and acceptance rules. It preserves this plan and all424 source requirements.

## 1. Mission and evidence

Match the relevant product capabilities of all eleven assessed competitors, then demonstrate better outcomes on the declared competitive metrics. Deliver a complete desktop product and, where teamwork requires it, an optional on-premises service. HouseCat itself must not require a cloud product backend. User-selected cloud translation/LLM providers remain allowed.

The evidence inputs are [the competitive assessment](docs/competitive/README.md), its eleven linked reports, and [MATCH_PLAN.md](MATCH_PLAN.md). Those documents describe the September 6 baseline `890bdbee`, not the current product. This plan supersedes their execution order and lane assignments; it retains their capability scope and all 55 acceptance scenarios. Historical reports are preserved unchanged so gaps are not silently erased.

Current foundations worth keeping:

- Revision-checked editor writes and confirmation, retained conflicting drafts, native edit authority, queued-write tracking and guarded native handoff.
- Shared workbench, controls, icon set, Cmd/Ctrl+K, command-driven detach/return, and substantial compact-layout repairs.
- Hardened backup/restore and database migration paths; shared core with desktop, CLI and MCP adapters.
- Template preservation in several formats, Lua game-text workflows and spreadsheet ingestion.
- Latest merge validation: 468 frontend tests, 585 Rust tests, release checks, production build and GitHub Actions including packaging passed. These are historical validation results, not tests run by writing this plan.

At the execution baseline, risks included destructive source reconciliation, inexact propagation undo, unwired terminology QA, unsafe Unicode preview slicing, incomplete TMX export, format delivery gaps and missing desktop voice routes. These are hypotheses to reproduce against the pinned tree, not permanent facts: initial work has already corrected the preview and expanded TMX delivery. Consult STATUS.md and the independent baseline audit for current evidence. Native zoom, IME and docking acceptance and complete rival certification remain open.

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

- Upstream every genuinely reusable UI/host/control improvement from the lanes to `splatterfacegames/jethaforge` through a focused PR with a second-app fixture where relevant. Keep translation semantics in HouseCat.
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

## 9. Model assignments and task sizing

The user prefers Astra planning, cheaper execution, then Astra integration and verification. Apply that policy explicitly when creating agents; do not inherit Astra for all workers by accident.

| Role or slice | Model ID | Initial reasoning | Dispatch policy |
|---|---|---|---|
| L00 planning/contracts/integration | `gpt-6-astra` | high | Resolve architecture, shared contracts and semantic merge conflicts |
| L15 independent final verification | `gpt-6-astra` | high | Separate context from the implementer; examine actual diff and independent requirements |
| L02 transaction/reconciliation design, L06 package fidelity, L13 writable team authorization | `gpt-5.6-sol` | high | Use for difficult slices after Astra freezes requirements; escalate cross-lane architecture to L00 |
| Other implementation slices | `gpt-5.6-terra` | medium; high for interacting state | Default worker; one user-visible behavior per slice, explicit failure cases |
| Mechanical inventory, bounded fixtures, known-root-cause local fixes | `gpt-5.6-luna` | medium; high for edge-case logic | Only with fully specified inputs, outputs, allowed files and an independent oracle |

These are execution choices, not a promise of measured relative quality or fixed task cost. Compare accepted work and repair effort after the first slices. Two failed correction cycles on the same acceptance case, or one discovered contract ambiguity, trigger escalation to L00. Preserve the reproducer and useful work; do not keep retrying a cheap model without new information.

Luna must not independently design a schema migration, invent a package dialect, decide reconciliation ambiguity, define authorization, or refactor the whole editor store. It can implement a narrow helper or fixture within an approved design. Terra may propose design alternatives but must stop dependent edits when a cross-lane contract is unresolved. No agent may lower the acceptance bar to fit its model.

Use fresh worker context with the complete packet below. With this session's agent API, model overrides require `fork_turns="none"` or a bounded numeric history fork; a full-history fork inherits the parent model. Prefer `none` and a self-contained packet rather than shipping the entire conversation. Spawn instructions include exact model and reasoning, branch, worktree and packet path. Do not run workers on a mutable packet: record its Git blob or commit hash.

Reviewers receive the requirement, constraints, acceptance oracle, diff and test results. They first form their own checklist before reading the author's explanation. A separate Astra instance is independent of the author's reasoning, but still needs real tests/native trials; model agreement is not evidence of product correctness.

## 10. Mandatory execution packet: no blanks at dispatch

L00 writes one committed `docs/implementation/attack/packets/<slice-id>.md` for every dispatched slice. The first-slice definitions in section 12 supply concrete starting work; this packet pins their variable paths, dependencies and fixtures to the integration commit. Do not send a worker only “implement L07” or “read MATCH_PLAN.”

Each packet must contain all of the following, with actual values rather than placeholders:

1. **Identity:** slice ID, accountable lane, chosen model/effort, integration SHA, packet SHA, absolute Windows worktree, branch and current upstream shared-library pin. State whether the slice is implementation, fixture acquisition or acceptance only.
2. **User outcome:** one before/after example in product terms. Copy the relevant source-report capability and numbered acceptance subclauses into the packet, with report links and stable requirement IDs. Include all clauses; a link alone is not context.
3. **Current call path:** concrete caller -> adapter -> shared service -> repository/parser -> visible publication, including named functions and existing tests. Mark missing components as proposed. Source files at the pinned SHA override stale historical line numbers and documentation.
4. **Allowed edits:** exact existing files and new paths. List adjacent files that must remain with another lane and name that owner. Include test/fixture ownership. Shared wiring is a separate coordinator patch, not an implicit grant to edit registrations.
5. **Inputs and outputs:** real request/response examples, field names and types, null/optional semantics, state transitions, format versions, error codes/messages, cancellation behavior, and desktop/CLI/MCP exposure required for this slice. Copy relevant approved contract excerpts. Never fabricate an API signature to fill this section.
6. **Invariants:** what must survive a no-op, successful change, failed write, retry, crash/restart, stale completion and conflicting external edit. Include locale/encoding/inline-code/resource-policy conditions when relevant.
7. **Implementation sequence:** ordered steps with bounded subresults. Identify the existing component to extend, the reason for any new dependency, and the precise integration seam. Give enough detail that the worker need not choose the product policy.
8. **Acceptance table:** concrete fixture input, action, expected persistent state, expected visible result and independent oracle for success, boundary and failure cases. Declare any manual/external acceptance separately. Include a regression that would fail on the old behavior where practical.
9. **Verification commands:** exact commands from the assigned worktree, expected selected-test count or names, temporary data paths, environment setup and test artifacts. Require nonzero tests for filters; a zero-test pass is not validation. Expected totals may change as tests are added; record actual results.
10. **Dependencies:** accepted prerequisite commit IDs and contract versions. A planned, failed or unmerged dependency is not satisfied. If the slice is preparation only, prohibit dependent production edits and define the preparation deliverable.
11. **Stop/escalation conditions:** ambiguous matching, unsupported dialect, absent licensed generator, unexpected dirty files, missing service authority or conflicting ownership. Report the exact question/reproducer to L00; continue only independent work. User approval is needed only when required by the actual action or a material scope decision.
12. **Return format:** semantic commits, changed files, acceptance results with commands and exit codes, native/external evidence, deferred clauses and coordinator integration patch. Explicitly report “not run” and “blocked” rather than implying completion.

**Readiness check before spawning:** L00 must be able to answer “Which files?”, “What behavior?”, “How will failure appear?”, “Who owns dependencies?” and “What proves success?” from this packet alone. If it cannot, L00 finishes the design or dispatches an explicitly bounded discovery task to Sol/Astra. An unresolved architecture problem never becomes an underspecified Luna coding task.

### Shared invariants copied into every implementation packet

- Keep installed solo use local/on-device; optional on-premises collaboration and selected cloud MT are separate. Do not add a required cloud account, hosted storage or online runtime check.
- Rust business behavior belongs in `crates/housecat-core`. `src-tauri` is a desktop adapter and `crates/housecat-headless` supplies CLI/MCP adapters. A UI guard alone never enforces data or export policy.
- Use the existing edit operation contract: expected revision, canonical request identity, durable receipt and before/after history. Do not silently rebase external changes. Only a queued write's own successful acknowledgement may advance its successor's revision.
- Draft text and committed segment text are distinct. Save failure/conflict preserves draft, ownership and selection. A clean “nothing saved” result is not inherently a failed flush; accepted pending writes still have to settle before handoff.
- Native editor authority fails closed until registration and after disposal. The frozen owner may flush an existing draft but cannot accept new edits. Standalone browser behavior is a separate tested path.
- Stable project/file/segment identity and session/generation ownership govern async publication. Cancelled or stale results must not mutate a newly selected project or discard newer input.
- Master TM is protected, project/client resources carry scope and provenance, and unsupported metadata is never silently discarded. Changes in policy require explicit contract review.
- Reusable controls, host/session behavior and commands go upstream through L14; translation semantics stay here. Never edit installed `node_modules` to ship a fix.
- Preserve both current character-card and voice-profile data domains. Do not resurrect an old UI/store wholesale over reconciled code merely because it compiled historically.
- Use isolated fixture databases/profiles and native backslash filesystem paths. Never clean, migrate or reset a user's real project to obtain a passing test.

## 11. Source entry map for packet authors and workers

Paths below are relative to the pinned worktree. They are starting points confirmed on the baseline, not a license to edit another lane's files. Locate symbols with `rg -n` rather than relying on historical line numbers.

| Lane | Read first | Behavior to trace / nearby evidence |
|---|---|---|
| L01 | `docs/competitive/README.md`, all eleven reports, `MATCH_PLAN.md` sections 4-5 and 8 | Report capability rows and five numbered scenarios; preserve edition/source/evidence distinctions |
| L02 | `crates/housecat-core/src/services/edit.rs`, `db/operation_repo.rs`, `db/segment_repo.rs`, `src-tauri/src/commands/file.rs`, `src/stores/editorStore.ts` | `apply_edit`, `reimport_file`, `propagateTranslation`, `undoLastPropagation`; `editorStore.test.ts`, `crates/housecat-headless/tests/cli_segment_edit.rs` |
| L03 | `crates/housecat-core/src/core/qa_engine.rs`, `src-tauri/src/commands/qa.rs` | `QaEngine::check_batch`, `find_inconsistent_translations`, `check_rule`; existing inline engine tests |
| L04 | `crates/housecat-core/src/services/tmx_io.rs`, `services/tm_write.rs`, `services/tm_match.rs`, `db/tm_repo.rs`, `models/translation_unit.rs` | `export_tmx`, `get_tus_for_fuzzy`, resource type/policy, matching and write callers; `src/stores/tmStore.test.ts` |
| L05 | `crates/housecat-core/src/parser/tbx.rs`, `db/glossary_repo.rs`, `src/lib/glossaryMatching.ts`, `src/stores/glossaryStore.ts` | Concept projection and recognition; `glossaryMatching.test.ts`, `glossaryStore.test.ts` |
| L06 | `crates/housecat-core/src/parser/common.rs`, `parser/sdlxliff.rs`, `parser/xliff.rs`, `parser/mod.rs`, `src-tauri/src/commands/file.rs` | Source-template storage, `write_file`, `segments_to_parsed_file`, desktop export projection; inline parser tests |
| L07 | `crates/housecat-core/src/parser/docx.rs`, `parser/xlsx.rs`, `parser/html.rs`, `parser/mod.rs`, `src-tauri/src/commands/file.rs` | Actual read/write support; desktop XLSX reconstruction versus shared writer rejection |
| L08 | `crates/housecat-core/src/parser/json_i18n.rs`, `parser/po.rs`, `parser/yaml.rs`, `parser/lua_table.rs`, `docs/game-localization.md` | No-op/edited export, plural-zero versus remaining plural branches, non-string/schema preservation |
| L09 | `crates/housecat-core/src/core/segmentation.rs`, `parser/common.rs`, `services/tm_match.rs` | Current segmentation and context use; alignment/reference services are proposed additions |
| L10 | `src/stores/editorStore.ts`, `crates/housecat-core/src/models/segment.rs`, `services/edit.rs`, `src/lib/api.ts` | `confirmSegment` currently marks reviewed; trace what QA/TM/review operations actually run, not comments alone |
| L11 | `src/components/workspace/HousecatWorkspace.tsx`, `actions.ts`, `src/hooks/useKeyboardShortcuts.ts`, `src/lib/editorSession.ts`, `windowHost.ts` | Existing component/session tests and `docs/acceptance/2026-09-07-shared-ui-native.md`; preserve tested host handoff |
| L12 | `src/lib/voiceApi.ts`, `src/stores/voiceStore.ts`, `src-tauri/src/main.rs`, `crates/housecat-core/src/services/voice.rs`, `services/character.rs`, `src/components/characters/` | Native invoke names versus registrations, screen reachability and current character-card behavior; `cli_voice.rs` |
| L13 | `crates/housecat-headless/src/cli/`, `src/mcp/server.rs` within that crate, `crates/housecat-core/src/git/`, `src-tauri/src/commands/git.rs` | Public command authority, repository operations; `mcp_stdio.rs`, `cli_roundtrip.rs`, `cli_segment_edit.rs` |
| L14 | `docs/implementation/SHARED_SESSION_ADOPTION.md`, `docs/releasing.md`, `scripts/verify-release-version.test.mjs`, `crates/housecat-core/src/db/project_backup.rs` | Current shared dependency, clean-install credential path, backup/migration fixtures; do not print secrets |
| L15 | All relevant reports, actual slice diff, `tests/e2e/core-workflow.spec.ts`, `docs/acceptance/2026-09-07-shared-ui-native.md` | Separate source inspection, mocked/component coverage, native observations and external-product acceptance |

Read directory-scoped `AGENTS.md` if present before touching its files. Historical `CLAUDE.md` contains pre-extraction architecture paths; verify against the current workspace. For actual native testing, read the repository's `.agents/skills/testing-housecat-desktop/SKILL.md` and preserve its isolation requirements subject to current user authorization.

## 12. Concrete first slices and acceptance oracles

These are the first bounded assignments, not a replacement for the full lane deliverables. Later slices must meet the same packet standard. “Preparation” results are useful deliverables but cannot be counted as implemented product features.

### L01-01 — Preserve and enumerate the evidence (Luna; documentation only)

Read all twelve files in `docs/competitive/`. Create `docs/competitive/requirements.csv` with one row per capability-table entry and separate rows for each acceptance subcase. Use IDs `<rival>-cap-<ordinal>` and `<rival>-scenario-<1..5>-<subcase>`. Preserve source wording in a quoted UTF-8 CSV field, source URL, report path, edition caveat and evidence type. Do not paraphrase a compound scenario into one easier assertion. Add a count manifest per report. L00 supplies lane routing from section 5 and reviews ambiguous relevance; the worker leaves it `unassessed` rather than excluding it. Oracle: L15 independently enumerates all eleven reports, checks exactly 55 parent scenarios and reconciles every table row and child clause with the CSV. This slice changes no product code and makes no new competitor claims.

### L02-01 — Specify and reproduce exact undo (Sol; bounded integrity slice)

Trace propagation and undo in `editorStore.ts` plus target/status persistence. Fixture: A is source donor; B and C have the same source but distinct existing targets and statuses; record all IDs and snapshots. Propagate with overwrite, undo and reload. Expected: B/C equal their exact pre-propagation states, including status; A is unchanged. Additional fixtures: second edit to B before undo must cause a conflict without overwriting it; one database failure must produce declared atomic rollback or an explicit per-target receipt, never UI/database disagreement. First output is failing regression evidence and a concrete batch-operation design using existing `OperationEnvelope`, `PlannedSegmentChange` and operation repository. L00 accepts transaction/receipt policy before production changes. Do not “fix” this by retaining only a frontend array that disappears on restart. The dispatched L02-02 implements atomic propagation and durable exact undo in the core. A subsequent, separately numbered reconciliation slice applies approved transaction machinery to source reconciliation; ambiguous source identity goes to L00 rather than positional guessing.

### L03-01 — Eliminate the Unicode QA preview panic (Luna; ready after packet pinning)

Allowed production file: `crates/housecat-core/src/core/qa_engine.rs`; keep regression tests in its existing test module. Reproduce through public `check_batch`: two segments with identical nonempty source, distinct nonempty targets, inconsistency rule enabled. First target is `a` followed by twenty `あ` characters; the existing byte-30 slice crosses a character boundary. Required preview semantics for this slice: at most 30 Unicode scalar values, with an ellipsis only when additional scalar values exist. Preserve sorting, at-most-three preview variants, issue assignment, severity and the enabled-rule gate. Add cases for short multibyte text with no ellipsis, long ASCII, supplementary-plane characters and disabled inconsistency rule. Use safe character iteration rather than byte indexing; do not change span-unit conventions or add a dependency. Run the engine tests and demonstrate that the panic regression fails before the fix. This closes the crash defect only, not terminology QA or grapheme-aware editor acceptance.

### L04-01 — Remove TMX truncation without losing resource semantics (Terra high; L04 owner)

Trace `export_tmx` and repository enumeration. Seed 100,001 unique units, including same-text units with different context/voice/provenance, and export under an allowed resource policy. Required behavior: every eligible identity is exported once; no arbitrary row/search cap; declared metadata round-trips through an independent TMX reader. Require a consistent export snapshot so concurrent inserts/deletes do not duplicate or omit units across pages. Do not raise 100,000 to another finite limit or reuse fuzzy candidate retrieval as a complete export API. L00 approves resource-policy and metadata mapping from actual model fields before implementation; if policy is not represented, submit a schema/contract request rather than guessing. Protected-resource attempt must leave a previously absent output absent and an existing destination byte-identical. Inject output failure and verify no apparent successful partial delivery. Separate pagination, policy and metadata commits if independently coherent; this parent slice passes only after all specified cases do.

### L05-01 — Make recognition semantics explicit (Terra; implementation after contract)

Map actual native and frontend matching callers. Prepare entries with canonical source, source synonym, preferred target, admitted target synonym, forbidden form and case-sensitive abbreviation. Cases: canonical hit, synonym hit, irrelevant source, exact-boundary rejection inside a longer word, case mismatch, Japanese text and combining characters. Record expected findings separately for highlighting, suggestion and QA. L00/L03/L05 freeze shared matching/span semantics before wiring; source synonyms must be active but may not make every target synonym a forbidden form. Implement one recognition path and its public tests, then send the shared interface to L03. A stored synonym field or mock-only matcher does not pass.

### L06-01 — Prove a preserved bilingual no-op (Sol; one format first)

Start with SDLXLIFF, not every proprietary package. Acquire a fixture with two `mrk` segment IDs, reversed target ordering, inline code, lock/state, comment, language and SDL extension metadata. First prove import -> database -> export with no edits; then change one unlocked target. Compare IDs, inline relationships and all unrelated nodes against an independent XML oracle. Unsupported metadata must survive unchanged or produce an explicit unsupported result, not disappear. Document desktop/shared writer differences. L00 approves the preserved-document representation before schema/dispatch edits. Native Trados reopen is a separate mandatory external gate; lack of a licensed installation cannot be reported as success. Package container support is a later slice after the single-file contract passes.

### L07-01 — Establish the DOCX preservation contract (Terra; fixture/design preparation)

Create a tiny redistributable DOCX with bold/italic runs, a table, hyperlink, header, footer, footnote and an embedded nontranslatable object. Enumerate package members and translatable spans with an independent ZIP/XML reader; record the expected edited text and members that must remain unchanged. Trace current import, desktop export and canonical writer and reproduce the unsupported delivery. Return a proposed run-to-segment mapping, inline-code treatment and preservation manifest for L00/L06 review. Do not implement a new plain document containing just extracted paragraphs. After the contract is approved, dispatch DOCX no-op and single-target write-back as separate implementation slices; Word/LibreOffice no-repair opening remains explicit acceptance.

### L08-01 — Expose the plural editing gap (Terra; one format first)

Use PO input with `msgid`, `msgid_plural`, distinct `msgstr[0]` and `msgstr[1]`, context, fuzzy flag, references and a language header. Record current parser/database/UI projection and prove whether both targets are independently reachable. No-op must retain both; editing variant 1 must change only variant 1. L00/L06 approve stable variant identity and revision ownership before adding fields or changing the editor. Deliver parser-to-service support and a lane-local variant control behind the approved interface; L11 integrates the main editor. Retaining an uneditable second variant in metadata does not close the requirement. JSON schema preservation is a separate slice with numeric/boolean/null/array cases.

### L09-01 — Establish segmentation boundaries (Terra; fixture/design preparation)

Build a bilingual segmentation corpus containing abbreviations, decimal numbers, quoted punctuation, Japanese full stops, paragraph boundaries and inline codes. Specify expected boundaries explicitly and record current `core/segmentation.rs` results. Acquire a small externally authored SRX ruleset with redistribution permission. Trace where import currently segments or bypasses segmentation. Propose integration and stable join/split mapping to L00/L02; do not rewrite existing project segments in this slice. Later implementation must preserve recoverable source/target relationships through resegmentation.

### L10-01 — Define confirmation and review without conflating them (Terra high; contract preparation)

Trace `confirmSegment` -> `segmentApi.confirm` -> registered command -> shared edit service. Record which statuses, QA calls and TM writes actually occur. Draft a state/permission table for translate, confirm, review, approve/reject and override using current model fields; include actor, expected revision, QA snapshot, allowed transition, TM policy and returned receipt. Fixtures include failed QA, stale revision, unauthorized reviewer and retry after successful acknowledgement. L00/L02/L03/L04 accept this contract before production wiring. Do not silently change all existing “reviewed” rows to “approved.” External review return is a later slice with stable IDs and conflict handling.

### L11-01 — Audit and repair one native layout defect (Terra; UI only)

Use an isolated native fixture with long filenames, Japanese source/target, tags, notes and nonempty TM results. Capture the editor at 1024x768 logical, 150% scaling; inspect toolbar/icon area, visible rows, target clipping and focus. Select one reproduced defect and specify before/after acceptance in the packet; edit only its presentation owner files. Verify at 100% and 200%, both themes, with small->large->small resizing and keyboard access. A production native capture plus actual interaction is the oracle; jsdom rectangles and a browser screenshot alone are insufficient. Send generic Button/dock fixes to L14 instead of patching dependencies. Do not refactor draft ownership while repairing spacing.

### L12-01 — Audit and restore one missing voice route (Terra high)

Produce a table of `voiceApi.ts` invoke names, matching Tauri registration, core service, store caller and reachable screen. Distinguish current character-card operations from the preserved phase/voice model. Pick the smallest missing user job: list/create a character and phase and reopen it from the desktop. L00 first approves identifiers and the connection between both data domains. Then wire that route using existing services and current shared controls, with desktop invocation/serialization tests and a real isolated native create/restart observation. Do not copy old `VoiceView`/timeline files wholesale or claim browser mock data proves native reachability. Phase-boundary stamping and stale-line rework follow as separately packeted jobs.

### L13-01 — Specify a local repository update job (Terra; fixture/protocol preparation)

Create a local bare Git origin and two isolated clones. Seed resource A/B, translate A locally, commit an upstream edit to B and an addition C, then document current pull/import behavior. Expected target contract: A's translation survives, changed B retains recoverable work with review status, C is new, and simultaneous target edits produce explicit conflicts. Use L02 reconciliation and L08 stable identities; do not introduce a second merge algorithm. Return CLI/MCP request/response examples based on actual commands and a missing-command list. Writable team auth implementation is a later Sol slice after the server/actor contract is approved.

### L14-01 — Verify the shared-consumer boundary (Terra)

Read both dependency pins and `SHARED_SESSION_ADOPTION.md`. Validate the current consumer's palette and handoff tests from a clean install using the existing private-dependency credential mechanism without printing secrets. Inventory the first L11 generic-control defect and reproduce it in a minimal second-app fixture in the library worktree. Ship a library PR only when it fixes an actual reusable defect; include the HouseCat adoption patch and required npm/Cargo pin updates as an L00 request. Do not reopen or merge the separately owned historical shared PR queue. A local tarball proves development behavior only; final acceptance uses the merged library commit.

### L15-01 — Independently reproduce the six P0 categories (Astra)

Before reading implementation summaries, derive an acceptance checklist from the original synthesis: source-update preservation, undo, QA, governed TM export, format fidelity and verification baseline. Use the current pinned source and isolated fixtures; record each category as reproduced failure, source-derived risk, verified pass or external blocker. Include concrete steps and artifacts. Challenge the known-failure assumptions if current evidence differs. Feed minimal reproducers to lane owners and keep the pre-fix evidence; do not fix the same production code and then serve as its sole acceptance reviewer.

## 13. Worktree setup, checks and handoff details

L00 creates worktrees and assigns real paths/branch names before spawning. Workers do not switch the root checkout, run broad resets/cleans, or move files from another lane. Require a clean assigned worktree at startup; inspect unexpected changes and report their ownership instead of deleting them.

The following commands are examples of validated project script names. L00 substitutes the actual lane and test files into the packet; placeholders are not executable instructions for a dispatched worker.

```powershell
# Run inside the assigned lane worktree, never the older root checkout.
git status --short
git rev-parse HEAD
node --version
rustc --version

# Only on first setup or after dependency changes; dependency auth is preconfigured by L00.
npm ci

# Example: QA worker's isolated Rust output and focused engine tests.
$env:CARGO_TARGET_DIR = 'B:\housecat\artifacts\attack\l03\target'
cargo test --locked -p housecat-core core::qa_engine

# Example: editor owner, when that store changed.
npm run typecheck
npm test -- src/stores/editorStore.test.ts

# Release helper changes.
npm run test:release

# Before returning a patch.
git diff --check
git diff --stat
```

Use a unique Cargo output directory per active writer; a shared target directory can serialize builds and confuse evidence. Native fixture DB/profile paths are separately unique and follow the repository native-testing skill. Do not assume setting `CARGO_TARGET_DIR` isolates runtime data. Limit simultaneous heavy builds according to machine capacity even when all agent slots are occupied.

Coordinator milestone checks use actual package scripts: `npm run typecheck`, `npm run lint`, `npm test`, `npm run test:release`, `npm run build`, `cargo test --locked --workspace`, and the repository's CI Clippy/MSRV/packaging configuration. Some current lint/bundle warnings predate this programme; name them, do not hide new ones. Do not install new toolchains or change dependency versions merely to bypass a failing check.

Every return includes this filled structure:

```text
Slice / base SHA / result SHA / model:
Accepted requirement IDs and exact behavior delivered:
Changed files and semantic commits:
Tests: command, exit code, selected tests, artifact path:
Native/external observations: environment, steps, result, artifact:
Failures or checks not run:
Contract/migration/shared-library changes requested from L00:
Deferred acceptance clauses and exact reason:
Next independently executable slice:
```

L00 checks the actual commits and artifacts before accepting the return. Keep worker output concise, but never omit failures, altered contracts or loss of existing behavior. Store long logs as artifacts and quote only the relevant result. After an integration or contract change invalidates the packet, repin and amend it before further dependent work; do not let agents guess which version of the plan applies.


## 14. Dispatch map and context sufficiency audit

Every active worker starts from a committed packet below, plus the pinned source and named fixtures. L00 must review the packet as though the worker has no conversation history. These initial packets intentionally distinguish preparation from permission to change production; later implementation requires a new approved packet with concrete contracts.

| Lane | Initial packet | Approved follow-up |
|---|---|---|
| L01 | [L01-01](docs/implementation/attack/packets/L01-01.md) | New packet required before dependent implementation |
| L02 | [L02-01](docs/implementation/attack/packets/L02-01.md) | [L02-02](docs/implementation/attack/packets/L02-02.md) |
| L03 | [L03-01](docs/implementation/attack/packets/L03-01.md) | New packet required before dependent implementation |
| L04 | [L04-00](docs/implementation/attack/packets/L04-00.md) | New packet required before dependent implementation |
| L05 | [L05-01](docs/implementation/attack/packets/L05-01.md) | New packet required before dependent implementation |
| L06 | [L06-01](docs/implementation/attack/packets/L06-01.md) | New packet required before dependent implementation |
| L07 | [L07-01](docs/implementation/attack/packets/L07-01.md) | New packet required before dependent implementation |
| L08 | [L08-01](docs/implementation/attack/packets/L08-01.md) | [L08-02](docs/implementation/attack/packets/L08-02.md) |
| L09 | [L09-01](docs/implementation/attack/packets/L09-01.md) | New packet required before dependent implementation |
| L10 | [L10-01](docs/implementation/attack/packets/L10-01.md) | New packet required before dependent implementation |
| L11 | [L11-01](docs/implementation/attack/packets/L11-01.md) | [L11-02](docs/implementation/attack/packets/L11-02.md) |
| L12 | [L12-01](docs/implementation/attack/packets/L12-01.md) | [L12-02](docs/implementation/attack/packets/L12-02.md) |
| L13 | [L13-01](docs/implementation/attack/packets/L13-01.md) | New packet required before dependent implementation |
| L14 | [L14-01](docs/implementation/attack/packets/L14-01.md) | New packet required before dependent implementation |
| L15 | [L15-01](docs/implementation/attack/packets/L15-01.md) | New packet required before dependent implementation |

Before each production dispatch, L00 checks these failure-prone details explicitly:

- A named field has its actual serialized representation, identity scope, revision guard and authority owner. External format IDs are not assumed globally unique; persisted HouseCat UUIDs and format reconciliation keys are distinct.
- Transaction receipts are the exact durable public outcome, not a different internal type deserialized later. Replays cannot reconstruct historic results from mutable live rows.
- Async acceptance includes A -> B -> A selection changes, late completion, failed persistence and retry without duplicate creation. Capture generation as well as project ID.
- Interchange acceptance includes no-op preservation, one edited unit, absent versus empty values, regional language tags, unknown metadata and a failure beyond any former chunk boundary. Use an independent reader where feasible.
- UI assignments name shared controls, narrow-screen wrapping, focus and IME composition expectations. Native interaction proof remains separate from component tests or source inspection.
- Build ownership includes one process per node_modules directory and an explicit lease for any shared Cargo target. A missing compiled frontend is a build prerequisite to resolve, not proof of a Rust implementation defect.
- Fixture validation proves fixture syntax only unless it invokes the product. Reports must distinguish proposed expected results from executed behavior.

If any answer is unresolved, dispatch a bounded discovery task with a specified report/fixture output. L00 resolves the product policy and republishes the implementation packet before cheaper workers edit dependent production code. Completed preparation never silently authorizes schema changes.
