/**
 * Voice API
 *
 * API bindings for the voice model: characters, narrative phases, aliases,
 * speaker attribution and phase boundaries.
 *
 * Every payload is the Rust struct verbatim — the models carry no `rename_all`,
 * so the shapes are snake_case and are used without a mapping layer. Argument
 * keys are camelCase because that is what `#[tauri::command]` expects, matching
 * every other api module in this codebase.
 *
 * **A phase boundary is never inferred.** `markPhaseBoundary` requires an
 * explicit character, an explicit phase and an explicit anchor segment, and it
 * returns the exact restamped range so the caller can report and reverse it.
 * Nothing here derives a boundary from segment text, and nothing here may
 * start to.
 */

import type {
  BoundaryResult,
  BoundaryStatus,
  Character,
  CharacterAlias,
  CharacterPhase,
  ClearBoundaryResult,
  DecidedBy,
  ImportedCardResult,
  MaterializeResult,
  ProjectCharacter,
  ResolveSpeakersResult,
  UnattributedSpeaker,
} from '../types/voice';
import type { AttributionSource, PhaseSource } from '../types/segment';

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

/** Thrown in browser mode for anything that would mutate the voice model. */
function requiresTauri(what: string): never {
  throw new Error(`${what} requires the desktop app`);
}

// =============================================================================
// Voice API
// =============================================================================

