//! Checkpoints (H-26): save, list, compare with now, roll back.

use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    from_context, optional, read, require_project, required, storage_failure, to_value, write, Action, Args,
    Context, Db, Failure, ParamKind, PROJECT,
};
use crate::db::Commit;
use crate::models::ApplyOutcome;
use crate::services::batch_jobs;
use crate::services::checkpoints::{self, CheckpointError};

const REQUEST_KEY: &str =
    "Any text naming this request. A repeat with the same key returns what the first call did instead of running again";
const CHECKPOINT: &str = "The checkpoint's id, from checkpoint_list";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "checkpoint_create",
            "Save a checkpoint",
            "Save every line of the project (translation, whether it has one, and status) with \
             a `note` saying what this point is. Returns the checkpoint with its `id`.",
            "H-26",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("note", ParamKind::Text, "What this point is, e.g. \"Before the client's tone pass\""),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: checkpoint_create,
    },
    Action {
        spec: read(
            "checkpoint_list",
            "Show the checkpoints",
            "The project's checkpoints, newest first, each with its `id`, `note`, `created_at` \
             and `changed_since`: how many lines differ from now.",
            "H-26",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: checkpoint_list,
    },
    Action {
        spec: read(
            "checkpoint_compare",
            "Compare a checkpoint with now",
            "Every line that differs between the checkpoint and now, in order: its index, \
             source, and the translation and status `then` and `now`.",
            "H-26",
            &[required("checkpoint_id", ParamKind::Uuid, CHECKPOINT)],
        ),
        run: checkpoint_compare,
    },
    Action {
        spec: write(
            "checkpoint_rollback",
            "Roll back to a checkpoint",
            "Save where the project is now as a checkpoint (\"Before rollback, ...\"), then put \
             every line back as the checkpoint has it, as one batch with one undo (batch_undo). \
             Lines added since are left alone. Returns `restored` and `saved_before`.",
            "H-26",
            &[
                required("checkpoint_id", ParamKind::Uuid, CHECKPOINT),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: checkpoint_rollback,
    },
];

fn checkpoint_failure(error: CheckpointError) -> Failure {
    match error {
        CheckpointError::NoProject(id) => {
            Failure::new(format!("There is no project {id}."), "Pass a `project_id` from project_list.")
        }
        CheckpointError::NoCheckpoint(id) => Failure::new(
            format!("There is no checkpoint {id}."),
            "Pass a `checkpoint_id` from checkpoint_list.",
        ),
        CheckpointError::EmptyNote => Failure::new(
            "A checkpoint needs a note.",
            "Pass `note` saying what this point is.",
        ),
        other => storage_failure(other),
    }
}

fn checkpoint_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let id = match args.text("request_key") {
        Some(_) => batch_jobs::operation_id_for(project_id, "checkpoint_create", args.text("request_key")).0,
        None => Uuid::new_v4(),
    };
    let (checkpoint, created) =
        checkpoints::create(db, project_id, args.text("note").unwrap_or_default(), id, args.dry_run)
            .map_err(checkpoint_failure)?;
    let mut value = to_value(&checkpoint)?;
    value["changed"] = json!(created);
    Ok(value)
}

fn checkpoint_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let list = checkpoints::list(db, args.uuid("project_id")).map_err(checkpoint_failure)?;
    Ok(json!({ "checkpoints": to_value(&list)? }))
}

fn checkpoint_compare(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (checkpoint, lines) = checkpoints::compare(db, args.uuid("checkpoint_id")).map_err(checkpoint_failure)?;
    Ok(json!({ "checkpoint": to_value(&checkpoint)?, "lines": to_value(&lines)? }))
}

fn checkpoint_rollback(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let checkpoint_id = args.uuid("checkpoint_id");
    let operation_id = batch_jobs::operation_id_for(checkpoint_id, "checkpoint_rollback", args.text("request_key"));
    let done = checkpoints::rollback(db, &args.actor_id(), checkpoint_id, operation_id, Commit::for_dry_run(args.dry_run))
        .map_err(checkpoint_failure)?;
    match &done.outcome {
        ApplyOutcome::Applied { value, .. } => {
            let restored = value.changes.iter().filter(|change| change.changed).count();
            Ok(json!({
                "operation_id": done.operation_id,
                "checkpoint": to_value(&done.checkpoint)?,
                "saved_before": to_value(&done.saved_before)?,
                "restored": if args.dry_run { done.restored } else { restored },
                "changed": !args.dry_run && restored > 0,
            }))
        }
        ApplyOutcome::Conflict { entity_ids } => Err(Failure::new(
            format!("Nothing was rolled back: {} line(s) changed while it ran.", entity_ids.len()),
            "Roll back again: it reads the lines afresh.",
        )),
        ApplyOutcome::Rejected { code, message } => Err(Failure::new(
            format!("The rollback was refused ({code}): {message}."),
            "Read checkpoint_compare to see the lines, and try again.",
        )),
    }
}
