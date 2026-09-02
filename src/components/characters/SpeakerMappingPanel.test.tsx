import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { characterApi } from '../../lib/api';
import { useCharacterStore } from '../../stores/characterStore';
import { emptyCardData, type CharacterCard, type SpeakerMapping } from '../../types';
import { SpeakerMappingPanel } from './SpeakerMappingPanel';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
}

const created: CharacterCard = {
  id: 'created-for-ines',
  project_id: 'project-a',
  data: emptyCardData('INES'),
  avatar_path: null,
  revision: 1,
  created_at: '2026-01-01T00:00:00Z',
  modified_at: '2026-01-01T00:00:00Z',
};

const speaker: SpeakerMapping = {
  project_id: 'project-a', speaker: 'INES', card_id: null, segment_count: 1,
};

describe('SpeakerMappingPanel project-switch continuation', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [],
      speakers: [speaker],
      revisions: [],
      staleSegments: [],
      reworkRequests: [],
      selectedCardId: null,
      activeProjectId: 'project-a',
      projectGeneration: 1,
      requestGeneration: 0,
      deletionBarriers: {},
      pendingStaleCount: null,
      queuedReworkCount: null,
      isLoading: false,
      isSaving: false,
      error: null,
    });
  });

  afterEach(cleanup);

  it('does not reload project A after create continuation observes active project B', async () => {
    const createResponse = deferred<CharacterCard>();
    const setSpeakerResponse = deferred<void>();
    const list = vi.spyOn(characterApi, 'list').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'create').mockReturnValue(createResponse.promise);
    vi.spyOn(characterApi, 'setSpeakerCard').mockReturnValue(setSpeakerResponse.promise);

    render(<SpeakerMappingPanel projectId="project-a" />);
    fireEvent.click(screen.getByRole('button', { name: 'Create card' }));
    await waitFor(() => expect(characterApi.create).toHaveBeenCalledOnce());

    act(() => {
      useCharacterStore.setState({
        activeProjectId: 'project-b',
        projectGeneration: 2,
        cards: [],
        speakers: [],
      });
    });
    createResponse.resolve(created);
    await waitFor(() => expect(characterApi.setSpeakerCard).toHaveBeenCalledWith(
      'project-a', 'INES', created.id
    ));
    setSpeakerResponse.resolve();

    await waitFor(() => expect(useCharacterStore.getState().activeProjectId).toBe('project-b'));
    expect(list).not.toHaveBeenCalled();
    expect(useCharacterStore.getState().cards).toEqual([]);
  });
});
