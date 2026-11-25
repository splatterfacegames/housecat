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
  character_book?: CharacterBook;
  extensions?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface CharacterBookEntry {
  keys: string[];
  content: string;
  insertion_order: number;
  enabled: boolean;
  [key: string]: unknown;
}

export interface CharacterBook {
  name?: string;
  description?: string;
  entries: CharacterBookEntry[];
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
  /** Schema 11: the narrative character and phase this card is the sheet of. */
  character_id?: string | null;
  phase_id?: string | null;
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
  /** The card the tag resolves to (tag -> alias -> character -> phase -> card). */
  card_id?: string | null;
  /** The narrative character the tag resolves to, card or not. */
  character_id?: string | null;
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

export type ReworkRequestPatch = Partial<Pick<ReworkRequest, 'status' | 'assignee'>>;

/**
 * Result of saving a card. `stale_segment_count` is informational only —
 * queueing those lines is a separate, explicit action. `null` means the card
 * was saved but the optional stale-line lookup was unavailable.
 */
export interface SaveCardResult {
  card: CharacterCard;
  stale_segment_count: number | null;
}

export type CardSpec = 'v2' | 'v3';

/**
 * Prompt-ready voice reference for a segment's speaker. Null from the backend
 * when the line has no mapped card, or the card says nothing about the voice.
 */
export interface VoiceContext {
  card_id: string;
  character_name: string;
  card_revision: number;
  brief: string;
}

export type VoiceVerdict = 'in_voice' | 'off_voice' | 'unclear';

/** Advisory only: never stored on the segment, never changes review state. */
export interface VoiceConsistencyResult {
  verdict: VoiceVerdict;
  rationale: string;
  character_name: string;
  card_revision: number;
  checked_by: string;
}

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
