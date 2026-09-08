# Trados historical rival ledger proposal

L01-03 authoring from integration base `30bca26` in branch `attack/ledger-trados`. This proposal retains the frozen 2026-09-06 report and all **33 original Trados IDs** in the unchanged 424-row inventory. It uses the accepted CafeTran v2.1 column schemas and state-qualified prerequisites, with Trados-specific agency delivery, review, resource and deployment procedures. It does not certify product implementation, fixtures, native interoperability, comparative outcomes, edition completeness or dispatch.

The owned [ledger directory](../../../../tests/acceptance/competitive/rival-ledgers/trados) contains `gates.csv`, `cases.csv`, `applicability.csv`, `source-map.csv`, `source-lock.json`, the standard-library `validate.py` and reproducible `author_ledger.py`. The authoring script writes only this rival directory. Neither script launches a product or collects comparative results. All fixtures are **specified-not-materialized**, results **unassessed**, and dispatch **pending-L00-L15**. Artifact, tested-commit and reviewer cells are deliberately blank.

Source authority is [ATTACK_PLAN](../../../../ATTACK_PLAN.md), [MATCH_PLAN](../../../../MATCH_PLAN.md), the complete [Trados report](../../../competitive/trados.md), original inventory rows, [contract v2.1](../ledger-contract-v2.md) and its [independent acceptance](../../../acceptance/competitive/2026-09-08-cafetran-v21-acceptance.md). No fresh vendor facts were browsed. Historical source-inspected “implemented” labels are context, never present runtime evidence.

The ledger has 39 implementation gates, 17 metric gates and two unresolved scope obligations: 58 gates, 780 declared observation cohorts, sixteen applicability profiles, 113 source-map edges and 129 typed prerequisite edges. These counts describe a proposal. They do not measure completion, materialized fixtures, test executions, full edition coverage or product quality. A case can contain a sequential workflow and multiple mandatory predicates; eventual evidence must record every named predicate/trial, including clean negatives and zero-event expectations.

## Source-to-job reconciliation

