# Rival match and exceed acceptance

**Spec:** ATTACK_PLAN sections2,5–8; complete source ledger; registered benchmark definitions. This file states completion rules, not competitive observations.

## Authoritative scope and artifacts

- [requirements.csv](../competitive/requirements.csv):424 source records covering11 rivals and55 parent scenarios. The per-rival Markdown checklists preserve every ID and full source wording.
- [routing proposal](../competitive/requirements-routing-proposal.csv): proposed lane ownership; coordinator acceptance is separate.
- [benchmark manifest](../../benchmarks/manifest.json) and [rivals](../../benchmarks/rivals.json): expanded gate/protocol registry, including753 gates and44 unresolved obligations.
- [metric crosswalk](../../benchmarks/metrics.json) and [review notes](../implementation/attack/metric-crosswalk-notes.md):18 programme metrics,198 rival metric gates,207 proposed relationships and16,051 cohorts. Crosswalk authoring validity is not independent semantic acceptance or observed superiority.
- [acceptance reports](../acceptance/competitive/) retain native experiments, fixture provenance, failures and commit-specific limits.

## State rules

Use unassessed, missing, partial, implemented-unverified, matched, exceeded or blocked-external. Only independent observed evidence permits matched/exceeded. A unavailable rival license or machine remains blocked-external for that case and prevents its certification. Unresolved applicability remains in the denominator until a user-approved decision; do not discard marketplace, production or governance jobs just because HouseCat is local.

Match means the same relevant job succeeds with equivalent semantics, deliverable fidelity, policy and ownership, with no unresolved critical loss/corruption or permission failure. Exceed requires a predeclared practical improvement outside measurement noise while all guardrails pass. Binary parity or a ceiling is recorded honestly, with separately measured advantages where possible.

## Metric families that must all be addressed

- File correctness and native deliverable fidelity.
- Lost-work prevention, recovery and exact history/Undo.
- QA precision/recall and correction effort.
- Terminology/resource interchange and recognition fidelity.
- Blinded linguistic/voice quality and post-edit effort.
- Task time, interaction count and operator error.
- p50/p95/p99 latency, startup, memory and disk.
- Accessibility, keyboard, IME, scaling and readability.
- Interoperability and real package return acceptance.
- Team permissions, review accountability and concurrent conflicts.
- Offline independence, privacy and explicit provider destinations.
- Installation, upgrade, migration and restore reliability.
- Total operating cost under comparable deployment/workload assumptions.

Use the actual registered metric IDs, thresholds and cohorts; this readable family list does not replace them. Do not assign new superiority thresholds after observing results.

## Required evidence per case

Record requirement ID, exact rival edition/version/deployment, source/date, user job, applicability, lane/dependencies, match predicate, exceed metric, fixture hash/provenance, hardware/OS, product commits, operator preparation, procedure, raw observation, expected oracle, outcome, reviewer and limitations. Keep original and corrected failures; never silently overwrite a failed run with a green result.

Use independent parsers/native consumers, not only HouseCat round trips. For loss/recovery compare exact database rows, immutable receipts and unrelated assets. For UI use installed native input and clipping/hit testing; synthetic key events do not prove actual Japanese IME. For formats check styles, relationships, code topology and nontranslatable content, not just well-formed XML. Verify oracles with negative mutations: the recorded DOCX wrong-namespace false acceptance demonstrates why.

## Verification commands and interpretation

Run from the integration worktree:

```powershell
python docs\competitive\validate_requirements.py
python docs\competitive\validate_requirements_routing.py
python -B scripts\match_metrics.py
```

These check authored scope/registry consistency only. Read each validator's arguments before using optional self-tests. Product verification is packet-specific: Rust core/service/adapter tests; npm typecheck/lint/focused tests; native build/interaction; independent original-application delivery; then comparative measurements. Passing one layer does not stand in for the others.

## Final release audit

- [ ] Every source requirement and expanded gate has an independently reviewable outcome on the final integrated tree.
- [ ] Every complete parent scenario retains all child clauses; all declared formats and deployment distinctions are represented.
- [ ] All relevant metric families have the required rival comparisons and pass their predeclared superiority criteria, or honest ceiling parity plus a separately proven advantage.
- [ ] No unresolved integrity, data-loss, authorization, fidelity or required accessibility defect remains.
- [ ] Local product operation, optional on-premises team operation and explicit provider use pass their separate boundaries.
- [ ] Shared-library fixes are merged and consumed; supported OS install/upgrade/restore jobs pass.
- [ ] Evidence gaps, unavailable external access and pending applicability decisions are not relabeled complete.

Only this full audit can close the goal. Current test counts and native repair evidence are progress, not rival certification.
