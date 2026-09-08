# L02-04F2 restart recovery UI and store proposal

Status: **proposal for coordinator review; not frozen for implementation**.

Source reference: `integration/attack-plan` at `985e1ed`. This proposal follows
`ATTACK_PLAN.md` sections 1-3,
`docs/implementation/attack/packets/L02-04E.md`,
`docs/implementation/attack/packets/L02-04F1.md`, and
`docs/implementation/attack/l02-grid-restart-contract.md`. It does not change
the accepted core, wire, actor, operation, receipt, ownership, or schema
contracts.

## Outcome and boundary

When a native window becomes the current owner of `housecat.workspace`, it must
finish durable batch recovery before HouseCat grants editor write or save
authority. Recovery discovers the exact ledger state, resumes only persisted
known pending requests by operation ID, validates every response, reloads
committed rows, publishes the core-selected latest propagation and its exact
receipt, and then explicitly acknowledges each reconciled terminal dispatch.
The sole fallback for an older retained local request absent from discovery is
an exact replay through its original governed endpoint so the core can prove
canonical identity. A failed, malformed, corrupt, or unsupported result keeps
editing closed and presents a persistent recovery action.

Endpoint availability alone is not this outcome. The current F1 commands and
TypeScript methods are necessary inputs; F2 must join them to the native owner
lifecycle, store reconciliation, retained undo, and visible retry/upgrade UI.

No new database object, operation kind, actor, request body, receipt, ownership
registry, or target authority is needed. In particular, TypeScript must never
rebuild a canonical request from current segments or submit the actor-bearing
request returned by discovery as a mutation request.

## Current source and exact seams

The following source is already present at the reference commit:

- `crates/housecat-core/src/services/batch_edit.rs` validates the complete
  relevant ledger in one discovery read transaction. It returns unacknowledged
  dispatches in repository `(created_at, operation_id)` order. Known pending
  requests can be resumed only through the direct/grid/undo schema-1 whitelist.
  Acknowledgement strictly verifies a completed dispatch and preserves the
  first `acknowledged_at`. `discover_latest_propagation` selects the newest
  applied direct or grid operation by terminal commit order and reports
  `Ready`, `Conflicted`, or `Undone` from current rows and exact history.
- `src-tauri/src/commands/batch_edit.rs` exposes the F1
  `resume_batch_operation` and `acknowledge_batch_operation` commands. Each
  accepts only `{operation_id, project_id}`, injects `desktop:local`, and holds
  the actual injected `WebviewWindow` ownership lease for
  `housecat.workspace` throughout the blocking core call. Read-only
  `discover_batch_recovery` remains project-scoped and actor-injected but has
  no ownership binding.
- `src/lib/batchEditApi.ts` exposes the governed direct, grid, and undo
  endpoints plus `discoverBatchRecovery`, `resumeBatchOperation`, and
  `acknowledgeBatchOperation`. Every mutation/recovery mutation requires a
  validated explicit native binding. Discovery has no acknowledgement side
  effect.
- `src/types/batchOperation.ts` already has the complete discovery, resume, and
  acknowledgement wire types. The recovery request variants intentionally
  retain descriptive `actor_id`; the two mutation request interfaces exclude
  it with `actor_id?: never`.
- `src/stores/editorStore.ts` already has strict batch response and snapshot
  validators, mutation barriers, project/session/selection publication guards,
  and exact undo validation. Both `PropagationResult` and
  `GridPropagationResult` now retain the original `BatchEditReceipt` and
  `changedTargetIdentities`. `settleEditorWrites` blocks native handoff for
  unresolved in-memory propagation/grid/undo results. There is no restart
  recovery action or recovery authority state yet.
- The three local pending records deliberately survive
  `clearSelectionOwnership` and native hydration. That retention preserves an
  exact uncertain retry, but F2 must explicitly reconcile a matching retained
  record or it continues to block writes, Undo, and `settleEditorWrites` after
  recovery reports ready.
- `src/lib/nativeWorkspace.ts` creates the only editor authority and native
  binding provider. Initial hydration finishes before `acknowledgeReady`, and
  the provider currently becomes available only when `connected()` is true.
  `connected()` currently has no recovery condition. Ownership gain triggers
  hydration; binding changes, project transitions, disposal, and retry already
  have explicit invalidation paths.
