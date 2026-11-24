//! Propagation: one donor's translation to every segment with the same
//! source, the undo of that, and the resume of a batch that was interrupted.
//!
//! These are a program's calls (the editor makes them itself), so none is in
//! the palette. A real run stages its dispatch durably before it writes, so
//! that a crash between the two can be resumed; a dry run stages, plans and
//! writes on one transaction and rolls all of it back.

use serde_json::{json, Value};

use super::segment::{outcome_result, Came, OPERATION};
use super::{
    from_context, optional, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_RETRY, PROJECT,
};
use crate::db::Commit;
use crate::models::{
    ApplyOutcome, BatchEditIntent, BatchEditReceiptV2, BatchSegmentEditRequestV2,
    BatchSegmentPatchV2, GridPropagationGroupV2, GridPropagationRequestV2, OperationId,
    ResumeBatchOperationRequest, ResumedBatchOutcome, UndoSegmentBatchRequestV2,
};
use crate::services::batch_edit;
use crate::services::edit::EditServiceError;

const INTENT: &str = "`{\"kind\": \"propagation\", \"source_segment_id\", \"source_expected_revision\", \"scope_file_id\": null | uuid}`";
const CHANGES: &str = "`[{segment_id, expected_revision, patch: {target: {set}, status: {set: \"draft\"}}}]`";
const GROUPS: &str = "`[{donor_file_id, donor_segment_id, donor_expected_revision, donor_expected_source, targets: [{file_id, segment_id, expected_revision}]}]`";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "segment_batch_v2",
            "Propagate a translation",
            "Propagate a donor's target to recipients with the same source, with explicit \
             target presence: every change's `patch.target` must be `{\"set\": \"<donor text>\"}` \
             and `patch.status` `{\"set\": \"draft\"}`. Atomic: a stale revision anywhere \
             applies nothing and is refused with the conflict. Returns `{operation_id, \
             outcome}`; receipts carry `target_present` before and after.",
            "H-40",
            &[
                required("operation_id", ParamKind::Uuid, OPERATION),
                from_context("project_id", Context::Project, PROJECT),
                required("intent", ParamKind::Object, INTENT),
                required("changes", ParamKind::ObjectList, CHANGES),
            ],
        )
        .for_programs(),
        run: segment_batch_v2,
    },
    Action {
        spec: write(
            "segment_grid_v2",
            "Fill untranslated repeats",
            "Grid propagation with explicit target presence: for each donor group, the \
             donor must have a present nonempty target and only absent recipients are \
             filled; a present-empty recipient is protected (changed=false). Donor text \
             is read live; the request carries identity and expected revisions only. \
             Returns `{operation_id, outcome}`; receipts carry `target_present`.",
            "H-40",
            &[
                required("operation_id", ParamKind::Uuid, OPERATION),
                from_context("project_id", Context::Project, PROJECT),
                optional("scope_file_id", ParamKind::Uuid, "Optional file UUID confining donors and targets"),
                required("groups", ParamKind::ObjectList, GROUPS),
            ],
        )
        .for_programs(),
        run: segment_grid_v2,
    },
    Action {
        spec: write(
            "segment_undo_v2",
            "Undo a propagation",
            "Exactly undo a propagation (schema 1 or 2) by its operation UUID, restoring \
             each recipient's previous target and presence. Returns `{operation_id, \
             outcome}` with a schema-2 receipt carrying `target_present` before and after; \
             a recipient edited since is refused as a conflict.",
            "H-40",
            &[
                required("operation_id", ParamKind::Uuid, "Caller-generated UUID for this undo; reuse unchanged when retrying"),
                from_context("project_id", Context::Project, PROJECT),
                required("original_operation_id", ParamKind::Uuid, "The propagation to undo"),
            ],
        )
        .for_programs(),
        run: segment_undo_v2,
    },
    Action {
        spec: write(
            "segment_resume_v2",
            "Resume an interrupted propagation",
            "Replay a known batch dispatch (pending or completed) under its stored schema. \
             Returns `{operation_id, outcome}` where the outcome is tagged `{\"schema\": \
             \"v1\" | \"v2\", \"outcome\": ...}`; a v2 outcome carries target presence in its \
             receipt. A dry run is available for a schema-2 dispatch only.",
            "H-40",
            &[
                required("operation_id", ParamKind::Uuid, "The dispatch to resume"),
                from_context("project_id", Context::Project, PROJECT),
            ],
        )
        .for_programs(),
        run: segment_resume_v2,
    },
];

