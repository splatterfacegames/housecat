// Segment-related types

export interface Segment {
  id: string;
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
  created_at: string;
  modified_at: string;
  /** Rust model includes the optional actor that last changed the segment. */
  modified_by?: string | null;
}

/** Mirrors the backend `SegmentStatus` enum and the `segments.status` CHECK constraint. */
export type SegmentStatus =
  | 'draft'
  | 'translated'
  | 'reviewed'
  | 'approved'
  | 'rejected';

/**
 * Status filter values. `untranslated` is not a stored status: a segment is
 * untranslated when it is a draft with an empty target.
 */
export type SegmentStatusFilter = SegmentStatus | 'all' | 'untranslated';

export interface MatchInfo {
  match_type: MatchType;
  match_percentage: number;
  tu_id?: string;
  tm_id?: string;
  origin?: string;
  /** Backend metadata retained when a TM match is applied. */
  from_client_tm: boolean;
  original_source: string | null;
}

export type MatchType =
  | 'exact'          // 100%
  | 'context_101'    // 101% (previous segment matches)
  | 'context_102'    // 102% (prev + next segments match)
  | 'fuzzy'          // 75-99%
  | 'mt'             // Machine translation
  | 'none';

export interface SegmentMetadata {
  resname?: string | null;
  original_id?: string | null;
  max_length?: number | null;
  context_key?: string | null;
  context_group?: string | null;
  state_qualifier?: string | null;
  size_unit?: string | null;
  properties: Record<string, string>;
}

export interface SegmentNote {
  id: string;
  /** Present on DB-enriched notes; omitted by Rust's serialized SegmentNote. */
  segment_id?: string;
  content: string;
  author?: string | null;
  created_at: string;
  note_type: NoteType;
}

export type NoteType = 'comment' | 'instruction' | 'warning' | 'context';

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
