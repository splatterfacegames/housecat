//! Atomic, idempotent segment edits with durable audit snapshots.

use rusqlite::TransactionBehavior;
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use rusqlite::{Connection, OptionalExtension};

use crate::db::archive_store::ProvenanceClassification;
use crate::db::{
    Commit, Database, DbError, NewOperation, NewOperationChange, NewOperationChangeV2, OperationRepoError,
    OperationRepository, RevisionSourceType, StoredOperation,
};
use crate::services::assets::{record_operation_provenance_in_tx, OperationIdentity};
use crate::models::{
    ActorId, ApplyOutcome, BatchEditReceipt, EditReceipt, EditReceiptV2, EditSegmentRequest,
    EditSegmentRequestV2, FieldChange, OperationId, RevisionToken, SegmentChangeReceipt,
    SegmentNote, SegmentPatch, SegmentPatchV2, SegmentSnapshot, SegmentSnapshotV2, TargetChangeV2,
    VoiceAssignment,
};

const EDIT_REQUEST_SCHEMA: i64 = 1;
const EDIT_OPERATION_KIND: &str = "edit_segment";
const MAX_ID_BYTES: usize = 255;

#[derive(Debug, Error)]
pub enum EditServiceError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("provenance decision failed: {0}")]
    Provenance(#[from] crate::db::archive_store::ArchiveStoreError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Repository(#[from] OperationRepoError),
    #[error("operation serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("revision token overflow for segment {0}")]
    RevisionOverflow(Uuid),
    /// A preview was asked of something that cannot be rolled back.
    #[error("this cannot be previewed: {0}")]
    NoPreview(&'static str),
    /// A transaction participant refused the edit. The participant owns the
    /// real error; this carries its message so the edit service can fail the
    /// transaction without knowing what the participant is.
    #[error("a transaction participant refused the edit: {0}")]
    Participant(String),
}

#[derive(Serialize)]
struct CanonicalEditRequest<'a> {
    request_schema: i64,
    kind: &'static str,
    actor_id: &'a ActorId,
    segment_id: Uuid,
    expected_revision: RevisionToken,
    patch: &'a SegmentPatch,
    draft_key: &'a Option<crate::models::DraftKey>,
}

/// Metadata shared by future service-owned batch operations. The canonical
/// request excludes the operation ID; identity is the journal row's key.
#[allow(dead_code)]
pub(crate) struct OperationEnvelope {
    pub(crate) operation_id: OperationId,
    pub(crate) kind: String,
    pub(crate) actor_id: ActorId,
    pub(crate) request_schema: i64,
    pub(crate) request_json: String,
    pub(crate) request_sha256: String,
    pub(crate) legacy_source_type: RevisionSourceType,
    /// How the transaction this operation runs on ends: kept, or rolled back
    /// for a preview. Carried here because every path that ends a batch
    /// transaction already holds the envelope.
    pub(crate) commit: Commit,
}

impl OperationEnvelope {
    /// The project scope of a batch: the canonical request's `project_id`
    /// (every batch kind carries one), with the segments it addressed.
    pub(crate) fn provenance_scope(
        &self,
        segment_ids: impl IntoIterator<Item = Uuid>,
    ) -> Result<ProvenanceScope, EditServiceError> {
        let project_id = serde_json::from_str::<serde_json::Value>(&self.request_json)?
            .get("project_id")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| {
                OperationRepoError::InvalidStoredData(
                    "batch canonical request has no project_id".into(),
                )
            })?;
        Ok(ProvenanceScope::project(project_id, segment_ids.into_iter().collect()))
    }
}

/// A fully computed segment state guarded by the revision the planner read.
#[allow(dead_code)]
pub(crate) struct PlannedSegmentChange {
    pub(crate) expected_revision: RevisionToken,
    pub(crate) after: SegmentSnapshot,
}

pub fn apply_edit(
    db: &Database,
    request: &EditSegmentRequest,
) -> Result<ApplyOutcome<EditReceipt>, EditServiceError> {
    apply_edit_with(db, request, Commit::Write)
}

