# Programme input registry (L01-04A)

This registry preserves the eleven independently accepted authoring protocols at
`c4d0b3bfdbcb1b4637fa5106551505ec3eeff011`. It is **not the complete programme
denominator**, a dispatch map, an executable benchmark or competitive evidence.
All authored gates/cases remain unassessed and specified-not-materialized.

`rivals.json` explicitly names CafeTran's `ledger-pilot` and the ten other
`rival-ledgers` directories. It pins all 85 files in those directories, including
their validators, builders and supplementary input specifications. None of those
programs is invoked by the loader. It records the reviewed authoring source and
integrated protocol commits separately. Review references point to immutable
committed acceptance text; most are coordinator STATUS records, not independently
authored review transcripts. Unavailable reviewer identities are null. Identities
recovered only from the current coordination thread are labeled accordingly.
These references accept authoring only, never product behavior or dispatch.

`manifest.json` pins the rival registry, historical source files and exact table
membership separately from the records supplied to validation. Identity lists
and complete-record digests prevent a smaller supplied list from redefining the
expected set. Every original CSV column and value survives loading, including
multiline source text, predicates, support owners, contract prose and typed
prerequisite case subsets. No field is converted into an inferred observation.

The expected inventory is 753 gates (530 implementation, 198 metric, 25 unresolved
scope), 21,765 declared cohorts, 212 scoped applicability profiles, 2,414 source
edges and all 424 original source IDs. There are 1,561 typed prerequisite edges
with 33,055 case memberships. The 25 scope gates and their 60 cohorts remain
required. Cohorts can specify multiple operators/repetitions; they are not trial
counts. These figures describe these inputs, not final scope or completed work.

The manifest additionally preserves 44 required **unresolved reconciliation**
records: all fourteen ATTACK_PLAN sections, its preamble, all ten MATCH_PLAN
sections, its preamble, and all eighteen M01-M18 scorecard rows. Each cites exact
source text, line location and file/text hashes. This deliberately retains the
wider plan, not just the four currently known M05/M07/M12/M18 threshold/workload
differences. ATTACK_PLAN supersedes historical ownership and exclusion language;
retaining historical text does not reinstate an exclusion. No metric suffix is
treated as a programme family or as an equivalent threshold. A later reviewed
slice must reconcile precise jobs, guardrails, workloads and case subsets.

## Python interfaces

```python
from scripts.match_evidence import load_programme, validate_programme

programme = load_programme("benchmarks/manifest.json")
report = validate_programme(programme)
# report: {valid: bool, errors: [{code, location, message}], summary: {...}}
if report["valid"]:
    views = programme.indexes()
    gate = views["gates"]["WL-Q01"]
    profile = views["profiles"][("weblate", gate["applicability_id"])]
    source_edges = views["sources"][("weblate", "weblate-cap-1")]
```

`Programme.protocols[rival_id]["tables"]` holds all four original table lists;
`inputs` retains every loaded input's raw bytes. Global gate/case IDs must be
unique. Profile and source identities are `(rival_id, local_id)`; a source identity
retains its complete list of edges. Use the index views only after validation,
because dictionaries cannot represent invalid duplicate IDs. `load_programme`
returns structured loading errors on the object; `validate_programme` returns
them with structural errors. Neither function executes validators or side effects.
There is intentionally no `is_certified`, dispatch planner or result evaluator.

The manifest is the reviewed authority for expected membership, not an untrusted
observation list. Changing both it and its referenced registry is a new authoring
proposal requiring independent review; hashes are integrity checks, not signatures
or an authentication system. Validation detects mutation of loaded objects and
input files; it cannot authenticate coordinator statements or model identities.

All paths are repository-relative POSIX paths. The manifest is located under
`benchmarks` and explicitly declares repository root `..`; process working
directory does not affect input resolution. Absolute, drive-relative, traversal
and resolved symlink escapes are rejected. Unknown input files are not silently
ignored. Use Python `-B` to avoid adding `__pycache__` to pinned protocol trees.

Each pin lists a **finite set of exact accepted byte variants**, with provenance
from its committed Git blob and actual Git checkout-filter output under
`core.autocrlf=false` and `core.autocrlf=true` at this snapshot's attributes.
Equal variants share one digest with multiple provenance entries. Rival CSVs
remain single LF variants under their existing attributes. Several auxiliary
files, plans and the CafeTran pilot have distinct LF and CRLF variants. Both
platform representations are usable; the loader hashes bytes exactly as read and
never normalizes them. A partly converted/mixed-newline file, altered content or
unregistered encoding fails even if a normalization could conceal the change.

Logical memberships remain separate from byte pins. Complete-record digests
are independently computed from each registered representation; every loaded
CSV field is preserved exactly, not rewritten into a preferred representation.
`canonical_plan_text` retains the exact pinned Git blobs for plan citation and
residual reconstruction. Its hashes must agree with the source pins; the actual
checked-out plans must independently match an enumerated byte variant. This
avoids platform-specific residual text while accepting no runtime conversion.
Additional representations or changed source/file membership require a reviewed
new snapshot. Immutable review excerpts retain their Git commit/blob references;
later STATUS edits do not replace that historical provenance.

## Verification

Run the focused standard-library tests from the dedicated worktree:

```powershell
python -B -m unittest discover -s tests/benchmarks -p test_programme_registry.py -v
```

The tests create isolated, small synthetic protocol trees and independently pin
their membership before mutating supplied records or files. They cover CafeTran
omission, lost rows/inputs/scope, false completeness/evidence, exact hashes,
duplicate/scoped identities, escaping paths and state-qualified dependencies.
The integrated tests verify the full current checkout and a separately
materialized exact Git-blob/LF tree, using read-only Git object access for this
source-provenance check. The synthetic tests also check a registered CRLF tree
and reject unregistered mixed bytes. No native or rival execution occurs.

Run the eleven existing validators separately as structural checks:

```powershell
python -B tests/acceptance/competitive/ledger-pilot/validate_pilot.py
python -B tests/acceptance/competitive/rival-ledgers/crowdin/validate.py
python -B tests/acceptance/competitive/rival-ledgers/memoq/validate.py
python -B tests/acceptance/competitive/rival-ledgers/omegat/validate.py
python -B tests/acceptance/competitive/rival-ledgers/phrase/validate.py
python -B tests/acceptance/competitive/rival-ledgers/smartcat/validate.py
python -B tests/acceptance/competitive/rival-ledgers/swordfish/validate.py
python -B tests/acceptance/competitive/rival-ledgers/trados/validate.py
python -B tests/acceptance/competitive/rival-ledgers/transit/validate.py
python -B tests/acceptance/competitive/rival-ledgers/weblate/validate.py
python -B tests/acceptance/competitive/rival-ledgers/wordfast/validate.py
```

Passing any of these checks establishes neither source-semantic completeness nor
an observed product success. Further work includes the programme metrics
crosswalk, versioned packet/contract dispatch bindings, lawful fixture/native
acquisition and independent evidence evaluators. All remain unresolved here.
