//! Atomic batch edits and durable exact undo.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use uuid::Uuid;

use crate::db::{
    Commit, Database, NewOperationDispatch, OperationRepoError, OperationRepository, RevisionSourceType,
    StoredOperation, StoredOperationDispatch,
};
use crate::db::NewOperationChangeV2;
use crate::models::{
    AcknowledgeBatchOperationRequest, ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt,
    BatchEditReceiptV2, BatchOperationAcknowledgement, BatchRecoveryState,
    BatchSegmentEditRequest, BatchSegmentEditRequestV2, BatchSegmentPatch, BatchSegmentPatchV2,
    DiscoverBatchRecoveryRequest, FieldChange, GridPropagationGroup, GridPropagationGroupV2,
    GridPropagationRequest, GridPropagationRequestV2, OperationId, RecoverableBatchOperation,
    RecoverableBatchOperationV2, RecoverableBatchRequest, RecoverableBatchRequestV2,
    RecoveredPropagation, RecoveredPropagationKind, RecoveredPropagationV2,
    RecoveredSegmentIdentity, RecoveredUndoState, ResumeBatchOperationRequest,
    ResumedBatchOutcome, RevisionToken,
    SegmentChangeReceiptV2, SegmentPatchV2, SegmentSnapshot, SegmentSnapshotV2, SegmentStatus,
    TargetChangeV2, UndoSegmentBatchRequest, UndoSegmentBatchRequestV2,
};

use super::edit::{
    apply_planned_changes, insert_outcome, rejected, same_editable_state, sha256,
    verify_stored_metadata, verify_stored_operation, EditServiceError, OperationEnvelope,
    PlannedSegmentChange, ProvenanceScope,
};

const BATCH_REQUEST_SCHEMA: i64 = 1;
const BATCH_OPERATION_KIND: &str = "edit_segment_batch";
const GRID_REQUEST_SCHEMA: i64 = 1;
const GRID_OPERATION_KIND: &str = "edit_segment_grid_batch";
const UNDO_REQUEST_SCHEMA: i64 = 1;
const UNDO_OPERATION_KIND: &str = "undo_segment_batch";
const MAX_ID_BYTES: usize = 255;

