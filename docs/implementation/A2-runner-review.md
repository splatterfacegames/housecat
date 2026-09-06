# A2 runner and receipt follow-up review

Review date: 2026-09-06

## Verdict and scope

No blocking defect found in the reviewed partial foundation. This does not accept
A2 as complete or certify any competitive requirement. Reviewed
`scripts/run_match_benchmarks.py`, `scripts/match_evidence.py`,
`tests/benchmarks/test_runner.py` and `tests/benchmarks/test_certification.py`.
Durable identity generation and migration are being reviewed separately; this
review covers only the receipt binding to the identity hash supplied by the ledger.

## Prior findings addressed

- Certification now fails closed. `certification_problems` always adds the
  unavailable-engine problem, even when structural custody validation succeeds.
  `is_certified` and the receipt CLI use that decision. The synthetic complete
  receipt test no longer demonstrates a route to competitive certification.
- Every sample records actual input hashes immediately before and after execution.
  A mismatch before execution prevents the command from running; a mismatch
  afterward fails the run and stops subsequent samples and cases. Tests exercise
  both mutation during a sample and an earlier case changing a later case's input.
- Child provenance now includes the resolved executable and SHA-256, Python
  version/package inventory for recognized Python executables, and relevant
  Python/pytest environment values. Execution uses the resolved executable that
  was inspected. This addresses the earlier absence of child provenance.
- Structural custody still rejects missing/duplicate requirements, stale source
  or capability identity bindings, self-review, incomplete observations, changed
  artifact bytes, workspace escapes and comparative artifact references not
  attached with a verified hash. Scientific validity remains explicitly separate.

## Validation

Executed from the isolated worktree with automatic third-party pytest plugin
loading disabled:

```powershell
$env:PYTEST_DISABLE_PLUGIN_AUTOLOAD='1'
python -m pytest tests/benchmarks/test_runner.py tests/benchmarks/test_certification.py -q
```

Result: **16 passed in 6.19 seconds**. Runner commands and generated receipt files
use pytest temporary directories. No product application, default database or
personal database was opened. The interpreter was
`C:\Program Files\Python311\python.exe`; no dependencies were installed or changed.

After the final manifest refresh, independently loaded its JSON and called
`validate_manifest` against the worktree. All **22 fixture hashes** matched,
including the requirements file, package initializer and identity map. The focused
test run above includes the regression that changes a receipt's capability
identity hash and requires an identity-binding error.

## Limits of this approval

The final default manifest's declared input hashes were validated. The
coordinating agent is executing the default manifest separately; this review does
not claim independent inspection of that new retained run.

Input hashing observes the boundaries of each sample; it is not an immutable
snapshot and cannot detect bytes changed and restored entirely during a sample.
The executable/inventory is captured once per case, not continuously, and Python
inventory probing does not reproduce command-specific interpreter flags. These
are limits for future stronger provenance, not claims of statistical certification.
The existing bounded-leaf-process restriction, missing resource/GUI measurement,
comparison/statistical engine and full-scope acceptance audit remain in force.
