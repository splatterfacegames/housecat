use std::io::Read;
use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::SegmentRepository;
use housecat_core::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceiptV2, BatchSegmentEditRequestV2,
    BatchSegmentPatchV2, EditReceipt, EditReceiptV2, EditSegmentRequest, EditSegmentRequestV2,
    FieldChange, GridPropagationGroupV2, GridPropagationRequestV2, NewNote, NoteType,
    OperationId, ResumeBatchOperationRequest, ResumedBatchOutcome, RevisionToken, SegmentPatch,
    SegmentPatchV2, SegmentStatus, TargetChangeV2, UndoSegmentBatchRequestV2,
    EditDocumentVariantRequest, VariantContent,
};
use housecat_core::services::batch_edit::{
    apply_grid_propagation_v2, apply_segment_batch_v2, resume_batch_operation_v2,
    undo_segment_batch_v2,
};
use housecat_core::services::confirm::{confirm_segment, ConfirmRequest};
use housecat_core::services::edit::{apply_edit, apply_edit_v2};
use housecat_core::services::tm_write::ConfirmTmPolicy;
use housecat_core::services::find_replace::{
    build_pattern, replace_in_project, ReplaceOptions, ReplaceReport,
};
use serde::{Deserialize, Serialize};

use super::Runtime;

const CLI_ACTOR_ID: &str = "cli:local";

#[derive(Args)]
pub struct SegmentArgs {
    #[command(subcommand)]
    cmd: SegmentCommand,
}

#[derive(Subcommand)]
enum SegmentCommand {
    /// Get a segment by ID
    Get { id: String },
    /// List segments in a project (optionally filtered by status)
    List {
        project_id: String,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        file_id: Option<String>,
    },
    /// Update a segment's target text
    UpdateTarget {
        id: String,
        target: String,
        #[arg(long, default_value = "draft")]
        status: String,
        /// Revision returned by the read this edit is based on
        #[arg(long)]
        expected_revision: i64,
        /// Stable retry identity (generated and printed when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
    },
    /// Confirm a segment: mark it reviewed and file it in the project TM
    Confirm {
        id: String,
        /// Revision returned by the read this confirm is based on
        #[arg(long)]
        expected_revision: i64,
        /// Stable retry identity (generated and printed when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
        /// File the unit in this project TM instead of the one the project's
        /// links resolve to. A Master, Reference, unlinked or read-only
        /// memory is refused and the confirm does not happen.
        #[arg(long)]
        tm_id: Option<Uuid>,
    },
    /// List every editable variant (plural form) of a segment
    Variants { id: String },
    /// Edit one variant (plural form) of a segment
    ///
    /// A plural entry has one variant per `msgstr[N]`; every one of them is
    /// editable through this, including the form the legacy single-string
    /// target projects onto. `segment variants` prints the identities and
    /// both expected tokens this needs.
    EditVariant {
        /// Segment (unit) UUID
        id: String,
        /// The variant's persistent UUID, from `segment variants`
        #[arg(long)]
        variant_id: Uuid,
        /// New text for this form
        #[arg(long)]
        text: String,
        /// Revision of this variant, from the read this edit is based on
        #[arg(long)]
        expected_variant_revision: i64,
        /// Source epoch of the unit, from the same read
        #[arg(long)]
        expected_source_epoch: i64,
        /// Stable retry identity (generated when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
    },
    /// Lock/unlock a segment
    Lock {
        id: String,
        #[arg(short = 'l', long)]
        lock: bool,
        /// Revision returned by the read this edit is based on
        #[arg(long)]
        expected_revision: i64,
        /// Stable retry identity (generated and printed when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
    },
    /// Get segment with surrounding context
    Context { id: String },
    /// Add a note to a segment
    Note {
        segment_id: String,
        content: String,
        #[arg(long, default_value = "comment")]
        note_type: String,
        /// Revision returned by the read this edit is based on
        #[arg(long)]
        expected_revision: i64,
        /// Stable retry identity (generated and printed when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
    },
    /// Find and replace across segments
    Find {
        project_id: String,
        /// Text to find
        find: String,
        /// Text to replace with (omit for find-only)
        #[arg(long)]
        replace: Option<String>,
        /// Use regex pattern
        #[arg(long)]
        regex: bool,
        /// Case sensitive
        #[arg(long)]
        case_sensitive: bool,
        /// Search source text too
        #[arg(long)]
        source: bool,
    },
    /// Get project segment stats
    Stats { project_id: String },
    /// Schema-2 edit with an explicit target presence (--set TEXT or --unset)
    EditV2(EditV2Args),
    /// Schema-2 direct propagation from a JSON request file (presence-aware receipt)
    BatchV2 {
        /// Path to a JSON request `{operation_id?, project_id, intent, changes}`; `-` reads stdin
        #[arg(long)]
        request: PathBuf,
    },
    /// Schema-2 grid propagation from a JSON request file (fills absent recipients only)
    GridV2 {
        /// Path to a JSON request `{operation_id?, project_id, scope_file_id?, groups}`; `-` reads stdin
        #[arg(long)]
        request: PathBuf,
    },
    /// Schema-2 exact undo of a propagation; the receipt carries target presence
    UndoV2 {
        project_id: String,
        /// The propagation to undo
        original_operation_id: Uuid,
        /// Stable retry identity (generated and printed when omitted)
        #[arg(long)]
        operation_id: Option<Uuid>,
    },
    /// Replay a known batch dispatch under its stored schema (outcome is schema-tagged)
    ResumeV2 {
        project_id: String,
        operation_id: Uuid,
    },
}

