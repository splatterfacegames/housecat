import { describe, expect, it } from 'vitest';
import { shouldApplyVoiceContext } from './voiceContext';

describe('shouldApplyVoiceContext', () => {
  it('rejects a result for a segment that is no longer selected', () => {
    expect(shouldApplyVoiceContext('old', 'new', false)).toBe(false);
  });
});
