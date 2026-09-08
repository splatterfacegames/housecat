/**
 * Prompt API
 *
 * API bindings for translation prompt management.
 * In browser mode, provides mock data for UI development.
 */

import type {
  TranslationPrompt,
  ModelTarget,
} from '../types/prompt';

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
// Built-in Prompts (always available, can be duplicated but not edited/deleted)
// =============================================================================

export const BUILTIN_PROMPTS: TranslationPrompt[] = [
  {
    id: 'builtin-default',
    name: '[Built-in] Default Translation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a professional translator. Translate the following text accurately while preserving the original meaning, tone, and style.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate the following text from {source_lang} to {target_lang}:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text. Do not include any explanations, notes, or the original text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-translategemma',
    name: '[Built-in] TranslateGemma',
    version: 1,
    model_target: 'translategemma',
    system_prompt: '',
    user_template: '<2{target_lang}>{source}',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-formal',
    name: '[Built-in] Formal Translation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a professional translator specializing in formal and business communications. Use formal language and maintain a professional tone throughout.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate the following text from {source_lang} to {target_lang} using formal language:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text. Do not include any explanations.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-casual',
    name: '[Built-in] Casual Translation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a translator who specializes in casual, conversational content. Use natural, everyday language.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate the following text from {source_lang} to {target_lang} using casual, conversational language:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-literary',
    name: '[Built-in] Literary Translation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a literary translator. Preserve the artistic style, metaphors, cultural nuances, and emotional impact of the original text.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate the following literary text from {source_lang} to {target_lang}, preserving the artistic style and emotional impact:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-technical',
    name: '[Built-in] Technical Documentation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a technical translator. Translate documentation accurately, preserving code snippets, variable names, and technical terminology.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate this technical content from {source_lang} to {target_lang}:\n\n{source}\n\nIMPORTANT: Preserve all code, variable names, and technical terms. Return ONLY the translated text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-game',
    name: '[Built-in] Game Localization',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a game localization specialist. Translate game content while considering character voice, context, and player experience. Adapt cultural references appropriately.',
    user_template: 'Project Context:\n{project_context}\n\nTranslate the following game text from {source_lang} to {target_lang}. Consider character voice and player experience:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
  {
    id: 'builtin-character',
    name: '[Built-in] Character + Context',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a translator who pays careful attention to character voice and personality. Translate text while maintaining the character\'s unique speech patterns and personality.',
    user_template: 'Project Context:\n{project_context}\n\nCharacter:\n{character_card}\n\nTranslate the following from {source_lang} to {target_lang}, matching the character\'s voice:\n\n{source}\n\nIMPORTANT: Return ONLY the translated text.',
    character_card_ids: [],
    parent_id: null,
    is_builtin: true,
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
  },
];

// Mock data for browser mode (includes built-in + some custom examples)
const mockPrompts: TranslationPrompt[] = [
  ...BUILTIN_PROMPTS,
];

// =============================================================================
// Prompt API
// =============================================================================

export const promptApi = {
  /**
   * List all prompts (latest versions only by default)
   * Includes built-in prompts merged with user-created prompts from database
   */
  listPrompts: async (): Promise<TranslationPrompt[]> => {
    if (isTauri()) {
      try {
        const dbPrompts = await invoke<TranslationPrompt[]>('list_prompts');
        // Merge built-in prompts with database prompts (built-in first)
        return [...BUILTIN_PROMPTS, ...dbPrompts];
      } catch {
        // If database fails, still show built-in prompts
        return BUILTIN_PROMPTS;
      }
    }
    await delay(150);
    // Return only latest versions (those not referenced as parent_id by others)
    const parentIds = new Set(mockPrompts.filter(p => p.parent_id).map(p => p.parent_id));
    return mockPrompts.filter(p => !parentIds.has(p.id));
  },

  /**
   * Get a single prompt by ID
   */
  getPrompt: async (id: string): Promise<TranslationPrompt> => {
    if (isTauri()) {
      return invoke('get_prompt', { id });
    }
    await delay();
    const prompt = mockPrompts.find(p => p.id === id);
    if (!prompt) {
      throw new Error(`Prompt not found: ${id}`);
    }
    return prompt;
  },

  /**
   * Get all versions of a prompt by name
   */
  getPromptVersions: async (name: string): Promise<TranslationPrompt[]> => {
    if (isTauri()) {
      return invoke('get_prompt_versions', { name });
    }
    await delay();
    return mockPrompts
      .filter(p => p.name === name)
      .sort((a, b) => b.version - a.version);
  },

  /**
   * Create a new prompt
   */
  createPrompt: async (
    name: string,
    modelTarget: ModelTarget,
    systemPrompt: string,
    userTemplate: string,
    characterCardIds: string[] = []
  ): Promise<TranslationPrompt> => {
    if (isTauri()) {
      return invoke('create_prompt', {
        name,
        modelTarget,
        systemPrompt,
        userTemplate,
        characterCardIds,
      });
    }
    await delay(200);
    const newPrompt: TranslationPrompt = {
      id: `prompt-${Date.now()}`,
      name,
      version: 1,
      model_target: modelTarget,
      system_prompt: systemPrompt,
      user_template: userTemplate,
      character_card_ids: characterCardIds,
      parent_id: null,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    mockPrompts.push(newPrompt);
    return newPrompt;
  },

  /**
   * Update an existing prompt (creates a new version)
   */
  updatePrompt: async (
    id: string,
    name?: string,
    modelTarget?: ModelTarget,
    systemPrompt?: string,
    userTemplate?: string,
    characterCardIds?: string[]
  ): Promise<TranslationPrompt> => {
    if (isTauri()) {
      return invoke('update_prompt', {
        id,
        name,
        modelTarget,
        systemPrompt,
        userTemplate,
        characterCardIds,
      });
    }
    await delay(200);
    const existing = mockPrompts.find(p => p.id === id);
    if (!existing) {
      throw new Error(`Prompt not found: ${id}`);
    }
    // Create new version
    const newVersion: TranslationPrompt = {
      id: `prompt-${Date.now()}`,
      name: name ?? existing.name,
      version: existing.version + 1,
      model_target: modelTarget ?? existing.model_target,
      system_prompt: systemPrompt ?? existing.system_prompt,
      user_template: userTemplate ?? existing.user_template,
      character_card_ids: characterCardIds ?? existing.character_card_ids,
      parent_id: existing.id,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    mockPrompts.push(newVersion);
    return newVersion;
  },

  /**
   * Delete a prompt and all its versions
   */
  deletePrompt: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_prompt', { id });
    }
    await delay(150);
    const prompt = mockPrompts.find(p => p.id === id);
    if (!prompt) return;

    // Find all versions with the same name and delete them
    const toDelete = mockPrompts.filter(p => p.name === prompt.name);
    toDelete.forEach(p => {
      const idx = mockPrompts.indexOf(p);
      if (idx >= 0) mockPrompts.splice(idx, 1);
    });
  },

  /**
   * Duplicate a prompt with a new name
   */
  duplicatePrompt: async (id: string, newName: string): Promise<TranslationPrompt> => {
    if (isTauri()) {
      return invoke('duplicate_prompt', { id, newName });
    }
    await delay(200);
    const existing = mockPrompts.find(p => p.id === id);
    if (!existing) {
      throw new Error(`Prompt not found: ${id}`);
    }
    const duplicate: TranslationPrompt = {
      id: `prompt-${Date.now()}`,
      name: newName,
      version: 1,
      model_target: existing.model_target,
      system_prompt: existing.system_prompt,
      user_template: existing.user_template,
      character_card_ids: [...existing.character_card_ids],
      parent_id: null,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    mockPrompts.push(duplicate);
    return duplicate;
  },
};

export default promptApi;
