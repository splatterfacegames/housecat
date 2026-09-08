//! Atomic batch edits and durable exact undo.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use uuid::Uuid;

use crate::db::{
    Database, OperationRepoError, OperationRepository, RevisionSourceType, StoredOperation,
};
use crate::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt, BatchSegmentEditRequest,
    BatchSegmentPatch, FieldChange, OperationId, RevisionToken, SegmentSnapshot, SegmentStatus,
    UndoSegmentBatchRequest,
};

use super::edit::{
    apply_planned_changes, insert_outcome, rejected, same_editable_state, sha256,
    verify_stored_metadata, verify_stored_operation, EditServiceError, OperationEnvelope,
    PlannedSegmentChange,
};

const BATCH_REQUEST_SCHEMA: i64 = 1;
const BATCH_OPERATION_KIND: &str = "edit_segment_batch";
const UNDO_REQUEST_SCHEMA: i64 = 1;
const UNDO_OPERATION_KIND: &str = "undo_segment_batch";
const MAX_ID_BYTES: usize = 255;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalBatchRequest {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    intent: BatchEditIntent,
    project_id: Uuid,
    changes: Vec<BatchSegmentPatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalUndoRequest {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    project_id: Uuid,
    original_operation_id: OperationId,
}

struct LiveSegment {
    project_id: Uuid,
    file_id: Uuid,
    file_project_id: Uuid,
    source: String,
    snapshot: SegmentSnapshot,
}

struct StoredJournalChange {
    ordinal: i64,
    entity_kind: String,
    entity_id: Uuid,
    before_revision: Option<i64>,
    after_revision: Option<i64>,
    before_json: Option<String>,
    after_json: Option<String>,
}

/// Apply a propagation batch in one transaction.
///
/// Caller order is part of canonical request identity and is preserved in the
/// receipt. A retry must therefore present the same order as the first call.
pub fn apply_segment_batch(
    db: &Database,
    request: &BatchSegmentEditRequest,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    let canonical = CanonicalBatchRequest {
        request_schema: BATCH_REQUEST_SCHEMA,
        kind: BATCH_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        intent: request.intent.clone(),
        project_id: request.project_id,
        changes: request.changes.clone(),
    };
    let request_json = serde_json::to_string(&canonical)?;
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        BATCH_OPERATION_KIND,
        BATCH_REQUEST_SCHEMA,
        request_json,
    );

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(outcome) = replay_if_present(&tx, &operation, Some(&canonical))? {
        tx.commit()?;
        return Ok(outcome);
    }

    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.changes.is_empty() {
        return commit_rejection(
            tx,
            &operation,
            "empty_batch",
            "segment batch must contain at least one target",
        );
    }

    let BatchEditIntent::Propagation {
        source_segment_id,
        source_expected_revision,
        scope_file_id,
    } = &request.intent;
    if source_expected_revision.0 < 0
        || request
            .changes
            .iter()
            .any(|change| change.expected_revision.0 < 0)
    {
        return commit_rejection(
            tx,
            &operation,
            "invalid_revision",
            "expected revisions cannot be negative",
        );
    }

    let mut target_ids = std::collections::HashSet::with_capacity(request.changes.len());
    for change in &request.changes {
        if change.segment_id == *source_segment_id {
            return commit_rejection(
                tx,
                &operation,
                "donor_is_target",
                "propagation donor cannot also be a target",
            );
        }
        if !target_ids.insert(change.segment_id) {
            return commit_rejection(
                tx,
                &operation,
                "duplicate_target",
                "propagation target IDs must be unique",
            );
        }
    }

    let Some(source) = load_live_segment(&tx, *source_segment_id)? else {
        return commit_rejection(
            tx,
            &operation,
            "source_not_found",
            "propagation donor does not exist",
        );
    };
    if !is_in_scope(&source, request.project_id, *scope_file_id) {
        return commit_rejection(
            tx,
            &operation,
            "source_scope_mismatch",
            "propagation donor is outside the declared project or file scope",
        );
    }
    let mut loaded_targets = Vec::with_capacity(request.changes.len());
    for change in &request.changes {
        let Some(target) = load_live_segment(&tx, change.segment_id)? else {
            return commit_rejection(
                tx,
                &operation,
                "target_not_found",
                "propagation target does not exist",
            );
        };
        if !is_in_scope(&target, request.project_id, *scope_file_id) {
            return commit_rejection(
                tx,
                &operation,
                "target_scope_mismatch",
                "propagation target is outside the declared project or file scope",
            );
        }
        loaded_targets.push((change, target));
    }

    let mut conflicts = Vec::new();
    if source.snapshot.revision != *source_expected_revision {
        conflicts.push(*source_segment_id);
    }
    conflicts.extend(loaded_targets.iter().filter_map(|(change, target)| {
        (target.snapshot.revision != change.expected_revision).then_some(change.segment_id)
    }));
    if !conflicts.is_empty() {
        return commit_outcome(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }

    if source.snapshot.target.is_empty() || source.snapshot.target.contains('\0') {
        return commit_rejection(
            tx,
            &operation,
            "invalid_source_target",
            "propagation donor must have a nonempty valid target",
        );
    }

    for (change, target) in &loaded_targets {
        if target.snapshot.locked {
            return commit_rejection(
                tx,
                &operation,
                "segment_locked",
                "locked propagation targets cannot be changed",
            );
        }
        if normalize_source(&target.source) != normalize_source(&source.source) {
            return commit_rejection(
                tx,
                &operation,
                "source_mismatch",
                "propagation targets must have the same normalized source as the donor",
            );
        }
        if !valid_propagation_patch(&change.patch, &source.snapshot.target) {
            return commit_rejection(
                tx,
                &operation,
                "invalid_propagation_patch",
                "propagation patches must set only donor target text and draft status",
            );
        }
    }

    let planned = loaded_targets
        .into_iter()
        .map(|(change, target)| {
            let mut after = target.snapshot;
            after.target = source.snapshot.target.clone();
            after.status = SegmentStatus::Draft;
            PlannedSegmentChange {
                expected_revision: change.expected_revision,
                after,
            }
        })
        .collect::<Vec<_>>();
    let outcome = apply_planned_changes(&tx, &operation, &planned)?;
    tx.commit()?;
    Ok(outcome)
}

/// Restore the exact editable before snapshots of a committed propagation.
pub fn undo_segment_batch(
    db: &Database,
    request: &UndoSegmentBatchRequest,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    let canonical = CanonicalUndoRequest {
        request_schema: UNDO_REQUEST_SCHEMA,
        kind: UNDO_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        project_id: request.project_id,
        original_operation_id: request.original_operation_id,
    };
    let request_json = serde_json::to_string(&canonical)?;
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        UNDO_OPERATION_KIND,
        UNDO_REQUEST_SCHEMA,
        request_json,
    );

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(outcome) = replay_if_present(&tx, &operation, None)? {
        tx.commit()?;
        return Ok(outcome);
    }
    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.operation_id == request.original_operation_id {
        return commit_rejection(
            tx,
            &operation,
            "invalid_original_operation",
            "undo operation must have a distinct operation ID",
        );
    }

    let repo = OperationRepository::new(&tx);
    let Some(original) = repo.find_operation(request.original_operation_id)? else {
        return commit_rejection(
            tx,
            &operation,
            "original_not_found",
            "original propagation operation does not exist",
        );
    };
    verify_stored_operation(&original)?;
    let original_request: CanonicalBatchRequest = decode_canonical(&original.request_json)?;
    verify_original_metadata(&original, &original_request)?;
    if original_request.project_id != request.project_id {
        return commit_rejection(
            tx,
            &operation,
            "original_project_mismatch",
            "original propagation belongs to a different project",
        );
    }
    let original_outcome: ApplyOutcome<BatchEditReceipt> =
        decode_canonical(&original.outcome_json)?;
    let original_receipt = match original_outcome {
        ApplyOutcome::Applied {
            operation_id,
            value,
        } if operation_id == request.original_operation_id => value,
        ApplyOutcome::Applied { .. } => {
            return Err(invalid_stored(
                "original applied outcome carries a different operation ID",
            ));
        }
        ApplyOutcome::Conflict { .. } | ApplyOutcome::Rejected { .. } => {
            return commit_rejection(
                tx,
                &operation,
                "original_not_applied",
                "only an applied propagation operation can be undone",
            );
        }
    };

    let journal = load_journal_changes(&tx, request.original_operation_id)?;
    verify_operation_history(
        request.original_operation_id,
        &original_request.actor_id,
        &ApplyOutcome::Applied {
            operation_id: request.original_operation_id,
            value: original_receipt.clone(),
        },
        &journal,
    )?;
    verify_original_history(&original_request, &original_receipt, &journal)?;

    let BatchEditIntent::Propagation { scope_file_id, .. } = &original_request.intent;
    let mut conflicts = Vec::new();
    let mut planned = Vec::with_capacity(journal.len());
    for received in &original_receipt.changes {
        let Some(current) = load_live_segment(&tx, received.segment_id)? else {
            return commit_rejection(
                tx,
                &operation,
                "target_not_found",
                "an original propagation target no longer exists",
            );
        };
        if !is_in_scope(&current, request.project_id, *scope_file_id) {
            return commit_rejection(
                tx,
                &operation,
                "target_scope_mismatch",
                "an original propagation target is outside its declared scope",
            );
        }
        if current.snapshot.revision != received.after.revision
            || !same_editable_state(&current.snapshot, &received.after)?
        {
            conflicts.push(received.segment_id);
        }
        if received.changed {
            planned.push(PlannedSegmentChange {
                expected_revision: received.after.revision,
                after: received.before.clone(),
            });
        }
    }
    if !conflicts.is_empty() {
        return commit_outcome(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }

    let outcome = apply_planned_changes(&tx, &operation, &planned)?;
    tx.commit()?;
    Ok(outcome)
}

fn operation_envelope(
    operation_id: OperationId,
    actor_id: ActorId,
    kind: &str,
    request_schema: i64,
    request_json: String,
) -> OperationEnvelope {
    OperationEnvelope {
        operation_id,
        kind: kind.to_string(),
        actor_id,
        request_schema,
        request_sha256: sha256(&request_json),
        request_json,
        legacy_source_type: RevisionSourceType::Human,
    }
}

fn replay_if_present(
    tx: &Transaction<'_>,
    operation: &OperationEnvelope,
    batch_request: Option<&CanonicalBatchRequest>,
) -> Result<Option<ApplyOutcome<BatchEditReceipt>>, EditServiceError> {
    let repo = OperationRepository::new(tx);
    let Some(stored) = repo.find_operation(operation.operation_id)? else {
        return Ok(None);
    };
    verify_stored_operation(&stored)?;
    if stored.request_json != operation.request_json {
        return Ok(Some(rejected(
            "operation_id_reused",
            "operation ID is already bound to a different canonical request",
        )));
    }
    verify_stored_metadata(
        &stored,
        &operation.kind,
        operation.request_schema,
        &operation.actor_id,
    )?;
    let outcome: ApplyOutcome<BatchEditReceipt> = decode_canonical(&stored.outcome_json)?;
    let journal = load_journal_changes(tx, operation.operation_id)?;
    verify_operation_history(
        operation.operation_id,
        &operation.actor_id,
        &outcome,
        &journal,
    )?;
    if let (Some(request), ApplyOutcome::Applied { value: receipt, .. }) = (batch_request, &outcome)
    {
        verify_original_history(request, receipt, &journal)?;
    }
    Ok(Some(outcome))
}

fn commit_rejection(
    tx: Transaction<'_>,
    operation: &OperationEnvelope,
    code: &str,
    message: &str,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    commit_outcome(tx, operation, rejected(code, message))
}

fn commit_outcome(
    tx: Transaction<'_>,
    operation: &OperationEnvelope,
    outcome: ApplyOutcome<BatchEditReceipt>,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    {
        let repo = OperationRepository::new(&tx);
        insert_outcome(
            &repo,
            operation.operation_id,
            &operation.actor_id,
            &operation.kind,
            operation.request_schema,
            &operation.request_sha256,
            &operation.request_json,
            &outcome,
        )?;
    }
    tx.commit()?;
    Ok(outcome)
}

fn load_live_segment(
    tx: &Transaction<'_>,
    segment_id: Uuid,
) -> Result<Option<LiveSegment>, EditServiceError> {
    let identity = tx
        .query_row(
            "SELECT s.project_id, s.file_id, pf.project_id, s.source
             FROM segments s
             LEFT JOIN project_files pf ON pf.id = s.file_id
             WHERE s.id = ?",
            [segment_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((project_id, file_id, file_project_id, source)) = identity else {
        return Ok(None);
    };
    let project_id = parse_stored_uuid(&project_id, "segment project_id")?;
    let file_id = parse_stored_uuid(&file_id, "segment file_id")?;
    let file_project_id = file_project_id
        .ok_or_else(|| invalid_stored("segment references a missing project file"))?;
    let file_project_id = parse_stored_uuid(&file_project_id, "project file project_id")?;
    let snapshot = OperationRepository::new(tx)
        .load_segment_snapshot(segment_id)?
        .ok_or_else(|| invalid_stored("segment disappeared while loading its snapshot"))?;
    Ok(Some(LiveSegment {
        project_id,
        file_id,
        file_project_id,
        source,
        snapshot,
    }))
}

fn is_in_scope(segment: &LiveSegment, project_id: Uuid, scope_file_id: Option<Uuid>) -> bool {
    segment.project_id == project_id
        && segment.file_project_id == project_id
        && scope_file_id.is_none_or(|file_id| segment.file_id == file_id)
}

fn load_journal_changes(
    tx: &Transaction<'_>,
    operation_id: OperationId,
) -> Result<Vec<StoredJournalChange>, EditServiceError> {
    let mut statement = tx.prepare(
        "SELECT ordinal, entity_kind, entity_id, before_revision, after_revision,
                before_json, after_json
         FROM operation_changes WHERE operation_id = ? ORDER BY ordinal",
    )?;
    let rows = statement.query_map([operation_id.0.to_string()], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<i64>>(3)?,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
        ))
    })?;
    let mut changes = Vec::new();
    for row in rows {
        let (
            ordinal,
            entity_kind,
            entity_id,
            before_revision,
            after_revision,
            before_json,
            after_json,
        ) = row?;
        changes.push(StoredJournalChange {
            ordinal,
            entity_kind,
            entity_id: parse_stored_uuid(&entity_id, "operation change entity_id")?,
            before_revision,
            after_revision,
            before_json,
            after_json,
        });
    }
    Ok(changes)
}

