# L01-04B metric definitions and proposed crosswalk

This slice defines all eighteen programme metrics and proposes relationships for
all 198 accepted rival metric gates. It preserves the accepted registry's 753
gates and 44 unresolved plan records. It does not complete the programme
denominator, certify any result, authorize dispatch, or provide observations.
Every metric and relationship remains **unassessed** and the crosswalk's
semantic review is **pending-independent-semantic-review**.

Authoring base: `773b13c53204f8034c54b98f570419f8021238c1`, including
[L01-04B](packets/L01-04B.md) and the accepted L01-04A registry. The author is the
current thread's `/root/ledger_weblate` agent. This is authoring provenance only;
no reviewer identity, review artifact or acceptance is invented here. Existing
rival authoring acceptance in `benchmarks/rivals.json` is not acceptance of this
crosswalk. Root must obtain independent semantic review before adoption.

## Files and interfaces

- `benchmarks/metrics.json`: exact source cells, mandatory predicate trees,
  measurement controls, full rival metric records, and proposed relationships.
- `scripts/match_metrics.py`: standard-library, read-only loader and validator.
  `load_metrics(path) -> MetricCrosswalk`; `validate_metrics(crosswalk) ->
  {valid, errors, summary}`. Errors are structured. A valid result means the
  proposed catalogue and its pinned inputs pass authoring integrity checks.
- `tests/benchmarks/test_match_metrics.py`: positive and adversarial integrity
  tests; no native product, statistical evaluation, or protocol builder runs.
- This file: interpretation, limitations, review questions and verification.

Run from the repository root:

```powershell
python -B scripts/match_metrics.py
python -B -m unittest discover -s tests/benchmarks -p test_match_metrics.py -v
```

The CLI accepts an optional metrics path and exits nonzero on validation errors.
Paths resolve relative to the metrics file's repository, never the caller's
working directory. The only accepted registry path is
`benchmarks/manifest.json`. The loader uses L01-04A's existing pin validation,
including finite, explicitly registered Git/checkout byte variants. It never
normalizes observed bytes, refreshes pins, executes authoring builders, writes
files, acquires resources, or creates an observation. `definition_document()` is
a pure authoring projection, with no I/O; it is not invoked to rewrite a
submitted document during validation.

The registry's semantic JSON digest binds this crosswalk to the accepted input
definition while the registry itself validates exact raw source byte variants.
Thus accepted LF and CRLF checkouts do not change logical metric membership or
turn unregistered mixed bytes into valid sources. Source citations quote the
registry's pinned canonical Git text, with file hash, line interval, quoted text
and its hash. Complete M01–M18 rows come from `MATCH_PLAN.md:61` through line 78.
Their match and exceed cells remain mandatory alongside structured predicates.

## Preserved denominator and exact scopes

The catalogue contains 18 definitions, 198 full metric gate rows, 207
relationships and 16,051 distinct metric cohorts. All 198 gate records retain
every source column, including workload, exact fixture/action/oracle,
measurement method, aggregation, thresholds, artifact requirements and typed
state prerequisites. Cohorts refer to the accepted registry's complete records;
each relationship additionally binds their full-record fingerprint, ordered
case IDs, scoped applicability IDs, source gate counts, source-case bindings
and case dimensions. It does not project away dimensions held in variation JSON.

All 753 gate IDs and all 44 residual obligation IDs are retained. The latter
still refer to complete pinned plan sections, preambles and metric rows in the
registry, including obligations outside the metric table. None is discharged.
Implementation/scope gates and their cases remain available through the
validated registry rather than becoming pretend metric observations.

Most relationships retain their gate's entire case set. These two mixed gates
need an exact partition because their actions have different outcomes:

| Rival gate | Programme candidate | Exact scope | Why separate |
|---|---|---|---|
| WL-M-interoperability | M02 | 108 native-file cases | Native consumers and resource outputs |
| WL-M-interoperability | M14 | 12 cases sourced from WL-G06/G07, six each | GitHub/GitLab PR/MR allow and deny across desktop/CLI/MCP; request/ack or safe-denial clocks, with zero remote effects on denial |
| SC-M-interoperability | M02 | 23 native-file cases | Native reopen/output handoff |
| SC-M-interoperability | M05 | 3 cases sourced from SC-V02 | Local vendor handoff/return/conflict with 333 assigned units and 1,000 billable words; time and interventions, not native consumer output |

Each partition is disjoint and its union is the gate's full source case set.
Weblate's Git subset remains a different workload from M14's recurring operator
effort: its local 20% request/denial improvement cannot replace the programme's
25% target. Smartcat's vendor time improvement does not establish M05's separate
20% input-count improvement. The original complete mixed gate and prerequisites
are retained; the crosswalk cannot weaken its acceptance conjunction.