- `src/hooks/useNativeWorkspace.ts` owns runtime lifetime and retry plumbing.
  `src/App.tsx` freezes the document while the native workspace is not ready or
  is busy and already provides an accessible persistent native error/retry
  surface.
- The native probe at `985e1ed` produced one atomic two-group grid operation
  (`2b957c1b-053a-4948-91dc-51bba94ab474`) with both targets at revision 1.
  `artifacts/attack/native-ownership-4a8cd5c/after-grid-dom.json` and the probe
  database retain that evidence. The toast expired before follow-up, and source
  inspection shows that `SegmentGrid.tsx` and `PropagationDialog.tsx` expose
  Undo only through toast callbacks. The artifact named `after-undo-dom` is a
  failed attempt and is not undo evidence. F2 therefore needs a persistent
  discoverable undo route in addition to restart recovery.

These are the minimum cross-owner seams:

1. L02 adds a store recovery action and view state in
   `src/stores/editorStore.ts`, with focused tests in its existing test file.
2. L11 invokes that action from the accepted native owner lifecycle in
   `src/lib/nativeWorkspace.ts`, extends its tests, and presents the recovery
   state through `src/hooks/useNativeWorkspace.ts`, `src/App.tsx`, and a small
   dedicated recovery status component and test if that keeps App focused.
   Persistent propagation Undo is the separate frozen L11-05 slice at
   `e16873e`; F2 consumes its `src/lib/propagationUndo.ts` helper/control and
   must not edit its owned files concurrently. Root owns the matching palette
   registration.
3. L00 freezes the F2 packet and integrates the two owners. No command,
   manifest, schema, core, or shared wire-type edit is expected.

## Store contract

Add one exported action to `EditorState`:

```ts
recoverBatchOperations(
  projectId: string,
  binding: NativeWindowHostBinding,
  current: () => boolean,
): Promise<void>;
```

The native runtime supplies the binding from the accepted
`WindowHostSession.identity`; project state, route parameters, discovery data,
and renderer-owned panel lists cannot construct it. `current()` is a
continuation guard, not authorization. Native authorization remains the F1
`with_owned_panel` lease on each resume and acknowledgement call.

Add an explicit store-owned recovery view model with these states:

```ts
type BatchRecoveryPhase =
  | { phase: 'idle' }
  | { phase: 'recovering'; projectId: string; projectSessionToken: number }
  | {
      phase: 'blocked';
      projectId: string;
      projectSessionToken: number;
      reason: 'unavailable' | 'malformed' | 'unsupported' | 'reconciliation';
      message: string;
      operation?: { operationId: string; kind: string; requestSchema: number };
    }
  | {
      phase: 'ready';
      projectId: string;
      projectSessionToken: number;
      notices: RecoveredBatchNotice[];
    };
```

`RecoveredBatchNotice` is a UI delivery summary keyed by the durable operation
ID. It records the known request kind and the validated terminal variant
(`applied`, `conflict`, or `rejected`), the exact conflict IDs or rejection
code/message, the applied changed/total counts, and the exact acknowledgement
timestamp only when the adapter returned and validated it. The timestamp is
never generated locally. These notices are session UI state; they are not a
second durable delivery ledger.

Add a separate `RecoveredPropagationResult` to the internal
`UndoablePropagation` union rather than widening `SegmentIdentity.fileId` or
forcing recovered history into the direct or grid interaction result shapes:

```ts
interface RecoveredPropagationResult {
  recovered: true;
  kind: 'direct' | 'grid';
  projectId: string;
  scopeFileId: string | null;
  operationId: string;
  donorIdentities: RecoveredSegmentIdentity[];
  targetIdentities: SegmentIdentity[];
  changedTargetIdentities: SegmentIdentity[];
  receipt: BatchEditReceipt;
  count: number;
  operationToken: string;
  projectSessionToken: number;
  undoOperationId?: string;
}
```