fn verify_original_metadata(
    stored: &StoredOperation,
    request: &CanonicalBatchRequest,
) -> Result<(), EditServiceError> {
    if request.request_schema != BATCH_REQUEST_SCHEMA || request.kind != BATCH_OPERATION_KIND {
        return Err(invalid_stored(
            "original canonical request has an unsupported schema or kind",
        ));
    }
    verify_stored_metadata(
        stored,
        BATCH_OPERATION_KIND,
        BATCH_REQUEST_SCHEMA,
        &request.actor_id,
    )
}

fn verify_operation_history(
    operation_id: OperationId,
    actor_id: &ActorId,
    outcome: &ApplyOutcome<BatchEditReceipt>,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    let ApplyOutcome::Applied {
        operation_id: receipt_operation_id,
        value: receipt,
    } = outcome
    else {
        if journal.is_empty() {
            return Ok(());
        }
        return Err(invalid_stored(
            "non-applied operation contains changed-row history",
        ));
    };
    if *receipt_operation_id != operation_id {
        return Err(invalid_stored(
            "applied outcome carries a different operation ID",
        ));
    }

    let mut seen = std::collections::HashSet::with_capacity(receipt.changes.len());
    let mut journal_index = 0usize;
    for received in &receipt.changes {
        if !seen.insert(received.segment_id)
            || received.before.segment_id != received.segment_id
            || received.after.segment_id != received.segment_id
        {
            return Err(invalid_stored(
                "operation receipt contains duplicate or inconsistent segment identities",
            ));
        }
        if received.changed {
            if same_editable_state(&received.before, &received.after)? {
                return Err(invalid_stored(
                    "changed operation receipt contains identical editable snapshots",
                ));
            }
            let expected_after_revision = received
                .before
                .revision
                .0
                .checked_add(1)
                .ok_or_else(|| invalid_stored("operation receipt revision overflow"))?;
            if received.after.revision != RevisionToken(expected_after_revision)
                || received.after.modified_by.as_deref() != Some(actor_id.0.as_str())
            {
                return Err(invalid_stored(
                    "changed receipt has invalid revision or audit identity",
                ));
            }
            let Some(stored) = journal.get(journal_index) else {
                return Err(invalid_stored(
                    "applied operation is missing changed-row history",
                ));
            };
            let before = decode_required_snapshot(
                stored.before_json.as_deref(),
                "operation change before_json",
            )?;
            let after = decode_required_snapshot(
                stored.after_json.as_deref(),
                "operation change after_json",
            )?;
            if stored.ordinal != journal_index as i64
                || stored.entity_kind != "segment"
                || stored.entity_id != received.segment_id
                || stored.before_revision != Some(before.revision.0)
                || stored.after_revision != Some(after.revision.0)
                || json_value(&before)? != json_value(&received.before)?
                || json_value(&after)? != json_value(&received.after)?
            {
                return Err(invalid_stored(
                    "operation history disagrees with its public receipt",
                ));
            }
            journal_index += 1;
        } else if json_value(&received.before)? != json_value(&received.after)? {
            return Err(invalid_stored(
                "unchanged operation receipt contains different snapshots",
            ));
        }
    }
    if journal_index != journal.len() {
        return Err(invalid_stored(
            "operation contains unclaimed changed-row history",
        ));
    }
    Ok(())
}

