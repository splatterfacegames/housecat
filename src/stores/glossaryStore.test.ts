import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { GlossaryEntry } from '../types';

const mocks = vi.hoisted(() => ({
  addEntry: vi.fn(),
  updateEntry: vi.fn(),
  deleteEntry: vi.fn(),
  importEntries: vi.fn(),
  list: vi.fn(),
  listEntries: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  glossaryApi: mocks,
}));

import { useGlossaryStore } from './glossaryStore';

const entry: GlossaryEntry = {
  id: 'entry-1',
  glossary_id: 'glossary-1',
  source_term: 'Hello',
  target_term: 'こんにちは',
  notes: 'Use the established term',
  case_sensitive: false,
  match_type: 'exact',
  status: 'approved',
  created_at: '2026-09-01T00:00:00Z',
  modified_at: '2026-09-01T00:00:00Z',
};

beforeEach(() => {
  vi.clearAllMocks();
  useGlossaryStore.setState({
    glossaries: [{
      id: 'glossary-1',
      name: 'Test glossary',
      source_lang: 'EN',
      target_lang: 'JA',
      entry_count: 0,
      created_at: '2026-09-01T00:00:00Z',
      modified_at: '2026-09-01T00:00:00Z',
    }],
    entries: [entry],
    selectedGlossaryId: 'glossary-1',
    isLoading: false,
    error: null,
    contentRevision: 0,
  });
  mocks.addEntry.mockResolvedValue(entry);
  mocks.updateEntry.mockResolvedValue(undefined);
  mocks.deleteEntry.mockResolvedValue(undefined);
  mocks.importEntries.mockResolvedValue([entry]);
  mocks.list.mockResolvedValue([]);
  mocks.listEntries.mockResolvedValue([]);
});

describe('glossary content revision', () => {
  it('advances after every successful entry mutation and import', async () => {
    await useGlossaryStore.getState().addEntryToGlossary('glossary-1', 'Hello', 'こんにちは');
    expect(useGlossaryStore.getState().contentRevision).toBe(1);

    await useGlossaryStore.getState().updateEntry(entry);
    expect(useGlossaryStore.getState().contentRevision).toBe(2);

    await useGlossaryStore.getState().deleteEntry(entry.id);
    expect(useGlossaryStore.getState().contentRevision).toBe(3);

    await useGlossaryStore.getState().importEntries([entry]);
    expect(useGlossaryStore.getState().contentRevision).toBe(4);
  });

  it('does not advance when an entry mutation fails', async () => {
    mocks.updateEntry.mockRejectedValueOnce(new Error('write failed'));

    await expect(useGlossaryStore.getState().updateEntry(entry)).rejects.toThrow('write failed');

    expect(useGlossaryStore.getState().contentRevision).toBe(0);
  });

  it('applies a durable committed prefix and advances revision when import rejects', async () => {
    const committed = {
      ...entry,
      id: 'committed-first',
      source_term: 'first',
      status: 'approved' as const,
      case_sensitive: false,
      match_type: 'contains' as const,
    };
    const requested = {
      ...entry,
      status: 'pending' as const,
      case_sensitive: true,
      match_type: 'exact' as const,
    };
    useGlossaryStore.setState({ entries: [] });
    mocks.importEntries.mockRejectedValueOnce(Object.assign(new Error('later import failed'), {
      committedEntries: [committed],
    }));

    await expect(useGlossaryStore.getState().importEntries([requested, entry]))
      .rejects.toThrow('later import failed');

    expect(useGlossaryStore.getState().entries).toEqual([committed]);
    expect(useGlossaryStore.getState().contentRevision).toBe(1);
  });

  it('does not let an older glossary list overwrite a newer list', async () => {
    let resolveOld!: (value: unknown[]) => void;
    mocks.list.mockReturnValueOnce(new Promise(resolve => { resolveOld = resolve; }));
    mocks.list.mockResolvedValueOnce([{ id: 'glossary-2' }]);
    const old = useGlossaryStore.getState().loadGlossaries();
    const newer = useGlossaryStore.getState().loadGlossaries();
    await newer;
    resolveOld([{ id: 'stale' }]);
    await old;
    expect(useGlossaryStore.getState().glossaries).toEqual([{ id: 'glossary-2' }]);
  });

  it('does not append a completed add to a different selected glossary', async () => {
    const second = { ...entry, id: 'entry-2', glossary_id: 'glossary-2' };
    mocks.addEntry.mockResolvedValueOnce(second);
    const add = useGlossaryStore.getState().addEntryToGlossary('glossary-2', 'x', 'y');
    useGlossaryStore.setState({ selectedGlossaryId: 'glossary-1' });
    await add;
    expect(useGlossaryStore.getState().entries).toEqual([entry]);
  });
});
