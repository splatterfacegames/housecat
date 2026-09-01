import { describe, expect, it } from 'vitest';
import { isUntranslated } from './segmentStatus';

describe('segment status', () => {
  it('derives untranslated from empty or whitespace-only targets regardless of stored status', () => {
    expect(isUntranslated({ target: '' })).toBe(true);
    expect(isUntranslated({ target: '  ' })).toBe(true);
    expect(isUntranslated({ target: 'draft translation' })).toBe(false);
  });
});
