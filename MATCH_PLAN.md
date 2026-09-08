# HouseCat Match and Exceed Implementation Plan

> **For agentic workers:** Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` to implement this plan task by task. Checkboxes record accepted deliverables, not intent. Independent work may run in parallel; database migrations and shared interfaces require coordinated ownership.

**Goal:** Match every relevant capability and quality baseline of the eleven assessed rivals, then demonstrate measurable advantages across the relevant metric families without sacrificing correctness, translator ownership or local/on-premises operation.

**Architecture:** Keep shared domain operations in `crates/housecat-core`; desktop, CLI and MCP call the same services. Preserve documents through typed, reversible transformations and persist translator operations transactionally. Add an optional authenticated on-premises team service over the same domain contracts; a solo installation remains complete without it.

**Tech stack:** Existing Rust workspace, SQLite, Tauri 2, React/TypeScript, local libgit2 and pluggable MT providers. Add dependencies only for a defined deliverable, with license, platform and offline-distribution checks; do not rewrite the application to pursue this plan.

**Spec and evidence:** User instruction to match and exceed all rivals on all relevant metrics; [competitive synthesis](docs/competitive/README.md) and its eleven reports; [PRD](PRD.md), [technical design](TDD.md), [voice design](DESIGN-voice-aware-mt.md), [Milestone B plan](MILESTONE-B-PLAN.md). Older documents contain historical paths and conflicting scope statements; current user requirements and inspected implementation prevail.

**Plan date:** 2026-09-06. **Baseline commit:** `890bdbee73ef7ddee5060cc2e3d8de1b802e75c5`. **Status:** planned, not implemented or competitively certified.

## 1. Global constraints

- HouseCat itself runs entirely on-device or on-premises. No required vendor account, hosted backend, cloud storage, online license check, telemetry or cloud build step to use the installed product.
- Optional user-selected cloud MT/LLM services are allowed. Preserve DeepL, OpenAI, Ollama and compatible-server integrations. Clearly distinguish project custody from data intentionally sent to a selected provider.
- The complete solo CAT workflow works offline. Team collaboration and repository automation can use an administrator-controlled LAN/on-premises server. Cloud infrastructure is never the solution to a missing product workflow.
- Never lose acknowledged edits, silently overwrite conflicting work, truncate an export, discard unrecognized document metadata, or silently convert unsupported constructs. An actionable refusal protects interim users; it does not count as final feature parity.
- Master TM is read-only within project operations; client assets remain distinguishable. Export/merge/retrieval permissions are enforced in shared services and every package route. Owner-authorized local backup/restore is separate from client-facing export.
- Phase boundaries remain explicit human/agent decisions with attribution and rationale. No text-derived heuristic boundary detection. Scoped few-shot retrieval never silently falls back to neutral examples.
- Existing voice-disabled behavior remains compatible unless a documented correctness issue requires change. Review the current context-match bypass explicitly; do not casually alter its locked semantics while fixing another task.
- Use isolated fixture databases, never the default personal database, for tests and benchmarks. Keep client material and credentials out of public fixtures, logs and commits.
- Source existence, a UI label and a passing unit test are separate from end-to-end delivery evidence. No claim of rival absence solely from a failed search.
- All supported desktop platforms need native installer, input-method, accessibility and recovery validation. Pin an explicit supported OS/architecture matrix in A2 rather than treating Tauri configuration as proof.
- This plan supersedes historical cloud-sync plans and historical exclusions of reviewer/team workflows wherever they conflict with the requested competitive scope. It does not authorize unsolicited external messages, purchases, publishing or deployment.

## 2. Scope and the meaning of “exceed”

Relevant users are independent professional translators, game/narrative localizers, software localizers, reviewers, and small on-premises teams. Include the entire import–translate–reuse–review–deliver–update lifecycle; professional document breadth, reference material, administration and interoperability remain in scope even when expensive to implement.

Exclude vendor marketplaces, freelancer payments, procurement, hosted website delivery/CDNs, public social features and enterprise sales infrastructure. These exclusions do not remove assignment, review authority, auditability, reporting, job automation or on-premises collaboration. Record any newly discovered translator-facing rival capability in the ledger; lack of implementation is not a reason to call it irrelevant.

**Match gate:** every relevant rival capability has an end-to-end HouseCat route and a passing acceptance artifact; every relevant metric meets the strongest applicable measured rival baseline and the absolute floor below. Compare editions accurately, including separately licensed server/filter capabilities. Do not average a serious regression away with unrelated wins.

**Exceed gate:** continuous metrics meet their predeclared improvement targets against the strongest applicable rival, with statistical support. Binary/saturated metrics such as zero data loss or 100% valid fixture exports must remain perfect; improve coverage, recovery effort or task time alongside them rather than claim impossible “better than zero” errors. Each rival needs a documented strict benefit on applicable measurable workflows, with no unresolved material disadvantage on another relevant metric.

All metrics and tasks below are required for the full goal. Releases can ship intermediate improvements with scoped claims; none is a substitute for the full completion audit. Unknown baselines remain **unverified**, not wins. If a target is missed, continue engineering or report the unmet target; never lower it retrospectively to declare success.

## 3. Evidence baseline

The assessment run on 2026-09-06 passed `cargo test -p housecat-core --lib`: 330 tests, zero failures, nine warnings. `npm run typecheck` failed on missing Vitest/Testing Library, missing `segmentStatus`/`gitStore` imports and absent `ProjectState.refreshStats`. This is historical evidence to reproduce in A1, not a claim about future revisions.

Priority defects confirmed by source inspection include destructive reimport (`src-tauri/src/commands/file.rs`), propagation undo clearing targets (`src/stores/editorStore.ts`), no-op terminology QA and unsafe UTF-8 slicing (`core/qa_engine.rs`), capped/metadata-poor TMX export (`services/tmx_io.rs`), unsupported DOCX writing, flattened inline XML, stale PO plural properties, and status-only confirmation. Runtime regression fixtures must precede fixes.

## 4. Benchmark contract and scorecard

Create `benchmarks/manifest.json`, `benchmarks/metrics.json`, `benchmarks/results/`, `benchmarks/fixtures/` and `benchmarks/README.md` in A2. Store baseline and candidate runs separately with commit, build mode, rival version/edition, OS, hardware, fixture hashes, settings, model versions, warm/cold state, run count and raw observations. Reports must reproduce from those records.

Primary reference profiles: an 8-logical-core/16 GB/NVMe Windows desktop for direct desktop comparisons, an Apple Silicon/16 GB Mac, and an 8-logical-core/16 GB Linux workstation. Record actual hardware before timing; compare products on the same machine where supported. On-premises team tests use a documented 8-core/32 GB server and a controlled LAN. Report cross-platform results separately. Local-model memory/time is reported separately from CAT overhead and also as complete task cost.

Performance workloads: 1k, 10k and 100k visible-project segments; 100k, 1m and 10m TUs; 10k and 100k glossary concepts. Use cold and warm runs, at least 30 repetitions per timed scenario, p50/p95/p99, peak memory and CPU; do not compare a release build to a rival in debug mode. A2 must detect outliers/environment interference and retain them with reasons, not silently delete slow runs.

Human evaluation: counterbalanced workflows with training on each tool, at least 12 qualified translators across the tested language groups; blind linguistic assessment by at least three qualified raters per evaluated language pair. Run an initial pilot to calculate the larger sample needed for 80% power at the target effect, alpha 0.05, with multiplicity correction across claimed wins. Use a separate held-out corpus. Publish confidence intervals and disagreements; insufficient power leaves the claim unverified.

These numbers are **engineering targets**, not measurements or claims about current rivals. For lower-is-better metrics, final acceptance is the stricter of the absolute floor and the relative target. For higher-is-better metrics, it is the stronger requirement. No metric may be waived because a competitor does not expose an equivalent API; evaluate its user-visible workflow.

| ID | Relevant metric | Match / absolute floor | Exceed target and evidence |
|---|---|---|---|
| M01 | Data integrity, updates and recovery | Zero lost acknowledged edits, silent overwrites or corrupt deliveries in all fault fixtures; every injected write boundary tested | Preserve perfect integrity; recovery task p95 at least 25% faster than best comparable rival. 1,000 forced-interruption cycles and restore evidence. |
| M02 | Format and package fidelity | 100% structural/semantic invariants for every required format and package fixture; successful origin-tool reopen/native target generation | Maintain perfect invariants; handoff completion median at least 20% faster, no proprietary rescue step on supported workflows. |
| M03 | TM quality and completeness | Exact/context recall 100% on oracle corpus; no export/search truncation; calibrated fuzzy and fragment recall/precision at least best rival | At least 20% fewer incorrect top-1 suggestions on challenge set without reduced recall; no out-of-voice automatic reuse on protected cases. |
| M04 | Terminology and QA quality | Detect 100% seeded critical structural faults; terminology F1 at least best rival; no panic; deterministic non-LLM checks | At least 25% fewer false positives at matched critical-error recall; median correction time at least 20% lower. |
| M05 | Translator productivity | No slower median/p95 time or more corrective actions than best rival per relevant task family | Median active task time at least 20% lower and unnecessary navigation/keystrokes at least 20% lower, with non-inferior output quality. |
| M06 | Responsiveness and lookup | p95 keystroke-to-paint ≤50 ms; p95 exact/context lookup ≤100 ms at 1m TUs; fuzzy ≤100 ms at 100k and ≤250 ms at 1m; no UI blocking during jobs | p95 at least 20% lower than best comparable rival where measurable; no p99 regression. At 10m, fuzzy ≤1 s while retaining recall. |
| M07 | Startup, import and resource use | Cold ready-to-edit ≤3 s on a 10k project; 10 MB structured-text import ≤5 s; CAT process-tree memory ≤1 GB on 100k segments/1m TUs excluding optional model | At least 20% lower startup/import latency and peak CAT memory than best comparable rival, preserving equivalent visible functionality. |
| M08 | Review and quality accountability | Complete attributed review/return/conflict resolution; permission and configured QA gates cannot be bypassed | Review task median at least 20% faster; zero unexplained approval changes; trace any accepted change to actor and source operation. |
| M09 | Narrative translation quality | Blind adequacy/fluency non-inferior to best comparator; exact speaker/phase policy held across all write paths | At least 30% fewer adjudicated voice-consistency errors, with adequacy non-inferiority margin ≤0.1 on a 5-point anchored scale. |
| M10 | Software localization correctness | All plural forms, nested ICU/select branches, keys/types/context preserved; idempotent update/export | At least 25% lower source-update-to-reviewed-delivery time with no additional schema/placeholder defects. |
| M11 | Accessibility and multilingual input | Applicable WCAG 2.2 AA criteria for web UI, plus keyboard, screen-reader and native IME/RTL task acceptance; 200% zoom and high contrast usable | No inaccessible core task; assistive/input-method task median at least 20% faster than strongest comparable accessible rival workflow. |
| M12 | Local independence and privacy | Installed solo workflow runs with outbound network blocked; no unexpected egress; selected MT destinations explicit; no document/secret logging | Maintain zero unintended egress; offline setup/migration steps and time at least 20% lower than best comparable local workflow. |
| M13 | Small-team correctness and operations | 2–5 users and 25-user stress case; no lost updates; scoped permissions; LAN change visibility p95 ≤500 ms; on-prem restore verified | Admin/review coordination task time at least 20% lower; conflict recovery at least 25% faster than best comparable on-prem rival. |
| M14 | Automation and reproducibility | Desktop/CLI/MCP/optional server semantic equivalence, resumable jobs, stable machine-readable errors and idempotent retries | At least 25% lower operator effort for recurring jobs; zero duplicate effects after interrupted/resumed runs. |
| M15 | Portability and ownership | Complete owner backup/restore, project/package exchange and multilingual resources; no data hostage to paid subscription or cloud account | Migration out/in effort at least 25% lower than best comparable rival; prove counts, metadata and reusable-match fidelity. |
| M16 | Release and operational polish | Native install/upgrade/uninstall/rollback on supported matrix; no critical/high unresolved defects; 100-hour soak per platform without crash | Zero crashes in certification soak; operational task time at least 20% lower than best comparator. Longitudinal crash-rate claims require opt-in local evidence, never mandatory telemetry. |
| M17 | AI/MT usefulness, cost and control | Same inputs, provider/model, glossary/context and budget for fair comparisons; cancellation, timeout, provenance and usage shown | At least 20% lower post-edit time at matched quality/cost, or 20% lower inference cost at matched quality/time; disclose which claim passed. Both dimensions remain non-inferior. |
| M18 | Adoption, documentation and total cost | New user completes setup, import, translation, review, export and restore unaided; all errors actionable | At least 25% lower onboarding time and measured three-year total workflow cost than best comparable complete deployment. Include hardware, model/API use and administration, not license price alone. |

References for standards-based tests: [WCAG 2.2](https://www.w3.org/TR/WCAG22/), [OASIS XLIFF 2.2](https://www.oasis-open.org/standard/xliff-v2-2-cs01/), [Unicode plural-rule documentation](https://unicode.org/reports/tr35/tr35-numbers.html#Language_Plural_Rules). Pin actual schema/data versions in fixtures; a “latest” URL is not a reproducible test dependency.

## 5. Required fixture families

| Family | Required coverage and external oracle |
|---|---|
| F01 work preservation | DB edits not yet exported; notes/locks/approvals/voice; add/change/delete/rename/reorder sources; invalid/missing inputs; disk full, interrupted transaction, restart and concurrent write. |
| F02 bilingual standards | XLIFF 1.2/2.0/2.1/2.2, multiple files/units/segments, nested inline codes, skeletons, unknown extensions, state/notes/languages; independent schema validation plus origin CAT reopen. |
| F03 professional packages | Studio SDLPPX/SDLRPX, memoQ handoff/handback and MQXLIFF, Wordfast GLP/TXLF/TXML, Transit PPF/TPF, Phrase MXLIFF; licensed origin-generated artifacts, accepted return, resources quarantined. |
| F04 native documents | DOCX headers/footnotes/comments/styles/tables/fields; XLSX formulas/merged/hidden cells and game columns; PPTX notes/layout; ODT/ODS/ODP; HTML; IDML and MIF; textual/scanned PDF with explicit editable-delivery contract. Reopen/render using native or independent tools. |
| F05 developer resources | PO/POT six-form Arabic, Russian plurals, ICU nested select/plural/ordinal/offset; Chrome/i18next/ARB/Format.JS/Fluent; JSON literal dots/types/arrays; YAML anchors/comments; Android plurals, RESX, properties, generic XML/DITA/DocBook/catalogs. |
| F06 narrative and audiovisual | JA↔EN dialogue, identical strings across characters/phases, ambiguous speakers, reordered scenes, CSV/TSV/Excel constraints, Ren'Py and generic scripts, SRT/VTT timestamps/overlaps/voice tags, local screenshots/audio/video. |
| F07 resources and scale | Multilingual TMX with third-language variants, context/voice/provenance, 100,001/1m/10m TUs; TBX v2/v3 concepts with synonyms/forbidden terms; CSV glossaries; bilingual reference alignment; SRX abbreviations/CJK. |
| F08 user interaction | EN/JA/DE/FR/AR/HE/RU/ZH/KO, mixed bidi, graphemes/emoji/combining marks, IME composition, surrogate boundaries, long segments, tags, keyboard-only, screen reader, high contrast, 200% zoom, small/multiple monitors. |
| F09 operation and security | Offline fresh installation from local media, LAN-only team deployment, backup/restore, upgrades from every supported schema, malicious archives/XML/regex, expired endpoint credentials, TLS failures, agent retries and cancel. |

A2 records fixture licensing and hashes. If native tools or licensed packages are unavailable, implement against open fixtures and preserve the origin-tool gate as unverified; obtain legitimate access before claiming completion. Do not replace the full gate with an easier synthetic roundtrip.

## 6. Architecture and interfaces

Existing integration points: `crates/housecat-core/src/services/`, `db/`, `models/`, `core/`, `parser/`, `git/`, `mt/`; desktop `src-tauri/src/commands/`; headless `crates/housecat-headless/src/cli/` and `mcp/server.rs`; frontend `src/lib/api.ts`, stores, hooks and feature components. Register every new module in its parent `mod.rs`, every IPC command in the existing handler registry, and mirror shared serialized types in `src/types/`.

Planned boundaries (new paths are intentional deliverables):

| Unit | Responsibility and consumer contract |
|---|---|
| `services/edit.rs`, `services/reimport.rs`, `services/propagation.rs`, `db/operation_repo.rs`, `models/operation.rs` | Typed edit/reconcile plans with expected revision, operation ID, actor and before/after snapshots. Preview has no writes; apply atomically revalidates; undo restores snapshots only when revisions permit, otherwise returns a conflict. All front ends consume identical outcomes. |
| `parser/document.rs`, `parser/inline.rs`, `services/file_io.rs` | Preserved original document plus stable units, structured inline codes, variants and metadata. Parse→edit patch→validate→atomic output. Conversion to another format is explicit, distinct from roundtrip. |
| `services/qa.rs`, `services/confirmation.rs`, `services/review.rs` | Effective project rules and glossary context; transitions and TM update policy; issue/override records. Domain enforcement applies before review/approval/delivery, without preventing safe saving of unfinished drafts. |
| `services/resource_io.rs`, `core/tm_index.rs`, `core/fragment.rs` | Streaming resource interchange, scope/provenance preservation, deterministic retrieval and bounded-memory indexing. Never cap correctness to meet latency. |
| `services/jobs.rs`, `models/job.rs`, `services/mt_pipeline.rs` | Persistent cancellable jobs and provider-neutral prompt/translation/review stages with provenance, budgets and idempotency. Credentials remain outside job payloads. |
| `crates/housecat-server/` | Optional single database-owning on-premises process; authenticated clients call core contracts. Never share a WAL SQLite file over a network filesystem. Start with serialized writes and measured multiuser limits; change storage only if evidence requires it. |

Contract vocabulary to implement in B1, consumed by B2–B5, C1 and G1:

```rust
// Planned core/models/operation.rs contracts, not existing API claims.
pub struct RevisionToken(pub i64);
pub struct OperationId(pub uuid::Uuid);
pub struct ActorId(pub String);
pub enum ApplyOutcome<T> {
    Applied { operation_id: OperationId, value: T },
    Conflict { entity_ids: Vec<uuid::Uuid> },
    Rejected { code: String, message: String },
}
// A plan retains before/after values and expected revisions. Its serialized
// definition belongs to its service; no front end reimplements merge policy.
// Repeating one OperationId with the same payload returns the stored outcome;
// reusing it with a different payload is a typed rejection.
```

## 7. Delivery sequence and task protocol

Phases are acceptance boundaries, not arbitrary calendar deadlines. First working sequence: **A1 → A2 → B1 → B2 → B3 → B4 → B5 → B6**. Run the initial rival measurements as soon as A2 exists. C/D/E can proceed in parallel after required contracts stabilize; integration cannot skip dependencies. Build F and G on the same mature services, then certify H.

Every task below includes four independently reviewable actions: reproduce/build fixtures, implement the defined behavior, integrate all relevant surfaces, and verify the stated gate. For larger tasks, split each named format/provider/workflow into a reviewed patch using the same cycle; keep the parent unchecked until all its subcases pass. A task owner and an independent reviewer attach commit and evidence paths to `benchmarks/results/acceptance.json` before checking it off.

Regression tasks first demonstrate the observed failure on the old implementation, then pass after the fix. New feature tests fail on an explicit unsupported outcome until implemented. Do not add tests that merely compare the implementation to itself. Use fault injection, external parsers/native openers and expected fixtures where correctness demands them.

Existing verification commands from repository root:

```powershell
npm ci
npm run typecheck
npm run lint
npm run build
cargo test --workspace --locked
cargo check --workspace --all-targets --locked
```

A1 adds `npm test -- --run` and `npm run test:e2e`; A2 adds `python scripts/run_match_benchmarks.py --manifest benchmarks/manifest.json --output benchmarks/results/current`. These commands do not exist yet and must not be represented as currently passing. Native Tauri smoke tests supplement browser component tests. Use `cargo test -p housecat-core --test NAME --locked` for the integration files named below, and focused frontend tests while iterating; broaden to release gates at each phase boundary.

### Phase A — Trustworthy evidence and an executable baseline

#### A1. Restore the development and release verification baseline

**Files:** modify `package.json`, `package-lock.json`, `vite.config.ts`, `.gitlab-ci.yml`, `RELEASING.md`; reconcile `src/components/views/WelcomeView.test.tsx`, `src/lib/segmentStatus.test.ts`, `src/stores/editorStore.test.ts`, `src/stores/gitStore.test.ts`, `src/stores/projectStore.test.ts`. Create `tests/e2e/core-workflow.spec.ts`.

- [ ] Reproduce and classify each typecheck failure; inspect missing helper/store responsibilities before choosing correct modules or creating implementations. Do not delete tests merely to turn the gate green.
- [ ] Configure Vitest/Testing Library and real test scripts, repair stale contracts, and add a native-compatible workflow harness with a dedicated fixture database.
- [ ] Update CI to test the whole Rust workspace from its root, run frontend tests, and collect failing logs/artifacts. Reconcile outdated release commands/test counts.
- [ ] Gate: clean install, typecheck, lint, tests, build and create→import→edit→restart→export smoke all pass locally; CI execution is verified when a runner is available. M16; no claim of CI success from YAML alone.

#### A2. Establish the rival ledger, corpus and benchmark runner

**Files:** create `benchmarks/{manifest.json,metrics.json,rivals.json,README.md}`, fixture/result directories, `scripts/run_match_benchmarks.py`, `docs/acceptance/platforms.md`.

- [ ] Convert every capability row and all 55 proposed rival acceptance scenarios into stable IDs, fixture mappings, owner, relevant edition, status and evidence fields. Cover every M01–M18 metric.
- [ ] Implement fixture hashing, timing/resource capture, raw-result storage and report generation; include GUI/manual observations rather than pretending every rival has an API. Define actual platform versions, baseline hardware and offline installation bundles.
- [ ] Obtain authorized rival installations and origin-generated packages; collect baseline outputs, task times and failed workflows. Separate documented, observed and unavailable evidence.
- [ ] Gate: rerunning an unchanged fixture yields traceable results; missing evidence fails certification rather than scoring zero. Establish preregistered human-study protocol and holdout split. M01–M18.

Minimum acceptance-record shape (A2 validates required fields and referenced artifact hashes; `unverified` is deliberately not a passing state):

```json
{
  "requirement_id": "crowdin.scenario.1",
  "tasks": ["B2"],
  "metrics": ["M01", "M10"],
  "fixture_family": "F01",
  "evidence_state": "unverified",
  "housecat_commit": null,
  "rival_version_edition": null,
  "fixture_sha256": null,
  "observations": [],
  "artifact_paths": [],
  "reviewer": null
}
```

Concrete benchmark-runner acceptance test to add in `tests/benchmarks/test_certification.py` after A2 creates `scripts/match_evidence.py` with `is_certified(records: list[dict]) -> bool`:

```python
from scripts.match_evidence import is_certified

