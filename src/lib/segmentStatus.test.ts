import { describe, expect, it } from 'vitest';
import { EMPTY_TARGET_STATUS, isUntranslated } from './segmentStatus';
describe('segment status', () => {
  it('derives untranslated from empty or whitespace-only targets regardless of stored status', () => {
    expect(isUntranslated({ target: '' })).toBe(true);
    expect(isUntranslated({ target: '  ' })).toBe(true);
    expect(isUntranslated({ target: 'draft translation' })).toBe(false);
  });
  it('treats tab and newline-only targets as untranslated too', () => {
    expect(isUntranslated({ target: '\t' })).toBe(true);
    expect(isUntranslated({ target: ' \n\t ' })).toBe(true);
  });
  it('ignores the stored status when deciding untranslated', () => {
    // The backend has no "untranslated" status — a confirmed segment emptied out
    // still counts as untranslated, and a draft with text does not.
    const confirmedButEmpty = { target: '', status: 'translated' };
    const draftWithText = { target: 'done', status: 'draft' };
    expect(isUntranslated(confirmedButEmpty)).toBe(true);
    expect(isUntranslated(draftWithText)).toBe(false);
  });
  it('stores the draft status for emptied targets', () => {
    expect(EMPTY_TARGET_STATUS).toBe('draft');
  });
});
