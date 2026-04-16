/**
 * Character Card API
 *
 * API bindings for character card management.
 * Provides type-safe wrappers around Tauri IPC commands.
 */

import type {
  CharacterCard,
  CharacterCardGroup,
  VoiceProfile,
} from '../types/characterCard';

// =============================================================================
// Tauri Detection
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

const mockGroups: CharacterCardGroup[] = [
  {
    id: 'group-1',
    name: 'Fantasy RPG Project',
    description: 'Character voices for the fantasy RPG localization',
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  },
  {
    id: 'group-2',
    name: 'Visual Novel Series',
    description: 'Characters from the romance visual novel',
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  },
];

const mockCards: CharacterCard[] = [
  {
    id: 'card-1',
    groupId: 'group-1',
    name: 'Sir Reginald',
    voiceProfile: {
      formality: 'formal',
      speechPatterns: 'Uses archaic language, speaks in third person occasionally',
      pronouns: 'he/him',
      sentenceEndings: 'Often ends with "indeed" or "verily"',
      notes: 'Noble knight, very proper and traditional',
    },
    vocabularyNotes: 'Avoid modern slang. Use "thou/thee" sparingly for emphasis.',
    exampleSegmentIds: ['seg-1', 'seg-5'],
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  },
  {
    id: 'card-2',
    groupId: 'group-1',
    name: 'Spark the Goblin',
    voiceProfile: {
      formality: 'very_informal',
      speechPatterns: 'Short sentences, drops articles, excited tone',
      pronouns: 'they/them',
      sentenceEndings: 'Often ends with exclamations',
      notes: 'Hyperactive goblin merchant, always enthusiastic',
    },
    vocabularyNotes: 'Use broken grammar intentionally. Lots of energy!',
    exampleSegmentIds: [],
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  },
  {
    id: 'card-3',
    groupId: 'group-2',
    name: 'Sakura Tanaka',
    voiceProfile: {
      formality: 'neutral',
      speechPatterns: 'Thoughtful pauses, gentle tone',
      pronouns: 'she/her',
      sentenceEndings: 'Soft endings, occasional trailing off...',
      notes: 'Shy librarian, becomes more confident as story progresses',
    },
    vocabularyNotes: 'Use softer vocabulary. Avoid aggressive language.',
    exampleSegmentIds: ['seg-10'],
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  },
];

// Track project assignments
const mockProjectAssignments: Map<string, string[]> = new Map();

// =============================================================================
// Character Card Group API
// =============================================================================