/// `--set` and `--unset` are the only two ways to state what happens to the
/// target; exactly one is required so presence is never defaulted or derived.
#[derive(Args)]
#[command(group(ArgGroup::new("presence").required(true).args(["set", "unset"])))]
pub struct EditV2Args {
    id: String,
    /// Set the target to this text; an empty string is a present, intentionally empty target
    #[arg(long)]
    set: Option<String>,
    /// Remove the target entirely (absent / untranslated)
    #[arg(long)]
    unset: bool,
    /// New status; omitted keeps the stored status
    #[arg(long)]
    status: Option<String>,
    /// Revision returned by the read this edit is based on
    #[arg(long)]
    expected_revision: i64,
    /// Stable retry identity (generated and printed when omitted)
    #[arg(long)]
    operation_id: Option<Uuid>,
}

/// Schema-2 direct propagation as written by a caller: the core request minus
/// `actor_id` (the adapter owns attribution) with an optional retry identity.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CliBatchRequestV2 {
    #[serde(default)]
    operation_id: Option<OperationId>,
    project_id: Uuid,
    intent: BatchEditIntent,
    changes: Vec<BatchSegmentPatchV2>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CliGridRequestV2 {
    #[serde(default)]
    operation_id: Option<OperationId>,
    project_id: Uuid,
    #[serde(default)]
    scope_file_id: Option<Uuid>,
    groups: Vec<GridPropagationGroupV2>,
}

fn read_request_json<T: serde::de::DeserializeOwned>(path: &PathBuf) -> anyhow::Result<T> {
    let raw = if path.as_os_str() == "-" {
        let mut buffer = String::new();
        std::io::stdin().read_to_string(&mut buffer)?;
        buffer
    } else {
        std::fs::read_to_string(path)
            .map_err(|error| anyhow::anyhow!("cannot read request {}: {error}", path.display()))?
    };
    serde_json::from_str(&raw).map_err(|error| anyhow::anyhow!("invalid request JSON: {error}"))
}

