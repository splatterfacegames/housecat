import { describe, expect, it } from 'vitest';
import { errorMessage } from './errors';

describe('errorMessage', () => {
  it('keeps plain Tauri rejection strings', () => {
    expect(errorMessage('Lua table shape is unsupported', 'fallback')).toBe('Lua table shape is unsupported');
  });

  it('keeps message fields from serialized errors', () => {
    expect(errorMessage({ message: 'text_credits.lua: unsupported shape' }, 'fallback')).toBe(
      'text_credits.lua: unsupported shape',
    );
  });
});
