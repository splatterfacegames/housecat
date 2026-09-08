//! Durable request and receipt types for atomic segment batches.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{ActorId, ApplyOutcome, OperationId, RevisionToken, SegmentPatch, SegmentSnapshot};

/// Why a batch is being applied. The internally tagged shape is stable and
/// leaves room for later service-owned batch intents without accepting an
/// arbitrary string from callers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BatchEditIntent {
    Propagation {
        source_segment_id: Uuid,
        source_expected_revision: RevisionToken,
        /// `None` is project-wide; `Some(file)` confines donor and targets.
        scope_file_id: Option<Uuid>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSegmentPatch {
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSegmentEditRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub intent: BatchEditIntent,
    pub project_id: Uuid,
    /// Caller order is canonical and is preserved in the durable receipt.
    pub changes: Vec<BatchSegmentPatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoSegmentBatchRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub project_id: Uuid,
    pub original_operation_id: OperationId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentChangeReceipt {
    pub segment_id: Uuid,
    pub changed: bool,
    pub before: SegmentSnapshot,
    pub after: SegmentSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchEditReceipt {
    pub changes: Vec<SegmentChangeReceipt>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationTarget {
    pub file_id: Uuid,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationGroup {
    pub donor_file_id: Uuid,
    pub donor_segment_id: Uuid,
    pub donor_expected_revision: RevisionToken,
    pub donor_expected_source: String,
    pub targets: Vec<GridPropagationTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    /// Group order, then target order, is canonical receipt order.
    pub groups: Vec<GridPropagationGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoverBatchRecoveryRequest {
    pub project_id: Uuid,
    pub actor_id: ActorId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeBatchOperationRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub actor_id: ActorId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcknowledgeBatchOperationRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub actor_id: ActorId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchOperationAcknowledgement {
    pub operation_id: OperationId,
    pub acknowledged_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "request",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum RecoverableBatchRequest {
    Direct(BatchSegmentEditRequest),
    Grid(GridPropagationRequest),
    Undo(UndoSegmentBatchRequest),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecoverableBatchOperation {
    Pending {
        operation_id: OperationId,
        request: RecoverableBatchRequest,
    },
    Completed {
        operation_id: OperationId,
        request: RecoverableBatchRequest,
        outcome: ApplyOutcome<BatchEditReceipt>,
    },
    Unsupported {
        operation_id: OperationId,
        kind: String,
        request_schema: i64,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecoveredPropagationKind {
    Direct,
    Grid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveredSegmentIdentity {
    pub project_id: Uuid,
    pub file_id: Option<Uuid>,
    pub segment_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecoveredUndoState {
    Ready,
    Conflicted { entity_ids: Vec<Uuid> },
    Undone { undo_operation_id: OperationId },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveredPropagation {
    pub operation_id: OperationId,
    pub kind: RecoveredPropagationKind,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    pub donors: Vec<RecoveredSegmentIdentity>,
    pub targets: Vec<RecoveredSegmentIdentity>,
    pub receipt: BatchEditReceipt,
    pub undo_state: RecoveredUndoState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchRecoveryState {
    pub unacknowledged: Vec<RecoverableBatchOperation>,
    pub latest_propagation: Option<RecoveredPropagation>,
}
