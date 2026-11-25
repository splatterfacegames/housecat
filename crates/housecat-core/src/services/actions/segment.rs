//! Segments: reading them, editing one, confirming one, find and replace.
//!
//! The edits carry an `operation_id` and an `expected_revision`. Repeating a
//! call with the same `operation_id` replays the receipt of the first, which
//! is what makes a retry after a lost reply safe; a dry run runs the real edit
//! on a transaction that is rolled back, so it neither changes the segment nor
//! uses up the `operation_id`.

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    from_context, optional, read, require_project, required, storage_failure, to_value, write,
    Action, Args, Context, Db, Failure, ParamKind, NEXT_RETRY, PROJECT,
};
use crate::db::{Commit, SegmentRepository};
use crate::models::{
    ApplyOutcome, DraftKey, EditDocumentVariantRequest, EditSegmentRequest, EditSegmentRequestV2,
    FieldChange, OperationId, RevisionToken, SegmentPatch, SegmentPatchV2, SegmentStatus,
    VariantContent,
};
use crate::services::variant;
use crate::services::confirm::{self, ConfirmError, ConfirmRequest};
use crate::services::edit;
use crate::services::find_replace::{self, ReplaceOptions, ReplaceReport};
use crate::services::tm_write::{ConfirmTmPolicy, TmWriteError};

pub(super) const OPERATION: &str =
    "Caller-generated UUID; reuse unchanged when retrying this exact call";
const REVISION: &str = "The `revision` the segment had when it was read (segment_get, segment_list)";

fn status_schema() -> Value {
    json!({
        "type": "string",
        "enum": ["draft", "translated", "reviewed", "approved", "rejected"],
    })
}

/// Schema for a schema-2 segment patch. `target` is the presence-carrying
/// field; the rest mirror the schema-1 patch and default to keep.
fn patch_schema() -> Value {
    json!({
        "type": "object",
        "description": "Schema-2 patch. `target` states presence explicitly and is required \
                        to be one of: \"keep\", {\"set\": \"text\"} (present, may be empty), \
                        \"unset\" (absent). Other fields default to \"keep\".",
        "properties": {
            "target": {
                "oneOf": [
                    {"type": "string", "enum": ["keep", "unset"]},
                    {"type": "object", "properties": {"set": {"type": "string"}},
                        "required": ["set"], "additionalProperties": false}
                ],
                "description": "\"keep\" | {\"set\": \"text\"} | \"unset\""
            },
            "status": {"description": "\"keep\" | {\"set\": \"draft|translated|reviewed|approved|rejected\"}"},
            "locked": {"description": "\"keep\" | {\"set\": true|false}"},
            "notes": {"description": "\"keep\" | {\"set\": [note...]}"},
            "match_info": {"description": "\"keep\" | {\"set\": match|null}"},
            "voice": {"description": "\"keep\" | {\"set\": voice assignment}"},
            "append_note": {"type": "object", "properties": {
                "content": {"type": "string"},
                "note_type": {"type": "string", "enum": ["comment", "instruction", "warning", "context"]}
            }}
        }
    })
}

