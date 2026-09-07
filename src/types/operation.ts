import type { AttributionSource, PhaseSource, SegmentStatus } from './segment';

// Operation payloads mirror Rust's serialized models, independently of legacy
// display types used elsewhere in the UI.
export type OperationNoteType = 'comment' | 'instruction' | 'warning' | 'context';

export interface OperationMatchInfo {
  match_type: 'contextdouble' | 'contextsingle' | 'exact' | 'exact_out_of_voice'
    | 'fuzzy' | 'machinetranslation' | 'nomatch';
  score: number;
  tm_id: string;
  tu_id: string;
  from_client_tm: boolean;
  original_source: string | null;
}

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
