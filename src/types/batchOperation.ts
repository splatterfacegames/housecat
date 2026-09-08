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
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface UndoSegmentBatchRequest {
  operation_id: string;
  project_id: string;
  original_operation_id: string;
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
