import { beforeEach, describe, expect, it, vi } from 'vitest';

import { voiceApi } from '../lib/voiceApi';
import type { Character, CharacterPhase } from '../types/voice';
import { useVoiceStore } from './voiceStore';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
}

const character = (id = 'miyako'): Character => ({
  id,
  key: `series/${id}`,
  name: id === 'miyako' ? 'Miyako' : id,
  series: null,
  description: null,
  is_placeholder: false,
  default_phase_id: null,
  notes: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
});

const phase = (characterId = 'miyako'): CharacterPhase => ({
  id: 'phase-1',
  character_id: characterId,
  key: 'p1',
  phase_index: 0,
  name: 'Act 1',
  description: null,
  card_format: null,
  card_json: null,
  voice_spec: null,
  example_segment_ids: [],
  legacy_file_id: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
});

function resetStore() {
  useVoiceStore.setState({
    projectId: null,
    projectGeneration: 0,
    characters: [],
    charactersById: {},
    phasesById: {},
    phasesByCharacter: {},
    boundaries: [],
    boundaryIndex: {},
    unattributed: [],
    isLoading: false,
    isMarking: false,
    isCreatingCharacter: false,
    error: null,
    failedCharacterLink: null,
  });
}

describe('voiceStore project ownership', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetStore();
    vi.spyOn(voiceApi, 'listCharactersForProject').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listPhaseBoundaries').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listUnattributedSpeakers').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listPhases').mockResolvedValue([]);
  });

  it('links a created character to the action project, never the project selected after an A -> B -> A switch', async () => {
    const created = deferred<Character>();
    const link = deferred<void>();
    vi.spyOn(voiceApi, 'createCharacter').mockReturnValue(created.promise);
    const linkCharacter = vi.spyOn(voiceApi, 'linkCharacterToProject').mockReturnValue(link.promise);
    useVoiceStore.setState({ projectId: 'project-a', projectGeneration: 1 });

    const creating = useVoiceStore.getState().createCharacter('series/miyako', 'Miyako');
    useVoiceStore.getState().setProjectId('project-b');
    useVoiceStore.getState().setProjectId('project-a');
    created.resolve(character());

    await vi.waitFor(() => expect(linkCharacter).toHaveBeenCalledWith('project-a', 'miyako', null));
    link.resolve();
    await creating;

    expect(useVoiceStore.getState().projectId).toBe('project-a');
    expect(useVoiceStore.getState().characters).toEqual([]);
  });

  it('does not publish a linked-character load that resolves after A -> B -> A', async () => {
    const loaded = deferred<Character[]>();
    vi.spyOn(voiceApi, 'listCharactersForProject').mockReturnValueOnce(loaded.promise).mockResolvedValue([]);
    useVoiceStore.setState({ projectId: 'project-a', projectGeneration: 1 });

    const loading = useVoiceStore.getState().loadCharacters();
    useVoiceStore.getState().setProjectId('project-b');
    useVoiceStore.getState().setProjectId('project-a');
    loaded.resolve([character()]);
    await loading;

    expect(useVoiceStore.getState().characters).toEqual([]);
    expect(useVoiceStore.getState().projectGeneration).toBe(3);
  });

  it('does not publish a phase load that resolves after A -> B -> A', async () => {
    const loaded = deferred<CharacterPhase[]>();
    vi.spyOn(voiceApi, 'listPhases').mockReturnValueOnce(loaded.promise).mockResolvedValue([]);
    useVoiceStore.setState({
      projectId: 'project-a',
      projectGeneration: 1,
      characters: [character()],
      charactersById: { miyako: character() },
    });

    const loading = useVoiceStore.getState().loadPhases('miyako');
    useVoiceStore.getState().setProjectId('project-b');
    useVoiceStore.getState().setProjectId('project-a');
    loaded.resolve([phase()]);
    await loading;

    expect(useVoiceStore.getState().phasesByCharacter).toEqual({});
  });

  it('retries a failed project link without creating a duplicate library character', async () => {
    vi.spyOn(voiceApi, 'createCharacter').mockResolvedValue(character());
    const link = vi.spyOn(voiceApi, 'linkCharacterToProject')
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(undefined);
    useVoiceStore.setState({ projectId: 'project-a', projectGeneration: 1 });

    await expect(useVoiceStore.getState().createCharacter('series/miyako', 'Miyako')).rejects.toThrow('offline');
    expect(useVoiceStore.getState().failedCharacterLink?.character.id).toBe('miyako');

    await useVoiceStore.getState().retryFailedCharacterLink();

    expect(voiceApi.createCharacter).toHaveBeenCalledTimes(1);
    expect(link).toHaveBeenNthCalledWith(2, 'project-a', 'miyako', null);
    expect(useVoiceStore.getState().characters.map((item) => item.id)).toEqual(['miyako']);
    expect(useVoiceStore.getState().failedCharacterLink).toBeNull();
  });
});
