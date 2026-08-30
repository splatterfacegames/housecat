import { describe, expect, it } from 'vitest';
import {
  extractTags,
  getExtraTags,
  getMissingTags,
  getNextTagToInsert,
  getTagStats,
  insertTagAtPosition,
  validateTagBalance,
} from './tagUtils';

describe('extractTags', () => {
  it('classifies xliff, html and placeholder tags', () => {
    const tags = extractTags('<g id="1">Hello</g> <br/> {0} %s ${name}');
    expect(tags.map((t) => [t.content, t.type])).toEqual([
      ['<g id="1">', 'open'],
      ['</g>', 'close'],
      ['<br/>', 'standalone'],
      ['{0}', 'placeholder'],
      ['%s', 'variable'],
      ['${name}', 'placeholder'],
    ]);
  });

  it('records positions in source order', () => {
    const tags = extractTags('a <b>c</b>');
    expect(tags.map((t) => t.position)).toEqual([2, 6]);
  });
});

describe('getMissingTags / getExtraTags', () => {
  it('reports nothing when tags match', () => {
    expect(getMissingTags('<b>Hi</b>', '<b>こんにちは</b>')).toEqual([]);
    expect(getExtraTags('<b>Hi</b>', '<b>こんにちは</b>')).toEqual([]);
  });

  it('counts duplicates rather than just distinct tags', () => {
    const missing = getMissingTags('{0} {0} {1}', '{0} {1}');
    expect(missing.map((t) => t.content)).toEqual(['{0}']);

    const extra = getExtraTags('{0}', '{0} {0}');
    expect(extra.map((t) => t.content)).toEqual(['{0}']);
  });

  it('finds the next tag to insert in source order', () => {
    expect(getNextTagToInsert('<b>x</b> {0}', '<b>y</b>')?.content).toBe('{0}');
    expect(getNextTagToInsert('plain', 'plain')).toBeNull();
  });
});

describe('validateTagBalance', () => {
  it('accepts balanced tags', () => {
    expect(validateTagBalance('<b>bold</b>')).toEqual({ valid: true, errors: [] });
  });

  it('rejects unclosed and unmatched tags', () => {
    expect(validateTagBalance('<b>bold').errors).toEqual(['Unclosed tag: <b>']);
    expect(validateTagBalance('bold</b>').errors).toEqual(['Unmatched closing tag: </b>']);
  });
});

describe('getTagStats', () => {
  it('summarises a valid segment', () => {
    expect(getTagStats('<b>Hi</b> {0}', '<b>こんにちは</b> {0}')).toEqual({
      sourceCount: 3,
      targetCount: 3,
      missingCount: 0,
      extraCount: 0,
      isValid: true,
    });
  });

  it('marks a segment invalid when a tag is dropped', () => {
    const stats = getTagStats('<b>Hi</b> {0}', '<b>こんにちは</b>');
    expect(stats.missingCount).toBe(1);
    expect(stats.isValid).toBe(false);
  });
});

describe('insertTagAtPosition', () => {
  it('splices the tag into the text', () => {
    expect(insertTagAtPosition('hello world', '<b>', 6)).toBe('hello <b>world');
  });
});