/// [`apply_edit`], kept or rolled back. With [`Commit::RollBack`] the edit
/// runs exactly as it would, the outcome says what it would have done, and
/// nothing stays: no segment change, no journal row, and the operation id is
/// not consumed.
pub fn apply_edit_with(
    db: &Database,
    request: &EditSegmentRequest,
    commit: Commit,
) -> Result<ApplyOutcome<EditReceipt>, EditServiceError> {
    let request_json = canonical_edit_request_json(request)?;
    let request_sha256 = sha256(&request_json);

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let repo = OperationRepository::new(&tx);

    if let Some(stored) = repo.find_operation(request.operation_id)? {
        verify_stored_operation(&stored)?;
        let outcome = if stored.request_json == request_json {
            verify_stored_metadata(
                &stored,
                EDIT_OPERATION_KIND,
                EDIT_REQUEST_SCHEMA,
                &request.actor_id,
            )?;
            serde_json::from_str(&stored.outcome_json)?
        } else {
            rejected(
                "operation_id_reused",
                "operation ID is already bound to a different canonical request",
            )
        };
        commit.finish(tx)?;
        return Ok(outcome);
    }
    let scope = ProvenanceScope::for_segment(&tx, request.segment_id)?;

    if let Some((code, message)) = validate_request(request) {
        let outcome = rejected(code, message);
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let Some(before) = repo.load_segment_snapshot(request.segment_id)? else {
        let outcome = rejected("not_found", "segment does not exist");
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    };

    if before.revision != request.expected_revision {
        let outcome = ApplyOutcome::Conflict {
            entity_ids: vec![request.segment_id],
        };
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    if before.locked
        && (!request.patch.target.is_keep()
            || !request.patch.status.is_keep()
            || !request.patch.match_info.is_keep())
    {
        let outcome = rejected(
            "segment_locked",
            "locked segments reject target, status, and match changes",
        );
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    if let FieldChange::Set(voice) = &request.patch.voice {
        if let Some(message) = validate_voice_assignment(&tx, voice)? {
            let outcome = rejected("invalid_voice_assignment", message);
            insert_outcome(
                &tx,
                &repo,
                request.operation_id,
                &request.actor_id,
                EDIT_OPERATION_KIND,
                EDIT_REQUEST_SCHEMA,
                &request_sha256,
                &request_json,
                &outcome,
                &scope,
            )?;
            commit.finish(tx)?;
            return Ok(outcome);
        }
    }

    let mut after = apply_patch(&before, &request.patch, &request.actor_id);
    let changed = !same_editable_state(&before, &after)?;
    if !changed {
        let outcome = ApplyOutcome::Applied {
            operation_id: request.operation_id,
            value: EditReceipt {
                changed: false,
                segment: before.clone(),
            },
        };
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        acknowledge_applied_draft(&repo, request, &request_json, &before)?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let Some(next_revision) = before.revision.0.checked_add(1) else {
        let outcome = rejected(
            "revision_overflow",
            "segment revision cannot be incremented",
        );
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    };
    after.revision = RevisionToken(next_revision);
    after.modified_by = Some(request.actor_id.0.clone());

    if !repo.update_segment_cas(request.expected_revision, &after)? {
        let outcome = ApplyOutcome::Conflict {
            entity_ids: vec![request.segment_id],
        };
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA,
            &request_sha256,
            &request_json,
            &outcome,
            &scope,
        )?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let outcome = ApplyOutcome::Applied {
        operation_id: request.operation_id,
        value: EditReceipt {
            changed: true,
            segment: after.clone(),
        },
    };
    insert_outcome(
        &tx,
        &repo,
        request.operation_id,
        &request.actor_id,
        EDIT_OPERATION_KIND,
        EDIT_REQUEST_SCHEMA,
        &request_sha256,
        &request_json,
        &outcome,
        &scope,
    )?;
    repo.insert_segment_change(&NewOperationChange {
        operation_id: request.operation_id,
        ordinal: 0,
        entity_kind: "segment",
        entity_id: request.segment_id,
        before: &before,
        after: &after,
    })?;
    if target_or_match_changed(&before, &after)? {
        repo.insert_legacy_revision(
            request.operation_id,
            &request.actor_id,
            &after,
            legacy_source_for_patch(&request.patch),
        )?;
    }
    record_applied_match_usage(&tx, &request.patch.match_info)?;
    acknowledge_applied_draft(&repo, request, &request_json, &after)?;
    commit.finish(tx)?;
    Ok(outcome)
}

pub fn canonical_edit_request_json(
    request: &EditSegmentRequest,
) -> Result<String, serde_json::Error> {
    let canonical = CanonicalEditRequest {
        request_schema: EDIT_REQUEST_SCHEMA,
        kind: EDIT_OPERATION_KIND,
        actor_id: &request.actor_id,
        segment_id: request.segment_id,
        expected_revision: request.expected_revision,
        patch: &request.patch,
        draft_key: &request.draft_key,
    };
    serde_json::to_string(&canonical)
}

fn validate_request(request: &EditSegmentRequest) -> Option<(&'static str, &'static str)> {
    if !valid_scoped_id(&request.actor_id.0) {
        return Some((
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        ));
    }
    if request.expected_revision.0 < 0 {
        return Some(("invalid_revision", "expected revision cannot be negative"));
    }
    if request.patch.is_empty() {
        return Some((
            "empty_patch",
            "segment patch must change or explicitly set a field",
        ));
    }
    if let Some(draft) = &request.draft_key {
        if !valid_id(&draft.client_id) || draft.generation < 0 {
            return Some((
                "invalid_draft_key",
                "draft client ID and generation must be valid",
            ));
        }
    }
    if let FieldChange::Set(target) = &request.patch.target {
        if target.contains('\0') {
            return Some(("invalid_target", "target cannot contain a NUL character"));
        }
    }
    if let FieldChange::Set(notes) = &request.patch.notes {
        if notes.iter().any(|note| note.content.contains('\0')) {
            return Some((
                "invalid_notes",
                "note content cannot contain a NUL character",
            ));
        }
        let mut ids = std::collections::HashSet::new();
        if notes.iter().any(|note| !ids.insert(note.id)) {
            return Some(("invalid_notes", "note identifiers must be unique"));
        }
    }
    if !request.patch.notes.is_keep() && request.patch.append_note.is_some() {
        return Some((
            "ambiguous_notes_patch",
            "notes replacement and note append cannot be requested together",
        ));
    }
    if let Some(note) = &request.patch.append_note {
        if note.content.trim().is_empty() || note.content.contains('\0') {
            return Some((
                "invalid_note",
                "appended note content must be non-empty and contain no NUL character",
            ));
        }
    }
    None
}

fn valid_scoped_id(value: &str) -> bool {
    if !valid_id(value) {
        return false;
    }
    let Some((scope, identity)) = value.split_once(':') else {
        return false;
    };
    !scope.is_empty() && !identity.is_empty()
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

fn validate_voice_assignment(
    conn: &rusqlite::Connection,
    voice: &VoiceAssignment,
) -> Result<Option<&'static str>, EditServiceError> {
    if voice.speaker_id.is_some() != voice.speaker_source.is_some() {
        return Ok(Some(
            "speaker identity and provenance must be set or cleared together",
        ));
    }
    if voice.phase_id.is_some() != voice.phase_source.is_some() {
        return Ok(Some(
            "phase identity and provenance must be set or cleared together",
        ));
    }
    if voice.phase_id.is_some() && voice.speaker_id.is_none() {
        return Ok(Some("a phase assignment requires a speaker assignment"));
    }
    if voice
        .speaker_raw
        .as_ref()
        .is_some_and(|raw| raw.contains('\0'))
    {
        return Ok(Some("raw speaker evidence cannot contain a NUL character"));
    }
    if let Some(speaker_id) = voice.speaker_id {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?)",
            [speaker_id.to_string()],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(Some("speaker does not exist"));
        }
    }
    if let (Some(phase_id), Some(speaker_id)) = (voice.phase_id, voice.speaker_id) {
        let matches: bool = conn.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM character_phases WHERE id = ? AND character_id = ?
             )",
            [phase_id.to_string(), speaker_id.to_string()],
            |row| row.get(0),
        )?;
        if !matches {
            return Ok(Some("phase does not belong to the assigned speaker"));
        }
    }
    Ok(None)
}

