import { describe, expect, it } from 'vitest';
import { fuzzyMatch, rankCandidate } from './fuzzyMatch';

describe('fuzzyMatch', () => {
  it('matches a case-insensitive subsequence and reports its indices', () => {
    const result = fuzzyMatch('gls', 'Glossary');
    expect(result?.indices).toEqual([0, 1, 3]);
  });

  it('rejects a query that is not a subsequence', () => {
    expect(fuzzyMatch('zz', 'Glossary')).toBeNull();
  });

  it('treats an empty query as a neutral match', () => {
    expect(fuzzyMatch('   ', 'Anything')).toEqual({ score: 0, indices: [] });
  });

  it('ignores spaces in the query so "np" matches "New project"', () => {
    expect(fuzzyMatch('n p', 'New project')?.indices).toEqual([0, 4]);
  });

  it('ranks word-start matches above mid-word matches', () => {
    const wordStart = fuzzyMatch('tp', 'Toggle panel');
    const midWord = fuzzyMatch('tp', 'Statistics popup');
    expect(wordStart!.score).toBeGreaterThan(midWord!.score);
  });

  it('ranks a prefix match above a later match of the same run', () => {
    const prefix = fuzzyMatch('glo', 'Glossary');
    const later = fuzzyMatch('glo', 'Open glossary');
    expect(prefix!.score).toBeGreaterThan(later!.score);
  });

  it('ranks consecutive characters above scattered ones', () => {
    const consecutive = fuzzyMatch('stat', 'Statistics');
    const scattered = fuzzyMatch('stat', 'Save target after t');
    expect(consecutive!.score).toBeGreaterThan(scattered!.score);
  });
});

describe('rankCandidate', () => {
  it('prefers a title match over a keyword match', () => {
    const byTitle = rankCandidate('theme', { title: 'Toggle theme' });
    const byKeyword = rankCandidate('theme', { title: 'Settings', keywords: ['theme'] });
    expect(byTitle!.score).toBeGreaterThan(byKeyword!.score);
  });

  it('falls back to keywords with no title highlight', () => {
    const result = rankCandidate('dark', { title: 'Settings', keywords: ['dark mode'] });
    expect(result).not.toBeNull();
    expect(result!.indices).toEqual([]);
  });

  it('returns null when neither title nor keywords match', () => {
    expect(rankCandidate('zzz', { title: 'Settings', keywords: ['theme'] })).toBeNull();
  });
});
