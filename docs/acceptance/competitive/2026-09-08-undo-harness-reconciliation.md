# Undo acceptance harness reconciliation — 2026-09-08

The historical `tests/acceptance/competitive/undo.test.ts` at base
`2c112545436b68259cb3066448107d9dd041e12b` has Git blob
`795d90c7f283d1c1f79ee49bc6174e4c4a656940` and SHA-256
`cbb52970167aab5099cd7f08d8648a586ea4ac3a4827c111de62b465e9439270`.
Its failed run remains historical evidence; this change does not remove logs or
reinterpret that run as a pass.

The exact-restoration oracle remains: donor A stays unchanged; B's `Original B`
and `reviewed` status and C's `Original C` and `translated` status return after
overwrite and undo. The revised fixture also checks notes, metadata, voice,
staging, selection and monotonic revisions. Revision and mutation attribution
advance with committed operations; undo does not rewind concurrency tokens.

The old harness intercepted `segmentApi.updateTarget`, while propagation and
undo now use `batchEditApi.applySegmentBatch` / `undoSegmentBatch`. Its mock
persistence therefore never observed the actual boundary. Its second oracle
expected C to succeed after B failed. ATTACK_PLAN's shared mutation contract and
L02-01's dispatched L02-02 atomic policy require whole-batch failure instead.
The replacement checks zero published rows for conflict and explicit rejection,
including while a response is pending, and preserves a newer B edit plus C's
propagated state when undo conflicts. Each undo identifies exactly one original
operation; concurrent/repeated undo cannot dispatch a second operation.

The tests invoke the real store actions with independently prepared before/after
receipts at the batch API boundary. They assert exact requests, store and filtered
store outputs, untouched donor/selection, revision bases, and absence of per-row
writes. They do not implement a second persistence engine or derive receipts
from requested patches. A registered live native binding provider supplies all
five snake-case fields as the explicit second API argument, including a changed
generation for a subsequent undo. These expectations intentionally require the
E caller integration; the unbound base route must not be accepted by weakening
the assertions.

Source preparation only: `git diff --check` is the local check. Root must run the
focused acceptance suite after E integration; npm/typecheck were not run in this
worker under the shared build lease. These tests cover frontend request and
receipt handling. Core transaction durability is checked independently; this
document claims neither database/restart execution nor native competitive
acceptance.

The integrated E/F1 run at `e38c949bbf6cbfc32614541fc907ec4489756615`
reported six passes and six failures in
`B:\housecat\artifacts\attack\ownership-recovery-acceptance.log` (SHA-256
`27ac7118e600ce53c6b908498f8f012fa99501619554ae98cbbd775bb4c21663`).
The pre-correction undo blob was `82ea1867dbc8773d9ccaa85250035610ec165ee3`;
the batch-review blob was `834645bba8631213188106537d20382cc9269fe2`.
Source inspection traced the undo failure to the final repeated call after
successful restoration: the API rejects `No propagation to undo` once its record
has cleared. The harness now asserts that exact rejection and still checks one
dispatched undo and unchanged restored rows. The five batch-review failures
occurred before their intended dispatch because their fixture omitted E's native
binding provider. Their corrected setup registers/releases a live provider and
isolates project identities, store state, timers and mocks between cases.

All eight batch-review scenarios remain, with explicit second-argument binding
checks. Reopened-session retries compare the whole request against a cloned
pre-retry snapshot while requiring the new native session/generation. The empty
donor retry no longer swallows exceptions. Late-response isolation, uncertain
handoff blocking and unloaded-row replay assertions remain. No product edits or
historical log changes were made. This follow-up is source-checked with
`git diff --check`; execution awaits root's shared test lease and combined rerun.
