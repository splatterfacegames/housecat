//! Work kept across a crash (journey H-30).
//!
//! The window records what is typed into a line in `edit_drafts` as it is
//! typed, before the autosave writes it, and clears the record once the text
//! is saved. On the next launch, [`recovered`] lists every draft whose text
//! the line does not hold, and every batch that was started and not finished;
//! the translator restores or discards each draft and finishes each batch.

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, SegmentRepository};
use crate::models::{
    ActorId, ApplyOutcome, BatchEditReceiptV2, DiscoverBatchRecoveryRequest, EditReceiptV2,
    EditSegmentRequestV2, OperationId, RecoverableBatchOperationV2, RecoverableBatchRequestV2,
    ResumeBatchOperationRequest, ResumedBatchOutcome, RevisionToken, SegmentPatchV2, TargetChangeV2,
};
use crate::services::batch_edit;
use crate::services::edit::{self, EditServiceError};

#[derive(Debug, thiserror::Error)]
pub enum DraftError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Edit(#[from] EditServiceError),
    #[error("there is no segment {0}")]
    NoSegment(Uuid),
    #[error("there is no kept draft for segment {0}")]
    NoDraft(Uuid),
}

pub type Result<T> = std::result::Result<T, DraftError>;

/// The client id the desktop window records its drafts under.
pub const DESKTOP_CLIENT: &str = "desktop:local";

/// Record `text` as the unsaved draft of `segment_id`. Cheap; called as the
/// translator types.
pub fn record(db: &Database, client_id: &str, segment_id: Uuid, text: &str) -> Result<()> {
    let segment = SegmentRepository::new(db).get_segment(&segment_id)?.ok_or(DraftError::NoSegment(segment_id))?;
    let now = Utc::now().to_rfc3339();
    db.get()?.execute(
        "INSERT INTO edit_drafts
             (client_id, project_id, segment_id, base_revision, generation,
              latest_target, latest_target_present, state, updated_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5, 1, 'dirty', ?6)
         ON CONFLICT(client_id, segment_id) DO UPDATE SET
             latest_target = excluded.latest_target,
             latest_target_present = 1,
             generation = edit_drafts.generation + 1,
             state = 'dirty',
             updated_at = excluded.updated_at",
        params![client_id, segment.project_id.to_string(), segment_id.to_string(), segment.revision, text, now],
    )?;
    Ok(())
}

/// Forget the draft of `segment_id`: its text was saved, or the translator
/// discarded it.
pub fn clear(db: &Database, client_id: &str, segment_id: Uuid) -> Result<bool> {
    let removed = db.get()?.execute(
        "DELETE FROM edit_drafts WHERE client_id = ?1 AND segment_id = ?2 AND state = 'dirty'",
        params![client_id, segment_id.to_string()],
    )?;
    Ok(removed > 0)
}

/// A kept draft the line does not hold.
#[derive(Debug, Clone, Serialize)]
pub struct KeptDraft {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    pub index: u32,
    pub source: String,
    /// What was typed.
    pub draft: String,
    /// What the line holds now.
    pub saved: String,
    pub saved_present: bool,
    pub updated_at: String,
    /// The line changed since the draft began (someone else wrote it).
    pub line_changed_since: bool,
}

