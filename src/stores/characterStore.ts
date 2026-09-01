/**
 * Character Card Store
 *
 * Cards are per-character voice references used by AI translation and
 * proofreading. Saving a card is deliberately inert: it snapshots a revision
 * and reports how many translated lines predate it, but never rewrites,
 * retranslates or queues anything on its own. Queuing happens only through
 * `requestRework`, which the user triggers explicitly.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type {
  CharacterCard,
  CharacterCardData,
  CharacterCardRevision,
  ReworkAssignee,
  ReworkRequest,
  ReworkStatus,
  SpeakerMapping,
  StaleSegment,
  CardSpec,
} from '../types';
import { characterApi } from '../lib/api';

export type CharacterCardRemovalScope = 'unlink' | 'global';

interface CharacterState {
  cards: CharacterCard[];
  speakers: SpeakerMapping[];
  revisions: CharacterCardRevision[];
  staleSegments: StaleSegment[];
  reworkRequests: ReworkRequest[];
  selectedCardId: string | null;
  activeProjectId: string | null;
  /** Stale count reported by the last save, shown as an opt-in prompt. */
  pendingStaleCount: number | null;
  queuedReworkCount: number | null;
  isLoading: boolean;
  isSaving: boolean;
  error: string | null;

  loadCards: (projectId: string) => Promise<void>;
  selectCard: (cardId: string | null) => Promise<void>;
  createCard: (projectId: string, name: string) => Promise<CharacterCard | null>;
  saveCard: (
    cardId: string,
    data: CharacterCardData,
    avatarPath?: string | null,
    note?: string,
    projectId?: string
  ) => Promise<number | null>;
  deleteCard: (
    cardId: string,
    projectId: string,
    scope: CharacterCardRemovalScope
  ) => Promise<void>;
  importCard: (projectId: string, path: string) => Promise<CharacterCard | null>;
  exportCard: (cardId: string, path: string, spec: CardSpec) => Promise<string | null>;
  setSpeakerCard: (
    projectId: string,
    speaker: string,
    cardId: string | null
  ) => Promise<void>;
  loadStaleSegments: (cardId: string, projectId?: string) => Promise<void>;
  requestRework: (
    cardId: string,
    segmentIds: string[],
    note?: string,
    projectId?: string
  ) => Promise<number | null>;
  loadReworkRequests: (projectId: string, status?: ReworkStatus) => Promise<void>;
  updateReworkRequest: (
    requestId: string,
    status: ReworkStatus,
    assignee?: ReworkAssignee
  ) => Promise<void>;
  dismissStalePrompt: () => void;
  clearError: () => void;
}

