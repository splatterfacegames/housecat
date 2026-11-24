//! Quality checks.

use serde_json::Value;

use super::{
    optional, optional_from_context, read, to_value, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY,
};
use crate::services::qa::{self, QaServiceError};

pub(super) const ACTIONS: &[Action] = &[Action {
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
}];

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
