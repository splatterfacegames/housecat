import type { SegmentPatch, SegmentSnapshot } from './operation';

export interface PropagationBatchIntent {
  kind: 'propagation';
  source_segment_id: string;
  source_expected_revision: number;
  scope_file_id: string | null;
}

export interface BatchSegmentPatch {
  segment_id: string;
  expected_revision: number;
  patch: SegmentPatch;
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface BatchSegmentEditRequest {
  operation_id: string;
  intent: PropagationBatchIntent;
  project_id: string;
  changes: BatchSegmentPatch[];
  actor_id?: never;
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface UndoSegmentBatchRequest {
  operation_id: string;
  project_id: string;
  original_operation_id: string;
  actor_id?: never;
}

export interface GridPropagationTarget {
  file_id: string;
  segment_id: string;
  expected_revision: number;
}

export interface GridPropagationGroup {
  donor_file_id: string;
  donor_segment_id: string;
  donor_expected_revision: number;
  donor_expected_source: string;
  targets: GridPropagationTarget[];
}

/** Desktop grid wire request. Actor attribution is supplied by the adapter. */
export interface GridPropagationRequest {
  operation_id: string;
  project_id: string;
  scope_file_id: string | null;
  groups: GridPropagationGroup[];
  actor_id?: never;
}

/** Explicit projection of one native host identity; authority stays native. */
export interface NativeWindowHostBinding {
  app_id: string;
  project_id: string;
  session_id: string;
  window_id: string;
  generation: number;
}

/** Desktop recovery request. Actor attribution is supplied by the adapter. */
export interface ResumeBatchOperationRequest {
  operation_id: string;
  project_id: string;
  actor_id?: never;
}

/** Desktop acknowledgement request. Actor attribution is supplied by the adapter. */
export interface AcknowledgeBatchOperationRequest {
  operation_id: string;
  project_id: string;
  actor_id?: never;
}

export interface BatchOperationAcknowledgement {
  operation_id: string;
  acknowledged_at: string;
}

export interface SegmentChangeReceipt {
  segment_id: string;
  changed: boolean;
  before: SegmentSnapshot;
  after: SegmentSnapshot;
}

export interface BatchEditReceipt {
  changes: SegmentChangeReceipt[];
}

export type BatchEditOutcome =
  | { applied: { operation_id: string; value: BatchEditReceipt } }
  | { conflict: { entity_ids: string[] } }
  | { rejected: { code: string; message: string } };

export interface BatchEditResponse {
  operation_id: string;
  outcome: BatchEditOutcome;
}

export interface RecoveredBatchSegmentEditRequest {
  operation_id: string;
  actor_id: string;
  intent: PropagationBatchIntent;
  project_id: string;
  changes: BatchSegmentPatch[];
}

export interface RecoveredGridPropagationRequest {
  operation_id: string;
  actor_id: string;
  project_id: string;
  scope_file_id: string | null;
  groups: GridPropagationGroup[];
}

export interface RecoveredUndoSegmentBatchRequest {
  operation_id: string;
  actor_id: string;
  project_id: string;
  original_operation_id: string;
}

export type RecoverableBatchRequest =
  | { kind: 'direct'; request: RecoveredBatchSegmentEditRequest }
  | { kind: 'grid'; request: RecoveredGridPropagationRequest }
  | { kind: 'undo'; request: RecoveredUndoSegmentBatchRequest };

export type RecoverableBatchOperation =
  | { state: 'pending'; operation_id: string; request: RecoverableBatchRequest }
  | {
      state: 'completed';
      operation_id: string;
      request: RecoverableBatchRequest;
      outcome: BatchEditOutcome;
    }
  | { state: 'unsupported'; operation_id: string; kind: string; request_schema: number };

export type RecoveredPropagationKind = 'direct' | 'grid';

export interface RecoveredSegmentIdentity {
  project_id: string;
  file_id: string | null;
  segment_id: string;
}

export type RecoveredUndoState =
  | { state: 'ready' }
  | { state: 'conflicted'; entity_ids: string[] }
  | { state: 'undone'; undo_operation_id: string };

export interface RecoveredPropagation {
  operation_id: string;
  kind: RecoveredPropagationKind;
  project_id: string;
  scope_file_id: string | null;
  donors: RecoveredSegmentIdentity[];
  targets: RecoveredSegmentIdentity[];
  receipt: BatchEditReceipt;
  undo_state: RecoveredUndoState;
}

export interface BatchRecoveryState {
  unacknowledged: RecoverableBatchOperation[];
  latest_propagation: RecoveredPropagation | null;
}
