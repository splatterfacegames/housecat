import type { AttributionSource, MatchInfo, PhaseSource, SegmentStatus } from './segment';

// Operation payloads mirror Rust's serialized models.
export type OperationNoteType = 'comment' | 'instruction' | 'warning' | 'context';

/**
 * The wire shape of a match, which is the one the rest of the UI already
 * speaks: Rust's MatchType renames its variants to `context_101` and friends,
 * so an operation payload and a displayed segment carry identical JSON. The
 * alias remains because operation code reads better naming what it is.
 */
export type OperationMatchInfo = MatchInfo;

export type FieldChange<T> = 'keep' | { set: T };

export interface OperationNote {
  id: string;
  content: string;
  author: string | null;
  created_at: string;
  note_type: OperationNoteType;
}

export interface VoiceAssignment {
  speaker_raw: string | null;
  speaker_id: string | null;
  speaker_source: AttributionSource | null;
  phase_id: string | null;
  phase_source: PhaseSource | null;
}

export interface SegmentPatch {
  target?: FieldChange<string>;
  status?: FieldChange<SegmentStatus>;
  locked?: FieldChange<boolean>;
  notes?: FieldChange<OperationNote[]>;
  match_info?: FieldChange<OperationMatchInfo | null>;
  voice?: FieldChange<VoiceAssignment>;
  append_note?: { content: string; note_type: OperationNoteType };
}

export interface EditRequest {
  operation_id: string;
  segment_id: string;
  expected_revision: number;
  patch: SegmentPatch;
  draft_key?: { client_id: string; generation: number } | null;
}

export interface SegmentSnapshot {
  segment_id: string;
  revision: number;
  target: string;
  status: SegmentStatus;
  locked: boolean;
  staged: boolean;
  notes: OperationNote[];
  match_info: OperationMatchInfo | null;
  voice: VoiceAssignment;
  modified_by: string | null;
}

export type EditOutcome =
  | { applied: { operation_id: string; value: { changed: boolean; segment: SegmentSnapshot } } }
  | { conflict: { entity_ids: string[] } }
  | { rejected: { code: string; message: string } };

export interface EditResponse {
  operation_id: string;
  outcome: EditOutcome;
}

// =============================================================================
// Schema 2: explicit target presence. Additive — nothing above changes.
// Mirrors crates/housecat-core/src/models/operation_v2.rs and the V2 types in
// models/batch_operation.rs.
// =============================================================================

/** The editor's word for a target's presence, independent of its text. */
export type TargetPresence = 'present' | 'absent';

/**
 * `TargetChangeV2` on the wire: `"keep"`, `{"set": "text"}` or `"unset"`.
 * `{ set: '' }` is present-empty; `'unset'` is absent. A V1 `FieldChange`
 * must never be reinterpreted through this type.
 */
export type TargetChangeV2 = 'keep' | { set: string } | 'unset';