Many-to-many relationships also retain whole cohorts where a combined gate
addresses more than one metric. OmegaT, Swordfish, Trados, Transit, Weblate and
Wordfast combined linguistic gates map to M09 and M17. Weblate installation maps
to M16 and M18 because its action explicitly includes twelve unaided new users
with three resets and an onboarding target; its cost gate stays separate.
Crowdin's six post-edit-only cases remain a separate M17 prerequisite and cannot
borrow inference-cost-only success from another cohort. OmegaT's separate
onboarding and cost gates both remain in M18.

## Relationship meanings and unresolved comparisons

The proposed catalogue has 183 `narrower`, 20 `unresolved` and four
`different-workload` relationships. There are no `equivalent` or
`stronger-on-same-workload` claims. Such claims are rejected in this revision
because no independently reviewed comparability proof is registered.

`narrower` means a finite set of retained rival user jobs is a candidate input to
the named programme family. It does **not** mean that all local thresholds are
stronger, that the workload/statistics are equivalent, or that passing the local
gate satisfies even one complete programme predicate. Every link explicitly
keeps statistical comparability unresolved and discharges no predicate.
`different-workload` names a concrete incompatible workload or clock;
`unresolved` names an unresolved threshold/unit/population relationship. The
schema can represent `additional`, but none is asserted here. Every relationship
quotes its actual local user job, match and exceed cells, states its comparison
and the remaining programme conjunction. Equal suffixes and equal percentages
are not proof of equivalence.

The following review points remain explicit in the catalogue and source rows:

| Programme metric | Retained obligation and comparison issue |
|---|---|
| M01 | Zero loss/overwrite/corrupt deliveries at every boundary, 1,000 interruptions and restore evidence; 25% recovery **p95** gain. CafeTran's median 20%, Swordfish's median of paired block-p95 ratios and Wordfast's p95 over operator medians are different statistical populations. |
| M02 | Every required format/package, perfect invariants, origin reopen and native target generation, 20% median handoff gain and zero proprietary rescue. CafeTran's local handoff target is 15%; safe Git/vendor actions are separately scoped above. |
| M03 | Exact/context recall 100%, no truncation, calibrated fuzzy and fragment recall/precision, 20% fewer incorrect top-1 suggestions and protected wrong-voice reuse. Recall@10 gains do not replace top-1 error reductions. |
| M04 | Critical structural recall 100%, comparative terminology F1, deterministic non-LLM checks, no panic; false positives 25% lower **and** median repair time 20% lower. Recall improvements, terminology-only gold packs and correction-only ceilings do not replace that conjunction. |
| M05 | Median/p95 time and corrective actions noninferior; active median time 20% lower **and** unnecessary navigation/keystrokes 20% lower, with quality noninferior. CafeTran's 15% time target and merely nonincreasing inputs remain insufficient substitutes. |
| M06 | 50 ms typing, 100 ms exact/context at 1m, fuzzy 100/250 ms at 100k/1m, 10m fuzzy within 1 s, no blocking, p95 20% gain and no p99 regression. Missing query/typing/size cohorts and differing block populations remain unresolved. |
| M07 | 3 s cold readiness on 10k project, 5 s import of 10 MB, 1 GB CAT memory at 100k segments/1m TUs excluding model; startup **and** import **and** memory 20% gains. 1 GiB is not 1 GB; memoQ's 10 MiB is not 10 MB. CafeTran permits 2 GiB/5 s and an RSS/disk/startup alternative, so remains separate. |
| M08 | Attributed review/return/conflict, permission and configured QA gates, 20% median gain, actor/source-operation trace and zero unexplained approvals. A project review cohort does not imply the full production lifecycle. |
| M09 | Adequacy and fluency noninferior, exact speaker/phase across **all** write paths; voice errors 30% lower with adequacy margin at most 0.1/5. CafeTran's weighted general-error 15% measure differs. Binary/zero-error ceiling alternatives still require parity and a measured benefit under the source protocols. |
| M10 | All plurals, nested ICU/select, keys/types/context, idempotent update/export; complete reviewed-delivery time 25% lower without added schema/placeholder defects. Named software fixture subsets do not waive other formats/branches. |
| M11 | Applicable WCAG 2.2 AA web criteria, keyboard/reader/native IME/RTL, 200% zoom, high contrast; no inaccessible core task, 20% median assistive/input gain. CafeTran's 15% target differs; native criteria do not silently replace web obligations. |
| M12 | Installed offline solo workflow, zero egress/logging, selected MT destinations; setup/migration **steps and time** 20% lower. CafeTran's three-run 15% time protocol remains distinct. |
| M13 | Every 2–5-user size plus 25-user stress, permissions, no loss, LAN visibility p95 at most 500 ms and on-prem restore; coordination 20% lower **and** conflict recovery 25% faster. OmegaT's 2/5/25 cohorts do not imply 3/4-user observations. |
| M14 | All applicable adapter effects, errors, resumability/idempotency, recurring effort 25% lower and zero duplicate effects. The Weblate Git subset is explicitly a different clock/workload. |
| M15 | Complete owner backup/restore, project/package exchange and multilingual resources without subscription/cloud hostage; migration out/in effort 25% lower plus counts/metadata/reuse proof. Maintenance/export timing is narrower; CafeTran's 15% remains unchanged. |
| M16 | Native install/upgrade/uninstall/rollback, no critical/high defect, 100-hour crash-free soak per platform, 20% operational gain; longitudinal claims require opt-in local evidence. A short trial or onboarding test cannot replace this. |
| M17 | Fixed inputs/model/context/budget and control evidence; (post-edit time 20% lower at matched quality/cost) **or** (inference cost 20% lower at matched quality/time), disclose branch, both dimensions noninferior. Transit and Crowdin post-edit-only prerequisites retain their stricter time requirement; a cost-only win cannot discharge them. |
| M18 | Unaided setup/import/translate/review/export/restore and actionable errors; onboarding **and measured three-year total cost** 25% lower, including hardware/API/model/admin. Monthly CafeTran cost, cost-only or onboarding-only gates remain separate obligations. |