fn parse_status(s: &str) -> anyhow::Result<SegmentStatus> {
    match s {
        "draft" => Ok(SegmentStatus::Draft),
        "translated" => Ok(SegmentStatus::Translated),
        "reviewed" => Ok(SegmentStatus::Reviewed),
        "approved" => Ok(SegmentStatus::Approved),
        "rejected" => Ok(SegmentStatus::Rejected),
        _ => anyhow::bail!("invalid segment status {s:?}"),
    }
}

fn parse_note_type(s: &str) -> anyhow::Result<NoteType> {
    match s {
        "comment" => Ok(NoteType::Comment),
        "instruction" => Ok(NoteType::Instruction),
        "warning" => Ok(NoteType::Warning),
        "context" => Ok(NoteType::Context),
        _ => anyhow::bail!("invalid segment note type {s:?}"),
    }
}

#[derive(Serialize)]
struct CliEditOutput {
    operation_id: OperationId,
    outcome: ApplyOutcome<EditReceipt>,
}

fn apply_cli_edit(
    rt: &Runtime,
    operation_id: Option<Uuid>,
    segment_id: Uuid,
    expected_revision: i64,
    patch: SegmentPatch,
) -> anyhow::Result<()> {
    let operation_id = OperationId(operation_id.unwrap_or_else(Uuid::new_v4));
    let request = EditSegmentRequest {
        operation_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
        segment_id,
        expected_revision: RevisionToken(expected_revision),
        patch,
        draft_key: None,
    };
    let outcome = apply_edit(&rt.db, &request).map_err(|error| anyhow::anyhow!(error))?;
    let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
    println!("{}", serde_json::to_string_pretty(&CliEditOutput {
        operation_id,
        outcome,
    })?);
    if applied {
        Ok(())
    } else {
        anyhow::bail!("segment edit was not applied")
    }
}

// -- Schema 2 -----------------------------------------------------------------
//
// Same stdout/exit convention as `apply_cli_edit` above: the envelope is
// always printed, exit 0 only for `applied`, a conflict or rejection is an
// outcome on stdout with a nonzero exit, and decode/argument failures never
// reach stdout.

#[derive(Serialize)]
struct CliEditOutputV2 {
    operation_id: OperationId,
    outcome: ApplyOutcome<EditReceiptV2>,
}

#[derive(Serialize)]
struct CliBatchOutputV2 {
    operation_id: OperationId,
    outcome: ApplyOutcome<BatchEditReceiptV2>,
}

#[derive(Serialize)]
struct CliResumeOutputV2 {
    operation_id: OperationId,
    outcome: ResumedBatchOutcome,
}

fn finish_outcome<T: Serialize>(output: &T, applied: bool, what: &str) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(output)?);
    if applied {
        Ok(())
    } else {
        anyhow::bail!("{what} was not applied")
    }
}

fn apply_cli_edit_v2(rt: &Runtime, args: &EditV2Args) -> anyhow::Result<()> {
    let segment_id = Uuid::parse_str(&args.id)?;
    let target = match (&args.set, args.unset) {
        (Some(text), false) => TargetChangeV2::Set(text.clone()),
        (None, true) => TargetChangeV2::Unset,
        // clap's required, exclusive group makes the other arms unreachable.
        _ => anyhow::bail!("exactly one of --set or --unset is required"),
    };
    let status = match &args.status {
        Some(raw) => FieldChange::Set(parse_status(raw)?),
        None => FieldChange::Keep,
    };
    let operation_id = OperationId(args.operation_id.unwrap_or_else(Uuid::new_v4));
    let outcome = apply_edit_v2(&rt.db, &EditSegmentRequestV2 {
        operation_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
        segment_id,
        expected_revision: RevisionToken(args.expected_revision),
        patch: SegmentPatchV2 {
            target,
            status,
            ..SegmentPatchV2::default()
        },
        draft_key: None,
    })
    .map_err(|error| anyhow::anyhow!(error))?;
    let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
    finish_outcome(&CliEditOutputV2 { operation_id, outcome }, applied, "segment edit")
}

