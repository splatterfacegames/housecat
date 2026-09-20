import { beforeEach, describe, expect, it, vi } from 'vitest';
import { characterCardApi } from '../lib/characterCardApi';
import { useCharacterCardStore } from './characterCardStore';
import type {
  CharacterCard,
  CharacterCardGroup,
  VoiceProfile,
} from '../types/characterCard';

const voiceProfile: VoiceProfile = {
  formality: 'neutral',
  speechPatterns: '',
  pronouns: 'they/them',
  sentenceEndings: '',
  notes: '',
};

const makeGroup = (overrides: Partial<CharacterCardGroup> = {}): CharacterCardGroup => ({
  id: 'g1',
  name: 'Main',
  description: '',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  ...overrides,
});

const makeCard = (overrides: Partial<CharacterCard> = {}): CharacterCard => ({
  id: 'c1',
  groupId: 'g1',
  name: 'Hero',
  voiceProfile,
  vocabularyNotes: '',
  exampleSegmentIds: [],
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  ...overrides,
});

const resetState = () =>
  useCharacterCardStore.setState({
    projectId: null,
    groups: [],
    cards: [],
    selectedGroupId: null,
    selectedCard: null,
    isLoading: false,
    error: null,
    editorOpen: false,
    editingCard: null,
  });