The core permits a missing `file_id` for a legacy direct donor and for a
missing/deleted legacy direct target. A donor is not an undo target, so a
missing donor file does not by itself prevent `Ready`. A recovered
`latest_propagation` may become undoable only when `undo_state` is `Ready` and
every target has a non-null file ID. That preserves the existing non-null
composite `SegmentIdentity` contract. The result stores the exact recovered
receipt, including no-op entries, and derives `changedTargetIdentities` by
zipping receipt order to target order and selecting only `changed=true`.
`count` is that changed subset length. The existing exact undo validator then
uses the retained original receipt to verify the complete reversal.

The local `operationToken` is only a session/continuation token used to reject a
stale button. It must include a monotonic recovery attempt component and must
never replace or be exposed as the durable `operationId`.

`clearSelectionOwnership(false)` clears recovery notices/state and recovered
`lastPropagation` on project teardown. File selection keeps a project-wide
recovered record under the existing `preservePropagation` behavior.
`settleEditorWrites` returns false while recovery is `recovering` or `blocked`.
This retains the current contract that an unresolved durable result prevents
graceful handoff/close; changing that policy requires a separate coordinator
decision.

## Strict runtime validation

Treat all values returned by Tauri as `unknown`. Validate the entire discovery
object before the first resume, acknowledgement, row publication, pending-state
change, or undo publication. A malformed value is an uncertain recovery
failure, never a zero-write rejection and never acknowledgeable.

Use the existing `exactRecord`, canonical nested-value comparison, snapshot,
note, match, and voice validators. Add recovery-specific validators with these
rules:

1. Every object has exactly the serde keys for its selected variant. Arrays
   are arrays; all UUID fields are canonical UUID strings; request revisions
   are signed safe integers so the JavaScript boundary preserves their exact
   Rust `i64` value; and `request_schema` values are positive safe integers.
   Reject duplicate unacknowledged operation IDs.
2. Every pending/completed outer `operation_id` equals its nested request
   operation ID. Every known nested request has `actor_id ===
   'desktop:local'` and `project_id ===` the captured project. Outer request
   kind and exact serde request shape must agree. Direct intent is exactly
   `kind: 'propagation'`, and direct patches follow the exact serialized
   schema. Grid groups and targets follow their exact ordered serde shapes.
   Undo has only operation, actor, project, and original operation ID.

   Do not re-adjudicate request business validity here. The core stages the
   canonical dispatch before validating it, so empty direct batches, negative
   direct/grid revisions, empty grids/groups, duplicate grid donors/targets,
   and an undo naming itself can legitimately be Pending or Completed with a
   verified `Rejected` outcome. The frontend must resume a known Pending record
   by exact ID and preserve a Completed rejection; treating such a request as
   malformed would permanently lock a valid project.
3. A completed outcome has one exact variant and the same operation ID.
   `conflict.entity_ids` is an array of unique IDs. `rejected` contains only
   string `code` and `message`. Applied direct receipts use the existing exact
   direct validator. Applied grid receipts align one-for-one and in order with
   flattened request targets. Only an `Applied` outcome imposes successful
   business invariants: nonnegative request/snapshot revisions, nonempty and
   unique grid groups/targets, expected target ordering, each before revision
   equal to the request revision, each before target empty, each after status
   `draft`, stable snapshot fields equal, and valid changed/revision semantics.
   Recovery does not reload a donor target to bless historical receipt text.
   `Conflict` and core-verified `Rejected` outcomes retain the canonical request
   even when it violates those successful-operation rules. Applied undo
   receipts require unique, changed-only, structurally valid reversal entries;
   the core has already verified their original journal in the discovery
   transaction. One branch is deliberately stricter: an absent-retained exact
   replay returning `Rejected { code: 'operation_id_reused', ... }` is proof of
   canonical identity mismatch, not a reconciled historical rejection. It must
   block, preserve the pending record, and remain unacknowledged.
4. `Unsupported` has exactly state, operation ID, kind, and request schema. It
   is never structurally decoded as a known request, resumed, acknowledged, or
   hidden.
5. `latest_propagation` has exact keys, the captured project, a direct/grid
   kind, exact nullable scope, exact recovered identities, and a strict
   receipt. Targets and receipt changes have equal length and identical IDs in
   order. Target IDs are unique. Every identity has the captured project.
   `Ready` requires all target file IDs. `Conflicted.entity_ids` is unique and
   limited to reported target IDs. `Undone.undo_operation_id` differs from the
   propagation ID. Do not require a donor file for legacy direct history.
