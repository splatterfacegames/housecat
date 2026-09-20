import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  emptyCardData,
  type CharacterCard,
  type ReworkRequest,
  type ReworkStatus,
} from '../../types';
import { characterApi } from '../../lib/api';
import {
  resetCharacterStoreConcurrencyState,
  useCharacterStore,
} from '../../stores/characterStore';
import { ReworkQueuePanel } from './ReworkQueuePanel';

const card: CharacterCard = {
  id: 'card-ines',
  project_id: 'project',
  data: emptyCardData('Ines'),
  avatar_path: null,
  revision: 2,
  created_at: '2026-01-01T00:00:00Z',
  modified_at: '2026-01-01T00:00:00Z',
};

// Segment ids render truncated to 8 chars, so fixtures differ up front.
const request = (id: string, status: ReworkStatus): ReworkRequest => ({
  id,
  project_id: 'project',
  segment_id: `seg-${id}`,
  card_id: card.id,
  card_revision: 1,
  status,
  assignee: 'unassigned',
  note: null,
  created_at: '2026-01-01T00:00:00Z',
  resolved_at: null,
});

/** Mirrors the backend: returns only rows matching the requested status. */
function mockListReworks(rows: ReworkRequest[]) {
  return vi
    .spyOn(characterApi, 'listReworkRequests')
    .mockImplementation((_projectId, status) =>
      Promise.resolve(rows.filter((row) => !status || row.status === status))
    );
}

describe('ReworkQueuePanel', () => {
  beforeEach(() => {
    resetCharacterStoreConcurrencyState();
    vi.restoreAllMocks();
    useCharacterStore.setState({
      cards: [card],
      reworkRequests: [],
      selectedCardId: card.id,
      activeProjectId: 'project',
      projectGeneration: 1,
      requestGeneration: 0,
      pendingStaleCount: null,
      queuedReworkCount: null,
      error: null,
    });
  });

  afterEach(cleanup);

  // #16: a row whose status changed to "in progress" must leave the Pending
  // list immediately — not only after re-selecting the filter.
  it('drops a row from the Pending list when its status changes', async () => {
    const rows = [request('one', 'pending'), request('two', 'pending')];
    const list = mockListReworks(rows);
    const update = vi.spyOn(characterApi, 'updateReworkRequest').mockResolvedValue(undefined);

    render(<ReworkQueuePanel projectId="project" />);
    await waitFor(() => expect(screen.getAllByText(/Segment seg-/)).toHaveLength(2));

    // Each row has an assignee select then a status select; ascend to the row
    // element that contains them.
    let firstRow = screen.getByText(/Segment seg-one/) as HTMLElement;
    while (firstRow.querySelector('select') === null) {
      firstRow = firstRow.parentElement as HTMLElement;
    }
    const selects = firstRow.querySelectorAll('select');
    fireEvent.change(selects[1]!, { target: { value: 'in_progress' } });

    await waitFor(() =>
      expect(update).toHaveBeenCalledWith('one', { status: 'in_progress' })
    );
    await waitFor(() =>
      expect(screen.queryByText(/Segment seg-one/)).toBeNull()
    );
    expect(screen.getByText(/Segment seg-two/)).toBeTruthy();
    // The list is re-fetched under the active filter after the mutation.
    await waitFor(() =>
      expect(list).toHaveBeenLastCalledWith(
        'project',
        'pending',
        expect.objectContaining({ notification: 'silent' })
      )
    );
  });

  it('keeps a row visible under the matching filter after its status changes', async () => {
    const rows = [request('one', 'in_progress'), request('two', 'pending')];
    mockListReworks(rows);
    vi.spyOn(characterApi, 'updateReworkRequest').mockResolvedValue(undefined);

    render(<ReworkQueuePanel projectId="project" />);
    fireEvent.click(screen.getByRole('button', { name: 'In progress' }));
    await waitFor(() => expect(screen.getByText(/Segment seg-one/)).toBeTruthy());
    expect(screen.queryByText(/Segment seg-two/)).toBeNull();
  });
});
