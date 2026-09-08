import { useProjectStore } from './projectStore';
import { beforeEach, expect, it, vi } from 'vitest';
import { useVoiceStore } from './voiceStore';
import { voiceApi } from '../lib/voiceApi';
import type { Character, CharacterPhase } from '../types/voice';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
}
const character = (id: string) => ({ id, key: id, name: id } as Character);
const phase = { id: 'phase', character_id: 'existing', key: 'p1', name: 'Act 1', phase_index: 0 } as CharacterPhase;

beforeEach(() => {
  vi.restoreAllMocks();
  useVoiceStore.setState({ projectId: 'project', projectGeneration: 1,
    createdCharactersById: {}, createdPhasesByCharacter: {}, characters: [], charactersById: {}, phasesById: {}, phasesByCharacter: {},
    libraryMutationGeneration: 0, libraryLoadGeneration: 0,
    phaseLoadGenerationByCharacter: {}, isLoading: false, isCreatingCharacter: false,
    error: null, failedCharacterLinksByProject: {} });
  vi.spyOn(voiceApi, 'createCharacter').mockResolvedValue(character('new'));
  vi.spyOn(voiceApi, 'linkCharacterToProject').mockResolvedValue(undefined);
  vi.spyOn(voiceApi, 'listPhases').mockResolvedValue([]);
});

it('keeps existing linked characters when creating during the initial load', async () => {
  const initial = deferred<Character[]>();
  vi.spyOn(voiceApi, 'listCharactersForProject').mockReturnValueOnce(initial.promise)
    .mockResolvedValue([character('existing'), character('new')]);
  const loading = useVoiceStore.getState().loadCharacters();
  await useVoiceStore.getState().createCharacter('new', 'new');
  initial.resolve([character('existing')]);
  await loading;
  await Promise.resolve();
  expect(useVoiceStore.getState().characters.map((c) => c.id).sort()).toEqual(['existing', 'new']);
});

it('publishes a created phase even if an unrelated character is created during phase refresh', async () => {
  useVoiceStore.setState({ characters: [character('existing')], charactersById: { existing: character('existing') } });
  vi.spyOn(voiceApi, 'createPhase').mockResolvedValue(phase);
  const refreshed = deferred<CharacterPhase[]>();
  const list = vi.spyOn(voiceApi, 'listPhases').mockReturnValueOnce(refreshed.promise);
  const creatingPhase = useVoiceStore.getState().createPhase('existing', 'p1', 'Act 1');
  await vi.waitFor(() => expect(list).toHaveBeenCalled());
  await useVoiceStore.getState().createCharacter('new', 'new');
  refreshed.resolve([phase]);
  await creatingPhase;
  expect(useVoiceStore.getState().phasesByCharacter.existing).toEqual([phase]);
});

it('keeps the committed phase visible when its refresh fails', async () => {
  useVoiceStore.setState({ characters: [character('existing')], charactersById: { existing: character('existing') } });
  vi.spyOn(voiceApi, 'createPhase').mockResolvedValue(phase);
  vi.spyOn(voiceApi, 'listPhases').mockRejectedValue(new Error('offline read'));
  await expect(useVoiceStore.getState().createPhase('existing', 'p1', 'Act 1')).resolves.toEqual(phase);
  expect(useVoiceStore.getState().phasesByCharacter.existing).toEqual([phase]);
  expect(useVoiceStore.getState().error).toContain('offline read');
});

it('rejects stale publication when the actual project session changes outside the voice view', async () => {
  let session = 1;
  vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
  const initial = deferred<Character[]>();
  vi.spyOn(voiceApi, 'listCharactersForProject').mockReturnValue(initial.promise);
  const loading = useVoiceStore.getState().loadCharacters();
  session = 3; // A -> B -> A while the voice view is not mounted.
  initial.resolve([character('stale')]);
  await loading;
  expect(useVoiceStore.getState().characters).toEqual([]);
});

it('resets local overlays on reopening the same project in a new actual session', () => {
  let session = 1;
  vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
  useVoiceStore.getState().setProjectId('project', false);
  useVoiceStore.setState({ createdCharactersById: { old: character('old') } });
  const previousGeneration = useVoiceStore.getState().projectGeneration;
  session = 2;
  useVoiceStore.getState().setProjectId('project', false);
  expect(useVoiceStore.getState().createdCharactersById).toEqual({});
  expect(useVoiceStore.getState().projectGeneration).toBe(previousGeneration + 1);
});