6. The final acknowledgement response has exactly `operation_id` and
   `acknowledged_at`, repeats the requested operation ID, and supplies a
   nonempty timestamp string. Store only the returned timestamp.

Validation is atomic for each frontend publication: first validate the full
initial discovery snapshot. If any `Unsupported` record is present, publish one
blocked upgrade state and perform zero resume/acknowledgement calls from that
snapshot. This avoids advancing known records around an operation whose effects
this version cannot interpret. Corrupt/malformed discovery follows the same
zero-mutation rule. Discovery, committed-row reads, resume, and acknowledgement
remain separate core/API transactions; F2 must not describe their sequence as a
cross-endpoint database snapshot or transaction.

The existing `tests/fixtures/grid-batch-wire.json` is useful for API variant
forwarding, but its illustrative latest-propagation target/receipt counts are
not a valid strict store publication fixture. F2 tests need a separate valid
recovery fixture derived from actual core output.

Add an actor-free canonical comparison for a retained local request. Do not
compare incidental JavaScript object shape. Normalize direct requests to the
Rust schema-1 public shape, including `FieldChange::Keep` defaults and the
serialized `append_note` representation, and then remove only `actor_id` from
the discovered request. Grid and undo use their exact ordered public
projections with only `actor_id` removed. A local pending record matches only
when operation ID, operation kind, and the complete normalized actor-free
request are equal. The same ID with different canonical content is an
uncertain mismatch that blocks recovery and is never cleared.

## Recovery ordering

For one captured project session and accepted owner:

1. Increment the recovery attempt token, set the store phase to `recovering`,
   and clear any stale project recovery publication. Capture
   `projectSessionToken`, project ID, host object, session ID, window ID, and
   generation. Every await must recheck the attempt, `current()`, project ID,
   project session token, and recovery phase before publishing or starting the
   next IPC.
2. Wait for `awaitProjectMutations(projectId)`. Recovery normally starts after
   process restart with no JavaScript tails, but this also makes ownership
   reacquisition safe in the same renderer.
3. Call `discoverBatchRecovery(projectId)` only after the native host has
   accepted current ownership. Strictly validate the complete response. Abort
   before mutations if it is malformed, corrupt, or contains `Unsupported`.
4. After the mutation barrier, snapshot each retained local pending direct,
   grid, and undo record. A candidate must already be in the uncertain state,
   belong to the captured project, contain the exact dispatched operation ID,
   and contain its retained canonical request; grid therefore cannot have a
   null request. If discovery contains that ID, require its kind and actor-free
   canonical request to match. If discovery omits it, retain it for the exact
   replay in step 6. A queued/in-flight, foreign, malformed, replaced, or
   mismatching record is preserved and blocks this recovery attempt; recovery
   never performs a blanket pending-state reset.
5. Visit known unacknowledged records in the returned oldest-first order. For
   `Pending`, call `resumeBatchOperation({operation_id, project_id}, binding)`.
   Pass no actor or replacement request. Validate the returned outcome against
   the already validated recovered request. For `Completed`, use its already
   validated stored outcome without calling resume. Keep terminal summaries in
   attempt-local memory; do not paste any receipt snapshot into loaded rows.
6. A captured current-project uncertain local record may be absent from both
   `unacknowledged` and `latest_propagation` because an earlier acknowledgement
   committed before its response was lost, or because it is older than the
   reported latest propagation. Absence is not zero-write evidence, and F1's
   ID-only response cannot prove the stored request equals the retained one.
   Replay the exact immutable actor-free retained request, unchanged and with
   the same operation ID, through its original governed `applySegmentBatch`,
   `applyGridPropagation`, or `undoSegmentBatch` endpoint with a freshly
   rechecked accepted binding. Do not reconstruct it, mint an ID, or use an
   actor from discovery. The core's canonical request-identity check now proves
   the retained request names that durable dispatch before returning its stored
   terminal outcome. A missing, malformed, or identity-mismatch result blocks
   and preserves the local record. In particular,
   `Rejected { code: 'operation_id_reused', ... }` from this fallback is the
   identity-mismatch sentinel: do not feed it through ordinary durable-Rejected
   reconciliation, clear the pending slot, or acknowledge it. This exception
   applies only to a retained local request absent from discovery; every newly
   discovered `Pending` record continues to use F1 ID-only resume in step 5.
