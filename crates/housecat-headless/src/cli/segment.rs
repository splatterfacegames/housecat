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
};
use housecat_core::services::batch_edit::{
    apply_grid_propagation_v2, apply_segment_batch_v2, resume_batch_operation_v2,
    undo_segment_batch_v2,
};
use housecat_core::services::edit::{apply_edit, apply_edit_v2};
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
    /// Confirm a segment (mark reviewed)
    Confirm {
        id: String,
        /// Revision returned by the read this edit is based on
        #[arg(long)]
        expected_revision: i64,
        /// Stable retry identity (generated and printed when omitted)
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
                    let translated = segments.iter().filter(|s| !s.target.is_empty()).count();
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
            SegmentCommand::Confirm { id, expected_revision, operation_id } => {
                let uuid = Uuid::parse_str(id)?;
                apply_cli_edit(rt, *operation_id, uuid, *expected_revision, SegmentPatch {
                    status: FieldChange::Set(SegmentStatus::Reviewed),
                    ..SegmentPatch::default()
                })?;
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

                let pattern = if *regex {
                    if *case_sensitive {
                        regex::Regex::new(find)
                    } else {
                        regex::Regex::new(&format!("(?i){}", find))
                    }
                } else {
                    if *case_sensitive {
                        regex::Regex::new(&regex::escape(find))
                    } else {
                        regex::Regex::new(&format!("(?i){}", &regex::escape(find)))
                    }
                }.map_err(|e| anyhow::anyhow!("Invalid pattern: {}", e))?;

                let mut matches = Vec::new();
                let mut replaced = 0u32;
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
                    // Apply replacement if --replace given
                    if let Some(repl) = replace {
                        if pattern.is_match(&segment.target) {
                            let new_target = pattern.replace_all(&segment.target, repl.as_str()).to_string();
                            repo.update_segment_target(&segment.id, &new_target, segment.status.clone())
                                .map_err(|e| anyhow::anyhow!("{}", e))?;
                            replaced += 1;
                        }
                    }
                }
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "total_matches": matches.len(),
                    "replaced": replaced,
                    "matches": matches,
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
