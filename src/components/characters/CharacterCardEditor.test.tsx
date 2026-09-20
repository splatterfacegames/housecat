import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyCardData, type CharacterCard, type CharacterCardRevision } from '../../types';
import { characterApi } from '../../lib/api';
import { useCharacterStore } from '../../stores/characterStore';
import { CharacterCardEditor } from './CharacterCardEditor';

vi.mock('../../lib/tauri', () => ({
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
}));

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
}

const original: CharacterCard = {
  id: 'editor-save',
  project_id: 'project',
  data: emptyCardData('Ines'),
  avatar_path: null,
  revision: 1,
  created_at: '2026-01-01T00:00:00Z',
  modified_at: '2026-01-01T00:00:00Z',
};

function EditorHarness() {
  const selectedCardId = useCharacterStore((state) => state.selectedCardId);
  const card = useCharacterStore((state) =>
    state.cards.find((value) => value.id === selectedCardId)
  ) ?? original;
  const projectId = useCharacterStore((state) => state.activeProjectId) ?? card.project_id;
  return <CharacterCardEditor card={card} projectId={projectId} />;
}

describe('CharacterCardEditor save lifecycle', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [original],
      speakers: [],
      revisions: [],
      staleSegments: [],
      reworkRequests: [],
      selectedCardId: original.id,
      activeProjectId: 'project',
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

  it('clears dirty state before deferred history refresh and preserves newer input', async () => {
    const saved: CharacterCard = {
      ...original,
      data: { ...original.data, description: 'first saved description' },
      revision: 2,
      modified_at: '2026-01-02T00:00:00Z',
    };
    const historyRefresh = deferred<CharacterCardRevision[]>();
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 0,
    });
    vi.spyOn(characterApi, 'listRevisions').mockReturnValue(historyRefresh.promise);

    render(<EditorHarness />);
    const description = screen.getAllByRole('textbox')[5]!;
    fireEvent.change(description, { target: { value: 'first saved description' } });
    fireEvent.change(screen.getByPlaceholderText('Softened her formality'), {
      target: { value: 'first note' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));

    await waitFor(() => expect(save).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(screen.getByText('Saved. No existing lines predate this revision.')).toBeTruthy()
    );
    expect((screen.getByText(/Revision 2/)).textContent).toContain('Revision 2');

    const note = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(note, { target: { value: 'new note after save' } });
    fireEvent.change(description, { target: { value: 'newer unsaved description' } });
    expect(note.value).toBe('new note after save');

    historyRefresh.resolve([{ ...saved, card_id: saved.id, note: 'first note' }]);
    await waitFor(() => expect(useCharacterStore.getState().revisions).toHaveLength(1));

    expect(note.value).toBe('new note after save');
    expect(screen.getByText('Saved. No existing lines predate this revision.')).toBeTruthy();
    expect(save).toHaveBeenCalledOnce();
  });

  it('does not let a pending save for a replaced card update the reused editor', async () => {
    const other: CharacterCard = {
      ...original,
      id: 'editor-other-card',
      project_id: 'project',
      data: emptyCardData('Mara'),
    };
    const saved = {
      ...original,
      revision: 2,
      data: { ...original.data, description: 'saved A' },
    };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    const refresh = vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    render(<EditorHarness />);
    const originalDescription = screen.getAllByRole('textbox')[5]!;
    fireEvent.change(originalDescription, { target: { value: 'pending A' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());

    useCharacterStore.setState({
      cards: [other],
      selectedCardId: other.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 1,
      error: null,
    });
    await waitFor(() => expect(screen.getByDisplayValue('Mara')).toBeTruthy());

    saveResponse.resolve({ card: saved, stale_segment_count: 0 });
    await waitFor(() => expect(refresh).toHaveBeenCalledOnce());
    await waitFor(() => expect(useCharacterStore.getState().isSaving).toBe(false));
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(screen.queryByText('Saved. No existing lines predate this revision.')).toBeNull();
    const otherDescription = screen.getAllByRole('textbox')[5]!;
    fireEvent.change(otherDescription, { target: { value: 'new B draft' } });
    const otherNote = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(otherNote, { target: { value: 'new B note' } });

    expect((otherDescription as HTMLTextAreaElement).value).toBe('new B draft');
    expect(otherNote.value).toBe('new B note');
    expect(save).toHaveBeenCalledOnce();
  });

  it('keeps save disabled through a same-project reload owned by the pending save', async () => {
    const saved = { ...original, revision: 2, data: { ...original.data, description: 'saved A' } };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const loadResponse = deferred<CharacterCard[]>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'list').mockReturnValue(loadResponse.promise);
    vi.spyOn(characterApi, 'listSpeakers').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    render(<EditorHarness />);
    fireEvent.change(screen.getAllByRole('textbox')[5]!, { target: { value: 'pending A' } });
    const saveButton = screen.getByRole('button', { name: 'Save card' });
    fireEvent.click(saveButton);
    await waitFor(() => expect(save).toHaveBeenCalledOnce());
    expect(saveButton).toHaveProperty('disabled', true);

    const loading = useCharacterStore.getState().loadCards('project');
    expect(saveButton).toHaveProperty('disabled', true);
    loadResponse.resolve([original]);
    await loading;
    expect(saveButton).toHaveProperty('disabled', true);

    fireEvent.click(saveButton);
    expect(save).toHaveBeenCalledOnce();

    saveResponse.resolve({ card: saved, stale_segment_count: 0 });
    await waitFor(() => expect(screen.getByText('Saved. No existing lines predate this revision.')).toBeTruthy());
    expect(save).toHaveBeenCalledOnce();
  });

  it('does not surface a replaced card save error in the reused editor', async () => {
    const other: CharacterCard = {
      ...original,
      id: 'editor-other-card-error',
      project_id: 'project',
      data: emptyCardData('Mara'),
    };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);

    render(<EditorHarness />);
    fireEvent.change(screen.getAllByRole('textbox')[5]!, { target: { value: 'pending A' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());

    useCharacterStore.setState({
      cards: [other],
      selectedCardId: other.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      error: null,
    });
    await waitFor(() => expect(screen.getByDisplayValue('Mara')).toBeTruthy());

    saveResponse.reject(new Error('save A failed'));
    await waitFor(() => expect(useCharacterStore.getState().isSaving).toBe(false));

    expect(useCharacterStore.getState().error).toBeNull();
    expect(screen.queryByText('save A failed')).toBeNull();
    expect(screen.queryByText('Saved. No existing lines predate this revision.')).toBeNull();
  });

  it('preserves newer input when a same-revision reload supplies a cloned card during save', async () => {
    const saved: CharacterCard = {
      ...original,
      revision: 2,
      data: { ...original.data, description: 'saved A' },
    };
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    render(<EditorHarness />);
    const description = screen.getAllByRole('textbox')[5]! as HTMLTextAreaElement;
    fireEvent.change(description, { target: { value: 'pending A' } });
    fireEvent.change(screen.getByPlaceholderText('Softened her formality'), {
      target: { value: 'pending note' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());

    fireEvent.change(description, { target: { value: 'newer unsaved description' } });
    const note = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(note, { target: { value: 'newer unsaved note' } });

    const clonedReload: CharacterCard = {
      ...original,
      data: { ...original.data },
    };
    useCharacterStore.setState({
      cards: [clonedReload],
      selectedCardId: clonedReload.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 0,
    });

    await waitFor(() => expect(description.value).toBe('newer unsaved description'));
    expect(note.value).toBe('newer unsaved note');
    expect(screen.getByText('Unsaved changes')).toBeTruthy();

    saveResponse.resolve({ card: saved, stale_segment_count: 0 });
    await waitFor(() => expect(save).toHaveBeenCalledOnce());
    expect(save).toHaveBeenCalledOnce();
  });

  it('keeps edits and shows inline failure when cloned reload precedes save failure', async () => {
    const saveResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi.spyOn(characterApi, 'save').mockReturnValue(saveResponse.promise);

    render(<EditorHarness />);
    const description = screen.getAllByRole('textbox')[5]! as HTMLTextAreaElement;
    fireEvent.change(description, { target: { value: 'pending A' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());

    fireEvent.change(description, { target: { value: 'edits kept after failure' } });
    const note = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(note, { target: { value: 'note kept after failure' } });

    const clonedReload: CharacterCard = {
      ...original,
      data: { ...original.data },
    };
    useCharacterStore.setState({
      cards: [clonedReload],
      selectedCardId: clonedReload.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 0,
    });

    await waitFor(() => expect(description.value).toBe('edits kept after failure'));
    expect(note.value).toBe('note kept after failure');

    saveResponse.reject(new Error('save A failed'));
    await waitFor(() =>
      expect(screen.getByText('Save failed. Your changes are still here.')).toBeTruthy()
    );
    expect(description.value).toBe('edits kept after failure');
    expect(note.value).toBe('note kept after failure');
    expect(screen.getByText('Unsaved changes')).toBeTruthy();
    expect(save).toHaveBeenCalledOnce();
  });

  it('keeps a linked-project save owner through another project revision and its own response', async () => {
    const sharedRevisionOne: CharacterCard = {
      ...original,
      id: 'shared-overlapping-save',
      project_id: 'project-a',
      data: { ...original.data, name: 'Shared card' },
    };
    const sharedRevisionTwo: CharacterCard = {
      ...sharedRevisionOne,
      revision: 2,
      data: { ...sharedRevisionOne.data, description: 'owner A revision' },
    };
    const sharedRevisionThree: CharacterCard = {
      ...sharedRevisionOne,
      revision: 3,
      data: { ...sharedRevisionOne.data, description: 'linked B revision' },
    };
    const bResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const aResponse = deferred<{ card: CharacterCard; stale_segment_count: number }>();
    const save = vi
      .spyOn(characterApi, 'save')
      .mockReturnValueOnce(bResponse.promise)
      .mockReturnValueOnce(aResponse.promise);
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    useCharacterStore.setState({
      cards: [sharedRevisionOne],
      selectedCardId: sharedRevisionOne.id,
      activeProjectId: 'project-b',
      projectGeneration: 1,
      requestGeneration: 0,
      error: null,
    });

    render(<EditorHarness />);
    const description = screen.getAllByRole('textbox')[5]! as HTMLTextAreaElement;
    fireEvent.change(description, { target: { value: 'B first draft' } });
    const note = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(note, { target: { value: 'B first note' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());

    fireEvent.change(description, { target: { value: 'B newer draft' } });
    fireEvent.change(note, { target: { value: 'B newer note' } });

    const savingA = useCharacterStore
      .getState()
      .saveCard(sharedRevisionOne.id, sharedRevisionTwo.data, null, undefined, 'project-a');
    await waitFor(() => expect(save).toHaveBeenCalledTimes(2));
    aResponse.resolve({ card: sharedRevisionTwo, stale_segment_count: 0 });
    await savingA;

    expect(description.value).toBe('B newer draft');
    expect(note.value).toBe('B newer note');
    expect(screen.queryByText(/Saved\./)).toBeNull();

    bResponse.resolve({ card: sharedRevisionThree, stale_segment_count: 0 });
    await waitFor(() => expect(useCharacterStore.getState().cards[0]?.revision).toBe(3));
    await waitFor(() => expect(description.value).toBe('B newer draft'));
    expect(note.value).toBe('B newer note');
    expect(screen.queryByText(/Saved\./)).toBeNull();
    expect(screen.getByText('Unsaved changes')).toBeTruthy();
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('resets editor input for a newer external revision when no save is pending', async () => {
    render(<EditorHarness />);
    const description = screen.getAllByRole('textbox')[5]! as HTMLTextAreaElement;
    fireEvent.change(description, { target: { value: 'local draft' } });
    const note = screen.getByPlaceholderText('Softened her formality') as HTMLInputElement;
    fireEvent.change(note, { target: { value: 'local note' } });

    const externalRevision: CharacterCard = {
      ...original,
      revision: 2,
      data: { ...original.data, description: 'external revision' },
    };
    useCharacterStore.setState({
      cards: [externalRevision],
      selectedCardId: externalRevision.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 0,
    });

    await waitFor(() => expect(description.value).toBe('external revision'));
    expect(note.value).toBe('');
    expect(screen.queryByText('Unsaved changes')).toBeNull();
  });

  // #16: queueing clears `pendingStaleCount`, which unmounts the prompt — the
  // confirmation must live outside the prompt's lifetime to be seen at all.
  it('keeps the queued-for-rework confirmation visible after the prompt unmounts', async () => {
    vi.spyOn(characterApi, 'listStaleSegments').mockResolvedValue([
      {
        segment_id: 'stale-1',
        index: 0,
        source: 'source one',
        target: 'target one',
        speaker: 'INES',
        modified_at: '2026-01-01T00:00:00Z',
      },
      {
        segment_id: 'stale-2',
        index: 1,
        source: 'source two',
        target: 'target two',
        speaker: 'INES',
        modified_at: '2026-01-01T00:00:00Z',
      },
    ]);
    const rework = vi.spyOn(characterApi, 'requestRework').mockResolvedValue(2);
    useCharacterStore.setState({ pendingStaleCount: 2, queuedReworkCount: null });

    render(<EditorHarness />);
    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() => expect(screen.getAllByRole('checkbox')).toHaveLength(2));
    fireEvent.click(screen.getByRole('button', { name: /Request rework for 2 lines/ }));

    await waitFor(() =>
      expect(screen.getByText(/Queued 2 lines for rework/)).toBeTruthy()
    );
    expect(screen.queryByRole('button', { name: 'Review affected lines' })).toBeNull();
    expect(rework).toHaveBeenCalledWith('editor-save', ['stale-1', 'stale-2'], undefined, 'project');
    expect(useCharacterStore.getState().queuedReworkCount).toBe(2);
    expect(useCharacterStore.getState().pendingStaleCount).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await waitFor(() =>
      expect(screen.queryByText(/Queued 2 lines for rework/)).toBeNull()
    );
  });
});

describe('CharacterCardEditor rework boundary', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [original],
      speakers: [],
      revisions: [],
      staleSegments: [],
      reworkRequests: [],
      selectedCardId: original.id,
      activeProjectId: 'project',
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

  it('never enqueues rework from a save, even when stale lines are reported', async () => {
    const saved: CharacterCard = { ...original, revision: 2 };
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: saved,
      stale_segment_count: 2,
    });
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    vi.spyOn(characterApi, 'listStaleSegments').mockResolvedValue([]);
    const requestRework = vi.spyOn(characterApi, 'requestRework').mockResolvedValue(2);

    render(<EditorHarness />);
    fireEvent.change(screen.getAllByRole('textbox')[5]!, {
      target: { value: 'a description worth saving' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));

    // The save completes and the opt-in prompt renders — still no rework call.
    await waitFor(() =>
      expect(screen.getByText(/2 lines use an older character-card revision/)).toBeTruthy()
    );
    expect(save).toHaveBeenCalledOnce();
    expect(requestRework).not.toHaveBeenCalled();
    expect(useCharacterStore.getState().reworkRequests).toEqual([]);

    // Even expanding the review list stays inert.
    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() => expect(characterApi.listStaleSegments).toHaveBeenCalled());
    expect(requestRework).not.toHaveBeenCalled();
  });
});

describe('CharacterCardEditor export gating', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      pendingStaleCount: null,
      queuedReworkCount: null,
      revisions: [],
      error: null,
    });
  });

  afterEach(cleanup);

  function pngExportButton() {
    return screen.getByRole('button', { name: 'Export PNG' }) as HTMLButtonElement;
  }

  it('disables PNG export when the card has no avatar', () => {
    render(<CharacterCardEditor card={original} projectId="project" />);
    expect(pngExportButton().disabled).toBe(true);
    expect(pngExportButton().title).toBe('A PNG card needs an avatar image');
  });

  it('disables PNG export when the avatar is not a PNG', () => {
    render(
      <CharacterCardEditor
        card={{ ...original, avatar_path: '/tmp/portrait.jpg' }}
        projectId="project"
      />
    );
    expect(pngExportButton().disabled).toBe(true);
    expect(pngExportButton().title).toBe('PNG export requires a PNG avatar');
  });

  it('enables PNG export with a PNG avatar', () => {
    render(
      <CharacterCardEditor
        card={{ ...original, avatar_path: '/tmp/portrait.png' }}
        projectId="project"
      />
    );
    expect(pngExportButton().disabled).toBe(false);
  });
});

