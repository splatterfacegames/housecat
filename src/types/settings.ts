// Application Settings types

export interface AppSettings {
  theme: Theme;
  language: string;
  auto_save: boolean;
  auto_save_interval: number;
  show_source_preview: boolean;
  show_target_preview: boolean;
  font_size: number;
  editor_font_family: string;
  
  // Display options (OmegaT-style)
  show_whitespace: boolean;
  show_non_breaking_spaces: boolean;
  show_bidi_chars: boolean;
  show_paragraph_markers: boolean;
  source_font_size: number;
  target_font_size: number;
  source_font_family: string;
  target_font_family: string;
  
  // Editor behavior
  go_to_next_untranslated_after_confirm: boolean;
  insert_source_on_empty: boolean;
  allow_translation_equal_source: boolean;

  // Machine translation endpoints (keys are never settings: they live in the
  // OS credential store)
  ollama_endpoint: string;
  openai_compatible_endpoint: string;
  openai_compatible_model: string;
}

export type Theme = 'dark' | 'light' | 'system';

export interface MtSettings {
  default_provider?: MtProvider;
  deepl?: DeepLSettings;
  openai?: OpenAISettings;
  ollama?: OllamaSettings;
}

export type MtProvider = 'deepl' | 'openai' | 'ollama';

export interface DeepLSettings {
  api_key: string;
  formality: Formality;
  use_free_api: boolean;
}

export type Formality = 'default' | 'formal' | 'informal';

export interface OpenAISettings {
  api_key: string;
  model: string;
  temperature: number;
  custom_prompt?: string;
}

export interface OllamaSettings {
  endpoint: string;
  translation_model: string;  // Model for translation (default: translategemma:12b)
  commit_model: string;       // Model for commit messages (default: gemma4:e4b)
}

export interface KeyboardShortcuts {
  confirm_segment: string;
  copy_source: string;
  next_segment: string;
  prev_segment: string;
  next_untranslated: string;
  insert_match: string;
  toggle_qa_panel: string;
  toggle_tm_panel: string;
  save_project: string;
  create_checkpoint: string;
}
