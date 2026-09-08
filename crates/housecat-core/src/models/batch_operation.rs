//! Durable request and receipt types for atomic segment batches.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{ActorId, OperationId, RevisionToken, SegmentPatch, SegmentSnapshot};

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
