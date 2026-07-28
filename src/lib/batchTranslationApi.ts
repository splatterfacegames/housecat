/**
 * Batch Translation API
 *
 * Provides batch translation capabilities for translating multiple segments
 * at once using OpenAI-compatible or Ollama-native LLM endpoints.
 */

import type { Segment, SegmentStatus } from '../types';
import { BUILTIN_PROMPTS } from './promptApi';

// =============================================================================
// Types
// =============================================================================

/** Scope of batch translation */
export type BatchTranslationScope =
  | 'all_project'        // All segments in project
  | 'current_file'       // All segments in current file
  | 'selected_segments'  // Only selected segments
  | 'filtered';          // Currently filtered segments

/** Status filter for batch translation */
export type BatchStatusFilter =
  | 'all'
  | 'untranslated'     // initial status only
  | 'draft'            // draft status only
  | 'needs_review';    // initial + draft

/** Character card for context-aware translation (matches backend structure) */
export interface CharacterCard {
  id: string;
  group_id?: string;
  name: string;
  /** JSON string containing voice profile data (tone, formality, style, etc.) */
  voice_profile: string;
  /** Free-form notes about vocabulary preferences */
  vocabulary_notes?: string;
  /** JSON array of segment IDs that serve as examples */
  example_segment_ids: string;
  created_at: string;
  updated_at: string;
}

/** Saved prompt template */
export interface TranslationPrompt {
  id: string;
  name: string;
  content: string;
  description?: string;
  isDefault?: boolean;
}

/** Options for batch translation */
export interface BatchTranslationOptions {
  /** Segment IDs to translate */
  segmentIds: string[];
  /** Project ID for character card lookup */
  projectId: string;
  /** Model to use (e.g., "translategemma") */
  modelId: string;
  /** Server endpoint (Ollama root, or OpenAI-compatible API root incl. /v1) */
  endpoint: string;
  /** LLM backend protocol; defaults to the OpenAI-compatible API */
  provider?: 'ollama' | 'openai_compatible';
  /** API key for openai_compatible servers that require auth */
  apiKey?: string;
  /** Source language */
  sourceLang: string;
  /** Target language */
  targetLang: string;
  /** Optional prompt template ID */
  promptId?: string;
  /** Custom prompt content (overrides promptId) */
  customPrompt?: string;
  /** Optional character card ID for context */
  characterCardId?: string;
  /** Character card data (if using inline card) */
  characterCard?: CharacterCard;
  /** Overwrite existing translations */
  overwriteExisting: boolean;
  /** Create revision history entries */
  createRevisions: boolean;
  /** Batch size (segments per batch) */
  batchSize: number;
  /** Maximum concurrent translations */
  concurrency: number;
  /** Status to set after translation */
  targetStatus: SegmentStatus;
  /** Trim trailing punctuation from translations */
  trimTrailingPunctuation?: boolean;
}

/** Progress update during batch translation */
export interface BatchTranslationProgress {
  /** Total segments to translate */
  total: number;
  /** Segments completed */
  completed: number;
  /** Segments skipped (already translated, locked, etc.) */
  skipped: number;
  /** Segments that failed */
  failed: number;
  /** Current segment being translated */
  currentSegment?: {
    id: string;
    source: string;
    index: number;
  };
  /** Estimated time remaining in seconds */
  estimatedTimeRemaining?: number;
  /** Average time per segment in ms */
  averageTimePerSegment?: number;
}

/** Result of a single segment translation */
export interface SegmentTranslationResult {
  segmentId: string;
  success: boolean;
  translatedText?: string;
  error?: string;
  timeTaken: number; // ms
}

/** Final result of batch translation */
export interface BatchTranslationResult {
  /** Total segments processed */
  totalProcessed: number;
  /** Successfully translated */
  translated: number;
  /** Skipped (already translated, locked) */
  skipped: number;
  /** Failed translations */
  failed: number;
  /** Individual results */
  results: SegmentTranslationResult[];
  /** Total time taken in ms */
  totalTime: number;
  /** Errors encountered */
  errors: string[];
}

/** Callback for progress updates */
export type ProgressCallback = (progress: BatchTranslationProgress) => void;

/** Callback to check if cancelled */
export type CancellationCallback = () => boolean;

// =============================================================================
// Default Prompts - derived from BUILTIN_PROMPTS in promptApi
// =============================================================================

/**
 * Convert BUILTIN_PROMPTS to the batch translation format
 * Maps user_template to content and normalizes placeholder names
 */
