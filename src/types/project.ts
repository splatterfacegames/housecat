// Project-related types

export interface Project {
  id: string;
  name: string;
  source_lang: string;
  target_lang: string;
  path: string;
  client_id?: string;
  created_at: string;
  modified_at: string;
  stats: ProjectStats;
  settings: ProjectSettings;
}

export interface ProjectStats {
  total_segments: number;
  translated_segments: number;
  reviewed_segments: number;
  approved_segments: number;
  total_words: number;
  translated_words: number;
}

export interface DetailedProjectStats {
  // Segment counts
  total_segments: number;
  translated_segments: number;
  reviewed_segments: number;
  approved_segments: number;
  locked_segments: number;
  untranslated_segments: number;
  
  // Word counts
  total_source_words: number;
  translated_source_words: number;
  untranslated_source_words: number;
  total_target_words: number;
  
  // Character counts
  total_source_chars: number;
  total_target_chars: number;
  
  // Progress
  segment_progress: number;
  word_progress: number;
  
  // Match leverage
  exact_match_words: number;
  fuzzy_match_words: number;
  no_match_words: number;
  mt_words: number;
}

export interface ProjectSettings {
  tm_ids: string[];
  glossary_ids: string[];
  mt_enabled: boolean;
  mt_provider?: string;
  qa_profile?: string;
  auto_propagate: boolean;
  match_threshold: number;
  /** TM penalty settings for match score adjustments */
  tm_penalties?: TmPenaltySettings;
  /** Voice-scoping settings; disabled by default */
  voice?: VoiceSettings;
}

/**
 * Voice-scoping settings. While `enabled` is false the match engine skips
 * scope resolution entirely and behaves exactly as it did before.
 */
export interface VoiceSettings {
  /** Master switch. Off by default. */
  enabled: boolean;
  /** Subtracted from 100 when an exact match is out of voice (15 by default). */
  out_of_scope_penalty: number;
  /** How many few-shot examples to retrieve for prompting. */
  few_shot_count: number;
  /**
   * Whether few-shot retrieval may fall back to other phases of the same
   * character. It never falls back to unscoped TUs.
   */
  allow_cross_phase_examples: boolean;
}

/** TM penalty settings - penalties are subtracted from match percentage */
export interface TmPenaltySettings {
  /** Penalty for matches from client TM (0-100, default 5) */
  client_tm_penalty: number;
  /** Penalty for older entries (per year, 0-100, default 0) */
  age_penalty_per_year: number;
  /** Penalty for matches from MT TMs (0-100, default 10) */
  mt_tm_penalty: number;
  /** Penalty for matches from reference TMs (0-100, default 2) */
  reference_tm_penalty: number;
}

export interface ProjectFile {
  id: string;
  project_id: string;
  filename: string;
  format: FileFormat;
  relative_path: string;
  imported_at: string;
  modified_at: string;
  stats: FileStats;
}

export interface FileStats {
  total_segments: number;
  translated_segments: number;
  total_words: number;
  translated_words: number;
}

export type FileFormat =
  | 'xliff'
  | 'xliff2'
  | 'sdl_xliff'
  | 'tmx'
  | 'tbx'
  | 'docx'
  | 'xlsx'
  | 'pptx'
  | 'json'
  | 'yaml'
  | 'po'
  | 'srt'
  | 'vtt'
  | 'txt'
  | 'html'
  | 'xml'
  | 'markdown'
  | 'unknown';

export interface Client {
  id: string;
  name: string;
  email?: string;
  notes?: string;
  created_at: string;
}

export interface ImportResult {
  file_id: string;
  filename: string;
  segment_count: number;
  source_lang?: string;
}

export interface BatchReimportError {
  file_id: string;
  filename: string;
  error: string;
}

export interface BatchReimportResult {
  successful: ImportResult[];
  failed: BatchReimportError[];
  total: number;
}

/** Event emitted when new files are detected in project folder */
export interface NewFilesDetected {
  /** Project ID being watched */
  project_id: string;
  /** List of detected files */
  files: DetectedFile[];
}

/** Information about a detected file */
export interface DetectedFile {
  /** Full path to the file */
  path: string;
  /** Filename only */
  filename: string;
  /** Detected format */
  format: string;
  /** File size in bytes */
  size: number;
}

// Pre-translation types
export interface PreTranslationSettings {
  /** Apply TM matches above this threshold (0-100) */
  tm_threshold: number;
  /** Include 100% exact matches */
  apply_exact_matches: boolean;
  /** Include fuzzy matches (above threshold) */
  apply_fuzzy_matches: boolean;
  /** Include MT when no TM match found */
  apply_mt: boolean;
  /** MT provider to use: "deepl", "openai", "openai_compatible", or "ollama" */
  mt_provider?: string;
  /** Only process untranslated segments */
  only_untranslated: boolean;
  /** Lock segments after pre-translation */
  lock_after: boolean;
  /** Status to set for pre-translated segments: "draft", "translated", "reviewed" */
  target_status: string;
}

export interface PreTranslationResult {
  total_segments: number;
  processed_segments: number;
  exact_matches: number;
  fuzzy_matches: number;
  mt_translations: number;
  skipped_segments: number;
  errors: string[];
}