fn apply_cli_batch_v2(rt: &Runtime, path: &PathBuf) -> anyhow::Result<()> {
    let request: CliBatchRequestV2 = read_request_json(path)?;
    let operation_id = request
        .operation_id
        .unwrap_or_else(|| OperationId(Uuid::new_v4()));
    let outcome = apply_segment_batch_v2(&rt.db, &BatchSegmentEditRequestV2 {
        operation_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
        intent: request.intent,
        project_id: request.project_id,
        changes: request.changes,
    })
    .map_err(|error| anyhow::anyhow!(error))?;
    let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
    finish_outcome(&CliBatchOutputV2 { operation_id, outcome }, applied, "segment batch")
}

fn apply_cli_grid_v2(rt: &Runtime, path: &PathBuf) -> anyhow::Result<()> {
    let request: CliGridRequestV2 = read_request_json(path)?;
    let operation_id = request
        .operation_id
        .unwrap_or_else(|| OperationId(Uuid::new_v4()));
    let outcome = apply_grid_propagation_v2(&rt.db, &GridPropagationRequestV2 {
        operation_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
        project_id: request.project_id,
        scope_file_id: request.scope_file_id,
        groups: request.groups,
    })
    .map_err(|error| anyhow::anyhow!(error))?;
    let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
    finish_outcome(&CliBatchOutputV2 { operation_id, outcome }, applied, "grid propagation")
}

fn apply_cli_undo_v2(
    rt: &Runtime,
    project_id: &str,
    original_operation_id: Uuid,
    operation_id: Option<Uuid>,
) -> anyhow::Result<()> {
    let project_id = Uuid::parse_str(project_id)?;
    let operation_id = OperationId(operation_id.unwrap_or_else(Uuid::new_v4));
    let outcome = undo_segment_batch_v2(&rt.db, &UndoSegmentBatchRequestV2 {
        operation_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
        project_id,
        original_operation_id: OperationId(original_operation_id),
    })
    .map_err(|error| anyhow::anyhow!(error))?;
    let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
    finish_outcome(&CliBatchOutputV2 { operation_id, outcome }, applied, "batch undo")
}

fn apply_cli_resume_v2(rt: &Runtime, project_id: &str, operation_id: Uuid) -> anyhow::Result<()> {
    let project_id = Uuid::parse_str(project_id)?;
    let operation_id = OperationId(operation_id);
    let outcome = resume_batch_operation_v2(&rt.db, &ResumeBatchOperationRequest {
        operation_id,
        project_id,
        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
    })
    .map_err(|error| anyhow::anyhow!(error))?;
    let applied = match &outcome {
        ResumedBatchOutcome::V1(outcome) => matches!(outcome, ApplyOutcome::Applied { .. }),
        ResumedBatchOutcome::V2(outcome) => matches!(outcome, ApplyOutcome::Applied { .. }),
    };
    finish_outcome(&CliResumeOutputV2 { operation_id, outcome }, applied, "batch resume")
}

