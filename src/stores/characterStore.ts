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
  SaveCardResult,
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
  /** Monotonic identity for the currently loaded project/card snapshot. */
  projectGeneration: number;
  /** Monotonic token for latest card-selection/rework request. */
  requestGeneration: number;
  /**
   * Last deletion epoch for each card. A load started before the barrier
   * filters that card; loads started in the barrier epoch or later trust the
   * backend and can therefore observe a restored card with the same ID.
   */
  deletionBarriers: Record<string, number>;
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
  ) => Promise<SaveCardResult | null>;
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
    (set, get) => {
      let saveGeneration = 0;
      let cardMutationGeneration = 0;
      let cardDeletionEpoch = 0;
      let cardLoadToken = 0;
      const committedCardRevisions = new Map<string, number>();
      const pendingSaveProjects = new Map<number, string | undefined>();
      const activeCardLoads = new Map<number, number>();
      const pendingBarrierRetirements = new Map<string, number>();

      const mutationGenerationFor = () => cardMutationGeneration;

      const nextCardMutationGeneration = (card: CharacterCard) => {
        cardMutationGeneration += 1;
        const committedRevision = committedCardRevisions.get(card.id) ?? 0;
        if (card.revision > committedRevision) {
          committedCardRevisions.set(card.id, card.revision);
        }
        return cardMutationGeneration;
      };

      const hasStaleCommittedCard = (cards: CharacterCard[]) =>
        cards.some((card) => {
          const committedRevision = committedCardRevisions.get(card.id);
          return committedRevision !== undefined && card.revision < committedRevision;
        });

      const isSavePendingForProject = (projectId: string | null) => {
        const targetProjectId = projectId ?? undefined;
        for (const pendingProjectId of pendingSaveProjects.values()) {
          if (pendingProjectId === targetProjectId) return true;
        }
        return false;
      };

      const nextRequestGeneration = () => {
        const requestGeneration = get().requestGeneration + 1;
        set({ requestGeneration });
        return requestGeneration;
      };
      const isCurrentProject = (
        projectId: string | undefined,
        projectGeneration: number
      ) => {
        const state = get();
        return (
          state.projectGeneration === projectGeneration &&
          (projectId === undefined ||
            state.activeProjectId === null ||
            state.activeProjectId === projectId)
        );
      };
      const isActiveProject = (projectId: string | undefined) => {
        const activeProjectId = get().activeProjectId;
        return (
          projectId === undefined ||
          activeProjectId === null ||
          activeProjectId === projectId
        );
      };
      const isCurrentRequest = (
        projectId: string | undefined,
        projectGeneration: number,
        requestGeneration: number
      ) =>
        isCurrentProject(projectId, projectGeneration) &&
        get().requestGeneration === requestGeneration;

      const nextSaveGeneration = (projectId: string | undefined) => {
        saveGeneration += 1;
        pendingSaveProjects.set(saveGeneration, projectId);
        return saveGeneration;
      };

      const settleSaveGeneration = (generation: number) => {
        if (!pendingSaveProjects.delete(generation)) return;
        set((state) => ({
          isSaving: isSavePendingForProject(state.activeProjectId),
        }));
      };

      const beginCardLoad = () => {
        const token = ++cardLoadToken;
        const deletionEpoch = cardDeletionEpoch;
        activeCardLoads.set(token, deletionEpoch);
        return { token, deletionEpoch };
      };

      const finishCardLoad = (
        token: number,
        deletionEpoch: number,
        mayRetireBarriers: boolean
      ) => {
        activeCardLoads.delete(token);
        const currentBarriers = get().deletionBarriers;
        if (mayRetireBarriers) {
          for (const [cardId, barrierEpoch] of Object.entries(currentBarriers)) {
            if (deletionEpoch >= barrierEpoch) {
              pendingBarrierRetirements.set(cardId, barrierEpoch);
            }
          }
        }

        const retiredBarriers: Array<[string, number]> = [];
        for (const [cardId, barrierEpoch] of pendingBarrierRetirements) {
          if (currentBarriers[cardId] !== barrierEpoch) {
            pendingBarrierRetirements.delete(cardId);
            continue;
          }
          const hasOlderLoad = Array.from(activeCardLoads.values()).some(
            (loadDeletionEpoch) => loadDeletionEpoch < barrierEpoch
          );
          if (!hasOlderLoad) {
            retiredBarriers.push([cardId, barrierEpoch]);
            pendingBarrierRetirements.delete(cardId);
          }
        }
        if (retiredBarriers.length === 0) return;

        set((state) => {
          const deletionBarriers = { ...state.deletionBarriers };
          for (const [cardId, barrierEpoch] of retiredBarriers) {
            if (deletionBarriers[cardId] === barrierEpoch) {
              delete deletionBarriers[cardId];
            }
          }
          return { deletionBarriers };
        });
      };

      return {
        cards: [],
        speakers: [],
        revisions: [],
        staleSegments: [],
        reworkRequests: [],
        selectedCardId: null,
        activeProjectId: null,
        projectGeneration: 0,
        requestGeneration: 0,
        deletionBarriers: {},
        pendingStaleCount: null,
        queuedReworkCount: null,
        isLoading: false,
        isSaving: false,
        error: null,

        loadCards: async (projectId) => {
          const cardLoad = beginCardLoad();
          const projectGeneration = get().projectGeneration + 1;
          const loadMutationGeneration = mutationGenerationFor();
          let mayRetireBarriers = false;
          const projectChanged = get().activeProjectId !== projectId;
          if (projectChanged) {
            set({
              activeProjectId: projectId,
              projectGeneration,
              cards: [],
              speakers: [],
              revisions: [],
              staleSegments: [],
              reworkRequests: [],
              selectedCardId: null,
              pendingStaleCount: null,
              queuedReworkCount: null,
              isLoading: true,
              isSaving: isSavePendingForProject(projectId),
              error: null,
            });
          } else {
            set({
              projectGeneration,
              isLoading: true,
              isSaving: isSavePendingForProject(projectId),
              error: null,
            });
          }
          const canPublishLoad = (cards?: CharacterCard[]) => {
            if (!isCurrentProject(projectId, projectGeneration)) return false;
            if (mutationGenerationFor() === loadMutationGeneration) return true;
            return cards !== undefined && !hasStaleCommittedCard(cards);
          };
          try {
            const [cards, speakers] = await Promise.all([
              characterApi.list(projectId),
              characterApi.listSpeakers(projectId),
            ]);
            if (!canPublishLoad(cards)) {
              if (isCurrentProject(projectId, projectGeneration)) set({ isLoading: false });
              return;
            }
            const { selectedCardId, deletionBarriers } = get();
            const blockedCardIds = new Set(
              cards
                .filter((card) => {
                  const barrierEpoch = deletionBarriers[card.id];
                  return (
                    barrierEpoch !== undefined && cardLoad.deletionEpoch < barrierEpoch
                  );
                })
                .map((card) => card.id)
            );
            const visibleCards = cards.filter((card) => !blockedCardIds.has(card.id));
            const visibleSpeakers = speakers.map((speaker) =>
              speaker.card_id && blockedCardIds.has(speaker.card_id)
                ? { ...speaker, card_id: null }
                : speaker
            );
            set({
              cards: visibleCards,
              speakers: visibleSpeakers,
              isLoading: false,
              selectedCardId:
                selectedCardId && visibleCards.some((c) => c.id === selectedCardId)
                  ? selectedCardId
                  : (visibleCards[0]?.id ?? null),
            });
            mayRetireBarriers = true;
          } catch (error) {
            if (!canPublishLoad()) {
              if (isCurrentProject(projectId, projectGeneration)) set({ isLoading: false });
              return;
            }
            set({ error: String(error), isLoading: false });
          } finally {
            finishCardLoad(cardLoad.token, cardLoad.deletionEpoch, mayRetireBarriers);
          }
        },

      selectCard: async (cardId) => {
        const projectGeneration = get().projectGeneration;
        const requestGeneration = nextRequestGeneration();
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
            notification: 'silent',
            operation: 'character-revision-refresh',
            context: { cardId },
          });
          if (
            isCurrentRequest(undefined, projectGeneration, requestGeneration) &&
            get().selectedCardId === cardId
          ) {
            set({ revisions });
          }
        } catch (error) {
          if (
            isCurrentRequest(undefined, projectGeneration, requestGeneration) &&
            get().selectedCardId === cardId
          ) {
            set({ error: String(error) });
          }
        }
      },

      createCard: async (projectId, name) => {
        const projectGeneration = get().projectGeneration;
        set({ error: null });
        try {
          const card = await characterApi.create(projectId, name);
          if (!isCurrentProject(projectId, projectGeneration)) return null;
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
          if (!isCurrentProject(projectId, projectGeneration)) return null;
          set({ error: String(error) });
          return null;
        }
      },

      saveCard: async (cardId, data, avatarPath, note, projectId) => {
        const saveActiveProjectId = get().activeProjectId;
        const saveProjectId =
          projectId ??
          saveActiveProjectId ??
          get().cards.find((card) => card.id === cardId)?.project_id;
        const saveProjectGenerationAtStart = get().projectGeneration;
        const requestGeneration = get().requestGeneration;
        const currentSaveGeneration = nextSaveGeneration(saveProjectId);
        if (isActiveProject(saveProjectId)) set({ isSaving: true, error: null });
        try {
          const result = await characterApi.save(cardId, data, avatarPath, note, projectId);
          settleSaveGeneration(currentSaveGeneration);
          // A successful API response means the durable transaction committed.
          // Invalidate every in-flight card-list snapshot before deciding
          // whether this view is still allowed to publish the result.
          const savedProjectId = saveProjectId ?? result.card.project_id;
          nextCardMutationGeneration(result.card);
          const saveProjectGeneration = get().projectGeneration;
          const isLatestSave = () => saveGeneration === currentSaveGeneration;
          const isSaveProjectActive = () => isActiveProject(savedProjectId);
          const selectedCardIsCurrent = () =>
            isLatestSave() &&
            isSaveProjectActive() &&
            get().projectGeneration === saveProjectGeneration &&
            get().requestGeneration === requestGeneration &&
            get().selectedCardId === cardId;
          const canPublishSaveDetails = () =>
            isLatestSave() &&
            isSaveProjectActive() &&
            get().requestGeneration === requestGeneration &&
            (get().selectedCardId === null || get().selectedCardId === cardId);

          const saveProjectIsActive = isSaveProjectActive();
          set((state) => {
            const hasCachedCard = state.cards.some((card) => card.id === cardId);
            // A shared card is canonical across projects. Reconcile an owner
            // save into any already-loaded linked-project cache, while only
            // appending a card when the saved project is the active view.
            if (!hasCachedCard && !saveProjectIsActive) return {};
            const cards = hasCachedCard
              ? state.cards.map((card) =>
                  card.id === cardId && card.revision <= result.card.revision
                    ? result.card
                    : card
                )
              : [...state.cards, result.card];
            if (!isLatestSave()) return { cards };
            return {
              cards,
              isSaving: isSavePendingForProject(state.activeProjectId),
              ...(canPublishSaveDetails()
                ? {
                    pendingStaleCount:
                      result.stale_segment_count !== null && result.stale_segment_count > 0
                        ? result.stale_segment_count
                        : null,
                    queuedReworkCount: null,
                  }
                : {}),
            };
          });

          // Revision history is derived UI data.  Refresh it after publishing
          // the committed card, and ignore late results from another project,
          // card selection, save, or project-generation snapshot.
          const refreshRevisions = async () => {
            try {
              const revisions = await characterApi.listRevisions(cardId, {
                notification: 'silent',
                operation: 'character-revision-refresh',
                context: { cardId },
              });
              if (selectedCardIsCurrent()) set({ revisions });
            } catch (revisionError) {
              if (selectedCardIsCurrent()) {
                set({
                  error: `Card saved, but revision history could not be refreshed: ${String(revisionError)}`,
                });
              }
            }
          };
          void refreshRevisions().catch(() => undefined);

          return result;
        } catch (error) {
          settleSaveGeneration(currentSaveGeneration);
          if (
            !isActiveProject(saveProjectId) ||
            (saveProjectId === undefined && get().activeProjectId !== saveActiveProjectId) ||
            get().projectGeneration !== saveProjectGenerationAtStart ||
            get().requestGeneration !== requestGeneration ||
            (get().selectedCardId !== null && get().selectedCardId !== cardId)
          ) {
            return null;
          }
          if (saveGeneration === currentSaveGeneration) {
            set({ error: String(error) });
          }
          return null;
        }
      },

      deleteCard: async (cardId, projectId, scope) => {
        const projectGeneration = get().projectGeneration;
        try {
          if (scope === 'unlink') {
            await characterApi.unlink(projectId, cardId);
          } else {
            await characterApi.deleteGlobally(projectId, cardId);
          }
          if (scope === 'unlink' && !isCurrentProject(projectId, projectGeneration)) return;
          if (scope === 'global') cardDeletionEpoch += 1;
          set((state) => {
            const cards = state.cards.filter((c) => c.id !== cardId);
            const deletionBarriers =
              scope === 'global'
                ? {
                    ...state.deletionBarriers,
                    [cardId]: Math.max(
                      state.deletionBarriers[cardId] ?? 0,
                      cardDeletionEpoch
                    ),
                  }
                : state.deletionBarriers;
            return {
              cards,
              deletionBarriers,
              speakers: state.speakers.map((s) =>
                (scope === 'global' && s.card_id === cardId) ||
                (scope === 'unlink' && s.project_id === projectId && s.card_id === cardId)
                  ? { ...s, card_id: null }
                  : s
              ),
              selectedCardId:
                state.selectedCardId === cardId
                  ? (cards[0]?.id ?? null)
                  : state.selectedCardId,
              revisions: state.selectedCardId === cardId ? [] : state.revisions,
              staleSegments: state.selectedCardId === cardId ? [] : state.staleSegments,
              reworkRequests: state.reworkRequests.filter((request) =>
                scope === 'unlink'
                  ? request.project_id !== projectId || request.card_id !== cardId
                  : request.card_id !== cardId
              ),
              pendingStaleCount: state.selectedCardId === cardId ? null : state.pendingStaleCount,
              queuedReworkCount: state.selectedCardId === cardId ? null : state.queuedReworkCount,
            };
          });
        } catch (error) {
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set({ error: String(error) });
        }
      },

      importCard: async (projectId, path) => {
        const projectGeneration = get().projectGeneration;
        set({ error: null });
        try {
          const card = await characterApi.import(projectId, path);
          if (!isCurrentProject(projectId, projectGeneration)) return null;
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
              notification: 'silent',
              operation: 'character-import-revision-refresh',
              context: { cardId: card.id },
            });
            if (
              isCurrentProject(projectId, projectGeneration) &&
              get().selectedCardId === card.id
            ) {
              set({ revisions });
            }
          } catch (revisionError) {
            // The card is already durably imported.  Keep it in state and
            // report the optional history refresh separately so a retry cannot
            // import a duplicate card.
            if (isCurrentProject(projectId, projectGeneration)) {
              set({
                error: `Card imported, but revision history could not be refreshed: ${String(revisionError)}`,
              });
            }
          }
          return card;
        } catch (error) {
          if (!isCurrentProject(projectId, projectGeneration)) return null;
          set({ error: String(error) });
          return null;
        }
      },

      exportCard: async (cardId, path, spec) => {
        const projectGeneration = get().projectGeneration;
        set({ error: null });
        try {
          const written = await characterApi.export(cardId, path, spec);
          if (!isCurrentProject(undefined, projectGeneration)) return null;
          return written;
        } catch (error) {
          if (!isCurrentProject(undefined, projectGeneration)) return null;
          set({ error: String(error) });
          return null;
        }
      },

      setSpeakerCard: async (projectId, speaker, cardId) => {
        const projectGeneration = get().projectGeneration;
        try {
          await characterApi.setSpeakerCard(projectId, speaker, cardId);
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set((state) => ({
            speakers: state.speakers.map((s) =>
              s.project_id === projectId && s.speaker === speaker
                ? { ...s, card_id: cardId }
                : s
            ),
          }));
        } catch (error) {
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set({ error: String(error) });
        }
      },

      loadStaleSegments: async (cardId, projectId) => {
        const projectGeneration = get().projectGeneration;
        try {
          const staleSegments = await characterApi.listStaleSegments(cardId, projectId);
          if (!isCurrentProject(projectId, projectGeneration)) return;
          if (get().selectedCardId && get().selectedCardId !== cardId) return;
          set({ staleSegments });
        } catch (error) {
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set({ error: String(error) });
        }
      },

      requestRework: async (cardId, segmentIds, note, projectId) => {
        if (segmentIds.length === 0) return 0;
        const projectGeneration = get().projectGeneration;
        const requestGeneration = nextRequestGeneration();
        try {
          const queued = await characterApi.requestRework(cardId, segmentIds, note, projectId);
          if (!isCurrentRequest(projectId, projectGeneration, requestGeneration)) return null;
          set({ pendingStaleCount: null, queuedReworkCount: queued });
          return queued;
        } catch (error) {
          if (!isCurrentRequest(projectId, projectGeneration, requestGeneration)) return null;
          set({ error: String(error) });
          return null;
        }
      },

      loadReworkRequests: async (projectId, status) => {
        const projectGeneration = get().projectGeneration;
        try {
          const reworkRequests = await characterApi.listReworkRequests(projectId, status);
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set({ reworkRequests });
        } catch (error) {
          if (!isCurrentProject(projectId, projectGeneration)) return;
          set({ error: String(error) });
        }
      },

      updateReworkRequest: async (requestId, status, assignee = 'unassigned') => {
        const projectGeneration = get().projectGeneration;
        try {
          await characterApi.updateReworkRequest(requestId, status, assignee);
          if (!isCurrentProject(undefined, projectGeneration)) return;
          set((state) => ({
            reworkRequests: state.reworkRequests.map((r) =>
              r.id === requestId ? { ...r, status, assignee } : r
            ),
          }));
        } catch (error) {
          if (!isCurrentProject(undefined, projectGeneration)) return;
          set({ error: String(error) });
        }
      },

      dismissStalePrompt: () => {
        nextRequestGeneration();
        set({ pendingStaleCount: null, queuedReworkCount: null });
      },

      clearError: () => set({ error: null }),
      };
    },
    { name: 'character-store' }
  )
);
