// Translation Memory types

export interface TranslationMemory {
  id: string;
  name: string;
  source_lang: string;
  target_lang: string;
  tm_type: TmType;
  client_id?: string;
  entry_count: number;
  created_at: string;
  modified_at: string;
}

export type TmType = 'master' | 'project';

export interface TranslationUnit {
  id: string;
  tm_id: string;
  source_lang: string;
  target_lang: string;
  source: string;
  target: string;
  source_normalized: string;
  source_hash: string;
  context_prev?: string;
  context_next?: string;
  context_hash?: string;
  metadata: TuMetadata;
  created_at: string;
  modified_at: string;
  created_by?: string;
  use_count: number;
  last_used?: string;
  /**
   * Portable `characters.key` this TU's voice belongs to. Stored as text, not
   * a foreign key, so deleting a character can never silently turn a scoped TU
   * into an unscoped one.
   */
  voice_character_key?: string | null;
  /** Portable `character_phases.key` this TU's voice belongs to. */
  voice_phase_key?: string | null;
}

/** The voice identity of a lookup query or a stored translation unit. */
export interface VoiceScope {
  character_key?: string | null;
  phase_key?: string | null;
}

/**
 * Verdict of the voice-scope comparison. Only `out_of_scope` demotes an exact
 * match; the other three leave it untouched.
 */
export type VoiceCompat =
  | 'in_scope'
  | 'phase_unconfirmed'
  | 'unscoped'
  | 'out_of_scope';

export interface TuMetadata {
  domain?: string;
  subject?: string;
  client?: string;
  project?: string;
  filename?: string;
  properties: Record<string, string>;
}

export interface TmMatch {
  tu: TranslationUnit;
  match_type: MatchType;
  match_percentage: number;
  diff?: DiffResult;
  /** Whether match came from project TM (vs master TM) */
  from_project_tm?: boolean;
  /** TM source type for display purposes */
  tm_source?: TmSourceType;
  /** Original match percentage before penalties (if penalty applied) */
  original_percentage?: number;
  /** Total penalty applied (sum of all penalties) */
  penalty_applied?: number;
}

/** TM source type for match origin display */
export type TmSourceType = 'master' | 'project' | 'client' | 'reference' | 'mt';

export type MatchType =
  | 'exact'
  /** 100% text match whose stored voice conflicts with the segment's speaker/phase. */
  | 'exact_out_of_voice'
  | 'context_101'
  | 'context_102'
  | 'fuzzy'
  | 'mt'
  | 'none';

export interface DiffResult {
  source_diff: DiffChunk[];
  target_suggestion: string;
}

export interface DiffChunk {
  text: string;
  type: 'equal' | 'added' | 'removed';
}

// TM lookup context
export interface TmLookupContext {
  preceding_source?: string;
  following_source?: string;
  project_id: string;
  include_project_tm: boolean;
  fuzzy_threshold?: number;
  max_results?: number;
}
