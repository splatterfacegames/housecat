//! Durable request and receipt types for atomic segment batches.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    ActorId, ApplyOutcome, BatchEditReceiptV2, BatchSegmentEditRequestV2, OperationId,
    RevisionToken, SegmentPatch, SegmentSnapshot,
};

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
    /// Find and replace (journey H-14). Every change sets only the target
    /// text of a target that is present; `find` and `replace` are kept so
    /// history can say what the batch did.
    Replace {
        find: String,
        replace: String,
        /// `None` is project-wide; `Some(file)` confines the targets.
        scope_file_id: Option<Uuid>,
    },
    /// Pretranslation from the memory (journey H-13). Every change fills an
    /// absent target with a non-empty text as a draft.
    Pretranslate {
        /// `None` is project-wide; `Some(file)` confines the targets.
        scope_file_id: Option<Uuid>,
    },
    /// Roll back to a checkpoint (journey H-26). Every change sets the
    /// target (or makes it absent) and the status the checkpoint recorded.
    Restore {
        checkpoint_id: Uuid,
        /// The checkpoint's note, so history can say where it went back to.
        note: String,
    },
}

impl BatchEditIntent {
    /// The file the batch is confined to, if any.
    pub fn scope_file_id(&self) -> Option<Uuid> {
        match self {
            Self::Propagation { scope_file_id, .. }
            | Self::Replace { scope_file_id, .. }
            | Self::Pretranslate { scope_file_id } => *scope_file_id,
            Self::Restore { .. } => None,
        }
    }

    /// The donor segment and its expected revision, for a propagation.
    pub fn donor(&self) -> Option<(Uuid, RevisionToken)> {
        match self {
            Self::Propagation { source_segment_id, source_expected_revision, .. } => {
                Some((*source_segment_id, *source_expected_revision))
            }
            Self::Replace { .. } | Self::Pretranslate { .. } | Self::Restore { .. } => None,
        }
    }

    /// A short label for history: what the batch did.
    pub fn label(&self) -> String {
        match self {
            Self::Propagation { .. } => "Fill repeats".to_string(),
            Self::Replace { find, replace, .. } => format!("Replace \"{find}\" with \"{replace}\""),
            Self::Pretranslate { .. } => "Pretranslate".to_string(),
            Self::Restore { note, .. } => format!("Roll back to \"{note}\""),
        }
    }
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

/// Schema-2 grid target. Identical to [`GridPropagationTarget`]: the request
/// carries identity and expected revision only; the donor text is read live.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationTargetV2 {
    pub file_id: Uuid,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationGroupV2 {
    pub donor_file_id: Uuid,
    pub donor_segment_id: Uuid,
    pub donor_expected_revision: RevisionToken,
    pub donor_expected_source: String,
    pub targets: Vec<GridPropagationTargetV2>,
}

/// Schema-2 grid propagation. The kind is unchanged
/// (`edit_segment_grid_batch`); `request_schema` 2 selects this shape. Under
/// schema 2 a donor must be present and nonempty and only absent recipients
/// are filled: a present-empty recipient is protected, never overwritten.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPropagationRequestV2 {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    /// Group order, then target order, is canonical receipt order.
    pub groups: Vec<GridPropagationGroupV2>,
}

/// Schema-2 undo. `original_operation_id` may name a schema-1 or a schema-2
/// propagation; the original is validated under its own stored schema and
/// the undo always records a schema-2 receipt.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoSegmentBatchRequestV2 {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub project_id: Uuid,
    pub original_operation_id: OperationId,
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

/// Schema-2 recoverable request. The version is fixed by the container this
/// enum appears in (`BatchRecoveryState::unacknowledged_v2`), never inferred
/// from the request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "request",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum RecoverableBatchRequestV2 {
    Direct(BatchSegmentEditRequestV2),
    Grid(GridPropagationRequestV2),
    Undo(UndoSegmentBatchRequestV2),
}

/// Schema-2 twin of [`RecoverableBatchOperation`]. A schema-2 dispatch is
/// never `Unsupported`: the pair is admitted, so a row that fails to decode is
/// corruption and discovery fails closed instead of listing it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecoverableBatchOperationV2 {
    Pending {
        operation_id: OperationId,
        request: RecoverableBatchRequestV2,
    },
    Completed {
        operation_id: OperationId,
        request: RecoverableBatchRequestV2,
        outcome: ApplyOutcome<BatchEditReceiptV2>,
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

/// Outcome of a version-dispatched resume, tagged by the stored schema of
/// the dispatch that was resumed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "schema",
    content = "outcome",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ResumedBatchOutcome {
    V1(ApplyOutcome<BatchEditReceipt>),
    V2(ApplyOutcome<BatchEditReceiptV2>),
}

/// Schema-2 twin of [`RecoveredPropagation`] whose receipt carries presence.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveredPropagationV2 {
    pub operation_id: OperationId,
    pub kind: RecoveredPropagationKind,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    pub donors: Vec<RecoveredSegmentIdentity>,
    pub targets: Vec<RecoveredSegmentIdentity>,
    pub receipt: BatchEditReceiptV2,
    pub undo_state: RecoveredUndoState,
}

/// Schema-1 dispatches (and unsupported pairs) stay in `unacknowledged`;
/// schema-2 dispatches are listed in `unacknowledged_v2`. The newest durable
/// propagation is reported in exactly one of the two `latest_propagation*`
/// fields, the one matching its stored schema. A schema-1-only client
/// therefore sees `latest_propagation: null` when the newest propagation is
/// schema-2 (which it could not undo anyway), and a database with no schema-2
/// operations serializes byte-identically to before: both V2 fields are
/// omitted when empty.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchRecoveryState {
    pub unacknowledged: Vec<RecoverableBatchOperation>,
    pub latest_propagation: Option<RecoveredPropagation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unacknowledged_v2: Vec<RecoverableBatchOperationV2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_propagation_v2: Option<RecoveredPropagationV2>,
}