| Original source | Retained jobs and accountable lanes |
| --- | --- |
| `trados-cap-1`; scenario 1 clauses 1–4 | D01 native DOCX import/translate/export/Word reopen with approved content/structure, L07 with L06/L11. Header, footnote, table, hyperlink, bold/italic and embedded non-translatable objects have literal fixture strings and independent byte/relationship checks. D02 retains the more-than-50-format and every-advertised-import/export obligations as unresolved L01 scope. No DOCX-only coverage claim. Clause 4 remains historical baseline context. |
| `trados-cap-2`; scenario 2 clauses 1–5 | P01 actual supported-Studio SDLPPX import, P02 direct SDLXLIFF handback, P03 SDLRPX creation and original-project reconciliation, L06. P04 native target generation after each return route is L07 with L06. No-op and single-edit are separately tracked; a/U1 has two distinct segment IDs. Skeletons, unknown SDL extensions, nested/standalone codes and untouched metadata remain mandatory. Clause 5 is prospective-evidence context. |
| `trados-cap-3`; scenario 2 clauses 1–3 | P01/P03 preserve package/file/resource identity; P05 checks imported reference-resource custody and permitted return contents, L06 with L04/L05. P06 is explicit native SDLTM ingestion/retrieval under L04, separately profiled from TMX. Missing native producer/dialect/entitlement cannot be replaced with generic XLIFF or TMX success. |
| `trados-cap-4`; scenario 2 clauses 1/3 | R01 retains translated/confirmed/approved/rejected state, locks, comments/attribution and regional source/target language metadata, L06 with L02/L10/L11. Locked A2 writes are attempted through desktop/CLI/MCP. T06 separately handles active confirmation/learning; nonempty target is not an exchange-state mapping. |
| `trados-cap-5` | T01 exact/context/fuzzy retrieval and T03 source/target concordance, L04. T02 is approved reference-document reuse with inserted/changed content, L09 with L04/L06. PerfectMatch's unknown entitlement/behavior remains visible in its own profile; HouseCat 101/102 cannot establish document-reuse equivalence. M-retrieval and M-latency provide distinct measured obligations. |
| `trados-cap-6`; scenario 5 clauses 1–4 | T04 exports/imports exactly N complete uniquely identified TUs, preserving context/voice-scoped duplicates and declared metadata, L04. The exact original **100,001** run is mandatory alongside other scales. T05 checks forbidden master/client and permitted project export through desktop/CLI/MCP/direct service, against absent and existing destinations. P05 separately closes package policy bypasses. Clause 4 remains baseline context. |
| `trados-cap-7`; scenario 3 clauses 1/2 | G01 concept maintenance with three languages, synonyms, preferred/admitted/forbidden forms, descriptive fields and cross-reference, G02 actual UI/headless TBX v2/v3 exchange, G03 live recognition including case-sensitive API/api, L05. MultiTerm native mapping/entitlement is unresolved and cannot be inferred from a TBX parser test. |
| `trados-cap-8`; scenario 3 clauses 1–5 | Q01 executes missing/forbidden terminology findings in segment/batch × desktop/CLI/MCP × four enabled/disabled rule configurations, L03 with L05/L11/L13. Q02 clickable segment navigation is L11. Q03 retains configurable nonterminology checks during/after translation, independent gold, Unicode controls and provisioned/offline dictionaries. Clause 5 is historical no-op-engine context, not removal. |
| `trados-cap-9` | E01 paired/standalone QuickPlace-equivalent placement, E02 rendered native preview/anchors, E03 real native Japanese IME/Unicode handling, E04 keyboard/assistive/contrast matrix, E05 large-file interaction, L11. T06 confirms/learns under selected write policy, L04. R05 preserves revision inspection/restoration under L02. Actual Studio keybindings and offline/hybrid preview availability must be acquired. |
| `trados-cap-10`; scenario 4 clauses 1–4 | R02 stable-ID bilingual external and inside-Studio reviewer artifacts with visible tracked target changes, R03 complete reviewer return with two target edits/rejection/comment while a different segment changes locally, R04 explicit overlap conflict/choice/replay, L10. R05 history remains available before/during/after/restart and supports conflict-safe restore, L02. Final approvals/comments/attribution must be exportable; history is not reviewer-visible tracked changes. |
| `trados-cap-11` | S01 centralized assets, S02 actual server authorization/conflicts/retries, S03 project visibility/assignment, L13; S04 on-prem online review, L10 with L13. These belong to **GroupShare**, not a standalone Studio seat. The superseding plan includes on-prem teams, so the historical conditional wording does not remove this scope. |
| `trados-report-deployment-1/2` | O01 local installation/offline workflow and O02 backup/upgrade, L14; O03 concurrent adapter writes, L02; A01/A02 local/selected-cloud MT, L12; S01–S04 on-prem counterparts. X01 separately retains Team, Accelerate, Enterprise and unknown hybrid preview/AI user jobs until an archived edition-specific inventory maps every job. |
| `trados-report-advantages-1/2/3` | A03 voice/phase-scoped suggestions and disabled/missing-scope controls, L12 with L04; A01 loopback/LAN inference and A02 optional selected cloud, L12; O02/O03/R05 auditable recovery paths. These are hypotheses to measure, not claims of rival absence or superiority. |
| `trados-report-limits-1/2` | Historical unexecuted parser/source evidence, missing native installations/edition audit, older training and hybrid caveats attach to real delivery/measurement jobs and X01. They do not reduce the denominator or supply a current observed pass. |

All original source wording is preserved verbatim and hashed on every inventory edge. Several edges intentionally share a complete excerpt, while `covered_clause` identifies a narrower exact substring where an independently observable conjunction is split. `coverage_note` names the specific job; one edge never asserts that the entire quoted parent is certified. Report-only paragraphs have contextual IDs and are independently checked against the whole frozen report. The report and complete inventory have immutable SHA256 anchors, and their base hashes are checked independently of the local lock's expected ID list.

## Actual observation matrices

The accepted schemas have no separate role/rule/dialect/scaling columns. Such dimensions are explicit JSON objects in `variation_setup`; existing dedicated columns carry OS, corpus size, adapter, cache, segment count, source observation, edit variation and measurement. The validator recomputes products from independent constants, including multiplicity, so replacing one cell with a duplicate fails.

