# Weblate historical-source ledger proposal

Authored under L01-03 from `30bca26` in `attack/ledger-weblate`. This is a proposed implementation and measurement contract, pending independent L00/L15 review. All gates and cases remain **unassessed**, fixtures remain **specified-not-materialized**, and production dispatch remains **pending-L00-L15**. The author has not run HouseCat, Weblate, native consumers or comparative measurements.

The immutable [Weblate report](../../../competitive/weblate.md) is dated 2026-09-06 and identifies documentation version 2026.9.1. That is not an acquired installed build. Its historical HouseCat implementation labels are source context, not present runtime evidence. No new vendor facts were browsed or inferred. The accepted [CafeTran v2.1 contract](../ledger-contract-v2.md) and [independent acceptance](../../../acceptance/competitive/2026-09-08-cafetran-v21-acceptance.md) supply the column and typed-state schemas; Weblate has its own jobs, matrices, owners and workload controls.

The [ledger directory](../../../../tests/acceptance/competitive/rival-ledgers/weblate) contains `gates.csv`, `cases.csv`, `applicability.csv`, `source-map.csv`, `source-lock.json`, the standard-library `validate.py`, deterministic `author.py`, and structural self-test evidence. No product or other lane files are changed. `author.py` regenerates only its own four CSVs and lock; it reads the accepted pilot headers without editing them. `validate.py` independently specifies the accepted schemas and required Weblate matrices rather than importing the author's expected tuples.

## Source-to-job reconciliation

All **41 original Weblate IDs** survive verbatim from the unchanged **424-row** inventory: 12 capabilities and 29 scenario fragments. Original IDs are provenance identities, not the acceptance denominator. The 216 many-to-many source edges preserve exact source excerpts, SHA256, covered clauses and relation. Five report-context IDs retain the four boundary paragraphs and the complete ICU addendum; separate plan-context edges retain measurement and native-input obligations. A fragment marked evidence-context only explains a baseline warning on a real implementation job.

