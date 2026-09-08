/**
 * Character Card Store
 *
 * Manages character card state including groups and cards.
 * Character cards are stored per-project in the file system.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type {
  CharacterCard,
  CharacterCardGroup,
  VoiceProfile,
} from '../types/characterCard';
import { characterCardApi } from '../lib/characterCardApi';

interface CharacterCardState {
  // Current project context
  projectId: string | null;

  // State
  groups: CharacterCardGroup[];
  cards: CharacterCard[];
  selectedGroupId: string | null;
  selectedCard: CharacterCard | null;
  isLoading: boolean;
  error: string | null;

  // Editor state
  editorOpen: boolean;
  editingCard: CharacterCard | null;

  // Actions - Project context
  setProjectId: (projectId: string | null) => void;

  // Actions - Groups
  loadGroups: () => Promise<void>;
  createGroup: (name: string, description: string) => Promise<CharacterCardGroup>;
  updateGroup: (id: string, name: string, description: string) => Promise<void>;
  deleteGroup: (id: string) => Promise<void>;
  selectGroup: (groupId: string | null) => void;

  // Actions - Cards
  loadCards: (groupId?: string) => Promise<void>;
  createCard: (
    groupId: string | null,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ) => Promise<CharacterCard>;
  updateCard: (
    id: string,
    groupId: string | null,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ) => Promise<void>;
  deleteCard: (id: string) => Promise<void>;
  selectCard: (card: CharacterCard | null) => void;

  // Actions - Editor
  openEditor: (card?: CharacterCard) => void;
  closeEditor: () => void;

  // Actions - Import
  importCard: (
    sourceProjectId: string,
    cardId: string,
    targetGroupId?: string
  ) => Promise<CharacterCard>;

  // Utility
  clearError: () => void;
}

export const useCharacterCardStore = create<CharacterCardState>()(
  devtools(
    (set, get) => ({
      // Initial state
      projectId: null,
      groups: [],
      cards: [],
      selectedGroupId: null,
      selectedCard: null,
      isLoading: false,
      error: null,
      editorOpen: false,
      editingCard: null,

      // ===========================================================================
      // Project Context
      // ===========================================================================

      setProjectId: (projectId) => {
        set({ projectId, groups: [], cards: [], selectedGroupId: null, selectedCard: null });
        if (projectId) {
          get().loadGroups();
          get().loadCards();
        }
      },

      // ===========================================================================
      // Group Actions
      // ===========================================================================

      loadGroups: async () => {
        const { projectId } = get();
        if (!projectId) return;

        set({ isLoading: true, error: null });
        try {
          const groups = await characterCardApi.listGroups(projectId);
          set({ groups, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load groups',
            isLoading: false,
          });
        }
      },

      createGroup: async (name, description) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          const group = await characterCardApi.createGroup(projectId, name, description);
          set((state) => ({
            groups: [...state.groups, group],
            isLoading: false,
          }));
          return group;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create group',
            isLoading: false,
          });
          throw error;
        }
      },

      updateGroup: async (id, name, description) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          await characterCardApi.updateGroup(projectId, id, name, description);
          set((state) => ({
            groups: state.groups.map((g) =>
              g.id === id
                ? { ...g, name, description, updatedAt: new Date().toISOString() }
                : g
            ),
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update group',
            isLoading: false,
          });
          throw error;
        }
      },

      deleteGroup: async (id) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          await characterCardApi.deleteGroup(projectId, id);
          set((state) => ({
            groups: state.groups.filter((g) => g.id !== id),
            cards: state.cards.filter((c) => c.groupId !== id),
            selectedGroupId: state.selectedGroupId === id ? null : state.selectedGroupId,
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete group',
            isLoading: false,
          });
          throw error;
        }
      },

      selectGroup: (groupId) => {
        set({ selectedGroupId: groupId, selectedCard: null });
        get().loadCards(groupId || undefined);
      },

      // ===========================================================================
      // Card Actions
      // ===========================================================================

      loadCards: async (groupId) => {
        const { projectId } = get();
        if (!projectId) return;

        set({ isLoading: true, error: null });
        try {
          const cards = await characterCardApi.listCards(projectId, groupId);
          set({ cards, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load cards',
            isLoading: false,
          });
        }
      },

      createCard: async (groupId, name, voiceProfile, vocabularyNotes, exampleSegmentIds) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          const card = await characterCardApi.createCard(
            projectId,
            groupId,
            name,
            voiceProfile,
            vocabularyNotes,
            exampleSegmentIds
          );
          set((state) => ({
            cards: [...state.cards, card],
            isLoading: false,
          }));
          return card;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create card',
            isLoading: false,
          });
          throw error;
        }
      },

      updateCard: async (id, groupId, name, voiceProfile, vocabularyNotes, exampleSegmentIds) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          await characterCardApi.updateCard(
            projectId,
            id,
            groupId,
            name,
            voiceProfile,
            vocabularyNotes,
            exampleSegmentIds
          );
          set((state) => ({
            cards: state.cards.map((c) =>
              c.id === id
                ? {
                    ...c,
                    groupId: groupId || '',
                    name,
                    voiceProfile,
                    vocabularyNotes,
                    exampleSegmentIds,
                    updatedAt: new Date().toISOString(),
                  }
                : c
            ),
            selectedCard:
              state.selectedCard?.id === id
                ? {
                    ...state.selectedCard,
                    groupId: groupId || '',
                    name,
                    voiceProfile,
                    vocabularyNotes,
                    exampleSegmentIds,
                    updatedAt: new Date().toISOString(),
                  }
                : state.selectedCard,
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update card',
            isLoading: false,
          });
          throw error;
        }
      },

      deleteCard: async (id) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          await characterCardApi.deleteCard(projectId, id);
          set((state) => ({
            cards: state.cards.filter((c) => c.id !== id),
            selectedCard: state.selectedCard?.id === id ? null : state.selectedCard,
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete card',
            isLoading: false,
          });
          throw error;
        }
      },

      selectCard: (card) => {
        set({ selectedCard: card });
      },

      // ===========================================================================
      // Editor Actions
      // ===========================================================================

      openEditor: (card) => {
        set({ editorOpen: true, editingCard: card || null });
      },

      closeEditor: () => {
        set({ editorOpen: false, editingCard: null });
      },

      // ===========================================================================
      // Import Actions
      // ===========================================================================

      importCard: async (sourceProjectId, cardId, targetGroupId) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          const card = await characterCardApi.importCard(
            sourceProjectId,
            projectId,
            cardId,
            targetGroupId
          );
          set((state) => ({
            cards: [...state.cards, card],
            isLoading: false,
          }));
          return card;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to import card',
            isLoading: false,
          });
          throw error;
        }
      },

      // ===========================================================================
      // Utility
      // ===========================================================================

      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'character-card-store' }
  )
);