| Job family | Required explicit observations |
| --- | --- |
| DOCX | No-op and complete approved translated output, with full native Word oracle. |
| SDLXLIFF and SDLRPX | No-op/single-edit for each; native target generation has two return routes × two edit variations, selecting its corresponding profile. |
| TMX | N = 1,000 / 100,000 / **100,001** / 1,000,000 / 10,000,000 × desktop/CLI/MCP. Every case binds `late_id=TRU(N-1)`, `last_id=TRU(N)`, and exact cardinality N. No substitute size closes the original source workload. |
| Native SDLTM and scoped retrieval | Every same N separately; A03 adds formal/early, casual/late, disabled and missing-scope observations for each N. Native format scope remains distinct from TMX. |
| Export permissions | Three resources × four routes × absent/existing-sentinel destination. Denied output must leave no new file/temp and preserve existing bytes. |
| Confirm policy | Writable project, no write TM, read-only TM and blocking-QA cases each retain explicit replay/restart. |
| TBX | v2/v3 × desktop/CLI/MCP; all languages, concept fields, roles and cross-reference remain mandatory. |
| Terminology QA | Segment/batch × desktop/CLI/MCP × both enabled/missing disabled/forbidden disabled/both disabled. Each contains all Q1–Q8 gold strings, including valid synonyms, irrelevant source and case controls. |
| Native input/accessibility | Japanese IME × Windows/macOS/Linux × popup open/closed, actual Enter commit. Accessibility explicitly crosses three OS × two displays × three scales × three themes including high contrast × keyboard/screen reader. Each names five concrete core tasks. These OS targets are HouseCat acceptance obligations; unknown Studio support is not fabricated. |
| Shared authority | Admin/translator/reviewer/nonmember × read/assigned-write/review-approve/resource-export × desktop/CLI/MCP/direct-service, with explicit allowed/denied result. This is proposed HouseCat policy to reconcile against acquired GroupShare semantics. |
| Review | External/inside-Studio artifact routes; full nonoverlap return; retain-local/accept-reviewer overlap choices. History's four observations form a required sequential lifecycle. |
| MT destinations | Loopback/LAN × success/timeout/503/cancel/late-human-edit; selected-cloud has the same five modes. No fallback to unselected provider. |
| Metrics | Inherited timing/fidelity cases retain the exact source case dimensions. Retrieval/latency each have all N × cold/warm; resources all N × 1k/10k/100k segments. Quality/correction observations, team 2/5/25-user schedules, OS/install paths, paired language/model strata and all seven cost deployments are explicit. |

Each acquisition must add immutable fixture hashes, producer/build/edition, native format and archive manifests, exact platform and contract versions. Unnamed format sets and unknown supported schema/producer inventories must expand before closure; the present enumerations never invent a complete catalog. Unsupported native metadata remains an unresolved preservation failure, not a successful lossy conversion.

## Measurement and typed prerequisites

The seventeen `TR-M-*` gates preregister all ATTACK_PLAN metric families with actual Trados user jobs. They also retain relevant stricter MATCH_PLAN workloads and targets: 10m TUs, 10k/100k concepts, 1k/10k/100k segments, 1,000 interruption cycles per fault/workflow, 2/5/25 users, 100-hour native soak, 20% task/latency targets, 25% recovery/false-positive targets, 30% voice-error target and 25% onboarding/three-year-cost target. These are proposed engineering thresholds, not facts about Trados or measured outcomes. Root/L15 must approve the protocol before comparative outputs are gathered.

Pairs use the same recorded release-mode hardware, OS, corpus, actual entitled product builds, models/prompts/context/destinations and operator preparation. The specified reference is Windows 11 24H2, Ryzen 7 7840U, 32 GiB RAM, NVMe and 1080p; it is not an acquired test machine. Native macOS/Linux pairs and the controlled 8-core/32-GiB LAN server are separate, unpooled and require actual applicability evidence. No different-model local/cloud comparison passes. Inventory/fixture acquisition is permitted before the evidence prerequisites become matched.

Human tasks use twelve qualified operators, equal thirty-minute preparation, counterbalanced product order and three reset repeats. Per-operator medians feed paired operator ratios. Machine latency uses thirty independent paired blocks of one hundred frozen queries, nearest-rank block quantiles and paired-block resampling. Statistical rules use 10,000 paired bootstrap resamples, seed 20260908, 95% intervals, pre-outcome power planning (80%, alpha .05) and Holm multiplicity control for claimed wins. Failed/slow/clean-negative observations remain in the dataset; within-operator repetitions do not become independent operators. Unknown/zero ratio denominators block that calculation rather than yield infinite improvement.

Retrieval has one hundred independently gold-labeled queries per N/cache stratum, with forty exact/context, thirty fuzzy, twenty concordance and ten approved-reference-document queries, plus planted final duplicates. Two translators adjudicate useful IDs before outputs. Terminology has one hundred independently labeled positive/negative sentences across roles/synonyms/case/three languages, at 10k/100k concepts; QA has two hundred balanced defect/clean units with frozen rules/dictionaries and two-reviewer adjudication. Their correction-time alternatives measure the same complete gold corpus, including clean negatives. Linguistic evaluation uses three blinded raters per en→ja/ja→en pair and 120 held-out technical/dialogue lines, with adequacy/fluency noninferiority and protected voice policy.

