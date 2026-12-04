//! Plural forms (H-10): check a file's plural entries against the target
//! language, and edit one ICU MessageFormat branch. PO forms are edited with
//! `segment_variant_edit`.

use serde_json::{json, Value};

use super::{
    from_context, optional, read, required, storage_failure, to_value, write, Action, Args,
    Context, Db, Failure, ParamKind, NEXT_RETRY,
};
use crate::core::icu::{self, IcuError};
use crate::db::{Commit, ProjectRepository, SegmentRepository};
use crate::models::{
    ApplyOutcome, EditSegmentRequest, FieldChange, OperationId, RevisionToken, SegmentPatch,
};
use crate::services::edit;
use crate::services::plurals::{self, PluralError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "file_plural_check",
            "Check plural forms",
            "Check every plural entry of a file against the project's target language: how many \
             forms the language uses and what each is called, each entry's forms (`variant_id`, \
             `index`, `name`, `text`, `revision`), and what is wrong with it: an empty form, a \
             form the language never uses that is filled, too few forms, or a general form that \
             drops the source's number placeholder. ICU messages appear as their branches with \
             a `kind` of `icu`, an `icu_argument`, an `icu_selector`, and an \
             `icu_occurrence` when the same argument has more than one block. Each entry also \
             has a preview for counts 0, 1, 2 and 5, or for each select option. Edit a PO form with \
             segment_variant_edit and an ICU branch with segment_icu_branch_edit. Reads only.",
            "H-10",
            &[from_context(
                "file_id",
                Context::File,
                "The file's UUID (from project_files)",
            )],
        ),
        run: file_plural_check,
    },
    Action {
        spec: write(
            "segment_icu_branch_edit",
            "Edit an ICU message branch",
            "Edit one branch of an ICU `{argument, plural|selectordinal|select, ...}` message. \
             The segment's target holds the whole message. With an empty target, a skeleton is \
             built from the source: every source branch plus the target locale's required CLDR \
             categories, with empty texts. The branch is then replaced, or inserted before \
             `other`, and the resulting syntax is checked before the edit is written through \
             the ordinary segment-edit ledger. Returns `{operation_id, segment_id, argument, \
             selector, target, changed, outcome}`. Refuses a missing segment, a segment with no \
             ICU message, a target that is neither empty nor ICU, and invalid ICU syntax.",
            "H-10",
            &[
                required(
                    "segment_id",
                    ParamKind::Uuid,
                    "Segment UUID (from segment_list)",
                ),
                required(
                    "argument",
                    ParamKind::Text,
                    "The ICU argument name, such as `count`",
                ),
                required(
                    "selector",
                    ParamKind::Text,
                    "The branch selector, such as `one`, `other`, `=0`, `male`",
                ),
                optional(
                    "occurrence",
                    ParamKind::Integer,
                    "Which block to edit when the same argument appears more than once, \\
                     0-based in message order. Omit it when the argument has one block; \\
                     file_plural_check reports each form's `icu_occurrence`",
                ),
                required(
                    "text",
                    ParamKind::AnyText,
                    "New text for this branch (without the branch braces)",
                ),
                optional(
                    "operation_id",
                    ParamKind::Uuid,
                    "Stable retry UUID; reuse unchanged when retrying this exact call",
                ),
            ],
        )
        .for_programs(),
        run: segment_icu_branch_edit,
    },
];

fn file_plural_check(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let report = plurals::check_file(db, file_id).map_err(|error| match error {
        PluralError::NoFile(id) => Failure::new(
            format!("There is no file {id}."),
            "List the project's files with project_files and pass one of those ids as `file_id`.",
        ),
        other => Failure::new(format!("The plural check failed: {other}."), NEXT_RETRY),
    })?;
    to_value(&report)
}

fn invalid_icu(error: IcuError) -> Failure {
    Failure::new(
        format!("The ICU message is invalid: {error}."),
        "Correct the `text`, `argument` or `selector` so the message is a complete ICU \
         plural/selectordinal/select block, then call `segment_icu_branch_edit` again.",
    )
}

fn no_icu(segment_id: uuid::Uuid) -> Failure {
    Failure::new(
        format!("Segment {segment_id} has no ICU plural/selectordinal/select message."),
        "Read the segment with segment_get and choose one whose source or target contains an \
         ICU block such as `{count, plural, one {…} other {…}}`.",
    )
}

fn resolve_occurrence(
    message: &str,
    argument: &str,
    requested: Option<i64>,
) -> Result<u32, Failure> {
    let blocks = icu::parse_icu(message).map_err(invalid_icu)?;
    let occurrences: Vec<u32> = blocks
        .iter()
        .filter(|block| block.argument == argument)
        .map(|block| block.occurrence)
        .collect();
    if let Some(requested) = requested {
        let occurrence = requested as u32;
        if occurrences.contains(&occurrence) {
            return Ok(occurrence);
        }
        return Err(Failure::new(
            format!("`{argument}` has no block occurrence {occurrence}."),
            format!(
                "Pass `occurrence` as one of {occurrences:?} for this argument, or read \
                 file_plural_check's `icu_occurrence` for each form."
            ),
        ));
    }
    match occurrences.as_slice() {
        [] => Ok(0),
        [only] => Ok(*only),
        _ => Err(Failure::new(
            format!(
                "`{argument}` appears in {} blocks, so the branch to edit is ambiguous.",
                occurrences.len()
            ),
            "Pass `occurrence`: 0 for the first block with this argument, 1 for the second, \\
             and so on. file_plural_check reports each form's `icu_occurrence`.",
        )),
    }
}