export const DEFAULT_PROMPTS: TranslationPrompt[] = BUILTIN_PROMPTS.map((p, index) => {
  const prompt: TranslationPrompt = {
    id: p.id,
    name: p.name.replace('[Built-in] ', ''),
    // Convert placeholder format: {source_lang} -> {sourceLang}, {target_lang} -> {targetLang}
    content: p.user_template
      .replace(/{source_lang}/g, '{sourceLang}')
      .replace(/{target_lang}/g, '{targetLang}'),
    isDefault: index === 0,
  };
  if (p.system_prompt) {
    prompt.description = p.system_prompt;
  }
  return prompt;
});


// =============================================================================
// Helper Functions
// =============================================================================

/**
 * Trim trailing punctuation from translated text
 * Removes common sentence-ending punctuation like . ! ? from the end
 */
function trimTrailingPunctuation(text: string): string {
  // Common trailing punctuation marks to remove
  // Includes standard and CJK punctuation
  return text.replace(/[.!?。！？…]+$/, '').trim();
}

/**
 * Decode HTML entities that LLMs sometimes include in their output
 */
function decodeHtmlEntities(text: string): string {
  return text
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&'); // Must be last to avoid double-decoding
}

/**
 * Strip surrounding quotes that LLMs sometimes add to translations
 */
function stripSurroundingQuotes(text: string): string {
  const trimmed = text.trim();
  // Check for matching quotes at start and end
  // Includes straight quotes, CJK brackets, and curly quotes
  const quotePairs: Array<[string, string]> = [
    ['"', '"'],
    ["'", "'"],
    ['\u300C', '\u300D'], // 「  」
    ['\u300E', '\u300F'], // 『  』
    ['\u201C', '\u201D'], // "  "
    ['\u2018', '\u2019'], // '  '
  ];

  for (const [open, close] of quotePairs) {
    if (trimmed.startsWith(open) && trimmed.endsWith(close)) {
      return trimmed.slice(1, -1);
    }
  }
  return trimmed;
}

/**
 * Clean up LLM translation output
 */
function cleanTranslationOutput(text: string): string {
  let cleaned = text.trim();
  cleaned = decodeHtmlEntities(cleaned);
  cleaned = stripSurroundingQuotes(cleaned);
  return cleaned;
}

// =============================================================================
// Tauri Detection & Safe Invoke
// =============================================================================

const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

let tauriInvoke: typeof import('@tauri-apps/api/core').invoke | null = null;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!tauriInvoke) {
    const tauri = await import('@tauri-apps/api/core');
    tauriInvoke = tauri.invoke;
  }
  return tauriInvoke<T>(cmd, args);
}

const delay = (ms: number = 100) => new Promise(resolve => setTimeout(resolve, ms));

// =============================================================================
// API Functions
// =============================================================================

/**
 * Translate a single segment using a local/remote LLM
 * (Ollama or any OpenAI-compatible server, e.g. LM Studio)
 */
async function translateSegmentWithLlm(
  source: string,
  sourceLang: string,
  targetLang: string,
  endpoint: string,
  model: string,
  prompt?: string,
  characterCard?: CharacterCard,
  projectContext?: string,
  provider: 'ollama' | 'openai_compatible' = 'openai_compatible',
  apiKey?: string
): Promise<string> {
  if (isTauri()) {
    // Build the full prompt with character context if provided
    let fullPrompt = prompt || DEFAULT_PROMPTS[0]!.content;

    // Replace placeholders
    fullPrompt = fullPrompt
      .replace('{sourceLang}', sourceLang)
      .replace('{targetLang}', targetLang)
      .replace('{source}', source)
      .replace('{project_context}', projectContext || '');

    // Build character context string for {character_card} placeholder
    let characterContext = '';
    if (characterCard) {
      characterContext = `Name: ${characterCard.name}`;

      // Parse voice profile if available
      if (characterCard.voice_profile) {
        try {
          const profile = JSON.parse(characterCard.voice_profile);
          if (profile.tone) characterContext += `\nTone: ${profile.tone}`;
          if (profile.formality) characterContext += `\nFormality: ${profile.formality}`;
          if (profile.style) characterContext += `\nStyle: ${profile.style}`;
          if (profile.speechPatterns) characterContext += `\nSpeech patterns: ${profile.speechPatterns}`;
          if (profile.pronouns) characterContext += `\nPronouns: ${profile.pronouns}`;
          if (profile.sentenceEndings) characterContext += `\nSentence endings: ${profile.sentenceEndings}`;
          if (profile.notes) characterContext += `\nNotes: ${profile.notes}`;
          if (profile.traits) characterContext += `\nTraits: ${Array.isArray(profile.traits) ? profile.traits.join(', ') : profile.traits}`;
        } catch {
          // If not valid JSON, use as-is
          characterContext += `\nVoice profile: ${characterCard.voice_profile}`;
        }
      }

      if (characterCard.vocabulary_notes) {
        characterContext += `\nVocabulary notes: ${characterCard.vocabulary_notes}`;
      }

      // Replace {character_card} placeholder if present
      fullPrompt = fullPrompt.replace('{character_card}', characterContext);

      // Also prepend character context for backward compatibility (if no placeholder used)
      if (!prompt?.includes('{character_card}')) {
        fullPrompt = `Character context:\n${characterContext}\n\n${fullPrompt}`;
      }
    } else {
      // Remove the placeholder if no character card
      fullPrompt = fullPrompt.replace('{character_card}', '');
    }

    if (provider === 'openai_compatible') {
      console.log('[OpenAI-compat] Sending request:', { model, sourceLang, targetLang, prompt: fullPrompt });
      const response = await invoke<{ translated_text: string }>('translate_with_openai_compatible_prompt', {
        endpoint,
        apiKey: apiKey ?? null,
        model,
        prompt: fullPrompt,
      });
      console.log('[OpenAI-compat] Response:', response);
      return cleanTranslationOutput(response.translated_text);
    }

    console.log('[Ollama] Sending request:', { model, sourceLang, targetLang, prompt: fullPrompt });
    const response = await invoke<{ translated_text: string }>('translate_with_ollama_prompt', {
      text: source,
      sourceLang,
      targetLang,
      endpoint,
      model,
      prompt: fullPrompt,
    });
    console.log('[Ollama] Response:', response);
    return cleanTranslationOutput(response.translated_text);
  }

  // Mock response for browser mode
  await delay(200 + Math.random() * 300);
  return `[MT: ${model}] ${source}`;
}

