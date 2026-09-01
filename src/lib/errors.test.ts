import { describe, expect, it } from 'vitest';
import { backendErrorMessage } from './errors';

describe('backendErrorMessage', () => {
  it('preserves string errors returned by Tauri commands', () => {
    expect(backendErrorMessage('Database is locked')).toBe('Database is locked');
  });

  it('provides a useful fallback for unknown command failures', () => {
    expect(backendErrorMessage({ code: 'E_FAIL' })).toBe('The backend command failed. Check the logs for details.');
  });
});