fn apply_patch(
    before: &SegmentSnapshot,
    patch: &SegmentPatch,
    actor_id: &ActorId,
) -> SegmentSnapshot {
    let mut after = before.clone();
    if let FieldChange::Set(value) = &patch.target {
        after.target = value.clone();
    }
    if let FieldChange::Set(value) = patch.status {
        after.status = value;
    }
    if let FieldChange::Set(value) = &patch.notes {
        after.notes = value.clone();
    }
    if let FieldChange::Set(value) = patch.locked {
        after.locked = value;
    }
    if let FieldChange::Set(value) = &patch.match_info {
        after.match_info = value.clone();
    }
    if let FieldChange::Set(value) = &patch.voice {
        after.voice = value.clone();
    }
    if let Some(intent) = &patch.append_note {
        let mut note = SegmentNote::new(intent.content.clone(), intent.note_type);
        note.author = Some(actor_id.0.clone());
        after.notes.push(note);
    }
    after
}

pub(crate) fn same_editable_state(
    left: &SegmentSnapshot,
    right: &SegmentSnapshot,
) -> Result<bool, serde_json::Error> {
    Ok(serde_json::to_vec(&(
        &left.target,
        left.status,
        &left.notes,
        left.locked,
        left.staged,
        &left.match_info,
        &left.voice,
    ))? == serde_json::to_vec(&(
        &right.target,
        right.status,
        &right.notes,
        right.locked,
        right.staged,
        &right.match_info,
        &right.voice,
    ))?)
}

fn target_or_match_changed(
    before: &SegmentSnapshot,
    after: &SegmentSnapshot,
) -> Result<bool, serde_json::Error> {
    Ok(before.target != after.target
        || serde_json::to_vec(&before.match_info)? != serde_json::to_vec(&after.match_info)?)
}

fn acknowledge_applied_draft(
    repo: &OperationRepository<'_>,
    request: &EditSegmentRequest,
    request_json: &str,
    applied: &SegmentSnapshot,
) -> Result<(), EditServiceError> {
    if let Some(draft) = &request.draft_key {
        repo.acknowledge_draft(
            &draft.client_id,
            request.segment_id,
            request.operation_id,
            draft.generation,
            request_json,
            applied.revision,
            &applied.target,
        )?;
    }
    Ok(())
}

pub(crate) fn rejected<T>(code: impl Into<String>, message: impl Into<String>) -> ApplyOutcome<T> {
    ApplyOutcome::Rejected {
        code: code.into(),
        message: message.into(),
    }
}