fn batch_failure(error: EditServiceError) -> Failure {
    let next = match &error {
        EditServiceError::NoPreview(_) => {
            "Call segment_resume_v2 again without `dry_run`: resuming replays the stored request and is safe to repeat."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(format!("The batch could not be run: {error}."), next)
}

const STALE: (&str, &str) = (
    "A segment in this batch has been changed since the revision the batch was based on (the outcome lists which);",
    "Read those segments again with segment_get, rebuild the request from their current `revision`s",
);

fn any_changed(receipt: &BatchEditReceiptV2) -> bool {
    receipt.changes.iter().any(|change| change.changed)
}

fn batch_result(
    tool: &str,
    operation_id: OperationId,
    outcome: &ApplyOutcome<BatchEditReceiptV2>,
    dry_run: bool,
) -> Result<Value, Failure> {
    outcome_result(
        tool,
        json!({ "operation_id": operation_id, "outcome": to_value(outcome)? }),
        Came::of(outcome, any_changed),
        STALE,
        dry_run,
    )
}

fn segment_batch_v2(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let operation_id = OperationId(args.uuid("operation_id"));
    let intent: BatchEditIntent = args.decode("intent", &format!("Pass `intent` as {INTENT}."))?;
    let changes: Vec<BatchSegmentPatchV2> =
        args.decode("changes", &format!("Pass `changes` as {CHANGES}."))?;
    let request = BatchSegmentEditRequestV2 {
        operation_id,
        actor_id: args.actor_id(),
        intent,
        project_id: args.uuid("project_id"),
        changes,
    };
    let outcome =
        batch_edit::apply_segment_batch_v2_with(db, &request, Commit::for_dry_run(args.dry_run))
            .map_err(batch_failure)?;
    batch_result("segment_batch_v2", operation_id, &outcome, args.dry_run)
}

fn segment_grid_v2(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let operation_id = OperationId(args.uuid("operation_id"));
    let groups: Vec<GridPropagationGroupV2> =
        args.decode("groups", &format!("Pass `groups` as {GROUPS}."))?;
    let request = GridPropagationRequestV2 {
        operation_id,
        actor_id: args.actor_id(),
        project_id: args.uuid("project_id"),
        scope_file_id: args.opt_uuid("scope_file_id"),
        groups,
    };
    let outcome =
        batch_edit::apply_grid_propagation_v2_with(db, &request, Commit::for_dry_run(args.dry_run))
            .map_err(batch_failure)?;
    batch_result("segment_grid_v2", operation_id, &outcome, args.dry_run)
}

fn segment_undo_v2(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let operation_id = OperationId(args.uuid("operation_id"));
    let request = UndoSegmentBatchRequestV2 {
        operation_id,
        actor_id: args.actor_id(),
        project_id: args.uuid("project_id"),
        original_operation_id: OperationId(args.uuid("original_operation_id")),
    };
    let outcome =
        batch_edit::undo_segment_batch_v2_with(db, &request, Commit::for_dry_run(args.dry_run))
            .map_err(batch_failure)?;
    batch_result("segment_undo_v2", operation_id, &outcome, args.dry_run)
}

fn segment_resume_v2(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let operation_id = OperationId(args.uuid("operation_id"));
    let request = ResumeBatchOperationRequest {
        operation_id,
        project_id: args.uuid("project_id"),
        actor_id: args.actor_id(),
    };
    let outcome = batch_edit::resume_batch_operation_v2_with(
        db,
        &request,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(|error| match error {
        EditServiceError::NoPreview(_) => batch_failure(error),
        other => Failure::new(
            format!("The dispatch could not be resumed: {other}."),
            "Pass as `operation_id` the id of a propagation this project started \
             (segment_batch_v2, segment_grid_v2 or segment_undo_v2), with the `project_id` it \
             was started in.",
        ),
    })?;
    let came = match &outcome {
        ResumedBatchOutcome::V1(outcome) => {
            Came::of(outcome, |receipt| receipt.changes.iter().any(|change| change.changed))
        }
        ResumedBatchOutcome::V2(outcome) => Came::of(outcome, any_changed),
    };
    outcome_result(
        "segment_resume_v2",
        json!({ "operation_id": operation_id, "outcome": to_value(&outcome)? }),
        came,
        STALE,
        args.dry_run,
    )
}
