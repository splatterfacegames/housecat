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
  | 'prefix'          // Match term as prefix
  | 'suffix'          // Match term as suffix
  | 'contains'        // Match if text contains term
  | 'regex';          // Regular expression match

export type TermStatus =
  | 'approved'
  | 'pending'
  | 'deprecated'
  | 'forbidden';

// For highlighting terms in editor
export interface TermMatch {
  entry: GlossaryEntry;
  start_index: number;
  end_index: number;
  matched_text: string;
}