7. After every known record has a validated terminal outcome, perform one
   authoritative committed-row refresh for the captured current file/project
   selection while edit/save authority is still closed. Reject rows belonging
   to another project/file. Recovery starts from a clean hydrated editor, so a
   dirty draft or changed selection at this point invalidates the attempt rather
   than being overwritten.
8. Clear a retained local pending slot only after its exact captured operation
   has a verified terminal response and the authoritative row refresh has
   completed. Re-read the slot and require the same object identity, operation
   ID, kind, project, uncertain state, and normalized canonical request before
   clearing it. Apply this independently to direct, grid, and undo. A stale
   continuation cannot clear a replacement operation, and foreign, malformed,
   unsupported, queued, or in-flight state remains preserved and blocking.
9. Call discovery again and strictly validate it. This verification snapshot is
   the authority for `latest_propagation` after any newly completed pending
   operation. Verify that each operation processed in this pass is now the same
   completed request/outcome unless it was already acknowledged by a previous
   uncertain acknowledgement attempt. Any still-pending or changed processed
   record blocks the pass.
10. Compare the verification snapshot's complete `latest_propagation` with the
    latest snapshot used to choose the preceding row refresh. If it differs,
    repeat the authoritative committed-row refresh and discovery validation
    before publishing an undo record. This includes changes from an external
    actor that turn `Ready` into `Conflicted`, a newly committed propagation, or
    a newly completed undo. Historical receipts remain evidence only and never
    overwrite refreshed rows.
11. Explicitly acknowledge only the known terminal dispatches actually
    validated and reconciled in this pass, in oldest-first order. Recheck the
    captured owner before every call. The absent-but-resumed local operation may
    receive an idempotent acknowledgement, but absence alone never authorizes
    one. Validate and retain the exact returned acknowledgement timestamp.
    Discovery itself, row refresh, notice dismissal, and undo publication never
    imply acknowledgement. A record newly seen in a later discovery is never
    covered by an earlier acknowledgement loop.
12. Run a final discovery and strict validation after acknowledgements. `ready`
    requires **zero unacknowledged records of any kind**, not merely absence of
    records already processed by this attempt. If a new supported pending or
    completed record appears, start another complete processing/reconciliation/
    acknowledgement pass. If `latest_propagation` differs from the snapshot
    paired with the last committed-row refresh, repeat refresh and validation.
    If an unsupported record appears, block without resuming or acknowledging
    any record from that snapshot.
13. Bound convergence to three complete passes for one recovery epoch. If new
    unacknowledged work or a changing latest propagation prevents convergence,
    publish a retryable blocked state and keep edit/save authority closed. Do
    not acknowledge an undiscovered or unreconciled record. Only a pass whose
    final discovery has an empty `unacknowledged` array and a latest propagation
    equal to the one validated after its last row refresh may publish terminal
    notices, derive `lastPropagation`, set recovery `ready`, and open authority.

The convergence checks reduce a race to a visible retry instead of silently
opening the editor. They do not make the separate endpoints atomic. Existing
core expected revisions, immutable request identity, dispatch completion CAS,
and acknowledgement CAS remain the protection when an external adapter writes
between calls.

Implement step 7 as a recovery-only helper beside
`reconcileCommittedSegments`, not by pasting receipt snapshots and not by
blindly calling the current `reconcileProjectSegments`: that public helper
always loads the whole project even when a file is selected and is deliberately
draft-preserving. The recovery helper reads the captured current file when one
is selected and the project otherwise, validates every returned composite
identity, requires the selection and clean draft to remain unchanged, and then
publishes that authoritative list atomically.

If an acknowledgement commits but its response is lost or malformed, the store
remains blocked for that attempt. On retry, discovery may legitimately omit the
now-acknowledged record; the retained session notice stays keyed by operation
ID, and the final latest-propagation snapshot remains the durable undo source.
Acknowledgement means that a verified terminal result reached and was
reconciled by the store. It is separate from a user dismissing a notice and does
not delete history or disable exact undo.

