import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  emptyCardData,
  type CharacterCard,
  type CharacterCardRevision,
} from '../../types';
import { characterApi } from '../../lib/api';
import {
  resetCharacterStoreConcurrencyState,
  useCharacterStore,
} from '../../stores/characterStore';
import { RevisionHistoryPanel } from './RevisionHistoryPanel';

const card: CharacterCard = {
  id: 'card-ines',
  project_id: 'project',
  data: {
    ...emptyCardData('Ines'),
    description: 'current description',
    personality: 'dry wit',
  },
  avatar_path: null,
  revision: 3,
  created_at: '2026-01-03T00:00:00Z',
  modified_at: '2026-01-03T00:00:00Z',
};

const revision = (
  n: number,
  data: Partial<CharacterCard['data']> = {},
  note: string | null = null
): CharacterCardRevision => ({
  card_id: card.id,
  revision: n,
  data: { ...card.data, ...data },
  note,
  created_at: `2026-01-0${n}T00:00:00Z`,
});

describe('RevisionHistoryPanel', () => {
  beforeEach(() => {
    resetCharacterStoreConcurrencyState();
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [card],
      revisions: [],
      selectedCardId: card.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 0,
      isSaving: false,
      error: null,
    });
  });

  afterEach(cleanup);

  it('lists revisions and marks the current one', () => {
    render(
      <RevisionHistoryPanel
        card={card}
        revisions={[revision(3), revision(2), revision(1)]}
        projectId="project"
      />
    );

    expect(screen.getByText(/Revision 3/).textContent).toContain('(current)');
    expect(screen.getByText(/Revision 2/)).toBeTruthy();
    expect(screen.getByText(/Revision 1/)).toBeTruthy();
  });

  it('shows the empty state when there is no history', () => {
    render(<RevisionHistoryPanel card={card} revisions={[]} projectId="project" />);
    expect(screen.getByText('No revisions recorded yet.')).toBeTruthy();
  });

  // #16: a revision row must expose the snapshot content, not just a timestamp.
  it('expands a snapshot to field content and marks only fields that differ', async () => {
    const older = revision(2, { description: 'older description', personality: 'dry wit' });
    render(
      <RevisionHistoryPanel card={card} revisions={[revision(3), older]} projectId="project" />
    );

    const summaries = screen.getAllByText('View snapshot');
    fireEvent.click(summaries[1]!);

    await waitFor(() => expect(screen.getByText('older description')).toBeTruthy());
    const badges = screen.getAllByText('differs from current');
    expect(badges).toHaveLength(1);
    expect(screen.getByText('Currently: current description')).toBeTruthy();
    expect(screen.getByText(/differs in 1 field/)).toBeTruthy();
  });

  it('restores an older snapshot through saveCard as a new revision', async () => {
    const older = revision(2, { description: 'older description' });
    const saved: CharacterCard = { ...card, revision: 4, data: { ...older.data } };
    const save = vi
      .spyOn(characterApi, 'save')
      .mockResolvedValue({ card: saved, stale_segment_count: 0 });
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);

    render(
      <RevisionHistoryPanel card={card} revisions={[revision(3), older]} projectId="project" />
    );
    fireEvent.click(screen.getByRole('button', { name: 'Restore revision 2' }));

    await waitFor(() =>
      expect(save).toHaveBeenCalledWith(
        card.id,
        older.data,
        null,
        'Restored revision 2',
        'project'
      )
    );
    await waitFor(() =>
      expect(useCharacterStore.getState().cards[0]?.revision).toBe(4)
    );
    expect(confirm).toHaveBeenCalled();
  });

  it('offers no restore for the current revision and honours a declined confirm', async () => {
    const save = vi.spyOn(characterApi, 'save');
    vi.spyOn(characterApi, 'listRevisions').mockResolvedValue([]);
    vi.spyOn(window, 'confirm').mockReturnValue(false);

    render(
      <RevisionHistoryPanel
        card={card}
        revisions={[revision(3), revision(2)]}
        projectId="project"
      />
    );

    expect(screen.queryByRole('button', { name: 'Restore revision 3' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Restore revision 2' }));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(save).not.toHaveBeenCalled();
  });
});
