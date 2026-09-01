import { describe, expect, it, vi, beforeEach } from 'vitest';
import { useCharacterStore } from './characterStore';
import { characterApi } from '../lib/api';
import { emptyCardData, type CharacterCard, type CharacterCardRevision } from '../types';

const card = (id: string): CharacterCard => ({
  id, project_id: 'project', data: emptyCardData(id), avatar_path: null,
  revision: 1, created_at: '2026-01-01T00:00:00Z', modified_at: '2026-01-01T00:00:00Z',
});

describe('characterStore import safety', () => {
  beforeEach(() => {
    useCharacterStore.setState({ revisions: [], staleSegments: [], pendingStaleCount: null });
    vi.restoreAllMocks();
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
});
