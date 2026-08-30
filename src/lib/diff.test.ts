import { describe, expect, it } from 'vitest';
import { computeWordDiff } from './diff';

const render = (source: string, tm: string) =>
  computeWordDiff(source, tm).source_diff.map((c) => `${c.type[0]}:${c.text}`);

describe('computeWordDiff', () => {
  it('marks identical text as equal', () => {
    expect(render('the cat sat', 'the cat sat')).toEqual(['e:the cat sat']);
  });

  it('ignores case differences when aligning tokens', () => {
    expect(render('The Cat', 'the cat')).toEqual(['e:the cat']);
  });

  it('reports a substituted word as removed then added', () => {
    expect(render('the cat sat', 'the dog sat')).toEqual([
      'e:the ',
      'r:dog',
      'a:cat',
      'e: sat',
    ]);
  });

  it('reports appended words as added', () => {
    expect(render('the cat sat down', 'the cat sat')).toEqual(['e:the cat sat', 'a: down']);
  });

  it('reports deleted words as removed', () => {
    expect(render('the cat', 'the big cat')).toEqual(['e:the', 'r: big', 'e: cat']);
  });

  it('splits punctuation into its own tokens', () => {
    expect(render('Hello, world!', 'Hello world!')).toEqual([
      'e:Hello',
      'a:,',
      'e: world!',
    ]);
  });

  it('leaves the target suggestion untouched', () => {
    expect(computeWordDiff('a', 'b').target_suggestion).toBe('');
  });
});
