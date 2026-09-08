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
