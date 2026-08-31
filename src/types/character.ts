// Character card types (SillyTavern-compatible per-character voice references)

/** SillyTavern card payload. Unknown keys authored by other tools are preserved. */
export interface CharacterCardData {
  name: string;
  description: string;
  personality: string;
  scenario: string;
  first_mes: string;
  mes_example: string;
  creator_notes: string;
  system_prompt: string;
  post_history_instructions: string;
  alternate_greetings: string[];
  tags: string[];
  creator: string;
  character_version: string;
  extensions?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface CharacterCard {
  id: string;
  project_id: string;
  data: CharacterCardData;
  avatar_path?: string | null;
  revision: number;
  created_at: string;
  modified_at: string;
}

export interface CharacterCardRevision {
  card_id: string;
  revision: number;
  data: CharacterCardData;
  note?: string | null;
  created_at: string;
}

/** A speaker tag found in the imported text, and the card it points at */
export interface SpeakerMapping {
  project_id: string;
  speaker: string;
  card_id?: string | null;
  segment_count: number;
}

/** A translated line last edited before its character's current card revision */
export interface StaleSegment {
  segment_id: string;
  index: number;
  source: string;
  target: string;
  speaker: string;
  modified_at: string;
}

export type ReworkStatus = 'pending' | 'in_progress' | 'done' | 'dismissed';

/** Deliberately unassigned by default: who reworks a line is decided later */
export type ReworkAssignee = 'unassigned' | 'human' | 'ai';

export interface ReworkRequest {
  id: string;
  project_id: string;
  segment_id: string;
  card_id: string;
  card_revision: number;
  status: ReworkStatus;
  assignee: ReworkAssignee;
  note?: string | null;
  created_at: string;
  resolved_at?: string | null;
}

/**
 * Result of saving a card. `stale_segment_count` is informational only —
 * queueing those lines is a separate, explicit action.
 */
export interface SaveCardResult {
  card: CharacterCard;
  stale_segment_count: number;
}

export type CardSpec = 'v2' | 'v3';

export function emptyCardData(name = ''): CharacterCardData {
  return {
    name,
    description: '',
    personality: '',
    scenario: '',
    first_mes: '',
    mes_example: '',
    creator_notes: '',
    system_prompt: '',
    post_history_instructions: '',
    alternate_greetings: [],
    tags: [],
    creator: '',
    character_version: '',
  };
}