## Native lifecycle ordering

Extend `NativeWorkspaceDomain` in `src/lib/nativeWorkspace.ts` with the recovery
method above and implement it in `createStoreNativeWorkspaceDomain` by calling
the editor store. Add a `recovered` epoch to `createNativeWorkspace`; do not add
another ownership registry.

Split the current readiness predicates conceptually:

- accepted owner: the same live `boundHost`, hydrated committed selection,
  coordinator ready, current `housecat.workspace` ownership, no pending host
  transfer, no close, and no project transition;
- writable owner: accepted owner plus successful recovery for the captured
  host/project/project-session epoch.

The registered native binding provider may return the exact accepted-owner
identity during the recovery phase so resume/acknowledgement can run. Normal
editor actions still see `canEdit=false` and `canSave=false` until `recovered`
is true. After recovery, the existing handoff behavior remains: new edits stop
while the host is busy, while the recovered owner may still save/flush an
existing draft before release.

Initial owner sequence:

1. Bind host and start the editor session.
2. Hydrate committed project/file/selection data with no edit authority.
3. Render the frozen workspace and call `coordinator.acknowledgeReady()` so the
   native plugin records the real current owner.
4. Derive `NativeWindowHostBinding` directly from that same host identity and
   call domain recovery with a guard that includes host object, project,
   project-session token, session/window/generation, live panel ownership,
   recovery epoch, and disposal/close/transition state.
5. Publish ready/writable only after recovery succeeds.

Binding replacement, project transition, ownership loss, retry bootstrap, and
disposal increment the recovery epoch and clear `recovered`. A continuation
whose guard fails performs no later resume/ack call and publishes no row,
notice, error, or undo record into the replacement session. If a native resume
already holds its lease, transfer waits for it; when it returns, the old
frontend continuation is stale and leaves the completed dispatch
unacknowledged for the new owner to discover.

Ownership gain after a transfer must run hydration and then recovery before
writes. Do not rely on the existing App effect firing again for an unchanged
host object; the ownership-gain continuation in `nativeWorkspace.ts` should
start the coalesced recovery after hydration. Only one recovery promise may run
per epoch. Double Retry returns the same promise and starts no duplicate resume
or acknowledgement.

A non-owner cannot mutate regardless of recovery state. Presentation may keep a
fully hydrated non-owner shell readable, but any window that gains
`housecat.workspace` must enter the recovery gate before it becomes writable.
This distinction avoids treating renderer visibility as native authority.

## UI behavior

Use a state-driven, persistent recovery surface rather than a one-shot success
toast. Render it from `App.tsx` alongside the existing native connection banner
so it remains reachable while the document is inert.

- `recovering`: `role="status"`, message “Recovering unfinished batch
  operations…”, no mutation controls, and the workspace remains frozen.
- retryable failure (`unavailable`, `malformed`, or `reconciliation`):
  `role="alert"`, state that the result was not confirmed and editing remains
  locked, and offer **Retry recovery**. Do not report failure, zero writes, or
  success when the transport/result is uncertain.
- `unsupported`: persistent `role="alert"` with operation ID, kind, and schema,
  state that a compatible HouseCat version is required, and offer retry after
  upgrade. There is no Dismiss-and-edit, Skip, Resume, or Acknowledge action.
- `ready`: unfreeze the workspace and show a dismissible session summary of
  recovered terminal operations. Applied notices use receipt counts;
  conflict/rejection notices retain their exact classification. Dismissing the
  summary does not call acknowledgement because acknowledgement already belongs
  to successful store reconciliation.
- latest `Ready` propagation: show a persistent **Undo recovered propagation**
  action bound to the exact recovered object, durable operation ID, project
  session, recovery token, and current native authority. It calls the existing
  `undoLastPropagation(expected)` path. `Conflicted` shows the affected IDs and
  no enabled Undo. `Undone` states that the undo already completed and exposes
  no Undo.