describe('character card store', () => {
  beforeEach(() => {
    resetState();
    vi.restoreAllMocks();
  });

  it('setProjectId resets prior data and loads groups and cards', async () => {
    const groups = [makeGroup()];
    const cards = [makeCard()];
    const listGroups = vi.spyOn(characterCardApi, 'listGroups').mockResolvedValue(groups);
    const listCards = vi.spyOn(characterCardApi, 'listCards').mockResolvedValue(cards);

    useCharacterCardStore.setState({ projectId: 'old', groups: [makeGroup({ id: 'old-g' })] });
    useCharacterCardStore.getState().setProjectId('p1');

    await vi.waitFor(() => expect(useCharacterCardStore.getState().groups).toEqual(groups));
    await vi.waitFor(() => expect(useCharacterCardStore.getState().cards).toEqual(cards));
    expect(listGroups).toHaveBeenCalledWith('p1');
    expect(listCards).toHaveBeenCalledWith('p1', undefined);
    expect(useCharacterCardStore.getState().projectId).toBe('p1');
  });

  it('clearing the project empties everything without calling the API', () => {
    useCharacterCardStore.setState({
      projectId: 'p1',
      groups: [makeGroup()],
      cards: [makeCard()],
      selectedGroupId: 'g1',
      selectedCard: makeCard(),
    });
    const listGroups = vi.spyOn(characterCardApi, 'listGroups');
    useCharacterCardStore.getState().setProjectId(null);
    const state = useCharacterCardStore.getState();
    expect(state.projectId).toBeNull();
    expect(state.groups).toEqual([]);
    expect(state.cards).toEqual([]);
    expect(state.selectedGroupId).toBeNull();
    expect(state.selectedCard).toBeNull();
    expect(listGroups).not.toHaveBeenCalled();
  });

  it('records an error when loading fails and stays idle without a project', async () => {
    useCharacterCardStore.setState({ projectId: 'p1' });
    vi.spyOn(characterCardApi, 'listGroups').mockRejectedValue(new Error('fs gone'));
    await useCharacterCardStore.getState().loadGroups();
    expect(useCharacterCardStore.getState().error).toBe('fs gone');
    expect(useCharacterCardStore.getState().isLoading).toBe(false);

    resetState();
    const listGroups = vi.spyOn(characterCardApi, 'listGroups');
    await useCharacterCardStore.getState().loadGroups();
    expect(listGroups).not.toHaveBeenCalled();
  });

  it('creates groups and rejects without a project', async () => {
    useCharacterCardStore.setState({ projectId: 'p1' });
    const group = makeGroup({ id: 'g2', name: 'Side' });
    const create = vi.spyOn(characterCardApi, 'createGroup').mockResolvedValue(group);
    const result = await useCharacterCardStore.getState().createGroup('Side', 'desc');
    expect(create).toHaveBeenCalledWith('p1', 'Side', 'desc');
    expect(result).toBe(group);
    expect(useCharacterCardStore.getState().groups).toContain(group);

    useCharacterCardStore.setState({ projectId: null });
    await expect(useCharacterCardStore.getState().createGroup('X', 'd')).rejects.toThrow(
      'No project selected'
    );
  });

  it('deleting a group removes it, its cards, and the selection', async () => {
    useCharacterCardStore.setState({
      projectId: 'p1',
      groups: [makeGroup({ id: 'g1' }), makeGroup({ id: 'g2', name: 'Keep' })],
      cards: [makeCard({ id: 'c1', groupId: 'g1' }), makeCard({ id: 'c2', groupId: 'g2' })],
      selectedGroupId: 'g1',
    });
    const del = vi.spyOn(characterCardApi, 'deleteGroup').mockResolvedValue();
    await useCharacterCardStore.getState().deleteGroup('g1');
    const state = useCharacterCardStore.getState();
    expect(del).toHaveBeenCalledWith('p1', 'g1');
    expect(state.groups.map(g => g.id)).toEqual(['g2']);
    expect(state.cards.map(c => c.id)).toEqual(['c2']);
    expect(state.selectedGroupId).toBeNull();
  });

  it('selectGroup clears the card selection and loads that group’s cards', async () => {
    useCharacterCardStore.setState({ projectId: 'p1', selectedCard: makeCard() });
    const cards = [makeCard({ id: 'c2' })];
    const listCards = vi.spyOn(characterCardApi, 'listCards').mockResolvedValue(cards);
    useCharacterCardStore.getState().selectGroup('g2');
    await vi.waitFor(() => expect(useCharacterCardStore.getState().cards).toEqual(cards));
    expect(useCharacterCardStore.getState().selectedGroupId).toBe('g2');
    expect(useCharacterCardStore.getState().selectedCard).toBeNull();
    expect(listCards).toHaveBeenCalledWith('p1', 'g2');
  });

  it('updateCard keeps the selected card in sync', async () => {
    const card = makeCard();
    useCharacterCardStore.setState({
      projectId: 'p1',
      cards: [card],
      selectedCard: card,
    });
    vi.spyOn(characterCardApi, 'updateCard').mockResolvedValue();

    await useCharacterCardStore
      .getState()
      .updateCard('c1', 'g1', 'Renamed', voiceProfile, 'notes', ['s1']);
    const state = useCharacterCardStore.getState();
    expect(state.cards[0]?.name).toBe('Renamed');
    expect(state.selectedCard?.name).toBe('Renamed');
    expect(state.selectedCard?.vocabularyNotes).toBe('notes');
  });

  it('deleteCard clears the selection when the selected card is removed', async () => {
    const card = makeCard();
    useCharacterCardStore.setState({ projectId: 'p1', cards: [card], selectedCard: card });
    vi.spyOn(characterCardApi, 'deleteCard').mockResolvedValue();
    await useCharacterCardStore.getState().deleteCard('c1');
    expect(useCharacterCardStore.getState().cards).toEqual([]);
    expect(useCharacterCardStore.getState().selectedCard).toBeNull();
  });

  it('opens and closes the editor with and without a card', () => {
    const card = makeCard();
    useCharacterCardStore.getState().openEditor(card);
    expect(useCharacterCardStore.getState().editorOpen).toBe(true);
    expect(useCharacterCardStore.getState().editingCard).toBe(card);

    useCharacterCardStore.getState().closeEditor();
    expect(useCharacterCardStore.getState().editorOpen).toBe(false);
    expect(useCharacterCardStore.getState().editingCard).toBeNull();

    useCharacterCardStore.getState().openEditor();
    expect(useCharacterCardStore.getState().editorOpen).toBe(true);
    expect(useCharacterCardStore.getState().editingCard).toBeNull();
  });

  it('importCard appends the imported card', async () => {
    useCharacterCardStore.setState({ projectId: 'p1', cards: [makeCard()] });
    const imported = makeCard({ id: 'c9', name: 'Imported' });
    const importCard = vi.spyOn(characterCardApi, 'importCard').mockResolvedValue(imported);
    const result = await useCharacterCardStore.getState().importCard('p-src', 'c9', 'g2');
    expect(importCard).toHaveBeenCalledWith('p-src', 'p1', 'c9', 'g2');
    expect(result).toBe(imported);
    expect(useCharacterCardStore.getState().cards.map(c => c.id)).toEqual(['c1', 'c9']);
  });
});