/// The typed project scope an operation is recorded under, and the segments
/// it addressed (for its document context). Resolved before the first
/// durable write; every `operations` row gets exactly one provenance
/// decision in its own insert transaction (packet L00-02, item 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProvenanceScope {
    pub(crate) classification: ProvenanceClassification,
    pub(crate) segment_ids: Vec<Uuid>,
}

impl ProvenanceScope {
    pub(crate) fn project(project_id: Uuid, segment_ids: Vec<Uuid>) -> Self {
        Self {
            classification: ProvenanceClassification::Project { project_id },
            segment_ids,
        }
    }

    /// The scope of a single edit: the live segment's project, or
    /// `workspace_unscoped` when no such segment exists — the request then
    /// touches no project and its record must not block any project's
    /// archive as an unattributed operation.
    pub(crate) fn for_segment(conn: &Connection, segment_id: Uuid) -> Result<Self, EditServiceError> {
        let project: Option<String> = conn
            .query_row(
                "SELECT project_id FROM segments WHERE id = ?",
                [segment_id.to_string()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(match project.as_deref().and_then(|p| Uuid::parse_str(p).ok()) {
            Some(project_id) => Self::project(project_id, vec![segment_id]),
            None => Self {
                classification: ProvenanceClassification::WorkspaceUnscoped,
                segment_ids: vec![],
            },
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn insert_outcome<T: Serialize>(
    tx: &Connection,
    repo: &OperationRepository<'_>,
    operation_id: OperationId,
    actor_id: &ActorId,
    kind: &str,
    request_schema: i64,
    request_sha256: &str,
    request_json: &str,
    outcome: &ApplyOutcome<T>,
    scope: &ProvenanceScope,
) -> Result<(), EditServiceError> {
    let outcome_json = serde_json::to_string(outcome)?;
    repo.insert_operation(&NewOperation {
        id: operation_id,
        kind,
        actor_id,
        request_schema,
        request_sha256,
        request_json,
        outcome_json: &outcome_json,
    })?;
    // Provenance at first durable record, in this transaction.
    record_operation_provenance_in_tx(
        tx,
        &OperationIdentity {
            operation_id: operation_id.0,
            kind: kind.to_owned(),
            request_schema,
            actor_id: actor_id.0.clone(),
            request_sha256: request_sha256.to_owned(),
        },
        scope.classification.clone(),
        &scope.segment_ids,
        "service:edit",
    )?;
    Ok(())
}

pub(crate) fn sha256(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

/// An edit that names a TM match is a use of that unit; record it.
///
/// `usage_count` is in the `ORDER BY` of both retrieval queries
/// (`tm_repo.rs`) and nothing had ever incremented it, so the ordering term
/// was dead — a unit inserted from the editor a hundred times still sorted as
/// though it had never been used. Recorded on the edit's own transaction with
/// [`crate::db::tm_repo::record_tu_usage`], not by taking a second pooled
/// connection: the usage and the edit that caused it commit together, and a
/// second connection would deadlock against this transaction's own lock.
///
/// It runs only on the applied-and-changed path. An edit that changes nothing
/// returns before this, so re-sending the same match does not count twice; so
/// does a replayed `operation_id`, which returns the stored outcome.
fn record_applied_match_usage(
    tx: &Connection,
    match_info: &FieldChange<Option<crate::models::MatchInfo>>,
) -> Result<(), EditServiceError> {
    if let FieldChange::Set(Some(info)) = match_info {
        crate::db::tm_repo::record_tu_usage(tx, &info.tu_id)?;
    }
    Ok(())
}

fn legacy_source_for_patch(patch: &SegmentPatch) -> RevisionSourceType {
    match &patch.match_info {
        FieldChange::Set(Some(info)) => match info.match_type {
            crate::models::MatchType::MachineTranslation => RevisionSourceType::Mt,
            _ => RevisionSourceType::Import,
        },
        _ => RevisionSourceType::Human,
    }
}

pub(crate) fn verify_stored_operation(stored: &StoredOperation) -> Result<(), EditServiceError> {
    serde_json::from_str::<serde_json::Value>(&stored.request_json).map_err(|error| {
        OperationRepoError::InvalidStoredData(format!(
            "stored canonical request JSON is invalid: {error}"
        ))
    })?;
    let actual_hash = sha256(&stored.request_json);
    if stored.request_sha256 != actual_hash {
        return Err(OperationRepoError::InvalidStoredData(
            "stored canonical request hash does not match its bytes".to_string(),
        )
        .into());
    }
    Ok(())
}

pub(crate) fn verify_stored_metadata(
    stored: &StoredOperation,
    kind: &str,
    request_schema: i64,
    actor_id: &ActorId,
) -> Result<(), EditServiceError> {
    if stored.kind != kind
        || stored.request_schema != request_schema
        || stored.actor_id != actor_id.0
    {
        return Err(OperationRepoError::InvalidStoredData(
            "stored operation columns disagree with its canonical request".to_string(),
        )
        .into());
    }
    Ok(())
}

/// Apply a service-computed batch without reacquiring a pooled connection.
/// Future B2/B3/B6 services can compose this with their own writes inside the
/// caller's immediate transaction.
pub(crate) fn apply_planned_changes(
    tx: &rusqlite::Transaction<'_>,
    operation: &OperationEnvelope,
    changes: &[PlannedSegmentChange],
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    let repo = OperationRepository::new(tx);
    let scope = operation.provenance_scope(changes.iter().map(|change| change.after.segment_id))?;
    if let Some(stored) = repo.find_operation(operation.operation_id)? {
        verify_stored_operation(&stored)?;
        if stored.request_json == operation.request_json {
            verify_stored_metadata(
                &stored,
                &operation.kind,
                operation.request_schema,
                &operation.actor_id,
            )?;
            return Ok(serde_json::from_str(&stored.outcome_json)?);
        }
        return Ok(rejected(
            "operation_id_reused",
            "operation ID is already bound to a different canonical request",
        ));
    }

    let mut loaded = Vec::with_capacity(changes.len());
    let mut conflicts = Vec::new();
    for change in changes {
        let Some(before) = repo.load_segment_snapshot(change.after.segment_id)? else {
            let outcome = rejected("not_found", "planned segment does not exist");
            insert_outcome(
                tx,
                &repo,
                operation.operation_id,
                &operation.actor_id,
                &operation.kind,
                operation.request_schema,
                &operation.request_sha256,
                &operation.request_json,
                &outcome,
                &scope,
            )?;
            return Ok(outcome);
        };
        if before.revision != change.expected_revision {
            conflicts.push(before.segment_id);
        }
        loaded.push((before, change));
    }
    if !conflicts.is_empty() {
        let outcome = ApplyOutcome::Conflict {
            entity_ids: conflicts,
        };
        insert_outcome(
            tx,
            &repo,
            operation.operation_id,
            &operation.actor_id,
            &operation.kind,
            operation.request_schema,
            &operation.request_sha256,
            &operation.request_json,
            &outcome,
            &scope,
        )?;
        return Ok(outcome);
    }

    let mut receipts = Vec::with_capacity(loaded.len());
    let mut applied_changes = Vec::new();
    for (before, change) in loaded {
        let mut after = change.after.clone();
        if same_editable_state(&before, &after)? {
            receipts.push(SegmentChangeReceipt {
                segment_id: before.segment_id,
                changed: false,
                before: before.clone(),
                after: before,
            });
            continue;
        }
        after.revision = RevisionToken(
            before
                .revision
                .0
                .checked_add(1)
                .ok_or(EditServiceError::RevisionOverflow(before.segment_id))?,
        );
        after.modified_by = Some(operation.actor_id.0.clone());
        if !repo.update_segment_cas(change.expected_revision, &after)? {
            return Err(EditServiceError::Repository(
                OperationRepoError::InvalidStoredData(format!(
                    "CAS changed no row for planned segment {}",
                    before.segment_id
                )),
            ));
        }
        receipts.push(SegmentChangeReceipt {
            segment_id: before.segment_id,
            changed: true,
            before: before.clone(),
            after: after.clone(),
        });
        applied_changes.push((before, after));
    }

    let outcome = ApplyOutcome::Applied {
        operation_id: operation.operation_id,
        value: BatchEditReceipt { changes: receipts },
    };
    insert_outcome(
        tx,
        &repo,
        operation.operation_id,
        &operation.actor_id,
        &operation.kind,
        operation.request_schema,
        &operation.request_sha256,
        &operation.request_json,
        &outcome,
        &scope,
    )?;
    for (ordinal, (before, after)) in applied_changes.iter().enumerate() {
        repo.insert_segment_change(&NewOperationChange {
            operation_id: operation.operation_id,
            ordinal: ordinal as i64,
            entity_kind: "segment",
            entity_id: after.segment_id,
            before,
            after,
        })?;
        if target_or_match_changed(before, after)? {
            repo.insert_legacy_revision(
                operation.operation_id,
                &operation.actor_id,
                after,
                operation.legacy_source_type,
            )?;
        }
    }
    Ok(outcome)
}

// ---------------------------------------------------------------------------
// Schema-2 single edit (L02-06). Additive: nothing above this line changes.
// ---------------------------------------------------------------------------

/// Schema tag for the V2 canonical request. The kind stays `edit_segment`;
/// a reader dispatches on the stored `(kind, request_schema)` pair.
pub const EDIT_REQUEST_SCHEMA_V2: i64 = 2;

#[derive(Serialize)]
struct CanonicalEditRequestV2<'a> {
    request_schema: i64,
    kind: &'static str,
    actor_id: &'a ActorId,
    segment_id: Uuid,
    expected_revision: RevisionToken,
    patch: &'a SegmentPatchV2,
    draft_key: &'a Option<crate::models::DraftKey>,
}

/// Test seam: runs after the segment CAS and before any journal write so a
/// test can prove the IMMEDIATE transaction never commits a half-written edit.
type FailPoint<'a> = &'a dyn Fn() -> Result<(), EditServiceError>;

/// A caller-supplied write that belongs to the *same* transaction as the edit.
///
/// It runs on an applied edit — changed or not — after every journal write and
/// before the commit, and it is handed the segment state the edit settled on.
/// Returning an error takes the whole transaction with it, so the participant's
/// write and the edit's journal row are atomic in both directions: neither can
/// survive without the other.
///
/// This exists because two operations needed to be one. `services::confirm`
/// could set a status and teach the project memory in one transaction, but only
/// by writing the status itself, which meant no operation-journal row; the edit
/// service journalled everything but had no way to let a caller write beside
/// it. A confirm from the editor now produces both.
pub type EditParticipant<'a> =
    &'a dyn Fn(&rusqlite::Transaction<'_>, &SegmentSnapshotV2) -> Result<(), EditServiceError>;

pub fn apply_edit_v2(
    db: &Database,
    request: &EditSegmentRequestV2,
) -> Result<ApplyOutcome<EditReceiptV2>, EditServiceError> {
    apply_edit_v2_with_participant(db, request, None)
}

/// [`apply_edit_v2`] with a transaction participant.
///
/// `apply_edit_v2` **is** this function with `None`, so every existing caller
/// runs exactly the code it ran before: there is no second edit path to drift.
/// `apply_edit_v2_with_no_participant_is_the_same_edit` pins that on the rows.
pub fn apply_edit_v2_with_participant(
    db: &Database,
    request: &EditSegmentRequestV2,
    participant: Option<EditParticipant<'_>>,
) -> Result<ApplyOutcome<EditReceiptV2>, EditServiceError> {
    apply_edit_v2_inner(db, request, None, participant, Commit::Write)
}

/// [`apply_edit_v2_with_participant`], kept or rolled back. With
/// [`Commit::RollBack`] the edit and its participant run exactly as they
/// would and the transaction is then dropped: the outcome says what would
/// have happened and the operation id is not consumed.
pub fn apply_edit_v2_with(
    db: &Database,
    request: &EditSegmentRequestV2,
    participant: Option<EditParticipant<'_>>,
    commit: Commit,
) -> Result<ApplyOutcome<EditReceiptV2>, EditServiceError> {
    apply_edit_v2_inner(db, request, None, participant, commit)
}

pub fn canonical_edit_request_json_v2(
    request: &EditSegmentRequestV2,
) -> Result<String, EditServiceError> {
    let canonical = CanonicalEditRequestV2 {
        request_schema: EDIT_REQUEST_SCHEMA_V2,
        kind: EDIT_OPERATION_KIND,
        actor_id: &request.actor_id,
        segment_id: request.segment_id,
        expected_revision: request.expected_revision,
        patch: &request.patch,
        draft_key: &request.draft_key,
    };
    Ok(serde_json::to_string(&canonical)?)
}

#[cfg(test)]
fn apply_edit_v2_with_failpoint(
    db: &Database,
    request: &EditSegmentRequestV2,
    after_cas: Option<FailPoint<'_>>,
) -> Result<ApplyOutcome<EditReceiptV2>, EditServiceError> {
    apply_edit_v2_inner(db, request, after_cas, None, Commit::Write)
}

fn apply_edit_v2_inner(
    db: &Database,
    request: &EditSegmentRequestV2,
    after_cas: Option<FailPoint<'_>>,
    participant: Option<EditParticipant<'_>>,
    commit: Commit,
) -> Result<ApplyOutcome<EditReceiptV2>, EditServiceError> {
    let request_json = canonical_edit_request_json_v2(request)?;
    let request_sha256 = sha256(&request_json);

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let repo = OperationRepository::new(&tx);

    // 1. Replay by ID before any live-state check. A stored V1 operation
    //    under this ID carries `request_schema: 1` in its canonical bytes, so
    //    it can never equal a V2 request and is `operation_id_reused`.
    if let Some(stored) = repo.find_operation(request.operation_id)? {
        verify_stored_operation(&stored)?;
        let outcome = if stored.request_json == request_json {
            verify_stored_metadata(
                &stored,
                EDIT_OPERATION_KIND,
                EDIT_REQUEST_SCHEMA_V2,
                &request.actor_id,
            )?;
            serde_json::from_str(&stored.outcome_json)?
        } else {
            rejected(
                "operation_id_reused",
                "operation ID is already bound to a different canonical request",
            )
        };
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let scope = ProvenanceScope::for_segment(&tx, request.segment_id)?;
    let record = |outcome: &ApplyOutcome<EditReceiptV2>| -> Result<(), EditServiceError> {
        insert_outcome(
            &tx,
            &repo,
            request.operation_id,
            &request.actor_id,
            EDIT_OPERATION_KIND,
            EDIT_REQUEST_SCHEMA_V2,
            &request_sha256,
            &request_json,
            outcome,
            &scope,
        )
    };

    // 2. Validate.
    if let Some((code, message)) = validate_request_v2(request) {
        let outcome = rejected(code, message);
        record(&outcome)?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    // 3. Load the required V2 snapshot; never the V1 lifting.
    let Some(before) = repo.load_segment_snapshot_v2(request.segment_id)? else {
        let outcome = rejected("not_found", "segment does not exist");
        record(&outcome)?;
        commit.finish(tx)?;
        return Ok(outcome);
    };

    if before.revision != request.expected_revision {
        let outcome = ApplyOutcome::Conflict {
            entity_ids: vec![request.segment_id],
        };
        record(&outcome)?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    if before.locked
        && (!request.patch.target.is_keep()
            || !request.patch.status.is_keep()
            || !request.patch.match_info.is_keep())
    {
        let outcome = rejected(
            "segment_locked",
            "locked segments reject target, status, and match changes",
        );
        record(&outcome)?;
        commit.finish(tx)?;
        return Ok(outcome);
    }

    if let FieldChange::Set(voice) = &request.patch.voice {
        if let Some(message) = validate_voice_assignment(&tx, voice)? {
            let outcome = rejected("invalid_voice_assignment", message);
            record(&outcome)?;
            commit.finish(tx)?;
            return Ok(outcome);
        }
    }

    // 4. Plan: compare complete V2 states (text and presence).
    let mut after = apply_patch_v2(&before, &request.patch, &request.actor_id)?;
    let changed = !same_editable_state_v2(&before, &after)?;
    if !changed {
        let outcome = ApplyOutcome::Applied {
            operation_id: request.operation_id,
            value: EditReceiptV2 {
                changed: false,
                segment: before.clone(),
            },
        };
        record(&outcome)?;
        acknowledge_applied_draft_v2(&repo, request, &request_json, &before)?;
        // An edit that changed nothing is still an applied edit, and a
        // participant that has something to write about this segment must get
        // its turn: a confirm of an already-reviewed segment still files what
        // the segment says.
        if let Some(participant) = participant {
            participant(&tx, &before)?;
        }
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let Some(next_revision) = before.revision.0.checked_add(1) else {
        let outcome = rejected(
            "revision_overflow",
            "segment revision cannot be incremented",
        );
        record(&outcome)?;
        commit.finish(tx)?;
        return Ok(outcome);
    };
    after.revision = RevisionToken(next_revision);
    after.modified_by = Some(request.actor_id.0.clone());

    // 5. Write. The IMMEDIATE lock excludes any concurrent writer, so a CAS
    //    miss here is corruption: fail closed, and the transaction drops
    //    without committing.
    if !repo.update_segment_cas_v2(request.expected_revision, &after)? {
        return Err(EditServiceError::Repository(
            OperationRepoError::InvalidStoredData(format!(
                "CAS changed no row for segment {} at revision {} inside an immediate transaction",
                request.segment_id, request.expected_revision.0
            )),
        ));
    }
    if let Some(failpoint) = after_cas {
        failpoint()?;
    }

    let outcome = ApplyOutcome::Applied {
        operation_id: request.operation_id,
        value: EditReceiptV2 {
            changed: true,
            segment: after.clone(),
        },
    };
    // The operation row precedes its change row: operation_changes carries an
    // immediate foreign key to operations(id).
    record(&outcome)?;
    repo.insert_segment_change_v2(&NewOperationChangeV2 {
        operation_id: request.operation_id,
        ordinal: 0,
        entity_kind: "segment",
        entity_id: request.segment_id,
        before: &before,
        after: &after,
    })?;
    if target_state_or_match_changed_v2(&before, &after)? {
        repo.insert_revision_v2(
            request.operation_id,
            &request.actor_id,
            &after,
            legacy_source_for_patch_v2(&request.patch),
        )?;
    }
    record_applied_match_usage(&tx, &request.patch.match_info)?;
    acknowledge_applied_draft_v2(&repo, request, &request_json, &after)?;
    // Last, on the same transaction: everything the edit itself owes the
    // journal is already written, so a participant failure here rolls back
    // both its write and the edit's.
    if let Some(participant) = participant {
        participant(&tx, &after)?;
    }
    commit.finish(tx)?;
    Ok(outcome)
}

/// V2 twin of `validate_request`. Identical ID, length and scope rules; the
/// only difference is that `TargetChangeV2::Set(text)` carries no
/// representability constraint, so an empty target is valid.
fn validate_request_v2(request: &EditSegmentRequestV2) -> Option<(&'static str, &'static str)> {
    if !valid_scoped_id(&request.actor_id.0) {
        return Some((
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        ));
    }
    if request.expected_revision.0 < 0 {
        return Some(("invalid_revision", "expected revision cannot be negative"));
    }
    if request.patch.is_empty() {
        return Some((
            "empty_patch",
            "segment patch must change or explicitly set a field",
        ));
    }
    if let Some(draft) = &request.draft_key {
        if !valid_id(&draft.client_id) || draft.generation < 0 {
            return Some((
                "invalid_draft_key",
                "draft client ID and generation must be valid",
            ));
        }
    }
    if let TargetChangeV2::Set(target) = &request.patch.target {
        if target.contains('\0') {
            return Some(("invalid_target", "target cannot contain a NUL character"));
        }
    }
    if let FieldChange::Set(notes) = &request.patch.notes {
        if notes.iter().any(|note| note.content.contains('\0')) {
            return Some((
                "invalid_notes",
                "note content cannot contain a NUL character",
            ));
        }
        let mut ids = std::collections::HashSet::new();
        if notes.iter().any(|note| !ids.insert(note.id)) {
            return Some(("invalid_notes", "note identifiers must be unique"));
        }
    }
    if !request.patch.notes.is_keep() && request.patch.append_note.is_some() {
        return Some((
            "ambiguous_notes_patch",
            "notes replacement and note append cannot be requested together",
        ));
    }
    if let Some(note) = &request.patch.append_note {
        if note.content.trim().is_empty() || note.content.contains('\0') {
            return Some((
                "invalid_note",
                "appended note content must be non-empty and contain no NUL character",
            ));
        }
    }
    None
}

/// Apply a V2 patch. The target transition goes through
/// `TargetChangeV2::apply` on the snapshot's `TargetState`; presence is never
/// derived from text.
fn apply_patch_v2(
    before: &SegmentSnapshotV2,
    patch: &SegmentPatchV2,
    actor_id: &ActorId,
) -> Result<SegmentSnapshotV2, EditServiceError> {
    let mut after = before.clone();
    let target_state = before
        .target_state()
        .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
    let next_target = patch.target.apply(&target_state);
    after.target = next_target.target().to_owned();
    after.target_present = next_target.is_present();
    if let FieldChange::Set(value) = patch.status {
        after.status = value;
    }
    if let FieldChange::Set(value) = &patch.notes {
        after.notes = value.clone();
    }
    if let FieldChange::Set(value) = patch.locked {
        after.locked = value;
    }
    if let FieldChange::Set(value) = &patch.match_info {
        after.match_info = value.clone();
    }
    if let FieldChange::Set(value) = &patch.voice {
        after.voice = value.clone();
    }
    if let Some(intent) = &patch.append_note {
        let mut note = SegmentNote::new(intent.content.clone(), intent.note_type);
        note.author = Some(actor_id.0.clone());
        after.notes.push(note);
    }
    Ok(after)
}

/// Complete V2 editable state: text *and* presence, plus every other field
/// V1 compares.
fn same_editable_state_v2(
    left: &SegmentSnapshotV2,
    right: &SegmentSnapshotV2,
) -> Result<bool, serde_json::Error> {
    Ok(serde_json::to_vec(&(
        &left.target,
        left.target_present,
        left.status,
        &left.notes,
        left.locked,
        left.staged,
        &left.match_info,
        &left.voice,
    ))? == serde_json::to_vec(&(
        &right.target,
        right.target_present,
        right.status,
        &right.notes,
        right.locked,
        right.staged,
        &right.match_info,
        &right.voice,
    ))?)
}

/// A `segment_revisions` row is target history; it is written when the
/// target *state* (text or presence) or the match provenance changed, as V1
/// does for text alone.
fn target_state_or_match_changed_v2(
    before: &SegmentSnapshotV2,
    after: &SegmentSnapshotV2,
) -> Result<bool, serde_json::Error> {
    Ok(before.target != after.target
        || before.target_present != after.target_present
        || serde_json::to_vec(&before.match_info)? != serde_json::to_vec(&after.match_info)?)
}

fn acknowledge_applied_draft_v2(
    repo: &OperationRepository<'_>,
    request: &EditSegmentRequestV2,
    request_json: &str,
    applied: &SegmentSnapshotV2,
) -> Result<(), EditServiceError> {
    if let Some(draft) = &request.draft_key {
        let state = applied
            .target_state()
            .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        repo.acknowledge_draft_v2(
            &draft.client_id,
            request.segment_id,
            request.operation_id,
            draft.generation,
            request_json,
            applied.revision,
            &state,
        )?;
    }
    Ok(())
}

fn legacy_source_for_patch_v2(patch: &SegmentPatchV2) -> RevisionSourceType {
    match &patch.match_info {
        FieldChange::Set(Some(info)) => match info.match_type {
            crate::models::MatchType::MachineTranslation => RevisionSourceType::Mt,
            _ => RevisionSourceType::Import,
        },
        _ => RevisionSourceType::Human,
    }
}

#[cfg(test)]
#[path = "edit_v2_tests.rs"]
mod edit_v2_tests;

#[cfg(test)]
#[path = "provenance_tests.rs"]
mod provenance_tests;

#[cfg(test)]
#[path = "edit_usage_tests.rs"]
mod edit_usage_tests;

#[cfg(test)]
#[path = "edit_participant_tests.rs"]
mod edit_participant_tests;
