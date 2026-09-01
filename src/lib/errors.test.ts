import { describe, expect, it } from 'vitest';
import { errorMessage } from './errors';
import { backendErrorMessage } from './errors';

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

describe('backendErrorMessage', () => {
  it('preserves string errors returned by Tauri commands', () => {
    expect(backendErrorMessage('Database is locked')).toBe('Database is locked');
  });

  it('provides a useful fallback for unknown command failures', () => {
    expect(backendErrorMessage({ code: 'E_FAIL' })).toBe('The backend command failed. Check the logs for details.');
  });
});