M08 currently has candidate metric gates from Crowdin, memoQ, Phrase and Trados;
M10 from Crowdin, memoQ, Phrase and Weblate; M14 from Crowdin, memoQ, OmegaT,
Phrase, Swordfish, Weblate and Wordfast; M17 from every rival except CafeTran.
These are inventories of authored metric relationships, **not** relevance
exclusions. Missing candidate links neither waive any rival's user jobs nor
complete any programme metric. All other families have candidates from all
eleven rivals; that count is likewise not evidence of sufficient coverage.

## Controls and remaining authoring decisions

`programme-controls` retains the full pinned benchmark-contract preamble,
ATTACK section 2, and MATCH section 5 fixture families. Structured controls keep
the reference machine/LAN separation, actual hardware recording, 30 timed
repetitions, cold/warm and scale matrices, p50/p95/p99, memory/CPU, retained
outliers, separate model overhead and full task cost. Human controls keep at
least twelve qualified translators across the tested language groups, at least
three blind raters per evaluated pair, training/counterbalancing, a held-out
corpus, a pilot for 80% power at alpha 0.05, multiplicity correction, published
confidence intervals/disagreements, and an unverified claim if power is
insufficient. The source does not specify the global confidence level,
multiplicity algorithm or final larger sample size; these values remain null.
Rival-specific bootstrap seeds, resampling units, pairing and confidence levels
remain in the full source rows rather than being promoted to a global default.

The future measurement design must resolve those unknowns, reconcile native
workloads, editions, units, timing populations and ceiling branches, and bind
additional necessary implementation cases and artifacts. Existing local
predicates and all programme conjunctions survive that work. A relationship
cannot borrow a different model, denominator, case subset or timing clock to
declare superiority. No native artifact, empirical confidence interval,
statistical result, implementation status or success observation is supplied by
this slice.

## Verification boundary

The standalone validator checks the existing registry first, then exact metric
membership, mandatory verbatim cells and predicate trees, source references,
controls, complete gate rows, proposed relationship membership/rationales,
scoped case membership and all retained obligations. It rejects unknown fields
that could introduce parallel success claims. The reviewed source and this
versioned authoring catalogue are the trust boundary; this is not a semantic
equivalence solver or an authentication system for a person who edits both
catalogue and code. Independent semantic review remains necessary.

Tests cover the intact unresolved catalogue, exact Git/vendor partitions, full
metric-cohort coverage, literal key thresholds/conjunctions, omitted metrics and
gates, modified local/global predicates, changed conjunctions, invented global
statistics, unsupported equivalence, missing/borrowed/partial cases, false
source bindings, changed source bytes, removed residual/nonmetric obligations,
fabricated results/review, duplicate JSON keys, escaping paths and read-only
determinism. All test inputs are authoring mutations, never product evidence.

Author verification on this slice: `python -B scripts/match_metrics.py` returned
`valid: true` with 18 definitions, 198 metric gates, 207 relationships and 16,051
distinct metric cohorts. The focused unittest command above passed all 30 tests
in 66.009 seconds. `git diff --cached --check` passed. These are Python authoring
integrity results only; semantic review and all runtime results remain pending.
