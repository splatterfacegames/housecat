//! Quality checks.

use serde_json::{json, Value};

use super::{
    optional, optional_from_context, read, required, to_value, write, Action, Args, Context, Db,
    Failure, ParamKind, NEXT_PROJECT, NEXT_RETRY,
};
use crate::db::Commit;
use crate::services::qa::{self, QaServiceError};
use crate::services::qa_review::{self, QaReviewError};

const SEGMENT: &str = "Segment UUID (from segment_list or qa_findings)";
const FINDING_KEY: &str = "The finding's `key`, as qa_findings returned it";
const NEXT_FINDINGS: &str = "Run qa_findings for the segment (`segment_id`) and pass one of the `key` values it returns as `finding_key`; a key belongs to the text it was found on, so run it again after the target changes.";

pub(super) const ACTIONS: &[Action] = &[QA_CHECK, QA_FINDINGS, QA_FINDING_IGNORE, QA_FINDING_RESTORE];

const QA_FINDINGS: Action = Action {
    spec: read(
        "qa_findings",
        "QA findings for this file",
        "List the QA findings of one segment (`segment_id`, optionally checked as if its target were `target`) or of every segment in a file (`file_id`), in segment order. Each finding has its `key`, rule, severity, message and spans, `blocking` (true when the project's QA profile stops a confirm on it and it is not ignored) and `ignored` (the reason, who and when, or null). Returns `count`, `blocking` (how many block) and `findings`. Reads only.",
        "H-16",
        &[
            optional("segment_id", ParamKind::Uuid, "Segment UUID (lists that segment's findings)"),
            optional("target", ParamKind::AnyText, "With `segment_id`: check this target text instead of the stored one"),
            optional_from_context(
                "file_id",
                Context::File,
                "File UUID (lists the file's findings when `segment_id` is left out)",
            ),
        ],
    ),
    run: qa_findings,
};

const QA_FINDING_IGNORE: Action = Action {
    spec: write(
        "qa_finding_ignore",
        "Ignore a QA finding, with a reason",
        "Record that a QA finding on a segment is to be ignored, and why. The override is stored, so it survives reopening the project; an ignored finding is still listed with its reason but no longer blocks a confirm. It applies to the text it was found on: after the target changes the finding has a new key and is checked again. Ignoring the same finding again with the same reason gives `changed: false`; another reason replaces the first. Returns `ignored`.",
        "H-16",
        &[
            required("segment_id", ParamKind::Uuid, SEGMENT),
            required("finding_key", ParamKind::Text, FINDING_KEY),
            required("reason", ParamKind::Text, "Why the finding is not a problem here"),
        ],
    )
    .for_programs(),
    run: qa_finding_ignore,
};

const QA_FINDING_RESTORE: Action = Action {
    spec: write(
        "qa_finding_restore",
        "Stop ignoring a QA finding",
        "Remove the override on a QA finding, so it is reported and blocks again as its severity says. Returns `restored`; a finding that was not ignored gives `changed: false`.",
        "H-16",
        &[
            required("segment_id", ParamKind::Uuid, SEGMENT),
            required("finding_key", ParamKind::Text, FINDING_KEY),
        ],
    )
    .for_programs(),
    run: qa_finding_restore,
};

const QA_CHECK: Action = Action {
    spec: read(
        "qa_check",
        "Check translations for problems",
        "Run the project's QA checks on one segment (`segment_id`) or on every segment of a \
         project (`project_id`), using the project's stored QA profile and its linked \
         glossaries. Returns the issues found, each with its rule, severity and message. \
         Reads only.",
        "H-40",
        &[
            optional("segment_id", ParamKind::Uuid, "Segment UUID (checks one segment)"),
            optional_from_context(
                "project_id",
                Context::Project,
                "Project UUID (checks the whole project when `segment_id` is left out)",
            ),
        ],
    ),
    run: qa_check,
};

fn qa_failure(error: QaServiceError) -> Failure {
    let next = match &error {
        QaServiceError::MissingProject(_) => NEXT_PROJECT,
        QaServiceError::MissingSegment(_) => {
            "List the project's segments with segment_list and pass one of those ids as `segment_id`."
        }
        QaServiceError::MissingSelectedGlossary(_)
        | QaServiceError::IncompatibleSelectedGlossary { .. } => {
            "See the project's glossaries with project_glossary_links; unlink the one named \
             here with project_glossary_unlink, or link one in the project's languages with \
             project_glossary_link."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(format!("{error}."), next)
}

fn qa_check(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    if let Some(segment_id) = args.opt_uuid("segment_id") {
        return to_value(&qa::run_segment_qa(db, &segment_id, None).map_err(qa_failure)?);
    }
    let Some(project_id) = args.opt_uuid("project_id") else {
        return Err(Failure::new(
            "`qa_check` needs a segment or a project to check.",
            "Pass `segment_id` to check one segment, or `project_id` to check a whole project.",
        ));
    };
    to_value(&qa::run_project_qa(db, &project_id, None).map_err(qa_failure)?)
}

fn review_failure(error: QaReviewError) -> Failure {
    match error {
        QaReviewError::Qa(error) => qa_failure(error),
        QaReviewError::MissingSegment(id) => Failure::new(
            format!("There is no segment {id}."),
            "List the project's segments with segment_list and pass one of those ids as `segment_id`.",
        ),
        QaReviewError::NotAFinding { .. } => Failure::new(format!("{error}."), NEXT_FINDINGS),
        QaReviewError::EmptyReason => Failure::new(
            "An ignored finding needs a reason.",
            "Pass `reason`: why this finding is not a problem in this segment.",
        ),
        QaReviewError::Database(_) => Failure::new(format!("{error}."), NEXT_RETRY),
    }
}

fn findings_result(findings: Vec<qa_review::Finding>) -> Result<Value, Failure> {
    let blocking = findings.iter().filter(|finding| finding.blocking).count();
    Ok(json!({ "count": findings.len(), "blocking": blocking, "findings": to_value(&findings)? }))
}

fn qa_findings(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    if let Some(segment_id) = args.opt_uuid("segment_id") {
        let findings = qa_review::segment_findings(db, &segment_id, args.text("target"))
            .map_err(review_failure)?;
        return findings_result(findings);
    }
    let Some(file_id) = args.opt_uuid("file_id") else {
        return Err(Failure::new(
            "`qa_findings` needs a segment or a file.",
            "Pass `segment_id` for one segment's findings, or `file_id` for a whole file's.",
        ));
    };
    findings_result(qa_review::file_findings(db, &file_id).map_err(review_failure)?)
}

fn qa_finding_ignore(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let receipt = qa_review::ignore_finding(
        db,
        &args.uuid("segment_id"),
        args.text("finding_key").unwrap_or_default(),
        args.text("reason").unwrap_or_default(),
        args.actor,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(review_failure)?;
    Ok(json!({ "ignored": to_value(&receipt.ignored)?, "changed": receipt.changed }))
}

fn qa_finding_restore(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let restored = qa_review::restore_finding(
        db,
        &args.uuid("segment_id"),
        args.text("finding_key").unwrap_or_default(),
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(review_failure)?;
    Ok(json!({ "restored": restored, "changed": restored }))
}
