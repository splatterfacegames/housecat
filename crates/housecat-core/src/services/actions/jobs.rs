//! Batches a person starts: find and replace everywhere (H-14), pretranslate
//! and fill repeats (H-13), their history, and undoing one. Each is one batch
//! operation with one undo (`services::batch_jobs`).
//!
//! A repeat is safe: pass the same `request_key` and the call finds what the
//! first one did instead of running again.

use serde_json::{json, Value};

use super::{
    from_context, optional, optional_from_context, read, require_project, required, storage_failure,
    to_value, write, Action, Args, Context, Db, Failure, ParamKind, NEXT_RETRY, PROJECT,
};
use crate::db::Commit;
use crate::models::ApplyOutcome;
use crate::services::batch_jobs::{self, BatchJobError, JobReport};
use crate::services::drafts::{self, DraftError, DESKTOP_CLIENT};
use crate::services::find_replace;
use crate::services::pretranslate::PreTranslationSettings;

const REQUEST_KEY: &str =
    "Any text naming this request. A repeat with the same key returns what the first call did instead of running again";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "segment_search",
            "Find a line in source or target",
            "Every line of the project whose source or translation contains `text` (case is ignored), in file and line order, each with its `file_id`, `index`, `source`, `target` and `status`, and where it matched (`in_source`, `in_target`). With `status`, only lines in that status. Reads only.",
            "H-14",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("text", ParamKind::Text, "What to look for"),
                optional("status", ParamKind::Text, "Only lines in this status: untranslated, draft, translated, reviewed, approved"),
            ],
        ),
        run: segment_search,
    },
    Action {
        spec: write(
            "segment_replace_all",
            "Find and replace in every line",
            "Replace `find` with `replace` in every translated, unlocked line of the project \
             (or of `file_id`), as one batch: one step in history, one undo (batch_undo). \
             An untranslated line is never touched, a locked line is listed in `skipped`. \
             Returns `operation_id`, `lines` (each line's text before and after) and \
             `skipped`. With `dry_run`, nothing is written and `lines` is what would change.",
            "H-14",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("find", ParamKind::Text, "Text to find in the translations"),
                required("replace", ParamKind::AnyText, "Text to put in its place; an empty string removes it"),
                optional("regex", ParamKind::Boolean, "Treat `find` as a regular expression"),
                optional("case_sensitive", ParamKind::Boolean, "Match case exactly"),
                optional("file_id", ParamKind::Uuid, "Only this file of the project"),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: segment_replace_all,
    },
    Action {
        spec: write(
            "file_pretranslate",
            "Pretranslate empty lines from the memory",
            "Fill every untranslated, unlocked line of the file (or the project, without \
             `file_id`) from the project's memories, as drafts, in one batch with one undo \
             (batch_undo). Exact and context matches are used; fuzzy ones only with `fuzzy`. \
             A translated or confirmed line is never changed. Returns `operation_id`, `lines` \
             and `skipped` (with why each was left alone).",
            "H-13",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional_from_context("file_id", Context::File, "Only this file; leave out for the whole project"),
                optional("fuzzy", ParamKind::Boolean, "Also use fuzzy matches at or above `threshold`"),
                optional("threshold", ParamKind::Integer, "Lowest fuzzy score to use, 50 to 99 (default 75)"),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: file_pretranslate,
    },
    Action {
        spec: write(
            "segment_fill_repeats",
            "Fill the repeats of this line",
            "Copy this line's translation into every other line of the project with the same \
             source that has no translation yet, as drafts, in one batch with one undo \
             (batch_undo). A line with a translation of its own is never overwritten and is \
             listed in `skipped`.",
            "H-13",
            &[
                from_context("project_id", Context::Project, PROJECT),
                from_context("segment_id", Context::Segment, "The line whose translation is copied"),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: segment_fill_repeats,
    },
    Action {
        spec: read(
            "batch_history",
            "Show the history of batch changes",
            "The project's batches, newest first: replace-all, pretranslation, fill repeats and \
             undos, each with `operation_id`, `label`, `lines` changed, `committed_at`, and \
             whether it has been `undone`.",
            "H-14",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: batch_history,
    },
    Action {
        spec: write(
            "batch_undo",
            "Undo the last batch change",
            "Undo a batch (`operation_id`), or without it the newest one not yet undone. Every \
             line gets back its exact earlier text, presence and status. If any line changed \
             since the batch, nothing is undone and the lines are named.",
            "H-13",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("operation_id", ParamKind::Uuid, "The batch to undo (from batch_history); leave out for the newest"),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: batch_undo,
    },
    Action {
        spec: read(
            "work_recovered",
            "Show work kept after a crash",
            "What was kept for this project after the app stopped: `drafts` (text typed into a line and not saved, with what the line holds now) and `batches` (started and not finished). Restore or discard each draft (draft_restore, draft_discard) and finish each batch (batch_finish).",
            "H-30",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("client_id", ParamKind::Text, "Whose drafts: `desktop:local` (default), the window's"),
            ],
        ),
        run: work_recovered,
    },
    Action {
        spec: write(
            "draft_restore",
            "Restore a kept draft",
            "Put the kept draft of a line into it, as one edit against the line as it is now, and forget the draft. Returns the edit's outcome.",
            "H-30",
            &[
                from_context("segment_id", Context::Segment, "The line whose draft to restore"),
                optional("client_id", ParamKind::Text, "Whose draft: `desktop:local` (default)"),
                optional("request_key", ParamKind::Text, REQUEST_KEY),
            ],
        ),
        run: draft_restore,
    },
    Action {
        spec: write(
            "draft_discard",
            "Discard a kept draft",
            "Forget the kept draft of a line; the line keeps what it holds. Repeating it changes nothing.",
            "H-30",
            &[
                from_context("segment_id", Context::Segment, "The line whose draft to discard"),
                optional("client_id", ParamKind::Text, "Whose draft: `desktop:local` (default)"),
            ],
        ),
        run: draft_discard,
    },
    Action {
        spec: write(
            "batch_finish",
            "Finish a batch that did not finish",
            "Finish a batch work_recovered lists, exactly as it was asked for; it then appears in batch_history with its own undo. A finished batch returns what it did.",
            "H-30",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("operation_id", ParamKind::Uuid, "The batch, from work_recovered"),
            ],
        ),
        run: batch_finish,
    },
];

fn job_failure(error: BatchJobError) -> Failure {
    match error {
        BatchJobError::NoProject(id) => Failure::new(
            format!("There is no project {id}."),
            "Pass a `project_id` from project_list.",
        ),
        BatchJobError::NoSegment(id) => Failure::new(
            format!("There is no segment {id} in this project."),
            "Pass a `segment_id` from segment_list.",
        ),
        BatchJobError::NothingToUndo => Failure::new(
            "There is no batch to undo in this project.",
            "Nothing to do; batch_history lists what has been done.",
        ),
        BatchJobError::NotABatch(id) => Failure::new(
            format!("{id} is not a batch of this project that can be undone."),
            "Pass an `operation_id` from batch_history whose entry is not an undo.",
        ),
        other => storage_failure(other),
    }
}

/// The result of a job, or the refusal it met.
fn job_result(report: JobReport) -> Result<Value, Failure> {
    match report.outcome.as_str() {
        "conflict" => Err(Failure::new(
            format!("{} line(s) changed while the batch was being prepared; nothing was written.", report.conflicts.len()),
            "Run it again: it reads the lines afresh.",
        )
        .with("conflicts", &report.conflicts)),
        "rejected" => {
            let (code, message) = report.refusal.clone().unwrap_or_default();
            Err(Failure::new(format!("The batch was refused ({code}): {message}."), NEXT_RETRY).with("code", code))
        }
        _ => {
            let changed = report.ran && !report.lines.is_empty();
            let mut value = to_value(&report)?;
            value["changed"] = json!(changed);
            value["line_count"] = json!(report.lines.len());
            Ok(value)
        }
    }
}

fn commit(args: &Args<'_>) -> Commit {
    Commit::for_dry_run(args.dry_run)
}

fn segment_replace_all(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let find = args.text("find").unwrap_or_default();
    let pattern = find_replace::build_pattern(
        find,
        args.boolean("regex").unwrap_or(false),
        args.boolean("case_sensitive").unwrap_or(false),
    )
    .map_err(|error| {
        Failure::new(
            format!("Invalid pattern: {error}."),
            "Correct the regular expression in `find`, or leave `regex` out to search for the text as written.",
        )
    })?;
    let operation_id = batch_jobs::operation_id_for(project_id, "segment_replace_all", args.text("request_key"));
    let report = batch_jobs::replace_all(
        db,
        &args.actor_id(),
        project_id,
        find,
        &pattern,
        args.text("replace").unwrap_or_default(),
        args.opt_uuid("file_id"),
        operation_id,
        commit(args),
    )
    .map_err(job_failure)?;
    job_result(report)
}

fn file_pretranslate(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let threshold = args.integer_in("threshold", 50, 99)?.unwrap_or(75) as u8;
    let settings = PreTranslationSettings {
        tm_threshold: threshold,
        apply_exact_matches: true,
        apply_fuzzy_matches: args.boolean("fuzzy").unwrap_or(false),
        apply_mt: false,
        mt_provider: None,
        only_untranslated: true,
        lock_after: false,
        target_status: "draft".to_string(),
    };
    let operation_id = batch_jobs::operation_id_for(project_id, "file_pretranslate", args.text("request_key"));
    let report = batch_jobs::pretranslate_all(
        db,
        &args.actor_id(),
        project_id,
        &settings,
        args.opt_uuid("file_id"),
        operation_id,
        commit(args),
    )
    .map_err(job_failure)?;
    job_result(report)
}

fn segment_fill_repeats(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let operation_id = batch_jobs::operation_id_for(project_id, "segment_fill_repeats", args.text("request_key"));
    let report = batch_jobs::fill_repeats(
        db,
        &args.actor_id(),
        project_id,
        args.uuid("segment_id"),
        operation_id,
        commit(args),
    )
    .map_err(job_failure)?;
    job_result(report)
}

fn batch_history(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let entries = batch_jobs::history(db, args.uuid("project_id")).map_err(job_failure)?;
    Ok(json!({ "batches": to_value(&entries)? }))
}

fn batch_undo(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let operation_id = batch_jobs::operation_id_for(project_id, "batch_undo", args.text("request_key"));
    let (original, outcome) = batch_jobs::undo(
        db,
        &args.actor_id(),
        project_id,
        args.opt_uuid("operation_id"),
        operation_id,
        commit(args),
    )
    .map_err(job_failure)?;
    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            let restored = value.changes.iter().filter(|change| change.changed).count();
            Ok(json!({
                "operation_id": operation_id,
                "undid": original,
                "restored": restored,
                "changed": restored > 0,
                "lines": to_value(&value.changes)?,
            }))
        }
        ApplyOutcome::Conflict { entity_ids } => Err(Failure::new(
            format!("Nothing was undone: {} line(s) were edited after the batch.", entity_ids.len()),
            "Keep the later edits, or put those lines back by hand and undo again.",
        )
        .with("conflicts", entity_ids)),
        ApplyOutcome::Rejected { code, message } => Err(Failure::new(
            format!("Nothing was undone ({code}): {message}."),
            "Read batch_history: an undone batch cannot be undone twice.",
        )
        .with("code", code)),
    }
}

fn draft_failure(error: DraftError) -> Failure {
    match error {
        DraftError::NoDraft(id) => Failure::new(
            format!("There is no kept draft for line {id}."),
            "Call work_recovered to see which lines have one.",
        ),
        DraftError::NoSegment(id) => {
            Failure::new(format!("There is no segment {id}."), "Pass a `segment_id` from work_recovered.")
        }
        other => storage_failure(other),
    }
}

fn client(args: &Args<'_>) -> String {
    args.text("client_id").unwrap_or(DESKTOP_CLIENT).to_string()
}

fn work_recovered(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let kept = drafts::recovered(db, &client(args), &args.actor_id(), project_id).map_err(draft_failure)?;
    to_value(&kept)
}

fn draft_restore(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let operation_id = batch_jobs::operation_id_for(segment_id, "draft_restore", args.text("request_key"));
    let outcome = drafts::restore(db, &client(args), &args.actor_id(), segment_id, operation_id, commit(args))
        .map_err(draft_failure)?;
    match outcome {
        ApplyOutcome::Applied { value, .. } => Ok(json!({
            "operation_id": operation_id,
            "segment": to_value(&value.segment)?,
            "changed": true,
        })),
        ApplyOutcome::Conflict { .. } => Err(Failure::new(
            "The line changed while the draft was being restored; nothing was written.",
            "Call draft_restore again: it reads the line afresh.",
        )),
        ApplyOutcome::Rejected { code, message } => Err(Failure::new(
            format!("The draft was not restored ({code}): {message}."),
            "Read the line with segment_get; a locked line must be unlocked first.",
        )),
    }
}

fn draft_discard(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let changed = if args.dry_run {
        false
    } else {
        drafts::clear(db, &client(args), segment_id).map_err(draft_failure)?
    };
    Ok(json!({ "segment_id": segment_id, "changed": changed }))
}

fn batch_finish(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let operation_id = crate::models::OperationId(args.uuid("operation_id"));
    let outcome = drafts::finish_batch(db, &args.actor_id(), project_id, operation_id, commit(args))
        .map_err(draft_failure)?;
    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            let lines = value.changes.iter().filter(|change| change.changed).count();
            Ok(json!({ "operation_id": operation_id, "lines": lines, "changed": lines > 0 }))
        }
        ApplyOutcome::Conflict { entity_ids } => Err(Failure::new(
            format!("{} line(s) changed since the batch was started; it was not finished.", entity_ids.len()),
            "Undo nothing: the batch wrote nothing. Run the job again to read the lines afresh.",
        )
        .with("conflicts", entity_ids)),
        ApplyOutcome::Rejected { code, message } => Err(Failure::new(
            format!("The batch was not finished ({code}): {message}."),
            "Call work_recovered to see which batches can be finished.",
        )),
    }
}