| Source | Gates and retained user jobs |
|---|---|
| Capability 1 | G01 selected-file checkpoint/history/diff/recoverable rollback; G02 create/switch branches; G06/G07 code-host review delivery. Local history alone cannot close upstream localization. |
| Capability 2; scenario 3 | G03 product clone/fetch/authentication, G04 source/locale reconciliation, G05 reviewed translation branch and idempotent push, G06 on-prem GitLab MR, G07 on-prem counterpart for GitHub PR, G08 webhook/manual/scheduled refresh; S02 retains unenumerated backends and deployment entitlements. |
| Capability 3; scenario 4 | G09 displays base/local/incoming, preserves nonconflicting edits, chooses local/incoming/combined target and commits without conflict markers; G10 abort/reset-reapply/squash-divergence recovery; G11 repository review lock and authorized unlock; T05 rejects stale saves and preserves disconnected drafts. A returned Conflict enum is insufficient. |
| Capability 4; scenario 1 | P01 edits every Arabic plural field from populated and empty inputs and persists through restart; P02 GNU gettext parse/formula/runtime validation and no-op/edited export; P03 exact one-unit completeness/progress. All six forms, header/formula, comments, source pair and untouched singular target remain required. |
| Capability 5; scenario 2 | F01 Chrome wrapper/description/placeholder metadata; F02 literal dotted key versus nested key, number/boolean/null and array preservation; F03/F04 separately proposed i18next dialect recipes; F05 ARB, F06 FormatJS, F07 Android, F08 RESX, F09 YAML, F10 properties, F11 XLIFF 1.2, F12 XLIFF 2.0/2.1/2.2, F13 Fluent. Each has no-op and single-edit native-consumer delivery cases. S01 retains the unknown remainder of formats/variants. |
| Capability 6 | G04 complete en.json/ja.json baseline and key lifecycle via local/Git/API workflows. Added C is untranslated, changed B retains its target and needs review, removed D remains recoverable, and pending A survives. Repeated refresh is idempotent; malformed/ambiguous input cannot delete work. |
| Capability 7; scenario 5 fragments 6–7; complete ICU addendum | Q01 syntax/argument diagnostics with valid target-selector differences; Q02 flag-driven generic ICU and automatic ARB/FormatJS checks; Q03 separately editable/durable nested branches and native evaluation. F05/F06 remain concrete format obligations. The ARB/FormatJS suffix is a requirement edge, never context-only. |
| Capability 8; scenario 5 | T02 dedicated reviewer authority through UI/API/CLI/MCP; T03 suggestions on approved strings with attributed accept/reject; T04 separately configured peer voting; T08 personal reviewed/approved labels without a service. |
| Capability 9 | T01 authenticated project/language read/write/export authority, T05 cross-client revision conflicts and replay, T09 teams, memberships, assignments, revocation and 2/5/25-user operation. Service authorization is mandatory; shared SQLite is explicitly excluded as an implementation substitute. |
| Capability 10 | T06 authenticated revision/status history, T07 comments/suggestions/discussion and scoped optional notifications, including restart and unauthorized-read controls. |
| Capability 11 | A01 explicit project/file/segment/TM/glossary/QA/Git automation domains across desktop/headless/on-prem routes, explicit database selection and errors/idempotence; A02 complete multilingual resource exchange and late-record retrieval. G08 retains webhook service jobs. |
| Capability 12 | O01 native offline installation/local work, O02 self-hosted deployment and complete database/repository/assets backup/restore, O03 upgrade/interruption/rollback recovery. Docker/PostgreSQL are documented rival administration contexts whose actual versions remain unacquired. |
| Boundary paragraphs 1–4 | O01/T08 independent local work, G01 checkpoints, A01 local automation; O05 voice/phase specialization without an invented rival deficiency; O04 local/LAN or optional selected cloud inference with destination/provenance/cancellation controls; O02/G10 actual server and recovery burden. Historical “chosen workflow” language does not shrink repository/team scope. |
| ATTACK_PLAN native-input obligation | U01 actual Japanese IME and Enter handling, Arabic RTL, grapheme-safe editing, keyboard/screen-reader access to plural fields and conflict resolution at native scaling/theme combinations. |

Implementation ownership follows the job: L08 variants/software resources, L06 XLIFF/native bilingual preservation, L03 ICU QA/default activation, L02 reconciliation/stale-write integrity, L10 progress/review/history/discussion, L13 repository/team/API boundaries, L04 TM fidelity, L11 native interaction, L12 optional providers/voice, L14 installation/operations. L01 owns measurement and the two external scope inventories. L15 is an independent reviewer, not an implementation substitute. A01 is an adapter equivalence gate with L02–L05/L08 domain support; it does not transfer domain implementation ownership to L13.

## Explicit matrices and observable evidence

There are 66 proposed gates: **47 implementation**, **17 metric**, and **2 unresolved scope** obligations. The 3,337 case rows are specified observation cohorts, not trials, acquired fixtures, successful tests or certified edition coverage.