fn draft_key_schema() -> Value {
    json!({
        "type": "object",
        "description": "Optional draft key: `{\"client_id\": \"...\", \"generation\": 1}`",
        "properties": {
            "client_id": {"type": "string"},
            "generation": {"type": "integer"}
        },
        "required": ["client_id", "generation"],
        "additionalProperties": false
    })
}

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "segment_list",
            "List segments",
            "List a project's segments in file order, each with its `id`, `source`, `target`, \
             `target_present`, `status` and the `revision` an edit must present. `status` \
             narrows to one status and `limit` caps how many come back (20 unless given). \
             Returns `total` (how many matched), `count` (how many are here) and `segments`.",
            "H-40",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("status", ParamKind::Text, "Filter: draft, translated, reviewed, approved or rejected"),
                optional("limit", ParamKind::Integer, "Max results (default 20)"),
            ],
        ),
        run: segment_list,
    },
    Action {
        spec: read(
            "segment_get",
            "Show a segment",
            "Get one segment together with the segments before and after it in its file. \
             Returns `previous`, `current` and `next` (the neighbours are null at the ends of \
             the file).",
            "H-40",
            &[required("id", ParamKind::Uuid, "Segment UUID (from segment_list)")],
        ),
        run: segment_get,
    },
    Action {
        spec: write(
            "segment_update",
            "Set a segment's translation",
            "Set a segment's target text and status, using the revision the caller read and a \
             stable retry operation UUID. Returns `{operation_id, outcome}`; an applied outcome \
             carries the segment with its new `revision`. A stale `expected_revision`, a locked \
             segment or an `operation_id` already used for a different edit is refused with \
             the outcome beside `error` and `next`. Prefer segment_edit_v2, which states target \
             presence explicitly.",
            "H-40",
            &[
                required("id", ParamKind::Uuid, "Segment UUID"),
                required("target", ParamKind::AnyText, "Translated text"),
                optional("status", ParamKind::Text, "Segment status (default translated)").schema(status_schema),
                required("expected_revision", ParamKind::Integer, REVISION),
                required("operation_id", ParamKind::Uuid, OPERATION),
            ],
        )
        .for_programs(),
        run: segment_update,
    },
    Action {
        spec: write(
            "segment_find",
            "Find and replace in translations",
            "Find text in a project's segment targets and, when `replace` is given, replace \
             it. Without `replace` nothing is written. Each changed segment is one journaled \
             edit; a target that is absent is never touched, a target emptied by the \
             replacement stays present and empty, and locked segments are skipped. Returns \
             `total_matches`, `matches`, `replaced`, `replacements` and `skipped`. With \
             `dry_run`, `replacements` lists what would be replaced.",
            "H-40",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("find", ParamKind::Text, "Text to find"),
                optional("replace", ParamKind::AnyText, "Text to replace with; an empty string empties the match. Leave out to only find"),
                optional("regex", ParamKind::Boolean, "Treat `find` as a regular expression"),
                optional("case_sensitive", ParamKind::Boolean, "Case sensitive matching"),
            ],
        ),
        run: segment_find,
    },
    Action {
        spec: write(
            "segment_edit_v2",
            "Edit a segment",
            "Edit one segment with an explicit target presence. `patch.target` must be \
             `\"keep\"`, `{\"set\": \"text\"}` (present; an empty string is an intentionally \
             empty translation) or `\"unset\"` (absent, untranslated). Presence is never \
             inferred from the text. Returns `{operation_id, outcome}`; an applied receipt \
             carries the segment with `target_present`. A stale `expected_revision`, a locked \
             segment or an `operation_id` already used for a different edit is refused with \
             the outcome beside `error` and `next`.",
            "H-40",
            &[
                required("segment_id", ParamKind::Uuid, "Segment UUID"),
                required("expected_revision", ParamKind::Integer, REVISION),
                required("operation_id", ParamKind::Uuid, OPERATION),
                required("patch", ParamKind::Object, "The change, as a schema-2 patch").schema(patch_schema),
                optional("draft_key", ParamKind::Object, "Optional draft key").schema(draft_key_schema),
            ],
        )
        .for_programs(),
        run: segment_edit_v2,
    },
    Action {
        spec: write(
            "segment_confirm",
            "Confirm a segment",
            "Confirm one segment: mark it reviewed and file its translation in the project's \
             writable project TM, in a single transaction — if the TM write is refused the \
             status change is rolled back with it. The destination is resolved from the \
             project's own links (a Master or Reference memory, and a read-only link, are \
             never destinations); pass `tm_id` to name one instead, and an ineligible one \
             fails the confirm. Target presence is read as a pair and never inferred from \
             the text: a confirm whose target is absent, or present but empty (a deliberate \
             empty translation), succeeds and learns nothing. Returns a receipt: \
             `{revision, status, status_changed, tm, learned, not_learned}`.",
            "H-40",
            &[
                required("segment_id", ParamKind::Uuid, "Segment UUID"),
                required("expected_revision", ParamKind::Integer, REVISION),
                required("operation_id", ParamKind::Uuid, OPERATION),
                optional("tm_id", ParamKind::Uuid, "Optional project TM UUID to file the unit in"),
            ],
        )
        .for_programs(),
        run: segment_confirm,
    },
    Action {
        spec: read(
            "segment_variants",
            "List a segment's plural forms",
            "List every editable variant of a segment. A PO plural entry has one variant per \
             `msgstr[N]` (six of them in Arabic), each with a persistent `variant_id`, a typed \
             selector and its own revision. Returns the unit (with its `file_id` and \
             `source_epoch`), the file snapshot revision, and the variants in display order. \
             `projects_segment_target` marks the one form that legacy single-string callers see \
             as the segment's target.",
            "H-40",
            &[required("unit_id", ParamKind::Uuid, "Segment (unit) UUID")],
        ),
        run: segment_variants,
    },
    Action {
        spec: write(
            "segment_variant_edit",
            "Edit one plural form",
            "Edit exactly one variant (plural form) of a segment. Present the `variant_id`, the \
             variant's own `expected_variant_revision` and the unit's `expected_source_epoch` \
             from segment_variants. Two callers editing two different forms of the same unit \
             both succeed: revisions are per variant and an edit never advances the source \
             epoch. Returns `{operation_id, outcome}`; a refusal carries the outcome beside \
             `error` and `next`, and its rejection is named (`not_found`, `unknown_variant`, \
             `variant_not_in_unit`, `stale_variant_revision`, `stale_source_epoch`, \
             `segment_locked`, `invalid_content`, `operation_id_reused`).",
            "H-40",
            &[
                required("unit_id", ParamKind::Uuid, "Segment (unit) UUID"),
                required("variant_id", ParamKind::Uuid, "The variant's persistent UUID"),
                required("text", ParamKind::Text, "New text for this form"),
                required("expected_variant_revision", ParamKind::Integer, "This variant's revision, from segment_variants"),
                required("expected_source_epoch", ParamKind::Integer, "The unit's source epoch, from segment_variants"),
                required("operation_id", ParamKind::Uuid, OPERATION),
            ],
        )
        .for_programs(),
        run: segment_variant_edit,
    },
];