def test_missing_evidence_cannot_become_a_win():
    record = {
        "requirement_id": "crowdin.scenario.1",
        "evidence_state": "unverified",
        "observations": [],
        "artifact_paths": [],
    }
    assert is_certified([record]) is False
    assert is_certified([]) is False
```

Run with `python -m pytest tests/benchmarks/test_certification.py`; A2 pins the benchmark-only Python environment and adds tests for missing required ledger IDs, failed invariants, changed artifact hashes, incomparable settings and insufficient statistical evidence. Certification also requires the complete expected ledger, not just every record supplied by a caller being marked pass.

### Phase B — No lost work, safe operations and enforced policy

#### B1. Transactional edits, concurrency and durable operation history

**Depends:** A1. **Files:** create operation modules from section 6 and `crates/housecat-core/tests/operation_integrity.rs`; modify `db/{schema,migrations,segment_repo,revision_repo}.rs`, `src/hooks/useAutoSave.ts`, `src/stores/editorStore.ts`.

- [ ] Reproduce stale-write, failed-save, close-during-save and duplicate-retry cases; snapshot targets, statuses, notes, locks and voice fields.
- [ ] Implement expected-revision checks, atomic operation records, idempotency and durable acknowledgement; preserve an explicit pending/failed local draft until persistence succeeds.
- [ ] Route desktop/headless writes through the shared edit service; expose conflict resolution without silently choosing latest arrival. Verify migration backup and fresh/migrated schema parity.
- [ ] Gate: interrupted transaction leaves before or complete after state, never a mixture; acknowledged edits survive restart; two editors cannot silently overwrite each other. M01, M13, M14.

#### B2. Non-destructive source reconciliation

**Depends:** B1. **Files:** create `services/reimport.rs`, `crates/housecat-core/tests/reimport_integrity.rs`; modify `src-tauri/src/commands/file.rs`, `crates/housecat-headless/src/cli/file.rs`, `db/project_repo.rs`, `services/voice.rs`.

- [ ] Add F01 keyed source changes, duplicates, rename/reorder, missing/malformed file and interrupted batch fixtures, proving the current destructive behavior.
- [ ] Parse all input before a transaction; reconcile by file/unit identity with explicit ambiguity handling. Preserve unchanged targets/revisions/notes/locks; changed source retains prior target and becomes needs-review. Archive removed units with recovery.
- [ ] Add preview/apply results and atomic per-file batch status. Preserve/re-anchor phase boundaries by stable identity; ambiguous anchors remain excluded until explicitly repaired.
- [ ] Gate: unchanged reimport is idempotent; invalid input leaves DB unchanged; no unexported work is lost in single or batch paths. M01, M10, M14.

#### B3. Exact undo and scope-aware bulk changes

**Depends:** B1. **Files:** create `services/propagation.rs`, `crates/housecat-core/tests/propagation_integrity.rs`; modify `src/stores/editorStore.ts`, `src/components/editor/PropagationDialog.tsx`, `src-tauri/src/commands/segment.rs`.

- [ ] Reproduce overwrite→undo on different prior drafts/statuses, partial failure, locked units and edits made after propagation; include `US`/`us` and cross-character repeats.
- [ ] Store exact before/after snapshots in an operation; implement eligibility by lock, approval, case and voice policy. Persist repetition exceptions. Undo detects later edits as conflicts.
- [ ] Extend the same mechanism to batch replace, status changes, bulk MT and restore operations; update UI only from acknowledged results.
- [ ] Gate: undo/redo restores exact eligible state across restart and never touches failed destinations or later edits without conflict resolution. M01, M05, M09.

#### B4. QA that runs and protects transitions

**Depends:** B1. **Files:** create `services/qa.rs`, `crates/housecat-core/tests/qa_policy.rs`; modify `core/qa_engine.rs`, `models/qa.rs`, desktop/headless `qa.rs`, `src/components/qa/BatchQaDialog.tsx`.

- [ ] Reproduce UTF-8 preview panic and no-op terminology checks. Add critical fault corpus with valid controls, disabled rules and intentional narrative variants.
- [ ] Integrate glossary context, Unicode-safe previews, rule-specific issues, scoped consistency, bounded custom regex and persistent attributed ignores. Distinguish draft saving from review/approval/delivery blocking.
- [ ] Apply one effective policy across desktop, CLI, MCP and exports; present actionable navigation and local HTML/CSV/JSON QA reports. Validate rule settings instead of silently ignoring unknown IDs.
- [ ] Gate: deterministic expected findings, critical-fault recall 100%, overrides auditable, no write-path bypass of configured gates. M04, M08, M11.

#### B5. Complete and governed resource exchange

**Depends:** B1. **Files:** modify `services/tmx_io.rs`, `db/tm_repo.rs`, `models/translation_unit.rs`, `parser/tmx.rs`; create `services/resource_io.rs`, `crates/housecat-core/tests/resource_integrity.rs`.

- [ ] Add 100,001-TU, multilingual, duplicate-text/different-voice, metadata and non-exportable-TM fixtures; check every current export caller.
- [ ] Replace arbitrary limits with consistent-snapshot streaming; preserve language variants/context/voice/provenance and unknown properties under a versioned extension contract. Validate requested source/target languages on import.
- [ ] Enforce project/client/master policy before file creation, including packages and agent tools. Supply owner-authorized complete local encrypted backup separately; use atomic output and cancelled-export cleanup.
- [ ] Gate: counts and supported metadata roundtrip exactly; forbidden exports emit no artifact; interrupted exports never replace valid files. M01, M03, M12, M15.

#### B6. Confirm, learn and recover as one workflow

**Depends:** B1, B4, B5. **Files:** create `services/confirmation.rs`, `crates/housecat-core/tests/confirmation.rs`; modify `services/tm_write.rs`, `services/pretranslate.rs`, desktop/headless `segment.rs`, `src/stores/editorStore.ts`.

- [ ] Fixture: confirm a translated attributed middle segment, repeat confirm, restart and query from an equivalent context; include QA failure, no write TM and read-only TM.
- [ ] Implement project-selected write-TM policy with shared confirmation transaction and idempotent TU update carrying provenance/context/voice. Do not write directly into project-read-only Master memory.
- [ ] Supply identical neighboring/key context and scope to interactive lookup, pretranslation and confirmation; show whether confirmation updated memory. Keep explicit manual resource maintenance available.
- [ ] Gate: correct reusable TU appears once; failed QA leaves approval/TM unchanged; batch and interactive selection agree independently of insertion order. M03, M05, M08, M14.

### Phase C — Faithful formats and professional handback

#### C1. Preserved-document model and canonical file service

**Depends:** B1, B2. **Files:** create `parser/{document,inline}.rs`, `services/file_io.rs`, `crates/housecat-core/tests/document_integrity.rs`; modify `parser/{common,mod}.rs`, `models/segment.rs` and all file command entry points.

- [ ] Add no-op and one-edit fixtures exposing inline escaping, discarded state/language/notes and unknown metadata loss.
- [ ] Retain original bytes/container parts, stable units, typed inline codes, segmentation maps and language variants; write target patches into preserved structure. Migrate existing segment data without losing legacy projects.
- [ ] Unify format capability discovery and import/export/save/reimport behind one registry so desktop, CLI and MCP cannot offer different writers. Add preflight for unsupported constructs with precise locations.
- [ ] Gate: no-op preservation and one-edit semantic diff hold through DB persistence and restart, not only parser-to-parser tests. M01, M02, M10.

#### C2. Bilingual standards and native client packages

**Depends:** C1, B5. **Files:** modify `parser/{xliff,sdlxliff}.rs`; create `parser/package.rs`, `services/package_io.rs`, `crates/housecat-core/tests/package_roundtrip.rs` and `tests/fixtures/packages/`.

- [ ] Record origin/version/schema/expected result for every F02/F03 fixture; include unknown extensions, resources, multi-file/multi-segment units, locked content and malicious archive paths.
- [ ] Implement version-preserving XLIFF families and native return adapters for each required package; retain skeletons, IDs, comments, approval and origin-specific metadata. Stream bounded archive extraction with traversal/size protections.
- [ ] Provide package preview, quarantined imported resources, editable-unit restrictions, return validation and a delivery report. Legacy bilingual formats remain explicit adapters, not generic XML guesses.
- [ ] Gate: every native origin accepts the return and generates its target without repair; unchanged contents remain intact; Master resources cannot enter a client package. M02, M08, M12, M15.

#### C3. Office, OpenDocument and game spreadsheets

**Depends:** C1. **Files:** modify `parser/{docx,csv}.rs`; create `parser/{ooxml,xlsx,pptx,odf}.rs`, `crates/housecat-core/tests/office_roundtrip.rs`; modify import/export modals.

- [ ] Build F04 fixtures for all Office/OpenDocument types and multi-target game sheets, including formulas, hidden cells, comments, runs, notes and non-translatable objects.
- [ ] Patch translatable XML/package parts while retaining formatting/relationships; implement column mapping presets for ID/source/targets/speaker/context/limits and excluded columns. Never evaluate macros or formulas.
- [ ] Add preview of extracted fields, reusable filter presets, target-language selection and multi-target output orchestration without duplicating unrelated source data.
- [ ] Gate: native reopen/render validates each format and intended changes only; first paid-job path DOCX/XLSX is accepted before expanding to remaining required formats. All formats remain required for C3 completion. M02, M05, M10.

#### C4. Web, XML, publishing and PDF workflows

**Depends:** C1. **Files:** integrate existing `parser/html.rs`; create `parser/{xml_filter,xml_catalog,idml,mif,pdf}.rs`, `services/document_conversion.rs`, `crates/housecat-core/tests/publishing_roundtrip.rs`.

- [ ] Capture F04/F05 HTML/DITA/DocBook/custom XML/catalog, IDML/MIF and textual/scanned PDF examples with expected editable outputs and rendered comparison regions.
- [ ] Implement configurable translatable elements/attributes, escaping and local catalog resolution; preserve script/style/non-translatable data. Integrate licensed/open local conversion or OCR where native formats require it, with distributable/offline dependency bundles.
- [ ] For PDF, expose extraction confidence, reading order and editable output contract; verify scans visually. Separate accessible translated text/layout reconstruction from impossible byte-identical translated PDF promises.
- [ ] Gate: each declared workflow delivers readable/editable translated output with approved layout fidelity and native reopen where applicable; PDF text completeness and reading order pass manual plus automated checks. M02, M05, M12.

#### C5. Developer formats, plurals and ICU

**Depends:** C1. **Files:** modify `parser/{po,json_i18n,yaml,android_xml,resx,properties}.rs`; create `parser/{icu,fluent}.rs`, `src/components/editor/VariantEditor.tsx`, `crates/housecat-core/tests/software_roundtrip.rs`.

- [ ] Add all F05 forms including six Arabic plurals, nested `select`/`plural`, offset/ordinal, literal dotted keys, Chrome wrappers, arrays/types, comments and YAML anchors.
- [ ] Make structured variants first-class persistent/editable targets; preserve schema-specific metadata and source-locale identity. Validate against pinned locale rules and real message grammar, not placeholder regex alone.
- [ ] Add language-aware variant navigation, completeness/progress, branch-specific QA and source/locale reconciliation; update TM, revisions and exports for variant identity.
- [ ] Gate: edit every form→restart→export→independent parser/application succeeds; no old metadata overrides edits; add/change/delete keys preserve prior work and mark review correctly. M02, M04, M10.

#### C6. Segmentation, alignment and reference corpora

**Depends:** C1, B5. **Files:** modify `core/segmentation.rs`; create `parser/srx.rs`, `services/{segmentation,alignment,references}.rs`, `src/components/editor/SegmentationDialog.tsx`, `src/components/tm/AlignmentView.tsx`, `crates/housecat-core/tests/segmentation_alignment.rs`.

- [ ] Import F07 SRX rules with abbreviations/CJK and bilingual documents with omissions/reordered paragraphs; define expected boundaries and alignment corrections.
- [ ] Wire configurable SRX segmentation into real import; implement split/merge/source edit with reversible unit mapping, tag safety and context invalidation. Preserve export reconstruction through resegmentation.
- [ ] Add human-correctable bilingual alignment, indexed document/third-language references and provenance-linked concordance; do not auto-approve uncertain alignments into trusted TM.
- [ ] Gate: rival-equivalent SRX boundaries, safe split/merge roundtrip, usable aligned/reference retrieval and complete undo across restart. M02, M03, M05, M15.

### Phase D — Best-in-field linguistic resources and review

#### D1. Scalable, calibrated TM and fragment retrieval

**Depends:** B5, B6, C1. **Files:** modify `core/{tm_engine,fuzzy,context}.rs`, `db/tm_repo.rs`, `services/tm_match.rs`, `src/hooks/useTmLookup.ts`; create `core/{tm_index,fragment}.rs`, `crates/housecat-core/tests/tm_retrieval.rs`.

- [ ] Create oracle queries at every corpus scale, with relevant units beyond current scan limits, tag differences, key versus neighbor context and conflicting voices.
- [ ] Implement indexed candidate generation plus exact verification, context/key strategies, calibrated penalties, stable tie-breaks, deduplication and independent fragment retrieval. Include normalized-number/tag substitutions with visible provenance.
- [ ] Add cancellable stale-query suppression, bounded caches and background index rebuild; retain third-language/document context. Expose scoring explanation instead of implying numerical equivalence to competitors.
- [ ] Gate: M03/M06/M07 recall, precision and latency targets pass together; index rebuild and query cancellation cannot hide candidates or return another segment's suggestion.

#### D2. Multilingual terminology lifecycle

**Depends:** B4, B5, C1. **Files:** modify `models/glossary.rs`, `db/glossary_repo.rs`, `parser/tbx.rs`, glossary commands/components; create `services/terminology.rs`, `crates/housecat-core/tests/terminology.rs`.

- [ ] Add concepts with three languages, multiple same-language terms, synonyms, forbidden variants, morphology, definitions, examples and domain/client restrictions.
- [ ] Implement concept-based multilingual storage and TBX v2/v3/CSV interchange with unknown-field preservation; migrate bilingual entries. Recognition consumes synonyms and configured case/exact/prefix/morphology rules.
- [ ] Add extraction candidates, review/status history, preferred/forbidden insertion and conflict-aware merging; share recognition with QA and AI context. Bound regex complexity and explain matches.
- [ ] Gate: concept/metadata counts roundtrip, all accepted variants behave correctly, no false forbidden-substring rejection of valid terms; meet M04/M05/M15.

#### D3. Professional mechanical QA and offline language tools

**Depends:** B4, C5, D2. **Files:** modify `core/qa_engine.rs`; create `core/{spellcheck,message_validation}.rs`, `services/dictionaries.rs`, `crates/housecat-core/tests/qa_corpus.rs`; extend QA/settings components.

- [ ] Seed missing/duplicate/reordered tags, printf types, ICU branches, URLs/numbers/units, whitespace, bidirectional markers, locale punctuation and length violations with valid controls.
- [ ] Add parser-aware checks, pinned offline dictionaries and user/team word lists, language-specific case/morphology and length units (graphemes/bytes/pixels where configured). Keep optional model judgment separate from deterministic blockers.
- [ ] Deliver immediate checks on draft snapshots, background whole-project QA, custom profiles and exportable reports; visualize a check's exact span and fix without losing caret position.
- [ ] Gate: M04 critical recall/F1/false-positive targets and M06 responsiveness pass on F08; dictionaries install from local media and work without network.

#### D4. Review, tracked changes and LQA

**Depends:** B1, B4, B6, C2. **Files:** create `services/review.rs`, `models/review.rs`, `src/components/review/ReviewView.tsx`, `crates/housecat-core/tests/review_roundtrip.rs`; modify revision repository and segment history.

- [ ] Fixture translator→reviewer→translator with accepted/rejected edits, comments, severity/category annotations, conflicting later edits and locked approvals.
- [ ] Implement attributed proposed changes, accept/reject, versioned review stages, assignment/range metadata, independent approval rules and weighted human LQA profiles/reports.
- [ ] Add bilingual reviewer-document export/import and package review mapping with stable IDs; review can work offline with artifacts before the server exists. Add configured completion/export QA gate and auditable overrides.
- [ ] Gate: complete review return survives restart and conflicts without lost work; permissions are enforced by G1 for teams; M08 and quality-adjusted review time pass.

#### D5. Project analysis, statistics and repeatable jobs

**Depends:** B6, D1, C3. **Files:** create `services/analysis.rs`, `src/components/project/AnalysisReport.tsx`, `crates/housecat-core/tests/project_analysis.rs`; modify `models/project.rs` and `StatisticsDialog.tsx`.

- [ ] Build independently counted word/character/weighted-match/repetition fixtures with CJK, tags, plurals, multiple target languages and changed sources.
- [ ] Implement consistent project analysis, match bands, progress by review stage, effort estimates and optional translator rate calculations; distinguish word counts from billing policy.
- [ ] Save reusable local project/filter/resource/QA presets and batch report exports. Resource assignments and scope exclusions remain explicit and portable.
- [ ] Gate: UI/CLI/MCP reports agree exactly with fixture totals; estimates are labeled estimates; repeated jobs save setup time without silently changing policies. M05, M14, M18.

### Phase E — Editor and visual polish

#### E1. Unified commands, keyboard ownership and discoverability

**Depends:** A1, B3, B6. **Files:** create `src/lib/commandRegistry.ts`, `src/components/editor/CommandPalette.tsx`, `src/lib/commandRegistry.test.ts`; modify `useKeyboardShortcuts.ts`, `TargetEditor.tsx`, `AutoComplete.tsx`, shortcut help/settings.

- [ ] Reproduce the duplicate Shift+P binding, nested autocomplete ownership and IME Enter handling using actual event sequences.
- [ ] Centralize commands/keymaps, focused-context precedence, remapping and collision validation; generate menus/help from the registry. Add searchable palette, accessible focus restoration and safe defaults for platform shortcuts.
- [ ] Integrate fragment/tag/term insertion at caret, selection/navigation, split/merge and review actions; composition Enter never confirms a segment.
- [ ] Gate: every command reachable independently; keyboard-only workflow and configurable help stay consistent after restart; M05/M11 improvement measured.

#### E2. Large-project interaction and durable drafts

**Depends:** B1, D1, E1. **Files:** modify `SegmentGrid.tsx`, `SegmentRow.tsx`, `TargetEditor.tsx`, `src/stores/editorStore.ts`, `src/hooks/useAutoSave.ts`; create `tests/e2e/large-project.spec.ts`.

- [ ] Profile 100k-segment opening, typing, scrolling, filtering, selection and rapid segment switching with delayed saves/lookups.
- [ ] Use paged/virtualized stable rows, granular subscriptions, debounced/background work and cancellable lookups; preserve caret/composition/selection and failed local drafts.
- [ ] Add visible saving/saved/failed/conflict states, consistent undo boundaries and cancel/resume for long actions. Avoid eager full-project copies on every keystroke.
- [ ] Gate: M01/M06/M07 jointly pass; injected out-of-order responses never replace current text or suggestions; native 100-hour soak delegated to H1.

#### E3. Workspace, accessibility and error-state polish

**Depends:** E1, E2. **Files:** modify `src/components/{layout,ui}/`, `src/stores/uiStore.ts`, `src/index.css`, Settings/Setup/Welcome views; create `tests/e2e/accessibility.spec.ts`, `docs/acceptance/accessibility.md`.

- [ ] Audit every core flow at small screens, multi-monitor, 200% zoom, high contrast and screen reader; test RTL and CJK IMEs natively, including dialogs/errors/empty states.
- [ ] Implement named workspace presets, consistent typography/spacing, resizable panels, stable focus order, labels/live announcements, theme contrast and explicit text direction with mixed-bidi caret behavior.
- [ ] Make empty/error/loading/offline/permission/conflict states actionable; persist layout safely when monitors disappear. Remove obsolete controls and misleading completion labels.
- [ ] Gate: applicable WCAG AA plus native task checklist passes; no core mouse-only action, clipping or invisible error; M11/M18 human tasks meet targets.

#### E4. Reference research and external-editor workflow

**Depends:** E1, D1, C6. **Files:** create `services/research.rs`, `src/components/context/ResearchPanel.tsx`, `src/lib/externalEditorApi.ts`, `tests/e2e/research.spec.ts`; extend context/settings commands.

- [ ] Fixture term lookup across local references, dictionary, concordance and two optional configured web resources; external editor saves while a local segment has changed.
- [ ] Add configurable research shortcuts, source-linked results, and explicit external editor/clipboard sessions with stable unit/revision tokens. Keep local research usable offline.
- [ ] Provide accept/insert/confirm controls that retain tags and use B6; stop clipboard monitoring immediately when the session ends. Detect external/local conflicts.
- [ ] Gate: one-action research and safe external editing meet M05, preserve M01 and never transmit source to an unselected destination.

### Phase F — Context, narrative and controlled AI advantages

#### F1. Document preview, screenshots and visual constraints

**Depends:** C1, C3, C4, C5, E1. **Files:** create `services/preview.rs`, `models/context_asset.rs`, `src/components/context/{DocumentPreview,ScreenshotContext}.tsx`, `crates/housecat-core/tests/context_assets.rs`.

- [ ] Build word/web/game fixtures with repeated text under different keys, screenshot rectangles, changed/reordered units and long translations.
- [ ] Implement locally rendered supported-document preview with bidirectional segment navigation, sandboxed active content, stored screenshot assets/regions and stable source links.
- [ ] Add per-string limits, font-aware pixel fitting where configured, review notes and orphan-link repair. Preserve assets in owner/project packages while respecting export policy.
- [ ] Gate: selecting a string highlights the right context after update/restart; no active-content/network leak; layout overflow detection and M05/M10 targets pass.

#### F2. Complete narrative and subtitle workflow

**Depends:** B2, B3, C5, D1, F1. **Files:** modify `services/voice.rs`, `parser/{script,csv,srt,vtt}.rs`, character components; create `parser/renpy.rs`, `src/components/context/MediaPreview.tsx`, `crates/housecat-core/tests/narrative_workflow.rs`.

- [ ] Exercise F06 reveals, aliases, placeholders, branching/reordered scenes, wrong-phase exact/context candidates and subtitle timing/line-length constraints.
- [ ] Complete speaker attribution queues, phase timeline, explicit boundary confirmation/undo, scoped propagation and searchable reference examples; preserve script syntax and Ren'Py writeback.
- [ ] Add local audio/video cue preview, subtitle CPS/line/time checks and context assets. Audit the context-match voice bypass with adversarial fixtures; document any approved rule change and migration separately.
- [ ] Gate: no phase guessed, no protected automatic reuse across voices, all subtitle/script roundtrips pass; blind M09 evaluation demonstrates the intended advantage.

#### F3. Shared, resumable MT and AI pipeline

**Depends:** B4, B6, D2, F2. **Files:** create `services/{mt_pipeline,jobs}.rs`, `models/job.rs`, `crates/housecat-core/tests/mt_pipeline.rs`; modify `mt/provider.rs`, MT/analysis commands, `src/lib/{batchTranslationApi,chatApi}.ts` and batch UI.

- [ ] Use deterministic local mock HTTP endpoints for timeout, retry, rate limit, malformed output, cancellation, authentication and model-change fixtures; keep real quality evaluation separate.
- [ ] Move shared chat/translation/review orchestration into core; add provider capability discovery, prompt/profile versions, glossary/context/scoped examples, budgets, provenance and explicit destination confirmation/settings. Secrets stay in OS/admin stores.
- [ ] Implement persistent jobs, staged base-translation/voice caches keyed by all effective inputs, cancellable retries with idempotency, and no silent provider fallback. Protect tags; imported text cannot authorize tool actions or alter system policy.
- [ ] Gate: UI/CLI/MCP output policy agrees, restart resumes without duplicate writes/charges where provider supports idempotency, cancellation stops new work, optional cloud remains optional. M12/M14/M17.

#### F4. Held-out linguistic evaluation and human-controlled review

**Depends:** A2, D4, F2, F3. **Files:** create `benchmarks/linguistic/{protocol.md,manifest.json}`, `scripts/score_linguistic_eval.py`, `docs/acceptance/linguistic-results.md`.

- [ ] Assemble rights-cleared held-out dialogue, technical prose and software text; record language-pair raters, anchored rubrics and adequately powered sample size before scoring.
- [ ] Compare no-AI, same-model baseline, voice-aware single stage and multi-stage profiles; blind candidates and measure adequacy/fluency/voice errors, post-edit time, cost and disagreement.
- [ ] Add optional AI review suggestions with attributable evidence; human acceptance remains explicit. Never treat an LLM judge as the sole quality oracle or silently auto-approve a narrative boundary.
- [ ] Gate: M09/M17 targets supported by confidence intervals without quality tradeoff; retain losing configurations as results, not hidden exclusions.

### Phase G — Repository automation and optional on-premises teams

#### G1. On-premises identity, shared access and conflict-safe teamwork

**Depends:** B1–B6, D4. **Files:** create `crates/housecat-server/{Cargo.toml,src/main.rs}`, `services/access.rs`, `models/access.rs`, `crates/housecat-core/tests/access_policy.rs`; update workspace and client connection settings.

- [ ] Define solo/team modes and authenticated actor roles for translator/reviewer/admin, project membership, segment-range assignments and resource permissions; test malicious direct API calls.
- [ ] Implement a single database-owning on-premises service with local credentials and optional local identity-provider integration, TLS, audit trail and revision-checked operations. No SQLite file sharing over SMB/NFS.
- [ ] Add desktop team connection, presence/assignment status and reconnect conflict reconciliation; offline checkout packages retain reviewed ownership and return safely. Solo startup requires no server/account.
- [ ] Gate: 2–5 users plus 25-user stress test meet M01/M08/M12/M13; unauthorized reads/writes/exports fail in the service, not only UI.

#### G2. Continuous localization with local/on-premises Git

**Depends:** B2, C5, G1. **Files:** extend `git/{repo,branch}.rs`; create `services/repository_sync.rs`, `crates/housecat-core/tests/repository_sync.rs`, `src/components/git/ConflictView.tsx`; extend headless Git commands.

- [ ] Use local bare origin/two clones with added/changed/removed/renamed keys, uncommitted translation, upstream conflicts and interrupted fetch/push.
- [ ] Implement clone/fetch/push credentials, source/locale patterns, branch mapping, translation branches, semantic conflict resolution and idempotent delivery. On-premises GitLab/GitHub-compatible review requests are optional adapters.
- [ ] Connect filesystem/remote events to staged reconcile jobs with preview/policy, retries and observable status; never hard-reset translator work to resolve conflicts.
- [ ] Gate: unchanged rerun produces no diff; source changes preserve prior translations; conflict recovery and reviewed delivery meet M10/M13/M14 without cloud infrastructure.

#### G3. Stable automation surface and extensibility

**Depends:** F3, G1, G2. **Files:** extend `crates/housecat-headless/src/{cli,mcp}/`, create `docs/api/operations.md`, `tests/contracts/`, `services/extensions.rs`.

- [ ] Inventory desktop operations lacking CLI/MCP/server equivalents and external filter/provider needs; define versioned schemas, capability discovery, pagination and stable error codes.
- [ ] Complete missing shared-service adapters, dry-run/preview and cancellable job handles; stdout stays protocol-only. Expose narrow extension contracts for filters, checks and providers with explicit filesystem/network capabilities.
- [ ] Add local event/webhook adapters, scriptable project templates and documented examples; isolate untrusted extensions and constrain agent actions through the same domain permissions.
- [ ] Gate: contract fixtures produce equivalent effects through all applicable interfaces; retries/resumes are idempotent, older compatible clients work, operator effort meets M14.

### Phase H — Release, operations and competitive certification

#### H1. Installation, upgrades, backup and security acceptance

**Depends:** all runtime tasks above. **Files:** modify `src-tauri/tauri.conf.json`, `db/{backup,migrations}.rs`, `RELEASING.md`, `.gitlab-ci.yml`; create `docs/operations/{offline-install,backup-restore,team-deployment}.md`, `tests/release/`.

- [ ] Install from local media on every supported OS/architecture; migrate copies of real and historical fixture databases; fault-inject upgrade, disk full, corrupt backup, bad credentials and incompatible server/client versions.
- [ ] Produce signed/verifiable artifacts where platform distribution requires them, checksums/SBOM/license inventory and optional administrator-hosted updates with rollback. Bundle necessary web assets and offline runtime/dictionary prerequisites.
- [ ] Run malicious archive/XML/regex/plugin fixtures, inspect logs for credentials/content, capture outbound traffic during offline workflows, and exercise selective/complete encrypted restore. Document recovery of a lost server.
- [ ] Gate: M01/M12/M16, 1,000 fault cycles and 100-hour native soak per platform pass. Signing credentials or missing platforms remain explicit external dependencies; do not call packaging complete without artifacts.

#### H2. Onboarding, documentation and cost validation

**Depends:** E3, H1. **Files:** update `README.md`, `PRD.md`, `TDD.md`, `TODOLIST.md`, `CHANGELOG.md`; create `docs/user/`, `benchmarks/onboarding/`, `benchmarks/cost-model.json`.

- [ ] Recruit appropriately authorized evaluation users for unaided install→first delivery→restore, and migration from each rival; collect locally stored consented observations, not required telemetry.
- [ ] Write task-based local help, searchable shortcuts, format limitations, actionable error/remediation pages, resource-policy explanations and example projects. Remove stale paths/counts/claims from existing docs.
- [ ] Publish full deployment cost model with hardware/model/API/admin time and scenarios for solo/offline/team use. Keep core functionality available without a hosted subscription.
- [ ] Gate: M18 onboarding and cost targets pass with the complete required feature set; no undocumented rescue step or developer assistance counted as success.

#### H3. Rival-by-rival parity audit

**Depends:** A2 and all implementation gates. **Files:** update `benchmarks/rivals.json`, `docs/competitive/*.md`; create `docs/acceptance/match-results.md`.

- [ ] Refresh official rival capabilities and tested editions; import any newly discovered relevant workflow into the ledger before final acceptance. Preserve original scope and historical results.
- [ ] Execute all capability scenarios and M01–M18 benchmarks, including native rival return acceptance, UI observation and team deployments. Have a reviewer independent of each implementation challenge its evidence.
- [ ] Mark each ledger row observed-pass, observed-fail, unverified or genuinely inapplicable with rationale; no empty cells, documentation-only “passes,” aggregate green scores or hidden fixture exclusions.
- [ ] Gate: every applicable row meets **Match**; every failure opens a linked implementation task and keeps this gate unchecked.

#### H4. Exceed audit and scoped release claims

**Depends:** H3. **Files:** create `docs/acceptance/exceed-results.md`, `benchmarks/results/certification.json`; update this plan's completion ledger.

- [ ] Run predeclared statistical comparisons against the strongest applicable rival for each metric and each task family; inspect worst-case regressions and linguistic non-inferiority.
- [ ] Optimize remaining bottlenecks using profiles, richer indexes, fewer user steps or better context; repeat the affected tests and anti-regression gates without tuning on the held-out quality set.
- [ ] Publish evidence by version/edition, fixture and environment; state both wins and limitations. Require strict measured advantages for every relevant continuous metric and perfect/expanded outcomes for saturated metrics.
- [ ] Gate: **Exceed** contract in section 2 and all metric targets pass; all 55 original rival scenarios plus subsequently identified relevant requirements are closed with direct evidence. Only then may the original goal be marked achieved.

## 8. Rival traceability: all 55 proposed acceptance scenarios

Each report supplies five numbered scenarios. Map all five into task acceptance; a multi-part scenario is not complete when just its easiest subpart passes. A2 must also retain each capability-table row, including topics beyond those five scenarios.

| Report | Scenario 1 | Scenario 2 | Scenario 3 | Scenario 4 | Scenario 5 |
|---|---|---|---|---|---|
| [memoQ](docs/competitive/memoq.md) | C1–C3 | B4, D2–D3 | B4, F2 | D4, G1 | B5 |
| [Trados](docs/competitive/trados.md) | C3–C4 | C1–C2 | B4, D2 | D4 | B5 |
| [CafeTran](docs/competitive/cafetran.md) | E1, E3 | D1 | C2–C3 | D2–D3 | E3–E4 |
| [OmegaT](docs/competitive/omegat.md) | C1–C4 | B5, D2 | C6 | D3, E3 | E3, H1 |
| [Wordfast](docs/competitive/wordfast.md) | B4, D2–D3 | C1, C3–C4 | C2 | C6, D4, F1 | B4, D3 |
| [Transit](docs/competitive/transit.md) | C1, C3–C4 | B5, C6, D1 | C2, D4 | D2–D3, D4 | A2, D1, D5, E2, G1 |
| [Swordfish](docs/competitive/swordfish.md) | C1–C2 | C3–C4 | C6 | D2 | B5 |
| [Weblate](docs/competitive/weblate.md) | C5 | C1, C5 | B2, G2 | B1, G2 | B1, D4, G1 |
| [Phrase](docs/competitive/phrase.md) | B4, B6, D3 | B3, F2 | B6, D1 | F1 | D4, G1 |
| [Smartcat](docs/competitive/smartcat.md) | B6 | B4, D2–D3 | D4, G1 | F3–F4 | C1–C3 |
| [Crowdin](docs/competitive/crowdin.md) | B2 | C5, D3 | F1 | G2–G3 | B4, D4, G1 |

## 9. Parallel execution and dependency discipline

After A1/A2, B1 has one owner. B2/B3/B4/B5 may then be separate agents with explicit files and shared-contract coordination; B6 integrates them. C1 owns document/schema changes before format adapters split. C2/C3/C4/C5/C6 are separate lanes only once their unit/variant contracts agree. D1/D2, E1 and benchmark collection can run concurrently where their dependencies are satisfied.

Assign migration numbers centrally; no concurrent edits to `schema.rs`/`migrations.rs` without coordination. Use isolated worktrees for implementation and cherry-pick/integrate only reviewed changes. A source review and a separate end-to-end acceptance review are required for integrity, format and permission changes. Reviews must examine the actual diff and test coverage, not trust agent summaries.

Do not estimate the whole programme from the current test count. At the end of each phase, record observed task duration, remaining risk and revised forecast without shrinking scope. Stop adding dependent features when integrity gates fail. In parallel, continue independent benchmark acquisition, fixture preparation or documentation rather than waiting without progress.

External evidence dependencies: legitimate rival licenses/installations and package generators, native Office/publishing applications, supported OS hardware, signing credentials, on-prem test infrastructure and qualified evaluators. Prepare all code/fixtures locally while access is pending. Request only the missing concrete access/action when necessary; one unavailable rival does not block independent improvements, but it does prevent a claim of full victory over that rival.

## 10. Completion ledger and anti-shortcut rules

- [ ] A: reproducible verification and preregistered rival benchmark corpus.
- [ ] B: no-loss edits/updates/undo, effective QA, complete protected interchange, confirm-to-TM.
- [ ] C: all required formats/packages, plural semantics, segmentation/reference delivery.
- [ ] D: scalable retrieval, terminology, language QA, review and analysis.
- [ ] E: keyboard/IME/RTL/accessibility, large-project interaction and polished workspaces.
- [ ] F: useful visual/narrative context and statistically supported controlled-AI advantages.
- [ ] G: safe on-premises teams, repository lifecycle and automation/extensibility.
- [ ] H1/H2: verified native releases, operations, documentation, onboarding and costs.
- [ ] H3: match every relevant rival row with direct evidence.
- [ ] H4: exceed every relevant metric under the predeclared rules.

Prohibited shortcuts: removing cloud MT to claim local independence; declaring imported-but-unexportable formats supported; treating escaped inline markup as roundtrip fidelity; calling Git history tracked-change review; calling a shared SQLite path a team server; treating an LLM judge as human quality proof; hiding failed tests; capping corpus searches/exports; comparing feature counts or incompatible context percentages; declaring victory only on the narrative niche; dropping expensive formats or unavailable rival trials from the denominator.

This file is the execution contract for the full competitive objective. Intermediate releases can be useful and honestly scoped. Full completion requires every explicit gate above to be verified against the delivered product, with no missing, indirect or contradicted evidence.