Cost keeps the 100,000-source-word/month, ten-project, two-user workload. Desktop-only, GroupShare-team, local-MT, consented-cloud-MT, Team-cloud, Accelerate-cloud and Enterprise-cloud have separate rows. Every row retains entitlement/date, tokens (including observed zero), kWh, backup storage, administration minutes at a preregistered hourly rate, 36-month amortization, published quantities/prices and ±20% energy/labor sensitivity. Three repeated workload-month samples support uncertainty. Cloud costs are unresolved until X01 identifies equivalent useful jobs and governance; a cheap incomplete desktop workflow cannot replace a cloud team service comparison.

Every metric's exceeded transition explicitly requires its own matched state. Cross-metric rules keep correctness and advantage distinct:

| Consumer transition | Exact required evidence |
| --- | --- |
| Interoperability matched | File-correctness **matched**, without a time-improvement predicate in match. |
| File-correctness exceeded | Interoperability **exceeded**, the separate ≥20% safe-handoff win. |
| Resource-fidelity exceeded | Task-time **exceeded**, selecting exactly 21 evidence cohorts: fifteen T04 N/adapter exports and six G02 dialect/adapter maintenance/export jobs. |
| Retrieval exceeded at a zero-error ceiling | Task-time **exceeded**, selecting only the actual T02 document-reuse and T03 concordance timing cohorts. |
| Latency matched | Retrieval **matched**, so speed cannot hide incorrect or truncated lookup. |
| Resource use matched | Retrieval and latency **matched**, preserving useful results and absolute responsiveness. |
| Privacy exceeded | Installation **matched**, plus privacy's own separately timed O01 setup/steps advantage. |
| Cost matched | Actual local/resource/team/MT prerequisites and X01 resolved; a missing cloud job catalog cannot become a cost win. |

The graph is checked over `(gate,state)`, not just gate names. Thus the fidelity→handoff→fidelity chain is acyclic when the first edge requires fidelity matched and the last consumes handoff exceeded. Changing that match prerequisite to fidelity exceeded creates a rejected real state cycle. Ceiling parity is never a percentage gain: the separately measured effort/resource advantage remains mandatory. General quality/time regressions cannot be averaged away across languages, editions or deployments.

## Unresolved evidence and review boundary

The frozen report specifies no exact supported Studio release, edition/license audit, SDLXLIFF/SDLPPX/SDLRPX/SDLTM native dialect manifest, Word/filter version, MultiTerm/TBX mapping, PerfectMatch entitlement/rules, external-review artifact dialect or full format list. All remain explicit acquisition obligations. The report also does not establish GroupShare role/concurrency/online-review entitlements, Team/Accelerate/Enterprise job catalogs, hybrid preview/AI offline availability or Studio support for selected local models. Neither absence nor parity is inferred.

Other pending inputs are legally shareable native artifacts and approved outputs, independent consumers, licensed rival access, archived entitlement data/prices, actual machines/signatures/upgrade matrices, qualified/consented operators and blinded linguists, corpus hashes/gold and published implementation contract versions. There are no proposed exclusions. A refusal protects data while unsupported; it does not satisfy final parity.

## Author verification

Commands from the isolated worktree:

```powershell
python tests/acceptance/competitive/rival-ledgers/trados/author_ledger.py
python tests/acceptance/competitive/rival-ledgers/trados/validate.py --self-test
git diff --cached --check
```

The generator emitted 58 gates, 780 cohorts, sixteen profiles and 113 source edges, preserving all 33 original IDs. The validator checks immutable sources, concrete source-to-job splits and owners, independent tuple products, N-bound identities, inherited metric dimensions, typed prerequisites, acyclicity and absence of success/dispatch claims. Self-tests include deletion of every guarded Trados matrix cell, every inverted server authority outcome, loss of the different local review edit, missing native no-op/target generation, resource/edition scope collapse, lost protocol controls and weakened/untyped/cyclic evidence requirements.

The final validator with `--self-test` exited 0 and rejected all **364** negative mutations. It reported 780 cohorts, 129 typed prerequisite edges, all 33 original IDs and zero successful observations. A separate header comparison returned true for all four CSV schemas against the accepted pilot, and `git diff --cached --check` exited 0. No Cargo, dependencies, production edits, native product run, vendor launch, external post or comparative measurement was performed. Independent L00/L15 semantic reconciliation and eventual native/metric evidence remain required before dispatch or competitive acceptance.
