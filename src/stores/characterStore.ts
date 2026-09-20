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
  ReworkRequestPatch,
  ReworkStatus,
  SpeakerMapping,
  StaleSegment,
  CardSpec,
  SaveCardResult,
} from '../types';
import { characterApi } from '../lib/api';

export type CharacterCardRemovalScope = 'unlink' | 'global';

type CharacterCardLoadToken = string;
type CharacterCardLoadProjection = Readonly<Record<CharacterCardLoadToken, true>>;
interface CharacterCardDeletionBarrier {
  /** JSON-safe projection of the private active-load identity set. */
  pendingLoads: CharacterCardLoadProjection;
  /** Saves captured before the deletion/unlink completed. */
  pendingSaves?: CharacterCardLoadProjection;
  /** Speaker assignments captured before the deletion/unlink completed. */
  pendingSpeakers?: CharacterCardLoadProjection;
}

interface CommittedCardMutation {
  projectId: string | undefined;
  card: CharacterCard;
  generation: number;
}

interface CommittedSpeakerMutation {
  mapping: SpeakerMapping;
  generation: number;
}

interface PendingSpeakerMutation {
  projectId: string;
  cardId: string | null;
  intentKey: string;
  intentGeneration: number;
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const pendingLoadProjectionFor = (barrier: unknown): CharacterCardLoadProjection => {
  if (!isRecord(barrier) || !isRecord(barrier.pendingLoads)) return {};
  const pendingLoads: Record<CharacterCardLoadToken, true> = {};
  for (const token of Object.keys(barrier.pendingLoads)) pendingLoads[token] = true;
  return pendingLoads;
};

const hasPendingLoad = (barrier: unknown, token: CharacterCardLoadToken) =>
  Object.prototype.hasOwnProperty.call(pendingLoadProjectionFor(barrier), token);

const pendingSaveProjectionFor = (barrier: unknown): CharacterCardLoadProjection => {
  if (!isRecord(barrier) || !isRecord(barrier.pendingSaves)) return {};
  const pendingSaves: Record<CharacterCardLoadToken, true> = {};
  for (const token of Object.keys(barrier.pendingSaves)) pendingSaves[token] = true;
  return pendingSaves;
};

const hasPendingSave = (barrier: unknown, token: string) =>
  Object.prototype.hasOwnProperty.call(pendingSaveProjectionFor(barrier), token);

const pendingSpeakerProjectionFor = (barrier: unknown): CharacterCardLoadProjection => {
  if (!isRecord(barrier) || !isRecord(barrier.pendingSpeakers)) return {};
  const pendingSpeakers: Record<CharacterCardLoadToken, true> = {};
  for (const token of Object.keys(barrier.pendingSpeakers)) pendingSpeakers[token] = true;
  return pendingSpeakers;
};

const hasPendingSpeaker = (barrier: unknown, token: string) =>
  Object.prototype.hasOwnProperty.call(pendingSpeakerProjectionFor(barrier), token);

const relationBarrierKey = (projectId: string, cardId: string) =>
  `${projectId}\u0000${cardId}`;

let resetCharacterConcurrencyState = () => undefined;

export const resetCharacterStoreConcurrencyState = () => resetCharacterConcurrencyState();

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
   * Loads captured by each successful global deletion. Only those responses
   * are filtered; a load that starts after deletion trusts backend truth and
   * can therefore observe a restored card with the same ID.
   */
  deletionBarriers: Record<string, CharacterCardDeletionBarrier>;
  /** Relation-scoped barriers for cards unlinked from a project. */
  unlinkBarriers: Record<string, CharacterCardDeletionBarrier>;
  speakerIntentGeneration: number;
  speakerIntentOwners: Record<string, number>;
  staleLoadGeneration: number;
  reworkLoadGeneration: number;
  deletionGeneration: number;
  projectDeletionGenerations: Record<string, number>;
  cardMutationGenerations: Record<string, number>;
  speakerCardMutationGenerations: Record<string, number>;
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
  loadStaleSegments: (cardId: string, projectId?: string) => Promise<StaleSegment[] | null>;
  requestRework: (
    cardId: string,
    segmentIds: string[],
    note?: string,
    projectId?: string
  ) => Promise<number | null>;
  loadReworkRequests: (projectId: string, status?: ReworkStatus) => Promise<void>;
  updateReworkRequest: (
    requestId: string,
    patch: ReworkRequestPatch
  ) => Promise<void>;
  dismissStalePrompt: () => void;
  clearError: () => void;
}