fn segment_search(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    require_project(db, project_id)?;
    let needle = args.text("text").unwrap_or_default().to_lowercase();
    let status = args.text("status").map(str::to_ascii_lowercase);
    let wanted = |segment: &crate::models::Segment| -> bool {
        match status.as_deref() {
            None => true,
            Some("untranslated") => !segment.target_present,
            Some(name) => segment.target_present && format!("{:?}", segment.status).eq_ignore_ascii_case(name),
        }
    };
    let files = crate::db::ProjectRepository::new(db).list_files(&project_id).map_err(storage_failure)?;
    let mut hits = Vec::new();
    for file in &files {
        let segments = crate::db::SegmentRepository::new(db).list_segments_by_file(&file.id).map_err(storage_failure)?;
        for segment in segments.iter().filter(|segment| wanted(segment)) {
            let in_source = segment.source.to_lowercase().contains(&needle);
            let in_target = segment.target_present && segment.target.to_lowercase().contains(&needle);
            if in_source || in_target {
                hits.push(json!({
                    "segment_id": segment.id,
                    "file_id": file.id,
                    "file": file.filename,
                    "index": segment.index,
                    "source": segment.source,
                    "target": segment.target,
                    "target_present": segment.target_present,
                    "status": segment.status,
                    "locked": segment.locked,
                    "in_source": in_source,
                    "in_target": in_target,
                }));
            }
        }
    }
    Ok(json!({ "count": hits.len(), "hits": hits }))
}
