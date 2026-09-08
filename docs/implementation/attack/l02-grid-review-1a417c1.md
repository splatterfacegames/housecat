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