/**
 * Run batch translation
 */
export async function translateBatch(
  options: BatchTranslationOptions,
  segments: Segment[],
  onProgress?: ProgressCallback,
  isCancelled?: CancellationCallback
): Promise<BatchTranslationResult> {
  const startTime = Date.now();
  const results: SegmentTranslationResult[] = [];
  const errors: string[] = [];

  let translated = 0;
  let skipped = 0;
  let failed = 0;

  // Filter segments based on options
  const segmentsToProcess = segments.filter(s => {
    // Skip if not in the provided list
    if (!options.segmentIds.includes(s.id)) return false;

    // Skip locked segments
    if (s.locked) {
      skipped++;
      return false;
    }

    // Skip if has translation and not overwriting
    if (!options.overwriteExisting && s.target && s.target.trim() !== '') {
      skipped++;
      return false;
    }

    return true;
  });

  const total = segmentsToProcess.length;
  const times: number[] = [];

  // Get prompt content
  let promptContent = options.customPrompt;
  if (!promptContent && options.promptId) {
    const prompt = DEFAULT_PROMPTS.find(p => p.id === options.promptId);
    promptContent = prompt?.content;
  }

  // Get character card
  let characterCard = options.characterCard;
  if (!characterCard && options.characterCardId && isTauri()) {
    const card = await invoke<CharacterCard | null>('get_character_card', { projectId: options.projectId, id: options.characterCardId });
    if (card) {
      characterCard = card;
    }
  }

  // Get project context for prompt injection
  let projectContext = '';
  if (isTauri() && options.projectId) {
    try {
      projectContext = await invoke<string>('get_project_context_for_prompt', { projectId: options.projectId });
    } catch {
      // Project context is optional, continue without it
      console.warn('[BatchMT] Could not load project context');
    }
  }

  // Process in batches with concurrency control
  for (let i = 0; i < segmentsToProcess.length; i++) {
    // Check for cancellation
    if (isCancelled?.()) {
      errors.push('Translation cancelled by user');
      break;
    }

    const segment = segmentsToProcess[i]!;
    const segmentStartTime = Date.now();

    // Report progress
    if (onProgress) {
      const avgTime = times.length > 0
        ? times.reduce((a, b) => a + b, 0) / times.length
        : 500;
      const remaining = (segmentsToProcess.length - i) * avgTime / 1000;

      onProgress({
        total,
        completed: translated + skipped + failed,
        skipped,
        failed,
        currentSegment: {
          id: segment.id,
          source: segment.source,
          index: i,
        },
        estimatedTimeRemaining: remaining,
        averageTimePerSegment: avgTime,
      });
    }

    try {
      let translatedText = await translateSegmentWithLlm(
        segment.source,
        options.sourceLang,
        options.targetLang,
        options.endpoint,
        options.modelId,
        promptContent,
        characterCard,
        projectContext,
        options.provider ?? 'openai_compatible',
        options.apiKey
      );

      // Apply post-processing
      if (options.trimTrailingPunctuation) {
        translatedText = trimTrailingPunctuation(translatedText);
      }

      // Update segment in database
      if (isTauri()) {
        console.log('[BatchMT] Updating segment:', { id: segment.id, target: translatedText, status: options.targetStatus });
        try {
          const updateResult = await invoke('update_segment_target', {
            id: segment.id,
            target: translatedText,
            status: options.targetStatus,
          });
          console.log('[BatchMT] Update result:', updateResult);
        } catch (updateErr) {
          console.error('[BatchMT] Update failed:', updateErr);
          throw updateErr;
        }

        // Create revision if enabled
        if (options.createRevisions) {
          await invoke('create_segment_revision', {
            segmentId: segment.id,
            target: translatedText,
            source: 'batch_mt',
          }).catch((revErr) => {
            console.warn('[BatchMT] Revision creation failed:', revErr);
          });
        }
      }

      const timeTaken = Date.now() - segmentStartTime;
      times.push(timeTaken);

      results.push({
        segmentId: segment.id,
        success: true,
        translatedText,
        timeTaken,
      });

      translated++;
    } catch (error) {
      const timeTaken = Date.now() - segmentStartTime;
      const errorMsg = error instanceof Error ? error.message : 'Unknown error';

      results.push({
        segmentId: segment.id,
        success: false,
        error: errorMsg,
        timeTaken,
      });

      errors.push(`Segment ${segment.segment_number + 1}: ${errorMsg}`);
      failed++;
    }
  }

  // Final progress update
  if (onProgress) {
    onProgress({
      total,
      completed: translated + skipped + failed,
      skipped,
      failed,
      estimatedTimeRemaining: 0,
    });
  }

  return {
    totalProcessed: translated + skipped + failed,
    translated,
    skipped,
    failed,
    results,
    totalTime: Date.now() - startTime,
    errors,
  };
}

