# L10 review-transition contract

**Preparation base:** e661f82e9ada9f43cbd478e4f362dfc41131b91d (attack/l10-01).
**Status:** proposed contract only. No production implementation, model, or schema
change is authorized. L00, L02, L03, and L04 must accept the seams below.

## Evidence: current confirmation path

Keyboard and row-button paths call useEditorStore.confirmSegment in
src/hooks/useKeyboardShortcuts.ts and src/components/editor/SegmentRow.tsx. The
normal desktop sequence is:

~~~
confirmSegment
  -> saveSegment when the draft is dirty
  -> segmentApi.confirm(segmentId, expectedRevision)
  -> apply_segment_edit({ status: { set: "reviewed" } })
  -> commands::edit::apply_segment_edit
  -> services::edit::apply_edit
~~~

segmentApi.confirm in src/lib/api.ts supplies a new operation UUID and the
current revision. DesktopEditRequest deliberately has no caller-supplied actor;
commands/edit.rs supplies ActorId("desktop:local"). The shared edit service uses
an IMMEDIATE transaction, compare-and-swap on segments.edit_revision, an
operation journal, before/after snapshots, and idempotent replay. On a change it
returns durable ApplyOutcome::Applied with EditReceipt { changed, segment:
SegmentSnapshot }; a stale revision is Conflict { entity_ids }; invalid input is
Rejected { code, message }.

That normal path never calls run_qa_check or run_batch_qa, and never calls
services::tm_write::add_segment_to_tm. tm_write.rs explicitly says confirmation
and target updates write only the segment; TU creation remains an explicit
add_tu_to_tm, TMX-import, or add_segment_to_tm action.

A registered legacy route also exists:

~~~
segmentApi.confirm(id) without expectedRevision
  -> invoke("confirm_segment", { id })
  -> commands::segment::confirm_segment
  -> SegmentRepository::update_segment_status(id, Reviewed)
~~~

It has no expected revision, trusted actor, operation ID, QA invocation, TM
effect, before/after history, or returned segment/receipt. It writes directly and
returns Result<(), String>. It must not implement review work. Future UI must
use the revision-checked transaction route exclusively; retiring the legacy route
is a L00 registration/API decision.

SegmentStatus currently serializes exactly as draft, translated, reviewed,
approved, and rejected. Segment::confirm() and UI call the result reviewed a
translator review/confirmation. Existing database rows with reviewed retain that
value and existing meaning; this proposal has no migration and does not call them
approved.

## Current data and authority limits

The current shared snapshot has segment_id, revision, target, status, notes,
locked, staged, match_info, voice, and modified_by. It has no reviewer identity,
role, project authority policy, QA-result snapshot, override reason,
approval/rejection record, external-return identity, or linked TM write.
QaProfile provides auto_check, block_on_error, and block_on_warning; QaResult
provides segment_id, issues, passed, and max_severity, but that result is a
read-only command response and is not attached durably to an edit. There is no
profile ID/version or policy revision.

The only trusted current adapter authority is desktop:local for revision-checked
desktop edit. It is not a reviewer permission system. Generic SegmentPatch.status
can currently set every enum value, so current code does not enforce a state graph
or reviewer-only approval.

## Proposed request, receipt, and transaction seam

This is the minimum new core contract proposed for L00 registration. These are
proposal names, not existing public types.

~~~
ReviewTransitionRequest {
  operation_id: OperationId,
  actor: AuthorizedActor,       // adapter/server supplied, never IPC supplied
  project_id: Uuid,
  segment_id: Uuid,
  expected_revision: RevisionToken,
  intent: ReviewIntent,         // translate | confirm | review | approve |
                                // reject | override
  qa: QaGateRequest,            // profile/policy identity and requested gate
  tm_policy: ConfirmTmPolicy,   // explicit None or approved project resource
}

ReviewTransitionReceipt {
  operation_id: OperationId,
  transition: { from: SegmentStatus, to: SegmentStatus, changed: bool },
  before: SegmentSnapshot,
  after: SegmentSnapshot,
  qa: QaGateSnapshot,           // revision-bound immutable finding snapshot
  authority: AuthorityReceipt,  // trusted actor, granted role, policy revision
  tm: TmWriteReceipt | None     // exact created/replayed TU identity
}
~~~

AuthorizedActor, role grants, project scope, authority-policy revision, QA
profile/policy identity, and durable snapshot fields require L00-owned
model/schema work. QaGateSnapshot must be calculated from the committed row
inside the same transaction after expected-revision preflight; a result for a
prior revision cannot authorize a later target. It records every issue in the
current QaIssue shape plus the effective blocking decision. Current QaProfile has
no stable ID/version, so a canonical profile/policy fingerprint must be added or
supplied by the accepted QA service contract.

L02's existing operation contract owns one IMMEDIATE transaction: preflight
project membership, authority, revision, lock, and QA; write segment, immutable
receipt/outcome, and before/after history once; commit requested L04 TM effect in
the same transaction. Invalid authority/policy/QA is durable Rejected with zero
segment/TM writes. A stale row is Conflict { entity_ids: [segment_id] } with zero
writes. An operation ID replays only the same canonical request and trusted actor;
changed payload/actor rejects as operation_id_reused. Response and outcome_json
must be the same immutable value, written once, as L02-02 requires.

L04 must receive the committed after-snapshot and a single accepted resource
policy. It returns an exact TU receipt or fails the whole transaction. Current
code has no automatic TM target/policy. Until L04 freezes one,
ConfirmTmPolicy::None is the only safe default: confirmation must never create a
TU merely because target is nonempty. TmType::Master remains protected and cannot
become an implicit destination.

