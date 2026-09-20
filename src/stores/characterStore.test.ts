import { describe, expect, it, vi, beforeEach } from 'vitest';
import { resetCharacterStoreConcurrencyState, useCharacterStore } from './characterStore';
import { characterApi } from '../lib/api';
import {
  emptyCardData,
  type CharacterCard,
  type CharacterCardRevision,
  type ReworkRequest,
  type SpeakerMapping,
  type StaleSegment,
} from '../types';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
}

const card = (id: string): CharacterCard => ({
  id, project_id: 'project', data: emptyCardData(id), avatar_path: null,
  revision: 1, created_at: '2026-01-01T00:00:00Z', modified_at: '2026-01-01T00:00:00Z',
});

describe('characterStore import safety', () => {
  beforeEach(() => {
    resetCharacterStoreConcurrencyState();
    vi.restoreAllMocks();
    useCharacterStore.setState({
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
    });
  });

  it('loads revisions belonging to an imported card immediately', async () => {
    const imported = card('new-card');
    const revisions: CharacterCardRevision[] = [{ ...imported, card_id: imported.id, note: null }];
    vi.spyOn(characterApi, 'import').mockResolvedValue(imported);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue(revisions);

    await useCharacterStore.getState().importCard('project', 'card.png');

    expect(useCharacterStore.getState().selectedCardId).toBe(imported.id);
    expect(useCharacterStore.getState().revisions).toEqual(revisions);
  });

  it('clears leftover derived state when an import becomes the visible card', async () => {
    // #16: the footer/History read `revisions` for whichever card is shown.
    // Any residue from a previously viewed card must be gone the moment the
    // imported card becomes the selection — not only after the refresh lands.
    const imported = card('imported-fresh');
    const otherCardRevision: CharacterCardRevision = {
      ...card('other-card'), card_id: 'other-card', note: 'not this card',
    };
    const leftoverStale: StaleSegment = {
      segment_id: 'leftover', index: 0, source: 's', target: 't',
      speaker: 'MARA', modified_at: '2026-01-01T00:00:00Z',
    };
    vi.spyOn(characterApi, 'import').mockResolvedValue(imported);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([
      { ...imported, card_id: imported.id, note: null },
    ]);
    useCharacterStore.setState({
      activeProjectId: 'project',
      projectGeneration: 1,
      selectedCardId: null,
      revisions: [otherCardRevision],
      staleSegments: [leftoverStale],
      pendingStaleCount: 3,
      queuedReworkCount: 2,
    });

    await expect(
      useCharacterStore.getState().importCard('project', 'card.png')
    ).resolves.toEqual(imported);

    const state = useCharacterStore.getState();
    expect(state.selectedCardId).toBe(imported.id);
    expect(state.revisions).toEqual([
      { ...imported, card_id: imported.id, note: null },
    ]);
    expect(state.revisions.every((revision) => revision.card_id === imported.id)).toBe(true);
    expect(state.staleSegments).toEqual([]);
    expect(state.pendingStaleCount).toBeNull();
    expect(state.queuedReworkCount).toBeNull();
  });

  it('publishes a low-revision restored card after an unrelated speaker mutation', async () => {
    const original = { ...card('restored-after-delete'), revision: 5 };
    const saved = { ...original, revision: 6 };
    const restored = { ...original, revision: 1 };
    const unrelatedSpeaker: SpeakerMapping = {
      project_id: 'project', speaker: 'MARA', card_id: null, segment_count: 1,
    };
    const restoredCards = deferred<CharacterCard[]>();
    const restoredSpeakers = deferred<SpeakerMapping[]>();
    const setSpeakerResponse = deferred<void>();
    vi.spyOn(characterApi, 'save').mockResolvedValue({ card: saved, stale_segment_count: 0 });
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);
    vi.spyOn(characterApi, 'list').mockReturnValue(restoredCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(restoredSpeakers.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockReturnValue(setSpeakerResponse.promise);
    useCharacterStore.setState({
      cards: [original],
      speakers: [unrelatedSpeaker],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
    });

    await useCharacterStore.getState().saveCard(original.id, saved.data, null, undefined, 'project');
    await useCharacterStore.getState().deleteCard(original.id, 'project', 'global');

    const loading = useCharacterStore.getState().loadCards('project');
    await Promise.resolve();
    const assigning = useCharacterStore.getState().setSpeakerCard('project', 'MARA', 'other-card');
    setSpeakerResponse.resolve();
    await assigning;
    restoredCards.resolve([restored]);
    restoredSpeakers.resolve([{ ...unrelatedSpeaker, card_id: 'other-card' }]);
    await loading;

    expect(useCharacterStore.getState().cards).toEqual([restored]);
  });

  it('does not let delayed import history overwrite a newer same-card selection', async () => {
    const imported = card('import-history-race');
    const olderHistory = deferred<CharacterCardRevision[]>();
    const newerHistory = deferred<CharacterCardRevision[]>();
    const oldRevision: CharacterCardRevision = { ...imported, card_id: imported.id, note: 'import' };
    const newRevision: CharacterCardRevision = { ...oldRevision, note: 'selected later' };
    let historyCall = 0;
    vi.spyOn(characterApi, 'import').mockResolvedValue(imported);
    vi.spyOn(characterApi, 'listRevisions').mockImplementation(() => {
      historyCall += 1;
      return historyCall === 1 ? olderHistory.promise : newerHistory.promise;
    });
    useCharacterStore.setState({ activeProjectId: 'project', projectGeneration: 1 });

    const importing = useCharacterStore.getState().importCard('project', 'card.png');
    await expect(importing).resolves.toEqual(imported);
    const selecting = useCharacterStore.getState().selectCard(imported.id);
    await Promise.resolve();
    newerHistory.resolve([newRevision]);
    await selecting;
    olderHistory.resolve([oldRevision]);
    await Promise.resolve();

    expect(useCharacterStore.getState().revisions).toEqual([newRevision]);
  });

  it('returns a durable create result after switching projects before it settles', async () => {
    const created = card('created-before-project-switch');
    const createResponse = deferred<CharacterCard>();
    vi.spyOn(characterApi, 'create').mockReturnValue(createResponse.promise);
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    useCharacterStore.setState({ activeProjectId: 'project-a', projectGeneration: 1 });

    const creating = useCharacterStore.getState().createCard('project-a', 'Created');
    await useCharacterStore.getState().loadCards('project-b');
    createResponse.resolve(created);

    await expect(creating).resolves.toEqual(created);
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    expect(useCharacterStore.getState().cards).toEqual([]);
  });

  it('returns a durable import result after switching projects before it settles', async () => {
    const imported = card('imported-before-project-switch');
    const importResponse = deferred<CharacterCard>();
    vi.spyOn(characterApi, 'import').mockReturnValue(importResponse.promise);
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    useCharacterStore.setState({ activeProjectId: 'project-a', projectGeneration: 1 });

    const importing = useCharacterStore.getState().importCard('project-a', 'card.png');
    await useCharacterStore.getState().loadCards('project-b');
    importResponse.resolve(imported);

    await expect(importing).resolves.toEqual(imported);
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    expect(useCharacterStore.getState().cards).toEqual([]);
  });

  it('preserves unrelated derived state when importing an unselected card', async () => {
    const imported = card('import-preserves-state');
    const selected = card('still-selected');
    const priorRevision: CharacterCardRevision = {
      ...selected, card_id: selected.id, note: 'prior',
    };
    const staleSegment: StaleSegment = {
      segment_id: 'prior-stale', index: 1, source: 'source', target: 'target',
      speaker: 'MARA', modified_at: '2026-01-01T00:00:00Z',
    };
    const request: ReworkRequest = {
      id: 'prior-request', project_id: 'project', segment_id: 'prior-stale',
      card_id: selected.id, card_revision: 1, status: 'pending', assignee: 'unassigned',
      note: null, created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    };
    vi.spyOn(characterApi, 'import').mockResolvedValue(imported);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [selected],
      selectedCardId: selected.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      revisions: [priorRevision],
      staleSegments: [staleSegment],
      reworkRequests: [request],
      pendingStaleCount: 7,
      queuedReworkCount: 4,
    });

    await expect(useCharacterStore.getState().importCard('project', 'card.png')).resolves.toEqual(imported);

    const state = useCharacterStore.getState();
    expect(state.cards).toEqual([selected, imported]);
    expect(state.selectedCardId).toBe(selected.id);
    expect(state.revisions).toEqual([priorRevision]);
    expect(state.staleSegments).toEqual([staleSegment]);
    expect(state.reworkRequests).toEqual([request]);
    expect(state.pendingStaleCount).toBe(7);
    expect(state.queuedReworkCount).toBe(4);
  });

  it('retires a speaker overlay when unlinking after the mapping mutation', async () => {
    const linked = card('unlink-overlay-card');
    const mapping: SpeakerMapping = {
      project_id: 'project', speaker: 'INES', card_id: null, segment_count: 1,
    };
    const delayedCards = deferred<CharacterCard[]>();
    const delayedSpeakers = deferred<SpeakerMapping[]>();
    vi.spyOn(characterApi, 'list').mockReturnValue(delayedCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(delayedSpeakers.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockResolvedValue(undefined);
    vi.spyOn(characterApi, 'unlink').mockResolvedValue(undefined);
    useCharacterStore.setState({
      cards: [linked],
      speakers: [mapping],
      activeProjectId: 'project',
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadCards('project');
    await useCharacterStore.getState().setSpeakerCard('project', 'INES', linked.id);
    await useCharacterStore.getState().deleteCard(linked.id, 'project', 'unlink');

    delayedCards.resolve([]);
    delayedSpeakers.resolve([mapping]);
    await loading;

    expect(useCharacterStore.getState().cards).toEqual([]);
    expect(useCharacterStore.getState().speakers).toEqual([mapping]);
  });

  it('keeps a durably created card when an older same-project load settles', async () => {
    const created = card('created-during-load');
    const listCards = deferred<CharacterCard[]>();
    const listSpeakers = deferred<SpeakerMapping[]>();
    const createResponse = deferred<CharacterCard>();
    vi.spyOn(characterApi, 'list').mockReturnValue(listCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(listSpeakers.promise);
    vi.spyOn(characterApi, 'create').mockReturnValue(createResponse.promise);

    const loading = useCharacterStore.getState().loadCards('project');
    await Promise.resolve();
    const creating = useCharacterStore.getState().createCard('project', 'Created');
    createResponse.resolve(created);

    await expect(creating).resolves.toEqual(created);
    expect(useCharacterStore.getState().cards).toContainEqual(created);

    listCards.resolve([]);
    listSpeakers.resolve([]);
    await loading;

    expect(useCharacterStore.getState().cards).toContainEqual(created);
  });

  it('returns and publishes a created card when a same-project load starts during creation', async () => {
    const created = card('created-before-load-start');
    const createResponse = deferred<CharacterCard>();
    const listCards = deferred<CharacterCard[]>();
    const listSpeakers = deferred<SpeakerMapping[]>();
    vi.spyOn(characterApi, 'create').mockReturnValue(createResponse.promise);
    vi.spyOn(characterApi, 'list').mockReturnValue(listCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(listSpeakers.promise);

    const creating = useCharacterStore.getState().createCard('project', 'Created');
    await Promise.resolve();
    const loading = useCharacterStore.getState().loadCards('project');
    createResponse.resolve(created);

    await expect(creating).resolves.toEqual(created);
    expect(useCharacterStore.getState().cards).toContainEqual(created);

    listCards.resolve([]);
    listSpeakers.resolve([]);
    await loading;
    expect(useCharacterStore.getState().cards).toContainEqual(created);
  });

  it('keeps a durably imported card when an older same-project load settles', async () => {
    const imported = card('imported-during-load');
    const listCards = deferred<CharacterCard[]>();
    const listSpeakers = deferred<SpeakerMapping[]>();
    const importResponse = deferred<CharacterCard>();
    vi.spyOn(characterApi, 'list').mockReturnValue(listCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(listSpeakers.promise);
    vi.spyOn(characterApi, 'import').mockReturnValue(importResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    const loading = useCharacterStore.getState().loadCards('project');
    await Promise.resolve();
    const importing = useCharacterStore.getState().importCard('project', 'card.png');
    importResponse.resolve(imported);

    await expect(importing).resolves.toEqual(imported);
    expect(useCharacterStore.getState().cards).toContainEqual(imported);

    listCards.resolve([]);
    listSpeakers.resolve([]);
    await loading;
    expect(useCharacterStore.getState().cards).toContainEqual(imported);
  });

  it('returns and publishes an imported card when a same-project load starts during import', async () => {
    const imported = card('imported-before-load-start');
    const importResponse = deferred<CharacterCard>();
    const listCards = deferred<CharacterCard[]>();
    const listSpeakers = deferred<SpeakerMapping[]>();
    vi.spyOn(characterApi, 'import').mockReturnValue(importResponse.promise);
    vi.spyOn(characterApi, 'list').mockReturnValue(listCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(listSpeakers.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    const importing = useCharacterStore.getState().importCard('project', 'card.png');
    await Promise.resolve();
    const loading = useCharacterStore.getState().loadCards('project');
    importResponse.resolve(imported);

    await expect(importing).resolves.toEqual(imported);
    expect(useCharacterStore.getState().cards).toContainEqual(imported);

    listCards.resolve([]);
    listSpeakers.resolve([]);
    await loading;
    expect(useCharacterStore.getState().cards).toContainEqual(imported);
  });

  it('does not let an older speaker snapshot overwrite a committed mapping', async () => {
    const oldMapping: SpeakerMapping = {
      project_id: 'project', speaker: 'INES', card_id: null, segment_count: 1,
    };
    const speakerSnapshot = deferred<SpeakerMapping[]>();
    const setSpeakerResponse = deferred<void>();
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(speakerSnapshot.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockReturnValue(setSpeakerResponse.promise);
    useCharacterStore.setState({
      activeProjectId: 'project',
      projectGeneration: 1,
      speakers: [oldMapping],
    });

    const loading = useCharacterStore.getState().loadCards('project');
    await Promise.resolve();
    const assigning = useCharacterStore.getState().setSpeakerCard('project', 'INES', 'new-card');
    setSpeakerResponse.resolve();

    await assigning;
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('new-card');

    speakerSnapshot.resolve([oldMapping]);
    await loading;
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('new-card');
  });

  it('returns and publishes a speaker assignment when a same-project load starts during mutation', async () => {
    const oldMapping: SpeakerMapping = {
      project_id: 'project', speaker: 'INES', card_id: null, segment_count: 1,
    };
    const speakerSnapshot = deferred<SpeakerMapping[]>();
    const setSpeakerResponse = deferred<void>();
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(speakerSnapshot.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockReturnValue(setSpeakerResponse.promise);
    useCharacterStore.setState({
      activeProjectId: 'project',
      projectGeneration: 1,
      speakers: [oldMapping],
    });

    const assigning = useCharacterStore.getState().setSpeakerCard('project', 'INES', 'new-card');
    await Promise.resolve();
    const loading = useCharacterStore.getState().loadCards('project');
    setSpeakerResponse.resolve();

    await assigning;
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('new-card');

    speakerSnapshot.resolve([oldMapping]);
    await loading;
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('new-card');
  });

  it('keeps a durably imported card when the optional history refresh fails', async () => {
    const imported = card('history-refresh-fails');
    const importCard = vi.spyOn(characterApi, 'import').mockResolvedValue(imported);
    const refreshRevisions = vi.spyOn(characterApi, 'listRevisions').mockRejectedValue(new Error('database busy'));

    const result = await useCharacterStore.getState().importCard('project', 'card.png');

    expect(result).toEqual(imported);
    expect(useCharacterStore.getState().cards.some((value) => value.id === imported.id)).toBe(true);
    expect(useCharacterStore.getState().selectedCardId).toBe(imported.id);
    expect(useCharacterStore.getState().error).toContain('history could not be refreshed');
    expect(importCard).toHaveBeenCalledOnce();
    expect(refreshRevisions).toHaveBeenCalledOnce();
  });

  it('keeps the stale prompt when queueing fails', async () => {
    useCharacterStore.setState({ pendingStaleCount: 2 });
    vi.spyOn(characterApi, 'requestRework').mockRejectedValue(new Error('offline'));

    await useCharacterStore.getState().requestRework('card', ['segment']);

    expect(useCharacterStore.getState().pendingStaleCount).toBe(2);
  });

  it('retains a success confirmation after the prompt is cleared', async () => {
    useCharacterStore.setState({ pendingStaleCount: 2 });
    vi.spyOn(characterApi, 'requestRework').mockResolvedValue(2);

    await useCharacterStore.getState().requestRework('card', ['one', 'two']);

    expect(useCharacterStore.getState().pendingStaleCount).toBeNull();
    expect(useCharacterStore.getState().queuedReworkCount).toBe(2);
  });

  it('saveCard exposes stale count without enqueueing rework', async () => {
    const saved = card('saved');
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({ card: saved, stale_segment_count: 4 });
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    const request = vi.spyOn(characterApi, 'requestRework');

    await useCharacterStore.getState().saveCard(saved.id, saved.data);

    expect(useCharacterStore.getState().pendingStaleCount).toBe(4);
    expect(save).toHaveBeenCalledOnce();
    expect(request).not.toHaveBeenCalled();
  });

  it('publishes a saved card when optional revision refresh fails', async () => {
    const original = card('saved-without-history');
    const saved = { ...original, revision: 2, data: { ...original.data, name: 'Saved name' } };
    const unrelatedRequest: ReworkRequest = {
      id: 'unrelated-request',
      project_id: 'project',
      segment_id: 'unrelated-segment',
      card_id: 'other-card',
      card_revision: 1,
      status: 'pending',
      assignee: 'unassigned',
      note: null,
      created_at: '2026-01-01T00:00:00Z',
      resolved_at: null,
    };
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 4,
    });
    const refreshRevisions = vi
      .spyOn(characterApi, 'listRevisions')
      .mockRejectedValue(new Error('history temporarily unavailable'));
    const staleSegment: StaleSegment = {
      segment_id: 'unrelated-stale-segment',
      index: 1,
      source: 'unrelated source',
      target: 'unrelated target',
      speaker: 'MARA',
      modified_at: '2020-01-01T00:00:00Z',
    };
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      revisions: [],
      staleSegments: [staleSegment],
      reworkRequests: [unrelatedRequest],
    });

    const result = await useCharacterStore
      .getState()
      .saveCard(saved.id, saved.data, null, undefined, 'project');

    expect(result).toEqual({ card: saved, stale_segment_count: 4 });
    expect(useCharacterStore.getState().cards).toEqual([saved]);
    expect(useCharacterStore.getState().pendingStaleCount).toBe(4);
    expect(useCharacterStore.getState().reworkRequests).toEqual([unrelatedRequest]);
    expect(useCharacterStore.getState().staleSegments).toEqual([staleSegment]);
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(useCharacterStore.getState().error).toContain('saved, but revision history could not be refreshed');
    expect(save).toHaveBeenCalledOnce();
    expect(refreshRevisions).toHaveBeenCalledOnce();
  });

  it('returns and publishes a save before a deferred revision refresh completes', async () => {
    const original = card('deferred-history');
    const saved = { ...original, revision: 2, data: { ...original.data, name: 'Saved card' } };
    const historyRefresh = deferred<CharacterCardRevision[]>();
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 0,
    });
    const refreshRevisions = vi
      .spyOn(characterApi, 'listRevisions')
      .mockReturnValue(historyRefresh.promise);
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      revisions: [{ ...original, card_id: original.id, note: 'prior' }],
    });

    const saving = useCharacterStore
      .getState()
      .saveCard(saved.id, saved.data, null, undefined, 'project');
    const result = await Promise.race([
      saving,
      new Promise<null>((resolve) => setTimeout(() => resolve(null), 100)),
    ]);

    expect(result).toEqual({ card: saved, stale_segment_count: 0 });
    expect(useCharacterStore.getState().cards).toEqual([saved]);
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(useCharacterStore.getState().revisions).toEqual([
      { ...original, card_id: original.id, note: 'prior' },
    ]);
    expect(save).toHaveBeenCalledOnce();
    expect(refreshRevisions).toHaveBeenCalledOnce();

    historyRefresh.resolve([{ ...saved, card_id: saved.id, note: 'new' }]);
    await saving;
  });

  it('does not let a same-project load overwrite a committed save', async () => {
    const original = card('load-race');
    const saved = { ...original, revision: 2, data: { ...original.data, name: 'Committed' } };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const loadCards = deferred<CharacterCard[]>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'list').mockReturnValue(loadCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
    });

    const saving = useCharacterStore
      .getState()
      .saveCard(saved.id, saved.data, null, undefined, 'project');
    await Promise.resolve();
    const loading = useCharacterStore.getState().loadCards('project');
    await Promise.resolve();
    saveResponse.resolve({ card: saved, stale_segment_count: 0 });

    const result = await saving;
    expect(result).toEqual({ card: saved, stale_segment_count: 0 });
    expect(save).toHaveBeenCalledOnce();
    loadCards.resolve([original]);
    await loading;

    expect(useCharacterStore.getState().cards).toEqual([saved]);
  });

  it('returns a committed save without publishing it into another project', async () => {
    const original = { ...card('cross-project-save'), project_id: 'project-a' };
    const other = { ...card('other-project-card'), project_id: 'project-b' };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    const otherProjectCards = deferred<CharacterCard[]>();
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === 'project-b' ? otherProjectCards.promise : Promise.resolve([original])
    );
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project-a',
      projectGeneration: 1,
    });

    const saving = useCharacterStore
      .getState()
      .saveCard(original.id, original.data, null, undefined, 'project-a');
    await Promise.resolve();
    const loading = useCharacterStore.getState().loadCards('project-b');
    saveResponse.resolve({
      card: { ...original, revision: 2 },
      stale_segment_count: 0,
    });

    const result = await saving;
    expect(result).not.toBeNull();
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    otherProjectCards.resolve([other]);
    await loading;
    expect(useCharacterStore.getState().cards).toEqual([other]);
    expect(save).toHaveBeenCalledOnce();
  });

  it('preserves prior revisions when a detached refresh fails', async () => {
    const original = card('prior-history');
    const priorRevision: CharacterCardRevision = {
      ...original,
      card_id: original.id,
      note: 'prior revision',
    };
    const saved = { ...original, revision: 2 };
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 0,
    });
    vi.spyOn(characterApi, 'listRevisions').mockRejectedValue(new Error('history unavailable'));
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      revisions: [priorRevision],
    });

    const result = await useCharacterStore
      .getState()
      .saveCard(saved.id, saved.data, null, undefined, 'project');

    expect(result).toEqual({ card: saved, stale_segment_count: 0 });
    expect(useCharacterStore.getState().cards).toEqual([saved]);
    expect(useCharacterStore.getState().revisions).toEqual([priorRevision]);
    expect(save).toHaveBeenCalledOnce();
  });

  it('keeps a pending save owned through a same-project reload', async () => {
    const original = card('pending-save');
    const saved = { ...original, revision: 2 };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const loadResponse = deferred<CharacterCard[]>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'list').mockReturnValue(loadResponse.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
    });

    const saving = useCharacterStore
      .getState()
      .saveCard(original.id, original.data, null, undefined, 'project');
    expect(useCharacterStore.getState().isSaving).toBe(true);

    const loading = useCharacterStore.getState().loadCards('project');
    expect(useCharacterStore.getState().isSaving).toBe(true);
    loadResponse.resolve([original]);
    await loading;
    expect(useCharacterStore.getState().isSaving).toBe(true);

    saveResponse.resolve({ card: saved, stale_segment_count: 0 });
    await saving;
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(save).toHaveBeenCalledOnce();
  });

  it('keeps a newer project save active when an older save settles after switching projects', async () => {
    const projectACard = { ...card('project-a-card'), project_id: 'project-a' };
    const projectBCard = { ...card('project-b-card'), project_id: 'project-b' };
    const saveAResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const saveBResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockImplementation((cardId) =>
      cardId === projectACard.id ? saveAResponse.promise : saveBResponse.promise
    );
    vi.spyOn(characterApi, 'list').mockResolvedValue([projectBCard]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [projectACard],
      selectedCardId: projectACard.id,
      activeProjectId: 'project-a',
      projectGeneration: 1,
    });

    const savingA = useCharacterStore
      .getState()
      .saveCard(projectACard.id, projectACard.data, null, undefined, 'project-a');
    await useCharacterStore.getState().loadCards('project-b');
    expect(useCharacterStore.getState().isSaving).toBe(false);

    const savingB = useCharacterStore
      .getState()
      .saveCard(projectBCard.id, projectBCard.data, null, undefined, 'project-b');
    expect(useCharacterStore.getState().isSaving).toBe(true);

    saveAResponse.resolve({ card: { ...projectACard, revision: 2 }, stale_segment_count: 0 });
    await savingA;
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    expect(useCharacterStore.getState().isSaving).toBe(true);

    saveBResponse.resolve({ card: { ...projectBCard, revision: 2 }, stale_segment_count: 0 });
    await savingB;
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('keeps a same-project save active when the newer operation settles first', async () => {
    const original = card('same-project-save-order');
    const firstSaved = { ...original, revision: 2 };
    const secondSaved = { ...original, revision: 3 };
    const firstResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const secondResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi
      .spyOn(characterApi, 'save')
      .mockReturnValueOnce(firstResponse.promise)
      .mockReturnValueOnce(secondResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      projectGeneration: 1,
    });

    const firstSaving = useCharacterStore
      .getState()
      .saveCard(original.id, original.data, null, undefined, 'project');
    const secondSaving = useCharacterStore
      .getState()
      .saveCard(original.id, original.data, null, undefined, 'project');
    expect(useCharacterStore.getState().isSaving).toBe(true);

    secondResponse.resolve({ card: secondSaved, stale_segment_count: 0 });
    await secondSaving;
    expect(useCharacterStore.getState().isSaving).toBe(true);

    firstResponse.resolve({ card: firstSaved, stale_segment_count: 0 });
    await firstSaving;
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(useCharacterStore.getState().cards).toEqual([secondSaved]);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('invalidates a linked-project load after the owner saves the shared card', async () => {
    const shared = { ...card('shared-card'), project_id: 'project-a' };
    const unrelated = { ...card('unrelated-card'), project_id: 'project-b' };
    const saved = { ...shared, revision: 2, data: { ...shared.data, name: 'Saved shared' } };
    const linkedLoad = deferred<CharacterCard[]>();
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 0,
    });
    let listCall = 0;
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) => {
      if (projectId !== 'project-b') return Promise.resolve([saved]);
      listCall += 1;
      return listCall === 1 ? linkedLoad.promise : Promise.resolve([saved]);
    });
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [unrelated],
      selectedCardId: unrelated.id,
      activeProjectId: 'project-b',
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadCards('project-b');
    await Promise.resolve();
    const saving = useCharacterStore
      .getState()
      .saveCard(shared.id, saved.data, null, undefined, 'project-a');
    const result = await saving;
    expect(result).toEqual({ card: saved, stale_segment_count: 0 });

    linkedLoad.resolve([shared]);
    await loading;
    expect(useCharacterStore.getState().cards).toEqual([unrelated]);

    await useCharacterStore.getState().loadCards('project-b');
    expect(useCharacterStore.getState().cards).toEqual([saved]);
    expect(save).toHaveBeenCalledOnce();
  });

  it('reconciles an owner save into a stale linked-project cache without changing its view state', async () => {
    const sharedRevisionOne = {
      ...card('shared-save-visibility'),
      project_id: 'project-a',
      data: { ...card('shared-save-visibility').data, description: 'owner revision one' },
    };
    const sharedRevisionTwo = {
      ...sharedRevisionOne,
      revision: 2,
      data: { ...sharedRevisionOne.data, description: 'owner revision two' },
      modified_at: '2026-01-02T00:00:00Z',
    };
    const unrelated = { ...card('unrelated-save-visibility'), project_id: 'project-b' };
    const priorRevision: CharacterCardRevision = {
      ...sharedRevisionOne,
      card_id: sharedRevisionOne.id,
      note: 'B history stays local',
    };
    const speaker: SpeakerMapping = {
      project_id: 'project-b',
      speaker: 'INES',
      card_id: sharedRevisionOne.id,
      segment_count: 3,
    };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi
      .spyOn(characterApi, 'save')
      .mockReturnValueOnce(saveResponse.promise)
      .mockResolvedValueOnce({
        card: { ...sharedRevisionTwo, revision: 3 },
        stale_segment_count: 0,
      });
    const linkedLoad = deferred<CharacterCard[]>();
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === 'project-b' ? linkedLoad.promise : Promise.resolve([sharedRevisionTwo])
    );
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([speaker]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [],
      speakers: [],
      selectedCardId: null,
      activeProjectId: 'project-b',
      projectGeneration: 1,
      revisions: [priorRevision],
      pendingStaleCount: 7,
      queuedReworkCount: 2,
    });

    const loading = useCharacterStore.getState().loadCards('project-b');
    linkedLoad.resolve([sharedRevisionOne, unrelated]);
    await loading;
    expect(useCharacterStore.getState().cards).toEqual([sharedRevisionOne, unrelated]);
    expect(useCharacterStore.getState().selectedCardId).toBe(sharedRevisionOne.id);
    useCharacterStore.setState({ error: 'B view warning' });

    const saving = useCharacterStore
      .getState()
      .saveCard(sharedRevisionOne.id, sharedRevisionTwo.data, null, undefined, 'project-a');
    saveResponse.resolve({ card: sharedRevisionTwo, stale_segment_count: 0 });
    const result = await saving;

    expect(result).toEqual({ card: sharedRevisionTwo, stale_segment_count: 0 });
    expect(useCharacterStore.getState().cards).toEqual([sharedRevisionTwo, unrelated]);
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    expect(useCharacterStore.getState().selectedCardId).toBe(sharedRevisionOne.id);
    expect(useCharacterStore.getState().speakers).toEqual([speaker]);
    expect(useCharacterStore.getState().revisions).toEqual([priorRevision]);
    expect(useCharacterStore.getState().pendingStaleCount).toBe(7);
    expect(useCharacterStore.getState().queuedReworkCount).toBe(2);
    expect(useCharacterStore.getState().error).toBe('B view warning');

    await useCharacterStore
      .getState()
      .saveCard(sharedRevisionOne.id, useCharacterStore.getState().cards[0]!.data, null, undefined, 'project-b');
    expect(save).toHaveBeenNthCalledWith(
      2,
      sharedRevisionOne.id,
      sharedRevisionTwo.data,
      null,
      undefined,
      'project-b'
    );
    expect(useCharacterStore.getState().cards[1]).toEqual(unrelated);
  });

  it('keeps overlapping linked and owner saves isolated while publishing the newest revision', async () => {
    const sharedRevisionOne = { ...card('overlapping-shared-save'), project_id: 'project-a' };
    const sharedRevisionTwo = {
      ...sharedRevisionOne,
      revision: 2,
      data: { ...sharedRevisionOne.data, description: 'owner A revision' },
    };
    const sharedRevisionThree = {
      ...sharedRevisionOne,
      revision: 3,
      data: { ...sharedRevisionOne.data, description: 'linked B revision' },
    };
    const unrelated = { ...card('overlapping-unrelated'), project_id: 'project-b' };
    const bResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const aResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi
      .spyOn(characterApi, 'save')
      .mockReturnValueOnce(bResponse.promise)
      .mockReturnValueOnce(aResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    const priorRevision: CharacterCardRevision = {
      ...sharedRevisionOne,
      card_id: sharedRevisionOne.id,
      note: 'B prior history',
    };
    useCharacterStore.setState({
      cards: [sharedRevisionOne, unrelated],
      speakers: [{ project_id: 'project-b', speaker: 'INES', card_id: sharedRevisionOne.id, segment_count: 1 }],
      selectedCardId: sharedRevisionOne.id,
      activeProjectId: 'project-b',
      projectGeneration: 1,
      revisions: [priorRevision],
      pendingStaleCount: 4,
    });

    const savingB = useCharacterStore
      .getState()
      .saveCard(sharedRevisionOne.id, sharedRevisionThree.data, null, undefined, 'project-b');
    useCharacterStore.setState({ error: 'B warning' });
    const savingA = useCharacterStore
      .getState()
      .saveCard(sharedRevisionOne.id, sharedRevisionTwo.data, null, undefined, 'project-a');
    expect(useCharacterStore.getState().isSaving).toBe(true);

    aResponse.resolve({ card: sharedRevisionTwo, stale_segment_count: 0 });
    await savingA;
    expect(useCharacterStore.getState().cards).toEqual([sharedRevisionTwo, unrelated]);
    expect(useCharacterStore.getState().isSaving).toBe(true);
    expect(useCharacterStore.getState().activeProjectId).toBe('project-b');
    expect(useCharacterStore.getState().selectedCardId).toBe(sharedRevisionOne.id);
    expect(useCharacterStore.getState().revisions).toEqual([priorRevision]);
    expect(useCharacterStore.getState().pendingStaleCount).toBe(4);
    expect(useCharacterStore.getState().error).toBe('B warning');

    bResponse.resolve({ card: sharedRevisionThree, stale_segment_count: 0 });
    await savingB;
    expect(useCharacterStore.getState().cards).toEqual([sharedRevisionThree, unrelated]);
    expect(useCharacterStore.getState().isSaving).toBe(false);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('clears project-owned card state when loading a different project', async () => {
    const projectA = 'project-a';
    const projectB = 'project-b';
    const shared = { ...card('shared-card'), project_id: projectA };
    const staleSegment: StaleSegment = {
      segment_id: 'stale-segment',
      index: 1,
      source: 'old source',
      target: 'old target',
      speaker: 'INES',
      modified_at: '2020-01-01T00:00:00Z',
    };
    const request: ReworkRequest = {
      id: 'rework-request',
      project_id: projectA,
      segment_id: staleSegment.segment_id,
      card_id: shared.id,
      card_revision: 1,
      status: 'pending',
      assignee: 'unassigned',
      note: 'old project',
      created_at: '2026-01-01T00:00:00Z',
      resolved_at: null,
    };
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);

    await useCharacterStore.getState().loadCards(projectA);
    useCharacterStore.setState({
      revisions: [{ ...shared, card_id: shared.id, note: 'old revision' }],
      staleSegments: [staleSegment],
      pendingStaleCount: 2,
      queuedReworkCount: 3,
      reworkRequests: [request],
    });

    await useCharacterStore.getState().loadCards(projectB);

    const state = useCharacterStore.getState() as ReturnType<
      typeof useCharacterStore.getState
    > & { activeProjectId: string | null };
    expect(state.activeProjectId).toBe(projectB);
    expect(state.revisions).toEqual([]);
    expect(state.staleSegments).toEqual([]);
    expect(state.pendingStaleCount).toBeNull();
    expect(state.queuedReworkCount).toBeNull();
    expect(state.reworkRequests).toEqual([]);
  });

  it('ignores delayed revisions from an earlier project generation, including ABA', async () => {
    const projectA = 'project-a';
    const projectB = 'project-b';
    const shared = { ...card('shared-card'), project_id: projectA };
    const revisionA: CharacterCardRevision = {
      card_id: shared.id,
      revision: 1,
      data: shared.data,
      note: 'project A',
      created_at: shared.created_at,
    };
    const revisionRequest = deferred<CharacterCardRevision[]>();
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockReturnValue(revisionRequest.promise);

    await useCharacterStore.getState().loadCards(projectA);
    const selecting = useCharacterStore.getState().selectCard(shared.id);
    await Promise.resolve();
    await useCharacterStore.getState().loadCards(projectB);
    await useCharacterStore.getState().loadCards(projectA);

    revisionRequest.resolve([revisionA]);
    await selecting;

    expect(useCharacterStore.getState().activeProjectId).toBe(projectA);
    expect(useCharacterStore.getState().revisions).toEqual([]);
  });

  it('accepts only the latest concurrent revision request in one project', async () => {
    const shared = card('shared-card');
    const first = deferred<CharacterCardRevision[]>();
    const second = deferred<CharacterCardRevision[]>();
    const firstRevision: CharacterCardRevision = {
      card_id: shared.id,
      revision: 1,
      data: shared.data,
      note: 'first',
      created_at: shared.created_at,
    };
    const secondRevision: CharacterCardRevision = {
      ...firstRevision,
      revision: 2,
      note: 'second',
    };
    let revisionCall = 0;
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockImplementation(() => {
      revisionCall += 1;
      return revisionCall === 1 ? first.promise : second.promise;
    });

    await useCharacterStore.getState().loadCards('project');
    const selectingFirst = useCharacterStore.getState().selectCard(shared.id);
    const selectingSecond = useCharacterStore.getState().selectCard(shared.id);
    await Promise.resolve();
    second.resolve([secondRevision]);
    await selectingSecond;
    first.resolve([firstRevision]);
    await selectingFirst;

    expect(useCharacterStore.getState().revisions).toEqual([secondRevision]);
  });

  it('ignores delayed unlink mutation after a different project loads and keeps unrelated requests', async () => {
    const projectA = 'project-a';
    const projectB = 'project-b';
    const shared = { ...card('shared-card'), project_id: projectA };
    const unrelated = { ...card('unrelated-card'), project_id: projectA };
    const unlinkRequest = deferred<void>();
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation(async (projectId) => [
      { project_id: projectId, speaker: 'INES', card_id: shared.id, segment_count: 1 },
    ]);
    vi.spyOn(characterApi, 'unlink').mockReturnValue(unlinkRequest.promise);

    await useCharacterStore.getState().loadCards(projectB);
    const unlinking = useCharacterStore.getState().deleteCard(shared.id, projectB, 'unlink');
    await Promise.resolve();
    await useCharacterStore.getState().loadCards(projectA);
    const unrelatedRequest: ReworkRequest = {
      id: 'unrelated-request',
      project_id: projectA,
      segment_id: 'unrelated-segment',
      card_id: unrelated.id,
      card_revision: 1,
      status: 'pending',
      assignee: 'unassigned',
      note: null,
      created_at: '2026-01-01T00:00:00Z',
      resolved_at: null,
    };
    useCharacterStore.setState({ reworkRequests: [unrelatedRequest] });

    unlinkRequest.resolve();
    await unlinking;

    expect(useCharacterStore.getState().activeProjectId).toBe(projectA);
    expect(useCharacterStore.getState().cards).toEqual([shared]);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe(shared.id);
    expect(useCharacterStore.getState().reworkRequests).toEqual([unrelatedRequest]);
  });

  it('reconciles delayed global deletion in the newly loaded project', async () => {
    const ownerProject = 'project-a';
    const linkedProject = 'project-b';
    const shared = { ...card('shared-card'), project_id: ownerProject };
    const unrelated = { ...card('unrelated-card'), project_id: linkedProject };
    const staleSegment: StaleSegment = {
      segment_id: 'shared-stale-segment',
      index: 1,
      source: 'old source',
      target: 'old target',
      speaker: 'INES',
      modified_at: '2020-01-01T00:00:00Z',
    };
    const deletedRequest: ReworkRequest = {
      id: 'deleted-request',
      project_id: linkedProject,
      segment_id: staleSegment.segment_id,
      card_id: shared.id,
      card_revision: 1,
      status: 'pending',
      assignee: 'unassigned',
      note: null,
      created_at: '2026-01-01T00:00:00Z',
      resolved_at: null,
    };
    const unrelatedRequest: ReworkRequest = {
      ...deletedRequest,
      id: 'unrelated-request',
      segment_id: 'unrelated-segment',
      card_id: unrelated.id,
    };
    const deleteRequest = deferred<void>();
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation(async (projectId) => [
      { project_id: projectId, speaker: 'INES', card_id: shared.id, segment_count: 1 },
    ]);
    vi.spyOn(characterApi, 'deleteGlobally').mockReturnValue(deleteRequest.promise);

    await useCharacterStore.getState().loadCards(ownerProject);
    const deleting = useCharacterStore.getState().deleteCard(shared.id, ownerProject, 'global');
    await Promise.resolve();
    await useCharacterStore.getState().loadCards(linkedProject);
    useCharacterStore.setState({
      cards: [shared, unrelated],
      speakers: [
        { project_id: linkedProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
        { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
      ],
      selectedCardId: shared.id,
      revisions: [{ ...shared, card_id: shared.id, note: null }],
      staleSegments: [staleSegment],
      pendingStaleCount: 4,
      queuedReworkCount: 2,
      reworkRequests: [deletedRequest, unrelatedRequest],
    });

    deleteRequest.resolve();
    await deleting;

    const state = useCharacterStore.getState();
    expect(state.activeProjectId).toBe(linkedProject);
    expect(state.cards).toEqual([unrelated]);
    expect(state.speakers).toEqual([
      { project_id: linkedProject, speaker: 'INES', card_id: null, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    expect(state.selectedCardId).toBe(unrelated.id);
    expect(state.revisions).toEqual([]);
    expect(state.staleSegments).toEqual([]);
    expect(state.pendingStaleCount).toBeNull();
    expect(state.queuedReworkCount).toBeNull();
    expect(state.reworkRequests).toEqual([unrelatedRequest]);
  });

  it('does not resurrect a globally deleted card from an in-flight project load', async () => {
    const ownerProject = 'project-a';
    const linkedProject = 'project-b';
    const shared = { ...card('shared-card'), project_id: ownerProject };
    const unrelated = { ...card('unrelated-card'), project_id: linkedProject };
    const linkedCards = deferred<CharacterCard[]>();
    const linkedSpeakers = deferred<SpeakerMapping[]>();
    const deleteRequest = deferred<void>();
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === linkedProject ? linkedCards.promise : Promise.resolve([shared])
    );
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation((projectId) =>
      projectId === linkedProject
        ? linkedSpeakers.promise
        : Promise.resolve([
            { project_id: projectId, speaker: 'INES', card_id: shared.id, segment_count: 1 },
          ])
    );
    vi.spyOn(characterApi, 'deleteGlobally').mockReturnValue(deleteRequest.promise);

    await useCharacterStore.getState().loadCards(ownerProject);
    const loading = useCharacterStore.getState().loadCards(linkedProject);
    linkedCards.resolve([shared, unrelated]);
    await Promise.resolve();
    const deleting = useCharacterStore.getState().deleteCard(shared.id, ownerProject, 'global');

    deleteRequest.resolve();
    await deleting;
    linkedSpeakers.resolve([
      { project_id: linkedProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    await loading;

    const state = useCharacterStore.getState();
    expect(state.activeProjectId).toBe(linkedProject);
    expect(state.cards).toEqual([unrelated]);
    expect(state.speakers).toEqual([
      { project_id: linkedProject, speaker: 'INES', card_id: null, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    expect(state.selectedCardId).toBe(unrelated.id);
  });

  it('filters a deleted card from a split card and speaker snapshot', async () => {
    const ownerProject = 'project-a';
    const linkedProject = 'project-b';
    const shared = { ...card('split-snapshot-card'), project_id: ownerProject };
    const unrelated = { ...card('split-snapshot-unrelated'), project_id: linkedProject };
    const delayedSpeakers = deferred<SpeakerMapping[]>();
    const deleteRequest = deferred<void>();
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === ownerProject
        ? Promise.resolve([shared])
        : Promise.resolve([unrelated])
    );
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation((projectId) =>
      projectId === ownerProject
        ? Promise.resolve([
            { project_id: ownerProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
          ])
        : delayedSpeakers.promise
    );
    vi.spyOn(characterApi, 'deleteGlobally').mockReturnValue(deleteRequest.promise);

    await useCharacterStore.getState().loadCards(ownerProject);
    const loading = useCharacterStore.getState().loadCards(linkedProject);
    await Promise.resolve();
    const deleting = useCharacterStore.getState().deleteCard(shared.id, ownerProject, 'global');

    deleteRequest.resolve();
    await deleting;
    expect(useCharacterStore.getState().deletionBarriers[shared.id]).toBeDefined();

    delayedSpeakers.resolve([
      { project_id: linkedProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    await loading;

    const state = useCharacterStore.getState();
    expect(state.cards).toEqual([unrelated]);
    expect(state.speakers).toEqual([
      { project_id: linkedProject, speaker: 'INES', card_id: null, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    expect(state.deletionBarriers).toEqual({});
  });

  it('survives a devtools JSON round-trip while a delete barrier is pending', async () => {
    const ownerProject = 'project-a';
    const linkedProject = 'project-b';
    const shared = { ...card('devtools-restored-card'), project_id: ownerProject };
    const restored = {
      ...shared,
      revision: 2,
      data: { ...shared.data, description: 'restored after devtools jump' },
    };
    const unrelated = { ...card('devtools-unrelated-card'), project_id: linkedProject };
    const delayedCards = deferred<CharacterCard[]>();
    const delayedSpeakers = deferred<SpeakerMapping[]>();
    const listCards = vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === ownerProject ? Promise.resolve([shared]) : delayedCards.promise
    );
    const listSpeakers = vi
      .spyOn(characterApi, 'listSpeakers')
      .mockImplementation((projectId) =>
        projectId === ownerProject
          ? Promise.resolve([
              { project_id: ownerProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
            ])
          : delayedSpeakers.promise
      );
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(ownerProject);
    const loading = useCharacterStore.getState().loadCards(linkedProject);
    await Promise.resolve();
    await useCharacterStore.getState().deleteCard(shared.id, ownerProject, 'global');

    const stateBeforeRoundTrip = useCharacterStore.getState();
    const restoredState = JSON.parse(JSON.stringify(stateBeforeRoundTrip));
    expect(restoredState.deletionBarriers[shared.id]?.pendingLoads).toEqual(
      stateBeforeRoundTrip.deletionBarriers[shared.id]?.pendingLoads
    );
    useCharacterStore.setState(restoredState);

    delayedCards.resolve([shared, unrelated]);
    delayedSpeakers.resolve([
      { project_id: linkedProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    await expect(loading).resolves.toBeUndefined();

    let state = useCharacterStore.getState();
    expect(state.cards).toEqual([unrelated]);
    expect(state.speakers).toEqual([
      { project_id: linkedProject, speaker: 'INES', card_id: null, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    expect(state.deletionBarriers).toEqual({});

    listCards.mockResolvedValue([restored, unrelated]);
    listSpeakers.mockResolvedValue([
      { project_id: linkedProject, speaker: 'INES', card_id: restored.id, segment_count: 1 },
      { project_id: linkedProject, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    await useCharacterStore.getState().loadCards(linkedProject);

    state = useCharacterStore.getState();
    expect(state.cards).toEqual([restored, unrelated]);
    expect(state.speakers[0]?.card_id).toBe(restored.id);

    await useCharacterStore.getState().deleteCard(shared.id, linkedProject, 'global');
    state = useCharacterStore.getState();
    expect(state.cards).toEqual([unrelated]);
    expect(state.deletionBarriers).toEqual({});
  });

  it('does not retain a delete barrier when no card load is active', async () => {
    const projectId = 'project-no-active-load';
    const shared = { ...card('no-active-load-card'), project_id: projectId };
    vi.spyOn(characterApi, 'list').mockResolvedValue([shared]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([
      { project_id: projectId, speaker: 'INES', card_id: shared.id, segment_count: 1 },
    ]);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(projectId);
    await useCharacterStore.getState().deleteCard(shared.id, projectId, 'global');

    expect(useCharacterStore.getState().deletionBarriers).toEqual({});
  });

  it('retires a captured delete barrier when its load fails', async () => {
    const ownerProject = 'project-a';
    const linkedProject = 'project-b';
    const shared = { ...card('failed-load-barrier-card'), project_id: ownerProject };
    const delayedCards = deferred<CharacterCard[]>();
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) =>
      projectId === ownerProject ? Promise.resolve([shared]) : delayedCards.promise
    );
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation((projectId) =>
      projectId === ownerProject
        ? Promise.resolve([
            { project_id: ownerProject, speaker: 'INES', card_id: shared.id, segment_count: 1 },
          ])
        : Promise.resolve([])
    );
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(ownerProject);
    const loading = useCharacterStore.getState().loadCards(linkedProject);
    await Promise.resolve();
    await useCharacterStore.getState().deleteCard(shared.id, ownerProject, 'global');
    expect(useCharacterStore.getState().deletionBarriers[shared.id]).toBeDefined();

    delayedCards.reject(new Error('load failed'));
    await loading;

    expect(useCharacterStore.getState().deletionBarriers).toEqual({});
  });

  it('retires a captured delete barrier when its stale load settles', async () => {
    const projectA = 'project-a';
    const projectB = 'project-b';
    const shared = { ...card('stale-load-barrier-card'), project_id: projectA };
    const delayedCards = deferred<CharacterCard[]>();
    const delayedSpeakers = deferred<SpeakerMapping[]>();
    let projectACall = 0;
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) => {
      if (projectId === projectB) return delayedCards.promise;
      projectACall += 1;
      return projectACall === 1
        ? Promise.resolve([shared])
        : Promise.reject(new Error('replacement load failed'));
    });
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation((projectId) => {
      if (projectId === projectB) return delayedSpeakers.promise;
      return Promise.resolve([
        { project_id: projectA, speaker: 'INES', card_id: shared.id, segment_count: 1 },
      ]);
    });
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(projectA);
    const loading = useCharacterStore.getState().loadCards(projectB);
    await Promise.resolve();
    await useCharacterStore.getState().deleteCard(shared.id, projectA, 'global');
    expect(useCharacterStore.getState().deletionBarriers[shared.id]).toBeDefined();

    await useCharacterStore.getState().loadCards(projectA);
    delayedCards.resolve([shared]);
    delayedSpeakers.resolve([
      { project_id: projectB, speaker: 'INES', card_id: shared.id, segment_count: 1 },
    ]);
    await loading;

    expect(useCharacterStore.getState().deletionBarriers).toEqual({});
  });

  it('accepts same-ID backend truth from a fresh load after global deletion', async () => {
    const projectId = 'project-a';
    const shared = { ...card('restored-card'), project_id: projectId };
    const restored = {
      ...shared,
      revision: 2,
      data: { ...shared.data, description: 'restored backend card' },
    };
    const unrelated = { ...card('unrelated-restored-card'), project_id: projectId };
    const deletedRequest: ReworkRequest = {
      id: 'deleted-restored-request',
      project_id: projectId,
      segment_id: 'deleted-segment',
      card_id: shared.id,
      card_revision: 1,
      status: 'pending',
      assignee: 'unassigned',
      note: null,
      created_at: '2026-01-01T00:00:00Z',
      resolved_at: null,
    };
    const retainedRequest: ReworkRequest = {
      ...deletedRequest,
      id: 'retained-restored-request',
      segment_id: 'retained-segment',
      card_id: unrelated.id,
    };
    let listCall = 0;
    let speakerCall = 0;
    vi.spyOn(characterApi, 'list').mockImplementation(async () => {
      listCall += 1;
      return listCall === 1 ? [shared, unrelated] : [restored, unrelated];
    });
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation(async () => {
      speakerCall += 1;
      return [
        { project_id: projectId, speaker: 'INES', card_id: listCall === 1 ? shared.id : restored.id, segment_count: 1 },
        { project_id: projectId, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
      ];
    });
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(projectId);
    useCharacterStore.setState({
      reworkRequests: [deletedRequest, retainedRequest],
      pendingStaleCount: 4,
      queuedReworkCount: 2,
    });

    await useCharacterStore.getState().deleteCard(shared.id, projectId, 'global');

    expect(useCharacterStore.getState().cards).toEqual([unrelated]);
    expect(useCharacterStore.getState().selectedCardId).toBe(unrelated.id);
    expect(useCharacterStore.getState().reworkRequests).toEqual([retainedRequest]);

    await useCharacterStore.getState().loadCards(projectId);

    const state = useCharacterStore.getState();
    expect(state.cards).toEqual([restored, unrelated]);
    expect(state.speakers).toEqual([
      { project_id: projectId, speaker: 'INES', card_id: restored.id, segment_count: 1 },
      { project_id: projectId, speaker: 'MARA', card_id: unrelated.id, segment_count: 1 },
    ]);
    expect(state.selectedCardId).toBe(unrelated.id);
    expect(state.reworkRequests).toEqual([retainedRequest]);
    expect(state.pendingStaleCount).toBeNull();
    expect(state.queuedReworkCount).toBeNull();
    expect(state.deletionBarriers).toEqual({});
    expect(speakerCall).toBe(2);
  });

  it('preserves restored cards across an A-to-B-to-A load sequence while an older load settles', async () => {
    const projectA = 'project-a';
    const projectB = 'project-b';
    const shared = { ...card('aba-restored-card'), project_id: projectA };
    const restored = {
      ...shared,
      revision: 2,
      data: { ...shared.data, description: 'restored ABA card' },
    };
    const unrelatedA = { ...card('aba-unrelated-a'), project_id: projectA };
    const unrelatedB = { ...card('aba-unrelated-b'), project_id: projectB };
    const delayedCards = deferred<CharacterCard[]>();
    const delayedSpeakers = deferred<SpeakerMapping[]>();
    let aListCall = 0;
    let bListCall = 0;
    vi.spyOn(characterApi, 'list').mockImplementation((projectId) => {
      if (projectId === projectA) {
        aListCall += 1;
        return Promise.resolve(aListCall === 1 ? [shared, unrelatedA] : [restored, unrelatedA]);
      }
      bListCall += 1;
      return bListCall === 1
        ? delayedCards.promise
        : Promise.resolve([restored, unrelatedB]);
    });
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation((projectId) => {
      if (projectId === projectA) {
        return Promise.resolve([
          { project_id: projectA, speaker: 'INES', card_id: restored.id, segment_count: 1 },
          { project_id: projectA, speaker: 'MARA', card_id: unrelatedA.id, segment_count: 1 },
        ]);
      }
      return bListCall === 1
        ? delayedSpeakers.promise
        : Promise.resolve([
            { project_id: projectB, speaker: 'INES', card_id: restored.id, segment_count: 1 },
            { project_id: projectB, speaker: 'SORA', card_id: unrelatedB.id, segment_count: 1 },
          ]);
    });
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(projectA);
    const delayedLoad = useCharacterStore.getState().loadCards(projectB);
    await Promise.resolve();

    await useCharacterStore.getState().deleteCard(shared.id, projectA, 'global');
    await useCharacterStore.getState().loadCards(projectB);
    await useCharacterStore.getState().loadCards(projectA);

    delayedCards.resolve([shared, unrelatedB]);
    delayedSpeakers.resolve([
      { project_id: projectB, speaker: 'INES', card_id: shared.id, segment_count: 1 },
      { project_id: projectB, speaker: 'SORA', card_id: unrelatedB.id, segment_count: 1 },
    ]);
    await delayedLoad;

    const state = useCharacterStore.getState();
    expect(state.activeProjectId).toBe(projectA);
    expect(state.cards).toEqual([restored, unrelatedA]);
    expect(state.speakers).toEqual([
      { project_id: projectA, speaker: 'INES', card_id: restored.id, segment_count: 1 },
      { project_id: projectA, speaker: 'MARA', card_id: unrelatedA.id, segment_count: 1 },
    ]);
    expect(state.deletionBarriers).toEqual({});
  });

  it('allows a restored same-ID card through each global deletion cycle', async () => {
    const projectId = 'project-cycles';
    const original = { ...card('cycle-card'), project_id: projectId };
    const restoredOnce = {
      ...original,
      revision: 2,
      data: { ...original.data, description: 'restored once' },
    };
    const restoredTwice = {
      ...original,
      revision: 3,
      data: { ...original.data, description: 'restored twice' },
    };
    let listCall = 0;
    vi.spyOn(characterApi, 'list').mockImplementation(async () => {
      listCall += 1;
      return listCall === 1 ? [original] : listCall === 2 ? [restoredOnce] : [restoredTwice];
    });
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([
      { project_id: projectId, speaker: 'INES', card_id: original.id, segment_count: 1 },
    ]);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);

    await useCharacterStore.getState().loadCards(projectId);
    await useCharacterStore.getState().deleteCard(original.id, projectId, 'global');
    await useCharacterStore.getState().loadCards(projectId);
    expect(useCharacterStore.getState().cards).toEqual([restoredOnce]);

    await useCharacterStore.getState().deleteCard(original.id, projectId, 'global');
    await useCharacterStore.getState().loadCards(projectId);

    expect(useCharacterStore.getState().cards).toEqual([restoredTwice]);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe(original.id);
  });

  it('does not publish a save that settles after global deletion', async () => {
    const projectId = 'project-delete-save-order';
    const original = { ...card('delete-save-order-card'), project_id: projectId };
    const saved = { ...original, revision: 2 };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const deleteResponse = deferred<void>();
    vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'deleteGlobally').mockReturnValue(deleteResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [original],
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: original.id, segment_count: 1 }],
      selectedCardId: original.id,
      activeProjectId: projectId,
      projectGeneration: 1,
    });

    const saving = useCharacterStore.getState().saveCard(
      original.id, saved.data, null, undefined, projectId
    );
    const deleting = useCharacterStore.getState().deleteCard(original.id, projectId, 'global');
    deleteResponse.resolve();
    await deleting;

    saveResponse.resolve({ card: saved, stale_segment_count: 1 });
    await expect(saving).resolves.toEqual({ card: saved, stale_segment_count: 1 });
    expect(useCharacterStore.getState().cards).toEqual([]);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBeNull();
  });

  it('does not republish a card or relation from a pre-unlink load', async () => {
    const projectId = 'project-unlink-load-order';
    const linked = { ...card('unlink-load-order-card'), project_id: 'owner-project' };
    const snapshotCards = deferred<CharacterCard[]>();
    const snapshotSpeakers = deferred<SpeakerMapping[]>();
    const unlinkResponse = deferred<void>();
    vi.spyOn(characterApi, 'list').mockReturnValue(snapshotCards.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockReturnValue(snapshotSpeakers.promise);
    vi.spyOn(characterApi, 'unlink').mockReturnValue(unlinkResponse.promise);
    useCharacterStore.setState({
      cards: [linked],
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: linked.id, segment_count: 1 }],
      selectedCardId: linked.id,
      activeProjectId: projectId,
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadCards(projectId);
    const unlinking = useCharacterStore.getState().deleteCard(linked.id, projectId, 'unlink');
    unlinkResponse.resolve();
    await unlinking;
    snapshotCards.resolve([linked]);
    snapshotSpeakers.resolve([
      { project_id: projectId, speaker: 'INES', card_id: linked.id, segment_count: 1 },
    ]);
    await loading;

    expect(useCharacterStore.getState().cards).toEqual([]);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBeNull();
  });

  it('publishes only the latest stale-segment request', async () => {
    const projectId = 'project-stale-request-order';
    const first = deferred<StaleSegment[]>();
    const second = deferred<StaleSegment[]>();
    const segment = (id: string): StaleSegment => ({
      segment_id: id, index: 0, source: id, target: id, speaker: 'INES',
      modified_at: '2026-01-01T00:00:00Z',
    });
    vi.spyOn(characterApi, 'listStaleSegments')
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    useCharacterStore.setState({ activeProjectId: projectId, projectGeneration: 1, selectedCardId: 'stale-request-card' });

    const firstLoad = useCharacterStore.getState().loadStaleSegments('stale-request-card', projectId);
    const secondLoad = useCharacterStore.getState().loadStaleSegments('stale-request-card', projectId);
    first.resolve([segment('first')]);
    await firstLoad;
    second.resolve([segment('second')]);
    await secondLoad;

    expect(useCharacterStore.getState().staleSegments).toEqual([segment('second')]);
  });

  it('does not republish stale segments after global deletion', async () => {
    const projectId = 'project-stale-global-delete';
    const cardId = 'stale-global-delete-card';
    const staleResponse = deferred<StaleSegment[]>();
    const stale: StaleSegment = {
      segment_id: 'deleted-stale-segment', index: 0, source: 'source', target: 'target',
      speaker: 'INES', modified_at: '2026-01-01T00:00:00Z',
    };
    vi.spyOn(characterApi, 'listStaleSegments').mockReturnValue(staleResponse.promise);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);
    useCharacterStore.setState({
      cards: [{ ...card(cardId), project_id: projectId }],
      selectedCardId: cardId,
      activeProjectId: projectId,
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadStaleSegments(cardId, projectId);
    await useCharacterStore.getState().deleteCard(cardId, projectId, 'global');
    staleResponse.resolve([stale]);
    await loading;

    expect(useCharacterStore.getState().staleSegments).toEqual([]);
  });

  it('does not cancel a stale load when an unrelated card is deleted', async () => {
    const projectId = 'project-stale-unrelated-delete';
    const cardId = 'stale-card-a';
    const otherCardId = 'stale-card-b';
    const staleResponse = deferred<StaleSegment[]>();
    const stale: StaleSegment = {
      segment_id: 'still-valid-stale-segment', index: 0, source: 'source', target: 'target',
      speaker: 'INES', modified_at: '2026-01-01T00:00:00Z',
    };
    vi.spyOn(characterApi, 'listStaleSegments').mockReturnValue(staleResponse.promise);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);
    useCharacterStore.setState({
      cards: [
        { ...card(cardId), project_id: projectId },
        { ...card(otherCardId), project_id: projectId },
      ],
      selectedCardId: cardId,
      activeProjectId: projectId,
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadStaleSegments(cardId, projectId);
    await useCharacterStore.getState().deleteCard(otherCardId, projectId, 'global');
    staleResponse.resolve([stale]);
    await loading;

    expect(useCharacterStore.getState().staleSegments).toEqual([stale]);
  });

  it('invalidates stale lines when their speaker remaps', async () => {
    const projectId = 'project-stale-speaker-remap';
    const cardId = 'stale-speaker-card';
    const response = deferred<StaleSegment[]>();
    vi.spyOn(characterApi, 'listStaleSegments').mockReturnValue(response.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockResolvedValue(undefined);
    useCharacterStore.setState({
      activeProjectId: projectId,
      projectGeneration: 1,
      selectedCardId: cardId,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: cardId, segment_count: 1 }],
    });

    const loading = useCharacterStore.getState().loadStaleSegments(cardId, projectId);
    await useCharacterStore.getState().setSpeakerCard(projectId, 'INES', null);
    response.resolve([]);
    await loading;

    expect(useCharacterStore.getState().staleSegments).toEqual([]);
  });

  it('publishes only the latest rework filter request', async () => {
    const projectId = 'project-rework-filter-order';
    const pending = deferred<ReworkRequest[]>();
    const done = deferred<ReworkRequest[]>();
    const request = (id: string, status: ReworkRequest['status']): ReworkRequest => ({
      id, project_id: projectId, segment_id: `${id}-segment`, card_id: 'rework-filter-card',
      card_revision: 1, status, assignee: 'unassigned', note: null,
      created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    });
    vi.spyOn(characterApi, 'listReworkRequests')
      .mockReturnValueOnce(pending.promise)
      .mockReturnValueOnce(done.promise);
    useCharacterStore.setState({ activeProjectId: projectId, projectGeneration: 1 });

    const firstLoad = useCharacterStore.getState().loadReworkRequests(projectId, 'pending');
    const secondLoad = useCharacterStore.getState().loadReworkRequests(projectId, 'done');
    pending.resolve([request('pending', 'pending')]);
    await firstLoad;
    done.resolve([request('done', 'done')]);
    await secondLoad;

    expect(useCharacterStore.getState().reworkRequests).toEqual([request('done', 'done')]);
  });

  it('loads revision history when cards implicitly select their first card', async () => {
    const first = card('implicit-first-card');
    const history: CharacterCardRevision[] = [
      { ...first, card_id: first.id, note: 'first revision' },
    ];
    const listRevisions = vi.spyOn(characterApi, 'listRevisions').mockResolvedValue(history);
    vi.spyOn(characterApi, 'list').mockResolvedValue([first]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);

    await useCharacterStore.getState().loadCards('project');
    await vi.waitFor(() => expect(useCharacterStore.getState().revisions).toEqual(history));

    expect(useCharacterStore.getState().selectedCardId).toBe(first.id);
    expect(useCharacterStore.getState().revisions).toEqual(history);
    expect(listRevisions).toHaveBeenCalledWith(first.id, expect.any(Object));
  });

  it('serializes a status patch before a rapid assignee patch', async () => {
    const request: ReworkRequest = {
      id: 'rework-patch-order-status-first', project_id: 'project', segment_id: 'segment',
      card_id: 'card', card_revision: 1, status: 'pending', assignee: 'unassigned', note: null,
      created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    };
    const first = deferred<void>();
    const second = deferred<void>();
    const update = vi.spyOn(characterApi, 'updateReworkRequest').mockImplementation(
      (_requestId, patch) => patch.status === 'in_progress' ? first.promise : second.promise
    );
    useCharacterStore.setState({
      activeProjectId: 'project', projectGeneration: 1, reworkRequests: [request],
    });
    const updatePatch = useCharacterStore.getState().updateReworkRequest as unknown as (
      requestId: string,
      patch: Partial<Pick<ReworkRequest, 'status' | 'assignee'>>
    ) => Promise<void>;

    const statusUpdate = updatePatch(request.id, { status: 'in_progress' });
    const assigneeUpdate = updatePatch(request.id, { assignee: 'human' });
    await vi.waitFor(() => expect(update).toHaveBeenCalledTimes(1));
    expect(update).toHaveBeenCalledWith(request.id, { status: 'in_progress' });
    expect(update).toHaveBeenCalledTimes(1);

    first.resolve();
    await statusUpdate;
    await vi.waitFor(() => expect(update).toHaveBeenCalledTimes(2));
    expect(update).toHaveBeenCalledWith(request.id, { assignee: 'human' });

    second.resolve();
    await assigneeUpdate;
    expect(useCharacterStore.getState().reworkRequests[0]).toMatchObject({
      status: 'in_progress', assignee: 'human',
    });
  });

  it('serializes an assignee patch before a rapid status patch', async () => {
    const request: ReworkRequest = {
      id: 'rework-patch-order-assignee-first', project_id: 'project', segment_id: 'segment',
      card_id: 'card', card_revision: 1, status: 'pending', assignee: 'unassigned', note: null,
      created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    };
    const first = deferred<void>();
    const second = deferred<void>();
    const update = vi.spyOn(characterApi, 'updateReworkRequest').mockImplementation(
      (_requestId, patch) => patch.assignee === 'human' ? first.promise : second.promise
    );
    useCharacterStore.setState({
      activeProjectId: 'project', projectGeneration: 1, reworkRequests: [request],
    });
    const updatePatch = useCharacterStore.getState().updateReworkRequest as unknown as (
      requestId: string,
      patch: Partial<Pick<ReworkRequest, 'status' | 'assignee'>>
    ) => Promise<void>;

    const assigneeUpdate = updatePatch(request.id, { assignee: 'human' });
    const statusUpdate = updatePatch(request.id, { status: 'in_progress' });
    await vi.waitFor(() => expect(update).toHaveBeenCalledTimes(1));
    expect(update).toHaveBeenCalledWith(request.id, { assignee: 'human' });
    expect(update).toHaveBeenCalledTimes(1);

    first.resolve();
    await assigneeUpdate;
    await vi.waitFor(() => expect(update).toHaveBeenCalledTimes(2));
    expect(update).toHaveBeenCalledWith(request.id, { status: 'in_progress' });

    second.resolve();
    await statusUpdate;
    expect(useCharacterStore.getState().reworkRequests[0]).toMatchObject({
      status: 'in_progress', assignee: 'human',
    });
  });

  it('does not republish deleted-card rework requests after a global deletion', async () => {
    const projectId = 'project-rework-global-delete';
    const cardId = 'rework-global-delete-card';
    const response = deferred<ReworkRequest[]>();
    const request: ReworkRequest = {
      id: 'deleted-rework-request', project_id: projectId, segment_id: 'deleted-segment',
      card_id: cardId, card_revision: 1, status: 'pending', assignee: 'unassigned', note: null,
      created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    };
    vi.spyOn(characterApi, 'listReworkRequests').mockReturnValue(response.promise);
    vi.spyOn(characterApi, 'deleteGlobally').mockResolvedValue(undefined);
    useCharacterStore.setState({
      cards: [{ ...card(cardId), project_id: projectId }],
      activeProjectId: projectId,
      projectGeneration: 1,
    });

    const loading = useCharacterStore.getState().loadReworkRequests(projectId, 'pending');
    await useCharacterStore.getState().deleteCard(cardId, projectId, 'global');
    response.resolve([request]);
    await loading;

    expect(useCharacterStore.getState().reworkRequests).toEqual([]);
  });

  it('keeps the latest same-speaker intent after serialized remaps complete', async () => {
    const projectId = 'project-speaker-intent-order';
    const first = deferred<void>();
    const second = deferred<void>();
    vi.spyOn(characterApi, 'setSpeakerCard')
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    useCharacterStore.setState({
      activeProjectId: projectId,
      projectGeneration: 1,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1 }],
    });

    const firstMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'first-card');
    const secondMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'second-card');
    first.resolve();
    await firstMapping;
    second.resolve();
    await secondMapping;

    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('second-card');
  });

  it('serializes same-speaker remaps so latest durable backend intent wins on reload', async () => {
    const projectId = 'project-speaker-durable-order';
    const first = deferred<void>();
    const second = deferred<void>();
    let calls = 0;
    let durableCard: string | null = null;
    vi.spyOn(characterApi, 'setSpeakerCard').mockImplementation((_project, _speaker, cardId) => {
      calls += 1;
      const response = calls === 1 ? first.promise : second.promise;
      return response.then(() => { durableCard = cardId; });
    });
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockImplementation(async () => [{
      project_id: projectId, speaker: 'INES', card_id: durableCard, segment_count: 1,
    }]);
    useCharacterStore.setState({
      activeProjectId: projectId, projectGeneration: 1,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1 }],
    });

    const firstMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'first-card');
    const secondMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'second-card');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(calls).toBe(1);
    first.resolve();
    await firstMapping;
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(calls).toBe(2);
    second.resolve();
    await secondMapping;

    expect(durableCard).toBe('second-card');
    await useCharacterStore.getState().loadCards(projectId);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('second-card');
  });

  it('continues a newer same-speaker intent after an older backend failure', async () => {
    const projectId = 'project-speaker-failure-order';
    const first = deferred<void>();
    const second = deferred<void>();
    let calls = 0;
    vi.spyOn(characterApi, 'setSpeakerCard').mockImplementation(() => {
      calls += 1;
      return (calls === 1 ? first.promise : second.promise);
    });
    useCharacterStore.setState({
      activeProjectId: projectId, projectGeneration: 1,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1 }],
    });

    const firstMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'first-card');
    const secondMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'second-card');
    first.reject(new Error('older write failed'));
    await firstMapping;
    await Promise.resolve();
    expect(calls).toBe(2);
    second.resolve();
    await secondMapping;

    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('second-card');
    expect(useCharacterStore.getState().error).toBeNull();
  });

  it('restores the latest durable success when a superseding remap fails', async () => {
    const projectId = 'project-speaker-success-failure-fallback';
    const first = deferred<void>();
    const second = deferred<void>();
    let calls = 0;
    let durableCard: string | null = null;
    vi.spyOn(characterApi, 'setSpeakerCard').mockImplementation((_project, _speaker, cardId) => {
      calls += 1;
      const response = calls === 1 ? first.promise : second.promise;
      return response.then(() => { durableCard = cardId; });
    });
    useCharacterStore.setState({
      activeProjectId: projectId,
      projectGeneration: 1,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1 }],
    });

    const firstMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'card-a');
    const secondMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'card-b');
    first.resolve();
    await firstMapping;
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(calls).toBe(2);
    second.reject(new Error('newer write failed'));
    await secondMapping;

    expect(durableCard).toBe('card-a');
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('card-a');
  });

  it('keeps a mid-tail card load on the durable remap fallback', async () => {
    const projectId = 'project-speaker-mid-tail-load';
    const first = deferred<void>();
    const second = deferred<void>();
    let calls = 0;
    vi.spyOn(characterApi, 'setSpeakerCard').mockImplementation(() => {
      calls += 1;
      return calls === 1 ? first.promise : second.promise;
    });
    vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([{
      project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1,
    }]);
    useCharacterStore.setState({
      activeProjectId: projectId,
      projectGeneration: 1,
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: null, segment_count: 1 }],
    });

    const firstMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'card-a');
    const secondMapping = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', 'card-b');
    first.resolve();
    await firstMapping;
    await new Promise((resolve) => setTimeout(resolve, 0));
    await useCharacterStore.getState().loadCards(projectId);
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('card-a');
    second.resolve();
    await secondMapping;
    expect(useCharacterStore.getState().speakers[0]?.card_id).toBe('card-b');
  });

  it.each([
    ['unlink', 'owner-project', 'project-speaker-unlink-barrier'],
    ['global', 'project-speaker-global-barrier', 'project-speaker-global-barrier'],
  ] as const)('does not republish a pending speaker assignment after %s', async (scope, ownerProjectId, projectId) => {
    const cardId = `pending-speaker-${scope}`;
    const pendingAssignment = deferred<void>();
    const removal = deferred<void>();
    vi.spyOn(characterApi, 'setSpeakerCard').mockReturnValue(pendingAssignment.promise);
    if (scope === 'unlink') vi.spyOn(characterApi, 'unlink').mockReturnValue(removal.promise);
    else vi.spyOn(characterApi, 'deleteGlobally').mockReturnValue(removal.promise);
    useCharacterStore.setState({
      activeProjectId: projectId, projectGeneration: 1,
      cards: [{ ...card(cardId), project_id: ownerProjectId }],
      speakers: [{ project_id: projectId, speaker: 'INES', card_id: cardId, segment_count: 1 }],
      selectedCardId: cardId,
    });

    const assigning = useCharacterStore.getState().setSpeakerCard(projectId, 'INES', cardId);
    const deleting = useCharacterStore.getState().deleteCard(cardId, projectId, scope);
    removal.resolve();
    await deleting;
    pendingAssignment.resolve();
    await assigning;

    expect(useCharacterStore.getState().speakers[0]?.card_id).toBeNull();
  });

  it('keeps an owner save canonical when a linked project unlinks the card', async () => {
    const ownerProjectId = 'project-owner-save-unlink';
    const linkedProjectId = 'project-linked-save-unlink';
    const original = { ...card('owner-save-unlink-card'), project_id: ownerProjectId };
    const saved = { ...original, revision: 2, data: { ...original.data, name: 'Saved owner card' } };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const unlinkResponse = deferred<void>();
    vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'unlink').mockReturnValue(unlinkResponse.promise);
    vi.spyOn(characterApi, 'list').mockImplementation(async (projectId) =>
      projectId === ownerProjectId ? [saved] : []
    );
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      activeProjectId: linkedProjectId,
      projectGeneration: 1,
      cards: [original],
      speakers: [{ project_id: linkedProjectId, speaker: 'INES', card_id: original.id, segment_count: 1 }],
      selectedCardId: original.id,
    });

    const saving = useCharacterStore.getState().saveCard(
      original.id, saved.data, null, undefined, ownerProjectId
    );
    const unlinking = useCharacterStore.getState().deleteCard(
      original.id, linkedProjectId, 'unlink'
    );
    unlinkResponse.resolve();
    await unlinking;
    saveResponse.resolve({ card: saved, stale_segment_count: 0 });
    await expect(saving).resolves.toEqual({ card: saved, stale_segment_count: 0 });
    expect(useCharacterStore.getState().cards).toEqual([]);

    await useCharacterStore.getState().loadCards(ownerProjectId);
    expect(useCharacterStore.getState().cards).toEqual([saved]);
  });

  it('does not cancel stale segments for an unrelated rework request', async () => {
    const projectId = 'project-derived-isolation';
    const staleResponse = deferred<StaleSegment[]>();
    const stale: StaleSegment = {
      segment_id: 'isolated-stale', index: 0, source: 'source', target: 'target',
      speaker: 'INES', modified_at: '2026-01-01T00:00:00Z',
    };
    vi.spyOn(characterApi, 'listStaleSegments').mockReturnValue(staleResponse.promise);
    vi.spyOn(characterApi, 'listReworkRequests').mockResolvedValue([]);
    useCharacterStore.setState({ activeProjectId: projectId, projectGeneration: 1, selectedCardId: 'derived-card' });

    const loading = useCharacterStore.getState().loadStaleSegments('derived-card', projectId);
    await useCharacterStore.getState().loadReworkRequests(projectId, 'pending');
    staleResponse.resolve([stale]);
    await loading;

    expect(useCharacterStore.getState().staleSegments).toEqual([stale]);
  });

  it('does not cancel rework requests for an unrelated speaker mutation', async () => {
    const projectId = 'project-rework-mutation-isolation';
    const response = deferred<ReworkRequest[]>();
    const request: ReworkRequest = {
      id: 'isolated-rework', project_id: projectId, segment_id: 'segment', card_id: 'other-card',
      card_revision: 1, status: 'pending', assignee: 'unassigned', note: null,
      created_at: '2026-01-01T00:00:00Z', resolved_at: null,
    };
    vi.spyOn(characterApi, 'listReworkRequests').mockReturnValue(response.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockResolvedValue(undefined);
    useCharacterStore.setState({ activeProjectId: projectId, projectGeneration: 1 });

    const loading = useCharacterStore.getState().loadReworkRequests(projectId, 'pending');
    await useCharacterStore.getState().setSpeakerCard(projectId, 'MARA', 'other-card');
    response.resolve([request]);
    await loading;

    expect(useCharacterStore.getState().reworkRequests).toEqual([request]);
  });

  it('clears stale segment IDs when the current refresh fails', async () => {
    const projectId = 'project-stale-refresh-failure';
    const old: StaleSegment = {
      segment_id: 'old-segment', index: 0, source: 'old', target: 'old', speaker: 'INES',
      modified_at: '2026-01-01T00:00:00Z',
    };
    vi.spyOn(characterApi, 'listStaleSegments').mockRejectedValue(new Error('refresh failed'));
    useCharacterStore.setState({
      activeProjectId: projectId, projectGeneration: 1, selectedCardId: 'refresh-card',
      staleSegments: [old],
    });

    await expect(useCharacterStore.getState().loadStaleSegments('refresh-card', projectId)).resolves.toBeNull();
    expect(useCharacterStore.getState().staleSegments).toEqual([]);
  });
});
