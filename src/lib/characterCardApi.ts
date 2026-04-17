/**
 * Character Card API
 *
 * API bindings for character card management.
 * Character cards are stored as JSON files in the project's `.housecat/characters/` directory.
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

// =============================================================================
// Backend Response Types (camelCase - Tauri auto-converts from Rust snake_case)
// =============================================================================

interface BackendCharacterGroup {
  id: string;
  name: string;
  description: string;
  createdAt: string;
  updatedAt: string;
}

interface BackendCharacterCard {
  id: string;
  name: string;
  group: string | null;
  voiceProfile: {
    formality: string;
    speechPatterns: string;
    pronouns: string;
    sentenceEndings: string;
    notes: string;
  };
  vocabularyNotes: string;
  exampleSegmentIds: string[];
  createdAt: string;
  updatedAt: string;
}

// =============================================================================
// Mapping Functions
// =============================================================================

function mapGroupFromBackend(g: BackendCharacterGroup): CharacterCardGroup {
  return {
    id: g.id,
    name: g.name,
    description: g.description,
    createdAt: g.createdAt,
    updatedAt: g.updatedAt,
  };
}

function mapCardFromBackend(c: BackendCharacterCard): CharacterCard {
  return {
    id: c.id,
    groupId: c.group || '',
    name: c.name,
    voiceProfile: {
      formality: c.voiceProfile.formality as VoiceProfile['formality'],
      speechPatterns: c.voiceProfile.speechPatterns,
      pronouns: c.voiceProfile.pronouns,
      sentenceEndings: c.voiceProfile.sentenceEndings,
      notes: c.voiceProfile.notes,
    },
    vocabularyNotes: c.vocabularyNotes,
    exampleSegmentIds: c.exampleSegmentIds,
    createdAt: c.createdAt,
    updatedAt: c.updatedAt,
  };
}

// =============================================================================
// Character Card Group API
// =============================================================================

export const characterCardApi = {
  // ===========================================================================
  // Group Operations
  // ===========================================================================

  /**
   * List all character card groups for a project
   */
  listGroups: async (projectId: string): Promise<CharacterCardGroup[]> => {
    if (isTauri()) {
      const results = await invoke<BackendCharacterGroup[]>('list_character_card_groups', {
        projectId,
      });
      return results.map(mapGroupFromBackend);
    }
    return [];
  },

  /**
   * Create a new character card group
   */
  createGroup: async (
    projectId: string,
    name: string,
    description: string
  ): Promise<CharacterCardGroup> => {
    if (isTauri()) {
      const result = await invoke<BackendCharacterGroup>('create_character_card_group', {
        projectId,
        name,
        description: description || null,
      });
      return mapGroupFromBackend(result);
    }
    throw new Error('Character card groups require Tauri runtime');
  },

  /**
   * Update an existing character card group
   */
  updateGroup: async (
    projectId: string,
    id: string,
    name: string,
    description: string
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_character_card_group', {
        projectId,
        id,
        name,
        description,
      });
    }
    throw new Error('Character card groups require Tauri runtime');
  },

  /**
   * Delete a character card group and all its cards
   */
  deleteGroup: async (projectId: string, id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_character_card_group', { projectId, id });
    }
    throw new Error('Character card groups require Tauri runtime');
  },

  // ===========================================================================
  // Card Operations
  // ===========================================================================

  /**
   * List character cards, optionally filtered by group
   */
  listCards: async (projectId: string, groupId?: string): Promise<CharacterCard[]> => {
    if (isTauri()) {
      const results = await invoke<BackendCharacterCard[]>('list_character_cards', {
        projectId,
        groupId: groupId || null,
      });
      return results.map(mapCardFromBackend);
    }
    return [];
  },

  /**
   * Get a single character card by ID
   */
  getCard: async (projectId: string, id: string): Promise<CharacterCard | null> => {
    if (isTauri()) {
      const result = await invoke<BackendCharacterCard | null>('get_character_card', {
        projectId,
        id,
      });
      return result ? mapCardFromBackend(result) : null;
    }
    return null;
  },

  /**
   * Create a new character card
   */
  createCard: async (
    projectId: string,
    groupId: string | null,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ): Promise<CharacterCard> => {
    if (isTauri()) {
      const result = await invoke<BackendCharacterCard>('create_character_card', {
        projectId,
        groupId: groupId || null,
        name,
        voiceProfile,
        vocabularyNotes: vocabularyNotes || null,
        exampleSegmentIds: exampleSegmentIds || [],
      });
      return mapCardFromBackend(result);
    }
    throw new Error('Character cards require Tauri runtime');
  },

  /**
   * Update an existing character card
   */
  updateCard: async (
    projectId: string,
    id: string,
    groupId: string | null,
    name: string,
    voiceProfile: VoiceProfile,
    vocabularyNotes: string,
    exampleSegmentIds: string[]
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_character_card', {
        projectId,
        id,
        groupId: groupId || null,
        name,
        voiceProfile,
        vocabularyNotes,
        exampleSegmentIds,
      });
    }
    throw new Error('Character cards require Tauri runtime');
  },

  /**
   * Delete a character card
   */
  deleteCard: async (projectId: string, id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_character_card', { projectId, id });
    }
    throw new Error('Character cards require Tauri runtime');
  },

  // ===========================================================================
  // Import Operations
  // ===========================================================================

  /**
   * List character cards from another project (for import picker)
   */
  listImportableCards: async (sourceProjectId: string): Promise<CharacterCard[]> => {
    if (isTauri()) {
      const results = await invoke<BackendCharacterCard[]>('list_importable_character_cards', {
        sourceProjectId,
      });
      return results.map(mapCardFromBackend);
    }
    return [];
  },

  /**
   * Import a character card from another project
   */
  importCard: async (
    sourceProjectId: string,
    targetProjectId: string,
    cardId: string,
    targetGroupId?: string
  ): Promise<CharacterCard> => {
    if (isTauri()) {
      const result = await invoke<BackendCharacterCard>('import_character_card', {
        sourceProjectId,
        targetProjectId,
        cardId,
        targetGroupId: targetGroupId || null,
      });
      return mapCardFromBackend(result);
    }
    throw new Error('Character card import requires Tauri runtime');
  },
};

export default characterCardApi;
