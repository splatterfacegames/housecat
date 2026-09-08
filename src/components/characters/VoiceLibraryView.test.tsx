import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { voiceApi } from '../../lib/voiceApi';
import { useVoiceStore } from '../../stores/voiceStore';
import type { Character, CharacterPhase } from '../../types/voice';
import { VoiceLibraryView } from './VoiceLibraryView';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((promiseResolve) => { resolve = promiseResolve; });
  return { promise, resolve };
}

const character: Character = {
  id: 'miyako', key: 'series/miyako', name: 'Miyako', series: null, description: null,
  is_placeholder: false, default_phase_id: null, notes: null,
  created_at: '2026-01-01T00:00:00Z', updated_at: '2026-01-01T00:00:00Z',
};

const phase: CharacterPhase = {
  id: 'p1', character_id: 'miyako', key: 'p1-shy', phase_index: 0, name: 'Act 1',
  description: null, card_format: null, card_json: null, voice_spec: null,
  example_segment_ids: [], legacy_file_id: null,
  created_at: '2026-01-01T00:00:00Z', updated_at: '2026-01-01T00:00:00Z',
};

function resetStore() {
  useVoiceStore.setState({
    projectId: null, projectGeneration: 0, characters: [], charactersById: {}, phasesById: {},
    phasesByCharacter: {}, libraryMutationGeneration: 0, libraryLoadGeneration: 0,
    phaseLoadGenerationByCharacter: {}, boundaries: [], boundaryIndex: {}, unattributed: [], isLoading: false,
    isMarking: false, isCreatingCharacter: false, error: null, failedCharacterLinksByProject: {},
  });
}

