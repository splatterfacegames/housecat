// Glossary types

export interface Glossary {
  id: string;
  name: string;
  source_lang: string;
  target_lang: string;
  client_id?: string;
  entry_count: number;
  created_at: string;
  modified_at: string;
}

export interface GlossaryEntry {
  id: string;
  glossary_id: string;
  source_term: string;
  target_term: string;
  pos?: string;
  definition?: string;
  target_definition?: string;
  source_example?: string;
  target_example?: string;
  forbidden_terms?: string[];
  source_synonyms?: string[];
  target_synonyms?: string[];
  notes?: string;
  case_sensitive: boolean;
  match_type: TermMatchType;
  domain?: string;
  status: TermStatus;
  created_at: string;
  modified_at: string;
}

export type TermMatchType = 
  | 'exact'           // Match exact term only
  | 'contains';       // Match if text contains term

export type TermStatus =
  | 'approved'
  | 'pending'
  | 'deprecated'
  | 'forbidden';

/** Which stored field of an entry the source text triggered. */
export type GlossarySourceForm =
  | 'canonical'
  | { synonym: { index: number } };

/** Which stored target form the target text contained. */
export type GlossaryTargetForm =
  | 'preferred'
  | { admitted_synonym: { index: number } }
  | { forbidden: { index: number } };

/**
 * One recognized occurrence, with UTF-16 offsets.
 *
 * The native result carries UTF-8 byte spans; `glossaryApi.recognizeTerms`
 * converts them once, at the boundary. Nothing may re-scan text to produce
 * these — the backend recognizer is the only matcher.
 */
export interface GlossaryTermHit {
  entry: GlossaryEntry;
  form: GlossarySourceForm | GlossaryTargetForm;
  matchedText: string;
  /** Start offset in UTF-16 code units. */
  start: number;
  /** End offset in UTF-16 code units, half-open. */
  end: number;
}

/** Recognition for one segment, as the editor consumes it. */
export interface SegmentTerminology {
  snapshotId: string;
  comparisonProfileId: string;
  /** Entries with at least one source hit. */
  entries: GlossaryEntry[];
  sourceHits: GlossaryTermHit[];
  targetHits: GlossaryTermHit[];
}