/// Schema tag shared by the three schema-2 batch kinds. The kinds are
/// unchanged; a reader dispatches on the stored `(kind, request_schema)`
/// pair before decoding a request, outcome or history row.
pub const BATCH_REQUEST_SCHEMA_V2: i64 = 2;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalGridRequest {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    project_id: Uuid,
    scope_file_id: Option<Uuid>,
    groups: Vec<GridPropagationGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalBatchRequestV2 {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    intent: BatchEditIntent,
    project_id: Uuid,
    changes: Vec<BatchSegmentPatchV2>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalUndoRequestV2 {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    project_id: Uuid,
    original_operation_id: OperationId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalGridRequestV2 {
    request_schema: i64,
    kind: String,
    actor_id: ActorId,
    project_id: Uuid,
    scope_file_id: Option<Uuid>,
    groups: Vec<GridPropagationGroupV2>,
}

#[derive(Debug, Clone)]
enum CanonicalKnownRequest {
    Direct(CanonicalBatchRequest),
    Grid(CanonicalGridRequest),
    Undo(CanonicalUndoRequest),
    DirectV2(CanonicalBatchRequestV2),
    GridV2(CanonicalGridRequestV2),
    UndoV2(CanonicalUndoRequestV2),
}

impl CanonicalKnownRequest {
    fn actor_id(&self) -> &ActorId {
        known_actor(self)
    }

    fn project_id(&self) -> Uuid {
        match self {
            Self::Direct(request) => request.project_id,
            Self::Grid(request) => request.project_id,
            Self::Undo(request) => request.project_id,
            Self::DirectV2(request) => request.project_id,
            Self::GridV2(request) => request.project_id,
            Self::UndoV2(request) => request.project_id,
        }
    }

    fn is_v2(&self) -> bool {
        matches!(
            self,
            Self::DirectV2(_) | Self::GridV2(_) | Self::UndoV2(_)
        )
    }
}

#[derive(Debug, Clone)]
enum CanonicalPropagationRequest {
    Direct(CanonicalBatchRequest),
    Grid(CanonicalGridRequest),
    DirectV2(CanonicalBatchRequestV2),
    GridV2(CanonicalGridRequestV2),
}

impl CanonicalPropagationRequest {
    fn actor_id(&self) -> &ActorId {
        match self {
            Self::Direct(request) => &request.actor_id,
            Self::Grid(request) => &request.actor_id,
            Self::DirectV2(request) => &request.actor_id,
            Self::GridV2(request) => &request.actor_id,
        }
    }

    fn project_id(&self) -> Uuid {
        match self {
            Self::Direct(request) => request.project_id,
            Self::Grid(request) => request.project_id,
            Self::DirectV2(request) => request.project_id,
            Self::GridV2(request) => request.project_id,
        }
    }

    fn is_v2(&self) -> bool {
        matches!(self, Self::DirectV2(_) | Self::GridV2(_))
    }

    fn scope_file_id(&self) -> Option<Uuid> {
        match self {
            Self::Direct(request) => request.intent.scope_file_id(),
            Self::Grid(request) => request.scope_file_id,
            Self::DirectV2(request) => request.intent.scope_file_id(),
            Self::GridV2(request) => request.scope_file_id,
        }
    }

    fn target_file_ids(&self) -> Vec<Option<Uuid>> {
        match self {
            Self::Direct(request) => vec![request.intent.scope_file_id(); request.changes.len()],
            Self::Grid(request) => request
                .groups
                .iter()
                .flat_map(|group| &group.targets)
                .map(|target| Some(target.file_id))
                .collect(),
            Self::DirectV2(request) => vec![request.intent.scope_file_id(); request.changes.len()],
            Self::GridV2(request) => request
                .groups
                .iter()
                .flat_map(|group| &group.targets)
                .map(|target| Some(target.file_id))
                .collect(),
        }
    }
}

/// A verified terminal outcome, typed by the stored schema of its operation.
enum TerminalOutcome {
    V1(ApplyOutcome<BatchEditReceipt>),
    V2(ApplyOutcome<BatchEditReceiptV2>),
}

struct CanonicalOperationIdentity {
    project_id: Uuid,
    actor_id: String,
    kind: String,
    request_schema: i64,
}

/// A schema-1 projection of a live row whose scope was already checked on
/// its raw form.
struct LiveSegment {
    source: String,
    snapshot: SegmentSnapshot,
}

struct RawLiveSegment {
    segment_id: Uuid,
    project_id: Uuid,
    file_id: Uuid,
    file_project_id: Uuid,
    source: String,
    revision: RevisionToken,
    target: String,
    target_present: bool,
}

enum OperationState {
    Terminal(ApplyOutcome<BatchEditReceipt>),
    TerminalV2(ApplyOutcome<BatchEditReceiptV2>),
    Pending,
    Absent,
}

impl From<TerminalOutcome> for OperationState {
    fn from(outcome: TerminalOutcome) -> Self {
        match outcome {
            TerminalOutcome::V1(outcome) => Self::Terminal(outcome),
            TerminalOutcome::V2(outcome) => Self::TerminalV2(outcome),
        }
    }
}

enum StageResult {
    Terminal(ApplyOutcome<BatchEditReceipt>),
    Unstaged(ApplyOutcome<BatchEditReceipt>),
    TerminalV2(ApplyOutcome<BatchEditReceiptV2>),
    UnstagedV2(ApplyOutcome<BatchEditReceiptV2>),
    Pending,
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

    let known = CanonicalKnownRequest::Direct(canonical.clone());
    match stage_operation(db, request.project_id, &operation, &known)? {
        StageResult::Terminal(outcome) | StageResult::Unstaged(outcome) => return Ok(outcome),
        StageResult::TerminalV2(_) | StageResult::UnstagedV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        StageResult::Pending => {}
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match terminal_or_pending(&tx, request.project_id, &operation, &known)? {
        OperationState::Terminal(outcome) => {
            tx.commit()?;
            return Ok(outcome);
        }
        OperationState::TerminalV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        OperationState::Pending => {}
        OperationState::Absent => unreachable!("terminal_or_pending rejects absent operations"),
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
    } = &request.intent
    else {
        return commit_rejection(
            tx,
            &operation,
            "unsupported_intent",
            "a schema-1 batch can only be a propagation; send a schema-2 batch",
        );
    };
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

    let Some(source_raw) = load_raw_live_segment(&tx, *source_segment_id)? else {
        return commit_rejection(
            tx,
            &operation,
            "source_not_found",
            "propagation donor does not exist",
        );
    };
    if !is_raw_in_scope(&source_raw, request.project_id, *scope_file_id) {
        return commit_rejection(
            tx,
            &operation,
            "source_scope_mismatch",
            "propagation donor is outside the declared project or file scope",
        );
    }
    let mut raw_targets = Vec::with_capacity(request.changes.len());
    for change in &request.changes {
        let Some(target) = load_raw_live_segment(&tx, change.segment_id)? else {
            return commit_rejection(
                tx,
                &operation,
                "target_not_found",
                "propagation target does not exist",
            );
        };
        if !is_raw_in_scope(&target, request.project_id, *scope_file_id) {
            return commit_rejection(
                tx,
                &operation,
                "target_scope_mismatch",
                "propagation target is outside the declared project or file scope",
            );
        }
        raw_targets.push((change, target));
    }

    let mut conflicts = Vec::new();
    if source_raw.revision != *source_expected_revision {
        conflicts.push(*source_segment_id);
    }
    conflicts.extend(raw_targets.iter().filter_map(|(change, target)| {
        (target.revision != change.expected_revision).then_some(change.segment_id)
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

    let source = project_live_segment_v1(&tx, source_raw)?;
    let mut loaded_targets = Vec::with_capacity(raw_targets.len());
    for (change, target) in raw_targets {
        loaded_targets.push((change, project_live_segment_v1(&tx, target)?));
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
    complete_dispatch(&tx, request.project_id, &operation)?;
    tx.commit()?;
    Ok(outcome)
}

/// Apply every donor group as one durable operation and one SQLite transaction.
pub fn apply_grid_propagation_batch(
    db: &Database,
    request: &GridPropagationRequest,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    let canonical = CanonicalGridRequest {
        request_schema: GRID_REQUEST_SCHEMA,
        kind: GRID_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        project_id: request.project_id,
        scope_file_id: request.scope_file_id,
        groups: request.groups.clone(),
    };
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        GRID_OPERATION_KIND,
        GRID_REQUEST_SCHEMA,
        serde_json::to_string(&canonical)?,
    );
    let known = CanonicalKnownRequest::Grid(canonical);
    match stage_operation(db, request.project_id, &operation, &known)? {
        StageResult::Terminal(outcome) | StageResult::Unstaged(outcome) => return Ok(outcome),
        StageResult::TerminalV2(_) | StageResult::UnstagedV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        StageResult::Pending => {}
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match terminal_or_pending(&tx, request.project_id, &operation, &known)? {
        OperationState::Terminal(outcome) => {
            tx.commit()?;
            return Ok(outcome);
        }
        OperationState::TerminalV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        OperationState::Pending => {}
        OperationState::Absent => unreachable!("terminal_or_pending rejects absent operations"),
    }
    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.groups.is_empty() {
        return commit_rejection(
            tx,
            &operation,
            "empty_grid",
            "grid propagation must contain at least one donor group",
        );
    }

    let mut donor_ids = std::collections::HashSet::with_capacity(request.groups.len());
    let mut normalized_sources = std::collections::HashSet::with_capacity(request.groups.len());
    for group in &request.groups {
        if group.targets.is_empty() {
            return commit_rejection(
                tx,
                &operation,
                "empty_group",
                "each grid donor group must contain at least one target",
            );
        }
        if group.donor_expected_revision.0 < 0
            || group
                .targets
                .iter()
                .any(|target| target.expected_revision.0 < 0)
        {
            return commit_rejection(
                tx,
                &operation,
                "invalid_revision",
                "expected revisions cannot be negative",
            );
        }
        if !donor_ids.insert(group.donor_segment_id) {
            return commit_rejection(
                tx,
                &operation,
                "duplicate_donor",
                "grid propagation donor IDs must be unique",
            );
        }
        if !normalized_sources.insert(normalize_source(&group.donor_expected_source)) {
            return commit_rejection(
                tx,
                &operation,
                "duplicate_source_group",
                "grid propagation has more than one donor for a normalized source",
            );
        }
    }
    let target_count = request.groups.iter().map(|group| group.targets.len()).sum();
    let mut target_ids = std::collections::HashSet::with_capacity(target_count);
    for group in &request.groups {
        for target in &group.targets {
            if donor_ids.contains(&target.segment_id) {
                return commit_rejection(
                    tx,
                    &operation,
                    "donor_is_target",
                    "a grid donor cannot also be any grid target",
                );
            }
            if !target_ids.insert(target.segment_id) {
                return commit_rejection(
                    tx,
                    &operation,
                    "duplicate_target",
                    "grid propagation target IDs must be unique",
                );
            }
        }
    }

    let mut raw_groups = Vec::with_capacity(request.groups.len());
    for group in &request.groups {
        let Some(donor) = load_raw_live_segment(&tx, group.donor_segment_id)? else {
            return commit_rejection(
                tx,
                &operation,
                "donor_not_found",
                "grid propagation donor does not exist",
            );
        };
        if donor.file_id != group.donor_file_id
            || !is_raw_in_scope(&donor, request.project_id, request.scope_file_id)
        {
            return commit_rejection(
                tx,
                &operation,
                "donor_scope_mismatch",
                "grid propagation donor is outside the declared project or file scope",
            );
        }
        let mut targets = Vec::with_capacity(group.targets.len());
        for expected in &group.targets {
            let Some(target) = load_raw_live_segment(&tx, expected.segment_id)? else {
                return commit_rejection(
                    tx,
                    &operation,
                    "target_not_found",
                    "grid propagation target does not exist",
                );
            };
            if target.file_id != expected.file_id
                || !is_raw_in_scope(&target, request.project_id, request.scope_file_id)
            {
                return commit_rejection(
                    tx,
                    &operation,
                    "target_scope_mismatch",
                    "grid propagation target is outside the declared project or file scope",
                );
            }
            targets.push((expected, target));
        }
        raw_groups.push((group, donor, targets));
    }

    let mut conflicts = Vec::new();
    for (group, donor, targets) in &raw_groups {
        if donor.revision != group.donor_expected_revision {
            conflicts.push(group.donor_segment_id);
        }
        conflicts.extend(targets.iter().filter_map(|(expected, target)| {
            (target.revision != expected.expected_revision).then_some(expected.segment_id)
        }));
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

    let mut loaded_groups = Vec::with_capacity(raw_groups.len());
    for (group, donor, targets) in raw_groups {
        let donor = project_live_segment_v1(&tx, donor)?;
        let mut loaded_targets = Vec::with_capacity(targets.len());
        for (expected, target) in targets {
            loaded_targets.push((expected, project_live_segment_v1(&tx, target)?));
        }
        loaded_groups.push((group, donor, loaded_targets));
    }

    let mut planned = Vec::with_capacity(target_count);
    for (group, donor, targets) in loaded_groups {
        if donor.source != group.donor_expected_source {
            return commit_rejection(
                tx,
                &operation,
                "donor_source_changed",
                "grid donor source changed after the request was captured",
            );
        }
        if donor.snapshot.locked {
            return commit_rejection(
                tx,
                &operation,
                "donor_locked",
                "locked grid donors cannot supply propagation",
            );
        }
        if donor.snapshot.target.is_empty() || donor.snapshot.target.contains('\0') {
            return commit_rejection(
                tx,
                &operation,
                "invalid_donor_target",
                "grid donor must have a nonempty valid target",
            );
        }
        let normalized = normalize_source(&donor.source);
        for (expected, target) in targets {
            if target.snapshot.locked {
                return commit_rejection(
                    tx,
                    &operation,
                    "segment_locked",
                    "locked grid propagation targets cannot be changed",
                );
            }
            if !target.snapshot.target.is_empty() {
                return commit_rejection(
                    tx,
                    &operation,
                    "target_not_empty",
                    "grid propagation only fills empty targets",
                );
            }
            if normalize_source(&target.source) != normalized {
                return commit_rejection(
                    tx,
                    &operation,
                    "source_mismatch",
                    "grid target source does not match its donor after core normalization",
                );
            }
            let mut after = target.snapshot;
            after.target = donor.snapshot.target.clone();
            after.status = SegmentStatus::Draft;
            planned.push(PlannedSegmentChange {
                expected_revision: expected.expected_revision,
                after,
            });
        }
    }
    let outcome = apply_planned_changes(&tx, &operation, &planned)?;
    complete_dispatch(&tx, request.project_id, &operation)?;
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

    let known = CanonicalKnownRequest::Undo(canonical.clone());
    match stage_operation(db, request.project_id, &operation, &known)? {
        StageResult::Terminal(outcome) | StageResult::Unstaged(outcome) => return Ok(outcome),
        StageResult::TerminalV2(_) | StageResult::UnstagedV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        StageResult::Pending => {}
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match terminal_or_pending(&tx, request.project_id, &operation, &known)? {
        OperationState::Terminal(outcome) => {
            tx.commit()?;
            return Ok(outcome);
        }
        OperationState::TerminalV2(_) => {
            return Err(invalid_stored(
                "schema-1 request resolved to a schema-2 terminal outcome",
            ));
        }
        OperationState::Pending => {}
        OperationState::Absent => unreachable!("terminal_or_pending rejects absent operations"),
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
    let original_request = decode_known_propagation(&original)?;
    verify_terminal_provenance(
        &repo,
        request.original_operation_id,
        &original,
        &original_request,
    )?;
    if original_request.project_id() != request.project_id {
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
        original_request.actor_id(),
        &ApplyOutcome::Applied {
            operation_id: request.original_operation_id,
            value: original_receipt.clone(),
        },
        &journal,
    )?;
    verify_original_history_any(&original_request, &original_receipt, &journal)?;

    let scope_file_id = original_request.scope_file_id();
    let mut conflicts = Vec::new();
    let target_file_ids = original_request.target_file_ids();
    let mut raw_targets = Vec::with_capacity(original_receipt.changes.len());
    for (received, target_file_id) in original_receipt.changes.iter().zip(target_file_ids) {
        let Some(current) = load_raw_live_segment(&tx, received.segment_id)? else {
            return commit_rejection(
                tx,
                &operation,
                "target_not_found",
                "an original propagation target no longer exists",
            );
        };
        if !is_raw_in_scope(&current, request.project_id, scope_file_id)
            || target_file_id.is_some_and(|file_id| current.file_id != file_id)
        {
            return commit_rejection(
                tx,
                &operation,
                "target_scope_mismatch",
                "an original propagation target is outside its declared scope",
            );
        }
        if current.revision != received.after.revision {
            conflicts.push(received.segment_id);
        }
        raw_targets.push((received, current));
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

    let mut planned = Vec::with_capacity(journal.len());
    for (received, current) in raw_targets {
        let current = project_live_segment_v1(&tx, current)?;
        if !same_editable_state(&current.snapshot, &received.after)? {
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
    complete_dispatch(&tx, request.project_id, &operation)?;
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
        commit: Commit::Write,
    }
}

fn stage_operation(
    db: &Database,
    project_id: Uuid,
    operation: &OperationEnvelope,
    request: &CanonicalKnownRequest,
) -> Result<StageResult, EditServiceError> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = stage_operation_in_tx(&tx, project_id, operation, request)?;
    tx.commit()?;
    Ok(state)
}

/// [`stage_operation`] on the caller's transaction. A preview stages on the
/// same transaction as the data it then plans, so that rolling it back takes
/// the staged dispatch with everything else.
fn stage_operation_in_tx(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
    request: &CanonicalKnownRequest,
) -> Result<StageResult, EditServiceError> {
    let state = match inspect_operation_state(tx, project_id, operation, request)? {
        OperationState::Absent => {
            // Schema 2 has no representability preflight: present-empty is
            // representable, so only project existence is checked before
            // the pending dispatch is inserted.
            let unstaged = if request.is_v2() {
                preflight_new_v2(tx, request)?.map(StageResult::UnstagedV2)
            } else {
                preflight_new_v1(tx, operation, request)?.map(StageResult::Unstaged)
            };
            if let Some(unstaged) = unstaged {
                unstaged
            } else {
                OperationRepository::new(tx)
                    .insert_dispatch(&new_dispatch(project_id, operation))?;
                StageResult::Pending
            }
        }
        OperationState::Terminal(outcome) => StageResult::Terminal(outcome),
        OperationState::TerminalV2(outcome) => StageResult::TerminalV2(outcome),
        OperationState::Pending => StageResult::Pending,
    };
    Ok(state)
}

fn terminal_or_pending(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
    request: &CanonicalKnownRequest,
) -> Result<OperationState, EditServiceError> {
    match inspect_operation_state(tx, project_id, operation, request)? {
        OperationState::Absent => Err(invalid_stored(
            "batch data transaction has no matching staged dispatch",
        )),
        state => Ok(state),
    }
}

fn inspect_operation_state(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
    request: &CanonicalKnownRequest,
) -> Result<OperationState, EditServiceError> {
    let repo = OperationRepository::new(tx);
    let stored_operation = repo.find_operation(operation.operation_id)?;
    let stored_dispatch = repo.find_dispatch(operation.operation_id)?;
    let legacy = repo.is_legacy_operation(operation.operation_id)?;

    if let Some(stored) = stored_operation {
        verify_stored_operation(&stored)?;
        if stored.request_json != operation.request_json {
            return Ok(reused_operation_id(request));
        }
        verify_stored_metadata(
            &stored,
            &operation.kind,
            operation.request_schema,
            &operation.actor_id,
        )?;
        match (stored_dispatch.as_ref(), legacy) {
            (Some(dispatch), false) => {
                verify_dispatch(dispatch, project_id, operation, "completed")?
            }
            (None, true) => {}
            (Some(_), true) => {
                return Err(invalid_stored(
                    "operation is marked as both dispatched and pre-v9 legacy",
                ));
            }
            (None, false) => {
                return Err(invalid_stored(
                    "known terminal operation has no dispatch or pre-v9 provenance",
                ));
            }
        }
        return Ok(OperationState::from(verify_terminal_operation(
            tx,
            operation.operation_id,
            &stored,
            request,
        )?));
    }

    if legacy {
        return Err(invalid_stored(
            "pre-v9 operation marker references a missing terminal operation",
        ));
    }
    match stored_dispatch {
        Some(dispatch) => {
            if !dispatch_identity_matches(&dispatch, project_id, operation) {
                return Ok(reused_operation_id(request));
            }
            verify_dispatch(&dispatch, project_id, operation, "pending")?;
            Ok(OperationState::Pending)
        }
        None => Ok(OperationState::Absent),
    }
}

/// The same rejection in the receipt shape of the *incoming* request: a
/// schema-2 caller never receives a schema-1 outcome and vice versa.
fn reused_operation_id(request: &CanonicalKnownRequest) -> OperationState {
    const CODE: &str = "operation_id_reused";
    const MESSAGE: &str = "operation ID is already bound to a different canonical request";
    if request.is_v2() {
        OperationState::TerminalV2(rejected(CODE, MESSAGE))
    } else {
        OperationState::Terminal(rejected(CODE, MESSAGE))
    }
}

fn verify_dispatch(
    stored: &StoredOperationDispatch,
    project_id: Uuid,
    operation: &OperationEnvelope,
    expected_state: &str,
) -> Result<(), EditServiceError> {
    verify_dispatch_storage(stored, project_id, &operation.actor_id)?;
    let exact =
        dispatch_identity_matches(stored, project_id, operation) && stored.state == expected_state;
    let valid_times = match expected_state {
        "pending" => stored.completed_at.is_none() && stored.acknowledged_at.is_none(),
        "completed" => stored.completed_at.is_some(),
        _ => false,
    };
    if !exact || !valid_times {
        return Err(invalid_stored(
            "dispatch row disagrees with canonical operation identity or state",
        ));
    }
    Ok(())
}

fn dispatch_identity_matches(
    stored: &StoredOperationDispatch,
    project_id: Uuid,
    operation: &OperationEnvelope,
) -> bool {
    stored.operation_id == operation.operation_id
        && stored.project_id == project_id.to_string()
        && stored.kind == operation.kind
        && stored.actor_id == operation.actor_id.0
        && stored.request_schema == operation.request_schema
        && stored.request_sha256 == operation.request_sha256
        && stored.request_json == operation.request_json
}

fn new_dispatch<'a>(
    project_id: Uuid,
    operation: &'a OperationEnvelope,
) -> NewOperationDispatch<'a> {
    NewOperationDispatch {
        operation_id: operation.operation_id,
        project_id,
        kind: &operation.kind,
        actor_id: &operation.actor_id,
        request_schema: operation.request_schema,
        request_sha256: &operation.request_sha256,
        request_json: &operation.request_json,
    }
}

fn complete_dispatch(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
) -> Result<(), EditServiceError> {
    OperationRepository::new(tx)
        .complete_dispatch(&new_dispatch(project_id, operation))
        .map_err(Into::into)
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
        let project_id = canonical_project_id(&operation.request_json)?;
        // A rejection or conflict addressed no segment durably: its
        // context is plain, its scope the request's project.
        let scope = ProvenanceScope::project(project_id, vec![]);
        insert_outcome(
            &tx,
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
        repo.complete_dispatch(&new_dispatch(project_id, operation))?;
    }
    tx.commit()?;
    Ok(outcome)
}

/// The unstaged rejection for a request whose project does not exist. The
/// dispatch table's project foreign key would refuse the INSERT, so the
/// rejection is returned without staging in either schema.
fn missing_project_rejection<T>(request: &CanonicalKnownRequest) -> ApplyOutcome<T> {
    match request {
        CanonicalKnownRequest::Direct(_) | CanonicalKnownRequest::DirectV2(_) => rejected(
            "source_scope_mismatch",
            "propagation donor is outside the declared project or file scope",
        ),
        CanonicalKnownRequest::Grid(_) | CanonicalKnownRequest::GridV2(_) => rejected(
            "donor_scope_mismatch",
            "grid propagation donors are outside the declared project",
        ),
        CanonicalKnownRequest::Undo(_) | CanonicalKnownRequest::UndoV2(_) => rejected(
            "original_project_mismatch",
            "original propagation belongs to a different project",
        ),
    }
}

/// Schema-2 staging preflight. Deliberately *not* a representability check:
/// every live target pair is representable under schema 2.
fn preflight_new_v2(
    tx: &Transaction<'_>,
    request: &CanonicalKnownRequest,
) -> Result<Option<ApplyOutcome<BatchEditReceiptV2>>, EditServiceError> {
    if !project_exists_in_tx(tx, request.project_id())? {
        return Ok(Some(missing_project_rejection(request)));
    }
    if let CanonicalKnownRequest::UndoV2(undo) = request {
        // As schema 1 does, verify an existing original's provenance and
        // history before a dispatch is staged for it: a corrupt original is
        // an error with zero writes, not a pending dispatch that can never
        // resume. Rejections (missing, foreign, unapplied) stay durable and
        // are decided in the data transaction.
        let repo = OperationRepository::new(tx);
        if let Some(original) = repo.find_operation(undo.original_operation_id)? {
            let original_request =
                decode_original_request(&repo, undo.original_operation_id, &original)?;
            if original_request.project_id() == undo.project_id {
                verify_original_outcome(tx, undo.original_operation_id, &original, original_request)?;
            }
        }
    }
    Ok(None)
}

fn preflight_new_v1(
    tx: &Transaction<'_>,
    operation: &OperationEnvelope,
    request: &CanonicalKnownRequest,
) -> Result<Option<ApplyOutcome<BatchEditReceipt>>, EditServiceError> {
    if request.is_v2() {
        return Err(invalid_stored(
            "schema-1 preflight received a schema-2 request",
        ));
    }
    if !project_exists_in_tx(tx, request.project_id())? {
        return Ok(Some(missing_project_rejection(request)));
    }
    if !new_v1_request_is_structurally_valid(operation.operation_id, request) {
        return Ok(None);
    }
    if let CanonicalKnownRequest::Undo(request) = request {
        if let Some(original) =
            OperationRepository::new(tx).find_operation(request.original_operation_id)?
        {
            if matches!(
                original.kind.as_str(),
                BATCH_OPERATION_KIND | GRID_OPERATION_KIND
            ) && original.request_schema == 2
            {
                return Ok(Some(rejected(
                    "original_schema_unsupported",
                    "schema-1 undo cannot target a non-schema-1 propagation",
                )));
            }
        }
    }

    let unrepresentable = match request {
        CanonicalKnownRequest::Direct(request) => {
            let scope_file_id = request.intent.scope_file_id();
            let mut unrepresentable = match request.intent.donor() {
                Some((source_segment_id, source_expected_revision)) => {
                    raw_segment_is_unrepresentable_in_scope(
                        tx,
                        source_segment_id,
                        source_expected_revision,
                        request.project_id,
                        scope_file_id,
                        None,
                    )?
                }
                None => false,
            };
            for change in &request.changes {
                unrepresentable |= raw_segment_is_unrepresentable_in_scope(
                    tx,
                    change.segment_id,
                    change.expected_revision,
                    request.project_id,
                    scope_file_id,
                    None,
                )?;
            }
            unrepresentable
        }
        CanonicalKnownRequest::Grid(request) => {
            let mut unrepresentable = false;
            for group in &request.groups {
                unrepresentable |= raw_segment_is_unrepresentable_in_scope(
                    tx,
                    group.donor_segment_id,
                    group.donor_expected_revision,
                    request.project_id,
                    request.scope_file_id,
                    Some(group.donor_file_id),
                )?;
                for target in &group.targets {
                    unrepresentable |= raw_segment_is_unrepresentable_in_scope(
                        tx,
                        target.segment_id,
                        target.expected_revision,
                        request.project_id,
                        request.scope_file_id,
                        Some(target.file_id),
                    )?;
                }
            }
            unrepresentable
        }
        CanonicalKnownRequest::Undo(request) => preflight_new_v1_undo(tx, request)?,
        CanonicalKnownRequest::DirectV2(_)
        | CanonicalKnownRequest::GridV2(_)
        | CanonicalKnownRequest::UndoV2(_) => unreachable!("guarded above"),
    };
    Ok(unrepresentable.then(|| {
        rejected(
            "legacy_state_unrepresentable",
            "schema-1 cannot represent an intentionally present empty target",
        )
    }))
}

fn new_v1_request_is_structurally_valid(
    operation_id: OperationId,
    request: &CanonicalKnownRequest,
) -> bool {
    if !valid_scoped_actor(request.actor_id()) {
        return false;
    }
    match request {
        CanonicalKnownRequest::Direct(request) => {
            // Only a propagation can be a schema-1 batch.
            let Some((source_segment_id, source_expected_revision)) = request.intent.donor() else {
                return false;
            };
            if request.changes.is_empty()
                || source_expected_revision.0 < 0
                || request
                    .changes
                    .iter()
                    .any(|change| change.expected_revision.0 < 0)
            {
                return false;
            }
            let mut target_ids = std::collections::HashSet::with_capacity(request.changes.len());
            request.changes.iter().all(|change| {
                change.segment_id != source_segment_id && target_ids.insert(change.segment_id)
            })
        }
        CanonicalKnownRequest::Grid(request) => {
            if request.groups.is_empty() {
                return false;
            }
            let mut donor_ids = std::collections::HashSet::with_capacity(request.groups.len());
            let mut normalized_sources =
                std::collections::HashSet::with_capacity(request.groups.len());
            if request.groups.iter().any(|group| {
                group.targets.is_empty()
                    || group.donor_expected_revision.0 < 0
                    || group
                        .targets
                        .iter()
                        .any(|target| target.expected_revision.0 < 0)
                    || !donor_ids.insert(group.donor_segment_id)
                    || !normalized_sources.insert(normalize_source(&group.donor_expected_source))
            }) {
                return false;
            }
            let mut target_ids = std::collections::HashSet::new();
            request.groups.iter().all(|group| {
                group.targets.iter().all(|target| {
                    !donor_ids.contains(&target.segment_id) && target_ids.insert(target.segment_id)
                })
            })
        }
        CanonicalKnownRequest::Undo(request) => operation_id != request.original_operation_id,
        CanonicalKnownRequest::DirectV2(_)
        | CanonicalKnownRequest::GridV2(_)
        | CanonicalKnownRequest::UndoV2(_) => false,
    }
}

fn preflight_new_v1_undo(
    tx: &Transaction<'_>,
    request: &CanonicalUndoRequest,
) -> Result<bool, EditServiceError> {
    let repo = OperationRepository::new(tx);
    let Some(original) = repo.find_operation(request.original_operation_id)? else {
        return Ok(false);
    };
    let original_request = decode_known_propagation(&original)?;
    verify_terminal_provenance(
        &repo,
        request.original_operation_id,
        &original,
        &original_request,
    )?;
    if original_request.project_id() != request.project_id {
        return Ok(false);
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
        ApplyOutcome::Conflict { .. } | ApplyOutcome::Rejected { .. } => return Ok(false),
    };
    let journal = load_journal_changes(tx, request.original_operation_id)?;
    verify_operation_history(
        request.original_operation_id,
        original_request.actor_id(),
        &ApplyOutcome::Applied {
            operation_id: request.original_operation_id,
            value: original_receipt.clone(),
        },
        &journal,
    )?;
    verify_original_history_any(&original_request, &original_receipt, &journal)?;

    let scope_file_id = original_request.scope_file_id();
    let target_file_ids = original_request.target_file_ids();
    let mut unrepresentable = false;
    for (received, target_file_id) in original_receipt.changes.iter().zip(target_file_ids) {
        unrepresentable |= raw_segment_is_unrepresentable_in_scope(
            tx,
            received.segment_id,
            received.after.revision,
            request.project_id,
            scope_file_id,
            target_file_id,
        )?;
    }
    Ok(unrepresentable)
}

fn raw_segment_is_unrepresentable_in_scope(
    tx: &Transaction<'_>,
    segment_id: Uuid,
    expected_revision: RevisionToken,
    project_id: Uuid,
    scope_file_id: Option<Uuid>,
    exact_file_id: Option<Uuid>,
) -> Result<bool, EditServiceError> {
    let Some(segment) = load_raw_live_segment(tx, segment_id)? else {
        return Ok(false);
    };
    if !is_raw_in_scope(&segment, project_id, scope_file_id)
        || exact_file_id.is_some_and(|file_id| segment.file_id != file_id)
    {
        return Ok(false);
    }
    Ok(
        segment.revision == expected_revision
            && segment.target_present
            && segment.target.is_empty(),
    )
}

fn load_raw_live_segment(
    tx: &Transaction<'_>,
    segment_id: Uuid,
) -> Result<Option<RawLiveSegment>, EditServiceError> {
    let identity = tx
        .query_row(
            "SELECT s.project_id, s.file_id, pf.project_id, s.source,
                    s.edit_revision, s.target, s.target_present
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
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((project_id, file_id, file_project_id, source, revision, target, target_present)) =
        identity
    else {
        return Ok(None);
    };
    let project_id = parse_stored_uuid(&project_id, "segment project_id")?;
    let file_id = parse_stored_uuid(&file_id, "segment file_id")?;
    let file_project_id = file_project_id
        .ok_or_else(|| invalid_stored("segment references a missing project file"))?;
    let file_project_id = parse_stored_uuid(&file_project_id, "project file project_id")?;
    if revision < 0 {
        return Err(invalid_stored(format!(
            "segment {segment_id} has negative edit revision {revision}"
        )));
    }
    let target_present = match target_present {
        0 => false,
        1 => true,
        value => {
            return Err(invalid_stored(format!(
                "segment {segment_id} has non-boolean target_present {value}"
            )));
        }
    };
    if !target_present && !target.is_empty() {
        return Err(invalid_stored(format!(
            "segment {segment_id} has nonempty absent target text"
        )));
    }
    Ok(Some(RawLiveSegment {
        segment_id,
        project_id,
        file_id,
        file_project_id,
        source,
        revision: RevisionToken(revision),
        target,
        target_present,
    }))
}

fn project_live_segment_v1(
    tx: &Transaction<'_>,
    raw: RawLiveSegment,
) -> Result<LiveSegment, EditServiceError> {
    let snapshot = OperationRepository::new(tx)
        .load_segment_snapshot_v1(raw.segment_id)?
        .ok_or_else(|| invalid_stored("segment disappeared while loading its snapshot"))?;
    Ok(LiveSegment {
        source: raw.source,
        snapshot,
    })
}

fn is_raw_in_scope(
    segment: &RawLiveSegment,
    project_id: Uuid,
    scope_file_id: Option<Uuid>,
) -> bool {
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

fn project_exists(db: &Database, project_id: Uuid) -> Result<bool, EditServiceError> {
    let conn = db.get()?;
    project_exists_in_tx(&conn, project_id)
}

fn project_exists_in_tx(
    conn: &rusqlite::Connection,
    project_id: Uuid,
) -> Result<bool, EditServiceError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?)",
        [project_id.to_string()],
        |row| row.get(0),
    )?)
}

fn canonical_project_id(request_json: &str) -> Result<Uuid, EditServiceError> {
    let value: serde_json::Value = serde_json::from_str(request_json)?;
    let project_id = value
        .get("project_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid_stored("canonical batch request has no project_id"))?;
    parse_stored_uuid(project_id, "canonical request project_id")
}

fn canonical_operation_identity(
    request_json: &str,
) -> Result<CanonicalOperationIdentity, EditServiceError> {
    let value: serde_json::Value = serde_json::from_str(request_json)?;
    let project_id = value
        .get("project_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid_stored("canonical batch request has no string project_id"))?;
    let actor_id = value
        .get("actor_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid_stored("canonical batch request has no string actor_id"))?;
    let kind = value
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid_stored("canonical batch request has no string kind"))?;
    let request_schema = value
        .get("request_schema")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| invalid_stored("canonical batch request has no integer request_schema"))?;
    Ok(CanonicalOperationIdentity {
        project_id: parse_stored_uuid(project_id, "canonical request project_id")?,
        actor_id: actor_id.to_string(),
        kind: kind.to_string(),
        request_schema,
    })
}

fn verify_terminal_operation(
    tx: &Transaction<'_>,
    operation_id: OperationId,
    stored: &StoredOperation,
    request: &CanonicalKnownRequest,
) -> Result<TerminalOutcome, EditServiceError> {
    if request.is_v2() {
        return verify_terminal_operation_v2(tx, operation_id, stored, request).map(TerminalOutcome::V2);
    }
    verify_known_metadata(stored, request)?;
    let outcome: ApplyOutcome<BatchEditReceipt> = decode_canonical(&stored.outcome_json)?;
    let journal = load_journal_changes(tx, operation_id)?;
    verify_operation_history(operation_id, known_actor(request), &outcome, &journal)?;
    match request {
        CanonicalKnownRequest::Undo(request) => {
            verify_undo_terminal(tx, operation_id, request, &outcome, &journal)?
        }
        _ if matches!(outcome, ApplyOutcome::Applied { .. }) => {
            let ApplyOutcome::Applied { value, .. } = &outcome else {
                unreachable!()
            };
            match request {
                CanonicalKnownRequest::Direct(request) => {
                    verify_original_history(request, value, &journal)?
                }
                CanonicalKnownRequest::Grid(request) => {
                    verify_grid_history(request, value, &journal)?
                }
                CanonicalKnownRequest::Undo(_)
                | CanonicalKnownRequest::DirectV2(_)
                | CanonicalKnownRequest::GridV2(_)
                | CanonicalKnownRequest::UndoV2(_) => unreachable!(),
            }
        }
        _ => {}
    }
    Ok(TerminalOutcome::V1(outcome))
}

fn verify_undo_terminal(
    tx: &Transaction<'_>,
    undo_operation_id: OperationId,
    request: &CanonicalUndoRequest,
    outcome: &ApplyOutcome<BatchEditReceipt>,
    _journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    if let ApplyOutcome::Rejected { code, message } = outcome {
        return verify_known_undo_rejection(code, message);
    }
    if !valid_scoped_actor(&request.actor_id) {
        return Err(invalid_stored(
            "non-rejected undo outcome has an invalid canonical actor",
        ));
    }
    if undo_operation_id == request.original_operation_id {
        return Err(invalid_stored(
            "non-rejected undo outcome targets its own operation ID",
        ));
    }

    let repo = OperationRepository::new(tx);
    let Some(original) = repo.find_operation(request.original_operation_id)? else {
        return Err(invalid_stored(
            "non-rejected undo outcome has no original operation",
        ));
    };
    let original_request = decode_known_propagation(&original)?;
    verify_terminal_provenance(
        &repo,
        request.original_operation_id,
        &original,
        &original_request,
    )?;
    if original_request.project_id() != request.project_id {
        return Err(invalid_stored(
            "non-rejected undo outcome crosses project scope",
        ));
    }

    let original_outcome: ApplyOutcome<BatchEditReceipt> =
        decode_canonical(&original.outcome_json)?;
    let original_journal = load_journal_changes(tx, request.original_operation_id)?;
    verify_operation_history(
        request.original_operation_id,
        original_request.actor_id(),
        &original_outcome,
        &original_journal,
    )?;
    let original_receipt = match &original_outcome {
        ApplyOutcome::Applied {
            operation_id,
            value,
        } if *operation_id == request.original_operation_id => value,
        ApplyOutcome::Applied { .. } => {
            return Err(invalid_stored(
                "original applied outcome carries a different operation ID",
            ));
        }
        ApplyOutcome::Conflict { .. } | ApplyOutcome::Rejected { .. } => {
            return Err(invalid_stored(
                "non-rejected undo outcome targets an unapplied original operation",
            ));
        }
    };
    verify_original_history_any(&original_request, original_receipt, &original_journal)?;

    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            let changed = original_receipt
                .changes
                .iter()
                .filter(|change| change.changed)
                .collect::<Vec<_>>();
            if value.changes.len() != changed.len() {
                return Err(invalid_stored(
                    "undo receipt does not reverse every changed original target",
                ));
            }
            for (original, undone) in changed.into_iter().zip(&value.changes) {
                let mut expected_after = original.before.clone();
                expected_after.revision = RevisionToken(
                    original
                        .after
                        .revision
                        .0
                        .checked_add(1)
                        .ok_or_else(|| invalid_stored("undo receipt revision overflow"))?,
                );
                expected_after.modified_by = Some(request.actor_id.0.clone());
                if undone.segment_id != original.segment_id
                    || !undone.changed
                    || json_value(&undone.before)? != json_value(&original.after)?
                    || json_value(&undone.after)? != json_value(&expected_after)?
                {
                    return Err(invalid_stored(
                        "undo receipt is not the exact reversal of its original receipt",
                    ));
                }
            }
            Ok(())
        }
        ApplyOutcome::Conflict { entity_ids } => {
            let original_ids = original_receipt
                .changes
                .iter()
                .map(|change| change.segment_id)
                .collect::<std::collections::HashSet<_>>();
            let mut seen = std::collections::HashSet::with_capacity(entity_ids.len());
            if entity_ids.is_empty()
                || entity_ids
                    .iter()
                    .any(|entity_id| !original_ids.contains(entity_id) || !seen.insert(*entity_id))
            {
                return Err(invalid_stored(
                    "undo conflict does not identify original receipt targets",
                ));
            }
            Ok(())
        }
        ApplyOutcome::Rejected { .. } => unreachable!(),
    }
}

fn verify_known_undo_rejection(code: &str, message: &str) -> Result<(), EditServiceError> {
    let recognized = matches!(
        (code, message),
        (
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier"
        ) | (
            "invalid_original_operation",
            "undo operation must have a distinct operation ID"
        ) | (
            "original_not_found",
            "original propagation operation does not exist"
        ) | (
            "original_project_mismatch",
            "original propagation belongs to a different project"
        ) | (
            "original_not_applied",
            "only an applied propagation operation can be undone"
        ) | (
            "target_not_found",
            "an original propagation target no longer exists"
        ) | (
            "target_scope_mismatch",
            "an original propagation target is outside its declared scope"
        )
    );
    if recognized {
        Ok(())
    } else {
        Err(invalid_stored(
            "terminal undo rejection has an unknown code or message",
        ))
    }
}

/// Return exact unacknowledged dispatches and the newest durable propagation.
/// This API is read-only; native ownership is enforced by the later adapter.
pub fn discover_batch_recovery(
    db: &Database,
    request: &DiscoverBatchRecoveryRequest,
) -> Result<BatchRecoveryState, EditServiceError> {
    validate_recovery_scope(db, request.project_id, &request.actor_id)?;
    let mut conn = db.get()?;
    let tx = conn.transaction()?;
    let repo = OperationRepository::new(&tx);
    validate_relevant_dispatch_ledger(&tx, &repo, request.project_id, &request.actor_id)?;
    let mut unacknowledged = Vec::new();
    let mut unacknowledged_v2 = Vec::new();
    for dispatch in repo.list_unacknowledged_dispatches(request.project_id, &request.actor_id)? {
        verify_dispatch_storage(&dispatch, request.project_id, &request.actor_id)?;
        let known = match decode_dispatch_request(&dispatch)? {
            Some(known) => known,
            None => {
                verify_unsupported_dispatch_pair(&repo, &dispatch)?;
                unacknowledged.push(RecoverableBatchOperation::Unsupported {
                    operation_id: dispatch.operation_id,
                    kind: dispatch.kind,
                    request_schema: dispatch.request_schema,
                });
                continue;
            }
        };
        match dispatch.state.as_str() {
            "pending" => {
                if repo.find_operation(dispatch.operation_id)?.is_some()
                    || repo.is_legacy_operation(dispatch.operation_id)?
                {
                    return Err(invalid_stored(
                        "pending dispatch has terminal or legacy operation state",
                    ));
                }
                match public_recovery_request(dispatch.operation_id, &known) {
                    PublicRecoveryRequest::V1(request) => {
                        unacknowledged.push(RecoverableBatchOperation::Pending {
                            operation_id: dispatch.operation_id,
                            request,
                        })
                    }
                    PublicRecoveryRequest::V2(request) => {
                        unacknowledged_v2.push(RecoverableBatchOperationV2::Pending {
                            operation_id: dispatch.operation_id,
                            request,
                        })
                    }
                }
            }
            "completed" => {
                let stored = repo.find_operation(dispatch.operation_id)?.ok_or_else(|| {
                    invalid_stored("completed dispatch has no terminal operation")
                })?;
                if repo.is_legacy_operation(dispatch.operation_id)? {
                    return Err(invalid_stored(
                        "completed dispatch is also marked pre-v9 legacy",
                    ));
                }
                verify_operation_matches_dispatch(&stored, &dispatch)?;
                let outcome =
                    verify_terminal_operation(&tx, dispatch.operation_id, &stored, &known)?;
                match (public_recovery_request(dispatch.operation_id, &known), outcome) {
                    (PublicRecoveryRequest::V1(request), TerminalOutcome::V1(outcome)) => {
                        unacknowledged.push(RecoverableBatchOperation::Completed {
                            operation_id: dispatch.operation_id,
                            request,
                            outcome,
                        })
                    }
                    (PublicRecoveryRequest::V2(request), TerminalOutcome::V2(outcome)) => {
                        unacknowledged_v2.push(RecoverableBatchOperationV2::Completed {
                            operation_id: dispatch.operation_id,
                            request,
                            outcome,
                        })
                    }
                    _ => {
                        return Err(invalid_stored(
                            "terminal outcome schema disagrees with its dispatch request",
                        ))
                    }
                }
            }
            _ => return Err(invalid_stored("dispatch has an unsupported state")),
        }
    }

    let (latest_propagation, latest_propagation_v2) =
        discover_latest_propagation(&tx, &repo, request.project_id, &request.actor_id)?;
    tx.commit()?;
    Ok(BatchRecoveryState {
        unacknowledged,
        latest_propagation,
        unacknowledged_v2,
        latest_propagation_v2,
    })
}

fn validate_relevant_dispatch_ledger(
    tx: &Transaction<'_>,
    repo: &OperationRepository<'_>,
    project_id: Uuid,
    actor_id: &ActorId,
) -> Result<(), EditServiceError> {
    for dispatch in repo.list_batch_dispatch_candidates()? {
        let dispatch_project = parse_stored_uuid(&dispatch.project_id, "dispatch project_id")?;
        let canonical = match canonical_operation_identity(&dispatch.request_json) {
            Ok(identity) => identity,
            Err(_error) if dispatch_project != project_id => continue,
            Err(error) => return Err(error),
        };
        if canonical.project_id != dispatch_project {
            if canonical.project_id == project_id || dispatch_project == project_id {
                return Err(invalid_stored(
                    "dispatch project disagrees with its canonical request",
                ));
            }
            continue;
        }
        if canonical.project_id != project_id {
            continue;
        }
        if canonical.actor_id != actor_id.0 && dispatch.actor_id != actor_id.0 {
            continue;
        }
        if canonical.actor_id != dispatch.actor_id
            || canonical.kind != dispatch.kind
            || canonical.request_schema != dispatch.request_schema
        {
            return Err(invalid_stored(
                "dispatch columns disagree with its canonical request identity",
            ));
        }
        verify_dispatch_storage(&dispatch, project_id, actor_id)?;
        let known = decode_dispatch_request(&dispatch)?.ok_or_else(|| {
            invalid_stored("supported dispatch candidate became structurally unsupported")
        })?;
        match dispatch.state.as_str() {
            "pending" => {
                if repo.find_operation(dispatch.operation_id)?.is_some()
                    || repo.is_legacy_operation(dispatch.operation_id)?
                {
                    return Err(invalid_stored(
                        "pending dispatch has terminal or legacy operation state",
                    ));
                }
            }
            "completed" => {
                let operation = repo.find_operation(dispatch.operation_id)?.ok_or_else(|| {
                    invalid_stored("completed dispatch has no terminal operation")
                })?;
                if repo.is_legacy_operation(dispatch.operation_id)? {
                    return Err(invalid_stored(
                        "completed dispatch is also marked pre-v9 legacy",
                    ));
                }
                verify_operation_matches_dispatch(&operation, &dispatch)?;
                verify_terminal_operation(tx, dispatch.operation_id, &operation, &known)?;
            }
            _ => return Err(invalid_stored("dispatch has an unsupported state")),
        }
    }
    Ok(())
}

/// Retry only the immutable request already held by a known dispatch.
///
/// This is the schema-1 surface: its receipt type cannot carry presence, so
/// a schema-2 dispatch is refused here before any planning and resumes
/// through [`resume_batch_operation_v2`] instead.
pub fn resume_batch_operation(
    db: &Database,
    request: &ResumeBatchOperationRequest,
) -> Result<ApplyOutcome<BatchEditReceipt>, EditServiceError> {
    let known = resumable_request(db, request)?;
    if known.is_v2() {
        return Err(invalid_stored(
            "schema-2 dispatches resume through resume_batch_operation_v2",
        ));
    }
    match resume_known_request(db, request.operation_id, known, Commit::Write)? {
        ResumedBatchOutcome::V1(outcome) => Ok(outcome),
        ResumedBatchOutcome::V2(_) => Err(invalid_stored(
            "schema-1 dispatch resumed to a schema-2 outcome",
        )),
    }
}

/// Version-dispatched resume: a paused dispatch of either schema resumes
/// with its original canonical bytes, its own planner and its own outcome
/// type, tagged explicitly.
pub fn resume_batch_operation_v2(
    db: &Database,
    request: &ResumeBatchOperationRequest,
) -> Result<ResumedBatchOutcome, EditServiceError> {
    resume_batch_operation_v2_with(db, request, Commit::Write)
}

/// [`resume_batch_operation_v2`], kept or rolled back. A schema-2 dispatch
/// previews exactly; a schema-1 dispatch has no preview
/// ([`EditServiceError::NoPreview`]).
pub fn resume_batch_operation_v2_with(
    db: &Database,
    request: &ResumeBatchOperationRequest,
    commit: Commit,
) -> Result<ResumedBatchOutcome, EditServiceError> {
    let known = resumable_request(db, request)?;
    if commit.is_preview() && !known.is_v2() {
        return Err(EditServiceError::NoPreview(
            "a schema-1 batch dispatch is replayed by the schema-1 engine, which has no rollback mode",
        ));
    }
    resume_known_request(db, request.operation_id, known, commit)
}

fn resumable_request(
    db: &Database,
    request: &ResumeBatchOperationRequest,
) -> Result<CanonicalKnownRequest, EditServiceError> {
    validate_recovery_scope(db, request.project_id, &request.actor_id)?;
    let conn = db.get()?;
    let repo = OperationRepository::new(&conn);
    let dispatch = repo
        .find_dispatch(request.operation_id)?
        .ok_or_else(|| invalid_stored("batch recovery dispatch does not exist"))?;
    verify_dispatch_storage(&dispatch, request.project_id, &request.actor_id)?;
    let known = decode_dispatch_request(&dispatch)?.ok_or_else(|| {
        invalid_stored("operation kind or schema is unsupported for batch replay")
    })?;
    match dispatch.state.as_str() {
        "pending" => {
            if repo.find_operation(request.operation_id)?.is_some()
                || repo.is_legacy_operation(request.operation_id)?
            {
                return Err(invalid_stored(
                    "pending dispatch has terminal or legacy operation state",
                ));
            }
        }
        "completed" => {
            let terminal = repo.find_operation(request.operation_id)?.ok_or_else(|| {
                invalid_stored("completed dispatch has no terminal operation")
            })?;
            if repo.is_legacy_operation(request.operation_id)? {
                return Err(invalid_stored(
                    "completed dispatch is also marked pre-v9 legacy",
                ));
            }
            verify_operation_matches_dispatch(&terminal, &dispatch)?;
        }
        _ => return Err(invalid_stored("dispatch has an unsupported state")),
    }
    Ok(known)
}

fn resume_known_request(
    db: &Database,
    operation_id: OperationId,
    known: CanonicalKnownRequest,
    commit: Commit,
) -> Result<ResumedBatchOutcome, EditServiceError> {
    Ok(match known {
        CanonicalKnownRequest::Direct(canonical) => ResumedBatchOutcome::V1(apply_segment_batch(
            db,
            &BatchSegmentEditRequest {
                operation_id,
                actor_id: canonical.actor_id,
                intent: canonical.intent,
                project_id: canonical.project_id,
                changes: canonical.changes,
            },
        )?),
        CanonicalKnownRequest::Grid(canonical) => {
            ResumedBatchOutcome::V1(apply_grid_propagation_batch(
                db,
                &GridPropagationRequest {
                    operation_id,
                    actor_id: canonical.actor_id,
                    project_id: canonical.project_id,
                    scope_file_id: canonical.scope_file_id,
                    groups: canonical.groups,
                },
            )?)
        }
        CanonicalKnownRequest::Undo(canonical) => ResumedBatchOutcome::V1(undo_segment_batch(
            db,
            &UndoSegmentBatchRequest {
                operation_id,
                actor_id: canonical.actor_id,
                project_id: canonical.project_id,
                original_operation_id: canonical.original_operation_id,
            },
        )?),
        CanonicalKnownRequest::DirectV2(canonical) => {
            ResumedBatchOutcome::V2(apply_segment_batch_v2_with(
                db,
                &BatchSegmentEditRequestV2 {
                    operation_id,
                    actor_id: canonical.actor_id,
                    intent: canonical.intent,
                    project_id: canonical.project_id,
                    changes: canonical.changes,
                },
                commit,
            )?)
        }
        CanonicalKnownRequest::GridV2(canonical) => {
            ResumedBatchOutcome::V2(apply_grid_propagation_v2_with(
                db,
                &GridPropagationRequestV2 {
                    operation_id,
                    actor_id: canonical.actor_id,
                    project_id: canonical.project_id,
                    scope_file_id: canonical.scope_file_id,
                    groups: canonical.groups,
                },
                commit,
            )?)
        }
        CanonicalKnownRequest::UndoV2(canonical) => {
            ResumedBatchOutcome::V2(undo_segment_batch_v2_with(
                db,
                &UndoSegmentBatchRequestV2 {
                    operation_id,
                    actor_id: canonical.actor_id,
                    project_id: canonical.project_id,
                    original_operation_id: canonical.original_operation_id,
                },
                commit,
            )?)
        }
    })
}

/// Mark one strictly verified terminal response as reconciled by its caller.
pub fn acknowledge_batch_operation(
    db: &Database,
    request: &AcknowledgeBatchOperationRequest,
) -> Result<BatchOperationAcknowledgement, EditServiceError> {
    validate_recovery_scope(db, request.project_id, &request.actor_id)?;
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let repo = OperationRepository::new(&tx);
    let dispatch = repo
        .find_dispatch(request.operation_id)?
        .ok_or_else(|| invalid_stored("batch acknowledgement dispatch does not exist"))?;
    verify_dispatch_storage(&dispatch, request.project_id, &request.actor_id)?;
    if dispatch.state != "completed" || dispatch.completed_at.is_none() {
        return Err(invalid_stored(
            "only a completed dispatch can be acknowledged",
        ));
    }
    let known = decode_dispatch_request(&dispatch)?.ok_or_else(|| {
        invalid_stored("unknown operation kinds cannot be acknowledged as batch operations")
    })?;
    let stored = repo
        .find_operation(request.operation_id)?
        .ok_or_else(|| invalid_stored("completed dispatch has no terminal operation"))?;
    if repo.is_legacy_operation(request.operation_id)? {
        return Err(invalid_stored(
            "legacy-only operations cannot be acknowledged through the dispatch ledger",
        ));
    }
    verify_operation_matches_dispatch(&stored, &dispatch)?;
    verify_terminal_operation(&tx, request.operation_id, &stored, &known)?;
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        &dispatch.kind,
        dispatch.request_schema,
        dispatch.request_json.clone(),
    );
    let acknowledged_at =
        repo.acknowledge_dispatch(&new_dispatch(request.project_id, &operation))?;
    tx.commit()?;
    Ok(BatchOperationAcknowledgement {
        operation_id: request.operation_id,
        acknowledged_at,
    })
}

fn validate_recovery_scope(
    db: &Database,
    project_id: Uuid,
    actor_id: &ActorId,
) -> Result<(), EditServiceError> {
    if !valid_scoped_actor(actor_id) {
        return Err(invalid_stored("invalid batch recovery actor scope"));
    }
    if !project_exists(db, project_id)? {
        return Err(invalid_stored("batch recovery project does not exist"));
    }
    Ok(())
}

fn verify_dispatch_storage(
    dispatch: &StoredOperationDispatch,
    project_id: Uuid,
    actor_id: &ActorId,
) -> Result<(), EditServiceError> {
    if dispatch.project_id != project_id.to_string() || dispatch.actor_id != actor_id.0 {
        return Err(invalid_stored(
            "dispatch is outside the declared project or actor scope",
        ));
    }
    serde_json::from_str::<serde_json::Value>(&dispatch.request_json)
        .map_err(|error| invalid_stored(format!("dispatch request JSON is invalid: {error}")))?;
    if dispatch.request_sha256 != sha256(&dispatch.request_json) {
        return Err(invalid_stored("dispatch request checksum is invalid"));
    }
    if dispatch.request_schema <= 0
        || chrono::DateTime::parse_from_rfc3339(&dispatch.created_at).is_err()
    {
        return Err(invalid_stored(
            "dispatch schema or creation timestamp is invalid",
        ));
    }
    match dispatch.state.as_str() {
        "pending" if dispatch.completed_at.is_none() && dispatch.acknowledged_at.is_none() => {}
        "completed"
            if dispatch
                .completed_at
                .as_deref()
                .is_some_and(|value| chrono::DateTime::parse_from_rfc3339(value).is_ok())
                && dispatch
                    .acknowledged_at
                    .as_deref()
                    .is_none_or(|value| chrono::DateTime::parse_from_rfc3339(value).is_ok()) => {}
        _ => return Err(invalid_stored("dispatch state timestamps are inconsistent")),
    }
    Ok(())
}

fn decode_dispatch_request(
    dispatch: &StoredOperationDispatch,
) -> Result<Option<CanonicalKnownRequest>, EditServiceError> {
    let known = match (dispatch.kind.as_str(), dispatch.request_schema) {
        (BATCH_OPERATION_KIND, BATCH_REQUEST_SCHEMA) => {
            CanonicalKnownRequest::Direct(decode_canonical(&dispatch.request_json)?)
        }
        (GRID_OPERATION_KIND, GRID_REQUEST_SCHEMA) => {
            CanonicalKnownRequest::Grid(decode_canonical(&dispatch.request_json)?)
        }
        (UNDO_OPERATION_KIND, UNDO_REQUEST_SCHEMA) => {
            CanonicalKnownRequest::Undo(decode_canonical(&dispatch.request_json)?)
        }
        (BATCH_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            CanonicalKnownRequest::DirectV2(decode_canonical(&dispatch.request_json)?)
        }
        (GRID_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            CanonicalKnownRequest::GridV2(decode_canonical(&dispatch.request_json)?)
        }
        (UNDO_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            CanonicalKnownRequest::UndoV2(decode_canonical(&dispatch.request_json)?)
        }
        _ => return Ok(None),
    };
    if known.project_id().to_string() != dispatch.project_id
        || known.actor_id().0 != dispatch.actor_id
    {
        return Err(invalid_stored(
            "dispatch columns disagree with its canonical request",
        ));
    }
    let synthetic = StoredOperation {
        kind: dispatch.kind.clone(),
        actor_id: dispatch.actor_id.clone(),
        request_schema: dispatch.request_schema,
        request_sha256: dispatch.request_sha256.clone(),
        request_json: dispatch.request_json.clone(),
        outcome_json: "null".to_string(),
    };
    verify_known_metadata(&synthetic, &known)?;
    Ok(Some(known))
}

enum PublicRecoveryRequest {
    V1(RecoverableBatchRequest),
    V2(RecoverableBatchRequestV2),
}

fn public_recovery_request(
    operation_id: OperationId,
    request: &CanonicalKnownRequest,
) -> PublicRecoveryRequest {
    match request {
        CanonicalKnownRequest::Direct(request) => {
            PublicRecoveryRequest::V1(RecoverableBatchRequest::Direct(BatchSegmentEditRequest {
                operation_id,
                actor_id: request.actor_id.clone(),
                intent: request.intent.clone(),
                project_id: request.project_id,
                changes: request.changes.clone(),
            }))
        }
        CanonicalKnownRequest::Grid(request) => {
            PublicRecoveryRequest::V1(RecoverableBatchRequest::Grid(GridPropagationRequest {
                operation_id,
                actor_id: request.actor_id.clone(),
                project_id: request.project_id,
                scope_file_id: request.scope_file_id,
                groups: request.groups.clone(),
            }))
        }
        CanonicalKnownRequest::Undo(request) => {
            PublicRecoveryRequest::V1(RecoverableBatchRequest::Undo(UndoSegmentBatchRequest {
                operation_id,
                actor_id: request.actor_id.clone(),
                project_id: request.project_id,
                original_operation_id: request.original_operation_id,
            }))
        }
        CanonicalKnownRequest::DirectV2(request) => {
            PublicRecoveryRequest::V2(RecoverableBatchRequestV2::Direct(BatchSegmentEditRequestV2 {
                operation_id,
                actor_id: request.actor_id.clone(),
                intent: request.intent.clone(),
                project_id: request.project_id,
                changes: request.changes.clone(),
            }))
        }
        CanonicalKnownRequest::GridV2(request) => {
            PublicRecoveryRequest::V2(RecoverableBatchRequestV2::Grid(GridPropagationRequestV2 {
                operation_id,
                actor_id: request.actor_id.clone(),
                project_id: request.project_id,
                scope_file_id: request.scope_file_id,
                groups: request.groups.clone(),
            }))
        }
        CanonicalKnownRequest::UndoV2(request) => {
            PublicRecoveryRequest::V2(RecoverableBatchRequestV2::Undo(UndoSegmentBatchRequestV2 {
                operation_id,
                actor_id: request.actor_id.clone(),
                project_id: request.project_id,
                original_operation_id: request.original_operation_id,
            }))
        }
    }
}

fn verify_operation_matches_dispatch(
    operation: &StoredOperation,
    dispatch: &StoredOperationDispatch,
) -> Result<(), EditServiceError> {
    verify_stored_operation(operation)?;
    if operation.kind != dispatch.kind
        || operation.actor_id != dispatch.actor_id
        || operation.request_schema != dispatch.request_schema
        || operation.request_sha256 != dispatch.request_sha256
        || operation.request_json != dispatch.request_json
    {
        return Err(invalid_stored(
            "terminal operation disagrees with its completed dispatch",
        ));
    }
    Ok(())
}

fn verify_unsupported_dispatch_pair(
    repo: &OperationRepository<'_>,
    dispatch: &StoredOperationDispatch,
) -> Result<(), EditServiceError> {
    match dispatch.state.as_str() {
        "pending" => {
            if repo.find_operation(dispatch.operation_id)?.is_some()
                || repo.is_legacy_operation(dispatch.operation_id)?
            {
                return Err(invalid_stored(
                    "unsupported pending dispatch has terminal or legacy state",
                ));
            }
        }
        "completed" => {
            let operation = repo
                .find_operation(dispatch.operation_id)?
                .ok_or_else(|| invalid_stored("unsupported completed dispatch has no terminal"))?;
            if repo.is_legacy_operation(dispatch.operation_id)? {
                return Err(invalid_stored(
                    "unsupported completed dispatch is also marked legacy",
                ));
            }
            verify_operation_matches_dispatch(&operation, dispatch)?;
            serde_json::from_str::<serde_json::Value>(&operation.outcome_json).map_err(
                |error| {
                    invalid_stored(format!(
                        "unsupported terminal outcome JSON is invalid: {error}"
                    ))
                },
            )?;
        }
        _ => return Err(invalid_stored("unsupported dispatch has invalid state")),
    }
    Ok(())
}

fn discover_latest_propagation(
    tx: &Transaction<'_>,
    repo: &OperationRepository<'_>,
    project_id: Uuid,
    actor_id: &ActorId,
) -> Result<(Option<RecoveredPropagation>, Option<RecoveredPropagationV2>), EditServiceError> {
    struct Verified {
        operation_id: OperationId,
        request: CanonicalKnownRequest,
        outcome: TerminalOutcome,
    }
    let mut verified = Vec::new();
    for record in repo.list_known_batch_operations()? {
        let dispatch = repo.find_dispatch(record.operation_id)?;
        let dispatch_project = dispatch
            .as_ref()
            .map(|dispatch| parse_stored_uuid(&dispatch.project_id, "dispatch project_id"))
            .transpose()?;
        let canonical = match canonical_operation_identity(&record.operation.request_json) {
            Ok(identity) => identity,
            Err(_error) if dispatch_project.is_some_and(|project| project != project_id) => {
                continue;
            }
            Err(error) => return Err(error),
        };
        if dispatch_project.is_some_and(|dispatch_project| {
            canonical.project_id != dispatch_project
                && (canonical.project_id == project_id || dispatch_project == project_id)
        }) {
            return Err(invalid_stored(
                "dispatch project disagrees with its canonical request",
            ));
        }
        if canonical.project_id != project_id
            && dispatch_project.is_none_or(|project| project != project_id)
        {
            continue;
        }
        let operation_actor_owned = record.operation.actor_id == actor_id.0;
        let dispatch_actor_owned = dispatch
            .as_ref()
            .is_some_and(|dispatch| dispatch.actor_id == actor_id.0);
        if !operation_actor_owned && !dispatch_actor_owned && canonical.actor_id != actor_id.0 {
            continue;
        }
        if canonical.actor_id != record.operation.actor_id
            || dispatch
                .as_ref()
                .is_some_and(|dispatch| dispatch.actor_id != canonical.actor_id)
        {
            return Err(invalid_stored(
                "operation, dispatch, and canonical request actor identities disagree",
            ));
        }
        if canonical.kind != record.operation.kind
            || canonical.request_schema != record.operation.request_schema
            || dispatch.as_ref().is_some_and(|dispatch| {
                dispatch.kind != canonical.kind
                    || dispatch.request_schema != canonical.request_schema
            })
        {
            return Err(invalid_stored(
                "operation, dispatch, and canonical request kind or schema disagree",
            ));
        }
        let request = decode_known_request(&record.operation)?;
        if request.project_id() != project_id || request.actor_id() != actor_id {
            continue;
        }
        verify_known_terminal_provenance(repo, record.operation_id, &record.operation, &request)?;
        let outcome =
            verify_terminal_operation(tx, record.operation_id, &record.operation, &request)?;
        verified.push(Verified {
            operation_id: record.operation_id,
            request,
            outcome,
        });
    }

    // The newest applied propagation of either schema.
    let Some(propagation) = verified.iter().find(|record| {
        matches!(
            (&record.request, &record.outcome),
            (
                CanonicalKnownRequest::Direct(_) | CanonicalKnownRequest::Grid(_),
                TerminalOutcome::V1(ApplyOutcome::Applied { .. })
            ) | (
                CanonicalKnownRequest::DirectV2(_) | CanonicalKnownRequest::GridV2(_),
                TerminalOutcome::V2(ApplyOutcome::Applied { .. })
            )
        )
    }) else {
        return Ok((None, None));
    };
    // An applied undo of either schema that names it.
    let successful_undo = verified
        .iter()
        .find_map(|record| match (&record.request, &record.outcome) {
            (
                CanonicalKnownRequest::Undo(request),
                TerminalOutcome::V1(ApplyOutcome::Applied { .. }),
            ) if request.original_operation_id == propagation.operation_id => {
                Some(record.operation_id)
            }
            (
                CanonicalKnownRequest::UndoV2(request),
                TerminalOutcome::V2(ApplyOutcome::Applied { .. }),
            ) if request.original_operation_id == propagation.operation_id => {
                Some(record.operation_id)
            }
            _ => None,
        });

    let propagation_request = match &propagation.request {
        CanonicalKnownRequest::Direct(request) => {
            CanonicalPropagationRequest::Direct(request.clone())
        }
        CanonicalKnownRequest::Grid(request) => CanonicalPropagationRequest::Grid(request.clone()),
        CanonicalKnownRequest::DirectV2(request) => {
            CanonicalPropagationRequest::DirectV2(request.clone())
        }
        CanonicalKnownRequest::GridV2(request) => {
            CanonicalPropagationRequest::GridV2(request.clone())
        }
        CanonicalKnownRequest::Undo(_) | CanonicalKnownRequest::UndoV2(_) => unreachable!(),
    };
    let scope_file_id = propagation_request.scope_file_id();
    let target_file_ids = propagation_request.target_file_ids();
    let (kind, target_ids): (RecoveredPropagationKind, Vec<Uuid>) = match &propagation.outcome {
        TerminalOutcome::V1(ApplyOutcome::Applied { value, .. }) => (
            recovered_kind(&propagation_request),
            value.changes.iter().map(|change| change.segment_id).collect(),
        ),
        TerminalOutcome::V2(ApplyOutcome::Applied { value, .. }) => (
            recovered_kind(&propagation_request),
            value.changes.iter().map(|change| change.segment_id).collect(),
        ),
        _ => unreachable!(),
    };
    let (donors, targets) = recovered_identities(
        tx,
        project_id,
        scope_file_id,
        &propagation_request,
        &target_ids,
    )?;

    // Undo readiness: every target must still sit at the receipt's after
    // revision with its complete editable state. Revision and scope are read
    // from the raw row first so a target that a later schema-2 edit made
    // present-empty is reported as Conflicted rather than failing the
    // schema-1 projection.
    let undo_state = if let Some(undo_operation_id) = successful_undo {
        RecoveredUndoState::Undone { undo_operation_id }
    } else {
        let mut conflicts = Vec::new();
        match &propagation.outcome {
            TerminalOutcome::V1(ApplyOutcome::Applied { value, .. }) => {
                for (change, target_file_id) in value.changes.iter().zip(&target_file_ids) {
                    let Some(raw) = load_raw_live_segment(tx, change.segment_id)? else {
                        conflicts.push(change.segment_id);
                        continue;
                    };
                    if !is_raw_in_scope(&raw, project_id, scope_file_id)
                        || target_file_id.is_some_and(|file_id| raw.file_id != file_id)
                        || raw.revision != change.after.revision
                    {
                        conflicts.push(change.segment_id);
                        continue;
                    }
                    let current = project_live_segment_v1(tx, raw)?;
                    if !same_editable_state(&current.snapshot, &change.after)? {
                        conflicts.push(change.segment_id);
                    }
                }
            }
            TerminalOutcome::V2(ApplyOutcome::Applied { value, .. }) => {
                for (change, target_file_id) in value.changes.iter().zip(&target_file_ids) {
                    let Some(raw) = load_raw_live_segment(tx, change.segment_id)? else {
                        conflicts.push(change.segment_id);
                        continue;
                    };
                    if !is_raw_in_scope(&raw, project_id, scope_file_id)
                        || target_file_id.is_some_and(|file_id| raw.file_id != file_id)
                        || raw.revision != change.after.revision
                    {
                        conflicts.push(change.segment_id);
                        continue;
                    }
                    let current = load_snapshot_v2(tx, change.segment_id)?;
                    if !same_editable_state_v2(&current, &change.after)? {
                        conflicts.push(change.segment_id);
                    }
                }
            }
            _ => unreachable!(),
        }
        if conflicts.is_empty() {
            RecoveredUndoState::Ready
        } else {
            RecoveredUndoState::Conflicted {
                entity_ids: conflicts,
            }
        }
    };

    Ok(match &propagation.outcome {
        TerminalOutcome::V1(ApplyOutcome::Applied { value, .. }) => (
            Some(RecoveredPropagation {
                operation_id: propagation.operation_id,
                kind,
                project_id,
                scope_file_id,
                donors,
                targets,
                receipt: value.clone(),
                undo_state,
            }),
            None,
        ),
        TerminalOutcome::V2(ApplyOutcome::Applied { value, .. }) => (
            None,
            Some(RecoveredPropagationV2 {
                operation_id: propagation.operation_id,
                kind,
                project_id,
                scope_file_id,
                donors,
                targets,
                receipt: value.clone(),
                undo_state,
            }),
        ),
        _ => unreachable!(),
    })
}

fn recovered_kind(request: &CanonicalPropagationRequest) -> RecoveredPropagationKind {
    match request {
        CanonicalPropagationRequest::Direct(_) | CanonicalPropagationRequest::DirectV2(_) => {
            RecoveredPropagationKind::Direct
        }
        CanonicalPropagationRequest::Grid(_) | CanonicalPropagationRequest::GridV2(_) => {
            RecoveredPropagationKind::Grid
        }
    }
}

/// Donor and target identities for a recovered propagation. File identity
/// comes from the raw segment row: no schema-1 projection is needed to
/// name a segment, so a present-empty donor or target cannot break this.
fn recovered_identities(
    tx: &Transaction<'_>,
    project_id: Uuid,
    scope_file_id: Option<Uuid>,
    request: &CanonicalPropagationRequest,
    target_ids: &[Uuid],
) -> Result<(Vec<RecoveredSegmentIdentity>, Vec<RecoveredSegmentIdentity>), EditServiceError> {
    let live_file = |segment_id: Uuid| -> Result<Option<Uuid>, EditServiceError> {
        Ok(load_raw_live_segment(tx, segment_id)?
            .filter(|segment| is_raw_in_scope(segment, project_id, scope_file_id))
            .map(|segment| segment.file_id))
    };
    let direct = |source_segment_id: Option<Uuid>| -> Result<_, EditServiceError> {
        let donors = source_segment_id
            .map(|source_segment_id| {
                Ok::<_, EditServiceError>(RecoveredSegmentIdentity {
                    project_id,
                    file_id: live_file(source_segment_id)?,
                    segment_id: source_segment_id,
                })
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        let targets = target_ids
            .iter()
            .map(|segment_id| {
                Ok(RecoveredSegmentIdentity {
                    project_id,
                    file_id: live_file(*segment_id)?,
                    segment_id: *segment_id,
                })
            })
            .collect::<Result<Vec<_>, EditServiceError>>()?;
        Ok((donors, targets))
    };
    match request {
        CanonicalPropagationRequest::Direct(request) => {
            direct(request.intent.donor().map(|(id, _)| id))
        }
        CanonicalPropagationRequest::DirectV2(request) => {
            direct(request.intent.donor().map(|(id, _)| id))
        }
        CanonicalPropagationRequest::Grid(request) => Ok((
            request
                .groups
                .iter()
                .map(|group| RecoveredSegmentIdentity {
                    project_id,
                    file_id: Some(group.donor_file_id),
                    segment_id: group.donor_segment_id,
                })
                .collect(),
            request
                .groups
                .iter()
                .flat_map(|group| &group.targets)
                .map(|target| RecoveredSegmentIdentity {
                    project_id,
                    file_id: Some(target.file_id),
                    segment_id: target.segment_id,
                })
                .collect(),
        )),
        CanonicalPropagationRequest::GridV2(request) => Ok((
            request
                .groups
                .iter()
                .map(|group| RecoveredSegmentIdentity {
                    project_id,
                    file_id: Some(group.donor_file_id),
                    segment_id: group.donor_segment_id,
                })
                .collect(),
            request
                .groups
                .iter()
                .flat_map(|group| &group.targets)
                .map(|target| RecoveredSegmentIdentity {
                    project_id,
                    file_id: Some(target.file_id),
                    segment_id: target.segment_id,
                })
                .collect(),
        )),
    }
}

fn verify_known_terminal_provenance(
    repo: &OperationRepository<'_>,
    operation_id: OperationId,
    stored: &StoredOperation,
    request: &CanonicalKnownRequest,
) -> Result<(), EditServiceError> {
    let operation = operation_envelope(
        operation_id,
        request.actor_id().clone(),
        &stored.kind,
        stored.request_schema,
        stored.request_json.clone(),
    );
    match (
        repo.find_dispatch(operation_id)?,
        repo.is_legacy_operation(operation_id)?,
    ) {
        (Some(dispatch), false) => {
            verify_dispatch(&dispatch, request.project_id(), &operation, "completed")?;
            verify_operation_matches_dispatch(stored, &dispatch)
        }
        (None, true) => Ok(()),
        (Some(_), true) => Err(invalid_stored(
            "known operation has both dispatch and legacy provenance",
        )),
        (None, false) => Err(invalid_stored(
            "known terminal operation has no dispatch or legacy provenance",
        )),
    }
}

fn verify_known_metadata(
    stored: &StoredOperation,
    request: &CanonicalKnownRequest,
) -> Result<(), EditServiceError> {
    match request {
        CanonicalKnownRequest::Direct(request) => verify_original_metadata(stored, request),
        CanonicalKnownRequest::Grid(request) => verify_grid_metadata(stored, request),
        CanonicalKnownRequest::Undo(request) => {
            if request.request_schema != UNDO_REQUEST_SCHEMA || request.kind != UNDO_OPERATION_KIND
            {
                return Err(invalid_stored(
                    "canonical undo request has an unsupported schema or kind",
                ));
            }
            verify_stored_metadata(
                stored,
                UNDO_OPERATION_KIND,
                UNDO_REQUEST_SCHEMA,
                &request.actor_id,
            )
        }
        CanonicalKnownRequest::DirectV2(request) => verify_v2_metadata(
            stored,
            BATCH_OPERATION_KIND,
            &request.kind,
            request.request_schema,
            &request.actor_id,
        ),
        CanonicalKnownRequest::GridV2(request) => verify_v2_metadata(
            stored,
            GRID_OPERATION_KIND,
            &request.kind,
            request.request_schema,
            &request.actor_id,
        ),
        CanonicalKnownRequest::UndoV2(request) => verify_v2_metadata(
            stored,
            UNDO_OPERATION_KIND,
            &request.kind,
            request.request_schema,
            &request.actor_id,
        ),
    }
}

fn verify_v2_metadata(
    stored: &StoredOperation,
    expected_kind: &str,
    kind: &str,
    request_schema: i64,
    actor_id: &ActorId,
) -> Result<(), EditServiceError> {
    if request_schema != BATCH_REQUEST_SCHEMA_V2 || kind != expected_kind {
        return Err(invalid_stored(
            "schema-2 canonical request has an unsupported schema or kind",
        ));
    }
    verify_stored_metadata(stored, expected_kind, BATCH_REQUEST_SCHEMA_V2, actor_id)
}

fn known_actor(request: &CanonicalKnownRequest) -> &ActorId {
    match request {
        CanonicalKnownRequest::Direct(request) => &request.actor_id,
        CanonicalKnownRequest::Grid(request) => &request.actor_id,
        CanonicalKnownRequest::Undo(request) => &request.actor_id,
        CanonicalKnownRequest::DirectV2(request) => &request.actor_id,
        CanonicalKnownRequest::GridV2(request) => &request.actor_id,
        CanonicalKnownRequest::UndoV2(request) => &request.actor_id,
    }
}

fn decode_known_request(
    stored: &StoredOperation,
) -> Result<CanonicalKnownRequest, EditServiceError> {
    verify_stored_operation(stored)?;
    match (stored.kind.as_str(), stored.request_schema) {
        (BATCH_OPERATION_KIND, BATCH_REQUEST_SCHEMA) => {
            let request: CanonicalBatchRequest = decode_canonical(&stored.request_json)?;
            verify_original_metadata(stored, &request)?;
            Ok(CanonicalKnownRequest::Direct(request))
        }
        (GRID_OPERATION_KIND, GRID_REQUEST_SCHEMA) => {
            let request: CanonicalGridRequest = decode_canonical(&stored.request_json)?;
            verify_grid_metadata(stored, &request)?;
            Ok(CanonicalKnownRequest::Grid(request))
        }
        (UNDO_OPERATION_KIND, UNDO_REQUEST_SCHEMA) => {
            let request: CanonicalUndoRequest = decode_canonical(&stored.request_json)?;
            verify_known_metadata(stored, &CanonicalKnownRequest::Undo(request.clone()))?;
            Ok(CanonicalKnownRequest::Undo(request))
        }
        (BATCH_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            let request: CanonicalBatchRequestV2 = decode_canonical(&stored.request_json)?;
            let known = CanonicalKnownRequest::DirectV2(request);
            verify_known_metadata(stored, &known)?;
            Ok(known)
        }
        (GRID_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            let request: CanonicalGridRequestV2 = decode_canonical(&stored.request_json)?;
            let known = CanonicalKnownRequest::GridV2(request);
            verify_known_metadata(stored, &known)?;
            Ok(known)
        }
        (UNDO_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2) => {
            let request: CanonicalUndoRequestV2 = decode_canonical(&stored.request_json)?;
            let known = CanonicalKnownRequest::UndoV2(request);
            verify_known_metadata(stored, &known)?;
            Ok(known)
        }
        _ => Err(invalid_stored(
            "operation kind or schema is not supported by batch recovery",
        )),
    }
}

/// Schema-1 undo paths: only a schema-1 propagation is a valid original. A
/// schema-2 original reaching this decoder is the historical error, never a
/// silent reinterpretation.
fn decode_known_propagation(
    stored: &StoredOperation,
) -> Result<CanonicalPropagationRequest, EditServiceError> {
    match decode_known_propagation_any(stored)? {
        request @ (CanonicalPropagationRequest::Direct(_) | CanonicalPropagationRequest::Grid(_)) => {
            Ok(request)
        }
        CanonicalPropagationRequest::DirectV2(_) | CanonicalPropagationRequest::GridV2(_) => Err(
            invalid_stored("schema-1 undo cannot target a non-schema-1 propagation"),
        ),
    }
}

/// Schema-2 undo paths: the original may be schema 1 or schema 2.
fn decode_known_propagation_any(
    stored: &StoredOperation,
) -> Result<CanonicalPropagationRequest, EditServiceError> {
    match decode_known_request(stored)? {
        CanonicalKnownRequest::Direct(request) => Ok(CanonicalPropagationRequest::Direct(request)),
        CanonicalKnownRequest::Grid(request) => Ok(CanonicalPropagationRequest::Grid(request)),
        CanonicalKnownRequest::DirectV2(request) => {
            Ok(CanonicalPropagationRequest::DirectV2(request))
        }
        CanonicalKnownRequest::GridV2(request) => Ok(CanonicalPropagationRequest::GridV2(request)),
        CanonicalKnownRequest::Undo(_) | CanonicalKnownRequest::UndoV2(_) => Err(invalid_stored(
            "original undo target is not a propagation operation",
        )),
    }
}

fn verify_terminal_provenance(
    repo: &OperationRepository<'_>,
    operation_id: OperationId,
    stored: &StoredOperation,
    request: &CanonicalPropagationRequest,
) -> Result<(), EditServiceError> {
    let operation = operation_envelope(
        operation_id,
        request.actor_id().clone(),
        &stored.kind,
        stored.request_schema,
        stored.request_json.clone(),
    );
    match (
        repo.find_dispatch(operation_id)?,
        repo.is_legacy_operation(operation_id)?,
    ) {
        (Some(dispatch), false) => {
            verify_dispatch(&dispatch, request.project_id(), &operation, "completed")
        }
        (None, true) => Ok(()),
        (Some(_), true) => Err(invalid_stored(
            "original operation has both dispatch and legacy provenance",
        )),
        (None, false) => Err(invalid_stored(
            "original terminal operation has no dispatch or legacy provenance",
        )),
    }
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

fn verify_grid_metadata(
    stored: &StoredOperation,
    request: &CanonicalGridRequest,
) -> Result<(), EditServiceError> {
    if request.request_schema != GRID_REQUEST_SCHEMA || request.kind != GRID_OPERATION_KIND {
        return Err(invalid_stored(
            "grid canonical request has an unsupported schema or kind",
        ));
    }
    verify_stored_metadata(
        stored,
        GRID_OPERATION_KIND,
        GRID_REQUEST_SCHEMA,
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

fn verify_grid_history(
    request: &CanonicalGridRequest,
    receipt: &BatchEditReceipt,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    let expected_len: usize = request.groups.iter().map(|group| group.targets.len()).sum();
    if receipt.changes.len() != expected_len {
        return Err(invalid_stored(
            "grid receipt does not cover every requested target",
        ));
    }
    let mut receipt_index = 0usize;
    let mut journal_index = 0usize;
    for group in &request.groups {
        let mut group_target: Option<&str> = None;
        for requested in &group.targets {
            let received = &receipt.changes[receipt_index];
            receipt_index += 1;
            if requested.segment_id != received.segment_id
                || received.before.segment_id != received.segment_id
                || received.after.segment_id != received.segment_id
                || received.before.revision != requested.expected_revision
                || !received.before.target.is_empty()
                || !received.changed
            {
                return Err(invalid_stored(
                    "grid receipt identity, before revision, or changed state disagrees with its request",
                ));
            }
            let mut expected_after = received.before.clone();
            expected_after.target = received.after.target.clone();
            expected_after.status = SegmentStatus::Draft;
            expected_after.revision = RevisionToken(
                received
                    .before
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or_else(|| invalid_stored("grid receipt revision overflow"))?,
            );
            expected_after.modified_by = Some(request.actor_id.0.clone());
            if received.after.target.is_empty()
                || received.after.target.contains('\0')
                || json_value(&expected_after)? != json_value(&received.after)?
            {
                return Err(invalid_stored(
                    "grid receipt after snapshot is not the service-derived propagation state",
                ));
            }
            match group_target {
                Some(target) if target != received.after.target => {
                    return Err(invalid_stored(
                        "grid receipt targets in one donor group contain different translations",
                    ));
                }
                None => group_target = Some(&received.after.target),
                _ => {}
            }
            let Some(stored) = journal.get(journal_index) else {
                return Err(invalid_stored(
                    "grid operation is missing changed-row history",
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
                    "grid operation history disagrees with its public receipt",
                ));
            }
            journal_index += 1;
        }
    }
    if journal_index != journal.len() {
        return Err(invalid_stored(
            "grid operation contains unclaimed changed-row history",
        ));
    }
    Ok(())
}

fn verify_original_history_any(
    request: &CanonicalPropagationRequest,
    receipt: &BatchEditReceipt,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    match request {
        CanonicalPropagationRequest::Direct(request) => {
            verify_original_history(request, receipt, journal)
        }
        CanonicalPropagationRequest::Grid(request) => {
            verify_grid_history(request, receipt, journal)
        }
        CanonicalPropagationRequest::DirectV2(_) | CanonicalPropagationRequest::GridV2(_) => Err(
            invalid_stored("schema-1 receipt verification received a schema-2 original"),
        ),
    }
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

// ---------------------------------------------------------------------------
// Schema-2 batch, grid and undo (L02-07). Additive: the schema-1 services
// above keep their planners, codecs and guards. Everything here reads and
// writes required target-state pairs; nothing lifts or projects a live row
// through schema 1.
// ---------------------------------------------------------------------------

/// Test seams. `before_projection` runs after every expected revision was
/// compared and before the first schema-2 snapshot load; `after_cas` runs
/// after every row CAS and before the operation row, so a test can prove the
/// IMMEDIATE transaction never commits a partial batch.
type FailPoint<'a> = &'a dyn Fn() -> Result<(), EditServiceError>;

#[derive(Default, Clone, Copy)]
pub(crate) struct BatchFailPoints<'a> {
    pub(crate) before_projection: Option<FailPoint<'a>>,
    pub(crate) after_cas: Option<FailPoint<'a>>,
}

/// A fully computed schema-2 segment state guarded by the revision the
/// planner read.
struct PlannedSegmentChangeV2 {
    expected_revision: RevisionToken,
    after: SegmentSnapshotV2,
}

pub fn canonical_batch_request_json_v2(
    request: &BatchSegmentEditRequestV2,
) -> Result<String, EditServiceError> {
    Ok(serde_json::to_string(&canonical_batch_v2(request))?)
}

pub fn canonical_grid_request_json_v2(
    request: &GridPropagationRequestV2,
) -> Result<String, EditServiceError> {
    Ok(serde_json::to_string(&canonical_grid_v2(request))?)
}

pub fn canonical_undo_request_json_v2(
    request: &UndoSegmentBatchRequestV2,
) -> Result<String, EditServiceError> {
    Ok(serde_json::to_string(&canonical_undo_v2(request))?)
}

fn canonical_batch_v2(request: &BatchSegmentEditRequestV2) -> CanonicalBatchRequestV2 {
    CanonicalBatchRequestV2 {
        request_schema: BATCH_REQUEST_SCHEMA_V2,
        kind: BATCH_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        intent: request.intent.clone(),
        project_id: request.project_id,
        changes: request.changes.clone(),
    }
}

fn canonical_grid_v2(request: &GridPropagationRequestV2) -> CanonicalGridRequestV2 {
    CanonicalGridRequestV2 {
        request_schema: BATCH_REQUEST_SCHEMA_V2,
        kind: GRID_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        project_id: request.project_id,
        scope_file_id: request.scope_file_id,
        groups: request.groups.clone(),
    }
}

fn canonical_undo_v2(request: &UndoSegmentBatchRequestV2) -> CanonicalUndoRequestV2 {
    CanonicalUndoRequestV2 {
        request_schema: BATCH_REQUEST_SCHEMA_V2,
        kind: UNDO_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        project_id: request.project_id,
        original_operation_id: request.original_operation_id,
    }
}

fn batch_v2_envelope(
    request: &BatchSegmentEditRequestV2,
) -> Result<(OperationEnvelope, CanonicalKnownRequest), EditServiceError> {
    let canonical = canonical_batch_v2(request);
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        BATCH_OPERATION_KIND,
        BATCH_REQUEST_SCHEMA_V2,
        serde_json::to_string(&canonical)?,
    );
    Ok((operation, CanonicalKnownRequest::DirectV2(canonical)))
}

fn grid_v2_envelope(
    request: &GridPropagationRequestV2,
) -> Result<(OperationEnvelope, CanonicalKnownRequest), EditServiceError> {
    let canonical = canonical_grid_v2(request);
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        GRID_OPERATION_KIND,
        BATCH_REQUEST_SCHEMA_V2,
        serde_json::to_string(&canonical)?,
    );
    Ok((operation, CanonicalKnownRequest::GridV2(canonical)))
}

fn undo_v2_envelope(
    request: &UndoSegmentBatchRequestV2,
) -> Result<(OperationEnvelope, CanonicalKnownRequest), EditServiceError> {
    let canonical = canonical_undo_v2(request);
    let operation = operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        UNDO_OPERATION_KIND,
        BATCH_REQUEST_SCHEMA_V2,
        serde_json::to_string(&canonical)?,
    );
    Ok((operation, CanonicalKnownRequest::UndoV2(canonical)))
}

/// Resolve a schema-2 request's staged state into the schema-2 outcome type
/// or the signal to continue into the data transaction.
fn stage_v2(
    db: &Database,
    project_id: Uuid,
    operation: &OperationEnvelope,
    known: &CanonicalKnownRequest,
) -> Result<Option<ApplyOutcome<BatchEditReceiptV2>>, EditServiceError> {
    match stage_operation(db, project_id, operation, known)? {
        StageResult::TerminalV2(outcome) | StageResult::UnstagedV2(outcome) => Ok(Some(outcome)),
        StageResult::Terminal(_) | StageResult::Unstaged(_) => Err(invalid_stored(
            "schema-2 request resolved to a schema-1 terminal outcome",
        )),
        StageResult::Pending => Ok(None),
    }
}

/// [`stage_v2`] for a preview: staged on the data transaction itself.
fn stage_v2_in_tx(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
    known: &CanonicalKnownRequest,
) -> Result<Option<ApplyOutcome<BatchEditReceiptV2>>, EditServiceError> {
    match stage_operation_in_tx(tx, project_id, operation, known)? {
        StageResult::TerminalV2(outcome) | StageResult::UnstagedV2(outcome) => Ok(Some(outcome)),
        StageResult::Terminal(_) | StageResult::Unstaged(_) => Err(invalid_stored(
            "schema-2 request resolved to a schema-1 terminal outcome",
        )),
        StageResult::Pending => Ok(None),
    }
}

fn terminal_or_pending_v2(
    tx: &Transaction<'_>,
    project_id: Uuid,
    operation: &OperationEnvelope,
    known: &CanonicalKnownRequest,
) -> Result<Option<ApplyOutcome<BatchEditReceiptV2>>, EditServiceError> {
    match terminal_or_pending(tx, project_id, operation, known)? {
        OperationState::TerminalV2(outcome) => Ok(Some(outcome)),
        OperationState::Terminal(_) => Err(invalid_stored(
            "schema-2 request resolved to a schema-1 terminal outcome",
        )),
        OperationState::Pending => Ok(None),
        OperationState::Absent => unreachable!("terminal_or_pending rejects absent operations"),
    }
}

fn commit_rejection_v2(
    tx: Transaction<'_>,
    operation: &OperationEnvelope,
    code: &str,
    message: &str,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    commit_outcome_v2(tx, operation, rejected(code, message))
}

fn commit_outcome_v2(
    tx: Transaction<'_>,
    operation: &OperationEnvelope,
    outcome: ApplyOutcome<BatchEditReceiptV2>,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    {
        let repo = OperationRepository::new(&tx);
        let project_id = canonical_project_id(&operation.request_json)?;
        let scope = ProvenanceScope::project(project_id, vec![]);
        insert_outcome(
            &tx,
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
        repo.complete_dispatch(&new_dispatch(project_id, operation))?;
    }
    operation.commit.finish(tx)?;
    Ok(outcome)
}

fn load_snapshot_v2(
    tx: &Transaction<'_>,
    segment_id: Uuid,
) -> Result<SegmentSnapshotV2, EditServiceError> {
    OperationRepository::new(tx)
        .load_segment_snapshot_v2(segment_id)?
        .ok_or_else(|| invalid_stored("segment disappeared while loading its snapshot"))
}

/// Complete schema-2 editable state: text *and* presence plus every field
/// schema 1 compares. Kept in step with `edit::same_editable_state_v2`.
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

fn target_state_or_match_changed_v2(
    before: &SegmentSnapshotV2,
    after: &SegmentSnapshotV2,
) -> Result<bool, serde_json::Error> {
    Ok(before.target != after.target
        || before.target_present != after.target_present
        || serde_json::to_vec(&before.match_info)? != serde_json::to_vec(&after.match_info)?)
}

fn donor_is_present_and_nonempty(snapshot: &SegmentSnapshotV2) -> bool {
    snapshot.target_present && !snapshot.target.is_empty()
}

/// Write a planned schema-2 batch inside the caller's IMMEDIATE transaction.
/// Order: CAS on every row, then the operation row, then change rows, then
/// revision rows. `operation_changes` carries an immediate foreign key to
/// `operations`, so no other order can succeed.
fn apply_planned_changes_v2(
    tx: &Transaction<'_>,
    operation: &OperationEnvelope,
    changes: &[PlannedSegmentChangeV2],
    after_cas: Option<FailPoint<'_>>,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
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
        let Some(before) = repo.load_segment_snapshot_v2(change.after.segment_id)? else {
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
        if same_editable_state_v2(&before, &after)? {
            receipts.push(SegmentChangeReceiptV2 {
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
        // The IMMEDIATE lock excludes any concurrent writer, so a CAS miss
        // here is corruption: fail closed and let the transaction drop.
        if !repo.update_segment_cas_v2(change.expected_revision, &after)? {
            return Err(EditServiceError::Repository(
                OperationRepoError::InvalidStoredData(format!(
                    "CAS changed no row for planned segment {}",
                    before.segment_id
                )),
            ));
        }
        receipts.push(SegmentChangeReceiptV2 {
            segment_id: before.segment_id,
            changed: true,
            before: before.clone(),
            after: after.clone(),
        });
        applied_changes.push((before, after));
    }
    if let Some(failpoint) = after_cas {
        failpoint()?;
    }

    let outcome = ApplyOutcome::Applied {
        operation_id: operation.operation_id,
        value: BatchEditReceiptV2 { changes: receipts },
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
        repo.insert_segment_change_v2(&NewOperationChangeV2 {
            operation_id: operation.operation_id,
            ordinal: ordinal as i64,
            entity_kind: "segment",
            entity_id: after.segment_id,
            before,
            after,
        })?;
        if target_state_or_match_changed_v2(before, after)? {
            repo.insert_revision_v2(
                operation.operation_id,
                &operation.actor_id,
                after,
                operation.legacy_source_type,
            )?;
        }
    }
    Ok(outcome)
}

/// Apply a schema-2 propagation batch in one transaction. Each target is an
/// explicit per-target edit carrying the donor text, so a present-empty
/// target is overwritten like any other; the grid's protection rule belongs
/// to the grid, where no per-target intent exists.
pub fn apply_segment_batch_v2(
    db: &Database,
    request: &BatchSegmentEditRequestV2,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_segment_batch_v2_with_failpoints(db, request, BatchFailPoints::default())
}

pub(crate) fn apply_segment_batch_v2_with_failpoints(
    db: &Database,
    request: &BatchSegmentEditRequestV2,
    failpoints: BatchFailPoints<'_>,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_segment_batch_v2_inner(db, request, failpoints, Commit::Write)
}

/// [`apply_segment_batch_v2`], kept or rolled back. With
/// [`Commit::RollBack`] the batch is staged, planned and written on one
/// transaction that is then dropped: the outcome is the one a real run would
/// give, and neither the dispatch nor the operation id is used up.
pub fn apply_segment_batch_v2_with(
    db: &Database,
    request: &BatchSegmentEditRequestV2,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_segment_batch_v2_inner(db, request, BatchFailPoints::default(), commit)
}

fn apply_segment_batch_v2_inner(
    db: &Database,
    request: &BatchSegmentEditRequestV2,
    failpoints: BatchFailPoints<'_>,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    let (mut operation, known) = batch_v2_envelope(request)?;
    operation.commit = commit;
    // A real run stages its dispatch durably first, on a transaction of its
    // own, so a crash between the two is recoverable. A preview stages on
    // the data transaction and rolls both back together.
    if !commit.is_preview() {
        if let Some(outcome) = stage_v2(db, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if commit.is_preview() {
        if let Some(outcome) = stage_v2_in_tx(&tx, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }
    if let Some(outcome) = terminal_or_pending_v2(&tx, request.project_id, &operation, &known)? {
        operation.commit.finish(tx)?;
        return Ok(outcome);
    }

    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.changes.is_empty() {
        return commit_rejection_v2(
            tx,
            &operation,
            "empty_batch",
            "segment batch must contain at least one target",
        );
    }
    if request.intent.donor().is_none() {
        return apply_explicit_batch_v2(tx, request, &operation, failpoints);
    }
    let BatchEditIntent::Propagation {
        source_segment_id,
        source_expected_revision,
        scope_file_id,
    } = &request.intent
    else {
        unreachable!("only a propagation has a donor")
    };
    if source_expected_revision.0 < 0
        || request
            .changes
            .iter()
            .any(|change| change.expected_revision.0 < 0)
    {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_revision",
            "expected revisions cannot be negative",
        );
    }
    let mut target_ids = std::collections::HashSet::with_capacity(request.changes.len());
    for change in &request.changes {
        if change.segment_id == *source_segment_id {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_is_target",
                "propagation donor cannot also be a target",
            );
        }
        if !target_ids.insert(change.segment_id) {
            return commit_rejection_v2(
                tx,
                &operation,
                "duplicate_target",
                "propagation target IDs must be unique",
            );
        }
    }

    let Some(source_raw) = load_raw_live_segment(&tx, *source_segment_id)? else {
        return commit_rejection_v2(
            tx,
            &operation,
            "source_not_found",
            "propagation donor does not exist",
        );
    };
    if !is_raw_in_scope(&source_raw, request.project_id, *scope_file_id) {
        return commit_rejection_v2(
            tx,
            &operation,
            "source_scope_mismatch",
            "propagation donor is outside the declared project or file scope",
        );
    }
    let mut raw_targets = Vec::with_capacity(request.changes.len());
    for change in &request.changes {
        let Some(target) = load_raw_live_segment(&tx, change.segment_id)? else {
            return commit_rejection_v2(
                tx,
                &operation,
                "target_not_found",
                "propagation target does not exist",
            );
        };
        if !is_raw_in_scope(&target, request.project_id, *scope_file_id) {
            return commit_rejection_v2(
                tx,
                &operation,
                "target_scope_mismatch",
                "propagation target is outside the declared project or file scope",
            );
        }
        raw_targets.push((change, target));
    }

    // Every revision is compared before any snapshot is loaded.
    let mut conflicts = Vec::new();
    if source_raw.revision != *source_expected_revision {
        conflicts.push(*source_segment_id);
    }
    conflicts.extend(raw_targets.iter().filter_map(|(change, target)| {
        (target.revision != change.expected_revision).then_some(change.segment_id)
    }));
    if !conflicts.is_empty() {
        return commit_outcome_v2(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }
    if let Some(failpoint) = failpoints.before_projection {
        failpoint()?;
    }

    let source = load_snapshot_v2(&tx, source_raw.segment_id)?;
    if !donor_is_present_and_nonempty(&source) {
        return commit_rejection_v2(
            tx,
            &operation,
            "donor_not_present",
            "propagation donor must have a present, nonempty target",
        );
    }
    if source.target.contains('\0') {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_source_target",
            "propagation donor must have a nonempty valid target",
        );
    }
    let normalized_source = normalize_source(&source_raw.source);

    let mut planned = Vec::with_capacity(raw_targets.len());
    for (change, target_raw) in raw_targets {
        let target = load_snapshot_v2(&tx, target_raw.segment_id)?;
        if target.locked {
            return commit_rejection_v2(
                tx,
                &operation,
                "segment_locked",
                "locked propagation targets cannot be changed",
            );
        }
        if normalize_source(&target_raw.source) != normalized_source {
            return commit_rejection_v2(
                tx,
                &operation,
                "source_mismatch",
                "propagation targets must have the same normalized source as the donor",
            );
        }
        if !valid_propagation_patch_v2(&change.patch, &source.target) {
            return commit_rejection_v2(
                tx,
                &operation,
                "invalid_propagation_patch",
                "propagation patches must set only donor target text and draft status",
            );
        }
        let mut after = target;
        after.target = source.target.clone();
        after.target_present = true;
        after.status = SegmentStatus::Draft;
        planned.push(PlannedSegmentChangeV2 {
            expected_revision: change.expected_revision,
            after,
        });
    }
    let outcome = apply_planned_changes_v2(&tx, &operation, &planned, failpoints.after_cas)?;
    complete_dispatch(&tx, request.project_id, &operation)?;
    operation.commit.finish(tx)?;
    Ok(outcome)
}

/// The state a change of a batch without a donor leaves its segment in, or
/// why the change is refused: a replacement sets only the text of a present
/// target; a pretranslation fills an absent target with a non-empty draft.
/// The same rule plans the batch and checks its stored history.
fn explicit_after_v2(
    intent: &BatchEditIntent,
    before: &SegmentSnapshotV2,
    patch: &SegmentPatchV2,
) -> Result<SegmentSnapshotV2, (&'static str, &'static str)> {
    if let BatchEditIntent::Restore { .. } = intent {
        // A rollback restores target, presence and status; nothing else.
        let rest_kept = patch.notes.is_keep()
            && patch.locked.is_keep()
            && patch.match_info.is_keep()
            && patch.voice.is_keep()
            && patch.append_note.is_none();
        if !rest_kept {
            return Err(("invalid_batch_patch", "a rollback restores only target and status"));
        }
        let mut after = before.clone();
        match &patch.target {
            TargetChangeV2::Set(text) if !text.contains('\0') => {
                after.target = text.clone();
                after.target_present = true;
            }
            TargetChangeV2::Unset => {
                after.target = String::new();
                after.target_present = false;
            }
            TargetChangeV2::Keep => {}
            _ => return Err(("invalid_batch_patch", "a target cannot contain a NUL character")),
        }
        if let FieldChange::Set(status) = &patch.status {
            after.status = *status;
        }
        return Ok(after);
    }
    let TargetChangeV2::Set(text) = &patch.target else {
        return Err(("invalid_batch_patch", "every change of this batch must set the target text"));
    };
    if text.contains('\0') {
        return Err(("invalid_batch_patch", "a target cannot contain a NUL character"));
    }
    let rest_kept = patch.notes.is_keep()
        && patch.locked.is_keep()
        && patch.match_info.is_keep()
        && patch.voice.is_keep()
        && patch.append_note.is_none();
    let mut after = before.clone();
    match intent {
        BatchEditIntent::Replace { .. } => {
            if !(rest_kept && patch.status.is_keep()) {
                return Err(("invalid_batch_patch", "a replacement changes only the target text"));
            }
            if !before.target_present {
                return Err(("absent_target", "a replacement never touches an absent target"));
            }
            after.target = text.clone();
        }
        BatchEditIntent::Pretranslate { .. } => {
            if !(rest_kept && matches!(patch.status, FieldChange::Set(SegmentStatus::Draft))) {
                return Err(("invalid_batch_patch", "a pretranslation sets only the target text, as a draft"));
            }
            if text.is_empty() {
                return Err(("invalid_batch_patch", "a pretranslation cannot fill a target with nothing"));
            }
            if before.target_present {
                return Err(("present_target", "a pretranslation fills only absent targets"));
            }
            after.target = text.clone();
            after.target_present = true;
            after.status = SegmentStatus::Draft;
        }
        BatchEditIntent::Propagation { .. } | BatchEditIntent::Restore { .. } => {
            return Err(("invalid_batch_patch", "a propagation has a donor"));
        }
    }
    Ok(after)
}

/// A schema-2 batch without a donor (find and replace, pretranslation): the
/// caller's patches are explicit, every one is checked against
/// [`explicit_after_v2`] and every revision before anything is written, and
/// the whole batch is one operation with one undo.
fn apply_explicit_batch_v2(
    tx: Transaction<'_>,
    request: &BatchSegmentEditRequestV2,
    operation: &OperationEnvelope,
    failpoints: BatchFailPoints<'_>,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    if request.changes.iter().any(|change| change.expected_revision.0 < 0) {
        return commit_rejection_v2(tx, operation, "invalid_revision", "expected revisions cannot be negative");
    }
    let scope_file_id = request.intent.scope_file_id();
    let mut target_ids = std::collections::HashSet::with_capacity(request.changes.len());
    let mut raw_targets = Vec::with_capacity(request.changes.len());
    for change in &request.changes {
        if !target_ids.insert(change.segment_id) {
            return commit_rejection_v2(tx, operation, "duplicate_target", "batch target IDs must be unique");
        }
        let Some(target) = load_raw_live_segment(&tx, change.segment_id)? else {
            return commit_rejection_v2(tx, operation, "target_not_found", "batch target does not exist");
        };
        if !is_raw_in_scope(&target, request.project_id, scope_file_id) {
            return commit_rejection_v2(
                tx,
                operation,
                "target_scope_mismatch",
                "batch target is outside the declared project or file scope",
            );
        }
        raw_targets.push((change, target));
    }
    let conflicts: Vec<Uuid> = raw_targets
        .iter()
        .filter_map(|(change, target)| (target.revision != change.expected_revision).then_some(change.segment_id))
        .collect();
    if !conflicts.is_empty() {
        return commit_outcome_v2(tx, operation, ApplyOutcome::Conflict { entity_ids: conflicts });
    }
    if let Some(failpoint) = failpoints.before_projection {
        failpoint()?;
    }
    let mut planned = Vec::with_capacity(raw_targets.len());
    for (change, target_raw) in raw_targets {
        let before = load_snapshot_v2(&tx, target_raw.segment_id)?;
        if before.locked {
            return commit_rejection_v2(tx, operation, "segment_locked", "locked segments cannot be changed");
        }
        match explicit_after_v2(&request.intent, &before, &change.patch) {
            Ok(after) => planned.push(PlannedSegmentChangeV2 { expected_revision: change.expected_revision, after }),
            Err((code, message)) => return commit_rejection_v2(tx, operation, code, message),
        }
    }
    let outcome = apply_planned_changes_v2(&tx, operation, &planned, failpoints.after_cas)?;
    complete_dispatch(&tx, request.project_id, operation)?;
    operation.commit.finish(tx)?;
    Ok(outcome)
}

fn valid_propagation_patch_v2(patch: &SegmentPatchV2, target: &str) -> bool {
    matches!(&patch.target, TargetChangeV2::Set(value) if value == target)
        && matches!(patch.status, FieldChange::Set(SegmentStatus::Draft))
        && patch.notes.is_keep()
        && patch.locked.is_keep()
        && patch.match_info.is_keep()
        && patch.voice.is_keep()
        && patch.append_note.is_none()
}

/// Apply every donor group as one durable schema-2 operation. A donor must
/// be present and nonempty. Only absent recipients are filled; a present
/// recipient (empty or not) is protected and reported `changed: false`.
pub fn apply_grid_propagation_v2(
    db: &Database,
    request: &GridPropagationRequestV2,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_grid_propagation_v2_with_failpoints(db, request, BatchFailPoints::default())
}

pub(crate) fn apply_grid_propagation_v2_with_failpoints(
    db: &Database,
    request: &GridPropagationRequestV2,
    failpoints: BatchFailPoints<'_>,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_grid_propagation_v2_inner(db, request, failpoints, Commit::Write)
}

/// [`apply_grid_propagation_v2`], kept or rolled back (see
/// [`apply_segment_batch_v2_with`]).
pub fn apply_grid_propagation_v2_with(
    db: &Database,
    request: &GridPropagationRequestV2,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    apply_grid_propagation_v2_inner(db, request, BatchFailPoints::default(), commit)
}

fn apply_grid_propagation_v2_inner(
    db: &Database,
    request: &GridPropagationRequestV2,
    failpoints: BatchFailPoints<'_>,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    let (mut operation, known) = grid_v2_envelope(request)?;
    operation.commit = commit;
    // A real run stages its dispatch durably first, on a transaction of its
    // own, so a crash between the two is recoverable. A preview stages on
    // the data transaction and rolls both back together.
    if !commit.is_preview() {
        if let Some(outcome) = stage_v2(db, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if commit.is_preview() {
        if let Some(outcome) = stage_v2_in_tx(&tx, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }
    if let Some(outcome) = terminal_or_pending_v2(&tx, request.project_id, &operation, &known)? {
        operation.commit.finish(tx)?;
        return Ok(outcome);
    }
    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.groups.is_empty() {
        return commit_rejection_v2(
            tx,
            &operation,
            "empty_grid",
            "grid propagation must contain at least one donor group",
        );
    }

    let mut donor_ids = std::collections::HashSet::with_capacity(request.groups.len());
    let mut normalized_sources = std::collections::HashSet::with_capacity(request.groups.len());
    for group in &request.groups {
        if group.targets.is_empty() {
            return commit_rejection_v2(
                tx,
                &operation,
                "empty_group",
                "each grid donor group must contain at least one target",
            );
        }
        if group.donor_expected_revision.0 < 0
            || group
                .targets
                .iter()
                .any(|target| target.expected_revision.0 < 0)
        {
            return commit_rejection_v2(
                tx,
                &operation,
                "invalid_revision",
                "expected revisions cannot be negative",
            );
        }
        if !donor_ids.insert(group.donor_segment_id) {
            return commit_rejection_v2(
                tx,
                &operation,
                "duplicate_donor",
                "grid propagation donor IDs must be unique",
            );
        }
        if !normalized_sources.insert(normalize_source(&group.donor_expected_source)) {
            return commit_rejection_v2(
                tx,
                &operation,
                "duplicate_source_group",
                "grid propagation has more than one donor for a normalized source",
            );
        }
    }
    let target_count = request.groups.iter().map(|group| group.targets.len()).sum();
    let mut target_ids = std::collections::HashSet::with_capacity(target_count);
    for group in &request.groups {
        for target in &group.targets {
            if donor_ids.contains(&target.segment_id) {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "donor_is_target",
                    "a grid donor cannot also be any grid target",
                );
            }
            if !target_ids.insert(target.segment_id) {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "duplicate_target",
                    "grid propagation target IDs must be unique",
                );
            }
        }
    }

    let mut raw_groups = Vec::with_capacity(request.groups.len());
    for group in &request.groups {
        let Some(donor) = load_raw_live_segment(&tx, group.donor_segment_id)? else {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_not_found",
                "grid propagation donor does not exist",
            );
        };
        if donor.file_id != group.donor_file_id
            || !is_raw_in_scope(&donor, request.project_id, request.scope_file_id)
        {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_scope_mismatch",
                "grid propagation donor is outside the declared project or file scope",
            );
        }
        let mut targets = Vec::with_capacity(group.targets.len());
        for expected in &group.targets {
            let Some(target) = load_raw_live_segment(&tx, expected.segment_id)? else {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "target_not_found",
                    "grid propagation target does not exist",
                );
            };
            if target.file_id != expected.file_id
                || !is_raw_in_scope(&target, request.project_id, request.scope_file_id)
            {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "target_scope_mismatch",
                    "grid propagation target is outside the declared project or file scope",
                );
            }
            targets.push((expected, target));
        }
        raw_groups.push((group, donor, targets));
    }

    // Every donor and recipient revision is compared before any projection.
    let mut conflicts = Vec::new();
    for (group, donor, targets) in &raw_groups {
        if donor.revision != group.donor_expected_revision {
            conflicts.push(group.donor_segment_id);
        }
        conflicts.extend(targets.iter().filter_map(|(expected, target)| {
            (target.revision != expected.expected_revision).then_some(expected.segment_id)
        }));
    }
    if !conflicts.is_empty() {
        return commit_outcome_v2(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }
    if let Some(failpoint) = failpoints.before_projection {
        failpoint()?;
    }

    let mut planned = Vec::with_capacity(target_count);
    for (group, donor_raw, targets) in raw_groups {
        if donor_raw.source != group.donor_expected_source {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_source_changed",
                "grid donor source changed after the request was captured",
            );
        }
        let donor = load_snapshot_v2(&tx, donor_raw.segment_id)?;
        if donor.locked {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_locked",
                "locked grid donors cannot supply propagation",
            );
        }
        if !donor_is_present_and_nonempty(&donor) {
            return commit_rejection_v2(
                tx,
                &operation,
                "donor_not_present",
                "grid donor must have a present, nonempty target",
            );
        }
        if donor.target.contains('\0') {
            return commit_rejection_v2(
                tx,
                &operation,
                "invalid_donor_target",
                "grid donor must have a nonempty valid target",
            );
        }
        let normalized = normalize_source(&donor_raw.source);
        for (expected, target_raw) in targets {
            if normalize_source(&target_raw.source) != normalized {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "source_mismatch",
                    "grid target source does not match its donor after core normalization",
                );
            }
            let target = load_snapshot_v2(&tx, target_raw.segment_id)?;
            if target.target_present {
                // Protected: a present recipient, empty or not, is never
                // overwritten by a fill. The receipt reports it unchanged.
                planned.push(PlannedSegmentChangeV2 {
                    expected_revision: expected.expected_revision,
                    after: target,
                });
                continue;
            }
            if target.locked {
                return commit_rejection_v2(
                    tx,
                    &operation,
                    "segment_locked",
                    "locked grid propagation targets cannot be changed",
                );
            }
            let mut after = target;
            after.target = donor.target.clone();
            after.target_present = true;
            after.status = SegmentStatus::Draft;
            planned.push(PlannedSegmentChangeV2 {
                expected_revision: expected.expected_revision,
                after,
            });
        }
    }
    let outcome = apply_planned_changes_v2(&tx, &operation, &planned, failpoints.after_cas)?;
    complete_dispatch(&tx, request.project_id, &operation)?;
    operation.commit.finish(tx)?;
    Ok(outcome)
}

/// The receipt of a verified applied original, as schema-2 pairs. A schema-1
/// original's snapshots are lifted (empty => absent, nonempty => present)
/// for comparison and restoration; its stored JSON is untouched.
struct VerifiedOriginal {
    request: CanonicalPropagationRequest,
    changes: Vec<SegmentChangeReceiptV2>,
}

enum OriginalOutcome {
    Applied(VerifiedOriginal),
    NotApplied,
}

fn decode_original_request(
    repo: &OperationRepository<'_>,
    original_id: OperationId,
    stored: &StoredOperation,
) -> Result<CanonicalPropagationRequest, EditServiceError> {
    let request = decode_known_propagation_any(stored)?;
    verify_terminal_provenance(repo, original_id, stored, &request)?;
    Ok(request)
}

/// Decode and verify the original's outcome and history under the
/// original's own stored schema.
fn verify_original_outcome(
    tx: &Transaction<'_>,
    original_id: OperationId,
    stored: &StoredOperation,
    request: CanonicalPropagationRequest,
) -> Result<OriginalOutcome, EditServiceError> {
    let journal = load_journal_changes(tx, original_id)?;
    if request.is_v2() {
        let outcome: ApplyOutcome<BatchEditReceiptV2> = decode_canonical(&stored.outcome_json)?;
        verify_operation_history_v2(original_id, request.actor_id(), &outcome, &journal)?;
        let receipt = match outcome {
            ApplyOutcome::Applied {
                operation_id,
                value,
            } if operation_id == original_id => value,
            ApplyOutcome::Applied { .. } => {
                return Err(invalid_stored(
                    "original applied outcome carries a different operation ID",
                ));
            }
            ApplyOutcome::Conflict { .. } | ApplyOutcome::Rejected { .. } => {
                return Ok(OriginalOutcome::NotApplied);
            }
        };
        verify_original_history_any_v2(&request, &receipt, &journal)?;
        Ok(OriginalOutcome::Applied(VerifiedOriginal {
            request,
            changes: receipt.changes,
        }))
    } else {
        let outcome: ApplyOutcome<BatchEditReceipt> = decode_canonical(&stored.outcome_json)?;
        verify_operation_history(original_id, request.actor_id(), &outcome, &journal)?;
        let receipt = match outcome {
            ApplyOutcome::Applied {
                operation_id,
                value,
            } if operation_id == original_id => value,
            ApplyOutcome::Applied { .. } => {
                return Err(invalid_stored(
                    "original applied outcome carries a different operation ID",
                ));
            }
            ApplyOutcome::Conflict { .. } | ApplyOutcome::Rejected { .. } => {
                return Ok(OriginalOutcome::NotApplied);
            }
        };
        verify_original_history_any(&request, &receipt, &journal)?;
        Ok(OriginalOutcome::Applied(VerifiedOriginal {
            request,
            changes: receipt
                .changes
                .into_iter()
                .map(|change| SegmentChangeReceiptV2 {
                    segment_id: change.segment_id,
                    changed: change.changed,
                    before: SegmentSnapshotV2::lift_legacy(change.before),
                    after: SegmentSnapshotV2::lift_legacy(change.after),
                })
                .collect(),
        }))
    }
}

/// Restore the exact editable before-state of a committed propagation of
/// either schema, recording a schema-2 receipt and history.
pub fn undo_segment_batch_v2(
    db: &Database,
    request: &UndoSegmentBatchRequestV2,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    undo_segment_batch_v2_with(db, request, Commit::Write)
}

/// [`undo_segment_batch_v2`], kept or rolled back (see
/// [`apply_segment_batch_v2_with`]).
pub fn undo_segment_batch_v2_with(
    db: &Database,
    request: &UndoSegmentBatchRequestV2,
    commit: Commit,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    let (mut operation, known) = undo_v2_envelope(request)?;
    operation.commit = commit;
    // A real run stages its dispatch durably first, on a transaction of its
    // own, so a crash between the two is recoverable. A preview stages on
    // the data transaction and rolls both back together.
    if !commit.is_preview() {
        if let Some(outcome) = stage_v2(db, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if commit.is_preview() {
        if let Some(outcome) = stage_v2_in_tx(&tx, request.project_id, &operation, &known)? {
            return Ok(outcome);
        }
    }
    if let Some(outcome) = terminal_or_pending_v2(&tx, request.project_id, &operation, &known)? {
        operation.commit.finish(tx)?;
        return Ok(outcome);
    }
    if !valid_scoped_actor(&request.actor_id) {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        );
    }
    if request.operation_id == request.original_operation_id {
        return commit_rejection_v2(
            tx,
            &operation,
            "invalid_original_operation",
            "undo operation must have a distinct operation ID",
        );
    }

    let repo = OperationRepository::new(&tx);
    let Some(original) = repo.find_operation(request.original_operation_id)? else {
        return commit_rejection_v2(
            tx,
            &operation,
            "original_not_found",
            "original propagation operation does not exist",
        );
    };
    let original_request = decode_original_request(&repo, request.original_operation_id, &original)?;
    if original_request.project_id() != request.project_id {
        return commit_rejection_v2(
            tx,
            &operation,
            "original_project_mismatch",
            "original propagation belongs to a different project",
        );
    }
    let verified = match verify_original_outcome(
        &tx,
        request.original_operation_id,
        &original,
        original_request,
    )? {
        OriginalOutcome::Applied(verified) => verified,
        OriginalOutcome::NotApplied => {
            return commit_rejection_v2(
                tx,
                &operation,
                "original_not_applied",
                "only an applied propagation operation can be undone",
            );
        }
    };

    let scope_file_id = verified.request.scope_file_id();
    let target_file_ids = verified.request.target_file_ids();
    let mut conflicts = Vec::new();
    let mut raw_targets = Vec::with_capacity(verified.changes.len());
    for (received, target_file_id) in verified.changes.iter().zip(target_file_ids) {
        let Some(current) = load_raw_live_segment(&tx, received.segment_id)? else {
            return commit_rejection_v2(
                tx,
                &operation,
                "target_not_found",
                "an original propagation target no longer exists",
            );
        };
        if !is_raw_in_scope(&current, request.project_id, scope_file_id)
            || target_file_id.is_some_and(|file_id| current.file_id != file_id)
        {
            return commit_rejection_v2(
                tx,
                &operation,
                "target_scope_mismatch",
                "an original propagation target is outside its declared scope",
            );
        }
        if current.revision != received.after.revision {
            conflicts.push(received.segment_id);
        }
        raw_targets.push((received, current));
    }
    if !conflicts.is_empty() {
        return commit_outcome_v2(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }

    let mut planned = Vec::with_capacity(verified.changes.len());
    for (received, current) in raw_targets {
        let current = load_snapshot_v2(&tx, current.segment_id)?;
        if !same_editable_state_v2(&current, &received.after)? {
            conflicts.push(received.segment_id);
        }
        if received.changed {
            planned.push(PlannedSegmentChangeV2 {
                expected_revision: received.after.revision,
                after: received.before.clone(),
            });
        }
    }
    if !conflicts.is_empty() {
        return commit_outcome_v2(
            tx,
            &operation,
            ApplyOutcome::Conflict {
                entity_ids: conflicts,
            },
        );
    }

    let outcome = apply_planned_changes_v2(&tx, &operation, &planned, None)?;
    complete_dispatch(&tx, request.project_id, &operation)?;
    operation.commit.finish(tx)?;
    Ok(outcome)
}

// --- schema-2 terminal verification -----------------------------------------

fn verify_terminal_operation_v2(
    tx: &Transaction<'_>,
    operation_id: OperationId,
    stored: &StoredOperation,
    request: &CanonicalKnownRequest,
) -> Result<ApplyOutcome<BatchEditReceiptV2>, EditServiceError> {
    verify_known_metadata(stored, request)?;
    let outcome: ApplyOutcome<BatchEditReceiptV2> = decode_canonical(&stored.outcome_json)?;
    let journal = load_journal_changes(tx, operation_id)?;
    verify_operation_history_v2(operation_id, known_actor(request), &outcome, &journal)?;
    match request {
        CanonicalKnownRequest::UndoV2(request) => {
            verify_undo_terminal_v2(tx, operation_id, request, &outcome)?
        }
        CanonicalKnownRequest::DirectV2(request) => {
            if let ApplyOutcome::Applied { value, .. } = &outcome {
                verify_original_history_v2(request, value, &journal)?
            }
        }
        CanonicalKnownRequest::GridV2(request) => {
            if let ApplyOutcome::Applied { value, .. } = &outcome {
                verify_grid_history_v2(request, value, &journal)?
            }
        }
        CanonicalKnownRequest::Direct(_)
        | CanonicalKnownRequest::Grid(_)
        | CanonicalKnownRequest::Undo(_) => {
            return Err(invalid_stored(
                "schema-2 terminal verification received a schema-1 request",
            ))
        }
    }
    Ok(outcome)
}

fn decode_required_snapshot_v2(
    json: Option<&str>,
    field: &str,
) -> Result<SegmentSnapshotV2, EditServiceError> {
    let json = json.ok_or_else(|| invalid_stored(format!("{field} is missing")))?;
    decode_canonical(json)
}

fn verify_journal_row_v2(
    stored: &StoredJournalChange,
    journal_index: usize,
    received: &SegmentChangeReceiptV2,
) -> Result<(), EditServiceError> {
    let before = decode_required_snapshot_v2(
        stored.before_json.as_deref(),
        "operation change before_json",
    )?;
    let after = decode_required_snapshot_v2(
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
    Ok(())
}

fn verify_operation_history_v2(
    operation_id: OperationId,
    actor_id: &ActorId,
    outcome: &ApplyOutcome<BatchEditReceiptV2>,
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
        received.before.validate().map_err(|error| invalid_stored(error.to_string()))?;
        received.after.validate().map_err(|error| invalid_stored(error.to_string()))?;
        if !seen.insert(received.segment_id)
            || received.before.segment_id != received.segment_id
            || received.after.segment_id != received.segment_id
        {
            return Err(invalid_stored(
                "operation receipt contains duplicate or inconsistent segment identities",
            ));
        }
        if received.changed {
            if same_editable_state_v2(&received.before, &received.after)? {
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
            verify_journal_row_v2(stored, journal_index, received)?;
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

fn verify_original_history_v2(
    request: &CanonicalBatchRequestV2,
    receipt: &BatchEditReceiptV2,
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
        let mut expected_after = if request.intent.donor().is_some() {
            let requested_target = match &requested.patch.target {
                TargetChangeV2::Set(target)
                    if valid_propagation_patch_v2(&requested.patch, target) && !target.is_empty() =>
                {
                    target
                }
                _ => {
                    return Err(invalid_stored(
                        "original propagation request contains an invalid patch",
                    ));
                }
            };
            let mut expected_after = received.before.clone();
            expected_after.target = requested_target.clone();
            expected_after.target_present = true;
            expected_after.status = SegmentStatus::Draft;
            expected_after
        } else {
            explicit_after_v2(&request.intent, &received.before, &requested.patch)
                .map_err(|_| invalid_stored("original batch request contains an invalid patch"))?
        };
        let expected_changed = !same_editable_state_v2(&received.before, &expected_after)?;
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
            verify_journal_row_v2(stored, journal_index, received)?;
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

fn verify_grid_history_v2(
    request: &CanonicalGridRequestV2,
    receipt: &BatchEditReceiptV2,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    let expected_len: usize = request.groups.iter().map(|group| group.targets.len()).sum();
    if receipt.changes.len() != expected_len {
        return Err(invalid_stored(
            "grid receipt does not cover every requested target",
        ));
    }
    let mut receipt_index = 0usize;
    let mut journal_index = 0usize;
    for group in &request.groups {
        let mut group_target: Option<&str> = None;
        for requested in &group.targets {
            let received = &receipt.changes[receipt_index];
            receipt_index += 1;
            if requested.segment_id != received.segment_id
                || received.before.segment_id != received.segment_id
                || received.after.segment_id != received.segment_id
                || received.before.revision != requested.expected_revision
            {
                return Err(invalid_stored(
                    "grid receipt identity or before revision disagrees with its request",
                ));
            }
            if received.before.target_present {
                // Protected recipient: reported unchanged, never journaled.
                if received.changed || json_value(&received.before)? != json_value(&received.after)?
                {
                    return Err(invalid_stored(
                        "grid receipt overwrote a present recipient",
                    ));
                }
                continue;
            }
            if !received.changed {
                return Err(invalid_stored(
                    "grid receipt left an absent recipient unfilled",
                ));
            }
            let mut expected_after = received.before.clone();
            expected_after.target = received.after.target.clone();
            expected_after.target_present = true;
            expected_after.status = SegmentStatus::Draft;
            expected_after.revision = RevisionToken(
                received
                    .before
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or_else(|| invalid_stored("grid receipt revision overflow"))?,
            );
            expected_after.modified_by = Some(request.actor_id.0.clone());
            if received.after.target.is_empty()
                || received.after.target.contains('\0')
                || json_value(&expected_after)? != json_value(&received.after)?
            {
                return Err(invalid_stored(
                    "grid receipt after snapshot is not the service-derived propagation state",
                ));
            }
            match group_target {
                Some(target) if target != received.after.target => {
                    return Err(invalid_stored(
                        "grid receipt targets in one donor group contain different translations",
                    ));
                }
                None => group_target = Some(&received.after.target),
                _ => {}
            }
            let Some(stored) = journal.get(journal_index) else {
                return Err(invalid_stored(
                    "grid operation is missing changed-row history",
                ));
            };
            verify_journal_row_v2(stored, journal_index, received)?;
            journal_index += 1;
        }
    }
    if journal_index != journal.len() {
        return Err(invalid_stored(
            "grid operation contains unclaimed changed-row history",
        ));
    }
    Ok(())
}

fn verify_original_history_any_v2(
    request: &CanonicalPropagationRequest,
    receipt: &BatchEditReceiptV2,
    journal: &[StoredJournalChange],
) -> Result<(), EditServiceError> {
    match request {
        CanonicalPropagationRequest::DirectV2(request) => {
            verify_original_history_v2(request, receipt, journal)
        }
        CanonicalPropagationRequest::GridV2(request) => {
            verify_grid_history_v2(request, receipt, journal)
        }
        CanonicalPropagationRequest::Direct(_) | CanonicalPropagationRequest::Grid(_) => Err(
            invalid_stored("schema-2 receipt verification received a schema-1 original"),
        ),
    }
}

fn verify_undo_terminal_v2(
    tx: &Transaction<'_>,
    undo_operation_id: OperationId,
    request: &CanonicalUndoRequestV2,
    outcome: &ApplyOutcome<BatchEditReceiptV2>,
) -> Result<(), EditServiceError> {
    if let ApplyOutcome::Rejected { code, message } = outcome {
        return verify_known_undo_rejection(code, message);
    }
    if !valid_scoped_actor(&request.actor_id) {
        return Err(invalid_stored(
            "non-rejected undo outcome has an invalid canonical actor",
        ));
    }
    if undo_operation_id == request.original_operation_id {
        return Err(invalid_stored(
            "non-rejected undo outcome targets its own operation ID",
        ));
    }

    let repo = OperationRepository::new(tx);
    let Some(original) = repo.find_operation(request.original_operation_id)? else {
        return Err(invalid_stored(
            "non-rejected undo outcome has no original operation",
        ));
    };
    let original_request = decode_original_request(&repo, request.original_operation_id, &original)?;
    if original_request.project_id() != request.project_id {
        return Err(invalid_stored(
            "non-rejected undo outcome crosses project scope",
        ));
    }
    let verified = match verify_original_outcome(
        tx,
        request.original_operation_id,
        &original,
        original_request,
    )? {
        OriginalOutcome::Applied(verified) => verified,
        OriginalOutcome::NotApplied => {
            return Err(invalid_stored(
                "non-rejected undo outcome targets an unapplied original operation",
            ));
        }
    };

    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            let changed = verified
                .changes
                .iter()
                .filter(|change| change.changed)
                .collect::<Vec<_>>();
            if value.changes.len() != changed.len() {
                return Err(invalid_stored(
                    "undo receipt does not reverse every changed original target",
                ));
            }
            for (original, undone) in changed.into_iter().zip(&value.changes) {
                let mut expected_after = original.before.clone();
                expected_after.revision = RevisionToken(
                    original
                        .after
                        .revision
                        .0
                        .checked_add(1)
                        .ok_or_else(|| invalid_stored("undo receipt revision overflow"))?,
                );
                expected_after.modified_by = Some(request.actor_id.0.clone());
                if undone.segment_id != original.segment_id
                    || !undone.changed
                    || json_value(&undone.before)? != json_value(&original.after)?
                    || json_value(&undone.after)? != json_value(&expected_after)?
                {
                    return Err(invalid_stored(
                        "undo receipt is not the exact reversal of its original receipt",
                    ));
                }
            }
            Ok(())
        }
        ApplyOutcome::Conflict { entity_ids } => {
            let original_ids = verified
                .changes
                .iter()
                .map(|change| change.segment_id)
                .collect::<std::collections::HashSet<_>>();
            let mut seen = std::collections::HashSet::with_capacity(entity_ids.len());
            if entity_ids.is_empty()
                || entity_ids
                    .iter()
                    .any(|entity_id| !original_ids.contains(entity_id) || !seen.insert(*entity_id))
            {
                return Err(invalid_stored(
                    "undo conflict does not identify original receipt targets",
                ));
            }
            Ok(())
        }
        ApplyOutcome::Rejected { .. } => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ProjectRepository;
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
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'Repeated source','shared translation',1,'reviewed','[]','{}',4)",
            params![
                fixture.donor.to_string(),
                fixture.file.to_string(),
                fixture.project.to_string()
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,1,'Repeated source','B before propagation',1,'translated',?,'{}',7)",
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
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,2,'Repeated source','C before propagation',1,'approved',?,'{}',11)",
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

    struct GridFixture {
        base: Fixture,
        other_file: Uuid,
        donor_x: Uuid,
        target_y: Uuid,
    }

    fn seed_grid(db: &Database) -> GridFixture {
        let base = seed(db);
        let other_file = Uuid::new_v4();
        let donor_x = Uuid::new_v4();
        let target_y = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "UPDATE segments SET target = '', target_present = 0 WHERE id IN (?, ?)",
            params![base.target_b.to_string(), base.target_c.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'other.xlf','xliff','other.xlf')",
            params![other_file.to_string(), base.project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,3,'Save file','enregistrer',1,'reviewed','[]','{}',2)",
            params![
                donor_x.to_string(),
                other_file.to_string(),
                base.project.to_string()
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,4,'Save file','',0,'approved','[]','{}',3)",
            params![
                target_y.to_string(),
                other_file.to_string(),
                base.project.to_string()
            ],
        )
        .unwrap();
        GridFixture {
            base,
            other_file,
            donor_x,
            target_y,
        }
    }

    fn grid_request(fixture: &GridFixture, operation_id: OperationId) -> GridPropagationRequest {
        GridPropagationRequest {
            operation_id,
            actor_id: actor("desktop:local"),
            project_id: fixture.base.project,
            scope_file_id: None,
            groups: vec![
                GridPropagationGroup {
                    donor_file_id: fixture.base.file,
                    donor_segment_id: fixture.base.donor,
                    donor_expected_revision: RevisionToken(4),
                    donor_expected_source: "Repeated source".to_string(),
                    targets: vec![
                        crate::models::GridPropagationTarget {
                            file_id: fixture.base.file,
                            segment_id: fixture.base.target_b,
                            expected_revision: RevisionToken(7),
                        },
                        crate::models::GridPropagationTarget {
                            file_id: fixture.base.file,
                            segment_id: fixture.base.target_c,
                            expected_revision: RevisionToken(11),
                        },
                    ],
                },
                GridPropagationGroup {
                    donor_file_id: fixture.other_file,
                    donor_segment_id: fixture.donor_x,
                    donor_expected_revision: RevisionToken(2),
                    donor_expected_source: "Save file".to_string(),
                    targets: vec![crate::models::GridPropagationTarget {
                        file_id: fixture.other_file,
                        segment_id: fixture.target_y,
                        expected_revision: RevisionToken(3),
                    }],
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

    fn stage_direct_request(db: &Database, request: &BatchSegmentEditRequest) -> StageResult {
        let canonical = CanonicalBatchRequest {
            request_schema: BATCH_REQUEST_SCHEMA,
            kind: BATCH_OPERATION_KIND.to_string(),
            actor_id: request.actor_id.clone(),
            intent: request.intent.clone(),
            project_id: request.project_id,
            changes: request.changes.clone(),
        };
        let operation = operation_envelope(
            request.operation_id,
            request.actor_id.clone(),
            BATCH_OPERATION_KIND,
            BATCH_REQUEST_SCHEMA,
            serde_json::to_string(&canonical).unwrap(),
        );
        stage_operation(
            db,
            request.project_id,
            &operation,
            &CanonicalKnownRequest::Direct(canonical),
        )
        .unwrap()
    }

    fn stage_grid_request(db: &Database, request: &GridPropagationRequest) -> StageResult {
        let canonical = CanonicalGridRequest {
            request_schema: GRID_REQUEST_SCHEMA,
            kind: GRID_OPERATION_KIND.to_string(),
            actor_id: request.actor_id.clone(),
            project_id: request.project_id,
            scope_file_id: request.scope_file_id,
            groups: request.groups.clone(),
        };
        let operation = operation_envelope(
            request.operation_id,
            request.actor_id.clone(),
            GRID_OPERATION_KIND,
            GRID_REQUEST_SCHEMA,
            serde_json::to_string(&canonical).unwrap(),
        );
        stage_operation(
            db,
            request.project_id,
            &operation,
            &CanonicalKnownRequest::Grid(canonical),
        )
        .unwrap()
    }

    fn forge_present_empty_without_revision(db: &Database, segment_id: Uuid) {
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target='', target_present=1 WHERE id=?",
                [segment_id.to_string()],
            )
            .unwrap();
    }

    fn update_v2_target_state(
        db: &Database,
        segment_id: Uuid,
        present_empty: bool,
    ) -> RevisionToken {
        let mut conn = db.get().unwrap();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let previous_revision;
        {
            let repo = OperationRepository::new(&tx);
            let mut after = repo.load_segment_snapshot_v2(segment_id).unwrap().unwrap();
            previous_revision = after.revision;
            if present_empty {
                after.target.clear();
                after.target_present = true;
            }
            assert!(repo
                .update_segment_cas_v2(previous_revision, &after)
                .unwrap());
        }
        tx.commit().unwrap();
        RevisionToken(previous_revision.0 + 1)
    }

    fn table_rows(db: &Database, query: &str) -> Vec<Vec<String>> {
        let conn = db.get().unwrap();
        let mut statement = conn.prepare(query).unwrap();
        let column_count = statement.column_count();
        statement
            .query_map([], |row| {
                (0..column_count)
                    .map(|index| {
                        use rusqlite::types::ValueRef;
                        Ok(match row.get_ref(index)? {
                            ValueRef::Null => "null".to_string(),
                            ValueRef::Integer(value) => format!("integer:{value}"),
                            ValueRef::Real(value) => {
                                format!("real:{:016x}", value.to_bits())
                            }
                            ValueRef::Text(value) => {
                                format!("text:{}", String::from_utf8_lossy(value))
                            }
                            ValueRef::Blob(value) => format!("blob:{value:?}"),
                        })
                    })
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    fn tracked_tables(db: &Database) -> Vec<(&'static str, Vec<Vec<String>>)> {
        [
            ("segments", "SELECT * FROM segments ORDER BY id"),
            (
                "segment_revisions",
                "SELECT * FROM segment_revisions ORDER BY id",
            ),
            (
                "edit_drafts",
                "SELECT * FROM edit_drafts ORDER BY project_id, client_id",
            ),
            ("operations", "SELECT * FROM operations ORDER BY id"),
            (
                "operation_changes",
                "SELECT * FROM operation_changes ORDER BY operation_id, ordinal",
            ),
            (
                "operation_dispatches",
                "SELECT * FROM operation_dispatches ORDER BY operation_id",
            ),
            (
                "operation_dispatch_legacy",
                "SELECT * FROM operation_dispatch_legacy ORDER BY operation_id",
            ),
        ]
        .into_iter()
        .map(|(name, query)| (name, table_rows(db, query)))
        .collect()
    }

    fn segment_and_revision_tables(db: &Database) -> Vec<(&'static str, Vec<Vec<String>>)> {
        [
            ("segments", "SELECT * FROM segments ORDER BY id"),
            (
                "segment_revisions",
                "SELECT * FROM segment_revisions ORDER BY id",
            ),
        ]
        .into_iter()
        .map(|(name, query)| (name, table_rows(db, query)))
        .collect()
    }

    fn dispatch_state(db: &Database, operation_id: OperationId) -> String {
        db.get()
            .unwrap()
            .query_row(
                "SELECT state FROM operation_dispatches WHERE operation_id=?",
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
                "UPDATE segments SET target = 'shared translation', target_present = 1, status = 'draft'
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
                "UPDATE segments SET target = 'shared translation', target_present = 1, status = 'draft'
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
        let BatchEditIntent::Propagation { scope_file_id, .. } = &mut wrong_file.intent else {
            unreachable!("the fixture is a propagation")
        };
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
                "UPDATE segments SET target = '', target_present = 0 WHERE id = ?",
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
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'Repeated source','Other',1,'translated','[]','{}',3)",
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

    #[test]
    fn grid_applies_two_donors_once_and_undo_restores_all_targets() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("grid-exact-undo.db");
        let db = Database::new(path.clone()).unwrap();
        let fixture = seed_grid(&db);
        let donor_a = snapshot(&db, fixture.base.donor);
        let donor_x = snapshot(&db, fixture.donor_x);
        let before = [
            snapshot(&db, fixture.base.target_b),
            snapshot(&db, fixture.base.target_c),
            snapshot(&db, fixture.target_y),
        ];
        let operation_id = OperationId(Uuid::new_v4());
        let receipt = applied(
            apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap(),
        );
        assert_eq!(
            receipt
                .changes
                .iter()
                .map(|change| change.segment_id)
                .collect::<Vec<_>>(),
            vec![
                fixture.base.target_b,
                fixture.base.target_c,
                fixture.target_y
            ]
        );
        assert!(receipt.changes.iter().all(|change| change.changed));
        assert_eq!(
            snapshot(&db, fixture.base.target_b).target,
            "shared translation"
        );
        assert_eq!(
            snapshot(&db, fixture.base.target_c).target,
            "shared translation"
        );
        assert_eq!(snapshot(&db, fixture.target_y).target, "enregistrer");
        assert_eq!(
            json_value(&snapshot(&db, fixture.base.donor)).unwrap(),
            json_value(&donor_a).unwrap()
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.donor_x)).unwrap(),
            json_value(&donor_x).unwrap()
        );
        assert_eq!(row_count(&db, "operation_changes", operation_id), 3);

        drop(db);
        let reopened = Database::new(path).unwrap();
        reopened
            .get()
            .unwrap()
            .execute(
                "UPDATE segments SET target='donor changed', target_present=1, edit_revision=edit_revision+1 WHERE id=?",
                [fixture.donor_x.to_string()],
            )
            .unwrap();
        let undo_id = OperationId(Uuid::new_v4());
        let undo = applied(
            undo_segment_batch(
                &reopened,
                &UndoSegmentBatchRequest {
                    operation_id: undo_id,
                    actor_id: actor("desktop:local"),
                    project_id: fixture.base.project,
                    original_operation_id: operation_id,
                },
            )
            .unwrap(),
        );
        assert_eq!(undo.changes.len(), 3);
        for (expected, id) in before.iter().zip([
            fixture.base.target_b,
            fixture.base.target_c,
            fixture.target_y,
        ]) {
            let restored = snapshot(&reopened, id);
            assert_eq!(
                json_value(&SegmentSnapshot {
                    revision: expected.revision,
                    modified_by: expected.modified_by.clone(),
                    ..restored.clone()
                })
                .unwrap(),
                json_value(expected).unwrap()
            );
            assert!(restored.revision.0 > expected.revision.0);
        }
        let recovery = discover_batch_recovery(
            &reopened,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert!(matches!(
            recovery.latest_propagation.unwrap().undo_state,
            RecoveredUndoState::Undone { undo_operation_id } if undo_operation_id == undo_id
        ));
    }

    #[test]
    fn grid_preflights_later_group_conflicts_and_raw_donor_source() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let request = grid_request(&fixture, OperationId(Uuid::new_v4()));
        let before_b = snapshot(&db, fixture.base.target_b);
        let before_y = snapshot(&db, fixture.target_y);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET edit_revision=4 WHERE id=?",
                [fixture.target_y.to_string()],
            )
            .unwrap();
        match apply_grid_propagation_batch(&db, &request).unwrap() {
            ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.target_y]),
            other => panic!("expected conflict, got {other:?}"),
        }
        assert_eq!(
            json_value(&snapshot(&db, fixture.base.target_b)).unwrap(),
            json_value(&before_b).unwrap()
        );
        assert_eq!(snapshot(&db, fixture.target_y).target, before_y.target);

        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET edit_revision=3 WHERE id=?",
                [fixture.donor_x.to_string()],
            )
            .unwrap();
        match apply_grid_propagation_batch(
            &db,
            &grid_request(&fixture, OperationId(Uuid::new_v4())),
        )
        .unwrap()
        {
            ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.donor_x]),
            other => panic!("expected donor conflict, got {other:?}"),
        }
        assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
        assert!(snapshot(&db, fixture.target_y).target.is_empty());

        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET source='Repeated source changed' WHERE id=?",
                [fixture.base.donor.to_string()],
            )
            .unwrap();
        let operation_id = OperationId(Uuid::new_v4());
        assert_rejected(
            apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap(),
            "donor_source_changed",
        );
        assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
        assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
        assert!(snapshot(&db, fixture.target_y).target.is_empty());
    }

    #[test]
    fn grid_rejects_duplicate_cross_role_lock_nonempty_and_scope_inputs() {
        let cases: Vec<(
            &str,
            Box<dyn Fn(&mut GridPropagationRequest, &GridFixture, &Database)>,
        )> = vec![
            (
                "empty_grid",
                Box::new(|request, _, _| request.groups.clear()),
            ),
            (
                "empty_group",
                Box::new(|request, _, _| request.groups[0].targets.clear()),
            ),
            (
                "duplicate_donor",
                Box::new(|request, _, _| {
                    request.groups[1].donor_segment_id = request.groups[0].donor_segment_id
                }),
            ),
            (
                "duplicate_source_group",
                Box::new(|request, _, _| {
                    request.groups[1].donor_expected_source = " repeated SOURCE ".to_string()
                }),
            ),
            (
                "duplicate_target",
                Box::new(|request, _, _| {
                    request.groups[1].targets[0].segment_id =
                        request.groups[0].targets[0].segment_id
                }),
            ),
            (
                "donor_is_target",
                Box::new(|request, fixture, _| {
                    request.groups[1].targets[0].segment_id = fixture.base.donor
                }),
            ),
            (
                "donor_locked",
                Box::new(|_, fixture, db| {
                    db.get()
                        .unwrap()
                        .execute(
                            "UPDATE segments SET locked=1 WHERE id=?",
                            [fixture.donor_x.to_string()],
                        )
                        .unwrap();
                }),
            ),
            (
                "segment_locked",
                Box::new(|_, fixture, db| {
                    db.get()
                        .unwrap()
                        .execute(
                            "UPDATE segments SET locked=1 WHERE id=?",
                            [fixture.target_y.to_string()],
                        )
                        .unwrap();
                }),
            ),
            (
                "target_not_empty",
                Box::new(|_, fixture, db| {
                    db.get()
                        .unwrap()
                        .execute(
                            "UPDATE segments SET target='late', target_present=1 WHERE id=?",
                            [fixture.target_y.to_string()],
                        )
                        .unwrap();
                }),
            ),
            (
                "target_scope_mismatch",
                Box::new(|request, _, _| request.groups[1].targets[0].file_id = Uuid::new_v4()),
            ),
        ];
        for (code, mutate) in cases {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let operation_id = OperationId(Uuid::new_v4());
            let mut request = grid_request(&fixture, operation_id);
            mutate(&mut request, &fixture, &db);
            assert_rejected(apply_grid_propagation_batch(&db, &request).unwrap(), code);
            assert_eq!(
                row_count(&db, "operation_changes", operation_id),
                0,
                "{code}"
            );
            assert!(
                snapshot(&db, fixture.base.target_b).target.is_empty(),
                "{code}"
            );
            if code != "target_not_empty" {
                assert!(snapshot(&db, fixture.target_y).target.is_empty(), "{code}");
            }
        }
    }

    #[test]
    fn grid_schema_one_normalization_preserves_unicode_mismatch_boundaries() {
        for (donor_source, target_source) in [("Straße", "STRASSE"), ("é", "e\u{301}")] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            db.get()
                .unwrap()
                .execute(
                    "UPDATE segments SET source=? WHERE id=?",
                    params![donor_source, fixture.base.donor.to_string()],
                )
                .unwrap();
            db.get()
                .unwrap()
                .execute(
                    "UPDATE segments SET source=? WHERE id=?",
                    params![target_source, fixture.base.target_b.to_string()],
                )
                .unwrap();
            let operation_id = OperationId(Uuid::new_v4());
            let mut request = grid_request(&fixture, operation_id);
            request.groups[0].donor_expected_source = donor_source.to_string();
            assert_rejected(
                apply_grid_propagation_batch(&db, &request).unwrap(),
                "source_mismatch",
            );
            assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
            assert!(snapshot(&db, fixture.target_y).target.is_empty());
            assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
        }
    }

    #[test]
    fn grid_rejects_forged_file_parent_identity_without_writes() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let other_project = Uuid::new_v4();
        let forged_file = Uuid::new_v4();
        let before_y = snapshot(&db, fixture.target_y);
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Other','en','fr','.','{}')",
            [other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'forged.xlf','xliff','forged.xlf')",
            params![forged_file.to_string(), other_project.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE segments SET file_id=? WHERE id=?",
            params![forged_file.to_string(), fixture.target_y.to_string()],
        )
        .unwrap();
        drop(conn);

        let operation_id = OperationId(Uuid::new_v4());
        let mut request = grid_request(&fixture, operation_id);
        request.groups[1].targets[0].file_id = forged_file;
        assert_rejected(
            apply_grid_propagation_batch(&db, &request).unwrap(),
            "target_scope_mismatch",
        );
        assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
        assert_eq!(
            json_value(&snapshot(&db, fixture.target_y)).unwrap(),
            json_value(&before_y).unwrap()
        );
        assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
    }

    #[test]
    fn completion_failure_rolls_back_grid_and_leaves_exact_pending_dispatch() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&fixture, operation_id);
        db.get().unwrap().execute_batch(
            "CREATE TRIGGER fail_dispatch_completion BEFORE UPDATE OF state ON operation_dispatches
             WHEN OLD.operation_id = NEW.operation_id BEGIN SELECT RAISE(ABORT, 'completion failure'); END;",
        ).unwrap();
        assert!(apply_grid_propagation_batch(&db, &request).is_err());
        assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
        assert!(snapshot(&db, fixture.base.target_c).target.is_empty());
        assert!(snapshot(&db, fixture.target_y).target.is_empty());
        assert_eq!(operation_count(&db, operation_id), 0);
        assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
        let dispatch = OperationRepository::new(&db.get().unwrap())
            .find_dispatch(operation_id)
            .unwrap()
            .unwrap();
        assert_eq!(dispatch.state, "pending");
        assert!(dispatch.completed_at.is_none());
    }

    #[test]
    fn discovery_resume_and_ack_use_exact_durable_identity() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("grid-recovery.db");
        let db = Database::new(path.clone()).unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&fixture, operation_id);
        let canonical = CanonicalGridRequest {
            request_schema: GRID_REQUEST_SCHEMA,
            kind: GRID_OPERATION_KIND.to_string(),
            actor_id: request.actor_id.clone(),
            project_id: request.project_id,
            scope_file_id: request.scope_file_id,
            groups: request.groups.clone(),
        };
        let operation = operation_envelope(
            operation_id,
            request.actor_id.clone(),
            GRID_OPERATION_KIND,
            GRID_REQUEST_SCHEMA,
            serde_json::to_string(&canonical).unwrap(),
        );
        assert!(matches!(
            stage_operation(
                &db,
                request.project_id,
                &operation,
                &CanonicalKnownRequest::Grid(canonical)
            )
            .unwrap(),
            StageResult::Pending
        ));
        drop(db);
        let reopened = Database::new(path.clone()).unwrap();
        let scope = DiscoverBatchRecoveryRequest {
            project_id: fixture.base.project,
            actor_id: actor("desktop:local"),
        };
        let pending = discover_batch_recovery(&reopened, &scope).unwrap();
        assert!(
            matches!(pending.unacknowledged.as_slice(), [RecoverableBatchOperation::Pending { operation_id: id, .. }] if *id == operation_id)
        );

        let first = resume_batch_operation(
            &reopened,
            &ResumeBatchOperationRequest {
                operation_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        drop(reopened);
        let after_lost_response = Database::new(path).unwrap();
        let completed = discover_batch_recovery(&after_lost_response, &scope).unwrap();
        assert!(
            matches!(completed.unacknowledged.as_slice(), [RecoverableBatchOperation::Completed { operation_id: id, outcome, .. }] if *id == operation_id && json_value(outcome).unwrap() == json_value(&first).unwrap())
        );
        let ack_request = AcknowledgeBatchOperationRequest {
            operation_id,
            project_id: fixture.base.project,
            actor_id: actor("desktop:local"),
        };
        let first_ack = acknowledge_batch_operation(&after_lost_response, &ack_request).unwrap();
        let second_ack = acknowledge_batch_operation(&after_lost_response, &ack_request).unwrap();
        assert_eq!(first_ack.acknowledged_at, second_ack.acknowledged_at);
        assert!(discover_batch_recovery(&after_lost_response, &scope)
            .unwrap()
            .unacknowledged
            .is_empty());
    }

    #[test]
    fn grid_reorder_changes_canonical_identity_and_target_edit_blocks_whole_undo() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&fixture, operation_id);
        applied(apply_grid_propagation_batch(&db, &request).unwrap());
        let mut reordered = request.clone();
        reordered.groups.reverse();
        assert_rejected(
            apply_grid_propagation_batch(&db, &reordered).unwrap(),
            "operation_id_reused",
        );
        let mut target_reordered = request.clone();
        target_reordered.groups[0].targets.reverse();
        assert_rejected(
            apply_grid_propagation_batch(&db, &target_reordered).unwrap(),
            "operation_id_reused",
        );

        let b_after = snapshot(&db, fixture.base.target_b);
        let y_after = snapshot(&db, fixture.target_y);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target='later', target_present=1, edit_revision=edit_revision+1 WHERE id=?",
                [fixture.target_y.to_string()],
            )
            .unwrap();
        let outcome = undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:local"),
                project_id: fixture.base.project,
                original_operation_id: operation_id,
            },
        )
        .unwrap();
        assert!(
            matches!(outcome, ApplyOutcome::Conflict { ref entity_ids } if entity_ids == &vec![fixture.target_y])
        );
        assert_eq!(
            json_value(&snapshot(&db, fixture.base.target_b)).unwrap(),
            json_value(&b_after).unwrap()
        );
        assert_ne!(
            json_value(&snapshot(&db, fixture.target_y)).unwrap(),
            json_value(&y_after).unwrap()
        );
    }

    #[test]
    fn grid_history_failure_and_zero_row_completion_leave_no_prefix() {
        for trigger in [
            "CREATE TRIGGER fail_grid_history BEFORE INSERT ON operation_changes
             WHEN NEW.ordinal=2 BEGIN SELECT RAISE(ABORT, 'history failure'); END;",
            "CREATE TRIGGER remove_pending_before_completion BEFORE UPDATE OF state ON operation_dispatches
             WHEN OLD.state='pending' BEGIN DELETE FROM operation_dispatches WHERE operation_id=OLD.operation_id; END;",
            "CREATE TRIGGER remove_terminal_before_completion AFTER INSERT ON operations
             BEGIN DELETE FROM operations WHERE id=NEW.id; END;",
        ] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let operation_id = OperationId(Uuid::new_v4());
            db.get().unwrap().execute_batch(trigger).unwrap();
            assert!(apply_grid_propagation_batch(
                &db,
                &grid_request(&fixture, operation_id)
            )
            .is_err());
            assert!(snapshot(&db, fixture.base.target_b).target.is_empty());
            assert!(snapshot(&db, fixture.base.target_c).target.is_empty());
            assert!(snapshot(&db, fixture.target_y).target.is_empty());
            assert_eq!(operation_count(&db, operation_id), 0);
            assert_eq!(row_count(&db, "operation_changes", operation_id), 0);
            assert_eq!(
                OperationRepository::new(&db.get().unwrap())
                    .find_dispatch(operation_id)
                    .unwrap()
                    .unwrap()
                    .state,
                "pending"
            );
        }
    }

    #[test]
    fn terminal_outcomes_complete_dispatch_and_pending_ack_is_denied() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let applied_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&fixture, applied_id)).unwrap());

        let rejected_id = OperationId(Uuid::new_v4());
        let mut rejected_request = grid_request(&fixture, rejected_id);
        rejected_request.groups.clear();
        assert_rejected(
            apply_grid_propagation_batch(&db, &rejected_request).unwrap(),
            "empty_grid",
        );

        let conflict_id = OperationId(Uuid::new_v4());
        let mut conflict_request = grid_request(&fixture, conflict_id);
        conflict_request.groups[0].targets[0].expected_revision = RevisionToken(999);
        assert!(matches!(
            apply_grid_propagation_batch(&db, &conflict_request).unwrap(),
            ApplyOutcome::Conflict { .. }
        ));

        let pending_id = OperationId(Uuid::new_v4());
        let pending_request = grid_request(&fixture, pending_id);
        let canonical = CanonicalGridRequest {
            request_schema: GRID_REQUEST_SCHEMA,
            kind: GRID_OPERATION_KIND.to_string(),
            actor_id: pending_request.actor_id.clone(),
            project_id: pending_request.project_id,
            scope_file_id: pending_request.scope_file_id,
            groups: pending_request.groups.clone(),
        };
        let operation = operation_envelope(
            pending_id,
            pending_request.actor_id.clone(),
            GRID_OPERATION_KIND,
            GRID_REQUEST_SCHEMA,
            serde_json::to_string(&canonical).unwrap(),
        );
        stage_operation(
            &db,
            pending_request.project_id,
            &operation,
            &CanonicalKnownRequest::Grid(canonical),
        )
        .unwrap();

        let conn = db.get().unwrap();
        let repo = OperationRepository::new(&conn);
        assert_eq!(
            repo.find_dispatch(applied_id).unwrap().unwrap().state,
            "completed"
        );
        assert_eq!(
            repo.find_dispatch(rejected_id).unwrap().unwrap().state,
            "completed"
        );
        assert_eq!(
            repo.find_dispatch(conflict_id).unwrap().unwrap().state,
            "completed"
        );
        assert_eq!(
            repo.find_dispatch(pending_id).unwrap().unwrap().state,
            "pending"
        );
        drop(conn);
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id: pending_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
    }

    #[test]
    fn explicit_legacy_marker_allows_exact_replay_and_undo_but_not_ack() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&fixture, operation_id);
        let first = apply_grid_propagation_batch(&db, &request).unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "DELETE FROM operation_dispatches WHERE operation_id=?",
            [operation_id.0.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operation_dispatch_legacy(operation_id) VALUES(?)",
            [operation_id.0.to_string()],
        )
        .unwrap();
        drop(conn);
        let replay = apply_grid_propagation_batch(&db, &request).unwrap();
        assert_eq!(json_value(&replay).unwrap(), json_value(&first).unwrap());
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        let discovered = discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert!(discovered.unacknowledged.is_empty());
        assert_eq!(
            discovered.latest_propagation.unwrap().operation_id,
            operation_id
        );
        applied(
            undo_segment_batch(
                &db,
                &UndoSegmentBatchRequest {
                    operation_id: OperationId(Uuid::new_v4()),
                    actor_id: actor("desktop:local"),
                    project_id: fixture.base.project,
                    original_operation_id: operation_id,
                },
            )
            .unwrap(),
        );
    }

    #[test]
    fn unknown_dispatch_is_visible_but_never_resumed_or_acknowledged() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let completed_id = OperationId(Uuid::new_v4());
        let json = r#"{"project_id":"opaque"}"#;
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO operation_dispatches
                 (operation_id,project_id,kind,actor_id,request_schema,request_sha256,
                  request_json,state,created_at,completed_at,acknowledged_at)
                 VALUES (?,?,?,?,?,?,?,?,?,NULL,NULL)",
                params![
                    operation_id.0.to_string(),
                    fixture.base.project.to_string(),
                    "future_batch_kind",
                    "desktop:local",
                    7,
                    sha256(json),
                    json,
                    "pending",
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        let future_hash = sha256(json);
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO operation_dispatches
             (operation_id,project_id,kind,actor_id,request_schema,request_sha256,
              request_json,state,created_at,completed_at,acknowledged_at)
             VALUES (?,?,?,?,?,?,?,'completed',?,?,NULL)",
            params![
                completed_id.0.to_string(),
                fixture.base.project.to_string(),
                // Schema 2 became a supported grid pair in L02-07; 3 is the
                // smallest schema this build does not know.
                GRID_OPERATION_KIND,
                "desktop:local",
                3,
                future_hash,
                json,
                now,
                now,
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operations
             (id,kind,actor_id,request_schema,request_sha256,request_json,outcome_json,
              created_at,committed_at) VALUES (?,?,?,?,?,?,?,?,?)",
            params![
                completed_id.0.to_string(),
                GRID_OPERATION_KIND,
                "desktop:local",
                3,
                future_hash,
                json,
                r#"{"future":true}"#,
                now,
                now,
            ],
        )
        .unwrap();
        drop(conn);
        let discovered = discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert_eq!(discovered.unacknowledged.len(), 2);
        assert!(discovered.unacknowledged.iter().any(|record| matches!(
            record,
            RecoverableBatchOperation::Unsupported {
                operation_id: id,
                kind,
                request_schema: 7
            } if *id == operation_id && kind == "future_batch_kind"
        )));
        assert!(discovered.unacknowledged.iter().any(|record| matches!(
            record,
            RecoverableBatchOperation::Unsupported {
                operation_id: id,
                kind,
                request_schema: 3
            } if *id == completed_id && kind == GRID_OPERATION_KIND
        )));
        let replay = ResumeBatchOperationRequest {
            operation_id,
            project_id: fixture.base.project,
            actor_id: actor("desktop:local"),
        };
        assert!(resume_batch_operation(&db, &replay).is_err());
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        assert!(resume_batch_operation(
            &db,
            &ResumeBatchOperationRequest {
                operation_id: completed_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id: completed_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        assert_eq!(operation_count(&db, operation_id), 0);
    }

    #[test]
    fn acknowledgement_rejects_corrupt_terminal_receipt_history_and_dispatch() {
        for mutation in ["receipt", "history", "dispatch"] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let operation_id = OperationId(Uuid::new_v4());
            applied(
                apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap(),
            );
            match mutation {
                "receipt" => rewrite_outcome(&db, operation_id, |value| {
                    value["applied"]["value"]["changes"][0]["after"]["target"] =
                        serde_json::json!("corrupt");
                }),
                "history" => {
                    db.get()
                        .unwrap()
                        .execute(
                            "DELETE FROM operation_changes WHERE operation_id=? AND ordinal=1",
                            [operation_id.0.to_string()],
                        )
                        .unwrap();
                }
                "dispatch" => {
                    db.get()
                        .unwrap()
                        .execute(
                            "UPDATE operation_dispatches SET request_sha256='corrupt' WHERE operation_id=?",
                            [operation_id.0.to_string()],
                        )
                        .unwrap();
                }
                _ => unreachable!(),
            }
            assert!(
                acknowledge_batch_operation(
                    &db,
                    &AcknowledgeBatchOperationRequest {
                        operation_id,
                        project_id: fixture.base.project,
                        actor_id: actor("desktop:local"),
                    },
                )
                .is_err(),
                "{mutation}"
            );
            let acknowledged: Option<String> = db
                .get()
                .unwrap()
                .query_row(
                    "SELECT acknowledged_at FROM operation_dispatches WHERE operation_id=?",
                    [operation_id.0.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(acknowledged.is_none(), "{mutation}");
        }
    }

    #[test]
    fn post_v9_missing_dispatch_fails_replay_discovery_ack_and_undo() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&fixture, operation_id);
        applied(apply_grid_propagation_batch(&db, &request).unwrap());
        let propagated = snapshot(&db, fixture.base.target_b);
        db.get()
            .unwrap()
            .execute(
                "DELETE FROM operation_dispatches WHERE operation_id=?",
                [operation_id.0.to_string()],
            )
            .unwrap();

        assert!(apply_grid_propagation_batch(&db, &request).is_err());
        let scope = DiscoverBatchRecoveryRequest {
            project_id: fixture.base.project,
            actor_id: actor("desktop:local"),
        };
        assert!(discover_batch_recovery(&db, &scope).is_err());
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        assert!(undo_segment_batch(
            &db,
            &UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:local"),
                project_id: fixture.base.project,
                original_operation_id: operation_id,
            }
        )
        .is_err());
        assert_eq!(
            json_value(&snapshot(&db, fixture.base.target_b)).unwrap(),
            json_value(&propagated).unwrap()
        );
    }

    #[test]
    fn project_wide_grid_undo_binds_each_target_to_its_original_file() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap());
        let b_after = snapshot(&db, fixture.base.target_b);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET file_id=? WHERE id=?",
                params![
                    fixture.other_file.to_string(),
                    fixture.base.target_b.to_string()
                ],
            )
            .unwrap();

        assert_rejected(
            undo_segment_batch(
                &db,
                &UndoSegmentBatchRequest {
                    operation_id: OperationId(Uuid::new_v4()),
                    actor_id: actor("desktop:local"),
                    project_id: fixture.base.project,
                    original_operation_id: operation_id,
                },
            )
            .unwrap(),
            "target_scope_mismatch",
        );
        assert_eq!(snapshot(&db, fixture.base.target_b).target, b_after.target);
        let latest = discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap()
        .latest_propagation
        .unwrap();
        assert!(matches!(
            latest.undo_state,
            RecoveredUndoState::Conflicted { entity_ids }
                if entity_ids == vec![fixture.base.target_b]
        ));
    }

    #[test]
    fn corrupt_conflict_cannot_become_an_empty_applied_undo() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let original_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&fixture, original_id)).unwrap());
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target='later', target_present=1, edit_revision=edit_revision+1 WHERE id=?",
                [fixture.target_y.to_string()],
            )
            .unwrap();
        let undo_id = OperationId(Uuid::new_v4());
        assert!(matches!(
            undo_segment_batch(
                &db,
                &UndoSegmentBatchRequest {
                    operation_id: undo_id,
                    actor_id: actor("desktop:local"),
                    project_id: fixture.base.project,
                    original_operation_id: original_id,
                }
            )
            .unwrap(),
            ApplyOutcome::Conflict { .. }
        ));
        rewrite_outcome(&db, undo_id, |value| {
            *value = serde_json::json!({
                "applied": {
                    "operation_id": undo_id,
                    "value": { "changes": [] }
                }
            });
        });
        assert!(acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id: undo_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
        assert!(discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
    }

    #[test]
    fn rejected_missing_original_replays_after_that_id_is_later_created() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let later_original_id = OperationId(Uuid::new_v4());
        let undo_id = OperationId(Uuid::new_v4());
        let undo_request = UndoSegmentBatchRequest {
            operation_id: undo_id,
            actor_id: actor("desktop:local"),
            project_id: fixture.base.project,
            original_operation_id: later_original_id,
        };
        let first = undo_segment_batch(&db, &undo_request).unwrap();
        assert_rejected(first.clone(), "original_not_found");

        applied(
            apply_grid_propagation_batch(&db, &grid_request(&fixture, later_original_id)).unwrap(),
        );
        let replay = undo_segment_batch(&db, &undo_request).unwrap();
        assert_eq!(json_value(&replay).unwrap(), json_value(&first).unwrap());
        acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id: undo_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        let recovery = discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert!(matches!(
            recovery.latest_propagation.unwrap().undo_state,
            RecoveredUndoState::Ready
        ));
    }

    #[test]
    fn rejected_project_mismatch_replays_after_original_project_deletion() {
        let db = Database::in_memory().unwrap();
        let original = seed_grid(&db);
        let original_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&original, original_id)).unwrap());
        let retained = seed_grid(&db);
        let undo_id = OperationId(Uuid::new_v4());
        let undo_request = UndoSegmentBatchRequest {
            operation_id: undo_id,
            actor_id: actor("desktop:local"),
            project_id: retained.base.project,
            original_operation_id: original_id,
        };
        let first = undo_segment_batch(&db, &undo_request).unwrap();
        assert_rejected(first.clone(), "original_project_mismatch");
        ProjectRepository::new(&db)
            .delete_project(&original.base.project)
            .unwrap();

        let replay = undo_segment_batch(&db, &undo_request).unwrap();
        assert_eq!(json_value(&replay).unwrap(), json_value(&first).unwrap());
        acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id: undo_id,
                project_id: retained.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert!(discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: retained.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_ok());
    }

    /// Contract M1 (root ruling, L14-04): `delete_project` retains the
    /// terminal operation and its change rows, and records a
    /// `project_deleted` provenance decision that keeps the dispatchless
    /// batch operation admissible at the next open.
    #[test]
    fn project_delete_retains_dispatched_operations_with_provenance_and_preserves_other_and_legacy_history() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("project-delete-ledger.db");
        let db = Database::new(path.clone()).unwrap();
        let removed = seed_grid(&db);
        let terminal_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&removed, terminal_id)).unwrap());

        let pending_id = OperationId(Uuid::new_v4());
        let pending_request = grid_request(&removed, pending_id);
        let pending_canonical = CanonicalGridRequest {
            request_schema: GRID_REQUEST_SCHEMA,
            kind: GRID_OPERATION_KIND.to_string(),
            actor_id: pending_request.actor_id.clone(),
            project_id: pending_request.project_id,
            scope_file_id: pending_request.scope_file_id,
            groups: pending_request.groups.clone(),
        };
        let pending_operation = operation_envelope(
            pending_id,
            pending_request.actor_id,
            GRID_OPERATION_KIND,
            GRID_REQUEST_SCHEMA,
            serde_json::to_string(&pending_canonical).unwrap(),
        );
        stage_operation(
            &db,
            removed.base.project,
            &pending_operation,
            &CanonicalKnownRequest::Grid(pending_canonical),
        )
        .unwrap();

        let legacy_id = OperationId(Uuid::new_v4());
        let legacy_request = grid_request(&removed, legacy_id);
        assert!(matches!(
            apply_grid_propagation_batch(&db, &legacy_request).unwrap(),
            ApplyOutcome::Conflict { .. }
        ));
        let conn = db.get().unwrap();
        conn.execute(
            "DELETE FROM operation_dispatches WHERE operation_id=?",
            [legacy_id.0.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operation_dispatch_legacy(operation_id) VALUES(?)",
            [legacy_id.0.to_string()],
        )
        .unwrap();
        drop(conn);

        let retained = seed_grid(&db);
        let retained_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&retained, retained_id)).unwrap());
        ProjectRepository::new(&db)
            .delete_project(&removed.base.project)
            .unwrap();
        drop(db);

        let reopened = Database::new(path).unwrap();
        assert_eq!(operation_count(&reopened, terminal_id), 1);
        assert!(row_count(&reopened, "operation_changes", terminal_id) > 0);
        let decisions: Vec<(i64, String)> = reopened
            .get()
            .unwrap()
            .prepare(
                "SELECT decision_sequence, classification FROM operation_project_provenance
                 WHERE operation_id = ? ORDER BY decision_sequence",
            )
            .unwrap()
            .query_map([terminal_id.0.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // The trail: the service's own `project` decision at first durable
        // record (L00-02, item 4), superseded by `delete_project`'s
        // `project_deleted` for the same project.
        assert_eq!(
            decisions,
            vec![
                (
                    0,
                    format!(
                        "{{\"kind\":\"project\",\"project_id\":\"{}\"}}",
                        removed.base.project
                    )
                ),
                (
                    1,
                    format!(
                        "{{\"kind\":\"project_deleted\",\"project_id\":\"{}\"}}",
                        removed.base.project
                    )
                ),
            ]
        );
        assert!(OperationRepository::new(&reopened.get().unwrap())
            .find_dispatch(terminal_id)
            .unwrap()
            .is_none());
        assert!(OperationRepository::new(&reopened.get().unwrap())
            .find_dispatch(pending_id)
            .unwrap()
            .is_none());
        assert_eq!(operation_count(&reopened, legacy_id), 1);
        assert!(OperationRepository::new(&reopened.get().unwrap())
            .is_legacy_operation(legacy_id)
            .unwrap());
        assert_eq!(operation_count(&reopened, retained_id), 1);
        let recovery = discover_batch_recovery(
            &reopened,
            &DiscoverBatchRecoveryRequest {
                project_id: retained.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert_eq!(
            recovery.latest_propagation.unwrap().operation_id,
            retained_id
        );
    }

    #[test]
    fn discovery_isolates_other_actor_and_project_history() {
        let db = Database::in_memory().unwrap();
        let local = seed_grid(&db);
        let local_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&local, local_id)).unwrap());

        let other_project = seed_grid(&db);
        let other_project_id = OperationId(Uuid::new_v4());
        applied(
            apply_grid_propagation_batch(&db, &grid_request(&other_project, other_project_id))
                .unwrap(),
        );
        let malformed = "same actor, other project corruption";
        let malformed_hash = sha256(malformed);
        let conn = db.get().unwrap();
        conn.execute(
            "UPDATE operations SET request_json=?, request_sha256=? WHERE id=?",
            params![malformed, malformed_hash, other_project_id.0.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE operation_dispatches SET request_json=?, request_sha256=? WHERE operation_id=?",
            params![malformed, malformed_hash, other_project_id.0.to_string()],
        )
        .unwrap();
        drop(conn);

        let foreign = seed_grid(&db);
        let foreign_id = OperationId(Uuid::new_v4());
        let mut foreign_request = grid_request(&foreign, foreign_id);
        foreign_request.actor_id = actor("desktop:foreign");
        applied(apply_grid_propagation_batch(&db, &foreign_request).unwrap());
        db.get()
            .unwrap()
            .execute(
                "UPDATE operations SET request_json='not json' WHERE id=?",
                [foreign_id.0.to_string()],
            )
            .unwrap();

        let recovery = discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: local.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        assert_eq!(recovery.latest_propagation.unwrap().operation_id, local_id);
        assert!(recovery.unacknowledged.iter().all(|record| match record {
            RecoverableBatchOperation::Pending { operation_id, .. }
            | RecoverableBatchOperation::Completed { operation_id, .. }
            | RecoverableBatchOperation::Unsupported { operation_id, .. } => {
                *operation_id != foreign_id && *operation_id != other_project_id
            }
        }));
    }

    #[test]
    fn discovery_rejects_dispatch_project_tampering_of_an_owned_operation() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap());
        let other = seed_grid(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE operation_dispatches SET project_id=? WHERE operation_id=?",
                params![other.base.project.to_string(), operation_id.0.to_string()],
            )
            .unwrap();
        assert!(discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
    }

    #[test]
    fn acknowledged_owned_operation_cannot_be_hidden_by_single_column_tampering() {
        for field in [
            "operation_actor",
            "operation_kind",
            "operation_schema",
            "dispatch_actor",
            "dispatch_project",
            "dispatch_kind",
            "dispatch_schema",
        ] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let other = seed_grid(&db);
            let operation_id = OperationId(Uuid::new_v4());
            applied(
                apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap(),
            );
            acknowledge_batch_operation(
                &db,
                &AcknowledgeBatchOperationRequest {
                    operation_id,
                    project_id: fixture.base.project,
                    actor_id: actor("desktop:local"),
                },
            )
            .unwrap();
            let conn = db.get().unwrap();
            match field {
                "operation_actor" => conn.execute(
                    "UPDATE operations SET actor_id='desktop:foreign' WHERE id=?",
                    [operation_id.0.to_string()],
                ),
                "operation_kind" => conn.execute(
                    "UPDATE operations SET kind='future_batch_kind' WHERE id=?",
                    [operation_id.0.to_string()],
                ),
                "operation_schema" => conn.execute(
                    "UPDATE operations SET request_schema=2 WHERE id=?",
                    [operation_id.0.to_string()],
                ),
                "dispatch_actor" => conn.execute(
                    "UPDATE operation_dispatches SET actor_id='desktop:foreign' WHERE operation_id=?",
                    [operation_id.0.to_string()],
                ),
                "dispatch_project" => conn.execute(
                    "UPDATE operation_dispatches SET project_id=? WHERE operation_id=?",
                    params![other.base.project.to_string(), operation_id.0.to_string()],
                ),
                "dispatch_kind" => conn.execute(
                    "UPDATE operation_dispatches SET kind='future_batch_kind' WHERE operation_id=?",
                    [operation_id.0.to_string()],
                ),
                "dispatch_schema" => conn.execute(
                    "UPDATE operation_dispatches SET request_schema=2 WHERE operation_id=?",
                    [operation_id.0.to_string()],
                ),
                _ => unreachable!(),
            }
            .unwrap();
            drop(conn);
            assert!(
                discover_batch_recovery(
                    &db,
                    &DiscoverBatchRecoveryRequest {
                        project_id: fixture.base.project,
                        actor_id: actor("desktop:local"),
                    },
                )
                .is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn acknowledged_completed_dispatch_with_missing_terminal_fails_discovery() {
        let db = Database::in_memory().unwrap();
        let fixture = seed_grid(&db);
        let operation_id = OperationId(Uuid::new_v4());
        applied(apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id)).unwrap());
        acknowledge_batch_operation(
            &db,
            &AcknowledgeBatchOperationRequest {
                operation_id,
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            },
        )
        .unwrap();
        db.get()
            .unwrap()
            .execute(
                "DELETE FROM operations WHERE id=?",
                [operation_id.0.to_string()],
            )
            .unwrap();
        assert!(discover_batch_recovery(
            &db,
            &DiscoverBatchRecoveryRequest {
                project_id: fixture.base.project,
                actor_id: actor("desktop:local"),
            }
        )
        .is_err());
    }

    #[test]
    fn foreign_project_metadata_corruption_does_not_block_scoped_discovery() {
        for field in [
            "operation_actor",
            "operation_kind",
            "operation_schema",
            "dispatch_actor",
            "dispatch_kind",
            "dispatch_schema",
        ] {
            let db = Database::in_memory().unwrap();
            let local = seed_grid(&db);
            let local_id = OperationId(Uuid::new_v4());
            applied(apply_grid_propagation_batch(&db, &grid_request(&local, local_id)).unwrap());
            let foreign = seed_grid(&db);
            let foreign_id = OperationId(Uuid::new_v4());
            applied(
                apply_grid_propagation_batch(&db, &grid_request(&foreign, foreign_id)).unwrap(),
            );
            let conn = db.get().unwrap();
            match field {
                "operation_actor" => conn.execute(
                    "UPDATE operations SET actor_id='desktop:foreign' WHERE id=?",
                    [foreign_id.0.to_string()],
                ),
                "operation_kind" => conn.execute(
                    "UPDATE operations SET kind='future_batch_kind' WHERE id=?",
                    [foreign_id.0.to_string()],
                ),
                "operation_schema" => conn.execute(
                    "UPDATE operations SET request_schema=2 WHERE id=?",
                    [foreign_id.0.to_string()],
                ),
                "dispatch_actor" => conn.execute(
                    "UPDATE operation_dispatches SET actor_id='desktop:foreign' WHERE operation_id=?",
                    [foreign_id.0.to_string()],
                ),
                "dispatch_kind" => conn.execute(
                    "UPDATE operation_dispatches SET kind='future_batch_kind' WHERE operation_id=?",
                    [foreign_id.0.to_string()],
                ),
                "dispatch_schema" => conn.execute(
                    "UPDATE operation_dispatches SET request_schema=2 WHERE operation_id=?",
                    [foreign_id.0.to_string()],
                ),
                _ => unreachable!(),
            }
            .unwrap();
            drop(conn);
            let recovery = discover_batch_recovery(
                &db,
                &DiscoverBatchRecoveryRequest {
                    project_id: local.base.project,
                    actor_id: actor("desktop:local"),
                },
            )
            .unwrap();
            assert_eq!(
                recovery.latest_propagation.unwrap().operation_id,
                local_id,
                "{field}"
            );
        }
    }

    #[test]
    fn new_v1_direct_grid_and_undo_reject_present_empty_without_staging() {
        for direct_role in ["donor", "target"] {
            let db = Database::in_memory().unwrap();
            let fixture = seed(&db);
            let unrepresentable = match direct_role {
                "donor" => fixture.donor,
                "target" => fixture.target_b,
                _ => unreachable!(),
            };
            forge_present_empty_without_revision(&db, unrepresentable);
            let before = tracked_tables(&db);
            let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));

            assert_rejected(
                apply_segment_batch(&db, &request).unwrap(),
                "legacy_state_unrepresentable",
            );
            assert_eq!(tracked_tables(&db), before, "{direct_role}");
            assert_eq!(operation_count(&db, request.operation_id), 0);
            assert_eq!(
                row_count(&db, "operation_dispatches", request.operation_id),
                0
            );
        }

        for grid_role in ["donor", "target"] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let unrepresentable = match grid_role {
                "donor" => fixture.donor_x,
                "target" => fixture.target_y,
                _ => unreachable!(),
            };
            forge_present_empty_without_revision(&db, unrepresentable);
            let before = tracked_tables(&db);
            let request = grid_request(&fixture, OperationId(Uuid::new_v4()));

            assert_rejected(
                apply_grid_propagation_batch(&db, &request).unwrap(),
                "legacy_state_unrepresentable",
            );
            assert_eq!(tracked_tables(&db), before, "{grid_role}");
            assert_eq!(operation_count(&db, request.operation_id), 0);
            assert_eq!(
                row_count(&db, "operation_dispatches", request.operation_id),
                0
            );
        }

        {
            let db = Database::in_memory().unwrap();
            let fixture = seed(&db);
            let original_operation_id = OperationId(Uuid::new_v4());
            applied(
                apply_segment_batch(&db, &propagation_request(&fixture, original_operation_id))
                    .unwrap(),
            );
            forge_present_empty_without_revision(&db, fixture.target_c);
            let before = tracked_tables(&db);
            let request = UndoSegmentBatchRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: actor("desktop:undo"),
                project_id: fixture.project,
                original_operation_id,
            };

            assert_rejected(
                undo_segment_batch(&db, &request).unwrap(),
                "legacy_state_unrepresentable",
            );
            assert_eq!(tracked_tables(&db), before);
            assert_eq!(operation_count(&db, request.operation_id), 0);
            assert_eq!(
                row_count(&db, "operation_dispatches", request.operation_id),
                0
            );
        }
    }

    #[test]
    fn completed_v1_retry_replays_exact_bytes_after_present_empty_live_edit() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        let first = apply_segment_batch(&db, &request).unwrap();
        let first_bytes = serde_json::to_string(&first).unwrap();
        let stored_before: String = db
            .get()
            .unwrap()
            .query_row(
                "SELECT outcome_json FROM operations WHERE id=?",
                [request.operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        update_v2_target_state(&db, fixture.target_b, true);
        let before_retry = tracked_tables(&db);

        let replay = apply_segment_batch(&db, &request).unwrap();

        assert_eq!(serde_json::to_string(&replay).unwrap(), first_bytes);
        assert_eq!(tracked_tables(&db), before_retry);
        let stored_after: String = db
            .get()
            .unwrap()
            .query_row(
                "SELECT outcome_json FROM operations WHERE id=?",
                [request.operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored_after, stored_before);
    }

    #[test]
    fn new_stale_v1_request_conflicts_before_present_empty_projection() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert_eq!(
            update_v2_target_state(&db, fixture.target_b, true),
            RevisionToken(8)
        );
        let before = segment_and_revision_tables(&db);

        let outcome = apply_segment_batch(&db, &request).unwrap();

        assert!(matches!(
            outcome,
            ApplyOutcome::Conflict { ref entity_ids }
                if entity_ids == &vec![fixture.target_b]
        ));
        assert_eq!(segment_and_revision_tables(&db), before);
        assert_eq!(operation_count(&db, request.operation_id), 1);
        assert_eq!(dispatch_state(&db, request.operation_id), "completed");
    }

    #[test]
    fn pending_v1_resume_after_v2_revision_advance_completes_as_conflict() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert!(matches!(
            stage_direct_request(&db, &request),
            StageResult::Pending
        ));
        assert_eq!(
            update_v2_target_state(&db, fixture.target_b, true),
            RevisionToken(8)
        );
        let before_resume = segment_and_revision_tables(&db);

        let outcome = resume_batch_operation(
            &db,
            &ResumeBatchOperationRequest {
                operation_id: request.operation_id,
                project_id: request.project_id,
                actor_id: request.actor_id.clone(),
            },
        )
        .unwrap();

        assert!(matches!(
            outcome,
            ApplyOutcome::Conflict { ref entity_ids }
                if entity_ids == &vec![fixture.target_b]
        ));
        assert_eq!(segment_and_revision_tables(&db), before_resume);
        assert_eq!(operation_count(&db, request.operation_id), 1);
        assert_eq!(dispatch_state(&db, request.operation_id), "completed");
    }

    #[test]
    fn pending_v1_same_revision_present_empty_fails_closed_and_remains_pending() {
        let db = Database::in_memory().unwrap();
        let fixture = seed(&db);
        let request = propagation_request(&fixture, OperationId(Uuid::new_v4()));
        assert!(matches!(
            stage_direct_request(&db, &request),
            StageResult::Pending
        ));
        forge_present_empty_without_revision(&db, fixture.target_b);
        let before_resume = tracked_tables(&db);

        let error = resume_batch_operation(
            &db,
            &ResumeBatchOperationRequest {
                operation_id: request.operation_id,
                project_id: request.project_id,
                actor_id: request.actor_id.clone(),
            },
        )
        .unwrap_err();

        assert!(format!("{error:?}").contains("legacy_state_unrepresentable"));
        assert_eq!(tracked_tables(&db), before_resume);
        assert_eq!(operation_count(&db, request.operation_id), 0);
        assert_eq!(dispatch_state(&db, request.operation_id), "pending");
    }

    #[test]
    fn pending_grid_checks_all_revisions_before_donor_or_target_projection() {
        for case in ["donor", "target"] {
            let db = Database::in_memory().unwrap();
            let fixture = seed_grid(&db);
            let request = grid_request(&fixture, OperationId(Uuid::new_v4()));
            assert!(matches!(
                stage_grid_request(&db, &request),
                StageResult::Pending
            ));
            let unrepresentable_segment = match case {
                "donor" => fixture.base.donor,
                "target" => fixture.base.target_b,
                _ => unreachable!(),
            };
            forge_present_empty_without_revision(&db, unrepresentable_segment);
            assert_eq!(
                update_v2_target_state(&db, fixture.target_y, false),
                RevisionToken(4),
                "{case}"
            );
            let before_resume = segment_and_revision_tables(&db);

            let outcome = resume_batch_operation(
                &db,
                &ResumeBatchOperationRequest {
                    operation_id: request.operation_id,
                    project_id: request.project_id,
                    actor_id: request.actor_id.clone(),
                },
            )
            .unwrap();

            assert!(
                matches!(outcome, ApplyOutcome::Conflict { ref entity_ids } if entity_ids == &vec![fixture.target_y]),
                "{case}"
            );
            assert_eq!(segment_and_revision_tables(&db), before_resume, "{case}");
            assert_eq!(operation_count(&db, request.operation_id), 1, "{case}");
            assert_eq!(
                dispatch_state(&db, request.operation_id),
                "completed",
                "{case}"
            );
        }
    }

    #[test]
    fn independent_connections_stage_one_exact_identity() {
        use std::sync::{Arc, Barrier};

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("concurrent-dispatch.db");
        let db = Database::new(path.clone()).unwrap();
        let fixture = seed_grid(&db);
        let request = grid_request(&fixture, OperationId(Uuid::new_v4()));
        drop(db);
        let barrier = Arc::new(Barrier::new(2));
        let mut workers = Vec::new();
        for _ in 0..2 {
            let path = path.clone();
            let request = request.clone();
            let barrier = Arc::clone(&barrier);
            workers.push(std::thread::spawn(move || {
                let db = Database::new(path).unwrap();
                let canonical = CanonicalGridRequest {
                    request_schema: GRID_REQUEST_SCHEMA,
                    kind: GRID_OPERATION_KIND.to_string(),
                    actor_id: request.actor_id.clone(),
                    project_id: request.project_id,
                    scope_file_id: request.scope_file_id,
                    groups: request.groups.clone(),
                };
                let operation = operation_envelope(
                    request.operation_id,
                    request.actor_id.clone(),
                    GRID_OPERATION_KIND,
                    GRID_REQUEST_SCHEMA,
                    serde_json::to_string(&canonical).unwrap(),
                );
                barrier.wait();
                stage_operation(
                    &db,
                    request.project_id,
                    &operation,
                    &CanonicalKnownRequest::Grid(canonical),
                )
                .unwrap()
            }));
        }
        assert!(workers
            .into_iter()
            .all(|worker| matches!(worker.join().unwrap(), StageResult::Pending)));
        let db = Database::new(path).unwrap();
        let count: i64 = db
            .get()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM operation_dispatches WHERE operation_id=?",
                [request.operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        let mut changed = request.clone();
        changed.groups.reverse();
        let canonical = CanonicalGridRequest {
            request_schema: GRID_REQUEST_SCHEMA,
            kind: GRID_OPERATION_KIND.to_string(),
            actor_id: changed.actor_id.clone(),
            project_id: changed.project_id,
            scope_file_id: changed.scope_file_id,
            groups: changed.groups.clone(),
        };
        let operation = operation_envelope(
            changed.operation_id,
            changed.actor_id.clone(),
            GRID_OPERATION_KIND,
            GRID_REQUEST_SCHEMA,
            serde_json::to_string(&canonical).unwrap(),
        );
        let StageResult::Terminal(outcome) = stage_operation(
            &db,
            changed.project_id,
            &operation,
            &CanonicalKnownRequest::Grid(canonical),
        )
        .unwrap() else {
            panic!("reused operation ID must resolve to a terminal rejection");
        };
        assert_rejected(outcome, "operation_id_reused");
    }
}

#[cfg(test)]
#[path = "batch_edit_v2_tests.rs"]
mod batch_edit_v2_tests;