fn verify_original_history(
    request: &CanonicalBatchRequest,
    receipt: &BatchEditReceipt,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    if receipt.changes.len() != request.changes.len() {
        return Err(invalid_stored(
            "original receipt does not cover every requested target",
        ));
    }
    let mut journal_index = 0usize;
    for (requested, received) in request.changes.iter().zip(&receipt.changes) {
        if requested.segment_id != received.segment_id
            || received.before.segment_id != received.segment_id
            || received.after.segment_id != received.segment_id
            || received.before.revision != requested.expected_revision
        {
            return Err(invalid_stored(
                "original receipt identity or before revision disagrees with its request",
            ));
        }
        let requested_target = match &requested.patch.target {
            FieldChange::Set(target) if valid_propagation_patch(&requested.patch, target) => target,
            _ => {
                return Err(invalid_stored(
                    "original propagation request contains an invalid patch",
                ));
            }
        };
        let mut expected_after = received.before.clone();
        expected_after.target = requested_target.clone();
        expected_after.status = SegmentStatus::Draft;
        let expected_changed = !same_editable_state(&received.before, &expected_after)?;
        if received.changed != expected_changed {
            return Err(invalid_stored(
                "original receipt changed flag disagrees with its snapshots",
            ));
        }
        if received.changed {
            expected_after.revision = RevisionToken(
                received
                    .before
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or_else(|| invalid_stored("original receipt revision overflow"))?,
            );
            expected_after.modified_by = Some(request.actor_id.0.clone());
            if json_value(&received.after)? != json_value(&expected_after)? {
                return Err(invalid_stored(
                    "original receipt after snapshot disagrees with its propagation patch",
                ));
            }
            let Some(stored) = journal.get(journal_index) else {
                return Err(invalid_stored(
                    "original operation is missing changed-row history",
                ));
            };
            let before: SegmentSnapshot = decode_required_snapshot(
                stored.before_json.as_deref(),
                "operation change before_json",
            )?;
            let after: SegmentSnapshot = decode_required_snapshot(
                stored.after_json.as_deref(),
                "operation change after_json",
            )?;
            if stored.ordinal != journal_index as i64
                || stored.entity_kind != "segment"
                || stored.entity_id != received.segment_id
                || stored.before_revision != Some(before.revision.0)
                || stored.after_revision != Some(after.revision.0)
                || json_value(&before)? != json_value(&received.before)?
                || json_value(&after)? != json_value(&received.after)?
            {
                return Err(invalid_stored(
                    "original operation history disagrees with its public receipt",
                ));
            }
            journal_index += 1;
        } else if json_value(&received.before)? != json_value(&received.after)? {
            return Err(invalid_stored(
                "unchanged original receipt contains different before and after states",
            ));
        }
    }
    if journal_index != journal.len() {
        return Err(invalid_stored(
            "original operation contains unclaimed changed-row history",
        ));
    }
    Ok(())
}

