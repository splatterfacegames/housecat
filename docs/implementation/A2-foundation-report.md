# A2 evidence foundation — partial implementation

Implemented the source-derived registry (123 capabilities, 55 scenarios, 18 metrics),
artifact-bound receipt validation and a local argv-based engineering runner. Reports
and target metadata remain separate from observed receipts; all 196 requirements
remain unverified. No rival or product acceptance is claimed.

Verification on 2026-09-06:

- Initial new-module tests failed before implementation.
- Self-review rejection test failed on the first implementation, then passed
  after requiring a distinct reviewer and operator.
- `python -m pytest tests/benchmarks -q`: 13 passed.
- The documented runner command completed the actual tooling checks, retained
  raw outputs/hashes in `benchmarks/results/current/20260906T085321Z-f5ddea6725b2/`,
  and reported `competitive_verdict: unverified`.
- Empty `benchmarks/receipts.json` is rejected with 196 missing requirements.

The validator proves receipt completeness and custody only, not the scientific
truth of claims inside files. Independent review of direct evidence remains
required by MATCH_PLAN. Positive unit fixtures are synthetic receipt-structure
tests and are not written into production receipts.

Remaining A2 work: complete capability-to-owner/task assignments, rights-cleared
F01–F09 product fixtures, native hardware/version acceptance, legitimate rival
installation trials, CPU/memory and GUI sampling, statistical analysis and powered
human evaluation. The process runner handles bounded leaf commands only; service
lifecycle/cancellation trees and full benchmark scheduling are not implemented.
The parent task must stay open.

## Review corrections, 2026-09-06

Resolved the foundation review findings: capabilities now use 123 durable explicit
identity mappings with hash-bound receipts; receipt custody is separate from the
currently unavailable competitive certification gate; runner inputs are rehashed
before/after each sample with drift stopping the run; the child executable hash,
Python inventory and relevant environment settings accompany observations. All 22
manifest inputs include the dependency pin, package initializer and identity map.

`python -m pytest tests/benchmarks -q`: 21 passed. The first retained full run
exposed a Windows filename-case assumption in the interpreter identity test; that
test now checks actual file identity. Both failed and successful runs are retained.
The successful manifest run is
`benchmarks/results/current/20260906T091320Z-facc7bde9b14/report.json`:
21 tests passed, engineering status passed, competitive verdict unverified.
Independent scoped review: `docs/implementation/A2-runner-review.md`.
