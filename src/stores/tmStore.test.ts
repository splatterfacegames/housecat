import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { TmMatch, TranslationMemory, TranslationUnit } from '../types';

const findMatches = vi.hoisted(() => vi.fn());

vi.mock('../lib/api', () => ({
  tmApi: {
    findMatches,
    list: vi.fn(),
    create: vi.fn(),
    delete: vi.fn(),
    concordanceSearch: vi.fn(),
    addTu: vi.fn(),
  },
  fileApi: { importTmx: vi.fn(), exportTmx: vi.fn() },
}));

import { isTmMatchOwnedBy, useTmStore } from './tmStore';
import { fileApi, tmApi } from '../lib/api';

const ownerA = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, requestToken: 'tm-match-a' };
const ownerB = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-b', selectionGeneration: 2, requestToken: 'tm-match-b' };

const match = (target: string): TmMatch => ({
  tu: {
    id: `tu-${target}`,
    tm_id: 'tm-1',
    source_lang: 'en',
    target_lang: 'ja',
    source: 'source',
    target,
    source_normalized: 'source',
    source_hash: 'hash',
    metadata: { properties: {} },
    created_at: '',
    modified_at: '',
    use_count: 0,
  },
  match_type: 'exact',
  match_percentage: 100,
});

function resetStore() {
  useTmStore.setState({
    tms: [],
    currentMatches: [],
    concordanceResults: [],
    concordanceProjectId: null,
    concordanceSettingsKey: null,
    selectedMatchIndex: 0,
    matchRequest: null,
    isSearching: false,
    isMatchSearching: false,
    isConcordanceSearching: false,
    error: null,
  });
  findMatches.mockReset();
}

const translationUnit = (id: string): TranslationUnit => ({
  id,
  tm_id: 'tm-1',
  source_lang: 'en',
  target_lang: 'ja',
  source: 'source',
  target: 'target',
  source_normalized: 'source',
  source_hash: id,
  metadata: { properties: {} },
  created_at: '',
  modified_at: '',
  use_count: 0,
});

