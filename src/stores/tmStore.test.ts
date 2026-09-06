import { beforeEach, describe, expect, it, vi } from 'vitest';
import { tmApi } from '../lib/api';
import type { TmMatch, TranslationUnit } from '../types';
import { useTmStore } from './tmStore';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

const tu = (id: string): TranslationUnit => ({
  id, tm_id: 'tm', source_lang: 'en', target_lang: 'ja', source: id,
  target: `translation ${id}`, source_normalized: id, source_hash: id,
  metadata: { properties: {} }, created_at: '', modified_at: '', use_count: 0,
});
const match = (id: string): TmMatch => ({ tu: tu(id), match_type: 'exact', match_percentage: 100 });
const find = (text = 'source') => useTmStore.getState().findMatches(text, 'en', 'ja', ['tm'], 'project', undefined, undefined, text);
const concordance = (text = 'query') => useTmStore.getState().concordanceSearch(text, 'en', 'ja', ['tm']);

describe('TM search request ownership', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useTmStore.getState().clearMatches();
    useTmStore.getState().clearConcordance();
    useTmStore.setState({ error: null, isSearching: false });
  });

  it('removes the previous selectable match immediately when the segment changes', async () => {
    useTmStore.setState({ currentMatches: [match('old'), match('other')], selectedMatchIndex: 1 });
    const request = deferred<TmMatch[]>();
    vi.spyOn(tmApi, 'findMatches').mockReturnValue(request.promise);
    const pending = find('new segment');
    expect(useTmStore.getState().getSelectedMatch()).toBeNull();
    expect(useTmStore.getState().selectedMatchIndex).toBe(0);
    request.resolve([match('new')]);
    await pending;
    expect(useTmStore.getState().getSelectedMatch()?.tu.id).toBe('new');
  });

  for (const kind of ['matches', 'concordance'] as const) {
    const search = kind === 'matches' ? find : concordance;
    const results = () => kind === 'matches' ? useTmStore.getState().currentMatches : useTmStore.getState().concordanceResults;
    const clear = () => kind === 'matches' ? useTmStore.getState().clearMatches() : useTmStore.getState().clearConcordance();
    const payload = (id: string) => kind === 'matches' ? [match(id)] : [tu(id)];
    function mockRequests() {
      const older = deferred<TmMatch[] & TranslationUnit[]>();
      const newer = deferred<TmMatch[] & TranslationUnit[]>();
      vi.spyOn(tmApi, kind === 'matches' ? 'findMatches' : 'concordanceSearch')
        .mockReturnValueOnce(older.promise).mockReturnValueOnce(newer.promise);
      return { older, newer };
    }

    it(`${kind}: ignores a superseded success`, async () => {
      const { older, newer } = mockRequests();
      const first = search('old'); const second = search('new');
      newer.resolve(payload('new') as TmMatch[] & TranslationUnit[]); await second;
      older.resolve(payload('old') as TmMatch[] & TranslationUnit[]); await first;
      expect(results()).toEqual(payload('new'));
      expect(useTmStore.getState().isSearching).toBe(false);
    });

    it(`${kind}: ignores a superseded failure while the latest request is pending`, async () => {
      const { older, newer } = mockRequests();
      const first = search('old'); const second = search('new');
      older.reject(new Error('stale failure')); await first;
      expect(useTmStore.getState().error).toBeNull();
      expect(useTmStore.getState().isSearching).toBe(true);
      newer.resolve([]); await second;
    });

    for (const cancellation of ['clear', 'empty query'] as const) {
      for (const outcome of ['success', 'failure'] as const) {
        it(`${kind}: ${cancellation} cancels pending ${outcome}`, async () => {
          const { older } = mockRequests();
          const pending = search();
          if (cancellation === 'clear') clear(); else await search('  ');
          expect(useTmStore.getState().isSearching).toBe(false);
          if (outcome === 'success') older.resolve(payload('stale') as TmMatch[] & TranslationUnit[]);
          else older.reject(new Error('stale failure'));
          await pending;
          expect(results()).toEqual([]);
          expect(useTmStore.getState().error).toBeNull();
        });
      }
    }
  }

  it('keeps searching when matches complete before concordance', async () => {
    const matches = deferred<TmMatch[]>(); const units = deferred<TranslationUnit[]>();
    vi.spyOn(tmApi, 'findMatches').mockReturnValue(matches.promise);
    vi.spyOn(tmApi, 'concordanceSearch').mockReturnValue(units.promise);
    const first = find(); const second = concordance();
    matches.resolve([match('match')]); await first;
    expect(useTmStore.getState().isSearching).toBe(true);
    units.resolve([tu('unit')]); await second;
    expect(useTmStore.getState().isSearching).toBe(false);
    expect(useTmStore.getState().currentMatches).toEqual([match('match')]);
    expect(useTmStore.getState().concordanceResults).toEqual([tu('unit')]);
  });

  it('keeps a match search active when concordance is cleared', async () => {
    const matches = deferred<TmMatch[]>(); const units = deferred<TranslationUnit[]>();
    vi.spyOn(tmApi, 'findMatches').mockReturnValue(matches.promise);
    vi.spyOn(tmApi, 'concordanceSearch').mockReturnValue(units.promise);
    const first = find(); const second = concordance();
    useTmStore.getState().clearConcordance();
    units.resolve([tu('stale')]); await second;
    expect(useTmStore.getState().isSearching).toBe(true);
    matches.resolve([]); await first;
    expect(useTmStore.getState().isSearching).toBe(false);
  });
});
