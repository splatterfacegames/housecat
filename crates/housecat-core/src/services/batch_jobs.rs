//! Batches a translator starts by hand: find and replace everywhere (H-14),
//! pretranslate from the memory and fill repeats (H-13), the history of those
//! batches, and undoing one.
//!
//! Each job is one schema-2 batch operation (`batch_edit`), so it lands as one
//! step in history with one undo, and the undo restores every line's exact
//! earlier text, presence and status, or refuses with no writes if any line
//! changed since.
//!
//! A job is idempotent through its operation id. A caller that may repeat a
//! call passes a `request_key`; the operation id is derived from it, and a
//! repeat finds the operation the first call recorded and returns it instead
//! of running again.

use std::sync::Arc;

use regex::Regex;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::core::{TmContext, TmEngine, TmEngineConfig};
use crate::db::{Commit, Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceiptV2, BatchSegmentEditRequestV2,
    BatchSegmentPatchV2, FieldChange, OperationId, RevisionToken, Segment, SegmentPatchV2,
    SegmentStatus, TargetChangeV2, UndoSegmentBatchRequestV2,
};
use crate::services::batch_edit;
use crate::services::edit::EditServiceError;
use crate::services::find_replace::replace_in_target;
use crate::services::pretranslate::{classify_match, MatchDecision, PreTranslationSettings};

#[derive(Debug, thiserror::Error)]
pub enum BatchJobError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Edit(#[from] EditServiceError),
    #[error("operation serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("there is no project {0}")]
    NoProject(Uuid),
    #[error("there is no segment {0} in this project")]
    NoSegment(Uuid),
    #[error("there is no batch to undo in this project")]
    NothingToUndo,
    #[error("operation {0} is not a batch of this project")]
    NotABatch(Uuid),
}

pub type Result<T> = std::result::Result<T, BatchJobError>;

/// What a job did, or would do.
#[derive(Debug, Clone, Serialize)]
pub struct JobReport {
    /// The batch operation, when one ran (none when nothing matched).
    pub operation_id: Option<OperationId>,
    /// Whether this call ran the batch; false when a repeat found the
    /// operation an earlier call with the same `request_key` recorded.
    pub ran: bool,
    /// "applied", "conflict", "rejected", or "nothing" when no line qualified.
    pub outcome: String,
    /// For a rejection: the code and message.
    pub refusal: Option<(String, String)>,
    /// For a conflict: the lines that changed since they were read.
    pub conflicts: Vec<Uuid>,
    /// Every line the batch changes, in segment order.
    pub lines: Vec<JobLine>,
    /// Lines that matched but were left alone, with why.
    pub skipped: Vec<SkippedLine>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobLine {
    pub segment_id: Uuid,
    pub index: u32,
    pub before: String,
    pub before_present: bool,
    pub after: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkippedLine {
    pub segment_id: Uuid,
    pub index: u32,
    pub reason: String,
}

/// The operation id a job runs under: the caller's, derived from its
/// `request_key` (so a repeat finds the first run), or a fresh one.
pub fn operation_id_for(project_id: Uuid, job: &str, request_key: Option<&str>) -> OperationId {
    match request_key {
        Some(key) => {
            let digest = Sha256::digest(format!("housecat-batch-job\0{project_id}\0{job}\0{key}").as_bytes());
            let mut bytes = [0u8; 16];
            bytes.copy_from_slice(&digest[..16]);
            // A version 4 shape, so it reads as an ordinary random id.
            OperationId(uuid::Builder::from_random_bytes(bytes).into_uuid())
        }
        None => OperationId(Uuid::new_v4()),
    }
}

/// The receipt an operation recorded, if it exists.
fn recorded(db: &Database, operation_id: OperationId) -> Result<Option<ApplyOutcome<BatchEditReceiptV2>>> {
    let conn = db.get()?;
    let outcome: Option<String> = conn
        .query_row("SELECT outcome_json FROM operations WHERE id = ?1", [operation_id.0.to_string()], |row| row.get(0))
        .optional()?;
    Ok(match outcome {
        Some(json) => Some(serde_json::from_str(&json)?),
        None => None,
    })
}

fn report_from(
    operation_id: OperationId,
    ran: bool,
    outcome: &ApplyOutcome<BatchEditReceiptV2>,
    planned: Vec<JobLine>,
    skipped: Vec<SkippedLine>,
) -> JobReport {
    let mut report = JobReport {
        operation_id: Some(operation_id),
        ran,
        outcome: String::new(),
        refusal: None,
        conflicts: Vec::new(),
        lines: planned,
        skipped,
    };
    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            report.outcome = "applied".into();
            if !ran {
                // A replay: the lines are what the batch recorded.
                report.lines = value
                    .changes
                    .iter()
                    .filter(|change| change.changed)
                    .map(|change| JobLine {
                        segment_id: change.segment_id,
                        index: 0,
                        before: change.before.target.clone(),
                        before_present: change.before.target_present,
                        after: change.after.target.clone(),
                    })
                    .collect();
            }
        }
        ApplyOutcome::Conflict { entity_ids } => {
            report.outcome = "conflict".into();
            report.conflicts = entity_ids.clone();
        }
        ApplyOutcome::Rejected { code, message } => {
            report.outcome = "rejected".into();
            report.refusal = Some((code.clone(), message.clone()));
        }
    }
    report
}