## State and permission table

The current column is observed behavior. The remaining columns are proposed
service enforcement, not UI checks.

| Intent | Current behavior | Proposed authority/input | QA snapshot | Allowed transition | TM | Receipt |
| --- | --- | --- | --- | --- | --- | --- |
| Translate | Desktop edit may patch target/status with CAS. | Project translator, operation ID, expected revision. | None; target edit invalidates prior QA evidence. | draft/rejected -> translated for nonempty target; translated edit retains translated. Editing reviewed/approved needs policy. | None. | Existing EditReceipt; later transition receipt. |
| Confirm | Normal path writes reviewed; legacy is unchecked. | Project translator, expected revision. | Committed-row QA. Error blocks when block_on_error; warning blocks when block_on_warning; notes never block. | translated or rejected -> reviewed; reviewed no-op returns changed:false. | Explicit None unless L04 accepts a project policy. | ReviewTransitionReceipt; block is Rejected qa_blocked with zero writes. |
| Review | No distinct current command/authority. | Project reviewer, expected revision. | Same revision-bound snapshot. | reviewed -> reviewed only pending a durable review-event design. | None. | Evidence receipt; metadata schema gate unresolved. |
| Approve | Enum exists, no role/state enforcement. | Reviewer with approve grant, expected revision. | Passing snapshot or valid override. | reviewed -> approved. | None. | Receipt with reviewer authority and QA evidence. |
| Reject | Enum exists, no role/state enforcement. | Reviewer with reject grant, expected revision, nonempty reason. | May record QA, never required to reject. | translated/reviewed/approved -> rejected; reopening approved needs L00 policy. | None; never writes TU. | Receipt needs rejection reason/authority schema. |
| Override | No current type/role/reason/audit field. | Policy-granted reviewer/project manager, expected revision, nonempty reason, exact issue IDs. | Stores failed snapshot and accepted issue IDs; no blanket ignore flag. | Only accepted underlying transition, normally reviewed -> approved. | None unless separately approved L04 policy. | Receipt needs override attribution/reason/issue-ID schema. |

The review row intentionally does not claim that current reviewed rows have
review metadata. L00 must decide whether future reviewer passes need a new state,
review-event table, or receipt-only audit record; the current enum cannot encode
a second review pass without overloading reviewed.

## Concrete serialized current example

This is the existing EditSegmentRequest wire shape. The adapter, not this JSON,
sets actor_id.

~~~json
{"operation_id":"10000000-0000-4000-8000-000000000001","segment_id":"20000000-0000-4000-8000-000000000001","expected_revision":7,"patch":{"status":{"set":"reviewed"}},"draft_key":null}
~~~

The successful current response shape is:

~~~json
{"operation_id":"10000000-0000-4000-8000-000000000001","outcome":{"applied":{"operation_id":"10000000-0000-4000-8000-000000000001","value":{"changed":true,"segment":{"segment_id":"20000000-0000-4000-8000-000000000001","revision":8,"target":"Bonjour","status":"reviewed","locked":false,"staged":false,"notes":[],"match_info":null,"voice":{"speaker_raw":null,"speaker_id":null,"speaker_source":null,"phase_id":null,"phase_source":null},"modified_by":"desktop:local"}}}}}
~~~

The proposed review request must use an explicitly tagged intent and strict
unknown-field rejection like current operation models. Its exact tag spelling and
authority/QA/TM fields remain L00's decision; the fixture records this as a
proposal rather than claiming it works.

## External review return: deferred identity/conflict contract

There is no external-review-return command, stable review package ID, or remote
actor authorization route. Segment.id is a database UUID and
metadata.original_id is optional source-format metadata; neither alone is an
accepted external round-trip identity contract. A future package must bind
immutable project/file/segment identity, package generation, source fingerprint,
and exported expected revision. It must authorize the remote actor server-side
and use the same revision gate.

| Return case | Required result |
| --- | --- |
| Same stable IDs, project/file, generation, and expected revision | One review transaction; durable receipt records external actor/package IDs. |
| Current revision differs, including same-text re-edit | Conflict { entity_ids:[segment_id] }; preserve local segment and incoming review payload; no rebase. |
| Unknown/foreign project, file, segment, generation, or source fingerprint | Rejected with no local write. |
| Replay of accepted package operation | Exact stored receipt; no duplicate status/TM/history action. |

L06/L08 must freeze format-preserved IDs and L13/L10 server actor/scope and
package provenance first. This is an external acceptance gate, not evidence of
present functionality.

## Staged implementation after approval

1. L00 allocates review/authority/QA-snapshot schema and strict shared/adapter
   types; L10 does not change historical status values.
2. L02 exposes a transaction participant that journals one immutable combined
   receipt and preserves CAS/replay.
3. L03 supplies a revision-bound QA gate plus stable policy/profile identity.
4. L04 supplies explicit project-resource confirm-to-TM policy and atomic TU
   participant; absent policy means no TM write.
5. L10 wires trusted desktop/headless adapters and UI to the accepted service.
   External return is a separate L06/L08/L13 slice.

## Fixture validation

tests/acceptance/competitive/review/review-transition-cases.json is synthetic
contract evidence, not a native or rival-product execution. Every case contains
provenance, exact expected result, and the reproducible command:

~~~powershell
python tests/acceptance/competitive/review/validate_review_transition_cases.py
~~~

Expected: exit 0 and "validated 5 review transition cases".