describe('VoiceLibraryView', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetStore();
    vi.spyOn(voiceApi, 'listCharactersForProject').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listPhaseBoundaries').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listUnattributedSpeakers').mockResolvedValue([]);
    vi.spyOn(voiceApi, 'listPhases').mockResolvedValue([]);
  });

  afterEach(cleanup);

  it('creates a linked narrative character and then a phase without a payload card selection', async () => {
    vi.spyOn(voiceApi, 'createCharacter').mockResolvedValue(character);
    const link = vi.spyOn(voiceApi, 'linkCharacterToProject').mockResolvedValue(undefined);
    vi.spyOn(voiceApi, 'createPhase').mockResolvedValue(phase);
    vi.spyOn(voiceApi, 'listPhases').mockResolvedValue([phase]);

    render(<VoiceLibraryView projectId="project-a" />);
    fireEvent.change(screen.getByLabelText('Character key'), { target: { value: 'series/miyako' } });
    fireEvent.change(screen.getByLabelText('Character name'), { target: { value: 'Miyako' } });
    fireEvent.click(screen.getByRole('button', { name: 'New narrative character' }));

    await waitFor(() => expect(link).toHaveBeenCalledWith('project-a', 'miyako', null));
    await waitFor(() => expect(screen.getByText('series/miyako')).toBeTruthy());

    fireEvent.change(screen.getByLabelText('Phase key'), { target: { value: 'p1-shy' } });
    fireEvent.change(screen.getByLabelText('Phase name'), { target: { value: 'Act 1' } });
    fireEvent.click(screen.getByRole('button', { name: 'New phase' }));

    await waitFor(() => expect(voiceApi.createPhase).toHaveBeenCalledWith('miyako', 'p1-shy', 'Act 1', null));
    expect(screen.getByText(/Act 1/)).toBeTruthy();
  });

  it('requires a key and name before creating a narrative character', () => {
    render(<VoiceLibraryView projectId="project-a" />);

    expect((screen.getByRole('button', { name: 'New narrative character' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByLabelText('Phase key')).toBeNull();
  });

  it('loads the Narrative voices view once using only the restored character and phase routes', async () => {
    const listCharacters = vi.spyOn(voiceApi, 'listCharactersForProject').mockResolvedValue([]);
    const boundaries = vi.spyOn(voiceApi, 'listPhaseBoundaries').mockResolvedValue([]);
    const unattributed = vi.spyOn(voiceApi, 'listUnattributedSpeakers').mockResolvedValue([]);

    render(<VoiceLibraryView projectId="project-a" />);

    await waitFor(() => expect(listCharacters).toHaveBeenCalledOnce());
    expect(boundaries).not.toHaveBeenCalled();
    expect(unattributed).not.toHaveBeenCalled();
  });

  it('keeps a current native library-load failure visible', async () => {
    vi.spyOn(voiceApi, 'listCharactersForProject').mockRejectedValue(new Error('library unavailable'));
    render(<VoiceLibraryView projectId="project-a" />);

    expect((await screen.findByRole('alert')).textContent).toContain('library unavailable');
  });

  it('keeps a current native create failure visible after the form handles its rejection', async () => {
    vi.spyOn(voiceApi, 'createCharacter').mockRejectedValue(new Error('database unavailable'));
    render(<VoiceLibraryView projectId="project-a" />);
    fireEvent.change(screen.getByLabelText('Character key'), { target: { value: 'series/miyako' } });
    fireEvent.change(screen.getByLabelText('Character name'), { target: { value: 'Miyako' } });
    fireEvent.click(screen.getByRole('button', { name: 'New narrative character' }));

    expect((await screen.findByRole('alert')).textContent).toContain('Could not create narrative character: database unavailable');
  });

  it('keeps a current native phase failure visible after the form handles its rejection', async () => {
    vi.spyOn(voiceApi, 'listCharactersForProject').mockResolvedValue([character]);
    vi.spyOn(voiceApi, 'createPhase').mockRejectedValue(new Error('phase service unavailable'));
    render(<VoiceLibraryView projectId="project-a" />);
    await waitFor(() => expect(screen.getByRole('button', { name: /Miyako/ })).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: /Miyako/ }));
    fireEvent.change(screen.getByLabelText('Phase key'), { target: { value: 'p1-shy' } });
    fireEvent.change(screen.getByLabelText('Phase name'), { target: { value: 'Act 1' } });
    fireEvent.click(screen.getByRole('button', { name: 'New phase' }));

    expect((await screen.findByRole('alert')).textContent).toContain('Could not create narrative phase: phase service unavailable');
  });

  it('disables duplicate character creation while the first request is pending', async () => {
    const created = deferred<Character>();
    const create = vi.spyOn(voiceApi, 'createCharacter').mockReturnValue(created.promise);
    vi.spyOn(voiceApi, 'linkCharacterToProject').mockResolvedValue(undefined);
    render(<VoiceLibraryView projectId="project-a" />);
    fireEvent.change(screen.getByLabelText('Character key'), { target: { value: 'series/miyako' } });
    fireEvent.change(screen.getByLabelText('Character name'), { target: { value: 'Miyako' } });

    const submit = screen.getByRole('button', { name: 'New narrative character' });
    fireEvent.click(submit);
    fireEvent.click(submit);
    await waitFor(() => expect(create).toHaveBeenCalledOnce());
    expect((submit as HTMLButtonElement).disabled).toBe(true);

    await act(async () => { created.resolve(character); });
  });

  it('does not clear character fields or select a result that resolves after A -> B -> A', async () => {
    const created = deferred<Character>();
    vi.spyOn(voiceApi, 'createCharacter').mockReturnValue(created.promise);
    const link = vi.spyOn(voiceApi, 'linkCharacterToProject').mockResolvedValue(undefined);
    const { rerender } = render(<VoiceLibraryView projectId="project-a" />);
    fireEvent.change(screen.getByLabelText('Character key'), { target: { value: 'series/miyako' } });
    fireEvent.change(screen.getByLabelText('Character name'), { target: { value: 'Miyako' } });
    fireEvent.click(screen.getByRole('button', { name: 'New narrative character' }));

    rerender(<VoiceLibraryView projectId="project-b" />);
    await waitFor(() => expect(useVoiceStore.getState().projectId).toBe('project-b'));
    rerender(<VoiceLibraryView projectId="project-a" />);
    await waitFor(() => expect(useVoiceStore.getState().projectGeneration).toBe(3));
    await act(async () => { created.resolve(character); });

    await waitFor(() => expect(link).toHaveBeenCalledWith('project-a', 'miyako', null));
    expect((screen.getByLabelText('Character key') as HTMLInputElement).value).toBe('series/miyako');
    expect((screen.getByLabelText('Character name') as HTMLInputElement).value).toBe('Miyako');
    expect(screen.queryByText('series/miyako')).toBeNull();
  });

  it('does not clear a phase draft when its request resolves after A -> B -> A', async () => {
    vi.spyOn(voiceApi, 'listCharactersForProject').mockImplementation(async (projectId) =>
      projectId === 'project-a' ? [character] : []
    );
    const created = deferred<CharacterPhase>();
    vi.spyOn(voiceApi, 'createPhase').mockReturnValue(created.promise);
    vi.spyOn(voiceApi, 'listPhases').mockResolvedValue([phase]);
    const { rerender } = render(<VoiceLibraryView projectId="project-a" />);
    await waitFor(() => expect(screen.getByRole('button', { name: /Miyako/ })).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: /Miyako/ }));
    fireEvent.change(screen.getByLabelText('Phase key'), { target: { value: 'p1-shy' } });
    fireEvent.change(screen.getByLabelText('Phase name'), { target: { value: 'Act 1' } });
    fireEvent.click(screen.getByRole('button', { name: 'New phase' }));

    rerender(<VoiceLibraryView projectId="project-b" />);
    await waitFor(() => expect(useVoiceStore.getState().projectId).toBe('project-b'));
    rerender(<VoiceLibraryView projectId="project-a" />);
    await waitFor(() => expect(useVoiceStore.getState().projectGeneration).toBe(3));
    await act(async () => { created.resolve(phase); });
    await waitFor(() => expect(voiceApi.createPhase).toHaveBeenCalledOnce());
    await waitFor(() => expect(screen.getByRole('button', { name: /Miyako/ })).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: /Miyako/ }));

    expect((screen.getByLabelText('Phase key') as HTMLInputElement).value).toBe('p1-shy');
    expect((screen.getByLabelText('Phase name') as HTMLInputElement).value).toBe('Act 1');
  });

  it('offers a retry after linking succeeds only in the library and never creates another character', async () => {
    const create = vi.spyOn(voiceApi, 'createCharacter').mockResolvedValue(character);
    const link = vi.spyOn(voiceApi, 'linkCharacterToProject')
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(undefined);
    render(<VoiceLibraryView projectId="project-a" />);
    fireEvent.change(screen.getByLabelText('Character key'), { target: { value: 'series/miyako' } });
    fireEvent.change(screen.getByLabelText('Character name'), { target: { value: 'Miyako' } });
    fireEvent.click(screen.getByRole('button', { name: 'New narrative character' }));

    await waitFor(() => expect(screen.getByRole('button', { name: 'Retry link' })).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Retry link' }));

    await waitFor(() => expect(link).toHaveBeenCalledTimes(2));
    expect(create).toHaveBeenCalledOnce();
    expect(screen.getByText('series/miyako')).toBeTruthy();
  });
});