pub(super) const NEXT_SEGMENT: &str =
    "List the project's segments with segment_list and pass one of those ids.";

const NEXT_STATUS: &str =
    "Pass `status` as one of: draft, translated, reviewed, approved, rejected; or leave it out.";

/// A revision is a count of edits: never negative.
fn expected_revision(args: &Args<'_>) -> Result<RevisionToken, Failure> {
    match args.integer("expected_revision") {
        Some(revision) if revision >= 0 => Ok(RevisionToken(revision)),
        other => Err(Failure::new(
            format!("`expected_revision` is {}, and a revision is never negative.", other.unwrap_or_default()),
            "Read the segment with segment_get and pass its `revision` as `expected_revision`.",
        )),
    }
}

fn parse_status(args: &Args<'_>) -> Result<Option<SegmentStatus>, Failure> {
    let Some(raw) = args.text("status") else { return Ok(None) };
    serde_json::from_value::<SegmentStatus>(json!(raw)).map(Some).map_err(|_| {
        Failure::new(format!("`{raw}` is not a segment status."), NEXT_STATUS)
    })
}

fn segment_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let status = parse_status(args)?;
    let limit = args.integer_in("limit", 0, i64::from(u32::MAX))?.unwrap_or(20) as usize;
    require_project(db, project_id)?;
    let repo = SegmentRepository::new(db);
    let segments = match status {
        Some(status) => repo.list_segments_by_status(&project_id, status),
        None => repo.list_segments_by_project(&project_id),
    }
    .map_err(storage_failure)?;
    let total = segments.len();
    let displayed: Vec<_> = segments.into_iter().take(limit).collect();
    Ok(json!({ "total": total, "count": displayed.len(), "segments": to_value(&displayed)? }))
}

fn segment_get(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.uuid("id");
    let (previous, current, next) = SegmentRepository::new(db)
        .get_segment_with_context(&id)
        .map_err(storage_failure)?
        .ok_or_else(|| Failure::new(format!("There is no segment {id}."), NEXT_SEGMENT))?;
    Ok(json!({
        "previous": to_value(&previous)?,
        "current": to_value(&current)?,
        "next": to_value(&next)?,
    }))
}

/// What an operation-id edit came to, for [`outcome_result`].
pub(super) enum Came {
    /// Applied; whether it changed anything.
    Applied(bool),
    Conflict,
    Rejected { code: String, message: String },
}