fn segment_icu_branch_edit(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let argument = args.text("argument").unwrap_or_default();
    let selector = args.text("selector").unwrap_or_default();
    let text = args.text("text").unwrap_or_default();
    let requested_occurrence = args.integer_in("occurrence", 0, i64::from(u32::MAX))?;
    let operation_id = OperationId(
        args.opt_uuid("operation_id")
            .unwrap_or_else(uuid::Uuid::new_v4),
    );

    let segment = SegmentRepository::new(db)
        .get_segment(&segment_id)
        .map_err(storage_failure)?
        .ok_or_else(|| {
            Failure::new(
                format!("There is no segment {segment_id}."),
                "List the file's segments with segment_list and pass one of those ids as \
                 `segment_id`.",
            )
        })?;

    let target_language = ProjectRepository::new(db)
        .get_project(&segment.project_id)
        .map_err(storage_failure)?
        .map(|project| project.target_lang.as_str().to_string())
        .unwrap_or_default();
    let rule = plurals::rule_for(&target_language);

    let source_has = icu::has_icu_block(&segment.source) || icu::mentions_icu(&segment.source);
    let target_has = icu::has_icu_block(&segment.target) || icu::mentions_icu(&segment.target);
    if !source_has && !target_has {
        return Err(no_icu(segment_id));
    }

    let base = if segment.target.is_empty() {
        if !source_has {
            return Err(no_icu(segment_id));
        }
        plurals::icu_skeleton(&segment.source, rule).map_err(invalid_icu)?
    } else if icu::has_icu_block(&segment.target) {
        segment.target.clone()
    } else if icu::mentions_icu(&segment.target) {
        return Err(invalid_icu(
            icu::parse_icu(&segment.target)
                .err()
                .unwrap_or(IcuError::InvalidArgument(segment.target.clone())),
        ));
    } else {
        return Err(Failure::new(
            format!(
                "Segment {segment_id}'s target is not an ICU message, so there is no \
                 `{argument} · {selector}` branch to edit."
            ),
            "Clear the target with segment_edit_v2 (`{\"target\": {\"set\": \"\"}}`) and call \
             `segment_icu_branch_edit` again to build the ICU structure from the source, or \
             write the complete ICU message into the target first.",
        ));
    };

    let occurrence = resolve_occurrence(&base, argument, requested_occurrence)?;
    let updated = icu::upsert_branch_at(&base, argument, occurrence, selector, text)
        .map_err(invalid_icu)?;
    let syntax = icu::validate_syntax(&updated);
    if !syntax.is_empty() {
        return Err(Failure::new(
            format!("The ICU message is invalid: {}", syntax.join(" ")),
            "Correct the branch text so every block is balanced and has an `other` branch, \
             then call `segment_icu_branch_edit` again.",
        ));
    }

    let request = EditSegmentRequest {
        operation_id,
        actor_id: args.actor_id(),
        segment_id,
        expected_revision: RevisionToken(segment.revision),
        patch: SegmentPatch {
            target: FieldChange::Set(updated.clone()),
            ..SegmentPatch::default()
        },
        draft_key: None,
    };
    let outcome = edit::apply_edit_with(db, &request, Commit::for_dry_run(args.dry_run)).map_err(
        |error| {
            Failure::new(
                format!("The edit could not be recorded: {error}."),
                NEXT_RETRY,
            )
        },
    )?;
    let encoded = to_value(&outcome)?;
    match &outcome {
        ApplyOutcome::Applied { value, .. } => {
            let mut result = serde_json::Map::new();
            result.insert("operation_id".into(), json!(operation_id));
            result.insert("outcome".into(), encoded);
            result.insert("segment_id".into(), json!(segment_id));
            result.insert("argument".into(), json!(argument));
            result.insert("selector".into(), json!(selector));
            result.insert("occurrence".into(), json!(occurrence));
            result.insert("target".into(), json!(updated));
            result.insert("changed".into(), json!(value.changed));
            Ok(Value::Object(result))
        }
        ApplyOutcome::Conflict { .. } => {
            let mut failure = Failure::new(
                format!("Segment {segment_id} changed while the ICU branch was being edited; nothing was written."),
                "Read the segment again with segment_get, then call `segment_icu_branch_edit` \
                 again with a new `operation_id`.",
            );
            failure.detail =
                super::object(json!({ "operation_id": operation_id, "outcome": encoded }));
            Err(failure)
        }
        ApplyOutcome::Rejected { code, message } => {
            let next = if code == "operation_id_reused" {
                "Generate a new UUID for `operation_id`; an id is reused only to retry exactly \
                 the same call."
            } else {
                "Correct the argument the message names, then call `segment_icu_branch_edit` \
                 again."
            };
            let mut failure =
                Failure::new(format!("The edit was rejected ({code}): {message}."), next);
            failure.detail =
                super::object(json!({ "operation_id": operation_id, "outcome": encoded }));
            Err(failure)
        }
    }
}
