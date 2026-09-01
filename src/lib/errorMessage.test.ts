import { describe, expect, it } from 'vitest';
import { errorMessage } from './errorMessage';

describe('errorMessage', () => {
  it('preserves string errors from Tauri invoke', () => {
    expect(errorMessage('DeepL API key rejected', 'fallback')).toBe('DeepL API key rejected');
  });
});