Undo must also remain discoverable after this recovery summary or an ordinary
propagation toast is dismissed. The frozen L11-05 **Undo last propagation**
control and root-owned palette registration provide those routes. F2 makes
`RecoveredPropagationResult` satisfy that helper's exact candidate contract and
adds compatibility tests after L11-05 integration. Both routes read the store
again at invocation, capture that exact record, require its
project/session/scope and current native authority, and call
`undoLastPropagation(captured)`. They disable while recovery, another aggregate
operation, or an undo is queued/in flight. An uncertain `pendingUndoOperation`
instead exposes **Retry propagation undo** for its exact retained propagation
and original undo operation ID, including when a newer disjoint propagation is
now `lastPropagation`. A stale rendered control may not fall through to that
newer record. Successful undo removes the matching record through the existing
store path; conflict, rejection, or uncertainty keeps the applicable retained
record and presents the established non-destructive result.

Retry is disabled while its coalesced attempt is active. A late resolve/reject
after project replacement, same-project reopen, ownership transfer, component
unmount, or runtime disposal produces no success/error notice for the new
context. Native connection errors and recovery errors should remain distinct in
the view model even if App uses the same visual container.

## Required verification

### Editor store tests

- Strict-table tests reject unknown/missing keys, wrong discriminants,
  non-local actors, foreign projects, mismatched operation IDs, unsafe
  numeric precision/schema values, malformed nested snapshots, partial applied
  receipts, reordered applied targets, invalid latest target/receipt alignment,
  `Ready` with a null target file, and malformed acknowledgement responses.
  Each case proves zero resume, acknowledgement, row, notice, and undo
  publication.
- Real core-derived fixtures cover Pending and Completed `Rejected` direct
  requests for empty batches and negative revisions, and grid requests for
  empty grids/groups, duplicate donors/targets, and negative revisions. The
  store accepts their canonical serde shape, resumes only the exact pending ID,
  preserves the verified rejection unchanged, reconciles, and acknowledges the
  terminal dispatch. These cases are not classified as malformed.
- Pending direct, grid, and undo fixtures call resume with exactly
  `{operation_id, project_id}` and the supplied native binding. No recovered
  actor or canonical request body reaches a mutation call.
- Completed records do not call resume. All known records are processed in
  discovery order. Row refresh settles before the first acknowledgement, and
  acknowledgement uses exact IDs in that order.
- Applied, conflict, and rejected outcomes receive the correct notice without
  speculative row changes. A historical applied receipt never rewinds a newer
  refreshed row, revision, current draft, selection, or newer core-selected
  latest propagation.
- A recovered latest direct and grid propagation retains the complete receipt,
  no-op targets, changed target subset, nullable donor identity, scope, and
  session ownership. Exact undo uses a new undo operation ID while naming the
  recovered original ID, and validates the reversal against that retained
  receipt. `Conflicted` and `Undone` never enable undo.
- Lost resume response leaves the dispatch unacknowledged and the gate blocked;
  retry discovers/completes the same ID. Lost acknowledgement response retries
  through discovery and accepts the dispatch's disappearance without inventing
  a timestamp.
- Same-renderer lost-response fixtures retain each of
  `pendingPropagationOperation`, `pendingGridPropagationOperation`, and
  `pendingUndoOperation`. Recovery matches the exact ID and normalized
  actor-free request, obtains terminal evidence, refreshes authoritative rows,
  and only then clears that same retained slot. ID/content mismatch, foreign
  project, malformed state, queued/in-flight state, and a replacement installed
  during an await remain intact and keep the gate blocked.
- An already acknowledged older retained local operation absent from both
  discovery and `latest_propagation` replays its exact immutable request and
  operation ID through the matching governed direct/grid/undo endpoint. Its
  stored terminal response is accepted only after the core identity check and
  rows are refreshed before the slot clears; absence alone causes no clear and
  no success claim. A retained request with the same ID but a different donor,
  scope, target, patch, or original undo ID receives the core identity-mismatch
  rejection with exact code `operation_id_reused`, remains pending, keeps
  recovery blocked, and is not acknowledged or published as an ordinary
  durable rejection. The test also proves this fallback makes no F1 ID-only
  resume call.
- Unsupported and corrupt discovery block edit/save and make zero resume/ack
  calls. `settleEditorWrites` refuses handoff while recovery is active or
  blocked.