export const voiceApi = {
  // ===========================================================================
  // Characters
  // ===========================================================================

  /** List every character in the library. */
  listCharacters: async (): Promise<Character[]> => {
    if (!isTauri()) return [];
    return invoke<Character[]>('list_characters');
  },

  /** List the characters linked into a project. */
  listCharactersForProject: async (projectId: string): Promise<Character[]> => {
    if (!isTauri()) return [];
    return invoke<Character[]>('list_characters_for_project', { projectId });
  },

  /** Get one character by id. */
  getCharacter: async (id: string): Promise<Character | null> => {
    if (!isTauri()) return null;
    return invoke<Character | null>('get_character', { id });
  },

  /** Create a character. `key` is the portable slug TUs carry, and is UNIQUE. */
  createCharacter: async (key: string, name: string): Promise<Character> => {
    if (!isTauri()) requiresTauri('Creating a character');
    return invoke<Character>('create_character', { key, name });
  },

  /** Persist an edited character. */
  updateCharacter: async (character: Character): Promise<void> => {
    if (!isTauri()) requiresTauri('Editing a character');
    return invoke<void>('update_character', { character });
  },

  /**
   * Delete a character. Phases, aliases, project links and boundaries cascade;
   * affected segments lose their speaker rather than keeping a dangling one.
   */
  deleteCharacter: async (id: string): Promise<void> => {
    if (!isTauri()) requiresTauri('Deleting a character');
    return invoke<void>('delete_character', { id });
  },

  /** Set (or clear) the phase that applies when no boundary covers a segment. */
  setCharacterDefaultPhase: async (
    characterId: string,
    phaseId: string | null
  ): Promise<Character> => {
    if (!isTauri()) requiresTauri('Setting a default phase');
    return invoke<Character>('set_character_default_phase', { characterId, phaseId });
  },

  /** Link a character into a project. Re-linking updates the default phase. */
  linkCharacterToProject: async (
    projectId: string,
    characterId: string,
    defaultPhaseId: string | null
  ): Promise<void> => {
    if (!isTauri()) requiresTauri('Linking a character');
    return invoke<void>('link_character_to_project', {
      projectId,
      characterId,
      defaultPhaseId,
    });
  },

  /** Unlink a character from a project. The character itself survives. */
  unlinkCharacterFromProject: async (
    projectId: string,
    characterId: string
  ): Promise<void> => {
    if (!isTauri()) requiresTauri('Unlinking a character');
    return invoke<void>('unlink_character_from_project', { projectId, characterId });
  },

  /** List every character link in a project, with its default phase. */
  listProjectCharacters: async (projectId: string): Promise<ProjectCharacter[]> => {
    if (!isTauri()) return [];
    return invoke<ProjectCharacter[]>('list_project_characters', { projectId });
  },

  // ===========================================================================
  // Phases
  // ===========================================================================

  /** List a character's phases in narrative order. */
  listPhases: async (characterId: string): Promise<CharacterPhase[]> => {
    if (!isTauri()) return [];
    return invoke<CharacterPhase[]>('list_character_phases', { characterId });
  },

  /** Create a phase. `phaseIndex` defaults to the number of phases present. */
  createPhase: async (
    characterId: string,
    key: string,
    name: string,
    phaseIndex: number | null
  ): Promise<CharacterPhase> => {
    if (!isTauri()) requiresTauri('Creating a phase');
    return invoke<CharacterPhase>('create_character_phase', {
      characterId,
      key,
      name,
      phaseIndex,
    });
  },

  /** Persist an edited phase. `card_json` is written back verbatim. */
  updatePhase: async (phase: CharacterPhase): Promise<void> => {
    if (!isTauri()) requiresTauri('Editing a phase');
    return invoke<void>('update_character_phase', { phase });
  },

  /** Delete a phase. */
  deletePhase: async (id: string): Promise<void> => {
    if (!isTauri()) requiresTauri('Deleting a phase');
    return invoke<void>('delete_character_phase', { id });
  },

  // ===========================================================================
  // Aliases and speaker attribution
  // ===========================================================================

  /** List every alias of a character. */
  listAliases: async (characterId: string): Promise<CharacterAlias[]> => {
    if (!isTauri()) return [];
    return invoke<CharacterAlias[]>('list_character_aliases', { characterId });
  },

  /** List the aliases in force in a project: its own plus every global one. */
  listAliasesForProject: async (projectId: string): Promise<CharacterAlias[]> => {
    if (!isTauri()) return [];
    return invoke<CharacterAlias[]>('list_character_aliases_for_project', { projectId });
  },

  /**
   * Register a speaker tag that resolves to a character. A null `projectId`
   * makes the alias global.
   */
  addAlias: async (
    characterId: string,
    projectId: string | null,
    alias: string
  ): Promise<CharacterAlias> => {
    if (!isTauri()) requiresTauri('Adding an alias');
    return invoke<CharacterAlias>('add_character_alias', { characterId, projectId, alias });
  },

  /** Remove an alias by id. */
  removeAlias: async (id: string): Promise<void> => {
    if (!isTauri()) requiresTauri('Removing an alias');
    return invoke<void>('remove_character_alias', { id });
  },

  /**
   * The work queue: raw speaker tags no alias resolves, with occurrence counts.
   * With `fileId`, narrowed to one file.
   */
  listUnattributedSpeakers: async (
    projectId: string,
    fileId?: string | null
  ): Promise<UnattributedSpeaker[]> => {
    if (!isTauri()) return [];
    return invoke<UnattributedSpeaker[]>('list_unattributed_speakers', {
      projectId,
      fileId: fileId ?? null,
    });
  },

  /**
   * Stamp `speaker_id` onto every segment whose raw tag an alias resolves.
   * A tag nothing matches is left alone and reported; a character is never
   * created from a tag.
   */
  resolveSpeakers: async (projectId: string): Promise<ResolveSpeakersResult> => {
    if (!isTauri()) requiresTauri('Resolving speakers');
    return invoke<ResolveSpeakersResult>('resolve_speakers', { projectId });
  },

  /**
   * Attribute one segment to a character, or clear it with a null `speakerId`.
   * `speaker_raw` is never touched: it is the evidence the parser found.
   */
  setSegmentSpeaker: async (
    segmentId: string,
    speakerId: string | null,
    source: AttributionSource = 'manual'
  ): Promise<void> => {
    if (!isTauri()) requiresTauri('Setting a speaker');
    return invoke<void>('set_segment_speaker', { segmentId, speakerId, source });
  },

  /**
   * Set one segment's narrative phase by hand, or clear it with a null
   * `phaseId`. A phase written with source `manual` survives later
   * re-materialization: a bulk restamp does not overrule a human.
   */
  setSegmentPhase: async (
    segmentId: string,
    phaseId: string | null,
    source: PhaseSource = 'manual'
  ): Promise<void> => {
    if (!isTauri()) requiresTauri('Setting a phase');
    return invoke<void>('set_segment_phase', { segmentId, phaseId, source });
  },

  // ===========================================================================
  // Phase boundaries
  // ===========================================================================

  /**
   * Mark a phase boundary and re-materialize the affected file.
   *
   * The character, the phase and the anchor segment are all mandatory: there is
   * no call shape that asks for "a boundary somewhere around here". The result
   * states the exact ordinal range affected.
   */
  markPhaseBoundary: async (args: {
    projectId: string;
    fileId: string;
    characterId: string;
    phaseId: string;
    fromSegmentId: string;
    note?: string | null;
    decidedBy?: DecidedBy;
  }): Promise<BoundaryResult> => {
    if (!isTauri()) requiresTauri('Marking a phase boundary');
    return invoke<BoundaryResult>('mark_phase_boundary', {
      projectId: args.projectId,
      fileId: args.fileId,
      characterId: args.characterId,
      phaseId: args.phaseId,
      fromSegmentId: args.fromSegmentId,
      note: args.note ?? null,
      decidedBy: args.decidedBy ?? 'human',
    });
  },

  /** Remove a phase boundary and re-materialize the file it was in. */
  clearPhaseBoundary: async (boundaryId: string): Promise<ClearBoundaryResult> => {
    if (!isTauri()) requiresTauri('Clearing a phase boundary');
    return invoke<ClearBoundaryResult>('clear_phase_boundary', { boundaryId });
  },

  /**
   * List phase boundaries, each with the health of its anchor. With `fileId`,
   * narrowed to that one file.
   */
  listPhaseBoundaries: async (
    projectId: string,
    fileId?: string | null
  ): Promise<BoundaryStatus[]> => {
    if (!isTauri()) return [];
    return invoke<BoundaryStatus[]>('list_phase_boundaries', {
      projectId,
      fileId: fileId ?? null,
    });
  },

  /** Re-project stored boundaries onto `segments.phase_id`. */
  rematerializePhases: async (
    projectId: string,
    fileId?: string | null
  ): Promise<MaterializeResult> => {
    if (!isTauri()) requiresTauri('Re-materializing phases');
    return invoke<MaterializeResult>('rematerialize_phases', {
      projectId,
      fileId: fileId ?? null,
    });
  },

  // ===========================================================================
  // Card import / export
  // ===========================================================================

  /** Import a SillyTavern character card from its JSON text. */
  importSillyTavernCard: async (args: {
    rawJson: string;
    characterId?: string | null;
    characterKey?: string | null;
    characterName?: string | null;
    phaseKey?: string | null;
    phaseName?: string | null;
    phaseIndex?: number | null;
    projectId?: string | null;
    setAsDefaultPhase?: boolean;
  }): Promise<ImportedCardResult> => {
    if (!isTauri()) requiresTauri('Importing a character card');
    return invoke<ImportedCardResult>('import_sillytavern_card', {
      rawJson: args.rawJson,
      characterId: args.characterId ?? null,
      characterKey: args.characterKey ?? null,
      characterName: args.characterName ?? null,
      phaseKey: args.phaseKey ?? null,
      phaseName: args.phaseName ?? null,
      phaseIndex: args.phaseIndex ?? null,
      projectId: args.projectId ?? null,
      setAsDefaultPhase: args.setAsDefaultPhase ?? false,
    });
  },

  /** Import a SillyTavern card from a `.json` file on disk. */
  importSillyTavernCardFile: async (args: {
    path: string;
    characterId?: string | null;
    characterKey?: string | null;
    characterName?: string | null;
    phaseKey?: string | null;
    phaseName?: string | null;
    phaseIndex?: number | null;
    projectId?: string | null;
    setAsDefaultPhase?: boolean;
  }): Promise<ImportedCardResult> => {
    if (!isTauri()) requiresTauri('Importing a character card');
    return invoke<ImportedCardResult>('import_sillytavern_card_file', {
      path: args.path,
      characterId: args.characterId ?? null,
      characterKey: args.characterKey ?? null,
      characterName: args.characterName ?? null,
      phaseKey: args.phaseKey ?? null,
      phaseName: args.phaseName ?? null,
      phaseIndex: args.phaseIndex ?? null,
      projectId: args.projectId ?? null,
      setAsDefaultPhase: args.setAsDefaultPhase ?? false,
    });
  },

  /** Write the project's characters back out as committable card files. */
  exportCharactersToFiles: async (
    projectId: string
  ): Promise<{ cards_written: string[]; groups_created: string[] }> => {
    if (!isTauri()) requiresTauri('Exporting characters');
    return invoke<{ cards_written: string[]; groups_created: string[] }>(
      'export_characters_to_files',
      { projectId }
    );
  },
};

export default voiceApi;