impl Came {
    pub(super) fn of<T>(outcome: &ApplyOutcome<T>, changed: impl Fn(&T) -> bool) -> Self {
        match outcome {
            ApplyOutcome::Applied { value, .. } => Self::Applied(changed(value)),
            ApplyOutcome::Conflict { .. } => Self::Conflict,
            ApplyOutcome::Rejected { code, message } => {
                Self::Rejected { code: code.clone(), message: message.clone() }
            }
        }
    }
}

/// An edit's outcome as the tool's result: applied is the value (`envelope`,
/// with `changed`), anything else is a refusal that still carries the
/// envelope beside `error` and `next`. `stale` is the refusal for a conflict:
/// what moved, and how to read it again.
pub(super) fn outcome_result(
    tool: &str,
    envelope: Value,
    came: Came,
    stale: (&str, &str),
    dry_run: bool,
) -> Result<Value, Failure> {
    let again = if dry_run {
        format!("call `{tool}` again")
    } else {
        format!("call `{tool}` again with a new `operation_id` (this one now records the refusal)")
    };
    let (error, next) = match came {
        Came::Applied(changed) => {
            let mut result = super::object(envelope);
            result.insert("changed".into(), json!(changed));
            return Ok(Value::Object(result));
        }
        Came::Conflict => (
            format!("{} nothing was written.", stale.0),
            format!("{}, and {again}.", stale.1),
        ),
        Came::Rejected { code, message } => (
            format!("The edit was rejected ({code}): {message}."),
            match code.as_str() {
                "operation_id_reused" => format!(
                    "Generate a new UUID for `operation_id`; an id is reused only to retry exactly the same call. Then call `{tool}` again."
                ),
                "not_found" => format!("{NEXT_SEGMENT} Then {again}."),
                "segment_locked" => format!(
                    "Unlock it first with segment_edit_v2 and the patch `{{\"target\": \"keep\", \"locked\": {{\"set\": false}}}}`, then {again}; or leave a locked segment as it is."
                ),
                _ => format!("Correct the argument the message names, then {again}."),
            },
        ),
    };
    let mut failure = Failure::new(error, next);
    failure.detail = super::object(envelope);
    Err(failure)
}

fn edit_result<T: Serialize>(
    tool: &str,
    segment_id: Uuid,
    operation_id: OperationId,
    outcome: &ApplyOutcome<T>,
    changed: impl Fn(&T) -> bool,
    dry_run: bool,
) -> Result<Value, Failure> {
    outcome_result(
        tool,
        json!({ "operation_id": operation_id, "outcome": to_value(outcome)? }),
        Came::of(outcome, changed),
        (
            &format!("Segment {segment_id} has been changed since the revision this edit was based on;"),
            "Read it again with segment_get, pass its current `revision` as `expected_revision`",
        ),
        dry_run,
    )
}

pub(super) fn edit_failure(error: edit::EditServiceError) -> Failure {
    Failure::new(format!("The edit could not be recorded: {error}."), NEXT_RETRY)
}

fn segment_update(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("id");
    let operation_id = OperationId(args.uuid("operation_id"));
    // Only omission defaults: a status sent as null is a mistake, and a
    // mistake must never become a status that is then written. (For the
    // read, segment_list, null is simply no filter.)
    if args.was_null("status") {
        return Err(Failure::new("`status` was sent as null.", NEXT_STATUS));
    }
    let status = parse_status(args)?.unwrap_or(SegmentStatus::Translated);
    let request = EditSegmentRequest {
        operation_id,
        actor_id: args.actor_id(),
        segment_id,
        expected_revision: expected_revision(args)?,
        patch: SegmentPatch {
            target: FieldChange::Set(args.text("target").unwrap_or_default().to_string()),
            status: FieldChange::Set(status),
            ..SegmentPatch::default()
        },
        draft_key: None,
    };
    let outcome = edit::apply_edit_with(db, &request, Commit::for_dry_run(args.dry_run))
        .map_err(edit_failure)?;
    edit_result("segment_update", segment_id, operation_id, &outcome, |receipt| receipt.changed, args.dry_run)
}