export interface SegmentPatchV2 {
  target?: TargetChangeV2;
  status?: FieldChange<SegmentStatus>;
  locked?: FieldChange<boolean>;
  notes?: FieldChange<OperationNote[]>;
  match_info?: FieldChange<OperationMatchInfo | null>;
  voice?: FieldChange<VoiceAssignment>;
  append_note?: { content: string; note_type: OperationNoteType };
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface EditRequestV2 {
  operation_id: string;
  segment_id: string;
  expected_revision: number;
  patch: SegmentPatchV2;
  draft_key?: { client_id: string; generation: number } | null;
  actor_id?: never;
}

/**
 * Schema-2 snapshot: `target_present` is required and independently checked
 * on the Rust side; it is never defaulted from the target string.
 */
export interface SegmentSnapshotV2 extends SegmentSnapshot {
  target_present: boolean;
}

export interface EditReceiptV2 {
  changed: boolean;
  segment: SegmentSnapshotV2;
}

export type EditOutcomeV2 =
  | { applied: { operation_id: string; value: EditReceiptV2 } }
  | { conflict: { entity_ids: string[] } }
  | { rejected: { code: string; message: string } };

export interface EditResponseV2 {
  operation_id: string;
  outcome: EditOutcomeV2;
}

/** What a confirm learned, or why it learned nothing. */
export interface ConfirmReceipt {
  operation_id: string;
  segment_id: string;
  revision: number;
  status: string;
  status_changed: boolean;
  tm: { tu_id: string; tm_id: string; created: boolean } | null;
  learned: boolean;
  not_learned: 'no_eligible_project_tm' | 'empty_target' | 'empty_source' | null;
}

/**
 * `confirm_segment` on the wire. A stale revision is a conflict, not an
 * error string: the editor keeps the draft and says the row moved.
 */
export type ConfirmOutcome =
  | { confirmed: ConfirmReceipt }
  | { conflict: { expected: number; actual: number } };

// ---- batch / grid / undo -----------------------------------------------------

export interface BatchSegmentPatchV2 {
  segment_id: string;
  expected_revision: number;
  patch: SegmentPatchV2;
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface BatchSegmentEditRequestV2 {
  operation_id: string;
  intent: { kind: 'propagation'; source_segment_id: string; source_expected_revision: number; scope_file_id: string | null };
  project_id: string;
  changes: BatchSegmentPatchV2[];
  actor_id?: never;
}

export interface GridPropagationTargetV2 {
  file_id: string;
  segment_id: string;
  expected_revision: number;
}

export interface GridPropagationGroupV2 {
  donor_file_id: string;
  donor_segment_id: string;
  donor_expected_revision: number;
  donor_expected_source: string;
  targets: GridPropagationTargetV2[];
}

/**
 * Desktop grid wire request. Same shape as V1; `request_schema` 2 selects the
 * planner that protects a present-empty recipient instead of filling it.
 */
export interface GridPropagationRequestV2 {
  operation_id: string;
  project_id: string;
  scope_file_id: string | null;
  groups: GridPropagationGroupV2[];
  actor_id?: never;
}

/** Desktop wire request. Actor attribution is supplied by the adapter. */
export interface UndoSegmentBatchRequestV2 {
  operation_id: string;
  project_id: string;
  original_operation_id: string;
  actor_id?: never;
}

export interface SegmentChangeReceiptV2 {
  segment_id: string;
  changed: boolean;
  before: SegmentSnapshotV2;
  after: SegmentSnapshotV2;
}

export interface BatchEditReceiptV2 {
  changes: SegmentChangeReceiptV2[];
}

export type BatchEditOutcomeV2 =
  | { applied: { operation_id: string; value: BatchEditReceiptV2 } }
  | { conflict: { entity_ids: string[] } }
  | { rejected: { code: string; message: string } };

export interface BatchEditResponseV2 {
  operation_id: string;
  outcome: BatchEditOutcomeV2;
}

/**
 * A version-dispatched resume answers under the stored schema of the dispatch
 * it resumed (`ResumedBatchOutcome`, tag `schema`, content `outcome`).
 */
export type ResumeBatchOperationResponseV2 =
  | { operation_id: string; schema: 'v1'; outcome: EditOutcomeLike<BatchEditReceiptLike> }
  | { operation_id: string; schema: 'v2'; outcome: BatchEditOutcomeV2 };

// The V1 batch outcome lives in types/batchOperation.ts; restated structurally
// here so this file stays additive and import-free of it.
type BatchEditReceiptLike = { changes: Array<{ segment_id: string; changed: boolean; before: SegmentSnapshot; after: SegmentSnapshot }> };
type EditOutcomeLike<T> =
  | { applied: { operation_id: string; value: T } }
  | { conflict: { entity_ids: string[] } }
  | { rejected: { code: string; message: string } };

// ---- recovery (schema 2 twins) --------------------------------------------

export interface RecoveredBatchSegmentEditRequestV2 {
  operation_id: string;
  actor_id: string;
  intent: { kind: 'propagation'; source_segment_id: string; source_expected_revision: number; scope_file_id: string | null };
  project_id: string;
  changes: BatchSegmentPatchV2[];
}

export interface RecoveredGridPropagationRequestV2 {
  operation_id: string;
  actor_id: string;
  project_id: string;
  scope_file_id: string | null;
  groups: GridPropagationGroupV2[];
}

export interface RecoveredUndoSegmentBatchRequestV2 {
  operation_id: string;
  actor_id: string;
  project_id: string;
  original_operation_id: string;
}

export type RecoverableBatchRequestV2 =
  | { kind: 'direct'; request: RecoveredBatchSegmentEditRequestV2 }
  | { kind: 'grid'; request: RecoveredGridPropagationRequestV2 }
  | { kind: 'undo'; request: RecoveredUndoSegmentBatchRequestV2 };

/** A schema-2 dispatch is never `unsupported`: a row that fails to decode is corruption. */
export type RecoverableBatchOperationV2 =
  | { state: 'pending'; operation_id: string; request: RecoverableBatchRequestV2 }
  | { state: 'completed'; operation_id: string; request: RecoverableBatchRequestV2; outcome: BatchEditOutcomeV2 };

export interface RecoveredPropagationV2 {
  operation_id: string;
  kind: 'direct' | 'grid';
  project_id: string;
  scope_file_id: string | null;
  donors: Array<{ project_id: string; file_id: string | null; segment_id: string }>;
  targets: Array<{ project_id: string; file_id: string | null; segment_id: string }>;
  receipt: BatchEditReceiptV2;
  undo_state:
    | { state: 'ready' }
    | { state: 'conflicted'; entity_ids: string[] }
    | { state: 'undone'; undo_operation_id: string };
}

/**
 * The V2 half of `BatchRecoveryState`. Rust omits both fields when empty, so
 * a database with no schema-2 operations serializes byte-identically to V1.
 */
export interface BatchRecoveryStateV2Fields {
  unacknowledged_v2?: RecoverableBatchOperationV2[];
  latest_propagation_v2?: RecoveredPropagationV2 | null;
}