describe('TM request ownership', () => {
  beforeEach(resetStore);

  it('clears prior matches synchronously and rejects a late A response after B starts', async () => {
    let resolveA!: (value: TmMatch[]) => void;
    let resolveB!: (value: TmMatch[]) => void;
    findMatches
      .mockReturnValueOnce(new Promise<TmMatch[]>(resolve => { resolveA = resolve; }))
      .mockReturnValueOnce(new Promise<TmMatch[]>(resolve => { resolveB = resolve; }));

    const find = useTmStore.getState().findMatches;
    const options = { notification: 'silent' as const };
    const requestA = find('A', 'en', 'ja', ['tm-1'], ownerA.projectId, undefined, undefined, 70, options, ownerA);
    expect(useTmStore.getState().currentMatches).toEqual([]);

    const requestB = find('B', 'en', 'ja', ['tm-1'], ownerB.projectId, undefined, undefined, 70, options, ownerB);
    expect(useTmStore.getState().currentMatches).toEqual([]);
    expect(useTmStore.getState().matchRequest?.segmentId).toBe(ownerB.segmentId);

    resolveA([match('stale A')]);
    await requestA;
    expect(useTmStore.getState().currentMatches).toEqual([]);

    resolveB([match('current B')]);
    await requestB;
    expect(useTmStore.getState().currentMatches[0]?.tu.target).toBe('current B');
    expect(isTmMatchOwnedBy(useTmStore.getState().matchRequest, {
      ...ownerB,
      requestToken: useTmStore.getState().matchRequest?.token,
    })).toBe(true);
    expect(isTmMatchOwnedBy(useTmStore.getState().matchRequest, ownerA)).toBe(false);
  });

  it('passes the configured fuzzy threshold and binds it to match ownership', async () => {
    findMatches.mockResolvedValue([match('threshold')]);
    await useTmStore.getState().findMatches(
      'source', 'en', 'ja', ['tm-1'], ownerA.projectId, undefined, undefined,
      50, { notification: 'silent' }, ownerA
    );

    // L04-05 item 4: the lookup also carries the segment id, which is what
    // lets the backend resolve a voice scope for a voice-enabled project.
    expect(findMatches).toHaveBeenCalledWith(
      'source', 'en', 'ja', ['tm-1'], ownerA.projectId, undefined, undefined, 50,
      expect.anything(), ownerA.segmentId
    );
    const request = useTmStore.getState().matchRequest!;
    expect(request.matchThreshold).toBe(50);
    expect(isTmMatchOwnedBy(request, { ...ownerA, requestToken: request.token, matchThreshold: 50 })).toBe(true);
    expect(isTmMatchOwnedBy(request, { ...ownerA, requestToken: request.token, matchThreshold: 99 })).toBe(false);
  });

  it('does not let a pre-create TM list overwrite the durable created TM', async () => {
    let resolveList!: (value: TranslationMemory[]) => void;
    vi.mocked(tmApi.list).mockImplementationOnce(() => new Promise(resolve => { resolveList = resolve; }));
    vi.mocked(tmApi.create).mockResolvedValueOnce({ id: 'tm-new' } as never);
    const loading = useTmStore.getState().loadTms();
    await useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-new']);
    resolveList([]);
    await loading;
    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-new']);
  });

  it('does not let a list started during create erase its later durable result', async () => {
    let resolveCreate!: (value: TranslationMemory) => void;
    let resolveList!: (value: TranslationMemory[]) => void;
    vi.mocked(tmApi.create).mockImplementationOnce(() => new Promise(resolve => { resolveCreate = resolve; }));
    vi.mocked(tmApi.list).mockImplementationOnce(() => new Promise(resolve => { resolveList = resolve; }));
    const creating = useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    const loading = useTmStore.getState().loadTms();
    resolveCreate({ id: 'tm-new' } as never);
    await creating;
    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-new']);
    resolveList([]);
    await loading;
    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-new']);
  });

  it('keeps TM loading true while a list and durable create overlap', async () => {
    let resolveCreate!: (value: TranslationMemory) => void;
    let resolveList!: (value: TranslationMemory[]) => void;
    vi.mocked(tmApi.create).mockImplementationOnce(() => new Promise(resolve => { resolveCreate = resolve; }));
    vi.mocked(tmApi.list).mockImplementationOnce(() => new Promise(resolve => { resolveList = resolve; }));

    const creating = useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    const loading = useTmStore.getState().loadTms();
    resolveCreate({ id: 'tm-new' } as never);
    await creating;
    expect(useTmStore.getState().isLoading).toBe(true);
    resolveList([{ id: 'tm-new' } as never]);
    await loading;
    expect(useTmStore.getState().isLoading).toBe(false);
  });

  it('does not let a late add-TU failure overwrite a newer successful mutation', async () => {
    let rejectOlder!: (error: Error) => void;
    vi.mocked(tmApi.addTu)
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectOlder = reject; }))
      .mockResolvedValueOnce(translationUnit('tu-new'));
    useTmStore.setState({ tms: [{ id: 'tm-1', entry_count: 0 } as never] });

    const older = useTmStore.getState().addTu('tm-1', 'a', 'a', 'en', 'ja');
    const newer = useTmStore.getState().addTu('tm-1', 'b', 'b', 'en', 'ja');
    await newer;
    rejectOlder(new Error('late add failure'));
    await expect(older).rejects.toThrow('late add failure');

    expect(useTmStore.getState().tms[0]?.entry_count).toBe(1);
    expect(useTmStore.getState().error).toBeNull();
    expect(useTmStore.getState().isLoading).toBe(false);
  });

  it('clears an old list error after a later durable add-TU succeeds', async () => {
    vi.mocked(tmApi.list).mockRejectedValueOnce(new Error('list unavailable'));
    vi.mocked(tmApi.addTu).mockResolvedValueOnce(translationUnit('tu-added'));
    useTmStore.setState({ tms: [{ id: 'tm-1', entry_count: 0 } as never] });

    await useTmStore.getState().loadTms();
    expect(useTmStore.getState().error).toBe('list unavailable');
    await useTmStore.getState().addTu('tm-1', 's', 't', 'en', 'ja');

    expect(useTmStore.getState().tms[0]?.entry_count).toBe(1);
    expect(useTmStore.getState().error).toBeNull();
  });

  it('retains both durable creates when the older request completes last', async () => {
    let resolveA!: (value: TranslationMemory) => void;
    let resolveB!: (value: TranslationMemory) => void;
    vi.mocked(tmApi.create).mockImplementationOnce(() => new Promise(resolve => { resolveA = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveB = resolve; }));
    const creatingA = useTmStore.getState().createTm('A', 'en', 'ja', 'project');
    const creatingB = useTmStore.getState().createTm('B', 'en', 'ja', 'project');
    resolveB({ id: 'tm-b' } as never);
    await creatingB;
    resolveA({ id: 'tm-a' } as never);
    await creatingA;

    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-b', 'tm-a']);
  });

  it('keeps loading owned while an overlapping TM list fails before create succeeds', async () => {
    let resolveCreate!: (value: TranslationMemory) => void;
    let rejectList!: (error: Error) => void;
    vi.mocked(tmApi.create).mockImplementationOnce(() => new Promise(resolve => { resolveCreate = resolve; }));
    vi.mocked(tmApi.list).mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectList = reject; }));

    const loading = useTmStore.getState().loadTms();
    const creating = useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    rejectList(new Error('stale list failure'));
    await loading;
    expect(useTmStore.getState().isLoading).toBe(true);
    resolveCreate({ id: 'tm-new' } as never);
    await creating;

    expect(useTmStore.getState().tms.map(tm => tm.id)).toEqual(['tm-new']);
    expect(useTmStore.getState().error).toBeNull();
    expect(useTmStore.getState().isLoading).toBe(false);
  });

  it('keeps durable TMX import success when the refresh list fails', async () => {
    vi.mocked(tmApi.list).mockRejectedValueOnce(new Error('refresh unavailable'));
    vi.mocked(fileApi.importTmx).mockResolvedValueOnce(3);
    useTmStore.setState({ error: 'old error' });

    await expect(useTmStore.getState().importTmx('tm-1', '/memory/import.tmx')).resolves.toBe(3);

    expect(useTmStore.getState().error).toBeNull();
    expect(useTmStore.getState().isLoading).toBe(false);
  });

  it('retains the durable TMX count when a successful refresh omits the TM', async () => {
    vi.mocked(tmApi.list).mockResolvedValueOnce([]);
    vi.mocked(fileApi.importTmx).mockResolvedValueOnce(4);
    useTmStore.setState({ tms: [{ id: 'tm-1', entry_count: 2 } as never] });

    await useTmStore.getState().importTmx('tm-1', '/memory/import.tmx');

    expect(useTmStore.getState().tms.find(tm => tm.id === 'tm-1')?.entry_count).toBe(6);
  });

  it('reconciles a durable TMX import after a later management request takes the UI token', async () => {
    let resolveImport!: (count: number) => void;
    vi.mocked(fileApi.importTmx).mockReturnValueOnce(new Promise(resolve => { resolveImport = resolve; }));
    vi.mocked(tmApi.list).mockResolvedValue([]);
    vi.mocked(tmApi.create).mockResolvedValue({ id: 'tm-2' } as never);
    useTmStore.setState({ tms: [{ id: 'tm-1', entry_count: 2 } as never] });

    const importing = useTmStore.getState().importTmx('tm-1', '/memory/import.tmx');
    await useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    resolveImport(4);
    await importing;

    expect(useTmStore.getState().tms.find(tm => tm.id === 'tm-1')?.entry_count).toBe(6);
    expect(useTmStore.getState().tms.some(tm => tm.id === 'tm-2')).toBe(true);
  });

  it('keeps a TM created after the TMX import refresh began', async () => {
    let resolveList!: (value: TranslationMemory[]) => void;
    let resolveCreate!: (value: TranslationMemory) => void;
    vi.mocked(fileApi.importTmx).mockResolvedValueOnce(4);
    vi.mocked(tmApi.list).mockReturnValueOnce(new Promise(resolve => { resolveList = resolve; }));
    vi.mocked(tmApi.create).mockReturnValueOnce(new Promise(resolve => { resolveCreate = resolve; }));
    useTmStore.setState({ tms: [{ id: 'tm-1', entry_count: 2 } as never] });

    const importing = useTmStore.getState().importTmx('tm-1', '/memory/import.tmx');
    await Promise.resolve();
    const creating = useTmStore.getState().createTm('New', 'en', 'ja', 'project');
    resolveList([]);
    await importing;
    resolveCreate({ id: 'tm-2' } as never);
    await creating;

    expect(useTmStore.getState().tms.find(tm => tm.id === 'tm-1')?.entry_count).toBe(6);
    expect(useTmStore.getState().tms.some(tm => tm.id === 'tm-2')).toBe(true);
    expect(useTmStore.getState().error).toBeNull();
  });

  it('does not leave a completed response actionable after selection ownership is cleared', async () => {
    findMatches.mockResolvedValue([match('current')]);
    await useTmStore.getState().findMatches(
      'source', 'en', 'ja', ['tm-1'], ownerA.projectId, undefined, undefined,
      70, { notification: 'silent' }, ownerA
    );
    expect(isTmMatchOwnedBy(useTmStore.getState().matchRequest, {
      ...ownerA,
      requestToken: useTmStore.getState().matchRequest?.token,
    })).toBe(true);

    useTmStore.getState().clearMatches();

    expect(useTmStore.getState().currentMatches).toEqual([]);
    expect(isTmMatchOwnedBy(useTmStore.getState().matchRequest, ownerA)).toBe(false);
  });

  it('rejects a same-segment response when the logical selection generation changed', () => {
    const request = {
      ...ownerA,
      token: 'tm-match-a',
      status: 'ready' as const,
    };
    expect(isTmMatchOwnedBy(request, ownerA)).toBe(true);
    expect(isTmMatchOwnedBy(request, { ...ownerA, selectionGeneration: 2 })).toBe(false);
  });

  it('requires the exact TM request token, even when segment identity is unchanged', () => {
    const request = { ...ownerA, token: ownerA.requestToken, status: 'ready' as const };
    expect(isTmMatchOwnedBy(request, ownerA)).toBe(true);
    expect(isTmMatchOwnedBy(request, { ...ownerA, requestToken: 'tm-match-old' })).toBe(false);
    expect(isTmMatchOwnedBy(request, { ...ownerA, requestToken: undefined })).toBe(false);
  });

  it('rejects a result from an older selection operation with the same segment identity', () => {
    const request = {
      ...ownerA,
      selectionToken: 'selection-new',
      token: ownerA.requestToken,
      status: 'ready' as const,
    };
    expect(isTmMatchOwnedBy(request, { ...ownerA, selectionToken: 'selection-old' })).toBe(false);
    expect(isTmMatchOwnedBy(request, { ...ownerA, selectionToken: 'selection-new' })).toBe(true);
  });

  it('fails closed when a match has no complete source owner', () => {
    useTmStore.setState({
      currentMatches: [{ ...match('source'), tu: { ...match('source').tu, metadata: { properties: { segment_id: 'segment-source' } } } }],
      selectedMatchIndex: 0,
      matchRequest: { ...ownerA, token: 'request-a', requestToken: 'request-a', status: 'ready' },
    });

    expect(useTmStore.getState().goToMatchSource()).toBeNull();
  });

  it('uses only complete source owner metadata for TM source navigation', () => {
    useTmStore.setState({
      currentMatches: [{ ...match('source'), tu: { ...match('source').tu, metadata: { properties: { segment_id: 'segment-source', project_id: 'project-b', file_id: 'file-b' } } } }],
      selectedMatchIndex: 0,
      matchRequest: { ...ownerA, token: 'request-a', requestToken: 'request-a', status: 'ready' },
    });

    expect(useTmStore.getState().goToMatchSource()).toEqual({ projectId: 'project-b', fileId: 'file-b', segmentId: 'segment-source' });
  });

  it('preserves a proven same-project cross-file source owner', () => {
    useTmStore.setState({
      currentMatches: [{ ...match('source'), tu: { ...match('source').tu, metadata: { properties: { segment_id: 'segment-source', project_id: 'project-a', file_id: 'file-b' } } } }],
      selectedMatchIndex: 0,
      matchRequest: { ...ownerA, token: 'request-a', requestToken: 'request-a', status: 'ready' },
    });

    expect(useTmStore.getState().goToMatchSource()).toEqual({ projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-source' });
  });

  it('keeps the newest concordance result and spinner ownership', async () => {
    vi.mocked(tmApi.concordanceSearch).mockReset();
    let resolveA!: (value: TranslationUnit[]) => void;
    let resolveB!: (value: TranslationUnit[]) => void;
    vi.mocked(tmApi.concordanceSearch)
      .mockReturnValueOnce(new Promise(resolve => { resolveA = resolve; }))
      .mockReturnValueOnce(new Promise(resolve => { resolveB = resolve; }));
    const search = useTmStore.getState().concordanceSearch;
    const a = search('A', 'en', 'ja', ['tm-1'], 'project-a');
    const b = search('B', 'en', 'ja', ['tm-1'], 'project-b');
    expect(tmApi.concordanceSearch).toHaveBeenCalledTimes(2);
    resolveB([match('B') as unknown as TranslationUnit]);
    await b;
    expect(useTmStore.getState().concordanceResults).toHaveLength(1);
    resolveA([match('A') as unknown as TranslationUnit]);
    await a;
    expect((useTmStore.getState().concordanceResults[0] as unknown as TmMatch)?.tu.target).toBe('B');
    expect(useTmStore.getState().isSearching).toBe(false);
  });

  it('rejects a settled concordance result after the project owner changes', async () => {
    vi.mocked(tmApi.concordanceSearch).mockResolvedValueOnce([match('A') as unknown as TranslationUnit]);
    await useTmStore.getState().concordanceSearch('A', 'en', 'ja', ['tm-1'], 'project-a');
    expect(useTmStore.getState().concordanceProjectId).toBe('project-a');
    useTmStore.getState().clearConcordance();
    vi.mocked(tmApi.concordanceSearch).mockReturnValueOnce(new Promise(() => undefined));
    void useTmStore.getState().concordanceSearch('B', 'en', 'ja', ['tm-1'], 'project-b');
    expect(useTmStore.getState().concordanceResults).toEqual([]);
    expect(useTmStore.getState().concordanceProjectId).toBe('project-b');
  });

  it('clears concordance ownership synchronously so a late result cannot repopulate it', async () => {
    vi.mocked(tmApi.concordanceSearch).mockReset();
    let resolve!: (value: TranslationUnit[]) => void;
    vi.mocked(tmApi.concordanceSearch).mockReturnValueOnce(new Promise(resolveResult => { resolve = resolveResult; }));
    const pending = useTmStore.getState().concordanceSearch('A', 'en', 'ja', ['tm-1']);
    useTmStore.getState().clearConcordance();
    resolve([match('stale') as unknown as TranslationUnit]);
    await pending;
    expect(useTmStore.getState().concordanceResults).toEqual([]);
    expect(useTmStore.getState().isSearching).toBe(false);
  });

  it('rejects a same-project concordance response after TM settings change', async () => {
    vi.mocked(tmApi.concordanceSearch).mockReset();
    let resolveOld!: (value: TranslationUnit[]) => void;
    vi.mocked(tmApi.concordanceSearch)
      .mockReturnValueOnce(new Promise(resolve => { resolveOld = resolve; }))
      .mockResolvedValueOnce([]);
    const oldSearch = useTmStore.getState().concordanceSearch('term', 'en', 'ja', ['tm-old'], 'project-a', 'settings-old');
    expect(useTmStore.getState().concordanceResults).toEqual([]);

    const newSearch = useTmStore.getState().concordanceSearch('term', 'en', 'ja', ['tm-new'], 'project-a', 'settings-new');
    expect(useTmStore.getState().concordanceResults).toEqual([]);
    resolveOld([match('stale settings') as unknown as TranslationUnit]);
    await oldSearch;
    await newSearch;
    expect(useTmStore.getState().concordanceResults).toEqual([]);
    expect(useTmStore.getState().concordanceSettingsKey).toBe('settings-new');
  });
});
