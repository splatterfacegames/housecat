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
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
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
  const card = useCharacterStore((state) =>
    state.cards.find((value) => value.id === original.id)
  ) ?? original;
  return <CharacterCardEditor card={card} projectId="project" />;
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
      deletedCardIds: [],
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
});