/**
 * List available Ollama models
 */
export async function listOllamaModels(endpoint: string): Promise<LlmModelInfo[]> {
  if (isTauri()) {
    return invoke('list_ollama_server_models', { endpoint });
  }

  // Mock data for browser mode
  await delay(200);
  return [
    {
      name: 'translategemma:latest',
      displayName: 'TranslateGemma',
      size: '3.8B',
      modifiedAt: new Date().toISOString(),
      isLoaded: true,
    },
    {
      name: 'llama3.1:latest',
      displayName: 'Llama 3.1',
      size: '8B',
      modifiedAt: new Date().toISOString(),
      isLoaded: false,
    },
    {
      name: 'mistral:latest',
      displayName: 'Mistral',
      size: '7B',
      modifiedAt: new Date().toISOString(),
      isLoaded: false,
    },
    {
      name: 'qwen2:latest',
      displayName: 'Qwen 2',
      size: '7B',
      modifiedAt: new Date().toISOString(),
      isLoaded: false,
    },
  ];
}

export interface LlmModelInfo {
  name: string;
  displayName?: string;
  size?: string;
  modifiedAt?: string;
  isLoaded?: boolean;
}

/**
 * Check Ollama server status
 */
export async function checkOllamaStatus(_endpoint: string): Promise<{ running: boolean; version?: string }> {
  if (isTauri()) {
    try {
      const result = await invoke<{ running: boolean; version?: string }>('detect_ollama_server');
      return result;
    } catch {
      return { running: false };
    }
  }

  // Mock for browser mode
  await delay(100);
  return { running: true, version: '0.1.0' };
}

/**
 * Get saved prompts (from local storage or database)
 */
export function getSavedPrompts(): TranslationPrompt[] {
  // In a real implementation, this would load from the database
  // For now, return default prompts plus any from localStorage
  try {
    const saved = localStorage.getItem('housecat-custom-prompts');
    if (saved) {
      const customPrompts = JSON.parse(saved) as TranslationPrompt[];
      return [...DEFAULT_PROMPTS, ...customPrompts];
    }
  } catch {
    // Ignore localStorage errors
  }
  return DEFAULT_PROMPTS;
}

/**
 * Save a custom prompt
 */
export function saveCustomPrompt(prompt: Omit<TranslationPrompt, 'id'>): TranslationPrompt {
  const newPrompt: TranslationPrompt = {
    ...prompt,
    id: `custom-${Date.now()}`,
  };

  try {
    const saved = localStorage.getItem('housecat-custom-prompts');
    const existing = saved ? JSON.parse(saved) as TranslationPrompt[] : [];
    existing.push(newPrompt);
    localStorage.setItem('housecat-custom-prompts', JSON.stringify(existing));
  } catch {
    // Ignore localStorage errors
  }

  return newPrompt;
}

/**
 * Get character cards from the database
 */
export async function getCharacterCards(projectId: string): Promise<CharacterCard[]> {
  if (isTauri()) {
    return invoke<CharacterCard[]>('list_character_cards', { projectId, groupId: null });
  }
  // Return empty array in browser mode
  return [];
}

export const batchTranslationApi = {
  translateBatch,
  listOllamaModels,
  checkOllamaStatus,
  getSavedPrompts,
  saveCustomPrompt,
  getCharacterCards,
  DEFAULT_PROMPTS,
};

export default batchTranslationApi;