describe('CharacterCardEditor lorebook', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [original],
      selectedCardId: original.id,
      activeProjectId: 'project',
      pendingStaleCount: null,
      queuedReworkCount: null,
      revisions: [],
      error: null,
    });
  });

  afterEach(cleanup);

  const book = {
    entries: [
      { keys: ['tavern', 'inn'], content: 'The tavern keeper waters the ale.', insertion_order: 4, enabled: true },
      { keys: ['dock'], content: 'Smugglers land at midnight.', insertion_order: 7, enabled: false },
    ],
  };

  it('shows the book entries read-only while the editor stays editable elsewhere', async () => {
    const withBook: CharacterCard = {
      ...original,
      data: { ...original.data, character_book: book },
    };
    render(<CharacterCardEditor card={withBook} projectId="project" />);

    expect(screen.getByText('Lorebook (2)')).toBeTruthy();
    const summary = screen.getByText('tavern, inn', { exact: false });
    expect(summary.closest('summary')?.title).toBe('Insertion order: 4');
    expect(screen.getByText('dock', { exact: false }).textContent).toContain('(disabled)');
    expect(screen.getByText('The tavern keeper waters the ale.')).toBeTruthy();
    // Read-only surface: no editable field inside the lorebook.
    const lorebookField = screen.getByText('Lorebook (2)').parentElement!;
    expect(lorebookField.querySelector('input, textarea')).toBeNull();
  });

  it('carries character_book through a save unchanged', async () => {
    const withBook: CharacterCard = {
      ...original,
      data: { ...original.data, character_book: book },
    };
    const save = vi.spyOn(characterApi, 'save').mockResolvedValue({
      card: { ...withBook, revision: 2 },
      stale_segment_count: 0,
    });
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);

    render(<CharacterCardEditor card={withBook} projectId="project" />);
    fireEvent.change(screen.getAllByRole('textbox')[5]!, {
      target: { value: 'edited description' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save card' }));

    await waitFor(() => expect(save).toHaveBeenCalledOnce());
    expect(save.mock.calls[0]?.[1].character_book).toEqual(book);
  });
});