export const useCharacterStore = create<CharacterState>()(
  devtools(
    (set, get) => ({
      cards: [],
      speakers: [],
      revisions: [],
      staleSegments: [],
      reworkRequests: [],
      selectedCardId: null,
      activeProjectId: null,
      pendingStaleCount: null,
      queuedReworkCount: null,
      isLoading: false,
      isSaving: false,
      error: null,

      loadCards: async (projectId) => {
        const projectChanged = get().activeProjectId !== projectId;
        if (projectChanged) {
          set({
            activeProjectId: projectId,
            cards: [],
            speakers: [],
            revisions: [],
            staleSegments: [],
            reworkRequests: [],
            selectedCardId: null,
            pendingStaleCount: null,
            queuedReworkCount: null,
            isLoading: true,
            error: null,
          });
        } else {
          set({ isLoading: true, error: null });
        }
        try {
          const [cards, speakers] = await Promise.all([
            characterApi.list(projectId),
            characterApi.listSpeakers(projectId),
          ]);
          if (get().activeProjectId !== projectId) return;
          const { selectedCardId } = get();
          set({
            cards,
            speakers,
            isLoading: false,
            selectedCardId:
              selectedCardId && cards.some((c) => c.id === selectedCardId)
                ? selectedCardId
                : (cards[0]?.id ?? null),
          });
        } catch (error) {
          if (get().activeProjectId !== projectId) return;
          set({ error: String(error), isLoading: false });
        }
      },

      selectCard: async (cardId) => {
        set({
          selectedCardId: cardId,
          revisions: [],
          staleSegments: [],
          pendingStaleCount: null,
          queuedReworkCount: null,
        });
        if (!cardId) return;
        try {
          const revisions = await characterApi.listRevisions(cardId, {
            notify: false,
            operation: 'character-revision-refresh',
            context: { cardId },
          });
          if (get().selectedCardId === cardId) set({ revisions });
        } catch (error) {
          if (get().selectedCardId === cardId) set({ error: String(error) });
        }
      },

      createCard: async (projectId, name) => {
        set({ error: null });
        try {
          const card = await characterApi.create(projectId, name);
          set((state) => ({
            cards: [...state.cards, card],
            selectedCardId: card.id,
            revisions: [],
            staleSegments: [],
            pendingStaleCount: null,
            queuedReworkCount: null,
          }));
          return card;
        } catch (error) {
          set({ error: String(error) });
          return null;
        }
      },

      saveCard: async (cardId, data, avatarPath, note, projectId) => {
        set({ isSaving: true, error: null });
        try {
          const result = await characterApi.save(cardId, data, avatarPath, note, projectId);
          const revisions = await characterApi.listRevisions(cardId, {
            notify: false,
            operation: 'character-revision-refresh',
            context: { cardId },
          });
          if (projectId && get().activeProjectId !== projectId) {
            set({ isSaving: false });
            return null;
          }
          set((state) => ({
            cards: state.cards.map((c) => (c.id === cardId ? result.card : c)),
            revisions,
            isSaving: false,
            pendingStaleCount:
              result.stale_segment_count > 0 ? result.stale_segment_count : null,
            queuedReworkCount: null,
          }));
          return result.stale_segment_count;
        } catch (error) {
          set({ error: String(error), isSaving: false });
          return null;
        }
      },

      deleteCard: async (cardId, projectId, scope) => {
        try {
          if (scope === 'unlink') {
            await characterApi.unlink(projectId, cardId);
          } else {
            await characterApi.deleteGlobally(projectId, cardId);
          }
          set((state) => {
            const cards = state.cards.filter((c) => c.id !== cardId);
            return {
              cards,
              speakers: state.speakers.map((s) =>
                s.card_id === cardId ? { ...s, card_id: null } : s
              ),
              selectedCardId:
                state.selectedCardId === cardId
                  ? (cards[0]?.id ?? null)
                  : state.selectedCardId,
              revisions: state.selectedCardId === cardId ? [] : state.revisions,
              staleSegments: state.selectedCardId === cardId ? [] : state.staleSegments,
              reworkRequests: [],
              pendingStaleCount: state.selectedCardId === cardId ? null : state.pendingStaleCount,
              queuedReworkCount: state.selectedCardId === cardId ? null : state.queuedReworkCount,
            };
          });
        } catch (error) {
          set({ error: String(error) });
        }
      },

      importCard: async (projectId, path) => {
        set({ error: null });
        try {
          const card = await characterApi.import(projectId, path);
          set((state) => ({
            cards: [...state.cards.filter((c) => c.id !== card.id), card],
            selectedCardId: card.id,
            revisions: [],
            staleSegments: [],
            reworkRequests: [],
            pendingStaleCount: null,
            queuedReworkCount: null,
          }));
          try {
            const revisions = await characterApi.listRevisions(card.id, {
              notify: false,
              operation: 'character-import-revision-refresh',
              context: { cardId: card.id },
            });
            if (get().selectedCardId === card.id) set({ revisions });
          } catch (revisionError) {
            // The card is already durably imported.  Keep it in state and
            // report the optional history refresh separately so a retry cannot
            // import a duplicate card.
            set({
              error: `Card imported, but revision history could not be refreshed: ${String(revisionError)}`,
            });
          }
          return card;
        } catch (error) {
          set({ error: String(error) });
          return null;
        }
      },

      exportCard: async (cardId, path, spec) => {
        set({ error: null });
        try {
          return await characterApi.export(cardId, path, spec);
        } catch (error) {
          set({ error: String(error) });
          return null;
        }
      },

      setSpeakerCard: async (projectId, speaker, cardId) => {
        try {
          await characterApi.setSpeakerCard(projectId, speaker, cardId);
          set((state) => ({
            speakers: state.speakers.map((s) =>
              s.project_id === projectId && s.speaker === speaker
                ? { ...s, card_id: cardId }
                : s
            ),
          }));
        } catch (error) {
          set({ error: String(error) });
        }
      },

      loadStaleSegments: async (cardId, projectId) => {
        try {
          const staleSegments = await characterApi.listStaleSegments(cardId, projectId);
          if (projectId && get().activeProjectId !== projectId) return;
          if (get().selectedCardId && get().selectedCardId !== cardId) return;
          set({ staleSegments });
        } catch (error) {
          if (projectId && get().activeProjectId !== projectId) return;
          set({ error: String(error) });
        }
      },

      requestRework: async (cardId, segmentIds, note, projectId) => {
        if (segmentIds.length === 0) return 0;
        try {
          const queued = await characterApi.requestRework(cardId, segmentIds, note, projectId);
          if (projectId && get().activeProjectId !== projectId) return null;
          set({ pendingStaleCount: null, queuedReworkCount: queued });
          return queued;
        } catch (error) {
          if (projectId && get().activeProjectId !== projectId) return null;
          set({ error: String(error) });
          return null;
        }
      },

      loadReworkRequests: async (projectId, status) => {
        try {
          const reworkRequests = await characterApi.listReworkRequests(projectId, status);
          if (get().activeProjectId !== projectId) return;
          set({ reworkRequests });
        } catch (error) {
          if (get().activeProjectId !== projectId) return;
          set({ error: String(error) });
        }
      },

      updateReworkRequest: async (requestId, status, assignee = 'unassigned') => {
        try {
          await characterApi.updateReworkRequest(requestId, status, assignee);
          set((state) => ({
            reworkRequests: state.reworkRequests.map((r) =>
              r.id === requestId ? { ...r, status, assignee } : r
            ),
          }));
        } catch (error) {
          set({ error: String(error) });
        }
      },

      dismissStalePrompt: () => set({ pendingStaleCount: null, queuedReworkCount: null }),

      clearError: () => set({ error: null }),
    }),
    { name: 'character-store' }
  )
);
