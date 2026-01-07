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
  match_info?: MatchInfo;
  metadata: SegmentMetadata;
  notes: SegmentNote[];
  created_at: string;
  modified_at: string;
}

export type SegmentStatus =
  | 'initial'
  | 'draft'
  | 'translated'
  | 'reviewed'
  | 'approved'
  | 'rejected'
  | 'locked';

export interface MatchInfo {
  match_type: MatchType;
  match_percentage: number;
  tu_id?: string;
  tm_id?: string;
  origin?: string;
}

export type MatchType =
  | 'exact'          // 100%
  | 'context_101'    // 101% (previous segment matches)
  | 'context_102'    // 102% (prev + next segments match)
  | 'fuzzy'          // 75-99%
  | 'mt'             // Machine translation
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