export const useCharacterStore = create<CharacterState>()(
  devtools(
    (set, get) => {
      let saveGeneration = 0;
      let cardMutationGeneration = 0;
      const committedCardRevisions = new Map<string, number>();
      const committedCardMutations = new Map<string, CommittedCardMutation>();
      const committedSpeakerMutations = new Map<string, CommittedSpeakerMutation>();
      const pendingSaveProjects = new Map<number, string | undefined>();
      const pendingSaveCards = new Map<number, string>();
      const pendingSpeakerMutations = new Map<number, PendingSpeakerMutation>();
      const speakerMutationTails = new Map<string, Promise<void>>();
      const reworkMutationTails = new Map<string, Promise<void>>();
      const reworkMutationVersions = new Map<string, number>();
      const committedReworkMutations = new Map<string, {
        projectId: string;
        status: ReworkStatus;
        assignee: ReworkAssignee;
      }>();
      const implicitHistoryInFlight = new Set<string>();
      let speakerMutationGeneration = 0;
      let reworkMutationGeneration = 0;
      const activeCardLoads = new Map<CharacterCardLoadToken, string>();
      // This identity is deliberately never reset with Zustand state. BigInt
      // keeps the string token collision-safe beyond Number.MAX_SAFE_INTEGER.
      let nextCardLoadIdentity = 0n;

      resetCharacterConcurrencyState = () => {
        saveGeneration = 0;
        cardMutationGeneration = 0;
        speakerMutationGeneration = 0;
        committedCardRevisions.clear();
        committedCardMutations.clear();
        committedSpeakerMutations.clear();
        pendingSaveProjects.clear();
        pendingSaveCards.clear();
        pendingSpeakerMutations.clear();
        speakerMutationTails.clear();
        reworkMutationTails.clear();
        reworkMutationVersions.clear();
        committedReworkMutations.clear();
        implicitHistoryInFlight.clear();
        activeCardLoads.clear();
        nextCardLoadIdentity = 0n;
        reworkMutationGeneration = 0;
      };

      const mutationGenerationFor = () => cardMutationGeneration;

      const nextCardMutationGeneration = (card: CharacterCard, projectId = card.project_id) => {
        cardMutationGeneration += 1;
        const committedRevision = committedCardRevisions.get(card.id) ?? 0;
        if (card.revision > committedRevision) {
          committedCardRevisions.set(card.id, card.revision);
        }
        committedCardMutations.set(card.id, {
          projectId,
          card,
          generation: cardMutationGeneration,
        });
        return cardMutationGeneration;
      };

      const nextSpeakerMutationGeneration = (
        projectId: string,
        speaker: string,
        cardId: string | null
      ) => {
        cardMutationGeneration += 1;
        const currentMapping = get().speakers.find(
          (mapping) => mapping.project_id === projectId && mapping.speaker === speaker
        );
        committedSpeakerMutations.set(`${projectId}\u0000${speaker}`, {
          mapping: {
            project_id: projectId,
            speaker,
            card_id: cardId,
            segment_count: currentMapping?.segment_count ?? 0,
          },
          generation: cardMutationGeneration,
        });
        return cardMutationGeneration;
      };

      const bumpSpeakerCardMutationGenerations = (
        projectId: string,
        cardIds: Array<string | null>
      ) => {
        const keys = [...new Set(cardIds.filter((id): id is string => id !== null))]
          .map((cardId) => relationBarrierKey(projectId, cardId));
        if (keys.length === 0) return;
        set((state) => {
          const next = { ...(state.speakerCardMutationGenerations ?? {}) };
          for (const key of keys) next[key] = (next[key] ?? 0) + 1;
          return { speakerCardMutationGenerations: next };
        });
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

      const beginSave = (cardId: string, projectId: string | undefined) => {
        const generation = nextSaveGeneration(projectId);
        pendingSaveCards.set(generation, cardId);
        return generation;
      };

      const barrierWithOperationRemoved = (
        barrier: unknown,
        operation: 'load' | 'save' | 'speaker',
        token: string
      ): CharacterCardDeletionBarrier | null => {
        const pendingLoads = { ...pendingLoadProjectionFor(barrier) };
        const pendingSaves = { ...pendingSaveProjectionFor(barrier) };
        const pendingSpeakers = { ...pendingSpeakerProjectionFor(barrier) };
        if (operation === 'load') delete pendingLoads[token];
        else if (operation === 'save') delete pendingSaves[token];
        else delete pendingSpeakers[token];
        if (
          Object.keys(pendingLoads).length === 0 &&
          Object.keys(pendingSaves).length === 0 &&
          Object.keys(pendingSpeakers).length === 0
        ) return null;
        return {
          pendingLoads,
          ...(Object.keys(pendingSaves).length > 0 ? { pendingSaves } : {}),
          ...(Object.keys(pendingSpeakers).length > 0 ? { pendingSpeakers } : {}),
        };
      };

      const settleSaveGeneration = (generation: number) => {
        if (!pendingSaveProjects.delete(generation)) return;
        pendingSaveCards.delete(generation);
        set((state) => ({
          isSaving: isSavePendingForProject(state.activeProjectId),
          deletionBarriers: Object.fromEntries(
            Object.entries(state.deletionBarriers ?? {}).flatMap(([cardId, barrier]) => {
              const nextBarrier = barrierWithOperationRemoved(barrier, 'save', String(generation));
              return nextBarrier ? [[cardId, nextBarrier]] : [];
            })
          ),
          unlinkBarriers: Object.fromEntries(
            Object.entries(state.unlinkBarriers ?? {}).flatMap(([key, barrier]) => {
              const nextBarrier = barrierWithOperationRemoved(barrier, 'save', String(generation));
              return nextBarrier ? [[key, nextBarrier]] : [];
            })
          ),
        }));
      };

      const settleSpeakerMutation = (generation: number) => {
        pendingSpeakerMutations.delete(generation);
        set((state) => ({
          deletionBarriers: Object.fromEntries(
            Object.entries(state.deletionBarriers ?? {}).flatMap(([cardId, barrier]) => {
              const nextBarrier = barrierWithOperationRemoved(barrier, 'speaker', String(generation));
              return nextBarrier ? [[cardId, nextBarrier]] : [];
            })
          ),
          unlinkBarriers: Object.fromEntries(
            Object.entries(state.unlinkBarriers ?? {}).flatMap(([key, barrier]) => {
              const nextBarrier = barrierWithOperationRemoved(barrier, 'speaker', String(generation));
              return nextBarrier ? [[key, nextBarrier]] : [];
            })
          ),
        }));
      };

      const nextCardDataMutation = (cardId: string) => {
        const generation = (get().cardMutationGenerations?.[cardId] ?? 0) + 1;
        set((state) => ({
          cardMutationGenerations: {
            ...(state.cardMutationGenerations ?? {}),
            [cardId]: generation,
          },
        }));
        return generation;
      };

      const speakerMutationIsBlocked = (
        state: CharacterState,
        projectId: string,
        cardId: string | null,
        generation: number
      ) => cardId !== null && (
        hasPendingSpeaker(state.deletionBarriers?.[cardId], String(generation)) ||
        hasPendingSpeaker(
          state.unlinkBarriers?.[relationBarrierKey(projectId, cardId)],
          String(generation)
        )
      );

      const beginCardLoad = (projectId: string) => {
        const token = `character-card-load-${nextCardLoadIdentity.toString(36)}`;
        nextCardLoadIdentity += 1n;
        activeCardLoads.set(token, projectId);
        return token;
      };

      const finishCardLoad = (token: CharacterCardLoadToken) => {
        activeCardLoads.delete(token);
        set((state) => {
          const removeFrom = (barriers: Record<string, CharacterCardDeletionBarrier> | undefined) =>
            Object.fromEntries(
              Object.entries(barriers ?? {}).flatMap(([key, barrier]) => {
                const nextBarrier = barrierWithOperationRemoved(barrier, 'load', token);
                return nextBarrier ? [[key, nextBarrier]] : [];
              })
            );
          return {
            deletionBarriers: removeFrom(state.deletionBarriers),
            unlinkBarriers: removeFrom(state.unlinkBarriers),
          };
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
        unlinkBarriers: {},
        speakerIntentGeneration: 0,
        speakerIntentOwners: {},
        staleLoadGeneration: 0,
        reworkLoadGeneration: 0,
        deletionGeneration: 0,
        projectDeletionGenerations: {},
        cardMutationGenerations: {},
        speakerCardMutationGenerations: {},
        pendingStaleCount: null,
        queuedReworkCount: null,
        isLoading: false,
        isSaving: false,
        error: null,

        loadCards: async (projectId) => {
          const cardLoad = beginCardLoad(projectId);
          const projectGeneration = get().projectGeneration + 1;
          const loadMutationGeneration = mutationGenerationFor();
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
            const reconciledCards = new Map(cards.map((card) => [card.id, card]));
            for (const mutation of committedCardMutations.values()) {
              if (
                mutation.generation > loadMutationGeneration &&
                mutation.projectId === projectId
              ) {
                const snapshotCard = reconciledCards.get(mutation.card.id);
                if (!snapshotCard || snapshotCard.revision <= mutation.card.revision) {
                  reconciledCards.set(mutation.card.id, mutation.card);
                }
              }
            }
            const reconciledCardList = [...reconciledCards.values()];
            if (!canPublishLoad(reconciledCardList)) {
              if (isCurrentProject(projectId, projectGeneration)) set({ isLoading: false });
              return;
            }
            const { selectedCardId, deletionBarriers } = get();
            const { unlinkBarriers = {} } = get();
            const barrierBlocksCard = (cardId: string) =>
              hasPendingLoad(deletionBarriers[cardId], cardLoad) ||
              hasPendingLoad(unlinkBarriers[relationBarrierKey(projectId, cardId)], cardLoad);
            const visibleCards = reconciledCardList.filter((card) => !barrierBlocksCard(card.id));
            const reconciledSpeakers = new Map(
              speakers.map((speaker) => [`${speaker.project_id}\u0000${speaker.speaker}`, speaker])
            );
            const pendingSpeakerKeys = new Set(
              [...pendingSpeakerMutations.values()]
                .filter((pending) => pending.projectId === projectId)
                .map((pending) => pending.intentKey)
            );
            for (const [key, mutation] of committedSpeakerMutations) {
              if (
                (mutation.generation > loadMutationGeneration || pendingSpeakerKeys.has(key)) &&
                mutation.mapping.project_id === projectId
              ) {
                const snapshotSpeaker = reconciledSpeakers.get(key);
                reconciledSpeakers.set(key, {
                  ...(snapshotSpeaker ?? mutation.mapping),
                  card_id: mutation.mapping.card_id ?? null,
                });
              }
            }
            const visibleSpeakers = [...reconciledSpeakers.values()].map((speaker) =>
              speaker.card_id && barrierBlocksCard(speaker.card_id)
                ? { ...speaker, card_id: null }
                : speaker
            );
            const nextSelectedCardId =
              selectedCardId && visibleCards.some((c) => c.id === selectedCardId)
                ? selectedCardId
                : (visibleCards[0]?.id ?? null);
            const selectionChanged = nextSelectedCardId !== selectedCardId;
            const historyRequestGeneration = selectionChanged
              ? nextRequestGeneration()
              : get().requestGeneration;
            const priorSelectionHistory = get().revisions;
            const preservePriorSelectionHistory =
              selectionChanged &&
              nextSelectedCardId !== null &&
              priorSelectionHistory.length > 0 &&
              priorSelectionHistory.every((revision) => revision.card_id === nextSelectedCardId);
            set({
              cards: visibleCards,
              speakers: visibleSpeakers,
              isLoading: false,
              selectedCardId: nextSelectedCardId,
              ...(selectionChanged
                ? {
                    revisions: preservePriorSelectionHistory ? priorSelectionHistory : [],
                    staleSegments: preservePriorSelectionHistory ? get().staleSegments : [],
                    pendingStaleCount: preservePriorSelectionHistory
                      ? get().pendingStaleCount
                      : null,
                    queuedReworkCount: preservePriorSelectionHistory
                      ? get().queuedReworkCount
                      : null,
                  }
                : {}),
            });
            const historyKey = `${projectId}\u0000${nextSelectedCardId ?? ''}`;
            if (
              selectionChanged &&
              nextSelectedCardId &&
              !implicitHistoryInFlight.has(historyKey)
            ) {
              implicitHistoryInFlight.add(historyKey);
              const historyCardMutationGeneration =
                get().cardMutationGenerations?.[nextSelectedCardId] ?? 0;
              const historySaveGeneration = saveGeneration;
              const refreshImplicitSelectionHistory = async () => {
                try {
                  const revisions = await characterApi.listRevisions(nextSelectedCardId, {
                    notification: 'silent',
                    operation: 'character-revision-refresh',
                    context: { projectId, cardId: nextSelectedCardId },
                  });
                  if (
                    isCurrentRequest(projectId, projectGeneration, historyRequestGeneration) &&
                    get().selectedCardId === nextSelectedCardId &&
                    (get().cardMutationGenerations?.[nextSelectedCardId] ?? 0) ===
                      historyCardMutationGeneration &&
                    saveGeneration === historySaveGeneration
                  ) {
                    if (revisions.length > 0 || !preservePriorSelectionHistory) set({ revisions });
                  }
                } catch (historyError) {
                  if (
                    isCurrentRequest(projectId, projectGeneration, historyRequestGeneration) &&
                    get().selectedCardId === nextSelectedCardId &&
                    (get().cardMutationGenerations?.[nextSelectedCardId] ?? 0) ===
                      historyCardMutationGeneration &&
                    saveGeneration === historySaveGeneration
                  ) {
                    set({ error: String(historyError) });
                  }
                }
              };
              void refreshImplicitSelectionHistory()
                .catch(() => undefined)
                .finally(() => implicitHistoryInFlight.delete(historyKey));
            }
          } catch (error) {
            if (!canPublishLoad()) {
              if (isCurrentProject(projectId, projectGeneration)) set({ isLoading: false });
              return;
            }
            set({ error: String(error), isLoading: false });
          } finally {
            finishCardLoad(cardLoad);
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
          nextCardMutationGeneration(card, projectId);
          nextCardDataMutation(card.id);
          if (!isActiveProject(projectId)) return card;
          set((state) => ({
            cards: [...state.cards.filter((current) => current.id !== card.id), card],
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
        const currentSaveGeneration = beginSave(cardId, saveProjectId);
        if (isActiveProject(saveProjectId)) set({ isSaving: true, error: null });
        try {
          const result = await characterApi.save(cardId, data, avatarPath, note, projectId);
          nextCardDataMutation(cardId);
          const saveToken = String(currentSaveGeneration);
          const stateAtCommit = get();
          const blockedByBarrier =
            hasPendingSave(stateAtCommit.deletionBarriers?.[cardId], saveToken) ||
            Object.values(stateAtCommit.unlinkBarriers ?? {}).some((barrier) =>
              hasPendingSave(barrier, saveToken)
            );
          settleSaveGeneration(currentSaveGeneration);
          if (blockedByBarrier) return result;
          // A successful API response means the durable transaction committed.
          // Invalidate every in-flight card-list snapshot before deciding
          // whether this view is still allowed to publish the result.
          const savedProjectId = saveProjectId ?? result.card.project_id;
          nextCardMutationGeneration(result.card, savedProjectId);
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
          const publishToVisibleState = scope === 'global' || get().activeProjectId === projectId;
          cardMutationGeneration += 1;
          const deletionGeneration = scope === 'global'
            ? get().deletionGeneration + 1
            : get().deletionGeneration;
          const projectDeletionGeneration =
            (get().projectDeletionGenerations?.[projectId] ?? 0) + 1;
          set((state) => {
            if (scope === 'global') {
              // A restored card may legitimately reuse the ID at a lower
              // revision. Do not let pre-delete watermarks reject that fresh
              // backend truth when an unrelated mutation overlaps its load.
              committedCardRevisions.delete(cardId);
              committedCardMutations.delete(cardId);
              for (const [key, mutation] of committedSpeakerMutations) {
                if (mutation.mapping.card_id === cardId) {
                  committedSpeakerMutations.delete(key);
                }
              }
            } else {
              const mutation = committedCardMutations.get(cardId);
              if (mutation?.projectId === projectId) {
                committedCardMutations.delete(cardId);
              }
              for (const [key, mutation] of committedSpeakerMutations) {
                if (
                  mutation.mapping.project_id === projectId &&
                  mutation.mapping.card_id === cardId
                ) {
                  committedSpeakerMutations.delete(key);
                }
              }
            }
            const cards = state.cards.filter((c) => c.id !== cardId);
            const deletionBarriers = isRecord(state.deletionBarriers)
              ? { ...state.deletionBarriers }
              : {};
            const unlinkBarriers = isRecord(state.unlinkBarriers)
              ? { ...state.unlinkBarriers }
              : {};
            const pendingSaves: Record<string, true> = {};
            for (const [generation, pendingCardId] of pendingSaveCards) {
              if (
                pendingCardId === cardId &&
                (scope === 'global' || pendingSaveProjects.get(generation) === projectId)
              ) pendingSaves[String(generation)] = true;
            }
            const pendingSpeakers: Record<string, true> = {};
            for (const [generation, pending] of pendingSpeakerMutations) {
              if (
                pending.cardId === cardId &&
                (scope === 'global' || pending.projectId === projectId)
              ) pendingSpeakers[String(generation)] = true;
            }
            const pendingLoads: Record<CharacterCardLoadToken, true> = {};
            for (const [token, activeLoadProjectId] of activeCardLoads) {
              if (scope === 'global' || activeLoadProjectId === projectId) {
                pendingLoads[token] = true;
              }
            }
            const barrier = {
              pendingLoads,
              ...(Object.keys(pendingSaves).length > 0 ? { pendingSaves } : {}),
              ...(Object.keys(pendingSpeakers).length > 0 ? { pendingSpeakers } : {}),
            };
            if (scope === 'global') {
              if (
                Object.keys(pendingLoads).length === 0 &&
                Object.keys(pendingSaves).length === 0 &&
                Object.keys(pendingSpeakers).length === 0
              ) {
                delete deletionBarriers[cardId];
              } else {
                deletionBarriers[cardId] = barrier;
              }
            } else if (
              Object.keys(pendingLoads).length > 0 ||
              Object.keys(pendingSaves).length > 0 ||
              Object.keys(pendingSpeakers).length > 0
            ) {
              unlinkBarriers[relationBarrierKey(projectId, cardId)] = barrier;
            } else {
              delete unlinkBarriers[relationBarrierKey(projectId, cardId)];
            }
            return {
              cards: publishToVisibleState ? cards : state.cards,
              deletionGeneration,
              projectDeletionGenerations: {
                ...(state.projectDeletionGenerations ?? {}),
                [projectId]: projectDeletionGeneration,
              },
              cardMutationGenerations: {
                ...(state.cardMutationGenerations ?? {}),
                [cardId]: (state.cardMutationGenerations?.[cardId] ?? 0) + 1,
              },
              deletionBarriers,
              unlinkBarriers,
              speakers: publishToVisibleState
                ? state.speakers.map((s) =>
                    (scope === 'global' && s.card_id === cardId) ||
                    (scope === 'unlink' && s.project_id === projectId && s.card_id === cardId)
                      ? { ...s, card_id: null }
                      : s
                  )
                : state.speakers,
              selectedCardId:
                publishToVisibleState && state.selectedCardId === cardId
                  ? (cards[0]?.id ?? null)
                  : state.selectedCardId,
              revisions: publishToVisibleState && state.selectedCardId === cardId ? [] : state.revisions,
              staleSegments: publishToVisibleState && state.selectedCardId === cardId ? [] : state.staleSegments,
              reworkRequests: publishToVisibleState
                ? state.reworkRequests.filter((request) =>
                    scope === 'unlink'
                      ? request.project_id !== projectId || request.card_id !== cardId
                      : request.card_id !== cardId
                  )
                : state.reworkRequests,
              pendingStaleCount: publishToVisibleState && state.selectedCardId === cardId ? null : state.pendingStaleCount,
              queuedReworkCount: publishToVisibleState && state.selectedCardId === cardId ? null : state.queuedReworkCount,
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
          nextCardMutationGeneration(card, projectId);
          nextCardDataMutation(card.id);
          if (!isActiveProject(projectId)) return card;
          const importedProjectGeneration = get().projectGeneration;
          const selectedCardBeforeImport = get().selectedCardId;
          const shouldSelectImportedCard =
            selectedCardBeforeImport === null || selectedCardBeforeImport === card.id;
          const importedRequestGeneration = shouldSelectImportedCard
            ? nextRequestGeneration()
            : get().requestGeneration;
          set((state) => ({
            cards: [...state.cards.filter((c) => c.id !== card.id), card],
            selectedCardId: shouldSelectImportedCard ? card.id : state.selectedCardId,
            // Derived state belongs to the previously visible card; whenever
            // the import moves the visible selection, reset it before the
            // asynchronous revision refresh repopulates it.
            ...(shouldSelectImportedCard
              ? {
                  revisions: [],
                  staleSegments: [],
                  reworkRequests: state.reworkRequests.filter(
                    (request) => request.card_id !== card.id
                  ),
                  pendingStaleCount: null,
                  queuedReworkCount: null,
                }
              : {}),
          }));
          const refreshImportedHistory = async () => {
            try {
              const revisions = await characterApi.listRevisions(card.id, {
                notification: 'silent',
                operation: 'character-import-revision-refresh',
                context: { cardId: card.id },
              });
              if (
                isCurrentRequest(projectId, importedProjectGeneration, importedRequestGeneration) &&
                get().selectedCardId === card.id
              ) {
                set({ revisions });
              }
            } catch (revisionError) {
              // The card is already durably imported. Keep the optional
              // history refresh independent from the mutation result.
              if (
                isCurrentRequest(projectId, importedProjectGeneration, importedRequestGeneration) &&
                get().selectedCardId === card.id
              ) {
                set({
                  error: `Card imported, but revision history could not be refreshed: ${String(revisionError)}`,
                });
              }
            }
          };
          void refreshImportedHistory().catch(() => undefined);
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
        const intentKey = `${projectId}\u0000${speaker}`;
        const previousCardId = get().speakers.find(
          (mapping) => mapping.project_id === projectId && mapping.speaker === speaker
        )?.card_id ?? null;
        const intentGeneration = get().speakerIntentGeneration + 1;
        set((state) => ({
          speakerIntentGeneration: intentGeneration,
          speakerIntentOwners: {
            ...(state.speakerIntentOwners ?? {}),
            [intentKey]: intentGeneration,
          },
        }));
        bumpSpeakerCardMutationGenerations(projectId, [previousCardId, cardId]);
        const operationGeneration = ++speakerMutationGeneration;
        pendingSpeakerMutations.set(operationGeneration, {
          projectId,
          cardId,
          intentKey,
          intentGeneration,
        });
        const previous = speakerMutationTails.get(intentKey) ?? Promise.resolve();
        const operation = previous.catch(() => undefined).then(async () => {
          try {
            await characterApi.setSpeakerCard(projectId, speaker, cardId);
            const stateAtCommit = get();
            if (speakerMutationIsBlocked(stateAtCommit, projectId, cardId, operationGeneration)) return;
            // Keep every durable success as the canonical fallback, even when
            // a newer intent owns the visible mapping.
            nextSpeakerMutationGeneration(projectId, speaker, cardId);
            if (
              stateAtCommit.speakerIntentOwners?.[intentKey] !== intentGeneration ||
              !isActiveProject(projectId)
            ) return;
            set((state) => ({
              speakers: state.speakers.some(
                (s) => s.project_id === projectId && s.speaker === speaker
              )
                ? state.speakers.map((s) =>
                    s.project_id === projectId && s.speaker === speaker
                      ? { ...s, card_id: cardId }
                      : s
                  )
                : [
                    ...state.speakers,
                    { project_id: projectId, speaker, card_id: cardId, segment_count: 0 },
                  ],
            }));
          } catch (error) {
            if (
              isCurrentProject(projectId, projectGeneration) &&
              get().speakerIntentOwners?.[intentKey] === intentGeneration &&
              !speakerMutationIsBlocked(get(), projectId, cardId, operationGeneration)
            ) {
              const fallback = committedSpeakerMutations.get(intentKey)?.mapping;
              set((state) => ({
                ...(fallback && isActiveProject(projectId)
                  ? {
                      speakers: state.speakers.some(
                        (mapping) => mapping.project_id === projectId && mapping.speaker === speaker
                      )
                        ? state.speakers.map((mapping) =>
                            mapping.project_id === projectId && mapping.speaker === speaker
                              ? { ...mapping, card_id: fallback.card_id ?? null }
                              : mapping
                          )
                        : [...state.speakers, { ...fallback, card_id: fallback.card_id ?? null }],
                    }
                  : {}),
                error: String(error),
              }));
            }
          } finally {
            settleSpeakerMutation(operationGeneration);
          }
        });
        speakerMutationTails.set(intentKey, operation);
        try {
          await operation;
        } finally {
          if (speakerMutationTails.get(intentKey) === operation) speakerMutationTails.delete(intentKey);
        }
      },

      loadStaleSegments: async (cardId, projectId) => {
        const projectGeneration = get().projectGeneration;
        const staleLoadGeneration = get().staleLoadGeneration + 1;
        const cardMutationGeneration = get().cardMutationGenerations?.[cardId] ?? 0;
        const derivedProjectId = projectId ?? get().activeProjectId ?? '';
        const speakerCardMutationGeneration =
          get().speakerCardMutationGenerations?.[relationBarrierKey(derivedProjectId, cardId)] ?? 0;
        set({ staleLoadGeneration });
        try {
          const staleSegments = await characterApi.listStaleSegments(cardId, projectId, {
            notification: 'silent',
            operation: 'character-stale-refresh',
            context: { projectId, cardId },
          });
          if (
            !isCurrentProject(projectId, projectGeneration) ||
            get().staleLoadGeneration !== staleLoadGeneration ||
            (get().cardMutationGenerations?.[cardId] ?? 0) !== cardMutationGeneration ||
            (get().speakerCardMutationGenerations?.[relationBarrierKey(derivedProjectId, cardId)] ?? 0) !==
              speakerCardMutationGeneration ||
            get().selectedCardId !== cardId
          ) return null;
          set({ staleSegments });
          return staleSegments;
        } catch (error) {
          if (
            !isCurrentProject(projectId, projectGeneration) ||
            get().staleLoadGeneration !== staleLoadGeneration ||
            (get().cardMutationGenerations?.[cardId] ?? 0) !== cardMutationGeneration ||
            (get().speakerCardMutationGenerations?.[relationBarrierKey(derivedProjectId, cardId)] ?? 0) !==
              speakerCardMutationGeneration ||
            get().selectedCardId !== cardId
          ) return null;
          set({ error: String(error), staleSegments: [] });
          return null;
        }
      },

      requestRework: async (cardId, segmentIds, note, projectId) => {
        if (segmentIds.length === 0) return 0;
        const projectGeneration = get().projectGeneration;
        const requestGeneration = nextRequestGeneration();
        set((state) => ({ reworkLoadGeneration: state.reworkLoadGeneration + 1 }));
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
        const reworkLoadGeneration = get().reworkLoadGeneration + 1;
        const reworkMutationAtStart = reworkMutationGeneration;
        const deletionGeneration = get().deletionGeneration;
        const projectDeletionGeneration = get().projectDeletionGenerations?.[projectId] ?? 0;
        set({ reworkLoadGeneration });
        try {
          const reworkRequests = await characterApi.listReworkRequests(projectId, status, {
            notification: 'silent',
            operation: 'character-rework-refresh',
            context: { projectId },
          });
          const reconciledRequests = new Map(
            reworkRequests.map((request) => [request.id, request])
          );
          for (const [requestId, mutation] of committedReworkMutations) {
            if (mutation.projectId !== projectId) continue;
            const snapshot = reconciledRequests.get(requestId);
            if (snapshot) {
              reconciledRequests.set(requestId, {
                ...snapshot,
                status: mutation.status,
                assignee: mutation.assignee,
              });
            }
          }
          if (
            !isCurrentProject(projectId, projectGeneration) ||
            get().reworkLoadGeneration !== reworkLoadGeneration ||
            reworkMutationGeneration !== reworkMutationAtStart ||
            get().deletionGeneration !== deletionGeneration
            || (get().projectDeletionGenerations?.[projectId] ?? 0) !== projectDeletionGeneration
          ) return;
          set({ reworkRequests: [...reconciledRequests.values()] });
        } catch (error) {
          if (
            !isCurrentProject(projectId, projectGeneration) ||
            get().reworkLoadGeneration !== reworkLoadGeneration ||
            reworkMutationGeneration !== reworkMutationAtStart ||
            get().deletionGeneration !== deletionGeneration
            || (get().projectDeletionGenerations?.[projectId] ?? 0) !== projectDeletionGeneration
          ) return;
          set({ error: String(error) });
        }
      },

      updateReworkRequest: async (requestId, patch) => {
        const projectGeneration = get().projectGeneration;
        const currentRequest = get().reworkRequests.find((request) => request.id === requestId);
        if (!currentRequest) return;
        const projectId = currentRequest.project_id;
        const committed = committedReworkMutations.get(requestId) ?? {
          projectId,
          status: currentRequest.status,
          assignee: currentRequest.assignee,
        };
        committedReworkMutations.set(requestId, committed);
        const version = (reworkMutationVersions.get(requestId) ?? 0) + 1;
        reworkMutationVersions.set(requestId, version);
        reworkMutationGeneration += 1;
        set((state) => ({
          reworkLoadGeneration: state.reworkLoadGeneration + 1,
          reworkRequests: state.reworkRequests.map((request) =>
            request.id === requestId ? { ...request, ...patch } : request
          ),
        }));

        const previous = reworkMutationTails.get(requestId) ?? Promise.resolve();
        const operation = previous.catch(() => undefined).then(async () => {
          const durable = committedReworkMutations.get(requestId) ?? committed;
          const next = {
            projectId,
            status: patch.status ?? durable.status,
            assignee: patch.assignee ?? durable.assignee,
          };
          try {
            await characterApi.updateReworkRequest(requestId, patch);
            committedReworkMutations.set(requestId, next);
            reworkMutationGeneration += 1;
            set((state) => ({ reworkLoadGeneration: state.reworkLoadGeneration + 1 }));
            if (
              reworkMutationVersions.get(requestId) === version &&
              isCurrentProject(projectId, projectGeneration)
            ) {
              set((state) => ({
                reworkRequests: state.reworkRequests.map((request) =>
                  request.id === requestId
                    ? { ...request, status: next.status, assignee: next.assignee }
                    : request
                ),
              }));
            }
          } catch (error) {
            if (
              reworkMutationVersions.get(requestId) === version &&
              isCurrentProject(projectId, projectGeneration)
            ) {
              set((state) => ({
                reworkRequests: state.reworkRequests.map((request) =>
                  request.id === requestId
                    ? { ...request, status: durable.status, assignee: durable.assignee }
                    : request
                ),
                error: String(error),
              }));
            }
          }
        });
        reworkMutationTails.set(requestId, operation);
        try {
          await operation;
        } finally {
          if (reworkMutationTails.get(requestId) === operation) {
            reworkMutationTails.delete(requestId);
          }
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
