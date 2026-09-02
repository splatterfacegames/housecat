// Machine Translation types

export interface TranslationRequest {
  text: string;
  source_lang: string;
  target_lang: string;
  formality?: Formality;
  context?: string;
  glossary_hints: GlossaryHint[];
}

export type Formality = 'default' | 'formal' | 'informal';

export interface GlossaryHint {
  source: string;
  target: string;
  notes?: string;
}

export interface TranslationResponse {
  translated_text: string;
  detected_source_lang?: string;
  alternatives?: string[];
  confidence?: number;
  provider: string;
}

export interface MtUsageStats {
  characters_translated: number;
  requests_made: number;
  last_used?: string;
  provider: string;
}
