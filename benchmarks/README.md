# Competitive evidence workspace

This is the implementation of the initial A2 evidence foundation, not a completed
competitive study. Every requirement in `ledger.json` starts unverified.

## Reproduce the tooling checks

Use Python 3.11 and an isolated environment with `requirements.txt` installed.
From the repository root:

```powershell
python -m pip install -r benchmarks/requirements.txt
python -m pytest tests/benchmarks -q
python -m scripts.match_ledger
python scripts/run_match_benchmarks.py --manifest benchmarks/manifest.json --output benchmarks/results/current
python -m scripts.match_evidence benchmarks/receipts.json
```

The final command must currently exit 1: the empty receipts do not certify any
competitive requirement. A successful tooling test or engineering command does
not change that verdict. `evidence_problems` checks receipt structure and custody.
`certification_problems` and `is_certified` fail closed even for complete receipts
until comparative/statistical and full-scope audit gates are implemented. A2 stays
open; custody validation cannot establish scientific validity.

`ledger.json` contains all rival capability rows, 55 scenarios and 18 metric
families, including source hashes/line numbers. `metrics.json` preserves the
actual match floors and exceed targets from the plan. Regeneration is deliberately
separate from recorded results. Changing a report or plan invalidates source-bound
receipts; do not carry forward a pass without reviewing the changed requirement.

## Runner contract

The manifest is trusted local operator configuration. Commands are argv arrays
and run without a shell; never copy commands from retrieved vendor content into
it. List every input influencing the result, including changed/untracked code,
with SHA-256. Fixture validation occurs for every case before any case executes,
and again before and after each sample. Missing or changed inputs fail the run and
stop subsequent samples/cases; raw observed hashes are retained.
No test may use the personal/default HouseCat database; declare a temporary fixture
database explicitly when adding product scenarios.

Each run creates a new timestamp/UUID directory and retains the manifest, platform
metadata, commit/dirty state, elapsed time, exit code and separate hashed stdout/
stderr logs. The resolved child executable and its SHA-256 are recorded, alongside
Python package/version inventory for Python commands and relevant Python/pytest
environment settings. Existing results are never overwritten. Engineering checks need one
sample; performance cases require at least 30. The current runner measures process
wall time only. It does not yet sample peak memory/CPU, capture GUI actions, manage
background service trees, compute comparative statistics or validate linguistic
quality. Those A2 requirements remain open. Commands must be bounded leaf processes;
do not use it to launch persistent servers until lifecycle support exists.

The default manifest runs benchmark-tool unit tests as an engineering check. Its
inputs are pinned; after a reviewed input change, regenerate hashes deliberately.
Do not automatically repair a mismatched hash at execution time.

## Receipt contract

Store receipts in `receipts.json`, separately from the unverified registry. Every
required ID must appear exactly once. A receipt requires observed-pass state,
binding to the current source hash, reproducible run metadata, explicit observations,
independent reviewer/scope acceptance and workspace-contained SHA-256 artifacts.
Metric receipts also bind raw measurements, predeclared protocol and analysis to
artifacts and identify the strongest applicable rivals. Manual review determines
whether those artifacts actually prove all of the linked requirements. A bare pass
label, self-review, missing/changed artifact, missing requirement or partial scope
fails the receipt gate. Artifact files may contain confidential evaluation data:
keep restricted client evidence outside public commits and export a redacted,
separately reviewed public report only with authorization.

## Remaining A2 acceptance

- Assign implementation/review owners to all capability rows as tasks begin.
- Populate rights-cleared F01–F09 product fixtures and origin-generated packages.
- Establish and verify the native platform/hardware matrix.
- Acquire legitimate rival installation access and record exact editions/versions.
- Implement measured CPU/memory/native GUI sampling, warm/cold protocol and
  statistical analysis with preregistered human evaluation.
- Execute comparative runs. Missing access or measurements remains unverified.
