# L02 grid/recovery review at 1a417c1

Independent Astra source review rejects this version for integration. Worker
30 batch and 46 migration tests are useful but miss the following failures.

1. ProjectRepository::delete_project cascades operation_dispatches while
   retaining terminal operations. Schema9 admission then rejects the entire
   database on reopen because a known operation lacks both dispatch and legacy
   provenance. Required regression: actual terminal batch, project deletion,
   close all handles, reopen; include pending/legacy and unrelated-project cases.
2. Terminal undo verification skips binding to the original operation. Apply a
   grid, edit one target, obtain a conflicting undo with empty journal, then
   replace only that undo's outcome with Applied and an empty receipt. Generic
   receipt/history validation accepts empty/empty; acknowledgement succeeds and
   discovery reports Undone without an undo. Verify exact original linkage,
   receipt coverage and reversal before replay, acknowledgement or discovery.
3. Project-wide grid undo checks project/optional scope but omits each stored
   target file ID. Moving a target between files in the same project without an
   edit-revision change leaves discovery Ready and allows undo to mutate it.
   Bind every target's file identity in both discovery and mutation preflight.

Additional isolation regression requested: same-actor corrupt terminal history
from another project must not be decoded before authoritative project filtering
and block unrelated recovery. Corruption within the requested scope must still
fail explicitly.

Root authorized L02 corrections in existing owned files plus project_repo.rs:
delete operation rows referenced by the deleted project's dispatches inside the
same deletion transaction before the project cascade. Operation-change rows
cascade with operations; pending dispatches cascade with the project. Preserve
unrelated projects and historical legacy markers. Do not relax schema admission
or fabricate provenance. The worker owns the isolated migration Cargo target.

Correction commits, actual regression outcomes and independent re-review remain
required. Migration9 and this grid implementation are not integrated. Native
adapters and automatic session recovery are separate pending delivery work.

## Subsequent correction reviews

ea3a958 closed the original three issues but re-adjudicated historical rejected
undo outcomes against current original existence/state, and trusted corrupt
dispatch project scope over canonical request scope. c250d77 corrected both and
added known-kind canonical identity/checksum admission checks. Rejected outcomes
must remain immutable historical decisions; only their recognized shape/code,
canonical identity and absence of change history are checked on replay.

c250d77 still filtered acknowledged terminal operations by actor/kind/schema
before validating other ownership evidence. c66bea1 selects candidates through
operation, dispatch and canonical metadata and adds the seven-field tamper matrix;
it also replaces quadratic target file lookup with linear vectors. Those changes
passed source re-review, but c66bea1 is not accepted because:

- A completed acknowledged dispatch survives deletion of its terminal operation,
  but the FROM-operations scan plus unacknowledged-only dispatch query miss it.
  Discovery must validate all relevant supported dispatch/terminal pairs,
  including acknowledged ones, before filtering the returned unacknowledged list.
- Actor/kind/schema checks run before excluding intact foreign project scope.
  Same-actor metadata corruption in project B therefore blocks project A, even
  when both canonical and dispatch project IDs agree on B. Establish project
  relevance first; then validate relevant candidates without hiding contradictions.

L02 is adding both regression groups. All these findings are source-review
evidence, separate from worker test counts. Root has not merged schema9 or grid.
The next desktop wire contract is L02-04C at2e6a39e and may dispatch only after
independent core acceptance and integration.

## Final core acceptance: 608f91a

The preceding held states are historical. Independent review accepted 608f91a:
discovery validates acknowledged dispatch/terminal pairs as well as pending
records, and establishes authoritative project relevance before validating
foreign actor/kind/schema metadata. Relevant contradictions still fail closed.
Root integrated schema9 and the correction series through b370e0a.

Root full-core process58624 completed successfully: 700 passed, zero failed,
ignored or filtered; retained log core-schema9-integration.log under
B:\housecat\artifacts\attack. Root11024 subsequently completed the workspace
check and all three existing desktop batch regressions successfully. These
results establish integrated core and existing adapter compatibility, not native
grid UI delivery or application restart recovery.

L02-04C is now active. Its original lease panel literal "editor" was a contract
error: HousecatWorkspace.tsx and useNativeWorkspace.ts register
"housecat.workspace", which nativeWorkspace.ts uses as WORKSPACE_PANEL. The
adapter must guard that exact registered panel. Root corrected the packet and
notified its worker before adapter acceptance. Native acceptance must exercise
an actual owner success and post-transfer rejection with product registration;
a helper-only test cannot establish this boundary.