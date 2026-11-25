//! Checkpoints (journey H-26): save every line's translation, presence and
//! status with a note; list them; compare one with now, line by line; roll
//! back to one. Rolling back first saves where you are as a checkpoint, then
//! restores every line as one batch operation (one undo), so nothing is lost.
//! No git words: a checkpoint lives in the database, beside the lines.

use std::collections::HashMap;

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceiptV2, BatchSegmentEditRequestV2,
    BatchSegmentPatchV2, FieldChange, OperationId, RevisionToken, SegmentPatchV2, SegmentStatus,
    TargetChangeV2,
};
use crate::services::batch_edit;
use crate::services::edit::EditServiceError;

#[derive(Debug, thiserror::Error)]
pub enum CheckpointError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Edit(#[from] EditServiceError),
    #[error("a checkpoint could not be read: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("there is no project {0}")]
    NoProject(Uuid),
    #[error("there is no checkpoint {0}")]
    NoCheckpoint(Uuid),
    #[error("a checkpoint needs a note saying what it is")]
    EmptyNote,
}

pub type Result<T> = std::result::Result<T, CheckpointError>;

/// One line as a checkpoint keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointLine {
    pub segment_id: Uuid,
    pub target: String,
    pub target_present: bool,
    pub status: SegmentStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct Checkpoint {
    pub id: Uuid,
    pub project_id: Uuid,
    pub note: String,
    pub created_at: String,
    /// How many lines it holds.
    pub lines: usize,
    /// How many lines differ from now (listing only).
    pub changed_since: usize,
}

/// A line that differs between a checkpoint and now.
#[derive(Debug, Clone, Serialize)]
pub struct LineDifference {
    pub segment_id: Uuid,
    pub index: u32,
    pub source: String,
    pub then: Option<CheckpointLine>,
    pub now: CheckpointLine,
}

fn require_project(db: &Database, project_id: Uuid) -> Result<()> {
    ProjectRepository::new(db).get_project(&project_id)?.ok_or(CheckpointError::NoProject(project_id))?;
    Ok(())
}

fn current_lines(db: &Database, project_id: Uuid) -> Result<Vec<(crate::models::Segment, CheckpointLine)>> {
    Ok(SegmentRepository::new(db)
        .list_segments_by_project(&project_id)?
        .into_iter()
        .map(|segment| {
            let line = CheckpointLine {
                segment_id: segment.id,
                target: segment.target.clone(),
                target_present: segment.target_present,
                status: segment.status,
            };
            (segment, line)
        })
        .collect())
}

