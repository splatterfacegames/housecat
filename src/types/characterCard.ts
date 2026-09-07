/**
 * Character Card Types
 *
 * Types for managing character voice profiles in translation projects.
 * Used for maintaining consistent character voices across translations.
 */

/**
 * Voice profile defining a character's speech patterns
 */
export interface VoiceProfile {
  /** Formality level: formal, neutral, informal, very_informal */
  formality: 'formal' | 'neutral' | 'informal' | 'very_informal';
  /** Common speech patterns or verbal tics */
  speechPatterns: string;
  /** Preferred pronouns for the character */
  pronouns: string;
  /** Typical sentence endings or particles (e.g., for Japanese) */
  sentenceEndings: string;
  /** Additional notes about the character's voice */
  notes: string;
}

/**
 * A character card representing a character's voice profile
 */
export interface CharacterCard {
  id: string;
  groupId: string;
  name: string;
  voiceProfile: VoiceProfile;
  vocabularyNotes: string;
  exampleSegmentIds: string[];
  createdAt: string;
  updatedAt: string;
}

/**
 * A group of character cards (e.g., by project or series)
 */
export interface CharacterCardGroup {
  id: string;
  name: string;
  description: string;
  createdAt: string;
  updatedAt: string;
}

/**
 * Input for creating a new character card
 */
export interface CreateCharacterCardInput {
  groupId: string;
  name: string;
  voiceProfile: VoiceProfile;
  vocabularyNotes: string;
  exampleSegmentIds: string[];
}

/**
 * Input for updating an existing character card
 */
export interface UpdateCharacterCardInput {
  id: string;
  groupId?: string;
  name?: string;
  voiceProfile?: VoiceProfile;
  vocabularyNotes?: string;
  exampleSegmentIds?: string[];
}