fn valid_propagation_patch(patch: &crate::models::SegmentPatch, target: &str) -> bool {
    matches!(&patch.target, FieldChange::Set(value) if value == target)
        && matches!(patch.status, FieldChange::Set(SegmentStatus::Draft))
        && patch.notes.is_keep()
        && patch.locked.is_keep()
        && patch.match_info.is_keep()
        && patch.voice.is_keep()
        && patch.append_note.is_none()
}

fn normalize_source(source: &str) -> String {
    source.trim().to_lowercase()
}

fn valid_scoped_actor(actor: &ActorId) -> bool {
    let value = &actor.0;
    if value.is_empty()
        || value.len() > MAX_ID_BYTES
        || value.trim() != value
        || value.chars().any(char::is_control)
    {
        return false;
    }
    value
        .split_once(':')
        .is_some_and(|(scope, identity)| !scope.is_empty() && !identity.is_empty())
}

fn decode_canonical<T>(json: &str) -> Result<T, EditServiceError>
where
    T: DeserializeOwned + Serialize,
{
    let raw: serde_json::Value = serde_json::from_str(json)?;
    let decoded: T = serde_json::from_value(raw.clone())?;
    if serde_json::to_value(&decoded)? != raw {
        return Err(invalid_stored(
            "stored operation JSON contains unsupported or non-canonical data",
        ));
    }
    Ok(decoded)
}

fn decode_required_snapshot(
    json: Option<&str>,
    field: &str,
) -> Result<SegmentSnapshot, EditServiceError> {
    let json = json.ok_or_else(|| invalid_stored(format!("{field} is missing")))?;
    decode_canonical(json)
}

fn json_value<T: Serialize>(value: &T) -> Result<serde_json::Value, EditServiceError> {
    Ok(serde_json::to_value(value)?)
}

fn parse_stored_uuid(value: &str, field: &str) -> Result<Uuid, EditServiceError> {
    Uuid::parse_str(value)
        .map_err(|error| invalid_stored(format!("invalid {field} UUID {value:?}: {error}")))
}

