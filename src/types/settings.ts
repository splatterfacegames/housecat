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

  // Language preferences
  setup_completed: boolean;
  preferred_languages: string[];  // Language codes the user works with
}

// All available languages for selection
export interface LanguageOption {
  code: string;
  name: string;
  native?: string;  // Native name (e.g., "日本語" for Japanese)
}

export const ALL_LANGUAGES: LanguageOption[] = [
  { code: 'en', name: 'English' },
  { code: 'en-US', name: 'English (US)' },
  { code: 'en-GB', name: 'English (UK)' },
  { code: 'de', name: 'German', native: 'Deutsch' },
  { code: 'fr', name: 'French', native: 'Français' },
  { code: 'es', name: 'Spanish', native: 'Español' },
  { code: 'it', name: 'Italian', native: 'Italiano' },
  { code: 'pt', name: 'Portuguese', native: 'Português' },
  { code: 'pt-BR', name: 'Portuguese (Brazil)', native: 'Português (Brasil)' },
  { code: 'nl', name: 'Dutch', native: 'Nederlands' },
  { code: 'pl', name: 'Polish', native: 'Polski' },
  { code: 'ru', name: 'Russian', native: 'Русский' },
  { code: 'uk', name: 'Ukrainian', native: 'Українська' },
  { code: 'ja', name: 'Japanese', native: '日本語' },
  { code: 'zh', name: 'Chinese (Simplified)', native: '简体中文' },
  { code: 'zh-TW', name: 'Chinese (Traditional)', native: '繁體中文' },
  { code: 'ko', name: 'Korean', native: '한국어' },
  { code: 'ar', name: 'Arabic', native: 'العربية' },
  { code: 'he', name: 'Hebrew', native: 'עברית' },
  { code: 'hi', name: 'Hindi', native: 'हिन्दी' },
  { code: 'th', name: 'Thai', native: 'ไทย' },
  { code: 'vi', name: 'Vietnamese', native: 'Tiếng Việt' },
  { code: 'id', name: 'Indonesian', native: 'Bahasa Indonesia' },
  { code: 'ms', name: 'Malay', native: 'Bahasa Melayu' },
  { code: 'tr', name: 'Turkish', native: 'Türkçe' },
  { code: 'cs', name: 'Czech', native: 'Čeština' },
  { code: 'sk', name: 'Slovak', native: 'Slovenčina' },
  { code: 'hu', name: 'Hungarian', native: 'Magyar' },
  { code: 'ro', name: 'Romanian', native: 'Română' },
  { code: 'bg', name: 'Bulgarian', native: 'Български' },
  { code: 'el', name: 'Greek', native: 'Ελληνικά' },
  { code: 'da', name: 'Danish', native: 'Dansk' },
  { code: 'fi', name: 'Finnish', native: 'Suomi' },
  { code: 'sv', name: 'Swedish', native: 'Svenska' },
  { code: 'nb', name: 'Norwegian', native: 'Norsk' },
];

export type Theme = 'dark' | 'light' | 'system';

export interface MtSettings {
  default_provider?: MtProvider;
  deepl?: DeepLSettings;
  openai?: OpenAISettings;
  ollama?: OllamaSettings;
  lmstudio?: LmStudioSettings;
  openai_compatible?: OpenAICompatibleSettings;
}

export type MtProvider = 'deepl' | 'openai' | 'ollama' | 'lmstudio' | 'openai_compatible';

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

export interface LmStudioSettings {
  /** OpenAI-compatible API root, default http://localhost:1234/v1 */
  endpoint: string;
  model: string;
}

/** Any OpenAI-compatible server: vLLM, llama.cpp, LiteLLM, OpenRouter, ... */
export interface OpenAICompatibleSettings {
  /** API root including version path, e.g. https://openrouter.ai/api/v1 */
  endpoint: string;
  api_key: string;
  model: string;
}

/** A model exposed by an OpenAI-compatible server */
export interface OpenAICompatModel {
  id: string;
  owned_by?: string;
}

/** Detection result for an OpenAI-compatible server (e.g. LM Studio) */
export interface OpenAICompatDetectionResult {
  running: boolean;
  endpoint: string;
  models: OpenAICompatModel[];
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