- Project replacement, A-to-B-to-A reopen, selection replacement, owner loss,
  and disposal at each await suppress stale publications and later IPC.
- A deterministic dispatch inserted after acknowledgement but before final
  discovery starts a second complete pass. New work in all three allowed passes
  leaves the newest record unacknowledged and recovery blocked. A
  `latest_propagation` change after row refresh forces another row refresh and
  verification; continued changes exhaust the bound without publishing older
  rows or Undo. An external actor that wins a core CAS is reported through the
  verified conflict/completed result, with no speculative frontend write.

### Native lifecycle and UI tests

- Assert the order hydrate -> native ownership acceptance -> recovery -> ready,
  with `canEdit` and `canSave` false throughout recovery and a binding derived
  from the accepted host identity available only to the recovery call.
- Ownership gain hydrates and recovers before writes. Ownership loss or a busy
  transfer invalidates the attempt. A late old-owner result neither unlocks nor
  publishes into the new owner.
- Initial retry, recovery retry, and double-click retry are coalesced; an older
  attempt cannot unlock a newer epoch. Failed recovery prevents graceful
  transfer/close under the current contract.
- Component tests invoke the real Retry and Undo buttons and cover all status
  variants, exact operation/session guards, unsupported no-skip behavior,
  uncertain wording, unmount/project-reopen suppression, and accessible
  focus/inert behavior.
- Dismiss the ordinary propagation toast and the recovery summary, then invoke
  Undo through the integrated L11-05 control and root palette action. Each must
  send an undo for the exact visible original operation, while a stale control
  captured before a newer propagation performs zero dispatch. An uncertain
  older undo remains retryable with its retained undo ID even when a newer
  disjoint propagation exists; queued/in-flight duplicates remain disabled.

### Integrated native restart acceptance

Use an isolated file-backed migrated database and actual native windows. Close
all database handles before each process reopen.

1. Stop after exact dispatch staging, reopen, accept one real workspace owner,
   resume the same direct/grid/undo ID, reconcile, acknowledge, and verify one
   terminal operation and no duplicate changes.
2. Drop an applied response and separately an acknowledgement response, reopen,
   recover the stored receipt, preserve the first acknowledgement timestamp,
   and verify committed rows.
3. Recover a normal acknowledged propagation after another restart and perform
   exact undo from the retained receipt; compare every editable field and
   monotonic revision.
4. Seed an unsupported operation and corruption cases; editing remains closed
   and no resume/ack mutation occurs.
5. Transfer ownership before and during resume, try a stale/foreign window and
   generation, replace the project, and reopen the same project session. The
   plugin denies invalid mutation or serializes transfer behind the lease, and
   stale frontend continuations publish nothing.

Frontend mocks and desktop helper tests support this evidence but do not prove
process restart or two-window ownership behavior.

## Freeze decisions

The coordinator should freeze these points before implementation:

1. An `Unsupported` record blocks the whole attempt before any known record is
   resumed or acknowledged; it cannot be skipped.
2. Acknowledgement records store reconciliation, not user dismissal. Notices
   are session UI state, while exact undo remains durable through
   `latest_propagation` after acknowledgement.
3. Recovery-blocked state continues to refuse graceful handoff/close, matching
   the current restart contract. Any escape policy needs a separate explicit
   decision.
4. The recovered undo record is a new internal union member; existing shared
   `SegmentIdentity` and direct/grid interaction result meanings stay intact.
5. The second discovery selects latest propagation after resume, and the final
   discovery confirms acknowledgement. Per-operation visit order never chooses
   the undo record.
6. Retained local uncertain direct, grid, and undo records are cleared only by
   exact ID and canonical-request match after verified terminal evidence and an
   authoritative row refresh. For an older record absent from discovery, only
   an exact replay of the retained immutable request through its original
   governed endpoint supplies that identity proof; F1 ID-only outcome, discovery
   absence, acknowledgement, or a blanket hydration reset is insufficient.

Stop and return to L00 if implementation would require a new operation kind,
schema change, canonical-request reconstruction, actor supplied by the
renderer, acknowledgement of unknown data, a second ownership registry, or
opening edit/save authority before accepted-owner recovery completes.
