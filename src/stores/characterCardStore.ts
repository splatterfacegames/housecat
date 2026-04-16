/**
 * Character Card Store
 *
 * Manages character card state including groups, cards,
 * and project assignments.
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

  // Actions - Groups
  loadGroups: () => Promise<void>;
  createGroup: (name: string, description: string) => Promise<CharacterCardGroup>;
  updateGroup: (id: string, name: string, description: string) => Promise<void>;
  deleteGroup: (id: string) => Promise<void>;
  selectGroup: (groupId: string | null) => void;

  // Actions - Cards
  loadCards: (groupId?: string) => Promise<void>;
  createCard: (
    groupId: string,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ) => Promise<CharacterCard>;
  updateCard: (
    id: string,
    groupId?: string,
    name?: string,
    voiceProfile?: VoiceProfile,
    vocabularyNotes?: string,
    exampleSegmentIds?: string[]
  ) => Promise<void>;
  deleteCard: (id: string) => Promise<void>;
  selectCard: (card: CharacterCard | null) => void;

  // Actions - Editor
  openEditor: (card?: CharacterCard) => void;
  closeEditor: () => void;

  // Actions - Project assignments
  assignToProject: (projectId: string, cardId: string) => Promise<void>;
  unassignFromProject: (projectId: string, cardId: string) => Promise<void>;
  loadProjectCards: (projectId: string) => Promise<CharacterCard[]>;

  // Utility
  clearError: () => void;
}

export const useCharacterCardStore = create<CharacterCardState>()(
  devtools(
    (set, get) => ({
      // Initial state
      groups: [],
      cards: [],
      selectedGroupId: null,
      selectedCard: null,
      isLoading: false,
      error: null,
      editorOpen: false,
      editingCard: null,

      // ===========================================================================
      // Group Actions
      // ===========================================================================

      loadGroups: async () => {
        set({ isLoading: true, error: null });
        try {
          const groups = await characterCardApi.listGroups();
          set({ groups, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load groups',
            isLoading: false,
          });
        }
      },

      createGroup: async (name, description) => {
        set({ isLoading: true, error: null });
        try {
          const group = await characterCardApi.createGroup(name, description);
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
        set({ isLoading: true, error: null });
        try {
          await characterCardApi.updateGroup(id, name, description);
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
        set({ isLoading: true, error: null });
        try {
          await characterCardApi.deleteGroup(id);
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
        // Load cards for the selected group
        if (groupId) {
          get().loadCards(groupId);
        } else {
          get().loadCards();
        }
      },

      // ===========================================================================
      // Card Actions
      // ===========================================================================

      loadCards: async (groupId) => {
        set({ isLoading: true, error: null });
        try {
          const cards = await characterCardApi.listCards(groupId);
          set({ cards, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load cards',
            isLoading: false,
          });
        }
      },

      createCard: async (groupId, name, voiceProfile, vocabularyNotes, exampleSegmentIds) => {
        set({ isLoading: true, error: null });
        try {
          const card = await characterCardApi.createCard(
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
        set({ isLoading: true, error: null });
        try {
          await characterCardApi.updateCard(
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
                    ...(groupId !== undefined && { groupId }),
                    ...(name !== undefined && { name }),
                    ...(voiceProfile !== undefined && { voiceProfile }),
                    ...(vocabularyNotes !== undefined && { vocabularyNotes }),
                    ...(exampleSegmentIds !== undefined && { exampleSegmentIds }),
                    updatedAt: new Date().toISOString(),
                  }
                : c
            ),
            selectedCard:
              state.selectedCard?.id === id
                ? {
                    ...state.selectedCard,
                    ...(groupId !== undefined && { groupId }),
                    ...(name !== undefined && { name }),
                    ...(voiceProfile !== undefined && { voiceProfile }),
                    ...(vocabularyNotes !== undefined && { vocabularyNotes }),
                    ...(exampleSegmentIds !== undefined && { exampleSegmentIds }),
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
        set({ isLoading: true, error: null });
        try {
          await characterCardApi.deleteCard(id);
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
      // Project Assignment Actions
      // ===========================================================================

      assignToProject: async (projectId, cardId) => {
        set({ error: null });
        try {
          await characterCardApi.assignToProject(projectId, cardId);
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to assign card to project',
          });
          throw error;
        }
      },

      unassignFromProject: async (projectId, cardId) => {
        set({ error: null });
        try {
          await characterCardApi.unassignFromProject(projectId, cardId);
        } catch (error) {
          set({
            error:
              error instanceof Error ? error.message : 'Failed to unassign card from project',
          });
          throw error;
        }
      },

      loadProjectCards: async (projectId) => {
        try {
          return await characterCardApi.getProjectCards(projectId);
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load project cards',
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