fn segment_edit_v2(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let operation_id = OperationId(args.uuid("operation_id"));
    let patch: SegmentPatchV2 = serde_json::from_value(args.object("patch").cloned().unwrap_or_default())
        .map_err(|error| {
            Failure::new(
                format!("`patch` is not a schema-2 patch: {error}."),
                "Pass `patch` with a `target` of \"keep\", {\"set\": \"text\"} or \"unset\", and \
                 only the fields a patch has: target, status, locked, notes, match_info, voice, \
                 append_note. For example {\"target\": {\"set\": \"Good morning\"}}.",
            )
        })?;
    let draft_key: Option<DraftKey> = args
        .object("draft_key")
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|error| {
            Failure::new(
                format!("`draft_key` is not a draft key: {error}."),
                "Pass `draft_key` as {\"client_id\": \"...\", \"generation\": 1}, or leave it out.",
            )
        })?;
    let request = EditSegmentRequestV2 {
        operation_id,
        actor_id: args.actor_id(),
        segment_id,
        expected_revision: expected_revision(args)?,
        patch,
        draft_key,
    };
    let outcome = edit::apply_edit_v2_with(db, &request, None, Commit::for_dry_run(args.dry_run))
        .map_err(edit_failure)?;
    edit_result("segment_edit_v2", segment_id, operation_id, &outcome, |receipt| receipt.changed, args.dry_run)
}

fn confirm_failure(error: ConfirmError) -> Failure {
    const NEXT_TM: &str = "See the project's memories with project_tm_links. Pass as `tm_id` a \
                           `project` memory linked to this project and not read-only (tm_create \
                           and project_tm_link make one), or leave `tm_id` out.";
    let next = match &error {
        ConfirmError::SegmentNotFound(_) => NEXT_SEGMENT.to_string(),
        ConfirmError::SegmentLocked(_) => {
            "A locked segment does not change status. Unlock it with segment_edit_v2 and the \
             patch {\"target\": \"keep\", \"locked\": {\"set\": false}}, then confirm it with a \
             new `operation_id`."
                .to_string()
        }
        ConfirmError::RevisionConflict { actual, .. } => format!(
            "Read the segment again with segment_get and check its translation is still what \
             you mean to confirm, then call segment_confirm with `expected_revision` {actual} \
             and a new `operation_id`."
        ),
        ConfirmError::Rejected { code, .. } if code == "operation_id_reused" => {
            "Generate a new UUID for `operation_id`; an id is reused only to retry exactly the \
             same call."
                .to_string()
        }
        ConfirmError::TmWrite(
            TmWriteError::TmNotFound(_)
            | TmWriteError::ProtectedResource { .. }
            | TmWriteError::ResourceNotLinked { .. }
            | TmWriteError::ResourceReadOnly { .. },
        ) => NEXT_TM.to_string(),
        ConfirmError::TmWrite(_) => {
            "Check the segment has a source and a translation (segment_get), then confirm it \
             again with a new `operation_id`."
                .to_string()
        }
        _ => NEXT_RETRY.to_string(),
    };
    Failure::new(format!("{error}."), next)
}

fn segment_confirm(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let request = ConfirmRequest {
        target: None,
        segment_id: args.uuid("segment_id"),
        actor_id: args.actor_id(),
        operation_id: OperationId(args.uuid("operation_id")),
        expected_revision: Some(expected_revision(args)?),
        policy: args.opt_uuid("tm_id").map(|tm_id| ConfirmTmPolicy::ProjectResource { tm_id }),
    };
    let receipt = confirm::confirm_segment_with(db, &request, Commit::for_dry_run(args.dry_run))
        .map_err(confirm_failure)?;
    let mut result = super::object(to_value(&receipt)?);
    result.insert("changed".into(), json!(receipt.status_changed || receipt.learned));
    Ok(Value::Object(result))
}