fn nothing(skipped: Vec<SkippedLine>) -> JobReport {
    JobReport {
        operation_id: None,
        ran: false,
        outcome: "nothing".into(),
        refusal: None,
        conflicts: Vec::new(),
        lines: Vec::new(),
        skipped,
    }
}

fn require_project(db: &Database, project_id: Uuid) -> Result<crate::models::Project> {
    ProjectRepository::new(db).get_project(&project_id)?.ok_or(BatchJobError::NoProject(project_id))
}

fn in_scope(segment: &Segment, scope_file_id: Option<Uuid>) -> bool {
    scope_file_id.is_none_or(|file| segment.file_id == file)
}

/// Run `changes` as one batch under `operation_id`, or replay what an
/// earlier call under the same id recorded.
#[allow(clippy::too_many_arguments)]
fn run_batch(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    intent: BatchEditIntent,
    operation_id: OperationId,
    changes: Vec<BatchSegmentPatchV2>,
    planned: Vec<JobLine>,
    skipped: Vec<SkippedLine>,
    commit: Commit,
) -> Result<JobReport> {
    if changes.is_empty() {
        return Ok(nothing(skipped));
    }
    let request = BatchSegmentEditRequestV2 { operation_id, actor_id: actor.clone(), intent, project_id, changes };
    let outcome = batch_edit::apply_segment_batch_v2_with(db, &request, commit)?;
    Ok(report_from(operation_id, true, &outcome, planned, skipped))
}

