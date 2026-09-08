/**
 * Prompt Store
 *
 * Manages translation prompt state including CRUD operations,
 * filtering, and version history.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { TranslationPrompt, ModelTarget } from '../types/prompt';
import { promptApi } from '../lib/promptApi';

interface PromptState {
  // State
  prompts: TranslationPrompt[];
  selectedPrompt: TranslationPrompt | null;
  promptVersions: TranslationPrompt[];
  isLoading: boolean;
  isSaving: boolean;
  error: string | null;

  // Filters
  searchQuery: string;
  modelTargetFilter: ModelTarget | 'all';

  // Actions
  loadPrompts: () => Promise<void>;
  selectPrompt: (prompt: TranslationPrompt | null) => void;
  loadVersions: (name: string) => Promise<void>;
  clearVersions: () => void;

  createPrompt: (
    name: string,
    modelTarget: ModelTarget,
    systemPrompt: string,
    userTemplate: string,
    characterCardIds?: string[]
  ) => Promise<TranslationPrompt>;

  updatePrompt: (
    id: string,
    name?: string,
    modelTarget?: ModelTarget,
    systemPrompt?: string,
    userTemplate?: string,
    characterCardIds?: string[]
  ) => Promise<TranslationPrompt>;

  deletePrompt: (id: string) => Promise<void>;
  duplicatePrompt: (id: string, newName: string) => Promise<TranslationPrompt>;

  // Filter actions
  setSearchQuery: (query: string) => void;
  setModelTargetFilter: (target: ModelTarget | 'all') => void;

  // Computed
  getFilteredPrompts: () => TranslationPrompt[];

  // Utility
  clearError: () => void;
}

export const usePromptStore = create<PromptState>()(
  devtools(
    (set, get) => ({
      // Initial state
      prompts: [],
      selectedPrompt: null,
      promptVersions: [],
      isLoading: false,
      isSaving: false,
      error: null,
      searchQuery: '',
      modelTargetFilter: 'all',

      // Load all prompts
      loadPrompts: async () => {
        set({ isLoading: true, error: null });
        try {
          const prompts = await promptApi.listPrompts();
          set({ prompts, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load prompts',
            isLoading: false,
          });
        }
      },

      // Select a prompt
      selectPrompt: (prompt) => {
        set({ selectedPrompt: prompt });
        if (prompt) {
          get().loadVersions(prompt.name);
        } else {
          set({ promptVersions: [] });
        }
      },

      // Load version history for a prompt
      loadVersions: async (name) => {
        try {
          const versions = await promptApi.getPromptVersions(name);
          set({ promptVersions: versions });
        } catch (error) {
          console.error('Failed to load prompt versions:', error);
          set({ promptVersions: [] });
        }
      },

      // Clear version history
      clearVersions: () => {
        set({ promptVersions: [] });
      },

      // Create a new prompt
      createPrompt: async (name, modelTarget, systemPrompt, userTemplate, characterCardIds = []) => {
        set({ isSaving: true, error: null });
        try {
          const prompt = await promptApi.createPrompt(
            name,
            modelTarget,
            systemPrompt,
            userTemplate,
            characterCardIds
          );
          set((state) => ({
            prompts: [...state.prompts, prompt],
            isSaving: false,
          }));
          return prompt;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create prompt',
            isSaving: false,
          });
          throw error;
        }
      },

      // Update an existing prompt (creates new version)
      updatePrompt: async (id, name, modelTarget, systemPrompt, userTemplate, characterCardIds) => {
        set({ isSaving: true, error: null });
        try {
          const newVersion = await promptApi.updatePrompt(
            id,
            name,
            modelTarget,
            systemPrompt,
            userTemplate,
            characterCardIds
          );
          // Replace the old version in the list with the new one
          set((state) => ({
            prompts: state.prompts.map((p) =>
              p.id === id ? newVersion : p
            ),
            selectedPrompt: state.selectedPrompt?.id === id ? newVersion : state.selectedPrompt,
            isSaving: false,
          }));
          // Reload versions if viewing this prompt
          const { selectedPrompt } = get();
          if (selectedPrompt && selectedPrompt.name === newVersion.name) {
            await get().loadVersions(newVersion.name);
          }
          return newVersion;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update prompt',
            isSaving: false,
          });
          throw error;
        }
      },

      // Delete a prompt
      deletePrompt: async (id) => {
        set({ isLoading: true, error: null });
        try {
          await promptApi.deletePrompt(id);
          set((state) => ({
            prompts: state.prompts.filter((p) => p.id !== id),
            selectedPrompt: state.selectedPrompt?.id === id ? null : state.selectedPrompt,
            promptVersions: [],
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete prompt',
            isLoading: false,
          });
          throw error;
        }
      },

      // Duplicate a prompt
      duplicatePrompt: async (id, newName) => {
        set({ isSaving: true, error: null });
        try {
          const duplicate = await promptApi.duplicatePrompt(id, newName);
          set((state) => ({
            prompts: [...state.prompts, duplicate],
            isSaving: false,
          }));
          return duplicate;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to duplicate prompt',
            isSaving: false,
          });
          throw error;
        }
      },

      // Filter actions
      setSearchQuery: (query) => set({ searchQuery: query }),
      setModelTargetFilter: (target) => set({ modelTargetFilter: target }),

      // Get filtered prompts
      getFilteredPrompts: () => {
        const { prompts, searchQuery, modelTargetFilter } = get();
        return prompts.filter((prompt) => {
          // Filter by search query
          if (searchQuery) {
            const query = searchQuery.toLowerCase();
            const matchesName = prompt.name.toLowerCase().includes(query);
            const matchesSystem = prompt.system_prompt.toLowerCase().includes(query);
            const matchesTemplate = prompt.user_template.toLowerCase().includes(query);
            if (!matchesName && !matchesSystem && !matchesTemplate) {
              return false;
            }
          }

          // Filter by model target
          if (modelTargetFilter !== 'all' && prompt.model_target !== modelTargetFilter) {
            return false;
          }

          return true;
        });
      },

      // Clear error
      clearError: () => set({ error: null }),
    }),
    { name: 'prompt-store' }
  )
);
