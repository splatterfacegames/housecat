# A2 evidence foundation review

Review date: 2026-09-06

## Verdict

**Specification: partial, not accepted as complete A2.** The implemented slice is
real and the implementation report describes it honestly as partial. The current
registry contains 196 unique unverified requirements: an independent count of the
source tables found 123 capability rows and 55 numbered scenarios, and the plan
contains all 18 metric families. The checked-in ledger has the same per-rival
counts, and every ledger source hash currently matches its referenced file. It
still lacks the per-requirement fixture/metric mapping, owners, relevant editions,
actual product fixtures, platform/hardware records, rival trials, resource/GUI
capture, comparative analysis and human-study protocol required by
`MATCH_PLAN.md:167-170,206`. A2 must remain unchecked.

**Quality: changes required before this can be relied on as a certification
gate.** Registry/result separation, default-unverified state, workspace-bounded
artifact resolution, hash checking, duplicate/missing-ID rejection, self-review
rejection, argv execution without a shell, preflight validation and immutable run
directories are sound foundations. The following integrity gaps remain.

## Findings

### P1 — `is_certified` accepts incomparable and statistically insufficient metric receipts

`scripts/match_evidence.py:38-62` checks most run and comparison fields only for
truthiness. It does not validate their types or shapes, represent HouseCat and
rival settings separately, require comparable settings/build modes/hardware, bind
a sample count to raw observations, or reject an underpowered analysis. Then
`scripts/match_evidence.py:95-100` returns `True` and names that outcome
"certified." The positive fixture at
`tests/benchmarks/test_certification.py:28-59` demonstrates the gap: the same
arbitrary text file stands in for raw measurements, protocol and analysis for all
18 metrics, with no sample count or comparability record, and the complete set is
accepted. This is contrary to the explicit incomparable-settings and insufficient-
statistical-evidence gate in `MATCH_PLAN.md:206`.

Action: define and type-check a versioned receipt schema. Metric receipts should
carry separately identified candidate and rival runs, comparable environment,
build/settings/warm-cold fields, raw sample counts, protocol version and analysis
summary; reject missing or incompatible declared dimensions and counts below the
predeclared minimum. Add the two tests required by the plan. If this function is
intentionally limited to custody, rename its result to structural receipt
completeness and keep a separate fail-closed certification decision that cannot
pass on structure alone.

### P1 — capability IDs are positional rather than stable

`scripts/match_ledger.py:68-74` derives IDs such as
`memoq.capability.1` solely from row order. Inserting a newly discovered capability
near the top of a report, reordering rows, or restoring an omitted row silently
changes the identity of every later capability. Source hashes invalidate old
receipts, but they do not preserve requirement identity or historical continuity.
This fails the stable-ID requirement in `MATCH_PLAN.md:167` and makes the later
refresh/import workflow at `MATCH_PLAN.md:496` unsafe.

Action: assign explicit durable capability IDs in the source reports or in a
reviewed identity map, and make generation reject missing, duplicate or changed
IDs. Add a test that inserts/reorders a capability while proving all existing IDs
continue to refer to the same requirements. Keep the current 123-entry identity
set as the baseline so an accidental deletion cannot be normalized as a new
registry.

### P1 — fixture hashes are checked only before the run, so recorded samples need not use those bytes

`scripts/run_match_benchmarks.py:82-83` validates all fixtures once, before any
command starts. The execution loop at `scripts/run_match_benchmarks.py:101-125`
does not rehash inputs before or after a case or sample. A first case, an earlier
performance sample, or another local process can therefore modify a declared
input; later samples execute against changed bytes while the report continues to
record the original manifest hash. This breaks the unchanged-fixture traceability
gate in `MATCH_PLAN.md:170` even though the manifest was valid at preflight.

Action: snapshot declared inputs into the immutable run directory, or verify and
record their actual hashes immediately before and after every sample and fail the
run on drift. Add a test in which sample one mutates a shared input and confirm
sample two cannot be reported against the original hash.

### P2 — the runner does not capture enough execution identity to reproduce even the default engineering case exactly

The default command is PATH-resolved `python` (`benchmarks/manifest.json:8-14`),
while `scripts/run_match_benchmarks.py:88-97` records the runner's Python version
rather than the resolved child executable, installed packages/plugins, relevant
environment variables, or dependency-lock hash. The manifest's declared inputs
at `benchmarks/manifest.json:16-93` also omit
`benchmarks/requirements.txt` and the executed package initializer
`scripts/__init__.py`. A different Python executable or pytest/plugin environment
can therefore produce a different result from the same recorded manifest.

Action: run the case with a resolved interpreter from the prescribed isolated
environment; record the executable path/hash and dependency inventory; pin the
benchmark requirements file and every imported local source file; and capture
environment values that affect Python/pytest behavior. For future product cases,
extend the same schema with the plan's build mode, exact hardware, model/runtime
versions, settings and warm/cold state.

## Evidence checked

- Independently counted the eleven source capability tables and numbered
  scenarios, then compared those totals and per-rival counts with
  `benchmarks/ledger.json`: 123 capabilities, 55 scenarios, 18 metrics, 196 unique
  IDs, all unverified.
- Compared every ledger `source.sha256` with its current referenced file and every
  current default-manifest fixture hash with its file; all matched after the LF
  normalization.
- Inspected the retained run at
  `benchmarks/results/current/20260906T085321Z-f5ddea6725b2/`. Its copied manifest,
  stdout and stderr hashes match `report.json`; stdout records `13 passed`, status
  is `passed`, and `competitive_verdict` remains `unverified`. This establishes an
  actual tooling execution for that historical input snapshot, not rival or
  product acceptance.
- Did not rerun the unchanged tests. The current-code 13-pass result was reported
  by the implementer after the LF/hash regeneration; this review inspected its
  scope and retained prior-run artifacts rather than treating test count as A2
  completion.

The statements in `docs/implementation/A2-foundation-report.md:19-29` and
`benchmarks/README.md:19-23,40-47,67-75` correctly disclaim scientific validation
and enumerate most unfinished A2 work. Add stable-ID migration, per-row
fixture/metric mapping, strict comparison/statistics validation and stronger
runner provenance to that remaining-work list so the handoff names every open
acceptance condition.