/// A batch that was started and not finished.
#[derive(Debug, Clone, Serialize)]
pub struct UnfinishedBatch {
    pub operation_id: OperationId,
    pub label: String,
    pub lines: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Recovered {
    pub drafts: Vec<KeptDraft>,
    pub batches: Vec<UnfinishedBatch>,
}

/// What was kept for `project_id` by `client_id`: drafts whose text the line
/// does not hold (others are cleared as a side effect: they were saved), and
/// unfinished batches started by `actor`.
pub fn recovered(db: &Database, client_id: &str, actor: &ActorId, project_id: Uuid) -> Result<Recovered> {
    let rows: Vec<(String, i64, String, String)> = {
        let conn = db.get()?;
        let mut statement = conn.prepare(
            "SELECT segment_id, base_revision, latest_target, updated_at FROM edit_drafts
             WHERE client_id = ?1 AND project_id = ?2 AND state = 'dirty' ORDER BY updated_at",
        )?;
        let rows = statement
            .query_map(params![client_id, project_id.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };
    let repo = SegmentRepository::new(db);
    let mut out = Recovered::default();
    for (segment_id, base_revision, draft, updated_at) in rows {
        let Ok(segment_id) = Uuid::parse_str(&segment_id) else { continue };
        let Some(segment) = repo.get_segment(&segment_id)? else {
            clear(db, client_id, segment_id)?;
            continue;
        };
        if segment.target_present && segment.target == draft {
            clear(db, client_id, segment_id)?;
            continue;
        }
        out.drafts.push(KeptDraft {
            segment_id,
            file_id: segment.file_id,
            index: segment.index,
            source: segment.source.clone(),
            draft,
            saved: segment.target.clone(),
            saved_present: segment.target_present,
            updated_at,
            line_changed_since: segment.revision != base_revision,
        });
    }
    let state = batch_edit::discover_batch_recovery(
        db,
        &DiscoverBatchRecoveryRequest { project_id, actor_id: actor.clone() },
    )?;
    for pending in state.unacknowledged_v2 {
        if let RecoverableBatchOperationV2::Pending { operation_id, request } = pending {
            let (label, lines) = match &request {
                RecoverableBatchRequestV2::Direct(request) => (request.intent.label(), request.changes.len()),
                RecoverableBatchRequestV2::Grid(request) => {
                    ("Fill repeats".to_string(), request.groups.iter().map(|group| group.targets.len()).sum())
                }
                RecoverableBatchRequestV2::Undo(_) => ("Undo".to_string(), 0),
            };
            out.batches.push(UnfinishedBatch { operation_id, label, lines });
        }
    }
    Ok(out)
}

/// Put the kept draft into its line (one journalled edit against the line as
/// it is now), then forget the draft.
pub fn restore(
    db: &Database,
    client_id: &str,
    actor: &ActorId,
    segment_id: Uuid,
    operation_id: OperationId,
    commit: Commit,
) -> Result<ApplyOutcome<EditReceiptV2>> {
    let draft: Option<String> = db
        .get()?
        .query_row(
            "SELECT latest_target FROM edit_drafts WHERE client_id = ?1 AND segment_id = ?2 AND state = 'dirty'",
            params![client_id, segment_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    let draft = draft.ok_or(DraftError::NoDraft(segment_id))?;
    let segment = SegmentRepository::new(db).get_segment(&segment_id)?.ok_or(DraftError::NoSegment(segment_id))?;
    let outcome = edit::apply_edit_v2_with(
        db,
        &EditSegmentRequestV2 {
            operation_id,
            actor_id: actor.clone(),
            segment_id,
            expected_revision: RevisionToken(segment.revision),
            patch: SegmentPatchV2 { target: TargetChangeV2::Set(draft), ..SegmentPatchV2::default() },
            draft_key: None,
        },
        None,
        commit,
    )?;
    if matches!(outcome, ApplyOutcome::Applied { .. }) && !commit.is_preview() {
        clear(db, client_id, segment_id)?;
    }
    Ok(outcome)
}

/// Finish an unfinished batch exactly as it was asked for. A batch that was
/// already finished returns what it did.
pub fn finish_batch(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    operation_id: OperationId,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>> {
    let outcome = batch_edit::resume_batch_operation_v2_with(
        db,
        &ResumeBatchOperationRequest { operation_id, project_id, actor_id: actor.clone() },
        commit,
    )?;
    Ok(match outcome {
        ResumedBatchOutcome::V2(outcome) => outcome,
        ResumedBatchOutcome::V1(_) => ApplyOutcome::Rejected {
            code: "schema_1_batch".into(),
            message: "an old-format batch is finished with segment_resume_v2".into(),
        },
    })
}
