// Segment-related types

export interface Segment {
  id: string;
  file_id: string;
  project_id: string;
  segment_number: number;
  source: string;
  target: string;
  /**
   * Whether `target` is a value the translator set, as opposed to the
   * empty string a never-translated segment carries. The Rust model
   * always emits it (schema 10). Frontend reads and writes that preserve
   * the pair are Wave B4; until then this is carried, not interpreted.
   */
  target_present: boolean;
  status: SegmentStatus;
  locked: boolean;
  staged: boolean;
  match_info: MatchInfo | null;
  metadata: SegmentMetadata;
  notes: SegmentNote[];
  created_at: string;
  modified_at: string;
  /** Rust model always emits this nullable actor field. */
  modified_by: string | null;
  /**
   * Optimistic-concurrency token. A revision-checked write sends back the
   * value it read; if the stored one has moved, the write is rejected rather
   * than overwriting somebody else's edit.
   */
  revision: number;
  /**
   * Speaker tag exactly as the source file carried it. Never normalized and
   * never alias-resolved; null means the file had no unambiguous marker.
   */
  speaker_raw: string | null;
  /** Character this segment resolved to, once an alias matched. */
  speaker_id: string | null;
  /** How `speaker_id` was arrived at. */
  speaker_source: AttributionSource | null;
  /** Narrative phase in force for this segment's speaker. */
  phase_id: string | null;
  /** How `phase_id` was arrived at. */
  phase_source: PhaseSource | null;
}

/** Mirrors the backend `AttributionSource` enum. */
export type AttributionSource = 'parser' | 'alias' | 'manual';

/** Mirrors the backend `PhaseSource` enum. */
export type PhaseSource = 'boundary' | 'default' | 'manual';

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
  tu_id: string;
  tm_id: string;
  from_client_tm: boolean;
  original_source: string | null;
}

export type MatchType =
  | 'exact'          // 100%
  | 'context_101'    // 101% (previous segment matches)
  | 'context_102'    // 102% (prev + next segments match)
  /**
   * 100% on the words, but the stored voice conflicts with this segment's
   * speaker or narrative phase, so the score carries a penalty and the match
   * must not auto-apply. Reaches the UI on TM match lists; a segment's own
   * stored match_info records it as `fuzzy`, which is what it has become.
   */
  | 'exact_out_of_voice'
  | 'fuzzy'          // 75-99%
  | 'mt'             // Machine translation
  | 'none';

export interface SegmentMetadata {
  original_id: string | null;
  context_group: string | null;
  resname: string | null;
  max_length: number | null;
  size_unit: string | null;
  state_qualifier: string | null;
  properties: Record<string, string>;
}

export interface SegmentNote {
  id: string;
  content: string;
  author: string | null;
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