impl SegmentArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = SegmentRepository::new(&rt.db);
        match &self.cmd {
            SegmentCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let seg = repo.get_segment(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&seg)?);
            }
            SegmentCommand::List { project_id, status, file_id } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let segments = if let Some(s) = status {
                    repo.list_segments_by_status(&p_uuid, parse_status(s)?)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                } else if let Some(fid) = file_id {
                    let f_uuid = Uuid::parse_str(fid)?;
                    repo.list_segments_by_file(&f_uuid)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                } else {
                    repo.list_segments_by_project(&p_uuid)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                };
                // For large projects, output a summary by default
                if segments.len() > 50 {
                    let total = segments.len();
                    let translated = segments.iter().filter(|s| s.target_present).count();
                    let approved = segments.iter().filter(|s| matches!(s.status, SegmentStatus::Approved)).count();
                    println!("{}", serde_json::json!({
                        "count": total,
                        "translated": translated,
                        "approved": approved,
                        "locked": segments.iter().filter(|s| s.locked).count(),
                    }));
                } else {
                    println!("{}", serde_json::to_string_pretty(&segments)?);
                }
            }
            SegmentCommand::UpdateTarget { id, target, status, expected_revision, operation_id } => {
                let uuid = Uuid::parse_str(id)?;
                apply_cli_edit(rt, *operation_id, uuid, *expected_revision, SegmentPatch {
                    target: FieldChange::Set(target.clone()),
                    status: FieldChange::Set(parse_status(status)?),
                    ..SegmentPatch::default()
                })?;
            }
            SegmentCommand::Confirm { id, expected_revision, operation_id, tm_id } => {
                // Confirming is not an ordinary edit: it also teaches the
                // project memory, on the same transaction. `services::confirm`
                // is that operation, and the desktop command and the MCP
                // `segment_confirm` tool call exactly this.
                let uuid = Uuid::parse_str(id)?;
                let receipt = confirm_segment(&rt.db, &ConfirmRequest {
                    target: None,
                    segment_id: uuid,
                    actor_id: ActorId(CLI_ACTOR_ID.to_string()),
                    operation_id: OperationId(operation_id.unwrap_or_else(Uuid::new_v4)),
                    expected_revision: Some(RevisionToken(*expected_revision)),
                    policy: tm_id.map(|tm_id| ConfirmTmPolicy::ProjectResource { tm_id }),
                })
                .map_err(|error| anyhow::anyhow!("{}", error))?;
                println!("{}", serde_json::to_string_pretty(&receipt)?);
            }
            SegmentCommand::Variants { id } => {
                // `services::variant` is the one authority for what the forms
                // of a unit are; the desktop and MCP surfaces read exactly this.
                let uuid = Uuid::parse_str(id)?;
                let variants = housecat_core::services::variant::read_unit_variants(&rt.db, uuid)
                    .map_err(|error| anyhow::anyhow!("{}", error))?;
                println!("{}", serde_json::to_string_pretty(&variants)?);
            }
            SegmentCommand::EditVariant {
                id,
                variant_id,
                text,
                expected_variant_revision,
                expected_source_epoch,
                operation_id,
            } => {
                let uuid = Uuid::parse_str(id)?;
                let unit = housecat_core::services::variant::read_unit_variants(&rt.db, uuid)
                    .map_err(|error| anyhow::anyhow!("{}", error))?
                    .ok_or_else(|| anyhow::anyhow!("segment {uuid} has no editable variants"))?;
                let outcome = housecat_core::services::variant::edit_document_variant(
                    &rt.db,
                    &EditDocumentVariantRequest {
                        operation_id: OperationId(operation_id.unwrap_or_else(Uuid::new_v4)),
                        actor_id: ActorId(CLI_ACTOR_ID.to_string()),
                        file_id: unit.unit.file_id,
                        unit_id: uuid,
                        variant_id: *variant_id,
                        content: VariantContent::text(text.clone()),
                        expected_variant_revision: RevisionToken(*expected_variant_revision),
                        expected_source_epoch: RevisionToken(*expected_source_epoch),
                        draft_key: None,
                    },
                )
                .map_err(|error| anyhow::anyhow!("{}", error))?;
                println!("{}", serde_json::to_string_pretty(&outcome)?);
            }
            SegmentCommand::Lock { id, lock, expected_revision, operation_id } => {
                let uuid = Uuid::parse_str(id)?;
                apply_cli_edit(rt, *operation_id, uuid, *expected_revision, SegmentPatch {
                    locked: FieldChange::Set(*lock),
                    ..SegmentPatch::default()
                })?;
            }
            SegmentCommand::Context { id } => {
                let uuid = Uuid::parse_str(id)?;
                let result = repo.get_segment_with_context(&uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Segment not found"))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "previous": result.0,
                    "current": result.1,
                    "next": result.2,
                }))?);
            }
            SegmentCommand::Note {
                segment_id,
                content,
                note_type,
                expected_revision,
                operation_id,
            } => {
                let uuid = Uuid::parse_str(segment_id)?;
                apply_cli_edit(rt, *operation_id, uuid, *expected_revision, SegmentPatch {
                    append_note: Some(NewNote {
                        content: content.clone(),
                        note_type: parse_note_type(note_type)?,
                    }),
                    ..SegmentPatch::default()
                })?;
            }
            SegmentCommand::Find { project_id, find, replace, regex, case_sensitive, source } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let segments = repo.list_segments_by_project(&p_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let pattern = build_pattern(find, *regex, *case_sensitive)
                    .map_err(|e| anyhow::anyhow!("Invalid pattern: {}", e))?;

                let mut matches = Vec::new();
                for segment in &segments {
                    // Search target
                    for m in pattern.find_iter(&segment.target) {
                        matches.push(serde_json::json!({
                            "segment_id": segment.id.to_string(),
                            "segment_index": segment.index,
                            "field": "target",
                            "matched": m.as_str(),
                        }));
                    }
                    // Search source if requested
                    if *source {
                        for m in pattern.find_iter(&segment.source) {
                            matches.push(serde_json::json!({
                                "segment_id": segment.id.to_string(),
                                "segment_index": segment.index,
                                "field": "source",
                                "matched": m.as_str(),
                            }));
                        }
                    }
                }
                // `--replace` goes through the shared service: one journaled
                // schema-2 edit per changed segment carrying the exact pair,
                // absent targets untouched, an emptied target present-empty.
                let report = match replace {
                    Some(repl) => replace_in_project(
                        &rt.db,
                        &ActorId(CLI_ACTOR_ID.to_string()),
                        p_uuid,
                        &pattern,
                        repl,
                        ReplaceOptions::default(),
                    )
                    .map_err(|e| anyhow::anyhow!("{}", e))?,
                    None => ReplaceReport::default(),
                };
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "total_matches": matches.len(),
                    "replaced": report.applied.len(),
                    "matches": matches,
                    "replacements": report.applied,
                    "skipped": report.skipped,
                }))?);
            }
            SegmentCommand::Stats { project_id } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let stats = repo.get_project_stats(&p_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "total": stats.total,
                    "translated": stats.translated,
                    "reviewed": stats.reviewed,
                    "approved": stats.approved,
                    "locked": stats.locked,
                    "progress": stats.progress(),
                }))?);
            }
            SegmentCommand::EditV2(args) => apply_cli_edit_v2(rt, args)?,
            SegmentCommand::BatchV2 { request } => apply_cli_batch_v2(rt, request)?,
            SegmentCommand::GridV2 { request } => apply_cli_grid_v2(rt, request)?,
            SegmentCommand::UndoV2 {
                project_id,
                original_operation_id,
                operation_id,
            } => apply_cli_undo_v2(rt, project_id, *original_operation_id, *operation_id)?,
            SegmentCommand::ResumeV2 {
                project_id,
                operation_id,
            } => apply_cli_resume_v2(rt, project_id, *operation_id)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod find_replace_tests {
    //! Packet L00-02, item 1: `segment find --replace` persists the pair
    //! through the shared service. Assertions read the rows back.

    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use housecat_core::db::ProjectRepository;
    use housecat_core::models::{FileFormat, FileStats, LanguageCode, Project, ProjectFile, Segment, TargetState};
    use housecat_core::{AppState, Database};

    fn runtime() -> Runtime {
        let db = Arc::new(Database::in_memory().expect("in-memory database"));
        Runtime {
            state: AppState { db: Arc::clone(&db) },
            db,
        }
    }

    /// One project, one file, segment 0 present "x", segment 1 absent.
    /// Presence is stated on the model; nothing derives it.
    fn seed(db: &Database) -> Uuid {
        let project = Project::new(
            "FR".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("fr"),
            std::path::PathBuf::from("."),
        );
        let projects = ProjectRepository::new(db);
        projects.create_project(&project).unwrap();
        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "f.json".into(),
            format: FileFormat::Json,
            relative_path: "f.json".into(),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: Default::default(),
        };
        projects.add_file(&file).unwrap();
        let mut present = Segment::new(file.id, project.id, 0, "source".into());
        present.set_target_state(TargetState::present("x".into()));
        let absent = Segment::new(file.id, project.id, 1, "source".into());
        SegmentRepository::new(db).bulk_insert_segments(&[present, absent]).unwrap();
        project.id
    }

    #[tokio::test]
    async fn replace_persists_present_empty_through_a_journaled_edit() {
        let rt = runtime();
        let project = seed(&rt.db);
        SegmentArgs {
            cmd: SegmentCommand::Find {
                project_id: project.to_string(),
                find: "x".into(),
                replace: Some(String::new()),
                regex: false,
                case_sensitive: true,
                source: false,
            },
        }
        .run(&rt)
        .await
        .unwrap();
        let conn = rt.db.get().unwrap();
        let rows: Vec<(i64, String, i64, i64)> = conn
            .prepare("SELECT idx, target, target_present, edit_revision FROM segments WHERE project_id = ? ORDER BY idx")
            .unwrap()
            .query_map([project.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows, vec![(0, String::new(), 1, 1), (1, String::new(), 0, 0)]);
        let (count, actor, schema): (i64, String, i64) = conn
            .query_row(
                "SELECT COUNT(*), MIN(actor_id), MIN(request_schema) FROM operations",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((count, actor.as_str(), schema), (1, CLI_ACTOR_ID, 2));
    }
}

#[cfg(test)]
mod tests {
    //! L04-05 item 3: the CLI `segment confirm` reaches
    //! `services::confirm::confirm_segment`, and the stored units say what it
    //! wrote. Assertions read the memory back rather than trusting a return
    //! value.

    use super::*;

    use std::collections::HashMap;
    use std::path::PathBuf;

    use housecat_core::db::{Database, ProjectRepository, TmRepository};
    use housecat_core::models::{
        FileFormat, FileStats, LanguageCode, Project, ProjectFile, Segment, TmType,
        TranslationMemory, TranslationUnit,
    };

    /// A project, a file, a linked writable project TM and one translated
    /// segment; returns `(segment_id, tm_id)`.
    fn seed(db: &Database) -> (Uuid, Uuid) {
        let project = Project::new(
            "JA".into(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            PathBuf::from("."),
        );
        let project_repo = ProjectRepository::new(db);
        project_repo.create_project(&project).unwrap();

        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "f.txt".into(),
            format: FileFormat::Txt,
            relative_path: PathBuf::from("f.txt"),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: HashMap::new(),
        };
        project_repo.add_file(&file).unwrap();

        let mut tm = TranslationMemory::new_master(
            "Project TM".into(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        TmRepository::new(db).create_tm(&tm).unwrap();
        project_repo.link_tm(&project.id, &tm.id, 0, false).unwrap();

        let mut segment = Segment::new(file.id, project.id, 0, "きらい".into());
        segment.set_target("I hate you.".into());
        SegmentRepository::new(db)
            .bulk_insert_segments(std::slice::from_ref(&segment))
            .unwrap();

        (segment.id, tm.id)
    }

    /// The units actually stored in `tm_id`, read straight back out of the
    /// memory through the export snapshot (one read, no search filters).
    fn stored_units(db: &Database, tm_id: &Uuid) -> Vec<TranslationUnit> {
        TmRepository::new(db)
            .export_snapshot(tm_id)
            .unwrap()
            .map(|(_, units)| units)
            .unwrap_or_default()
    }

    fn status_of(db: &Database, segment_id: &Uuid) -> String {
        format!(
            "{:?}",
            SegmentRepository::new(db)
                .get_segment(segment_id)
                .unwrap()
                .unwrap()
                .status
        )
    }

    /// The same project as `seed`, but recorded the way every project in the
    /// wild actually is: memories named only in `settings.tm_ids`, no link
    /// rows. Opening the database adopts them.
    fn seed_legacy(db: &Database) -> (Uuid, Uuid) {
        let (segment, tm) = seed(db);
        {
            let conn = db.get().unwrap();
            let project: String = conn
                .query_row(
                    "SELECT project_id FROM segments WHERE id = ?",
                    [segment.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            // Undo the link and record the memory the old way instead.
            conn.execute(
                "DELETE FROM project_tm_links WHERE project_id = ?",
                [project.as_str()],
            )
            .unwrap();
            conn.execute(
                "UPDATE projects SET settings = ?2 WHERE id = ?1",
                [
                    project,
                    serde_json::json!({ "tm_ids": [tm.to_string()] }).to_string(),
                ],
            )
            .unwrap();
        }
        housecat_core::db::run_migrations(db).unwrap();
        (segment, tm)
    }

    /// The end-to-end assertion L04-05 could not make, through the CLI
    /// adapter: adoption on open, then a confirm that actually learns.
    #[tokio::test]
    async fn cli_confirm_learns_in_an_adopted_pre_existing_project() {
        let rt = Runtime::in_memory();
        let (segment, tm) = seed_legacy(&rt.db);

        SegmentArgs {
            cmd: SegmentCommand::Confirm {
                id: segment.to_string(),
                expected_revision: 0,
                operation_id: None,
                tm_id: None,
            },
        }
        .run(&rt)
        .await
        .unwrap();

        let units = stored_units(&rt.db, &tm);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0].target, "I hate you.");
        assert_eq!(units[0].created_by.as_deref(), Some("cli:local"));
        assert_eq!(status_of(&rt.db, &segment), "Reviewed");
    }

    #[tokio::test]
    async fn cli_confirm_learns_one_unit_in_the_project_tm() {
        let rt = Runtime::in_memory();
        let (segment, tm) = seed(&rt.db);

        SegmentArgs {
            cmd: SegmentCommand::Confirm {
                id: segment.to_string(),
                expected_revision: 0,
                operation_id: None,
                tm_id: None,
            },
        }
        .run(&rt)
        .await
        .unwrap();

        let units = stored_units(&rt.db, &tm);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0].tm_id, tm);
        assert_eq!(units[0].source, "きらい");
        assert_eq!(units[0].target, "I hate you.");
        assert_eq!(units[0].origin.as_deref(), Some("confirm"));
        assert_eq!(units[0].created_by.as_deref(), Some("cli:local"));
        let props = &units[0].metadata.properties;
        assert_eq!(props["confirm.segment_id"], segment.to_string());
        assert_eq!(props["confirm.revision"], "1");
        assert!(props.contains_key("confirm.operation_id"));
        assert!(props.contains_key("confirm.file_id"));

        assert_eq!(status_of(&rt.db, &segment), "Reviewed");
    }

    /// A named destination is checked, not chosen: a Master memory fails the
    /// confirm and the status change goes back with it.
    #[tokio::test]
    async fn cli_confirm_into_a_master_tm_is_refused_and_rolls_back() {
        let rt = Runtime::in_memory();
        let (segment, tm) = seed(&rt.db);
        let master = TranslationMemory::new_master(
            "Master".into(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        TmRepository::new(&rt.db).create_tm(&master).unwrap();

        let error = SegmentArgs {
            cmd: SegmentCommand::Confirm {
                id: segment.to_string(),
                expected_revision: 0,
                operation_id: None,
                tm_id: Some(master.id),
            },
        }
        .run(&rt)
        .await
        .unwrap_err();
        assert!(error.to_string().contains("Master"), "{error}");

        assert!(stored_units(&rt.db, &tm).is_empty());
        assert!(stored_units(&rt.db, &master.id).is_empty());
        assert_eq!(status_of(&rt.db, &segment), "Translated");
    }
}
