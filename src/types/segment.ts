// Segment-related types

export interface Segment {
  id: string;
  /** Revision read from storage; required for conflict-checked edits. */
  revision: number;
  file_id: string;
  project_id: string;
  segment_number: number;
  source: string;
  target: string;
  status: SegmentStatus;
  locked: boolean;
  staged: boolean;
  match_info?: MatchInfo;
  metadata: SegmentMetadata;
  notes: SegmentNote[];
  /**
   * Speaker tag exactly as it appeared in the source file. Never normalized,
   * never alias-resolved; absent when the file carried no unambiguous marker.
   */
  speaker_raw?: string | null;
  /** Character this segment is attributed to, once an alias resolved it. */
  speaker_id?: string | null;
  /** How `speaker_id` was arrived at. */
  speaker_source?: AttributionSource | null;
  /** Narrative phase in force for this segment's speaker. */
  phase_id?: string | null;
  /** How `phase_id` was arrived at. */
  phase_source?: PhaseSource | null;
  created_at: string;
  modified_at: string;
}

/** How a segment's speaker was attributed. */
export type AttributionSource = 'parser' | 'alias' | 'manual';

/** How a segment's phase was determined. Boundaries are never inferred. */
export type PhaseSource = 'boundary' | 'default' | 'manual';

export type SegmentStatus =
  | 'draft'
  | 'translated'
  | 'reviewed'
  | 'approved'
  | 'rejected';

/** `untranslated` is a derived filter for segments whose target is empty. */
export type SegmentStatusFilter = SegmentStatus | 'all' | 'untranslated';

export interface MatchInfo {
  match_type: MatchType;
  match_percentage: number;
  tu_id?: string;
  tm_id?: string;
  origin?: string;
}

export type MatchType =
  | 'exact'                // 100%
  | 'exact_out_of_voice'   // 100% text, wrong character/phase - demoted, never auto-applied
  | 'context_101'          // 101% (previous segment matches)
  | 'context_102'          // 102% (prev + next segments match)
  | 'fuzzy'                // 75-99%
  | 'mt'                   // Machine translation
  | 'none';

export interface SegmentMetadata {
  resname?: string;
  original_id?: string;
  max_length?: number;
  context_key?: string;
  properties: Record<string, string>;
}

export interface SegmentNote {
  id: string;
  segment_id: string;
  content: string;
  author?: string;
  created_at: string;
  note_type: NoteType;
}

export type NoteType = 'comment' | 'instruction' | 'warning' | 'qa';

export interface SegmentWithContext {
  previous?: Segment;
  current: Segment;
  next?: Segment;
}

// For batch operations
export interface SegmentUpdate {
  id: string;
  target: string;
  status: SegmentStatus;
}

// Find and Replace types
export interface FindReplaceSettings {
  /** Text to find */
  find_text: string;
  /** Text to replace with */
  replace_text: string;
  /** Use regex pattern */
  use_regex: boolean;
  /** Case sensitive search */
  case_sensitive: boolean;
  /** Search in source */
  search_in_source: boolean;
  /** Search in target */
  search_in_target: boolean;
  /** Only search untranslated segments */
  only_untranslated: boolean;
  /** Preview only (don't apply changes) */
  preview_only: boolean;
}

export interface FindMatch {
  segment_id: string;
  segment_number: number;
  field: 'source' | 'target';
  match_text: string;
  context_before: string;
  context_after: string;
}

export interface FindReplaceResult {
  matches: FindMatch[];
  total_matches: number;
  replaced_count: number;
  segments_affected: number;
}
