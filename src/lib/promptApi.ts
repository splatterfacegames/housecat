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
// Mock Data
// =============================================================================

const mockPrompts: TranslationPrompt[] = [
  {
    id: 'prompt-1',
    name: 'Default Translation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a professional translator. Translate the following text accurately while preserving the original meaning, tone, and style.',
    user_template: 'Translate the following text from {source_lang} to {target_lang}:\n\n{source}',
    character_card_ids: [],
    parent_id: null,
    created_at: new Date(Date.now() - 7 * 24 * 60 * 60 * 1000).toISOString(),
    updated_at: new Date(Date.now() - 7 * 24 * 60 * 60 * 1000).toISOString(),
  },
  {
    id: 'prompt-2',
    name: 'TranslateGemma Optimized',
    version: 2,
    model_target: 'translategemma',
    system_prompt: '',
    user_template: '<2{target_lang}>{source}',
    character_card_ids: [],
    parent_id: 'prompt-2-v1',
    created_at: new Date(Date.now() - 3 * 24 * 60 * 60 * 1000).toISOString(),
    updated_at: new Date(Date.now() - 1 * 24 * 60 * 60 * 1000).toISOString(),
  },
  {
    id: 'prompt-2-v1',
    name: 'TranslateGemma Optimized',
    version: 1,
    model_target: 'translategemma',
    system_prompt: '',
    user_template: '<2{target_lang}> {source}',
    character_card_ids: [],
    parent_id: null,
    created_at: new Date(Date.now() - 5 * 24 * 60 * 60 * 1000).toISOString(),
    updated_at: new Date(Date.now() - 5 * 24 * 60 * 60 * 1000).toISOString(),
  },
  {
    id: 'prompt-3',
    name: 'Creative Writing',
    version: 1,
    model_target: 'gemma4',
    system_prompt: 'You are a creative translator specializing in literary and creative content. Preserve the artistic intent while adapting cultural references for the target audience.',
    user_template: 'Context before:\n{context_before}\n\nTranslate this from {source_lang} to {target_lang}, maintaining the creative style:\n\n{source}\n\nContext after:\n{context_after}',
    character_card_ids: ['char-1'],
    parent_id: null,
    created_at: new Date(Date.now() - 2 * 24 * 60 * 60 * 1000).toISOString(),
    updated_at: new Date(Date.now() - 2 * 24 * 60 * 60 * 1000).toISOString(),
  },
  {
    id: 'prompt-4',
    name: 'Technical Documentation',
    version: 1,
    model_target: 'any',
    system_prompt: 'You are a technical translator. Translate technical documentation accurately, preserving code snippets, variable names, and technical terminology. Use the provided glossary for consistency.',
    user_template: 'Glossary terms:\n{glossary}\n\nTranslate this technical content from {source_lang} to {target_lang}:\n\n{source}',
    character_card_ids: [],
    parent_id: null,
    created_at: new Date(Date.now() - 1 * 24 * 60 * 60 * 1000).toISOString(),
    updated_at: new Date(Date.now() - 1 * 24 * 60 * 60 * 1000).toISOString(),
  },
];

// =============================================================================
// Prompt API
// =============================================================================

export const promptApi = {
  /**
   * List all prompts (latest versions only by default)
   */
  listPrompts: async (): Promise<TranslationPrompt[]> => {
    if (isTauri()) {
      return invoke('list_prompts');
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