/// Replace `pattern` with `replacement` in every present, unlocked target of
/// the project (or of one file), as one batch.
#[allow(clippy::too_many_arguments)]
pub fn replace_all(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    find: &str,
    pattern: &Regex,
    replacement: &str,
    scope_file_id: Option<Uuid>,
    operation_id: OperationId,
    commit: Commit,
) -> Result<JobReport> {
    require_project(db, project_id)?;
    if let Some(outcome) = recorded(db, operation_id)? {
        return Ok(report_from(operation_id, false, &outcome, Vec::new(), Vec::new()));
    }
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    let (mut changes, mut planned, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for segment in segments.iter().filter(|segment| in_scope(segment, scope_file_id)) {
        let Some(next) = replace_in_target(segment, pattern, replacement) else { continue };
        if segment.locked {
            skipped.push(SkippedLine { segment_id: segment.id, index: segment.index, reason: "locked".into() });
            continue;
        }
        let after = next.next.target().to_owned();
        changes.push(BatchSegmentPatchV2 {
            segment_id: segment.id,
            expected_revision: RevisionToken(segment.revision),
            patch: SegmentPatchV2 { target: TargetChangeV2::Set(after.clone()), ..SegmentPatchV2::default() },
        });
        planned.push(JobLine {
            segment_id: segment.id,
            index: segment.index,
            before: segment.target.clone(),
            before_present: segment.target_present,
            after,
        });
    }
    let intent = BatchEditIntent::Replace { find: find.to_string(), replace: replacement.to_string(), scope_file_id };
    run_batch(db, actor, project_id, intent, operation_id, changes, planned, skipped, commit)
}

/// Fill every absent, unlocked target of the project (or of one file) from
/// the memory, as drafts, as one batch. Out-of-voice exacts are never applied
/// and fuzzy matches only when `settings.apply_fuzzy_matches` is set: the
/// same decision as [`crate::services::pretranslate`].
pub fn pretranslate_all(
    db: &Arc<Database>,
    actor: &ActorId,
    project_id: Uuid,
    settings: &PreTranslationSettings,
    scope_file_id: Option<Uuid>,
    operation_id: OperationId,
    commit: Commit,
) -> Result<JobReport> {
    let project = require_project(db, project_id)?;
    if let Some(outcome) = recorded(db, operation_id)? {
        return Ok(report_from(operation_id, false, &outcome, Vec::new(), Vec::new()));
    }
    let tm_ids = {
        let conn = db.get()?;
        crate::services::project_resources::project_tm_ids(&conn, &project_id)?
    };
    let engine = TmEngine::new(
        Arc::clone(db),
        TmEngineConfig { fuzzy_threshold: settings.tm_threshold, ..Default::default() },
    );
    let mut voice_resolver = crate::services::tm_match::VoiceScopeResolver::new(db);
    let voice_settings = project.settings.voice.clone();
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    let (mut changes, mut planned, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for segment in segments.iter().filter(|segment| in_scope(segment, scope_file_id)) {
        if segment.target_present {
            continue;
        }
        if segment.locked {
            skipped.push(SkippedLine { segment_id: segment.id, index: segment.index, reason: "locked".into() });
            continue;
        }
        let voice = if voice_settings.enabled {
            Some(crate::core::VoiceLookup {
                scope: voice_resolver.scope_for_segment(segment).map_err(|error| {
                    BatchJobError::Edit(EditServiceError::Participant(error.to_string()))
                })?,
                out_of_scope_penalty: voice_settings.out_of_scope_penalty,
            })
        } else {
            None
        };
        let context = TmContext {
            preceding_source: None,
            following_source: None,
            project_id,
            include_project_tm: true,
            fuzzy_threshold: Some(settings.tm_threshold),
            max_results: Some(1),
            voice,
        };
        let found = engine
            .find_matches(&segment.source, &project.source_lang, &project.target_lang, &tm_ids, &context)
            .unwrap_or_default();
        let Some(best) = found.first() else {
            skipped.push(SkippedLine { segment_id: segment.id, index: segment.index, reason: "no match".into() });
            continue;
        };
        if classify_match(best.match_type, best.score, settings) == MatchDecision::Skip || best.tu.target.trim().is_empty() {
            skipped.push(SkippedLine {
                segment_id: segment.id,
                index: segment.index,
                reason: format!("best match {}% not applied", best.score),
            });
            continue;
        }
        changes.push(BatchSegmentPatchV2 {
            segment_id: segment.id,
            expected_revision: RevisionToken(segment.revision),
            patch: SegmentPatchV2 {
                target: TargetChangeV2::Set(best.tu.target.clone()),
                status: FieldChange::Set(SegmentStatus::Draft),
                ..SegmentPatchV2::default()
            },
        });
        planned.push(JobLine {
            segment_id: segment.id,
            index: segment.index,
            before: segment.target.clone(),
            before_present: false,
            after: best.tu.target.clone(),
        });
    }
    let intent = BatchEditIntent::Pretranslate { scope_file_id };
    run_batch(db, actor, project_id, intent, operation_id, changes, planned, skipped, commit)
}

/// Copy the translation of `segment_id` into every other line of the project
/// with the same source whose target is absent, as one batch. Present targets
/// are never overwritten and are listed as skipped.
pub fn fill_repeats(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    segment_id: Uuid,
    operation_id: OperationId,
    commit: Commit,
) -> Result<JobReport> {
    require_project(db, project_id)?;
    if let Some(outcome) = recorded(db, operation_id)? {
        return Ok(report_from(operation_id, false, &outcome, Vec::new(), Vec::new()));
    }
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    let donor = segments.iter().find(|segment| segment.id == segment_id).ok_or(BatchJobError::NoSegment(segment_id))?;
    let key = donor.source.trim().to_lowercase();
    let (mut changes, mut planned, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    if donor.target_present && !donor.target.is_empty() {
        for segment in &segments {
            if segment.id == donor.id || segment.source.trim().to_lowercase() != key {
                continue;
            }
            if segment.target_present {
                skipped.push(SkippedLine {
                    segment_id: segment.id,
                    index: segment.index,
                    reason: "has its own translation".into(),
                });
                continue;
            }
            if segment.locked {
                skipped.push(SkippedLine { segment_id: segment.id, index: segment.index, reason: "locked".into() });
                continue;
            }
            changes.push(BatchSegmentPatchV2 {
                segment_id: segment.id,
                expected_revision: RevisionToken(segment.revision),
                patch: SegmentPatchV2 {
                    target: TargetChangeV2::Set(donor.target.clone()),
                    status: FieldChange::Set(SegmentStatus::Draft),
                    ..SegmentPatchV2::default()
                },
            });
            planned.push(JobLine {
                segment_id: segment.id,
                index: segment.index,
                before: segment.target.clone(),
                before_present: false,
                after: donor.target.clone(),
            });
        }
    }
    let intent = BatchEditIntent::Propagation {
        source_segment_id: donor.id,
        source_expected_revision: RevisionToken(donor.revision),
        scope_file_id: None,
    };
    run_batch(db, actor, project_id, intent, operation_id, changes, planned, skipped, commit)
}

/// One batch in a project's history.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryEntry {
    pub operation_id: Uuid,
    /// What it did, in words ("Replace \"a\" with \"b\"", "Pretranslate",
    /// "Fill repeats", "Undo: ...").
    pub label: String,
    /// How many lines it changed.
    pub lines: usize,
    pub committed_at: String,
    pub actor: String,
    /// For an undo, the batch it undid.
    pub undoes: Option<Uuid>,
    /// Whether a later undo has undone it.
    pub undone: bool,
}

/// The project's batches, newest first.
pub fn history(db: &Database, project_id: Uuid) -> Result<Vec<HistoryEntry>> {
    require_project(db, project_id)?;
    let conn = db.get()?;
    let mut statement = conn.prepare(
        "SELECT o.id, o.kind, o.request_json, o.outcome_json, o.committed_at, o.actor_id
         FROM operation_dispatches d JOIN operations o ON o.id = d.operation_id
         WHERE d.project_id = ?1 AND d.state = 'completed' AND o.request_schema = 2
           AND o.kind IN ('edit_segment_batch', 'edit_segment_grid_batch', 'undo_segment_batch')
         ORDER BY o.committed_at DESC, o.id DESC",
    )?;
    let rows = statement
        .query_map(params![project_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut entries = Vec::new();
    for (id, kind, request_json, outcome_json, committed_at, actor) in rows {
        let outcome: ApplyOutcome<BatchEditReceiptV2> = match serde_json::from_str(&outcome_json) {
            Ok(outcome) => outcome,
            Err(_) => continue,
        };
        let ApplyOutcome::Applied { value, .. } = outcome else { continue };
        let lines = value.changes.iter().filter(|change| change.changed).count();
        let request: serde_json::Value = serde_json::from_str(&request_json)?;
        let (label, undoes) = match kind.as_str() {
            "undo_segment_batch" => {
                let original = request["original_operation_id"].as_str().and_then(|id| Uuid::parse_str(id).ok());
                ("Undo".to_string(), original)
            }
            "edit_segment_grid_batch" => ("Fill repeats".to_string(), None),
            _ => {
                let intent: Option<BatchEditIntent> = serde_json::from_value(request["intent"].clone()).ok();
                (intent.map(|intent| intent.label()).unwrap_or_else(|| "Batch".to_string()), None)
            }
        };
        entries.push(HistoryEntry {
            operation_id: Uuid::parse_str(&id).unwrap_or_default(),
            label,
            lines,
            committed_at,
            actor,
            undoes,
            undone: false,
        });
    }
    let undone: Vec<Uuid> = entries.iter().filter_map(|entry| entry.undoes).collect();
    for entry in &mut entries {
        entry.undone = undone.contains(&entry.operation_id);
    }
    // Name what each undo undid.
    let labels: Vec<(Uuid, String)> = entries.iter().map(|entry| (entry.operation_id, entry.label.clone())).collect();
    for entry in &mut entries {
        if let Some(original) = entry.undoes {
            if let Some((_, label)) = labels.iter().find(|(id, _)| *id == original) {
                entry.label = format!("Undo: {label}");
            }
        }
    }
    Ok(entries)
}

/// Undo a batch: `original`, or, when it is `None`, the newest batch of the
/// project that is not an undo and has not been undone.
pub fn undo(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    original: Option<Uuid>,
    operation_id: OperationId,
    commit: Commit,
) -> Result<(Uuid, ApplyOutcome<BatchEditReceiptV2>)> {
    let entries = history(db, project_id)?;
    let original = match original {
        Some(id) => {
            if !entries.iter().any(|entry| entry.operation_id == id && entry.undoes.is_none()) {
                return Err(BatchJobError::NotABatch(id));
            }
            id
        }
        None => entries
            .iter()
            .find(|entry| entry.undoes.is_none() && !entry.undone)
            .map(|entry| entry.operation_id)
            .ok_or(BatchJobError::NothingToUndo)?,
    };
    if let Some(outcome) = recorded(db, operation_id)? {
        return Ok((original, outcome));
    }
    let request = UndoSegmentBatchRequestV2 {
        operation_id,
        actor_id: actor.clone(),
        project_id,
        original_operation_id: OperationId(original),
    };
    Ok((original, batch_edit::undo_segment_batch_v2_with(db, &request, commit)?))
}