| Matrix | Explicit cells |
|---|---|
| Arabic plural edit and export | Populated/empty × desktop/CLI/MCP; export adds no-op/six-form-edit; progress has separate route observations. |
| Software formats | Each named format × no-op/single-edit × desktop/CLI/MCP; F12 additionally separates XLIFF 2.0/2.1/2.2. Native producer/runtime versions must be acquired before execution. |
| ICU | ICU-generic/ARB/FormatJS × eight valid/invalid mutations × UI/API/CLI/MCP; separate automatic/flag activation and editable branch cases. ARB and FormatJS cases select their actual format applicability profiles. |
| Repository | Auth/fetch failure modes, route × source change/rename/malformed input, allowed/denied MR/PR tokens, trigger × event fault, route × local/incoming/combined conflict choice, and route × abort/reset-reapply/squash divergence. |
| Team authority | Four actors × three project/language scopes × read/edit/export × UI/API/CLI/MCP; separate approval scope/actor combinations, approved suggestion accept/reject, peer-vote route, first-client × second-client adapter, and notification preference. |
| Team measurements | Every relevant source-case × 2/5/25 users, preserving already user-bound T09 cases. Cases retain original adapter/scope/operation parameters. |
| Recovery measurements | Every relevant source-case × crash/disk-full/lost-response/disconnect/stale-write × before-mutation/before-durable-commit/after-commit-before-ack. Exact runtime injection points and additional discovered durable boundaries must be added before dispatch. |
| Native interaction | Windows/macOS/Linux × picker open/closed × 100/150/200% × light/dark × keyboard/screen-reader. Each cohort includes actual composition/focus/video evidence; synthetic events cannot certify IME behavior. |
| Resource implementation | N=1,000/100,000/1,000,000 × desktop/CLI/MCP with exact U(N−1), U(N) and cardinality. Metric retrieval/latency add N=10,000,000 × cold/warm; memory/start/import add 1k/10k/100k visible segments. These are Weblate developer-resource workloads, not copied CafeTran 150k fixtures. |
| Quality and costs | ICU QA language × format × quality/correction timing; linguistic language pair × deployment/profile × quality/post-edit cost; separate solo-no-MT, on-prem-team, local-MT and consented-cloud-MT cost profiles. |

For a metric row with `source_case_id`, execution uses that exact implementation fixture and parameter tuple plus the metric's measurement procedure. The validator checks every inherited dimension; a generic metric introductory fixture never overrides a selected source case. Native/format oracles require actual original consumer acceptance, independent parsing and complete untouched-field manifests. A no-op observation cannot certify edited delivery; a synthetic parser cannot stand in for GNU gettext, ARB/FormatJS/Android/.NET or the original XLIFF producer.

Within every cohort, observers must record each conjunctive expected/actual predicate and all reset repetitions. Missing evidence or an unknown producer prohibits passing the cohort. No original workflow is satisfied merely because another fixture or simpler format passed.

## Measurement and state prerequisites

The 17 quantitative gates cover fidelity and native interoperability, software update correctness, task time, recovery, QA, resource fidelity/retrieval, latency, memory/disk/startup/import, team permissions/coordination, automation, privacy, installation/onboarding, accessibility, linguistic/voice quality and full operating cost. These are predeclared engineering targets, not numbers measured from Weblate. L00/L15 must review and lock the protocol before outcomes. The accepted reference informs the method; the stricter applicable MATCH_PLAN targets are retained, including 20% task/handoff gains, 25% update/recovery gains and 25% three-year cost reduction. Counts cannot establish superiority.

The protocol pins identical corpus/gold/version/rule/provider/model/destination controls, same hardware for each pair, 12 qualified operators, equal 30-minute preparation, counterbalanced order and three reset human trials. Machine timings use 30 paired blocks, monotonic timing and nearest-rank quantiles. Human aggregation uses per-operator medians and paired operator ratios; bootstrap uses 10,000 paired resamples with fixed seed and 95% confidence intervals. A preregistered pilot determines additional sample needs for 80% power at alpha 0.05 with multiplicity correction. Failed observations remain recorded; zero timing denominators are invalid; insufficient power cannot be waved away. OS, profile, dialect, route, size and cache strata are not pooled.

QA retains 200 balanced defect/clean units, independent two-reviewer pre-outcome labels and disagreement resolution, rule/dictionary/grammar freezes, critical recall and false-positive controls, native Unicode strata and timings that include clean negatives. Retrieval retains 100 independently adjudicated exact/context/fuzzy/embedded queries, fixed candidate limits, final-record queries and cold/warm controls. Linguistic evaluation retains 120 held-out software/dialogue lines, three blinded raters per language pair, explicit voice labels and equal model/context/cost inputs. Cost retains 100,000 source words/month, ten projects, two users, measured API tokens/kWh/backup storage/admin labor, dated entitlements/prices and 36-month hardware amortization; each deployment is a separate actual workload.

Every metric's exceeded transition requires its own matched state. The 152 typed edges use the exact five v2.1 fields and nonempty case evidence subsets. Important cross-metric conditions are:

| Consumer transition | Required observed prerequisite |
|---|---|
| Interoperability matched | File-correctness matched; no speed gain is part of this match predicate. |
| File-correctness exceeded | Interoperability exceeded while fidelity remains matched. The graph separates matched/exceeded nodes and stays acyclic. |
| Resource-fidelity exceeded | Task-time exceeded on exactly the nine A02 size/adapter maintenance/export timing cohorts. Unrelated editing wins cannot substitute. |
| Retrieval exceeded at ceiling | Same exact A02 task-time exceeded subset. Non-ceiling retrieval improvement retains its own numerical predicate. |
| Latency matched | Retrieval matched, so faster incorrect lookup cannot pass. |
| Resources matched | Retrieval and latency matched, preserving correctness and absolute interaction budgets. |
| Privacy exceeded | Installation matched, plus privacy's own separately timed setup advantage. An installation speed result is not borrowed as privacy timing evidence. |
| Cost matched | Full local install/work, on-prem operation/team and selected-provider implementation evidence. Solo is an actual self-hosted Weblate workload, not a fictional desktop edition. |

Ceiling parity is explicitly preserved for zero loss, 100% fidelity and zero unexpected egress; a separately observed advantage is required. Typed edges govern certification, not permission to prepare independent fixtures. Gate dependency summaries and case acquisition must not be mistaken for runtime implementation evidence.

## Unresolved facts and next review

- **S01:** the complete historical “other formats” and advertised variant inventory, exact dialects, native producers/runtimes and entitlements. i18next v3/v4 and XLIFF 2.x examples are proposed test dialects, not newly asserted historical Weblate guarantees. Any additional identified format gets a child gate; currently listed formats cannot close S01.
- **S02:** unnamed code-host review backends and concrete on-prem counterpart/enterprise entitlement for GitHub and other hosting distinctions. GitLab MR and GitHub review jobs remain required; missing endpoint access does not remove them.
- Installed Weblate build/image, PostgreSQL/runtime/browser/OS versions, native HouseCat release/contract pins, lawful producer artifacts, application loaders, test credentials and supported native platforms have not been acquired.
- Exact Weblate peer-vote/default approval policies, export permissions and notification behaviors require observation. Proposed HouseCat policies are concrete acceptance inputs; they are not invented claims about rival defaults. Any observed distinction requires independent reconciliation and further cases.
- Local/cloud provider identities, matched model versions, entitlement/prices, voice comparator workflow, corpus rights, gold hashes and qualified human participants remain open. An unavailable same-model stratum stays blocked for comparison.
- Recovery injection function locations and all actual durable-write boundaries must be bound to the eventual implementation. If runtime inspection reveals additional boundaries, expand the matrix before outcomes.

The validator checks source hashes against independently pinned base values, original source text/IDs, schemas, source-to-job traps, owners, explicit matrices, N-bound references, measurement controls, source-case inheritance and typed state acyclicity. Its rejection mutations include missing plural/ICU/IME/resource/PR/conflict cells, every replaced permission tuple, lost report/footer implementation scope, weakened/absent/wrong-evidence/cyclic prerequisites, altered source locks, missing cost/QA controls and invented success/acquisition. It cannot certify full rival semantics or product quality.

Author checks (standard library only):

```powershell
python tests/acceptance/competitive/rival-ledgers/weblate/author.py
python tests/acceptance/competitive/rival-ledgers/weblate/validate.py --self-test
git diff --check
```

The validator and its self-test exited 0 with **416 rejected mutations**, 41 original IDs represented and zero successful product observations. Structural results are recorded in [validation-evidence.json](../../../../tests/acceptance/competitive/rival-ledgers/weblate/validation-evidence.json). No Cargo, product tests, native/rival runtime, dependency installation, external post or global aggregation was run. Independent semantic reconciliation, protocol review, fixture acquisition, actual implementation dispatch and eventual product/rival measurements remain required. The author cannot certify those outcomes.