fn invalid_stored(message: impl Into<String>) -> EditServiceError {
    OperationRepoError::InvalidStoredData(message.into()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{EditSegmentRequest, NoteType, SegmentNote, SegmentPatch};
    use crate::services::edit::apply_edit;
    use rusqlite::params;

    struct Fixture {
        project: Uuid,
        file: Uuid,
        donor: Uuid,
        target_b: Uuid,
        target_c: Uuid,
    }

    fn seed(db: &Database) -> Fixture {
        let fixture = Fixture {
            project: Uuid::new_v4(),
            file: Uuid::new_v4(),
            donor: Uuid::new_v4(),
            target_b: Uuid::new_v4(),
            target_c: Uuid::new_v4(),
        };
        let note_b = serde_json::to_string(&vec![SegmentNote::new(
            "B note".to_string(),
            NoteType::Instruction,
        )])
        .unwrap();
        let note_c = serde_json::to_string(&vec![SegmentNote::new(
            "C note".to_string(),
            NoteType::Warning,
        )])
        .unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Batch','en','fr','.','{}')",
            [fixture.project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
            params![fixture.file.to_string(), fixture.project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'Repeated source','shared translation','reviewed','[]','{}',4)",
            params![
                fixture.donor.to_string(),
                fixture.file.to_string(),
                fixture.project.to_string()
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
             VALUES (?,?,?,1,'Repeated source','B before propagation','translated',?,'{}',7)",
            params![
                fixture.target_b.to_string(),
                fixture.file.to_string(),
                fixture.project.to_string(),
                note_b
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
             VALUES (?,?,?,2,'Repeated source','C before propagation','approved',?,'{}',11)",
            params![
                fixture.target_c.to_string(),
                fixture.file.to_string(),
                fixture.project.to_string(),
                note_c
            ],
        )
        .unwrap();
        let match_info = serde_json::json!({
            "match_type": "exact",
            "match_percentage": 100,
            "tm_id": Uuid::new_v4(),
            "tu_id": Uuid::new_v4(),
            "from_client_tm": false,
            "original_source": "Repeated source"
        });
        conn.execute(
            "UPDATE segments
             SET staged = 1, match_info = ?, speaker_raw = 'B speaker',
                 speaker_source = 'parser'
             WHERE id = ?",
            params![match_info.to_string(), fixture.target_b.to_string()],
        )
        .unwrap();
        fixture
    }

    fn actor(value: &str) -> ActorId {
        ActorId(value.to_string())
    }

    fn propagation_patch() -> SegmentPatch {
        SegmentPatch {
            target: FieldChange::Set("shared translation".to_string()),
            status: FieldChange::Set(SegmentStatus::Draft),
            ..SegmentPatch::default()
        }
    }

    fn propagation_request(
        fixture: &Fixture,
        operation_id: OperationId,
    ) -> BatchSegmentEditRequest {
        BatchSegmentEditRequest {
            operation_id,
            actor_id: actor("desktop:local"),
            intent: BatchEditIntent::Propagation {
                source_segment_id: fixture.donor,
                source_expected_revision: RevisionToken(4),
                scope_file_id: Some(fixture.file),
            },
            project_id: fixture.project,
            changes: vec![
                BatchSegmentPatch {
                    segment_id: fixture.target_b,
                    expected_revision: RevisionToken(7),
                    patch: propagation_patch(),
                },
                BatchSegmentPatch {
                    segment_id: fixture.target_c,
                    expected_revision: RevisionToken(11),
                    patch: propagation_patch(),
                },
            ],
        }
    }

    fn snapshot(db: &Database, id: Uuid) -> SegmentSnapshot {
        OperationRepository::new(&db.get().unwrap())
            .load_segment_snapshot(id)
            .unwrap()
            .unwrap()
    }

    fn applied(outcome: ApplyOutcome<BatchEditReceipt>) -> BatchEditReceipt {
        match outcome {
            ApplyOutcome::Applied { value, .. } => value,
            other => panic!("expected applied outcome, got {other:?}"),
        }
    }

    fn assert_rejected(outcome: ApplyOutcome<BatchEditReceipt>, code: &str) {
        match outcome {
            ApplyOutcome::Rejected {
                code: actual_code, ..
            } => assert_eq!(actual_code, code),
            other => panic!("expected {code} rejection, got {other:?}"),
        }
    }

    fn row_count(db: &Database, table: &str, operation_id: OperationId) -> i64 {
        db.get()
            .unwrap()
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE operation_id = ?"),
                [operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn operation_count(db: &Database, operation_id: OperationId) -> i64 {
        db.get()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM operations WHERE id = ?",
                [operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn assert_original_corruption_errors(mutate: impl FnOnce(&Database, OperationId, &Fixture)) {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let propagation_id = OperationId(Uuid::new_v4());
        applied(apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap());
        let b_propagated = snapshot(&db, fixture.target_b);
        let c_propagated = snapshot(&db, fixture.target_c);
        mutate(&db, propagation_id, &fixture);

        let undo_id = OperationId(Uuid::new_v4());
        assert!(undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: undo_id,
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id: propagation_id,
            },
        )
        .is_err());
        assert_eq!(operation_count(&db, undo_id), 0);
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_propagated).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_propagated).unwrap()
        );
    }

    fn rewrite_outcome(
        db: &Database,
        operation_id: OperationId,
        mutate: impl FnOnce(&mut serde_json::Value),
    ) {
        let conn = db.get().unwrap();
        let json: String = conn
            .query_row(
                "SELECT outcome_json FROM operations WHERE id = ?",
                [operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        mutate(&mut value);
        conn.execute(
            "UPDATE operations SET outcome_json = ? WHERE id = ?",
            params![
                serde_json::to_string(&value).unwrap(),
                operation_id.0.to_string()
            ],
        )
        .unwrap();
    }

    #[test]
    fn propagation_and_original_id_undo_restore_exact_state_after_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("exact-undo.db");
        let db = Database::new(path.clone()).unwrap();
        let fixture = seed(&db);
        let donor_before = snapshot(&db, fixture.donor);
        let b_before = snapshot(&db, fixture.target_b);
        let c_before = snapshot(&db, fixture.target_c);
        let propagation_id = OperationId(Uuid::new_v4());

        let propagation = applied(
            apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap(),
        );
        assert_eq!(
            propagation
                .changes
                .iter()
                .map(|change| change.segment_id)
                .collect::<Vec<_>>(),
            vec![fixture.target_b, fixture.target_c]
        );
        assert!(propagation.changes.iter().all(|change| change.changed));
        assert_eq!(snapshot(&db, fixture.target_b).revision, RevisionToken(8));
        assert_eq!(snapshot(&db, fixture.target_c).revision, RevisionToken(12));
        assert_eq!(snapshot(&db, fixture.donor).revision, RevisionToken(4));
        assert!(same_editable_state(&snapshot(&db, fixture.donor), &donor_before).unwrap());

        drop(db);
        let reopened = Database::new(path.clone()).unwrap();

        let undo_id = OperationId(Uuid::new_v4());
        let undo = applied(
            undo_segment_batch(
                &reopened,
                &UndoSegmentBatchRequest {
                    operation_id: undo_id,
                    actor_id: actor("desktop:undo"),
                    project_id: fixture.project,
                    original_operation_id: propagation_id,
                },
            )
            .unwrap(),
        );
        assert_eq!(undo.changes.len(), 2);
        let b_undone = snapshot(&reopened, fixture.target_b);
        let c_undone = snapshot(&reopened, fixture.target_c);
        assert!(same_editable_state(&b_undone, &b_before).unwrap());
        assert!(same_editable_state(&c_undone, &c_before).unwrap());
        assert_eq!(b_undone.revision, RevisionToken(9));
        assert_eq!(c_undone.revision, RevisionToken(13));
        assert_eq!(b_undone.modified_by.as_deref(), Some("desktop:undo"));
        assert_eq!(c_undone.modified_by.as_deref(), Some("desktop:undo"));
        assert_eq!(row_count(&reopened, "operation_changes", propagation_id), 2);
        assert_eq!(row_count(&reopened, "operation_changes", undo_id), 2);

        drop(reopened);
        let reopened_after_undo = Database::new(path).unwrap();
        assert!(
            same_editable_state(&snapshot(&reopened_after_undo, fixture.target_b), &b_before)
                .unwrap()
        );
        assert!(
            same_editable_state(&snapshot(&reopened_after_undo, fixture.target_c), &c_before)
                .unwrap()
        );
        assert!(same_editable_state(
            &snapshot(&reopened_after_undo, fixture.donor),
            &donor_before
        )
        .unwrap());

        let b_after_undo = snapshot(&reopened_after_undo, fixture.target_b);
        let second_undo = undo_segment_batch(
            &reopened_after_undo,
            &UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id: propagation_id,
            },
        )
        .unwrap();
        match second_undo {
            ApplyOutcome::Conflict { entity_ids } => {
                assert_eq!(entity_ids, vec![fixture.target_b, fixture.target_c])
            }
            other => panic!("expected second undo conflict, got {other:?}"),
        }
        assert_eq!(
            snapshot(&reopened_after_undo, fixture.target_b).revision,
            b_after_undo.revision
        );
    }

    #[test]
    fn later_edit_makes_undo_conflict_without_changing_any_target() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let propagation_id = OperationId(Uuid::new_v4());
        applied(apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap());
        let c_propagated = snapshot(&db, fixture.target_c);

        let edit = apply_edit(
            &db,
            &EditSegmentRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:second-edit"),
                segment_id: fixture.target_b,
                expected_revision: RevisionToken(8),
                patch: SegmentPatch {
                    target: FieldChange::Set("B second edit".to_string()),
                    status: FieldChange::Set(SegmentStatus::Reviewed),
                    ..SegmentPatch::default()
                },
                draft_key: None,
            },
        )
        .unwrap();
        assert!(matches!(edit, ApplyOutcome::Applied { .. }));
        let b_second_edit = snapshot(&db, fixture.target_b);
        let undo_id = OperationId(Uuid::new_v4());

        let undo = undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: undo_id,
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id: propagation_id,
            },
        )
        .unwrap();
        match undo {
            ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.target_b]),
            other => panic!("expected undo conflict, got {other:?}"),
        }
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_second_edit).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_propagated).unwrap()
        );
        assert_eq!(row_count(&db, "operation_changes", undo_id), 0);
    }

    #[test]
    fn later_edit_to_originally_unchanged_target_blocks_the_whole_undo() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target = 'shared translation', status = 'draft'
                 WHERE id = ?",
                [fixture.target_b.to_string()],
            )
            .unwrap();
        let propagation_id = OperationId(Uuid::new_v4());
        let receipt = applied(
            apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap(),
        );
        assert!(!receipt.changes[0].changed);
        assert!(receipt.changes[1].changed);
        assert_eq!(row_count(&db, "operation_changes", propagation_id), 1);
        let c_propagated = snapshot(&db, fixture.target_c);

        let edit = apply_edit(
            &db,
            &EditSegmentRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:second-edit"),
                segment_id: fixture.target_b,
                expected_revision: RevisionToken(7),
                patch: SegmentPatch {
                    target: FieldChange::Set("later B edit".to_string()),
                    ..SegmentPatch::default()
                },
                draft_key: None,
            },
        )
        .unwrap();
        assert!(matches!(edit, ApplyOutcome::Applied { .. }));
        let b_edited = snapshot(&db, fixture.target_b);
        let undo_id = OperationId(Uuid::new_v4());

        let undo = undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: undo_id,
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id: propagation_id,
            },
        )
        .unwrap();
        match undo {
            ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.target_b]),
            other => panic!("expected undo conflict, got {other:?}"),
        }
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_edited).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_propagated).unwrap()
        );
        assert_eq!(row_count(&db, "operation_changes", undo_id), 0);
    }

    #[test]
    fn all_noop_propagation_and_undo_have_complete_receipts_without_history() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target = 'shared translation', status = 'draft'
                 WHERE id IN (?, ?)",
                params![fixture.target_b.to_string(), fixture.target_c.to_string()],
            )
            .unwrap();
        let b_before = snapshot(&db, fixture.target_b);
        let c_before = snapshot(&db, fixture.target_c);
        let propagation_id = OperationId(Uuid::new_v4());
        let receipt = applied(
            apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap(),
        );
        assert_eq!(receipt.changes.len(), 2);
        assert!(receipt.changes.iter().all(|change| !change.changed));
        assert_eq!(row_count(&db, "operation_changes", propagation_id), 0);

        let undo_id = OperationId(Uuid::new_v4());
        let undo = applied(
            undo_segment_batch(
                &db,
                &UndoSegmentBatchRequest {
                    operation_id: undo_id,
                    actor_id: actor("desktop:undo"),
                    project_id: fixture.project,
                    original_operation_id: propagation_id,
                },
            )
            .unwrap(),
        );
        assert!(undo.changes.is_empty());
        assert_eq!(row_count(&db, "operation_changes", undo_id), 0);
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_before).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_before).unwrap()
        );
    }

    #[test]
    fn same_text_reedited_at_a_new_revision_still_blocks_undo() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let propagation_id = OperationId(Uuid::new_v4());
        applied(apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap());
        let c_propagated = snapshot(&db, fixture.target_c);

        for (expected_revision, target, status) in [
            (RevisionToken(8), "temporary edit", SegmentStatus::Reviewed),
            (RevisionToken(9), "shared translation", SegmentStatus::Draft),
        ] {
            let outcome = apply_edit(
                &db,
                &EditSegmentRequest {
                    operation_id: OperationId(Uuid::new_v4()),
                    actor_id: actor("desktop:second-edit"),
                    segment_id: fixture.target_b,
                    expected_revision,
                    patch: SegmentPatch {
                        target: FieldChange::Set(target.to_string()),
                        status: FieldChange::Set(status),
                        ..SegmentPatch::default()
                    },
                    draft_key: None,
                },
            )
            .unwrap();
            assert!(matches!(outcome, ApplyOutcome::Applied { .. }));
        }
        let b_reedited = snapshot(&db, fixture.target_b);
        assert_eq!(b_reedited.revision, RevisionToken(10));

        let undo = undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id: propagation_id,
            },
        )
        .unwrap();
        match undo {
            ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.target_b]),
            other => panic!("expected undo conflict, got {other:?}"),
        }
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_reedited).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_propagated).unwrap()
        );
    }

    #[test]
    fn propagation_collects_stale_target_revisions_without_writes() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let b_before = snapshot(&db, fixture.target_b);
        let c_before = snapshot(&db, fixture.target_c);
        let operation_id = OperationId(Uuid::new_v4());
        let mut request = propagation_request(&fixture, operation_id);
        request.changes[0].expected_revision = RevisionToken(6);
        request.changes[1].expected_revision = RevisionToken(10);

        match apply_segment_batch(&db, &request).unwrap() {
            ApplyOutcome::Conflict { entity_ids } => {
                assert_eq!(entity_ids, vec![fixture.target_b, fixture.target_c])
            }
            other => panic!("expected propagation conflict, got {other:?}"),
        }
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_before).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_before).unwrap()
        );
        assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
    }

    #[test]
    fn database_and_audit_failures_roll_back_targets_history_and_receipt() {
        let cases = [
            "CREATE TRIGGER fail_batch BEFORE UPDATE ON segments
             WHEN NEW.id = '__TARGET_C__' BEGIN SELECT RAISE(ABORT, 'target failure'); END;",
            "CREATE TRIGGER fail_batch BEFORE INSERT ON operation_changes
             WHEN NEW.ordinal = 1 BEGIN SELECT RAISE(ABORT, 'history failure'); END;",
        ];
        for trigger_template in cases {
            let db = Database::in_memory().unwrap();
            let fixture = seed(&db);
            let b_before = snapshot(&db, fixture.target_b);
            let c_before = snapshot(&db, fixture.target_c);
            let operation_id = OperationId(Uuid::new_v4());
            let trigger = trigger_template.replace("__TARGET_C__", &fixture.target_c.to_string());
            db.get().unwrap().execute_batch(&trigger).unwrap();

            assert!(
                apply_segment_batch(&db, &propagation_request(&fixture, operation_id)).is_err()
            );
            assert_eq!(
                json_value(&snapshot(&db, fixture.target_b)).unwrap(),
                json_value(&b_before).unwrap()
            );
            assert_eq!(
                json_value(&snapshot(&db, fixture.target_c)).unwrap(),
                json_value(&c_before).unwrap()
            );
            assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
            let operation_count: i64 = db
                .get()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM operations WHERE id = ?",
                    [operation_id.0.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(operation_count, 0);
            let revision_count: i64 = db
                .get()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM segment_revisions WHERE operation_id = ?",
                    [operation_id.0.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(revision_count, 0);
        }
    }

    #[test]
    fn applied_and_rejected_retries_replay_exact_public_outcomes() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = propagation_request(&fixture, operation_id);
        let first = apply_segment_batch(&db, &request).unwrap();
        let b_revision = snapshot(&db, fixture.target_b).revision;
        let retry = apply_segment_batch(&db, &request).unwrap();
        assert_eq!(json_value(&retry).unwrap(), json_value(&first).unwrap());
        assert_eq!(snapshot(&db, fixture.target_b).revision, b_revision);
        assert_eq!(row_count(&db, "operation_changes", operation_id), 2);

        let mut reordered = request.clone();
        reordered.changes.reverse();
        assert_rejected(
            apply_segment_batch(&db, &reordered).unwrap(),
            "operation_id_reused",
        );
        let mut changed_actor = request;
        changed_actor.actor_id = actor("desktop:different");
        assert_rejected(
            apply_segment_batch(&db, &changed_actor).unwrap(),
            "operation_id_reused",
        );

        let rejected_id = OperationId(Uuid::new_v4());
        let mut rejected_request = propagation_request(&fixture, rejected_id);
        rejected_request.changes.clear();
        let rejected_first = apply_segment_batch(&db, &rejected_request).unwrap();
        assert_rejected(rejected_first.clone(), "empty_batch");
        let rejected_retry = apply_segment_batch(&db, &rejected_request).unwrap();
        assert_eq!(
            json_value(&rejected_retry).unwrap(),
            json_value(&rejected_first).unwrap()
        );
    }

    #[test]
    fn replay_rejects_wrong_operation_id_and_noncanonical_nested_outcomes() {
        for mutation in ["operation_id", "nested_unknown"] {
            let db = Database::in_memory().unwrap();
            let fixture = seed(&db);
            let operation_id = OperationId(Uuid::new_v4());
            let request = propagation_request(&fixture, operation_id);
            applied(apply_segment_batch(&db, &request).unwrap());
            rewrite_outcome(&db, operation_id, |value| match mutation {
                "operation_id" => {
                    value["applied"]["operation_id"] =
                        serde_json::json!(Uuid::new_v4().to_string());
                }
                "nested_unknown" => {
                    value["applied"]["value"]["changes"][0]["after"]["unknown"] =
                        serde_json::json!(true);
                }
                _ => unreachable!(),
            });

            assert!(apply_segment_batch(&db, &request).is_err(), "{mutation}");
        }
    }

    #[test]
    fn undo_rejects_corrupt_original_metadata_receipt_and_history_without_writes() {
        assert_original_corruption_errors(|db, operation_id, _| {
            db.get()
                .unwrap()
                .execute(
                    "DELETE FROM operation_changes WHERE operation_id = ? AND ordinal = 1",
                    [operation_id.0.to_string()],
                )
                .unwrap();
        });
        assert_original_corruption_errors(|db, operation_id, _| {
            db.get()
                .unwrap()
                .execute(
                    "INSERT INTO operation_changes
                     (operation_id, ordinal, entity_kind, entity_id, before_revision,
                      after_revision, before_json, after_json)
                     SELECT operation_id, 2, entity_kind, entity_id, before_revision,
                            after_revision, before_json, after_json
                     FROM operation_changes WHERE operation_id = ? AND ordinal = 0",
                    [operation_id.0.to_string()],
                )
                .unwrap();
        });
        assert_original_corruption_errors(|db, operation_id, fixture| {
            db.get()
                .unwrap()
                .execute(
                    "UPDATE operation_changes SET entity_id = ?
                     WHERE operation_id = ? AND ordinal = 0",
                    params![fixture.donor.to_string(), operation_id.0.to_string()],
                )
                .unwrap();
        });
        assert_original_corruption_errors(|db, operation_id, _| {
            db.get()
                .unwrap()
                .execute(
                    "UPDATE operation_changes SET before_json = '{}'
                     WHERE operation_id = ? AND ordinal = 0",
                    [operation_id.0.to_string()],
                )
                .unwrap();
        });
        assert_original_corruption_errors(|db, operation_id, _| {
            db.get()
                .unwrap()
                .execute(
                    "UPDATE operation_changes SET after_json = before_json
                     WHERE operation_id = ? AND ordinal = 0",
                    [operation_id.0.to_string()],
                )
                .unwrap();
        });
        for column in ["request_sha256", "kind", "actor_id"] {
            assert_original_corruption_errors(|db, operation_id, _| {
                db.get()
                    .unwrap()
                    .execute(
                        &format!("UPDATE operations SET {column} = 'corrupt' WHERE id = ?"),
                        [operation_id.0.to_string()],
                    )
                    .unwrap();
            });
        }
        assert_original_corruption_errors(|db, operation_id, _| {
            db.get()
                .unwrap()
                .execute(
                    "UPDATE operations SET request_schema = 99 WHERE id = ?",
                    [operation_id.0.to_string()],
                )
                .unwrap();
        });
        assert_original_corruption_errors(|db, operation_id, _| {
            rewrite_outcome(db, operation_id, |value| {
                value["applied"]["operation_id"] = serde_json::json!(Uuid::new_v4().to_string());
            });
        });
        assert_original_corruption_errors(|db, operation_id, _| {
            rewrite_outcome(db, operation_id, |value| {
                value["applied"]["value"]["changes"][0]["before"]["unknown"] =
                    serde_json::json!(true);
            });
        });
    }

    #[test]
    fn invalid_propagation_inputs_are_durable_rejections_without_writes() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let b_before = snapshot(&db, fixture.target_b);
        let c_before = snapshot(&db, fixture.target_c);

        let mut cases: Vec<(BatchSegmentEditRequest, &str)> = Vec::new();
        let mut empty = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        empty.changes.clear();
        cases.push((empty, "empty_batch"));
        let mut duplicate = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        duplicate.changes[1].segment_id = fixture.target_b;
        duplicate.changes[1].expected_revision = RevisionToken(7);
        cases.push((duplicate, "duplicate_target"));
        let mut donor_target = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        donor_target.changes[0].segment_id = fixture.donor;
        donor_target.changes[0].expected_revision = RevisionToken(4);
        cases.push((donor_target, "donor_is_target"));
        let mut wrong_source_project = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        wrong_source_project.project_id = Uuid::new_v4();
        cases.push((wrong_source_project, "source_scope_mismatch"));
        let mut wrong_file = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        let BatchEditIntent::Propagation { scope_file_id, .. } = &mut wrong_file.intent;
        *scope_file_id = Some(Uuid::new_v4());
        cases.push((wrong_file, "source_scope_mismatch"));
        let mut empty_patch = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        empty_patch.changes[0].patch = SegmentPatch::default();
        cases.push((empty_patch, "invalid_propagation_patch"));
        let mut unsupported_patch = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        unsupported_patch.changes[0].patch.notes = FieldChange::Set(Vec::new());
        cases.push((unsupported_patch, "invalid_propagation_patch"));
        let mut wrong_target_patch = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        wrong_target_patch.changes[0].patch.target = FieldChange::Set("other".to_string());
        cases.push((wrong_target_patch, "invalid_propagation_patch"));

        for (request, code) in cases {
            let operation_id = request.operation_id;
            assert_rejected(apply_segment_batch(&db, &request).unwrap(), code);
            assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
        }

        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET locked = 1 WHERE id = ?",
                [fixture.target_b.to_string()],
            )
            .unwrap();
        let locked = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert_rejected(apply_segment_batch(&db, &locked).unwrap(), "segment_locked");
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET locked = 0, source = 'Different' WHERE id = ?",
                [fixture.target_b.to_string()],
            )
            .unwrap();
        let mismatched = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert_rejected(
            apply_segment_batch(&db, &mismatched).unwrap(),
            "source_mismatch",
        );
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET source = 'Repeated source' WHERE id = ?",
                [fixture.target_b.to_string()],
            )
            .unwrap();
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target = '' WHERE id = ?",
                [fixture.donor.to_string()],
            )
            .unwrap();
        let empty_donor = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert_rejected(
            apply_segment_batch(&db, &empty_donor).unwrap(),
            "invalid_source_target",
        );

        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_before).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_before).unwrap()
        );
    }

    #[test]
    fn target_project_and_original_project_mismatches_are_rejected() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let other_project = Uuid::new_v4();
        let other_file = Uuid::new_v4();
        let other_target = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Other','en','fr','.','{}')",
            [other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'other.xlf','xliff','other.xlf')",
            params![other_file.to_string(), other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'Repeated source','Other','translated','[]','{}',3)",
            params![
                other_target.to_string(),
                other_file.to_string(),
                other_project.to_string()
            ],
        )
        .unwrap();
        drop(conn);

        let mut wrong_target = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        wrong_target.intent = BatchEditIntent::Propagation {
            source_segment_id: fixture.donor,
            source_expected_revision: RevisionToken(4),
            scope_file_id: None,
        };
        wrong_target.changes = vec![BatchSegmentPatch {
            segment_id: other_target,
            expected_revision: RevisionToken(3),
            patch: propagation_patch(),
        }];
        assert_rejected(
            apply_segment_batch(&db, &wrong_target).unwrap(),
            "target_scope_mismatch",
        );

        let propagation_id = OperationId(Uuid::new_v4());
        applied(apply_segment_batch(&db, &propagation_request(&fixture, propagation_id)).unwrap());
        let b_propagated = snapshot(&db, fixture.target_b);
        let wrong_project_undo = undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:undo"),
                project_id: other_project,
                original_operation_id: propagation_id,
            },
        )
        .unwrap();
        assert_rejected(wrong_project_undo, "original_project_mismatch");
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_propagated).unwrap()
        );
    }

    #[test]
    fn inconsistent_segment_and_file_project_identity_is_out_of_scope() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let other_project = Uuid::new_v4();
        let other_file = Uuid::new_v4();
        let b_before = snapshot(&db, fixture.target_b);
        let c_before = snapshot(&db, fixture.target_c);
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Other','en','fr','.','{}')",
            [other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'other.xlf','xliff','other.xlf')",
            params![other_file.to_string(), other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE segments SET file_id = ? WHERE id = ?",
            params![other_file.to_string(), fixture.target_b.to_string()],
        )
        .unwrap();
        drop(conn);

        let operation_id = OperationId(Uuid::new_v4());
        let mut request = propagation_request(&fixture, operation_id);
        request.intent = BatchEditIntent::Propagation {
            source_segment_id: fixture.donor,
            source_expected_revision: RevisionToken(4),
            scope_file_id: None,
        };
        assert_rejected(
            apply_segment_batch(&db, &request).unwrap(),
            "target_scope_mismatch",
        );
        assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_b)).unwrap(),
            json_value(&b_before).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_c)).unwrap(),
            json_value(&c_before).unwrap()
        );
    }

    #[test]
    fn request_and_public_outcome_round_trip_strictly() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        let request_json = serde_json::to_value(&request).unwrap();
        assert_eq!(request_json["intent"]["kind"], "propagation");
        let decoded: BatchSegmentEditRequest =
            serde_json::from_value(request_json.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), request_json);
        let mut unknown = request_json;
        unknown["unknown"] = serde_json::json!(true);
        assert!(serde_json::from_value::<BatchSegmentEditRequest>(unknown).is_err());
        let mut unknown_intent = serde_json::to_value(&request).unwrap();
        unknown_intent["intent"]["unknown"] = serde_json::json!(true);
        assert!(serde_json::from_value::<BatchSegmentEditRequest>(unknown_intent).is_err());

        let outcome = apply_segment_batch(&db, &request).unwrap();
        let encoded = serde_json::to_value(&outcome).unwrap();
        let decoded: ApplyOutcome<BatchEditReceipt> =
            serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
        let stored: String = db
            .get()
            .unwrap()
            .query_row(
                "SELECT outcome_json FROM operations WHERE id = ?",
                [request.operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
            encoded
        );

        let undo = UndoSegmentBatchRequest {
            operation_id: OperationId(Uuid::new_v4()),
            actor_id: actor("desktop:undo"),
            project_id: fixture.project,
            original_operation_id: request.operation_id,
        };
        let mut undo_json = serde_json::to_value(&undo).unwrap();
        undo_json["unknown"] = serde_json::json!(true);
        assert!(serde_json::from_value::<UndoSegmentBatchRequest>(undo_json).is_err());
    }
}