fn load(db: &Database, id: Uuid) -> Result<(Uuid, String, String, Vec<CheckpointLine>)> {
    let conn = db.get()?;
    let row: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT project_id, note, created_at, lines_json FROM project_checkpoints WHERE id = ?1",
            [id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let (project, note, created_at, json) = row.ok_or(CheckpointError::NoCheckpoint(id))?;
    Ok((Uuid::parse_str(&project).unwrap_or_default(), note, created_at, serde_json::from_str(&json)?))
}

/// Save every line of the project under `id` with `note`. A checkpoint that
/// already exists under `id` is returned as it is, with `false`.
pub fn create(db: &Database, project_id: Uuid, note: &str, id: Uuid, dry_run: bool) -> Result<(Checkpoint, bool)> {
    require_project(db, project_id)?;
    let note = note.trim();
    if note.is_empty() {
        return Err(CheckpointError::EmptyNote);
    }
    if let Ok((project, note, created_at, lines)) = load(db, id) {
        return Ok((
            Checkpoint { id, project_id: project, note, created_at, lines: lines.len(), changed_since: 0 },
            false,
        ));
    }
    let lines: Vec<CheckpointLine> = current_lines(db, project_id)?.into_iter().map(|(_, line)| line).collect();
    let created_at = Utc::now().to_rfc3339();
    if !dry_run {
        db.get()?.execute(
            "INSERT INTO project_checkpoints (id, project_id, note, created_at, lines_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.to_string(), project_id.to_string(), note, created_at, serde_json::to_string(&lines)?],
        )?;
    }
    Ok((
        Checkpoint { id, project_id, note: note.to_string(), created_at, lines: lines.len(), changed_since: 0 },
        !dry_run,
    ))
}

fn differences(db: &Database, project_id: Uuid, then: &[CheckpointLine]) -> Result<Vec<LineDifference>> {
    let then: HashMap<Uuid, &CheckpointLine> = then.iter().map(|line| (line.segment_id, line)).collect();
    Ok(current_lines(db, project_id)?
        .into_iter()
        .filter(|(_, now)| then.get(&now.segment_id).is_none_or(|old| *old != now))
        .map(|(segment, now)| LineDifference {
            segment_id: segment.id,
            index: segment.index,
            source: segment.source.clone(),
            then: then.get(&segment.id).map(|line| (*line).clone()),
            now,
        })
        .collect())
}

/// The project's checkpoints, newest first, each with how many lines differ
/// from now.
pub fn list(db: &Database, project_id: Uuid) -> Result<Vec<Checkpoint>> {
    require_project(db, project_id)?;
    let rows: Vec<(String, String, String, String)> = {
        let conn = db.get()?;
        let mut statement = conn.prepare(
            "SELECT id, note, created_at, lines_json FROM project_checkpoints
             WHERE project_id = ?1 ORDER BY created_at DESC, rowid DESC",
        )?;
        let rows = statement
            .query_map([project_id.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };
    let mut out = Vec::new();
    for (id, note, created_at, json) in rows {
        let lines: Vec<CheckpointLine> = serde_json::from_str(&json)?;
        let changed_since = differences(db, project_id, &lines)?.len();
        out.push(Checkpoint {
            id: Uuid::parse_str(&id).unwrap_or_default(),
            project_id,
            note,
            created_at,
            lines: lines.len(),
            changed_since,
        });
    }
    Ok(out)
}

/// Every line that differs between checkpoint `id` and now, in order.
pub fn compare(db: &Database, id: Uuid) -> Result<(Checkpoint, Vec<LineDifference>)> {
    let (project_id, note, created_at, lines) = load(db, id)?;
    let changes = differences(db, project_id, &lines)?;
    Ok((
        Checkpoint { id, project_id, note, created_at, lines: lines.len(), changed_since: changes.len() },
        changes,
    ))
}

/// What a rollback did.
#[derive(Debug, Clone, Serialize)]
pub struct Rollback {
    pub checkpoint: Checkpoint,
    /// The checkpoint that keeps where the project was before, when one was
    /// saved (not on a dry run, and not when nothing differed).
    pub saved_before: Option<Checkpoint>,
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<BatchEditReceiptV2>,
    /// Lines restored.
    pub restored: usize,
}

/// Roll the project back to checkpoint `id`: save where it is now as a
/// checkpoint, then restore every line that differs as one batch. Lines
/// added since the checkpoint are left alone; lines it holds that no longer
/// exist are skipped.
pub fn rollback(
    db: &Database,
    actor: &ActorId,
    id: Uuid,
    operation_id: OperationId,
    commit: Commit,
) -> Result<Rollback> {
    let (checkpoint, changes) = compare(db, id)?;
    let segments: HashMap<Uuid, crate::models::Segment> = SegmentRepository::new(db)
        .list_segments_by_project(&checkpoint.project_id)?
        .into_iter()
        .map(|segment| (segment.id, segment))
        .collect();
    let mut patches = Vec::new();
    for change in &changes {
        let Some(then) = &change.then else { continue };
        let Some(segment) = segments.get(&change.segment_id) else { continue };
        patches.push(BatchSegmentPatchV2 {
            segment_id: segment.id,
            expected_revision: RevisionToken(segment.revision),
            patch: SegmentPatchV2 {
                target: if then.target_present {
                    TargetChangeV2::Set(then.target.clone())
                } else {
                    TargetChangeV2::Unset
                },
                status: FieldChange::Set(then.status),
                ..SegmentPatchV2::default()
            },
        });
    }
    let restored = patches.len();
    if patches.is_empty() {
        return Ok(Rollback {
            checkpoint,
            saved_before: None,
            operation_id,
            outcome: ApplyOutcome::Applied { operation_id, value: BatchEditReceiptV2 { changes: Vec::new() } },
            restored: 0,
        });
    }
    let saved_before = if commit.is_preview() {
        None
    } else {
        // Keyed by the rollback's operation, so a repeat does not save twice.
        let before_id = Uuid::from_u128(operation_id.0.as_u128() ^ 0x5a5a_5a5a_5a5a_5a5a_5a5a_5a5a_5a5a_5a5a);
        let note = format!("Before rollback, {}", Utc::now().format("%d %b %H:%M"));
        Some(create(db, checkpoint.project_id, &note, before_id, false)?.0)
    };
    let request = BatchSegmentEditRequestV2 {
        operation_id,
        actor_id: actor.clone(),
        intent: BatchEditIntent::Restore { checkpoint_id: id, note: checkpoint.note.clone() },
        project_id: checkpoint.project_id,
        changes: patches,
    };
    let outcome = batch_edit::apply_segment_batch_v2_with(db, &request, commit)?;
    Ok(Rollback { checkpoint, saved_before, operation_id, outcome, restored })
}
