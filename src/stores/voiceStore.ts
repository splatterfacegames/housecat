/**
 * Voice Store
 *
 * State for the voice model: the character library, each character's narrative
 * phases, the phase boundaries in force, and the unattributed-speaker work
 * queue.
 *
 * Two rules this store exists to keep:
 *
 * 1. **A phase boundary is never inferred.** `markBoundary` is the only action
 *    that writes one and it demands an explicit character, phase and anchor
 *    segment. Nothing here looks at segment text.
 * 2. **The backend's reported range is the truth.** `markBoundary` returns the
 *    service's `BoundaryResult` untouched, so the UI reports the exact restamped
 *    range rather than a range it worked out for itself.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';

import { voiceApi } from '../lib/voiceApi';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import type {
  BoundaryResult,
  BoundaryStatus,
  Character,
  CharacterPhase,
  DecidedBy,
  ResolveSpeakersResult,
  UnattributedSpeaker,
} from '../types/voice';
import type { Segment } from '../types/segment';

/** Key for the boundary index: boundaries are per file, per ordinal. */
function boundaryKey(fileId: string, idx: number): string {
  return `${fileId}:${idx}`;
}

/**
 * Index boundaries by the ordinal they actually take effect at.
 *
 * A boundary whose anchor is gone has no effective ordinal — it is excluded
 * from materialization by the backend — so it is indexed at its recorded
 * `from_idx` purely so the UI can surface it as needing re-anchoring. The grid
 * renders those distinctly and never treats them as being in force.
 */
function indexBoundaries(boundaries: BoundaryStatus[]): Record<string, BoundaryStatus[]> {
  const index: Record<string, BoundaryStatus[]> = {};
  for (const status of boundaries) {
    const idx =
      status.anchor.status === 'needs_reanchor'
        ? status.boundary.from_idx
        : status.anchor.effective_idx;
    const key = boundaryKey(status.boundary.file_id, idx);
    const bucket = index[key];
    if (bucket) {
      bucket.push(status);
    } else {
      index[key] = [status];
    }
  }
  return index;
}

function byId<T extends { id: string }>(items: T[]): Record<string, T> {
  const map: Record<string, T> = {};
  for (const item of items) map[item.id] = item;
  return map;
}

function errorMessage(error: unknown, fallback: string): string {
  return error instanceof Error ? error.message : fallback;
}

function isCurrentProject(
  state: Pick<VoiceState, 'projectId' | 'projectGeneration'>,
  projectId: string,
  projectGeneration: number
): boolean {
  return state.projectId === projectId && state.projectGeneration === projectGeneration;
}

interface FailedCharacterLink {
  character: Character;
  projectId: string;
}

interface VoiceState {
  // Context
  projectId: string | null;
  /** Changes on every project transition, including A -> B -> A. */
  projectGeneration: number;

  // Library
  characters: Character[];
  charactersById: Record<string, Character>;
  /** Every phase of every loaded character, keyed by phase id. */
  phasesById: Record<string, CharacterPhase>;
  /** Phases grouped by their owning character, in narrative order. */
  phasesByCharacter: Record<string, CharacterPhase[]>;
  /** Invalidates library reads that began before a successful library mutation. */
  libraryMutationGeneration: number;
  /** The newest whole-library request for the active project session. */
  libraryLoadGeneration: number;
  /** The newest phase request for each character in the active project session. */
  phaseLoadGenerationByCharacter: Record<string, number>;

  // Boundaries
  boundaries: BoundaryStatus[];
  /** Boundaries keyed `${file_id}:${effective_idx}`, for O(1) row lookup. */
  boundaryIndex: Record<string, BoundaryStatus[]>;

  // Work queue
  unattributed: UnattributedSpeaker[];

  // Status
  isLoading: boolean;
  isMarking: boolean;
  isCreatingCharacter: boolean;
  error: string | null;
  /** Durable library characters awaiting a link, retained for their original project. */
  failedCharacterLinksByProject: Record<string, FailedCharacterLink[]>;

  // Actions — context
  setProjectId: (projectId: string | null, reload?: boolean) => void;
  reload: () => Promise<void>;

