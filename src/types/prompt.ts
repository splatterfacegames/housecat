/**
 * Translation Prompt Types
 *
 * Types for managing translation prompts used with MT providers.
 */

/**
 * Target model type for prompts
 * - translategemma: Optimized for TranslateGemma models
 * - gemma4: Optimized for Gemma 4 models
 * - any: Generic prompt that works with any model
 */
export type ModelTarget = 'translategemma' | 'gemma4' | 'any';

/**
 * Translation prompt definition
 */
export interface TranslationPrompt {
  /** Unique identifier */
  id: string;
  /** Human-readable name */
  name: string;
  /** Version number (increments on each update) */
  version: number;
  /** Target model type */
  model_target: ModelTarget;
  /** System prompt for the LLM */
  system_prompt: string;
  /** User message template with placeholders */
  user_template: string;
  /** IDs of character cards to use for persona context */
  character_card_ids: string[];
  /** Parent prompt ID (for version tracking) */
  parent_id: string | null;
  /** Whether this is a built-in prompt (cannot be edited/deleted, only duplicated) */
  is_builtin?: boolean;
  /** Creation timestamp */
  created_at: string;
  /** Last update timestamp */
  updated_at: string;
}

/**
 * Input for creating a new prompt
 */
export interface CreatePromptInput {
  name: string;
  model_target: ModelTarget;
  system_prompt: string;
  user_template: string;
  character_card_ids: string[];
}

/**
 * Input for updating an existing prompt
 */
export interface UpdatePromptInput {
  id: string;
  name?: string;
  model_target?: ModelTarget;
  system_prompt?: string;
  user_template?: string;
  character_card_ids?: string[];
}

/**
 * Available template placeholders
 */
export const TEMPLATE_PLACEHOLDERS = [
  { key: '{source}', description: 'Source text to translate' },
  { key: '{target}', description: 'Target text (for revision prompts)' },
  { key: '{project_context}', description: 'Project context (game info, style guidelines, etc.)' },
  { key: '{character}', description: 'Character persona from character card' },
  { key: '{character_card}', description: 'Full character card details' },
  { key: '{context_before}', description: 'Preceding segment(s) for context' },
  { key: '{context_after}', description: 'Following segment(s) for context' },
  { key: '{source_lang}', description: 'Source language name' },
  { key: '{target_lang}', description: 'Target language name' },
  { key: '{glossary}', description: 'Relevant glossary terms' },
] as const;

/**
 * Model target display names
 */
export const MODEL_TARGET_LABELS: Record<ModelTarget, string> = {
  translategemma: 'TranslateGemma',
  gemma4: 'Gemma 4',
  any: 'Any Model',
};