export const characterCardApi = {
  // ===========================================================================
  // Group Operations
  // ===========================================================================

  /**
   * List all character card groups
   */
  listGroups: async (): Promise<CharacterCardGroup[]> => {
    if (isTauri()) {
      return invoke('list_character_card_groups');
    }
    await delay();
    return [...mockGroups];
  },

  /**
   * Create a new character card group
   */
  createGroup: async (
    name: string,
    description: string
  ): Promise<CharacterCardGroup> => {
    if (isTauri()) {
      return invoke('create_character_card_group', { name, description });
    }
    await delay(200);
    const group: CharacterCardGroup = {
      id: `group-${Date.now()}`,
      name,
      description,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
    };
    mockGroups.push(group);
    return group;
  },

  /**
   * Update an existing character card group
   */
  updateGroup: async (
    id: string,
    name: string,
    description: string
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_character_card_group', { id, name, description });
    }
    await delay();
    const idx = mockGroups.findIndex(g => g.id === id);
    if (idx >= 0) {
      mockGroups[idx] = {
        ...mockGroups[idx]!,
        name,
        description,
        updatedAt: new Date().toISOString(),
      };
    }
  },

  /**
   * Delete a character card group and all its cards
   */
  deleteGroup: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_character_card_group', { id });
    }
    await delay();
    const idx = mockGroups.findIndex(g => g.id === id);
    if (idx >= 0) {
      mockGroups.splice(idx, 1);
      // Remove all cards in this group
      const cardsToRemove = mockCards.filter(c => c.groupId === id);
      cardsToRemove.forEach(card => {
        const cardIdx = mockCards.findIndex(c => c.id === card.id);
        if (cardIdx >= 0) mockCards.splice(cardIdx, 1);
      });
    }
  },

  // ===========================================================================
  // Card Operations
  // ===========================================================================

  /**
   * List character cards, optionally filtered by group
   */
  listCards: async (groupId?: string): Promise<CharacterCard[]> => {
    if (isTauri()) {
      return invoke('list_character_cards', { groupId });
    }
    await delay();
    if (groupId) {
      return mockCards.filter(c => c.groupId === groupId);
    }
    return [...mockCards];
  },

  /**
   * Get a single character card by ID
   */
  getCard: async (id: string): Promise<CharacterCard | null> => {
    if (isTauri()) {
      return invoke('get_character_card', { id });
    }
    await delay();
    return mockCards.find(c => c.id === id) || null;
  },

  /**
   * Create a new character card
   */
  createCard: async (
    groupId: string,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ): Promise<CharacterCard> => {
    if (isTauri()) {
      return invoke('create_character_card', {
        groupId,
        name,
        voiceProfile,
        vocabularyNotes,
        exampleSegmentIds,
      });
    }
    await delay(200);
    const card: CharacterCard = {
      id: `card-${Date.now()}`,
      groupId,
      name,
      voiceProfile,
      vocabularyNotes,
      exampleSegmentIds,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
    };
    mockCards.push(card);
    return card;
  },

  /**
   * Update an existing character card
   */
  updateCard: async (
    id: string,
    groupId?: string,
    name?: string,
    voiceProfile?: VoiceProfile,
    vocabularyNotes?: string,
    exampleSegmentIds?: string[]
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_character_card', {
        id,
        groupId,
        name,
        voiceProfile,
        vocabularyNotes,
        exampleSegmentIds,
      });
    }
    await delay();
    const idx = mockCards.findIndex(c => c.id === id);
    if (idx >= 0) {
      const current = mockCards[idx]!;
      mockCards[idx] = {
        ...current,
        groupId: groupId ?? current.groupId,
        name: name ?? current.name,
        voiceProfile: voiceProfile ?? current.voiceProfile,
        vocabularyNotes: vocabularyNotes ?? current.vocabularyNotes,
        exampleSegmentIds: exampleSegmentIds ?? current.exampleSegmentIds,
        updatedAt: new Date().toISOString(),
      };
    }
  },

  /**
   * Delete a character card
   */
  deleteCard: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_character_card', { id });
    }
    await delay();
    const idx = mockCards.findIndex(c => c.id === id);
    if (idx >= 0) {
      mockCards.splice(idx, 1);
    }
  },

  // ===========================================================================
  // Project Assignment Operations
  // ===========================================================================

  /**
   * Assign a character card to a project
   */
  assignToProject: async (projectId: string, cardId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('assign_character_card_to_project', { projectId, cardId });
    }
    await delay();
    const existing = mockProjectAssignments.get(projectId) || [];
    if (!existing.includes(cardId)) {
      mockProjectAssignments.set(projectId, [...existing, cardId]);
    }
  },

  /**
   * Unassign a character card from a project
   */
  unassignFromProject: async (projectId: string, cardId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('unassign_character_card_from_project', { projectId, cardId });
    }
    await delay();
    const existing = mockProjectAssignments.get(projectId) || [];
    mockProjectAssignments.set(projectId, existing.filter(id => id !== cardId));
  },

  /**
   * Get all character cards assigned to a project
   */
  getProjectCards: async (projectId: string): Promise<CharacterCard[]> => {
    if (isTauri()) {
      return invoke('get_project_character_cards', { projectId });
    }
    await delay();
    const cardIds = mockProjectAssignments.get(projectId) || [];
    return mockCards.filter(c => cardIds.includes(c.id));
  },
};

export default characterCardApi;