  // Actions — library
  loadCharacters: () => Promise<void>;
  /** Character/phase-only refresh for the Narrative voices view. */
  loadNarrativeLibrary: () => Promise<void>;
  loadPhases: (characterId: string) => Promise<CharacterPhase[]>;
  createCharacter: (key: string, name: string) => Promise<Character>;
  retryFailedCharacterLink: (characterId?: string) => Promise<void>;
  createPhase: (characterId: string, key: string, name: string) => Promise<CharacterPhase>;

  // Actions — boundaries
  loadBoundaries: (fileId?: string | null) => Promise<void>;
  markBoundary: (args: {
    fileId: string;
    characterId: string;
    phaseId: string;
    fromSegmentId: string;
    note?: string | null;
    decidedBy?: DecidedBy;
  }) => Promise<BoundaryResult>;
  clearBoundary: (boundaryId: string, fileId: string) => Promise<void>;
  /**
   * Re-affirm an agent-marked boundary as a human decision. Implemented as a
   * re-mark at the same anchor, which the service treats idempotently, so the
   * only thing that changes is `decided_by`.
   */
  confirmBoundary: (status: BoundaryStatus) => Promise<BoundaryResult>;

  // Actions — attribution
  loadUnattributed: (fileId?: string | null) => Promise<void>;
  mapSpeakerToCharacter: (args: {
    alias: string;
    characterId: string;
    /** True to scope the alias to this project only. */
    projectOnly: boolean;
  }) => Promise<ResolveSpeakersResult>;
  setSegmentSpeaker: (segmentId: string, characterId: string | null) => Promise<void>;

  // Actions — sync
  /**
   * Pull the current voice fields for one file back into the editor without
   * disturbing filters, scroll position or selection.
   */
  refreshSegmentVoice: (fileId: string) => Promise<void>;

  // Selectors
  boundariesAt: (fileId: string, idx: number) => BoundaryStatus[];
  characterName: (characterId: string | null | undefined) => string | null;
  phase: (phaseId: string | null | undefined) => CharacterPhase | null;

  // Utility
  clearError: () => void;
}