fn segment_find(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let find = args.text("find").unwrap_or_default();
    let pattern = find_replace::build_pattern(
        find,
        args.boolean("regex").unwrap_or(false),
        args.boolean("case_sensitive").unwrap_or(false),
    )
    .map_err(|error| {
        Failure::new(
            format!("Invalid pattern: {error}."),
            "Correct the regular expression in `find`, or leave `regex` out to search for the \
             text as it is written.",
        )
    })?;
    require_project(db, project_id)?;
    let matches = find_replace::find_in_project(db, project_id, &pattern).map_err(storage_failure)?;
    // `replace` goes through the shared service: one journaled schema-2 edit
    // per changed segment carrying the exact pair, absent targets untouched,
    // an emptied target present-empty.
    let report = match args.text("replace") {
        Some(replacement) => find_replace::replace_in_project_with(
            db,
            &args.actor_id(),
            project_id,
            &pattern,
            replacement,
            ReplaceOptions::default(),
            Commit::for_dry_run(args.dry_run),
        )
        .map_err(|error| Failure::new(format!("The replacement failed: {error}."), NEXT_RETRY))?,
        None => ReplaceReport::default(),
    };
    Ok(json!({
        "total_matches": matches.len(),
        "replaced": report.applied.len(),
        "matches": to_value(&matches)?,
        "replacements": to_value(&report.applied)?,
        "skipped": to_value(&report.skipped)?,
        "changed": !report.applied.is_empty(),
    }))
}

const NEXT_VARIANTS: &str = "Read the unit's forms with segment_variants";

fn variant_failure(error: variant::VariantServiceError) -> Failure {
    Failure::new(format!("The variant service failed: {error}."), NEXT_RETRY)
}

fn unit_variants(db: &Db, unit_id: Uuid) -> Result<crate::models::DocumentUnitVariants, Failure> {
    variant::read_unit_variants(db, unit_id).map_err(variant_failure)?.ok_or_else(|| {
        Failure::new(
            format!("Segment {unit_id} has no editable variants, or does not exist."),
            format!("{NEXT_SEGMENT} Only a segment imported from a PO file has variants."),
        )
    })
}

fn segment_variants(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    to_value(&unit_variants(db, args.uuid("unit_id"))?)
}

fn segment_variant_edit(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let unit_id = args.uuid("unit_id");
    let operation_id = OperationId(args.uuid("operation_id"));
    // The unit read supplies the file the edit is scoped to, so a caller
    // never has to restate a file id it did not choose.
    let unit = unit_variants(db, unit_id)?;
    let request = EditDocumentVariantRequest {
        operation_id,
        actor_id: args.actor_id(),
        file_id: unit.unit.file_id,
        unit_id,
        variant_id: args.uuid("variant_id"),
        content: VariantContent::text(args.text("text").unwrap_or_default()),
        expected_variant_revision: RevisionToken(
            args.integer("expected_variant_revision").unwrap_or_default(),
        ),
        expected_source_epoch: RevisionToken(args.integer("expected_source_epoch").unwrap_or_default()),
        draft_key: None,
    };
    let outcome =
        variant::edit_document_variant_with(db, &request, Commit::for_dry_run(args.dry_run))
            .map_err(variant_failure)?;
    let envelope = json!({ "operation_id": operation_id, "outcome": to_value(&outcome)? });
    let came = Came::of(&outcome, |receipt| receipt.changed);
    let again = if args.dry_run { "" } else { " with a new `operation_id`" };
    // The variant service names its own stale cases as rejections; give each
    // the read that fixes it.
    let next = match &came {
        Came::Rejected { code, .. } => match code.as_str() {
            "stale_variant_revision" | "stale_source_epoch" => Some(format!(
                "{NEXT_VARIANTS}, pass the variant's current `revision` as `expected_variant_revision` and the unit's `source_epoch` as `expected_source_epoch`, and call `segment_variant_edit` again{again}."
            )),
            "unknown_variant" | "variant_not_in_unit" => Some(format!(
                "{NEXT_VARIANTS} and pass one of its `variant_id`s, then call `segment_variant_edit` again{again}."
            )),
            _ => None,
        },
        _ => None,
    };
    let stale = (
        &*format!("A variant of segment {unit_id} has been changed since it was read;"),
        "Read the unit's forms again with segment_variants and pass their current revisions",
    );
    outcome_result("segment_variant_edit", envelope, came, stale, args.dry_run).map_err(
        |mut failure| {
            if let Some(next) = next {
                failure.next = next;
            }
            failure
        },
    )
}