export const useVoiceStore = create<VoiceState>()(
  devtools(
    (set, get) => ({
      projectId: null,
      projectGeneration: 0,
      characters: [],
      charactersById: {},
      phasesById: {},
      phasesByCharacter: {},
      libraryMutationGeneration: 0,
      libraryLoadGeneration: 0,
      phaseLoadGenerationByCharacter: {},
      boundaries: [],
      boundaryIndex: {},
      unattributed: [],
      isLoading: false,
      isMarking: false,
      isCreatingCharacter: false,
      error: null,
      failedCharacterLinksByProject: {},

      // =====================================================================
      // Context
      // =====================================================================

      setProjectId: (projectId, reload = true) => {
        if (get().projectId === projectId) return;
        set({
          projectId,
          projectGeneration: get().projectGeneration + 1,
          characters: [],
          charactersById: {},
          phasesById: {},
          phasesByCharacter: {},
          libraryLoadGeneration: get().libraryLoadGeneration + 1,
          phaseLoadGenerationByCharacter: {},
          boundaries: [],
          boundaryIndex: {},
          unattributed: [],
          isLoading: false,
          isCreatingCharacter: false,
          error: null,
        });
        if (projectId && reload) void get().reload();
      },

      reload: async () => {
        const { projectId } = get();
        if (!projectId) return;
        await Promise.all([
          get().loadCharacters(),
          get().loadBoundaries(),
          get().loadUnattributed(),
        ]);
      },

      // =====================================================================
      // Library
      // =====================================================================

      loadCharacters: async () => {
        const { projectId, projectGeneration, libraryMutationGeneration } = get();
        if (!projectId) return;

        const libraryLoadGeneration = get().libraryLoadGeneration + 1;

        set({ libraryLoadGeneration, isLoading: true, error: null });
        try {
          // A global character is not project-linked just because it exists in
          // the library. The narrative library view shows only explicit links.
          const characters = await voiceApi.listCharactersForProject(projectId);

          const phaseLists = await Promise.all(
            characters.map((c) => voiceApi.listPhases(c.id))
          );

          const current = get();
          if (!isCurrentProject(current, projectId, projectGeneration)
            || current.libraryLoadGeneration !== libraryLoadGeneration
            || current.libraryMutationGeneration !== libraryMutationGeneration) return;

          const phasesByCharacter: Record<string, CharacterPhase[]> = {};
          const allPhases: CharacterPhase[] = [];
          characters.forEach((character, i) => {
            const phases = phaseLists[i] ?? [];
            phasesByCharacter[character.id] = phases;
            allPhases.push(...phases);
          });

          set((state) =>
            isCurrentProject(state, projectId, projectGeneration)
              && state.libraryLoadGeneration === libraryLoadGeneration
              && state.libraryMutationGeneration === libraryMutationGeneration
              ? {
                  characters,
                  charactersById: byId(characters),
                  phasesByCharacter,
                  phasesById: byId(allPhases),
                  isLoading: false,
                }
              : state
          );
        } catch (error) {
          const current = get();
          if (isCurrentProject(current, projectId, projectGeneration)
            && current.libraryLoadGeneration === libraryLoadGeneration
            && current.libraryMutationGeneration === libraryMutationGeneration) {
            set({
              error: errorMessage(error, 'Failed to load characters'),
              isLoading: false,
            });
          }
        }
      },

      loadNarrativeLibrary: async () => get().loadCharacters(),

      loadPhases: async (characterId) => {
        const { projectId, projectGeneration, libraryMutationGeneration } = get();
        if (!projectId) return [];
        const phaseLoadGeneration = (get().phaseLoadGenerationByCharacter[characterId] ?? 0) + 1;
        set((state) => ({
          phaseLoadGenerationByCharacter: {
            ...state.phaseLoadGenerationByCharacter,
            [characterId]: phaseLoadGeneration,
          },
        }));
        try {
          const phases = await voiceApi.listPhases(characterId);
          const current = get();
          if (!isCurrentProject(current, projectId, projectGeneration)
            || current.libraryMutationGeneration !== libraryMutationGeneration
            || current.phaseLoadGenerationByCharacter[characterId] !== phaseLoadGeneration) return [];
          set((state) => ({
            phasesByCharacter: { ...state.phasesByCharacter, [characterId]: phases },
            phasesById: { ...state.phasesById, ...byId(phases) },
          }));
          return phases;
        } catch (error) {
          const current = get();
          if (isCurrentProject(current, projectId, projectGeneration)
            && current.libraryMutationGeneration === libraryMutationGeneration
            && current.phaseLoadGenerationByCharacter[characterId] === phaseLoadGeneration) {
            set({ error: errorMessage(error, 'Failed to load phases') });
          }
          return [];
        }
      },

      createCharacter: async (key, name) => {
        const keyText = key.trim();
        const nameText = name.trim();
        if (!keyText || !nameText) {
          throw new Error('A narrative character needs a key and name');
        }

        const { projectId, projectGeneration } = get();
        if (!projectId) throw new Error('No project selected');
        if (get().isCreatingCharacter) {
          throw new Error('A narrative character is already being created');
        }

        set({ isCreatingCharacter: true, error: null });
        try {
          let character: Character;
          try {
            character = await voiceApi.createCharacter(keyText, nameText);
          } catch (error) {
            if (isCurrentProject(get(), projectId, projectGeneration)) {
              set({ error: `Could not create narrative character: ${errorMessage(error, 'create failed')}` });
            }
            throw error;
          }
          try {
            // The selected project belongs to the user action, not to whichever
            // project happens to be selected when the first request resolves.
            await voiceApi.linkCharacterToProject(projectId, character.id, null);
          } catch (error) {
            set((state) => {
              const existing = state.failedCharacterLinksByProject[projectId] ?? [];
              const pending = existing.some((item) => item.character.id === character.id)
                ? existing
                : [...existing, { character, projectId }];
              return {
                failedCharacterLinksByProject: {
                  ...state.failedCharacterLinksByProject,
                  [projectId]: pending,
                },
                ...(isCurrentProject(state, projectId, projectGeneration)
                  ? { error: `Created ${character.name} in the library, but could not link it to this project: ${errorMessage(error, 'link failed')}` }
                  : {}),
              };
            });
            throw error;
          }

          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set((state) => ({
              characters: [...state.characters, character],
              charactersById: { ...state.charactersById, [character.id]: character },
              phasesByCharacter: { ...state.phasesByCharacter, [character.id]: [] },
              libraryMutationGeneration: state.libraryMutationGeneration + 1,
              isLoading: false,
            }));
          }
          return character;
        } finally {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ isCreatingCharacter: false });
          }
        }
      },

      retryFailedCharacterLink: async (characterId) => {
        const { projectId, projectGeneration } = get();
        const failedCharacterLink = projectId
          ? (get().failedCharacterLinksByProject[projectId] ?? []).find((item) => !characterId || item.character.id === characterId)
          : undefined;
        if (!failedCharacterLink) throw new Error('There is no failed character link to retry');
        if (projectId !== failedCharacterLink.projectId) {
          throw new Error('Return to the project where the character was created before retrying');
        }

        set({ isCreatingCharacter: true, error: null });
        try {
          await voiceApi.linkCharacterToProject(projectId, failedCharacterLink.character.id, null);
          const character = failedCharacterLink.character;
          set((state) => {
            const pending = (state.failedCharacterLinksByProject[projectId] ?? [])
              .filter((item) => item.character.id !== character.id);
            const failedCharacterLinksByProject = { ...state.failedCharacterLinksByProject };
            if (pending.length) failedCharacterLinksByProject[projectId] = pending;
            else delete failedCharacterLinksByProject[projectId];
            if (!isCurrentProject(state, projectId, projectGeneration)) {
              return { failedCharacterLinksByProject };
            }
            return {
              failedCharacterLinksByProject,
              characters: state.characters.some((item) => item.id === character.id)
                ? state.characters
                : [...state.characters, character],
              charactersById: { ...state.charactersById, [character.id]: character },
              phasesByCharacter: state.phasesByCharacter[character.id]
                ? state.phasesByCharacter
                : { ...state.phasesByCharacter, [character.id]: [] },
              libraryMutationGeneration: state.libraryMutationGeneration + 1,
              isLoading: false,
            };
          });
        } catch (error) {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({
              error: `Could not link ${failedCharacterLink.character.name} to this project: ${errorMessage(error, 'link failed')}`,
            });
          }
          throw error;
        } finally {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ isCreatingCharacter: false });
          }
        }
      },

      createPhase: async (characterId, key, name) => {
        const keyText = key.trim();
        const nameText = name.trim();
        if (!keyText || !nameText) throw new Error('A phase needs a key and name');

        const { projectId, projectGeneration } = get();
        if (!projectId || !get().charactersById[characterId]) {
          throw new Error('Choose a narrative character from this project first');
        }

        let phase: CharacterPhase;
        try {
          phase = await voiceApi.createPhase(characterId, keyText, nameText, null);
        } catch (error) {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ error: `Could not create narrative phase: ${errorMessage(error, 'create failed')}` });
          }
          throw error;
        }

        if (!isCurrentProject(get(), projectId, projectGeneration)) return phase;
        const mutationGeneration = get().libraryMutationGeneration + 1;
        set({ libraryMutationGeneration: mutationGeneration, isLoading: false });
        try {
          const phases = await voiceApi.listPhases(characterId);
          const current = get();
          if (isCurrentProject(current, projectId, projectGeneration)
            && current.libraryMutationGeneration === mutationGeneration) {
            set((state) => ({
              phasesByCharacter: { ...state.phasesByCharacter, [characterId]: phases },
              phasesById: { ...state.phasesById, ...byId(phases) },
            }));
          }
          return phase;
        } catch (error) {
          if (isCurrentProject(get(), projectId, projectGeneration)
            && get().libraryMutationGeneration === mutationGeneration) {
            set({ error: `Created ${phase.name}, but could not refresh its phases: ${errorMessage(error, 'load failed')}` });
          }
          throw error;
        }
      },

      // =====================================================================
      // Boundaries
      // =====================================================================

      loadBoundaries: async (fileId) => {
        const { projectId, projectGeneration } = get();
        if (!projectId) return;

        try {
          const boundaries = await voiceApi.listPhaseBoundaries(projectId, fileId ?? null);
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ boundaries, boundaryIndex: indexBoundaries(boundaries) });
          }
        } catch (error) {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ error: errorMessage(error, 'Failed to load phase boundaries') });
          }
        }
      },

      markBoundary: async ({
        fileId,
        characterId,
        phaseId,
        fromSegmentId,
        note,
        decidedBy,
      }) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isMarking: true, error: null });
        try {
          const result = await voiceApi.markPhaseBoundary({
            projectId,
            fileId,
            characterId,
            phaseId,
            fromSegmentId,
            note: note ?? null,
            decidedBy: decidedBy ?? 'human',
          });

          await get().loadBoundaries();
          await get().refreshSegmentVoice(fileId);
          set({ isMarking: false });
          return result;
        } catch (error) {
          set({ error: errorMessage(error, 'Failed to mark phase boundary'), isMarking: false });
          throw error;
        }
      },

      clearBoundary: async (boundaryId, fileId) => {
        set({ isMarking: true, error: null });
        try {
          await voiceApi.clearPhaseBoundary(boundaryId);
          await get().loadBoundaries();
          await get().refreshSegmentVoice(fileId);
          set({ isMarking: false });
        } catch (error) {
          set({ error: errorMessage(error, 'Failed to clear phase boundary'), isMarking: false });
          throw error;
        }
      },

      confirmBoundary: async (status) => {
        const { boundary } = status;
        if (!boundary.from_segment_id) {
          throw new Error(
            'This boundary has no anchor segment, so it cannot be confirmed. Re-mark it from the segment where the phase starts.'
          );
        }
        return get().markBoundary({
          fileId: boundary.file_id,
          characterId: boundary.character_id,
          phaseId: boundary.phase_id,
          fromSegmentId: boundary.from_segment_id,
          note: boundary.note,
          decidedBy: 'human',
        });
      },

      // =====================================================================
      // Attribution
      // =====================================================================

      loadUnattributed: async (fileId) => {
        const { projectId, projectGeneration } = get();
        if (!projectId) return;

        try {
          const unattributed = await voiceApi.listUnattributedSpeakers(
            projectId,
            fileId ?? null
          );
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ unattributed });
          }
        } catch (error) {
          if (isCurrentProject(get(), projectId, projectGeneration)) {
            set({ error: errorMessage(error, 'Failed to load unattributed speakers') });
          }
        }
      },

      mapSpeakerToCharacter: async ({ alias, characterId, projectOnly }) => {
        const { projectId } = get();
        if (!projectId) throw new Error('No project selected');

        set({ isLoading: true, error: null });
        try {
          await voiceApi.addAlias(characterId, projectOnly ? projectId : null, alias);
          const result = await voiceApi.resolveSpeakers(projectId);
          set({ unattributed: result.unresolved, isLoading: false });

          const fileId = useEditorStore.getState().currentSegment?.file_id;
          if (fileId) await get().refreshSegmentVoice(fileId);

          return result;
        } catch (error) {
          set({ error: errorMessage(error, 'Failed to map speaker'), isLoading: false });
          throw error;
        }
      },

      setSegmentSpeaker: async (segmentId, characterId) => {
        await voiceApi.setSegmentSpeaker(segmentId, characterId, 'manual');
        const fileId = useEditorStore.getState().currentSegment?.file_id;
        if (fileId) await get().refreshSegmentVoice(fileId);
        await get().loadUnattributed();
      },

      // =====================================================================
      // Sync
      // =====================================================================

      refreshSegmentVoice: async (fileId) => {
        let fresh: Segment[];
        try {
          fresh = await segmentApi.listByFile(fileId);
        } catch {
          // A failed refresh leaves the grid showing stale voice fields, which
          // is recoverable; it must not fail the action that triggered it.
          return;
        }

        const voiceById = new Map(
          fresh.map((s) => [
            s.id,
            {
              speaker_raw: s.speaker_raw ?? null,
              speaker_id: s.speaker_id ?? null,
              speaker_source: s.speaker_source ?? null,
              phase_id: s.phase_id ?? null,
              phase_source: s.phase_source ?? null,
            },
          ])
        );

        const patch = (segment: Segment): Segment => {
          const voice = voiceById.get(segment.id);
          return voice ? { ...segment, ...voice } : segment;
        };

        useEditorStore.setState((state) => ({
          segments: state.segments.map(patch),
          filteredSegments: state.filteredSegments.map(patch),
          currentSegment: state.currentSegment ? patch(state.currentSegment) : null,
        }));
      },

      // =====================================================================
      // Selectors
      // =====================================================================

      boundariesAt: (fileId, idx) => get().boundaryIndex[boundaryKey(fileId, idx)] ?? [],

      characterName: (characterId) => {
        if (!characterId) return null;
        return get().charactersById[characterId]?.name ?? null;
      },

      phase: (phaseId) => {
        if (!phaseId) return null;
        return get().phasesById[phaseId] ?? null;
      },

      clearError: () => set({ error: null }),
    }),
    { name: 'voice-store' }
  )
);
